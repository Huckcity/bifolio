//! Automated Localization QA (`bifolio-lqa`) routes returning MQM reports and SARIF 2.1.0.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use bifolio_core::{LqaChecker, LqaConfig, LqaReport, LqaSeverity, SarifReport};
use bifolio_lqa::DefaultLqaChecker;
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::auth::AuthContext;
use crate::db::{LqaRunRecord, NewAuditLogInput, NewLqaRunInput};
use crate::error::{ApiError, ApiResult};
use crate::ws::WsEvent;

/// Optional overrides for `POST /api/v1/projects/{id}/documents/{doc_id}/lqa`.
#[derive(Debug, Default, Deserialize)]
pub struct RunLqaRequest {
    pub config: Option<LqaConfig>,
    /// Use project/tenant TBX glossaries during terminology checks (defaults to `true`).
    pub use_glossary: Option<bool>,
}

/// Combined LQA response with persisted run metadata, MQM report, and SARIF 2.1.0 report.
#[derive(Debug, Serialize)]
pub struct RunLqaResponse {
    pub run: LqaRunRecord,
    pub report: LqaReport,
    pub sarif: SarifReport,
}

/// `POST /api/v1/projects/{id}/documents/{doc_id}/lqa` — execute all 44 deterministic LQA checks,
/// store the run, broadcast WebSocket notification, and return MQM + SARIF 2.1.0.
pub async fn run_document_lqa(
    State(state): State<AppState>,
    auth: AuthContext,
    Path((project_id, doc_id)): Path<(String, String)>,
    body: Option<Json<RunLqaRequest>>,
) -> ApiResult<(StatusCode, Json<RunLqaResponse>)> {
    let req = body.map(|Json(v)| v).unwrap_or_default();

    let (meta, live_doc) = state
        .db
        .load_live_document(&auth.tenant_id, &project_id, &doc_id)?
        .ok_or_else(|| ApiError::NotFound("document not found".to_string()))?;

    let config = req.config.unwrap_or_default();
    let glossary = if req.use_glossary.unwrap_or(true) {
        state
            .db
            .load_merged_glossary(&auth.tenant_id, &project_id)?
    } else {
        None
    };

    let checker = DefaultLqaChecker;
    let report = checker.check(&live_doc, &config, glossary.as_ref())?;
    let sarif = checker.to_sarif(&report, &meta.original_path);

    let mut critical_count = 0usize;
    let mut error_count = 0usize;
    let mut warning_count = 0usize;
    for issue in &report.issues {
        match issue.severity {
            LqaSeverity::Critical => critical_count += 1,
            LqaSeverity::Error => error_count += 1,
            LqaSeverity::Warning => warning_count += 1,
            LqaSeverity::Info => {}
        }
    }

    let report_json = serde_json::to_string(&report)?;
    let sarif_json = serde_json::to_string(&sarif)?;

    let run = state.db.insert_lqa_run(NewLqaRunInput {
        tenant_id: &auth.tenant_id,
        project_id: &project_id,
        document_id: &doc_id,
        mqm_score: f64::from(report.mqm_score),
        passed: report.passed,
        issue_count: report.issues.len(),
        critical_count,
        error_count,
        warning_count,
        report_json: &report_json,
        sarif_json: &sarif_json,
        triggered_by: &auth.user_id,
    })?;

    let _ = state.db.append_audit_log(NewAuditLogInput {
        tenant_id: &auth.tenant_id,
        actor_user_id: Some(&auth.user_id),
        actor_email: Some(&auth.email),
        action: "lqa.executed",
        resource_type: "document",
        resource_id: Some(&doc_id),
        detail: serde_json::json!({
            "run_id": run.id,
            "mqm_score": run.mqm_score,
            "passed": run.passed,
            "issue_count": run.issue_count,
        }),
        ip_addr: None,
    });

    state.ws_hub.publish(WsEvent {
        event_type: "lqa_completed".to_string(),
        tenant_id: auth.tenant_id,
        project_id,
        document_id: Some(doc_id),
        segment_id: None,
        actor_user_id: auth.user_id,
        actor_email: auth.email,
        payload: serde_json::json!({
            "run_id": run.id,
            "mqm_score": run.mqm_score,
            "passed": run.passed,
            "issue_count": run.issue_count,
        }),
        timestamp: Utc::now().to_rfc3339(),
    });

    Ok((
        StatusCode::CREATED,
        Json(RunLqaResponse { run, report, sarif }),
    ))
}

/// `GET /api/v1/projects/{id}/documents/{doc_id}/lqa` — list LQA run history for a document.
pub async fn list_document_lqa_runs(
    State(state): State<AppState>,
    auth: AuthContext,
    Path((project_id, doc_id)): Path<(String, String)>,
) -> ApiResult<Json<Vec<LqaRunRecord>>> {
    if state
        .db
        .get_document_with_ir(&auth.tenant_id, &project_id, &doc_id)?
        .is_none()
    {
        return Err(ApiError::NotFound("document not found".to_string()));
    }
    let runs = state
        .db
        .list_lqa_runs(&auth.tenant_id, &project_id, &doc_id)?;
    Ok(Json(runs))
}

/// `GET /api/v1/projects/{id}/lqa/{run_id}/sarif` — download schema-valid SARIF 2.1.0 report.
pub async fn get_lqa_sarif(
    State(state): State<AppState>,
    auth: AuthContext,
    Path((project_id, run_id)): Path<(String, String)>,
) -> ApiResult<Response> {
    let run = state
        .db
        .get_lqa_run(&auth.tenant_id, &project_id, &run_id)?
        .ok_or_else(|| ApiError::NotFound("LQA run not found".to_string()))?;

    let mut resp = (StatusCode::OK, run.sarif_json).into_response();
    resp.headers_mut().insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/sarif+json; charset=utf-8"),
    );
    Ok(resp)
}
