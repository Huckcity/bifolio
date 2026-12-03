//! Static SPA asset serving with strict path-traversal containment, MIME mapping
//! (including `application/wasm`), prerendered route resolution, and API/WS boundary protection.

use std::path::{Component, Path, PathBuf};

use axum::body::Body;
use axum::extract::Request;
use axum::http::header::{CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE};
use axum::http::{HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::error::ApiError;

/// Serve a static asset or SPA HTML route from `static_dir` while strictly refusing to
/// mask `/api/*` or `/ws/*` routes or escape `static_dir` via traversal or symlinks.
pub async fn serve_spa_request(static_dir: PathBuf, req: Request) -> Response {
    let raw_path = req.uri().path();

    // Never mask API or WebSocket namespaces with SPA HTML fallback.
    if raw_path == "/api"
        || raw_path.starts_with("/api/")
        || raw_path == "/ws"
        || raw_path.starts_with("/ws/")
    {
        return ApiError::NotFound("route not found".to_string()).into_response();
    }

    let method = req.method().clone();
    if method != Method::GET && method != Method::HEAD {
        return (StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed").into_response();
    }

    let Ok(canonical_root) = tokio::fs::canonicalize(&static_dir).await else {
        tracing::error!(dir = %static_dir.display(), "configured static_dir does not exist");
        return ApiError::NotFound("static asset directory not found".to_string()).into_response();
    };

    let rel = match sanitize_relative_path(raw_path) {
        Some(r) => r,
        None => {
            return ApiError::BadRequest("invalid static asset path".to_string()).into_response();
        }
    };

    let resolved = resolve_candidate_file(&canonical_root, &rel).await;
    let Some(target_path) = resolved else {
        return (StatusCode::NOT_FOUND, "Not Found").into_response();
    };

    let Ok(canonical_target) = tokio::fs::canonicalize(&target_path).await else {
        return (StatusCode::NOT_FOUND, "Not Found").into_response();
    };

    // Defense in depth: guarantee canonicalized path stays inside canonical static_dir.
    if !canonical_target.starts_with(&canonical_root) {
        return ApiError::Forbidden("access outside static_dir is forbidden".to_string())
            .into_response();
    }

    let Ok(bytes) = tokio::fs::read(&canonical_target).await else {
        return (StatusCode::NOT_FOUND, "Not Found").into_response();
    };

    let content_type = mime_for_path(&canonical_target);
    let cache_control = cache_control_for(&rel, &canonical_target);
    let content_len = bytes.len();

    let body = if method == Method::HEAD {
        Body::empty()
    } else {
        Body::from(bytes)
    };

    let mut resp = Response::new(body);
    *resp.status_mut() = StatusCode::OK;
    resp.headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
    resp.headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static(cache_control));
    if let Ok(len_val) = HeaderValue::from_str(&content_len.to_string()) {
        resp.headers_mut().insert(CONTENT_LENGTH, len_val);
    }
    resp
}

fn sanitize_relative_path(raw_path: &str) -> Option<PathBuf> {
    if raw_path.contains('\0') || raw_path.contains('\\') {
        return None;
    }
    let trimmed = raw_path.trim_start_matches('/');
    let mut out = PathBuf::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(seg) => out.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(out)
}

async fn resolve_candidate_file(root: &Path, rel: &Path) -> Option<PathBuf> {
    if rel.as_os_str().is_empty() {
        let index = root.join("index.html");
        return is_regular_file(&index).await.then_some(index);
    }

    let direct = root.join(rel);
    if is_regular_file(&direct).await {
        return Some(direct);
    }

    // Prerendered MPA/SPA routes such as `/tms` -> `web/dist/tms/index.html`
    let nested_index = direct.join("index.html");
    if is_regular_file(&nested_index).await {
        return Some(nested_index);
    }

    // Do not serve HTML for missing asset requests with an explicit file extension.
    if rel
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| name.contains('.'))
    {
        return None;
    }

    // SPA client-side route fallback
    let fallback_index = root.join("index.html");
    is_regular_file(&fallback_index)
        .await
        .then_some(fallback_index)
}

async fn is_regular_file(path: &Path) -> bool {
    tokio::fs::metadata(path)
        .await
        .map(|m| m.is_file())
        .unwrap_or(false)
}

/// Map file extension to exact MIME type (explicitly including `application/wasm`).
pub fn mime_for_path(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("json" | "map") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("xml") => "application/xml; charset=utf-8",
        Some("txt") => "text/plain; charset=utf-8",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        _ => "application/octet-stream",
    }
}

fn cache_control_for(rel: &Path, resolved: &Path) -> &'static str {
    if rel
        .components()
        .next()
        .is_some_and(|c| c == Component::Normal("assets".as_ref()))
    {
        return "public, max-age=31536000, immutable";
    }
    if resolved
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"))
    {
        return "no-cache";
    }
    "public, max-age=3600"
}
