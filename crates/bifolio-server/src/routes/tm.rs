//! Tenant-scoped Translation Memory (`bifolio-tm`) and TBX v3 Glossary routes.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use bifolio_core::{
    FormatCodec, Glossary, LeverageReport, LocaleId, MatchOrigin, RichText, TmMatch, TmQuery,
    TmStore, TmUnit,
};
use bifolio_format::MultiFormatCodec;
use bifolio_tm::SqliteTmStore;
use bifolio_tm::glossary::parse_tbx;
use bifolio_tm::tmx::{emit_tmx, parse_tmx_str};
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::auth::{AuthContext, Role};
use crate::db::{GlossaryRecord, NewAuditLogInput, TmEntryRecord, UpsertTmEntryInput};
use crate::error::{ApiError, ApiResult};
use crate::routes::documents::resolve_source_format;

/// Request body for `POST /api/v1/projects/{id}/tm/entries`.
#[derive(Debug, Deserialize)]
pub struct UpsertTmEntryRequest {
    pub id: Option<String>,
    pub source_locale: String,
    pub target_locale: String,
    pub source_text: Option<String>,
    pub source: Option<RichText>,
    pub target_text: Option<String>,
    pub target: Option<RichText>,
    pub prev_context: Option<String>,
    pub next_context: Option<String>,
    pub key_context: Option<String>,
    pub origin: Option<MatchOrigin>,
    pub domain: Option<String>,
    /// If `true`, scope this TM entry across the entire tenant rather than just this project.
    #[serde(default)]
    pub tenant_wide: bool,
}

/// Query params for `GET /api/v1/projects/{id}/tm/entries`.
#[derive(Debug, Deserialize)]
pub struct ListTmQuery {
    pub limit: Option<usize>,
}

/// Request body for `POST /api/v1/projects/{id}/tm/import-tmx`.
#[derive(Debug, Deserialize)]
pub struct ImportTmxRequest {
    pub tmx_xml: String,
    #[serde(default)]
    pub tenant_wide: bool,
}

/// Response for `POST /api/v1/projects/{id}/tm/import-tmx`.
#[derive(Debug, Serialize)]
pub struct ImportTmxResponse {
    pub imported: usize,
    pub project_id: Option<String>,
}

/// Request body for `POST /api/v1/projects/{id}/tm/query`.
#[derive(Debug, Deserialize)]
pub struct QueryTmRequest {
    pub source_text: Option<String>,
    pub source: Option<RichText>,
    pub source_locale: String,
    pub target_locale: String,
    pub prev_context: Option<String>,
    pub next_context: Option<String>,
    pub key_context: Option<String>,
    #[serde(default = "default_min_score")]
    pub min_score: u8,
    #[serde(default = "default_max_results")]
    pub max_results: usize,
    pub domain: Option<String>,
}

fn default_min_score() -> u8 {
    50
}

fn default_max_results() -> usize {
    10
}

/// Response for `POST /api/v1/projects/{id}/tm/query`.
#[derive(Debug, Serialize)]
pub struct QueryTmResponse {
    pub query: String,
    pub total_tm_units: usize,
    pub matches: Vec<TmMatch>,
}

/// Request body for `POST /api/v1/projects/{id}/tm/concordance`.
#[derive(Debug, Deserialize)]
pub struct ConcordanceRequest {
    pub term: String,
    pub locale: String,
    #[serde(default = "default_concordance_limit")]
    pub limit: usize,
}

fn default_concordance_limit() -> usize {
    20
}

/// Request body for `POST /api/v1/projects/{id}/tm/leverage`.
#[derive(Debug, Deserialize)]
pub struct LeverageRequest {
    /// Analyze a stored document by ID.
    pub document_id: Option<String>,
    /// Or analyze inline document content directly.
    pub content: Option<String>,
    pub format: Option<String>,
    pub filename: Option<String>,
    pub target_locale: Option<String>,
    #[serde(default = "default_min_score")]
    pub min_score: u8,
}

/// Request body for `POST /api/v1/projects/{id}/glossaries`.
#[derive(Debug, Deserialize)]
pub struct CreateGlossaryRequest {
    pub name: String,
    /// Raw TBX v3 XML string.
    pub tbx_xml: Option<String>,
    /// Or structured `bifolio_core::Glossary` payload.
    pub glossary: Option<Glossary>,
    #[serde(default)]
    pub tenant_wide: bool,
}

