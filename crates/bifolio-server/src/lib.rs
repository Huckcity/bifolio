//! # bifolio-server
//!
//! Single-binary, multi-tenant Axum + SQLite WAL Translation Management System (TMS) &
//! Web CAT Workbench server for **Bifolio**.
//!
//! Integrates directly with all core Bifolio engines:
//! - `bifolio-format` (lossless skeleton-preserving import & export)
//! - `bifolio-srx` (LISA SRX 2.0 sentence segmentation)
//! - `bifolio-icu` (ICU MessageFormat 1 & 2, CLDR 49 plurals, placeholders, pseudo-L10n)
//! - `bifolio-tm` (SQLite + trigram/Myers fuzzy TM, concordance, leverage, TMX 1.4b, TBX v3)
//! - `bifolio-lqa` (44 deterministic LQA checks, MQM score, SARIF 2.1.0)
//! - `bifolio-licence` (offline Ed25519 licence key verification & tier gating)

pub mod auth;
pub mod config;
pub mod db;
pub mod error;
pub mod rate_limit;
pub mod routes;
pub mod static_files;
mod tm_cache;
pub mod ws;

use std::sync::Arc;

use axum::Router;
use tokio::net::TcpListener;

use crate::config::ServerConfig;
use crate::db::Database;
use crate::error::{ApiError, ApiResult};
use crate::rate_limit::RateLimiter;
use crate::ws::WsHub;

/// Shared application state injected into Axum handlers and middleware.
#[derive(Debug, Clone)]
pub struct AppState {
    pub config: Arc<ServerConfig>,
    pub db: Database,
    pub rate_limiter: RateLimiter,
    pub ws_hub: WsHub,
}

impl AppState {
    /// Initialize `AppState` from `ServerConfig`, opening the configured SQLite WAL database
    /// (or an in-memory store when `db_path` is `None`) and validating the Stripe live-key guard.
    pub fn from_config(config: ServerConfig) -> ApiResult<Self> {
        config
            .validate_stripe_guard()
            .map_err(ApiError::Forbidden)?;

        let db = match &config.db_path {
            Some(path) => {
                if let Some(parent) = path.parent()
                    && !parent.as_os_str().is_empty()
                {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| ApiError::Internal(format!("create db dir failed: {e}")))?;
                }
                Database::open(path)?
            }
            None => Database::open_in_memory()?,
        };

        let rate_limiter = RateLimiter::new(config.rate_limit.clone());
        Ok(Self {
            config: Arc::new(config),
            db,
            rate_limiter,
            ws_hub: WsHub::new(),
        })
    }
}

/// Build the configured Axum `Router` for serving HTTP/WebSocket traffic or testing via `oneshot`.
pub fn build_router(state: AppState) -> Router {
    routes::build_router(state)
}

/// Bind `config.bind_addr` and serve the multi-tenant TMS server until Ctrl-C shutdown.
pub async fn serve(config: ServerConfig) -> ApiResult<()> {
    let bind_addr = config.bind_addr;
    let state_static_dir_display = config.static_dir.clone();
    let state = AppState::from_config(config)?;
    let router = build_router(state);

    let listener = TcpListener::bind(bind_addr)
        .await
        .map_err(|e| ApiError::Internal(format!("failed to bind {bind_addr}: {e}")))?;
    let local_addr = listener
        .local_addr()
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    tracing::info!(
        addr = %local_addr,
        static_dir = ?state_static_dir_display,
        "bifolio-server listening"
    );

    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .map_err(|e| ApiError::Internal(format!("server error: {e}")))?;
    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutdown signal received, draining bifolio-server");
}
