//! HTTP & WebSocket route registration and middleware assembly.

pub mod auth;
pub mod billing;
pub mod documents;
pub mod lqa;
pub mod projects;
pub mod tm;

use axum::extract::DefaultBodyLimit;
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router, middleware};
use chrono::Utc;

use crate::AppState;
use crate::rate_limit::{cors_middleware, rate_limit_middleware, security_headers_middleware};
use crate::static_files::serve_spa_request;
use crate::ws::project_ws_handler;

/// `GET /health` — lightweight liveness probe.
async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "status": "ok",
        "service": "bifolio-server",
        "version": env!("CARGO_PKG_VERSION"),
        "timestamp": Utc::now().to_rfc3339(),
    }))
}

/// Construct the full Axum `Router` with API v1 routes, tenant-scoped WebSocket endpoint,
/// request body size limits, token-bucket rate limiting, and security response headers.
pub fn build_router(state: AppState) -> Router {
    let max_body = state.config.max_body_bytes;
    let static_dir = state.config.static_dir.clone();

    let mut router = Router::new()
        // Health check
        .route("/health", get(health))
        // Auth, RBAC members & immutable audit logs
        .route("/api/v1/auth/signup", post(auth::signup))
        .route("/api/v1/auth/login", post(auth::login))
        .route("/api/v1/auth/logout", post(auth::logout))
        .route("/api/v1/auth/me", get(auth::me))
        .route(
            "/api/v1/auth/members",
            get(auth::list_members).post(auth::create_member),
        )
        .route("/api/v1/auth/members/{user_id}", patch(auth::update_member))
        .route("/api/v1/audit-logs", get(auth::list_audit_logs))
        // Projects
        .route(
            "/api/v1/projects",
            get(projects::list_projects).post(projects::create_project),
        )
        .route(
            "/api/v1/projects/{id}",
            get(projects::get_project)
                .patch(projects::update_project)
                .delete(projects::delete_project),
        )
        .route("/api/v1/projects/{id}/stats", get(projects::project_stats))
        // Documents, Segments, Revisions, Comments & ICU inspection
        .route(
            "/api/v1/projects/{id}/documents/import",
            post(documents::import_document),
        )
        .route(
            "/api/v1/projects/{id}/documents",
            get(documents::list_documents),
        )
        .route(
            "/api/v1/projects/{id}/documents/{doc_id}",
            get(documents::get_document).delete(documents::delete_document),
        )
        .route(
            "/api/v1/projects/{id}/documents/{doc_id}/export",
            get(documents::export_document),
        )
        .route(
            "/api/v1/projects/{id}/documents/{doc_id}/segments",
            get(documents::list_segments),
        )
        .route(
            "/api/v1/projects/{id}/segments/{seg_id}",
            get(documents::get_segment).patch(documents::update_segment),
        )
        .route(
            "/api/v1/projects/{id}/segments/{seg_id}/revisions",
            get(documents::list_segment_revisions),
        )
        .route(
            "/api/v1/projects/{id}/segments/{seg_id}/comments",
            post(documents::add_segment_comment),
        )
        .route(
            "/api/v1/projects/{id}/segments/{seg_id}/icu",
            get(documents::inspect_segment_icu),
        )
        // Translation Memory & Glossaries (`bifolio-tm`)
        .route(
            "/api/v1/projects/{id}/tm/entries",
            get(tm::list_tm_entries).post(tm::upsert_tm_entry),
        )
        .route(
            "/api/v1/projects/{id}/tm/entries/{entry_id}",
            delete(tm::delete_tm_entry),
        )
        .route("/api/v1/projects/{id}/tm/import-tmx", post(tm::import_tmx))
        .route("/api/v1/projects/{id}/tm/export-tmx", get(tm::export_tmx))
        .route("/api/v1/projects/{id}/tm/query", post(tm::query_tm))
        .route(
            "/api/v1/projects/{id}/tm/concordance",
            post(tm::concordance_tm),
        )
        .route("/api/v1/projects/{id}/tm/leverage", post(tm::leverage_tm))
        .route(
            "/api/v1/projects/{id}/glossaries",
            get(tm::list_glossaries).post(tm::create_glossary),
        )
        // LQA (`bifolio-lqa`) — MQM + SARIF 2.1.0
        .route(
            "/api/v1/projects/{id}/documents/{doc_id}/lqa",
            get(lqa::list_document_lqa_runs).post(lqa::run_document_lqa),
        )
        .route(
            "/api/v1/projects/{id}/lqa/{run_id}/sarif",
            get(lqa::get_lqa_sarif),
        )
        // Billing, Ed25519 Licences & Stripe Webhooks
        .route(
            "/api/v1/billing/subscription",
            get(billing::get_subscription),
        )
        .route("/api/v1/billing/licence", post(billing::apply_licence))
        .route("/api/v1/billing/webhook", post(billing::stripe_webhook))
        // Authenticated, Tenant-Scoped WebSocket Collaboration
        .route("/ws/projects/{id}", get(project_ws_handler));

    if let Some(dir) = static_dir {
        router = router.fallback(move |req| {
            let root = dir.clone();
            async move { serve_spa_request(root, req).await }
        });
    }

    // Hardening layers (applied inside-out: body limit -> rate limiter -> CORS -> security headers)
    router
        .layer(DefaultBodyLimit::max(max_body))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            rate_limit_middleware,
        ))
        .layer(middleware::from_fn(cors_middleware))
        .layer(middleware::from_fn(security_headers_middleware))
        .with_state(state)
}