/// Run `f` against the caller's project memory on a blocking thread, so that loading or
/// searching a large memory does not stall other requests.
async fn with_project_tm<T: Send + 'static>(
    state: &AppState,
    auth: &AuthContext,
    project_id: &str,
    f: impl FnOnce(&SqliteTmStore) -> ApiResult<T> + Send + 'static,
) -> ApiResult<T> {
    let db = state.db.clone();
    let tenant_id = auth.tenant_id.clone();
    let project_id = project_id.to_string();
    tokio::task::spawn_blocking(move || db.with_project_tm(&tenant_id, &project_id, f))
        .await
        .map_err(|e| ApiError::Internal(format!("translation memory task failed: {e}")))?
}

/// `POST /api/v1/projects/{id}/tm/entries` — upsert a TM unit inside the caller's tenant.
pub async fn upsert_tm_entry(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(project_id): Path<String>,
    Json(req): Json<UpsertTmEntryRequest>,
) -> ApiResult<(StatusCode, Json<TmEntryRecord>)> {
    auth.require(Role::can_edit_tm, "upsert translation memory entries")?;
    if state
        .db
        .get_project(&auth.tenant_id, &project_id)?
        .is_none()
    {
        return Err(ApiError::NotFound("project not found".to_string()));
    }

    let source_locale = LocaleId::parse(&req.source_locale)?.canonical();
    let target_locale = LocaleId::parse(&req.target_locale)?.canonical();
    let source = match (req.source, req.source_text) {
        (Some(rt), _) => rt,
        (None, Some(txt)) => RichText::plain(txt),
        (None, None) => {
            return Err(ApiError::BadRequest(
                "either source or source_text is required".to_string(),
            ));
        }
    };
    let target = match (req.target, req.target_text) {
        (Some(rt), _) => rt,
        (None, Some(txt)) => RichText::plain(txt),
        (None, None) => {
            return Err(ApiError::BadRequest(
                "either target or target_text is required".to_string(),
            ));
        }
    };

    if source.plain_text().trim().is_empty() || target.plain_text().trim().is_empty() {
        return Err(ApiError::BadRequest(
            "source and target text must not be empty".to_string(),
        ));
    }

    let scope_project = if req.tenant_wide {
        None
    } else {
        Some(project_id.as_str())
    };

    let entry = state.db.upsert_tm_entry(UpsertTmEntryInput {
        id: req.id.as_deref(),
        tenant_id: &auth.tenant_id,
        project_id: scope_project,
        source_locale: &source_locale,
        target_locale: &target_locale,
        source: &source,
        target: &target,
        prev_context: req.prev_context.as_deref(),
        next_context: req.next_context.as_deref(),
        key_context: req.key_context.as_deref(),
        origin: req.origin.unwrap_or(MatchOrigin::Human),
        domain: req.domain.as_deref(),
        created_by: &auth.user_id,
    })?;

    Ok((StatusCode::CREATED, Json(entry)))
}

/// `GET /api/v1/projects/{id}/tm/entries` — list TM entries scoped to caller's tenant + project.
pub async fn list_tm_entries(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(project_id): Path<String>,
    Query(query): Query<ListTmQuery>,
) -> ApiResult<Json<Vec<TmEntryRecord>>> {
    if state
        .db
        .get_project(&auth.tenant_id, &project_id)?
        .is_none()
    {
        return Err(ApiError::NotFound("project not found".to_string()));
    }
    let entries = state.db.list_tm_entries(
        &auth.tenant_id,
        Some(&project_id),
        query.limit.unwrap_or(100),
    )?;
    Ok(Json(entries))
}

/// `DELETE /api/v1/projects/{id}/tm/entries/{entry_id}` — delete a TM entry (Admin/Manager).
pub async fn delete_tm_entry(
    State(state): State<AppState>,
    auth: AuthContext,
    Path((project_id, entry_id)): Path<(String, String)>,
) -> ApiResult<Json<serde_json::Value>> {
    auth.require(
        Role::can_manage_projects,
        "delete translation memory entries",
    )?;
    if state
        .db
        .get_project(&auth.tenant_id, &project_id)?
        .is_none()
    {
        return Err(ApiError::NotFound("project not found".to_string()));
    }
    let deleted = state.db.delete_tm_entry(&auth.tenant_id, &entry_id)?;
    if !deleted {
        return Err(ApiError::NotFound("TM entry not found".to_string()));
    }
    Ok(Json(serde_json::json!({ "deleted": true, "id": entry_id })))
}

