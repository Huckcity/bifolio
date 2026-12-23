//! Authentication, tenant signup, member RBAC management, and immutable audit log routes.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use bifolio_core::LicenceTier;
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::auth::{
    AuthContext, Role, hash_password, issue_session_token, normalize_email, require_seat,
    verify_password,
};
use crate::db::{AuditLogRecord, NewAuditLogInput, TenantRecord, UserRecord};
use crate::error::{ApiError, ApiResult};

/// Request body for `POST /api/v1/auth/signup`.
#[derive(Debug, Deserialize)]
pub struct SignupRequest {
    pub organization_name: String,
    pub email: String,
    pub display_name: Option<String>,
    pub password: String,
}

/// Request body for `POST /api/v1/auth/login`.
#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

/// Response returned on successful signup or login.
#[derive(Debug, Serialize)]
pub struct AuthResponse {
    pub token: String,
    pub expires_at: i64,
    pub user: UserRecord,
    pub tenant: TenantRecord,
}

/// Response for `GET /api/v1/auth/me`.
#[derive(Debug, Serialize)]
pub struct MeResponse {
    pub user: UserRecord,
    pub tenant: TenantRecord,
    pub seats_used: u32,
    pub seat_limit: u32,
    pub max_segments_per_file: Option<usize>,
}

/// Request body for `POST /api/v1/auth/members` (Admin-only).
#[derive(Debug, Deserialize)]
pub struct CreateMemberRequest {
    pub email: String,
    pub display_name: Option<String>,
    pub password: String,
    pub role: Role,
}

/// Request body for `PATCH /api/v1/auth/members/{user_id}` (Admin-only).
#[derive(Debug, Deserialize)]
pub struct UpdateMemberRequest {
    pub role: Option<Role>,
    pub active: Option<bool>,
}

/// Query parameters for `GET /api/v1/audit-logs`.
#[derive(Debug, Deserialize)]
pub struct AuditLogQuery {
    pub limit: Option<usize>,
}

/// `POST /api/v1/auth/signup` — create a new tenant organization and Admin user.
pub async fn signup(
    State(state): State<AppState>,
    Json(req): Json<SignupRequest>,
) -> ApiResult<(StatusCode, Json<AuthResponse>)> {
    let org_name = req.organization_name.trim();
    if org_name.len() < 2 || org_name.len() > 120 {
        return Err(ApiError::BadRequest(
            "organization_name must be between 2 and 120 characters".to_string(),
        ));
    }
    let email = normalize_email(&req.email)?;
    let display_name = req
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| email.split('@').next().unwrap_or("Admin"));

    if display_name.len() > 120 {
        return Err(ApiError::BadRequest(
            "display_name must be at most 120 characters".to_string(),
        ));
    }

    let password_hash = hash_password(&req.password, state.config.pbkdf2_iterations)?;
    let (tenant, user) = state.db.create_tenant_with_admin(
        org_name,
        &email,
        display_name,
        &password_hash,
        LicenceTier::Free,
    )?;

    let (token, claims) = issue_session_token(
        &user.id,
        &tenant.id,
        &user.email,
        user.role,
        &state.config.token_secret,
        state.config.token_ttl_secs,
    )?;

    let _ = state.db.append_audit_log(NewAuditLogInput {
        tenant_id: &tenant.id,
        actor_user_id: Some(&user.id),
        actor_email: Some(&user.email),
        action: "auth.signup",
        resource_type: "tenant",
        resource_id: Some(&tenant.id),
        detail: serde_json::json!({ "plan": tenant.plan }),
        ip_addr: None,
    });

    Ok((
        StatusCode::CREATED,
        Json(AuthResponse {
            token,
            expires_at: claims.exp,
            user,
            tenant,
        }),
    ))
}

/// `POST /api/v1/auth/login` — verify email + salted PBKDF2 password and issue a signed token.
pub async fn login(
    State(state): State<AppState>,
    Json(req): Json<LoginRequest>,
) -> ApiResult<Json<AuthResponse>> {
    let email = normalize_email(&req.email)?;
    let user = state
        .db
        .get_user_by_email(&email)?
        .ok_or_else(|| ApiError::Unauthorized("invalid email or password".to_string()))?;

    if !user.active || !verify_password(&req.password, &user.password_hash) {
        return Err(ApiError::Unauthorized(
            "invalid email or password".to_string(),
        ));
    }

    require_seat(&state, &user)?;

    let tenant = state
        .db
        .get_tenant(&user.tenant_id)?
        .ok_or_else(|| ApiError::Unauthorized("tenant not found".to_string()))?;

    let (token, claims) = issue_session_token(
        &user.id,
        &tenant.id,
        &user.email,
        user.role,
        &state.config.token_secret,
        state.config.token_ttl_secs,
    )?;

    let _ = state.db.append_audit_log(NewAuditLogInput {
        tenant_id: &tenant.id,
        actor_user_id: Some(&user.id),
        actor_email: Some(&user.email),
        action: "auth.login",
        resource_type: "user",
        resource_id: Some(&user.id),
        detail: serde_json::json!({ "role": user.role }),
        ip_addr: None,
    });

    Ok(Json(AuthResponse {
        token,
        expires_at: claims.exp,
        user,
        tenant,
    }))
}

