//! Tenant- and project-scoped WebSocket collaboration hub for live segment edit notifications.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{FromRequestParts, Path, Query, State};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::response::Response;
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::AppState;
use crate::auth::{AuthContext, authenticate_token};
use crate::error::{ApiError, ApiResult};

/// Maximum incoming WebSocket client frame size (16 KiB) to guard against abuse.
const MAX_CLIENT_MSG_BYTES: usize = 16 * 1024;

/// Real-time event broadcast exclusively within `(tenant_id, project_id)`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsEvent {
    pub event_type: String,
    pub tenant_id: String,
    pub project_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub segment_id: Option<String>,
    pub actor_user_id: String,
    pub actor_email: String,
    pub payload: serde_json::Value,
    pub timestamp: String,
}

/// Optional query-string token for browser WebSocket upgrades that cannot set `Authorization`.
#[derive(Debug, Deserialize)]
pub struct WsAuthQuery {
    pub token: Option<String>,
}

/// Client-to-server ephemeral presence/ping payload.
#[derive(Debug, Deserialize)]
struct ClientWsMessage {
    #[serde(rename = "type")]
    kind: String,
    segment_id: Option<String>,
}

type ChannelMap = HashMap<(String, String), broadcast::Sender<WsEvent>>;

/// Broadcast hub maintaining isolated channels keyed by `(tenant_id, project_id)`.
#[derive(Debug, Clone, Default)]
pub struct WsHub {
    channels: Arc<Mutex<ChannelMap>>,
}

impl WsHub {
    /// Create an empty collaboration hub.
    pub fn new() -> Self {
        Self::default()
    }

    /// Subscribe to real-time events for `(tenant_id, project_id)`.
    pub fn subscribe(&self, tenant_id: &str, project_id: &str) -> broadcast::Receiver<WsEvent> {
        let key = (tenant_id.to_string(), project_id.to_string());
        let mut map = self
            .channels
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let tx = map.entry(key).or_insert_with(|| {
            let (tx, _) = broadcast::channel(128);
            tx
        });
        tx.subscribe()
    }

    /// Publish an event strictly to subscribers in `(event.tenant_id, event.project_id)`.
    pub fn publish(&self, event: WsEvent) -> usize {
        let key = (event.tenant_id.clone(), event.project_id.clone());
        let mut map = self
            .channels
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(tx) = map.get(&key) {
            let receivers = tx.send(event).unwrap_or(0);
            if tx.receiver_count() == 0 {
                map.remove(&key);
            }
            receivers
        } else {
            0
        }
    }

    /// Current active subscriber count for a project channel (useful for metrics/tests).
    pub fn subscriber_count(&self, tenant_id: &str, project_id: &str) -> usize {
        let key = (tenant_id.to_string(), project_id.to_string());
        let map = self
            .channels
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        map.get(&key).map_or(0, broadcast::Sender::receiver_count)
    }
}

/// Pre-upgrade extractor that authenticates the caller and verifies project ownership within
/// `auth.tenant_id` **before** Axum runs `WebSocketUpgrade`, guaranteeing `401`/`404` responses
/// even on non-upgraded requests.
#[derive(Debug)]
pub struct WsProjectGuard {
    pub auth: AuthContext,
    pub project_id: String,
}

impl FromRequestParts<AppState> for WsProjectGuard {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> ApiResult<Self> {
        let Path(project_id) = Path::<String>::from_request_parts(parts, state)
            .await
            .map_err(|_| ApiError::BadRequest("missing project id path parameter".to_string()))?;
        let query_token = Query::<WsAuthQuery>::from_request_parts(parts, state)
            .await
            .ok()
            .and_then(|Query(q)| q.token);

        let raw_token = extract_ws_token(parts, query_token.as_deref())?;
        let auth = authenticate_token(state, raw_token)?;

        if state
            .db
            .get_project(&auth.tenant_id, &project_id)?
            .is_none()
        {
            return Err(ApiError::NotFound("project not found".to_string()));
        }

        Ok(Self { auth, project_id })
    }
}

/// `GET /ws/projects/{id}` — authenticated, tenant-scoped WebSocket upgrade endpoint.
///
/// Rejects unauthenticated callers with `401 Unauthorized` and rejects callers from another tenant
/// with `404 Not Found` **before** upgrading the connection.
pub async fn project_ws_handler(
    State(state): State<AppState>,
    guard: WsProjectGuard,
    ws: WebSocketUpgrade,
) -> ApiResult<Response> {
    let hub = state.ws_hub.clone();
    Ok(ws
        .max_message_size(MAX_CLIENT_MSG_BYTES)
        .on_upgrade(move |socket| handle_socket(socket, hub, guard.auth, guard.project_id)))
}

fn extract_ws_token<'a>(parts: &'a Parts, query_token: Option<&'a str>) -> ApiResult<&'a str> {
    if let Some(auth_val) = parts.headers.get(AUTHORIZATION)
        && let Ok(s) = auth_val.to_str()
        && let Some(tok) = s
            .strip_prefix("Bearer ")
            .or_else(|| s.strip_prefix("bearer "))
        && !tok.trim().is_empty()
    {
        return Ok(tok.trim());
    }
    if let Some(tok) = query_token.map(str::trim).filter(|t| !t.is_empty()) {
        return Ok(tok);
    }
    Err(ApiError::Unauthorized(
        "missing WebSocket authentication token".to_string(),
    ))
}

async fn handle_socket(socket: WebSocket, hub: WsHub, auth: AuthContext, project_id: String) {
    let mut rx = hub.subscribe(&auth.tenant_id, &project_id);
    let (mut sender, mut receiver) = socket.split();

    // Notify collaborators that this user joined the project room.
    hub.publish(WsEvent {
        event_type: "presence_joined".to_string(),
        tenant_id: auth.tenant_id.clone(),
        project_id: project_id.clone(),
        document_id: None,
        segment_id: None,
        actor_user_id: auth.user_id.clone(),
        actor_email: auth.email.clone(),
        payload: serde_json::json!({ "role": auth.role }),
        timestamp: Utc::now().to_rfc3339(),
    });

    let send_task = tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(event) => {
                    if let Ok(json) = serde_json::to_string(&event)
                        && sender.send(Message::Text(json.into())).await.is_err()
                    {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    while let Some(Ok(msg)) = receiver.next().await {
        match msg {
            Message::Text(txt) => {
                if txt.len() <= MAX_CLIENT_MSG_BYTES
                    && let Ok(client_msg) = serde_json::from_str::<ClientWsMessage>(&txt)
                    && client_msg.kind == "focus_segment"
                {
                    hub.publish(WsEvent {
                        event_type: "segment_focus".to_string(),
                        tenant_id: auth.tenant_id.clone(),
                        project_id: project_id.clone(),
                        document_id: None,
                        segment_id: client_msg.segment_id,
                        actor_user_id: auth.user_id.clone(),
                        actor_email: auth.email.clone(),
                        payload: serde_json::json!({}),
                        timestamp: Utc::now().to_rfc3339(),
                    });
                }
            }
            Message::Close(_) => break,
            Message::Ping(_) | Message::Pong(_) | Message::Binary(_) => {}
        }
    }

    send_task.abort();
    hub.publish(WsEvent {
        event_type: "presence_left".to_string(),
        tenant_id: auth.tenant_id,
        project_id,
        document_id: None,
        segment_id: None,
        actor_user_id: auth.user_id,
        actor_email: auth.email,
        payload: serde_json::json!({}),
        timestamp: Utc::now().to_rfc3339(),
    });
}