/// `POST /api/v1/projects/{id}/tm/import-tmx` — parse TMX 1.4b XML via `bifolio-tm` and store units.
pub async fn import_tmx(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(project_id): Path<String>,
    Json(req): Json<ImportTmxRequest>,
) -> ApiResult<(StatusCode, Json<ImportTmxResponse>)> {
    auth.require(Role::can_manage_projects, "import TMX files")?;
    if state
        .db
        .get_project(&auth.tenant_id, &project_id)?
        .is_none()
    {
        return Err(ApiError::NotFound("project not found".to_string()));
    }
    if req.tmx_xml.trim().is_empty() {
        return Err(ApiError::BadRequest(
            "tmx_xml must not be empty".to_string(),
        ));
    }

    let units = parse_tmx_str(&req.tmx_xml)?;
    let scope_project = if req.tenant_wide {
        None
    } else {
        Some(project_id.as_str())
    };

    let mut imported = 0usize;
    for unit in units {
        let src_loc = unit.source_locale.canonical();
        let trg_loc = unit.target_locale.canonical();
        state.db.upsert_tm_entry(UpsertTmEntryInput {
            id: None,
            tenant_id: &auth.tenant_id,
            project_id: scope_project,
            source_locale: &src_loc,
            target_locale: &trg_loc,
            source: &unit.source,
            target: &unit.target,
            prev_context: unit.prev_context.as_deref(),
            next_context: unit.next_context.as_deref(),
            key_context: unit.key_context.as_deref(),
            origin: unit.origin,
            domain: unit.domain.as_deref(),
            created_by: &auth.user_id,
        })?;
        imported += 1;
    }

    let _ = state.db.append_audit_log(NewAuditLogInput {
        tenant_id: &auth.tenant_id,
        actor_user_id: Some(&auth.user_id),
        actor_email: Some(&auth.email),
        action: "tm.tmx_imported",
        resource_type: "project",
        resource_id: Some(&project_id),
        detail: serde_json::json!({ "imported": imported }),
        ip_addr: None,
    });

    Ok((
        StatusCode::CREATED,
        Json(ImportTmxResponse {
            imported,
            project_id: scope_project.map(ToString::to_string),
        }),
    ))
}

/// `GET /api/v1/projects/{id}/tm/export-tmx` — export tenant+project TM to DTD-valid TMX 1.4b.
pub async fn export_tmx(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(project_id): Path<String>,
) -> ApiResult<Response> {
    let project = state
        .db
        .get_project(&auth.tenant_id, &project_id)?
        .ok_or_else(|| ApiError::NotFound("project not found".to_string()))?;

    let units = state
        .db
        .load_tm_units_for_tenant(&auth.tenant_id, Some(&project_id))?;
    let srclang = LocaleId::parse(&project.source_locale)?;
    let xml = emit_tmx(&units, &srclang);

    let mut resp = (StatusCode::OK, xml).into_response();
    resp.headers_mut().insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/xml; charset=utf-8"),
    );
    resp.headers_mut().insert(
        CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"bifolio-tm.tmx\""),
    );
    Ok(resp)
}

/// `POST /api/v1/projects/{id}/tm/query` — ranked exact (101%/100%) and fuzzy matches via `bifolio-tm`.
pub async fn query_tm(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(project_id): Path<String>,
    Json(req): Json<QueryTmRequest>,
) -> ApiResult<Json<QueryTmResponse>> {
    if state
        .db
        .get_project(&auth.tenant_id, &project_id)?
        .is_none()
    {
        return Err(ApiError::NotFound("project not found".to_string()));
    }

    let source_locale = LocaleId::parse(&req.source_locale)?;
    let target_locale = LocaleId::parse(&req.target_locale)?;
    let source = match (req.source, req.source_text) {
        (Some(rt), _) => rt,
        (None, Some(txt)) => RichText::plain(txt),
        (None, None) => {
            return Err(ApiError::BadRequest(
                "either source or source_text is required".to_string(),
            ));
        }
    };

    let query_plain = source.plain_text();
    let query = TmQuery {
        source,
        source_locale,
        target_locale,
        prev_context: req.prev_context,
        next_context: req.next_context,
        key_context: req.key_context,
        min_score: req.min_score.min(100),
        max_results: req.max_results.clamp(1, 50),
        domain: req.domain,
    };
    let (total_tm_units, matches) = with_project_tm(&state, &auth, &project_id, move |store| {
        Ok((store.count()?, store.query(&query)?))
    })
    .await?;

    Ok(Json(QueryTmResponse {
        query: query_plain,
        total_tm_units,
        matches,
    }))
}