/// `POST /api/v1/auth/logout` — revoke the caller's current bearer token JTI.
pub async fn logout(
    State(state): State<AppState>,
    auth: AuthContext,
) -> ApiResult<Json<serde_json::Value>> {
    state
        .db
        .revoke_token(&auth.token_jti, &auth.tenant_id, auth.token_exp)?;

    let _ = state.db.append_audit_log(NewAuditLogInput {
        tenant_id: &auth.tenant_id,
        actor_user_id: Some(&auth.user_id),
        actor_email: Some(&auth.email),
        action: "auth.logout",
        resource_type: "session",
        resource_id: Some(&auth.token_jti),
        detail: serde_json::json!({}),
        ip_addr: None,
    });

    Ok(Json(serde_json::json!({ "ok": true })))
}

/// `GET /api/v1/auth/me` — inspect authenticated user, tenant, and active quotas.
pub async fn me(State(state): State<AppState>, auth: AuthContext) -> ApiResult<Json<MeResponse>> {
    let user = state
        .db
        .get_user_by_id(&auth.tenant_id, &auth.user_id)?
        .ok_or_else(|| ApiError::Unauthorized("account not found".to_string()))?;
    let tenant = state
        .db
        .get_tenant(&auth.tenant_id)?
        .ok_or_else(|| ApiError::NotFound("tenant not found".to_string()))?;
    let seats_used = state.db.count_active_members(&auth.tenant_id)?;
    let max_segments_per_file = tenant.plan.max_segments_per_file();

    Ok(Json(MeResponse {
        seat_limit: tenant.seat_limit,
        seats_used,
        max_segments_per_file,
        user,
        tenant,
    }))
}

/// `POST /api/v1/auth/members` — Admin-only creation of a member inside the caller's tenant.
/// Enforces tenant seat quota based on subscription tier.
pub async fn create_member(
    State(state): State<AppState>,
    auth: AuthContext,
    Json(req): Json<CreateMemberRequest>,
) -> ApiResult<(StatusCode, Json<UserRecord>)> {
    auth.require(Role::can_manage_members, "invite or create members")?;

    let tenant = state
        .db
        .get_tenant(&auth.tenant_id)?
        .ok_or_else(|| ApiError::NotFound("tenant not found".to_string()))?;
    let active_members = state.db.count_active_members(&auth.tenant_id)?;
    if active_members >= tenant.seat_limit {
        return Err(ApiError::QuotaExceeded(format!(
            "seat quota reached ({active_members}/{}) on {:?} plan; upgrade plan to add more members",
            tenant.seat_limit, tenant.plan
        )));
    }

    let email = normalize_email(&req.email)?;
    let display_name = req
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| email.split('@').next().unwrap_or("Member"));
    let password_hash = hash_password(&req.password, state.config.pbkdf2_iterations)?;

    let member = state.db.create_member(
        &auth.tenant_id,
        &email,
        display_name,
        &password_hash,
        req.role,
    )?;

    let _ = state.db.append_audit_log(NewAuditLogInput {
        tenant_id: &auth.tenant_id,
        actor_user_id: Some(&auth.user_id),
        actor_email: Some(&auth.email),
        action: "member.created",
        resource_type: "user",
        resource_id: Some(&member.id),
        detail: serde_json::json!({ "email": member.email, "role": member.role }),
        ip_addr: None,
    });

    Ok((StatusCode::CREATED, Json(member)))
}

/// `GET /api/v1/auth/members` — list members of the caller's tenant (Admin/Manager only).
pub async fn list_members(
    State(state): State<AppState>,
    auth: AuthContext,
) -> ApiResult<Json<Vec<UserRecord>>> {
    auth.require(Role::can_view_audit_logs, "list tenant members")?;
    let members = state.db.list_members(&auth.tenant_id)?;
    Ok(Json(members))
}

/// `PATCH /api/v1/auth/members/{user_id}` — update member role or active status (Admin-only).
pub async fn update_member(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(user_id): Path<String>,
    Json(req): Json<UpdateMemberRequest>,
) -> ApiResult<Json<UserRecord>> {
    auth.require(Role::can_manage_members, "update member role or status")?;
    if user_id == auth.user_id && req.active == Some(false) {
        return Err(ApiError::BadRequest(
            "admins cannot deactivate their own account".to_string(),
        ));
    }

    let updated = state
        .db
        .update_member(&auth.tenant_id, &user_id, req.role, req.active)?;

    let _ = state.db.append_audit_log(NewAuditLogInput {
        tenant_id: &auth.tenant_id,
        actor_user_id: Some(&auth.user_id),
        actor_email: Some(&auth.email),
        action: "member.updated",
        resource_type: "user",
        resource_id: Some(&updated.id),
        detail: serde_json::json!({ "role": updated.role, "active": updated.active }),
        ip_addr: None,
    });

    Ok(Json(updated))
}

/// `GET /api/v1/audit-logs` — view immutable tenant audit logs (Admin/Manager only).
pub async fn list_audit_logs(
    State(state): State<AppState>,
    auth: AuthContext,
    Query(query): Query<AuditLogQuery>,
) -> ApiResult<Json<Vec<AuditLogRecord>>> {
    auth.require(Role::can_view_audit_logs, "view tenant audit logs")?;
    let logs = state
        .db
        .list_audit_logs(&auth.tenant_id, query.limit.unwrap_or(100))?;
    Ok(Json(logs))
}
