//! Multi-tenant project CRUD and statistics routes.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use bifolio_core::LocaleId;
use serde::Deserialize;

use crate::AppState;
use crate::auth::{AuthContext, Role};
use crate::db::{NewAuditLogInput, ProjectRecord, ProjectStats};
use crate::error::{ApiError, ApiResult};

/// Request body for `POST /api/v1/projects`.
#[derive(Debug, Deserialize)]
pub struct CreateProjectRequest {
    pub name: String,
    pub description: Option<String>,
    pub source_locale: String,
    #[serde(default)]
    pub target_locales: Vec<String>,
}

/// Request body for `PATCH /api/v1/projects/{id}`.
#[derive(Debug, Deserialize)]
pub struct UpdateProjectRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub target_locales: Option<Vec<String>>,
}

/// `POST /api/v1/projects` — create a project within the authenticated tenant (Admin/Manager).
pub async fn create_project(
    State(state): State<AppState>,
    auth: AuthContext,
    Json(req): Json<CreateProjectRequest>,
) -> ApiResult<(StatusCode, Json<ProjectRecord>)> {
    auth.require(Role::can_manage_projects, "create projects")?;

    let name = req.name.trim();
    if name.len() < 2 || name.len() > 120 {
        return Err(ApiError::BadRequest(
            "project name must be between 2 and 120 characters".to_string(),
        ));
    }

    let source_locale = LocaleId::parse(&req.source_locale)?.canonical();
    let mut target_locales = Vec::with_capacity(req.target_locales.len());
    for raw in &req.target_locales {
        target_locales.push(LocaleId::parse(raw)?.canonical());
    }

    let project = state.db.create_project(
        &auth.tenant_id,
        name,
        req.description.as_deref().map(str::trim),
        &source_locale,
        &target_locales,
        &auth.user_id,
    )?;

    let _ = state.db.append_audit_log(NewAuditLogInput {
        tenant_id: &auth.tenant_id,
        actor_user_id: Some(&auth.user_id),
        actor_email: Some(&auth.email),
        action: "project.created",
        resource_type: "project",
        resource_id: Some(&project.id),
        detail: serde_json::json!({
            "name": project.name,
            "source_locale": project.source_locale,
            "target_locales": project.target_locales,
        }),
        ip_addr: None,
    });

    Ok((StatusCode::CREATED, Json(project)))
}

/// `GET /api/v1/projects` — list projects belonging strictly to the caller's tenant.
pub async fn list_projects(
    State(state): State<AppState>,
    auth: AuthContext,
) -> ApiResult<Json<Vec<ProjectRecord>>> {
    let projects = state.db.list_projects(&auth.tenant_id)?;
    Ok(Json(projects))
}

/// `GET /api/v1/projects/{id}` — fetch a project only if owned by the caller's tenant.
pub async fn get_project(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(project_id): Path<String>,
) -> ApiResult<Json<ProjectRecord>> {
    let project = state
        .db
        .get_project(&auth.tenant_id, &project_id)?
        .ok_or_else(|| ApiError::NotFound("project not found".to_string()))?;
    Ok(Json(project))
}

/// `PATCH /api/v1/projects/{id}` — update a project owned by the caller's tenant (Admin/Manager).
pub async fn update_project(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(project_id): Path<String>,
    Json(req): Json<UpdateProjectRequest>,
) -> ApiResult<Json<ProjectRecord>> {
    auth.require(Role::can_manage_projects, "update projects")?;

    if let Some(ref name) = req.name {
        let trimmed = name.trim();
        if trimmed.len() < 2 || trimmed.len() > 120 {
            return Err(ApiError::BadRequest(
                "project name must be between 2 and 120 characters".to_string(),
            ));
        }
    }

    let validated_targets = match req.target_locales {
        Some(list) => {
            let mut parsed = Vec::with_capacity(list.len());
            for raw in &list {
                parsed.push(LocaleId::parse(raw)?.canonical());
            }
            Some(parsed)
        }
        None => None,
    };

    let updated = state.db.update_project(
        &auth.tenant_id,
        &project_id,
        req.name.as_deref().map(str::trim),
        req.description.as_deref().map(|d| Some(d.trim())),
        validated_targets.as_deref(),
    )?;

    let _ = state.db.append_audit_log(NewAuditLogInput {
        tenant_id: &auth.tenant_id,
        actor_user_id: Some(&auth.user_id),
        actor_email: Some(&auth.email),
        action: "project.updated",
        resource_type: "project",
        resource_id: Some(&updated.id),
        detail: serde_json::json!({ "name": updated.name }),
        ip_addr: None,
    });

    Ok(Json(updated))
}

/// `DELETE /api/v1/projects/{id}` — permanently delete a project (Admin only).
pub async fn delete_project(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(project_id): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    auth.require(Role::can_delete_project, "delete projects")?;

    let deleted = state.db.delete_project(&auth.tenant_id, &project_id)?;
    if !deleted {
        return Err(ApiError::NotFound("project not found".to_string()));
    }

    let _ = state.db.append_audit_log(NewAuditLogInput {
        tenant_id: &auth.tenant_id,
        actor_user_id: Some(&auth.user_id),
        actor_email: Some(&auth.email),
        action: "project.deleted",
        resource_type: "project",
        resource_id: Some(&project_id),
        detail: serde_json::json!({}),
        ip_addr: None,
    });

    Ok(Json(
        serde_json::json!({ "deleted": true, "id": project_id }),
    ))
}

/// `GET /api/v1/projects/{id}/stats` — aggregate document, segment, TM, and LQA statistics.
pub async fn project_stats(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(project_id): Path<String>,
) -> ApiResult<Json<ProjectStats>> {
    if state
        .db
        .get_project(&auth.tenant_id, &project_id)?
        .is_none()
    {
        return Err(ApiError::NotFound("project not found".to_string()));
    }
    let stats = state.db.project_stats(&auth.tenant_id, &project_id)?;
    Ok(Json(stats))
}