/// `POST /api/v1/projects/{id}/tm/concordance` — substring/token concordance search via `bifolio-tm`.
pub async fn concordance_tm(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(project_id): Path<String>,
    Json(req): Json<ConcordanceRequest>,
) -> ApiResult<Json<Vec<TmUnit>>> {
    if state
        .db
        .get_project(&auth.tenant_id, &project_id)?
        .is_none()
    {
        return Err(ApiError::NotFound("project not found".to_string()));
    }
    if req.term.trim().is_empty() {
        return Err(ApiError::BadRequest("term must not be empty".to_string()));
    }
    let locale = LocaleId::parse(&req.locale)?;
    let hits = with_project_tm(&state, &auth, &project_id, move |store| {
        Ok(store.concordance(req.term.trim(), &locale, req.limit.clamp(1, 100))?)
    })
    .await?;
    Ok(Json(hits))
}

/// `POST /api/v1/projects/{id}/tm/leverage` — full CAT word-count & match-band leverage analysis
/// via `bifolio-tm` over a stored document or inline payload.
pub async fn leverage_tm(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(project_id): Path<String>,
    Json(req): Json<LeverageRequest>,
) -> ApiResult<Json<LeverageReport>> {
    let project = state
        .db
        .get_project(&auth.tenant_id, &project_id)?
        .ok_or_else(|| ApiError::NotFound("project not found".to_string()))?;

    let mut doc = if let Some(ref doc_id) = req.document_id {
        let (_, live_doc) = state
            .db
            .load_live_document(&auth.tenant_id, &project_id, doc_id)?
            .ok_or_else(|| ApiError::NotFound("document not found".to_string()))?;
        live_doc
    } else if let Some(ref content) = req.content {
        let filename = req.filename.as_deref().unwrap_or("inline.xlf");
        let fmt = resolve_source_format(
            req.format.as_deref().unwrap_or("auto"),
            filename,
            Some(content),
        )?;
        MultiFormatCodec.parse(content.as_bytes(), fmt)?
    } else {
        return Err(ApiError::BadRequest(
            "provide either document_id or content for leverage analysis".to_string(),
        ));
    };

    if let Some(ref tl) = req.target_locale {
        doc.target_locale = Some(LocaleId::parse(tl)?);
    } else if doc.target_locale.is_none()
        && let Some(first) = project.target_locales.first()
    {
        doc.target_locale = Some(LocaleId::parse(first)?);
    }

    let min_score = req.min_score.min(100);
    let report = with_project_tm(&state, &auth, &project_id, move |store| {
        Ok(store.leverage(&doc, min_score)?)
    })
    .await?;
    Ok(Json(report))
}

/// `POST /api/v1/projects/{id}/glossaries` — import a TBX v3 or structured JSON glossary.
pub async fn create_glossary(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(project_id): Path<String>,
    Json(req): Json<CreateGlossaryRequest>,
) -> ApiResult<(StatusCode, Json<GlossaryRecord>)> {
    auth.require(Role::can_manage_projects, "create or import glossaries")?;
    if state
        .db
        .get_project(&auth.tenant_id, &project_id)?
        .is_none()
    {
        return Err(ApiError::NotFound("project not found".to_string()));
    }

    let name = req.name.trim();
    if name.is_empty() || name.len() > 160 {
        return Err(ApiError::BadRequest(
            "glossary name must be between 1 and 160 characters".to_string(),
        ));
    }

    let (glossary, raw_tbx) = match (req.tbx_xml.as_deref(), req.glossary) {
        (Some(xml), _) if !xml.trim().is_empty() => (parse_tbx(xml)?, Some(xml)),
        (_, Some(g)) => (g, None),
        _ => {
            return Err(ApiError::BadRequest(
                "provide either tbx_xml or glossary JSON payload".to_string(),
            ));
        }
    };

    let scope_project = if req.tenant_wide {
        None
    } else {
        Some(project_id.as_str())
    };

    let rec = state.db.create_glossary(
        &auth.tenant_id,
        scope_project,
        name,
        raw_tbx,
        &glossary,
        &auth.user_id,
    )?;

    Ok((StatusCode::CREATED, Json(rec)))
}

/// `GET /api/v1/projects/{id}/glossaries` — list tenant/project glossaries.
pub async fn list_glossaries(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(project_id): Path<String>,
) -> ApiResult<Json<Vec<GlossaryRecord>>> {
    if state
        .db
        .get_project(&auth.tenant_id, &project_id)?
        .is_none()
    {
        return Err(ApiError::NotFound("project not found".to_string()));
    }
    let glossaries = state
        .db
        .list_glossaries(&auth.tenant_id, Some(&project_id))?;
    Ok(Json(glossaries))
}
