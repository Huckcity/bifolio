//! Comprehensive integration, security, cross-tenant isolation, RBAC, rate-limiting,
//! engine pipeline, WebSocket, and Stripe webhook test suite for `bifolio-server`.

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64_STD;
use bifolio_server::auth::{Role, TokenClaims, sign_session_token};
use bifolio_server::config::{RateLimitConfig, ServerConfig};
use bifolio_server::routes::billing::compute_stripe_signature_header;
use bifolio_server::{AppState, build_router};
use chrono::Utc;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tower::ServiceExt;

const SAMPLE_XLIFF21: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="2.1" xmlns="urn:oasis:names:tc:xliff:document:2.0" srcLang="en-US" trgLang="de-DE">
  <file id="f1" original="ui/messages.xlf">
    <unit id="u1">
      <segment id="s1">
        <source>Save changes to {fileName}</source>
        <target></target>
      </segment>
    </unit>
    <unit id="u2">
      <segment id="s2">
        <source>Delete project permanently?</source>
        <target>Projekt dauerhaft löschen?</target>
      </segment>
    </unit>
  </file>
</xliff>"#;

const SAMPLE_TMX: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE tmx SYSTEM "tmx14.dtd">
<tmx version="1.4">
  <header creationtool="Bifolio" creationtoolversion="0.1" datatype="PlainText" segtype="sentence" adminlang="en-US" srclang="en-US" o-tmf="Bifolio"/>
  <body>
    <tu tuid="tu-1">
      <tuv xml:lang="en-US"><seg>Save changes to {fileName}</seg></tuv>
      <tuv xml:lang="de-DE"><seg>Änderungen an {fileName} speichern</seg></tuv>
    </tu>
    <tu tuid="tu-2">
      <tuv xml:lang="en-US"><seg>Open localization dashboard</seg></tuv>
      <tuv xml:lang="de-DE"><seg>Lokalisierungs-Dashboard öffnen</seg></tuv>
    </tu>
  </body>
</tmx>"#;

const SAMPLE_TBX: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<tbx style="dca" type="TBX-Basic" xml:lang="en-US" xmlns="urn:iso:std:iso:30042:ed-2">
  <tbxHeader><fileDesc><titleStmt><title>Product Terms</title></titleStmt></fileDesc></tbxHeader>
  <text><body>
    <conceptEntry id="c1">
      <langSec xml:lang="en-US"><termSec><term>workspace</term></termSec></langSec>
      <langSec xml:lang="de-DE">
        <termSec><term>Arbeitsbereich</term></termSec>
        <termSec><term>Raum</term><termNote type="administrativeStatus">notRecommendedTerm-admn-sts</termNote></termSec>
      </langSec>
    </conceptEntry>
  </body></text>
</tbx>"#;

fn make_app() -> (AppState, Router) {
    let state = AppState::from_config(ServerConfig::for_tests()).expect("init test AppState");
    let router = build_router(state.clone());
    (state, router)
}

fn make_app_with_config(cfg: ServerConfig) -> (AppState, Router) {
    let state = AppState::from_config(cfg).expect("init configured AppState");
    let router = build_router(state.clone());
    (state, router)
}

async fn send_json(
    app: &Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, axum::http::HeaderMap, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(tok) = token {
        builder = builder.header("authorization", format!("Bearer {tok}"));
    }
    let req = match body {
        Some(v) => builder
            .header("content-type", "application/json")
            .body(Body::from(v.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };

    let resp = app.clone().oneshot(req).await.expect("oneshot request");
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let json = serde_json::from_slice::<Value>(&bytes)
        .unwrap_or_else(|_| json!({ "_raw": String::from_utf8_lossy(&bytes).to_string() }));
    (status, headers, json)
}

async fn send_raw(
    app: &Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    extra_headers: &[(&str, &str)],
    body: Vec<u8>,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(tok) = token {
        builder = builder.header("authorization", format!("Bearer {tok}"));
    }
    for (k, v) in extra_headers {
        builder = builder.header(*k, *v);
    }
    let req = builder.body(Body::from(body)).unwrap();
    let resp = app.clone().oneshot(req).await.expect("oneshot raw request");
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = resp
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
    (status, headers, bytes)
}

struct SignedUpTenant {
    token: String,
    tenant_id: String,
    user_id: String,
}

async fn signup_tenant(app: &Router, org: &str, email: &str) -> SignedUpTenant {
    let (status, _, body) = send_json(
        app,
        Method::POST,
        "/api/v1/auth/signup",
        None,
        Some(json!({
            "organization_name": org,
            "email": email,
            "display_name": "Org Admin",
            "password": "StrongPassword!2026"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "signup failed: {body}");
    SignedUpTenant {
        token: body["token"].as_str().unwrap().to_string(),
        tenant_id: body["tenant"]["id"].as_str().unwrap().to_string(),
        user_id: body["user"]["id"].as_str().unwrap().to_string(),
    }
}

async fn upgrade_tenant_via_webhook(
    app: &Router,
    tenant_id: &str,
    plan: &str,
    seats: u32,
    event_id: &str,
) {
    let secret = ServerConfig::for_tests().stripe_webhook_secret.unwrap();
    let payload = json!({
        "id": event_id,
        "type": "checkout.session.completed",
        "livemode": false,
        "data": {
            "object": {
                "id": format!("cs_test_{event_id}"),
                "customer": format!("cus_test_{tenant_id}"),
                "subscription": format!("sub_test_{tenant_id}"),
                "status": "active",
                "metadata": {
                    "tenant_id": tenant_id,
                    "plan": plan,
                    "seats": seats.to_string()
                }
            }
        }
    })
    .to_string();
    let sig = compute_stripe_signature_header(&secret, Utc::now().timestamp(), payload.as_bytes());
    let (status, _, bytes) = send_raw(
        app,
        Method::POST,
        "/api/v1/billing/webhook",
        None,
        &[
            ("content-type", "application/json"),
            ("stripe-signature", &sig),
        ],
        payload.into_bytes(),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "webhook upgrade failed: {}",
        String::from_utf8_lossy(&bytes)
    );
}

async fn create_project(app: &Router, token: &str, name: &str) -> String {
    let (status, _, body) = send_json(
        app,
        Method::POST,
        "/api/v1/projects",
        Some(token),
        Some(json!({
            "name": name,
            "description": "Integration test project",
            "source_locale": "en-US",
            "target_locales": ["de-DE", "fr-FR"]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create project failed: {body}");
    body["id"].as_str().unwrap().to_string()
}

// ===========================================================================
// 1. Health & Security Headers
// ===========================================================================

#[tokio::test]
async fn health_endpoint_and_security_headers() {
    let (_, app) = make_app();
    let (status, headers, body) = send_json(&app, Method::GET, "/health", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
    assert_eq!(body["service"], "bifolio-server");
    assert_eq!(headers.get("x-content-type-options").unwrap(), "nosniff");
    assert_eq!(headers.get("x-frame-options").unwrap(), "DENY");
    assert!(headers.get("referrer-policy").is_some());
    assert!(headers.get("content-security-policy").is_some());
    assert!(headers.get("x-request-id").is_some());
}

// ===========================================================================
// 2. Authentication & Session Token Tests
// ===========================================================================

#[tokio::test]
async fn auth_signup_login_me_and_logout_revocation() {
    let (_, app) = make_app();
    let t = signup_tenant(&app, "Acme Localization", "admin@acme.test").await;

    let (status, _, me_body) =
        send_json(&app, Method::GET, "/api/v1/auth/me", Some(&t.token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me_body["user"]["id"], t.user_id);
    assert_eq!(me_body["tenant"]["id"], t.tenant_id);
    assert_eq!(me_body["seats_used"], 1);
    assert_eq!(me_body["seat_limit"], 1);

    // Login yields a fresh working token
    let (status, _, login_body) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        Some(json!({ "email": "ADMIN@ACME.TEST", "password": "StrongPassword!2026" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let login_tok = login_body["token"].as_str().unwrap().to_string();

    // Logout revokes login_tok
    let (status, _, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/logout",
        Some(&login_tok),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Revoked token is rejected
    let (status, _, err_body) =
        send_json(&app, Method::GET, "/api/v1/auth/me", Some(&login_tok), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(err_body["error"]["code"], "unauthorized");

    // First session token (distinct JTI) still works until logged out
    let (status, _, _) =
        send_json(&app, Method::GET, "/api/v1/auth/me", Some(&t.token), None).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn auth_rejects_missing_malformed_tampered_and_expired_tokens() {
    let (state, app) = make_app();
    let t = signup_tenant(&app, "Token Corp", "tok@corp.test").await;

    // Missing header
    let (s, _, _) = send_json(&app, Method::GET, "/api/v1/projects", None, None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // Malformed token
    let (s, _, _) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects",
        Some("not.a.token"),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // Tampered signature
    let mut tampered = t.token.clone();
    tampered.push('x');
    let (s, _, _) = send_json(&app, Method::GET, "/api/v1/projects", Some(&tampered), None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // Wrong signing secret
    let fake_claims = TokenClaims {
        jti: "fake-jti".into(),
        sub: t.user_id.clone(),
        tid: t.tenant_id.clone(),
        email: "tok@corp.test".into(),
        role: Role::Admin,
        iat: Utc::now().timestamp() - 10,
        exp: Utc::now().timestamp() + 3600,
    };
    let wrong_secret_tok = sign_session_token(&fake_claims, "attacker-secret").unwrap();
    let (s, _, _) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects",
        Some(&wrong_secret_tok),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // Expired token signed with real secret
    let expired_claims = TokenClaims {
        exp: Utc::now().timestamp() - 5,
        ..fake_claims
    };
    let expired_tok = sign_session_token(&expired_claims, &state.config.token_secret).unwrap();
    let (s, _, _) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects",
        Some(&expired_tok),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn auth_rejects_weak_password_invalid_email_and_duplicate_signup() {
    let (_, app) = make_app();

    let (s, _, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/signup",
        None,
        Some(json!({
            "organization_name": "Weak Pass Org",
            "email": "user@weak.test",
            "password": "123"
        })),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let (s, _, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/signup",
        None,
        Some(json!({
            "organization_name": "Bad Email Org",
            "email": "not-an-email",
            "password": "StrongPassword!2026"
        })),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let _ = signup_tenant(&app, "Dup Org 1", "dup@example.test").await;
    let (s, _, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/signup",
        None,
        Some(json!({
            "organization_name": "Dup Org 2",
            "email": "dup@example.test",
            "password": "StrongPassword!2026"
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT);
}

#[tokio::test]
async fn auth_rejects_wrong_password_and_deactivated_member_immediately() {
    let (_, app) = make_app();
    let admin = signup_tenant(&app, "Deact Corp", "admin@deact.test").await;
    upgrade_tenant_via_webhook(&app, &admin.tenant_id, "team", 5, "evt_deact_1").await;

    // Wrong password rejected
    let (s, _, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        Some(json!({ "email": "admin@deact.test", "password": "WrongPassword!" })),
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // Create translator and log in
    let (s, _, member) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/members",
        Some(&admin.token),
        Some(json!({
            "email": "tr@deact.test",
            "password": "TranslatorPass!2026",
            "role": "translator"
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let member_id = member["id"].as_str().unwrap();

    let (s, _, login_body) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/login",
        None,
        Some(json!({ "email": "tr@deact.test", "password": "TranslatorPass!2026" })),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let member_tok = login_body["token"].as_str().unwrap();

    // Admin deactivates member
    let (s, _, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/auth/members/{member_id}"),
        Some(&admin.token),
        Some(json!({ "active": false })),
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    // Existing valid token for deactivated user is immediately rejected
    let (s, _, _) = send_json(&app, Method::GET, "/api/v1/auth/me", Some(member_tok), None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

// ===========================================================================
// 3. Strict Cross-Tenant Isolation Suite
// ===========================================================================

#[tokio::test]
async fn cross_tenant_project_isolation() {
    let (_, app) = make_app();
    let tenant_a = signup_tenant(&app, "Tenant Alpha", "alpha@a.test").await;
    let tenant_b = signup_tenant(&app, "Tenant Beta", "beta@b.test").await;

    let proj_a = create_project(&app, &tenant_a.token, "Alpha Secret Project").await;

    // Tenant B sees zero projects in list
    let (s, _, list_b) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects",
        Some(&tenant_b.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(list_b.as_array().unwrap().len(), 0);

    // Tenant B gets 404 on GET, PATCH, DELETE, and stats for Tenant A's project
    let (s, _, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proj_a}"),
        Some(&tenant_b.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    let (s, _, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{proj_a}"),
        Some(&tenant_b.token),
        Some(json!({ "name": "Hijacked Name" })),
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    let (s, _, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{proj_a}"),
        Some(&tenant_b.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    let (s, _, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proj_a}/stats"),
        Some(&tenant_b.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // Tenant A's project is completely untouched
    let (s, _, got_a) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proj_a}"),
        Some(&tenant_a.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(got_a["name"], "Alpha Secret Project");
}

#[tokio::test]
async fn cross_tenant_document_segment_revision_comment_and_icu_isolation() {
    let (_, app) = make_app();
    let tenant_a = signup_tenant(&app, "Iso Doc A", "a@isodoc.test").await;
    let tenant_b = signup_tenant(&app, "Iso Doc B", "b@isodoc.test").await;

    let proj_a = create_project(&app, &tenant_a.token, "Alpha Docs").await;
    let (s, _, imported) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_a}/documents/import"),
        Some(&tenant_a.token),
        Some(json!({
            "name": "secret.xlf",
            "format": "xliff21",
            "content": SAMPLE_XLIFF21
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let doc_a = imported["document"]["id"].as_str().unwrap();
    let seg_a = imported["segments"][0]["id"].as_str().unwrap();

    // Tenant B blocked from listing/reading/exporting/deleting Tenant A's document
    for (method, path) in [
        (Method::GET, format!("/api/v1/projects/{proj_a}/documents")),
        (
            Method::GET,
            format!("/api/v1/projects/{proj_a}/documents/{doc_a}"),
        ),
        (
            Method::DELETE,
            format!("/api/v1/projects/{proj_a}/documents/{doc_a}"),
        ),
        (
            Method::GET,
            format!("/api/v1/projects/{proj_a}/documents/{doc_a}/export"),
        ),
        (
            Method::GET,
            format!("/api/v1/projects/{proj_a}/documents/{doc_a}/segments"),
        ),
        (
            Method::GET,
            format!("/api/v1/projects/{proj_a}/segments/{seg_a}"),
        ),
        (
            Method::GET,
            format!("/api/v1/projects/{proj_a}/segments/{seg_a}/revisions"),
        ),
        (
            Method::GET,
            format!("/api/v1/projects/{proj_a}/segments/{seg_a}/icu"),
        ),
    ] {
        let (st, _, _) = send_json(&app, method, &path, Some(&tenant_b.token), None).await;
        assert_eq!(st, StatusCode::NOT_FOUND, "leak on {path}");
    }

    // Tenant B blocked from patching or commenting on Tenant A's segment
    let (st, _, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{proj_a}/segments/{seg_a}"),
        Some(&tenant_b.token),
        Some(json!({ "target_text": "PWNED" })),
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    let (st, _, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_a}/segments/{seg_a}/comments"),
        Some(&tenant_b.token),
        Some(json!({ "body": "Injected comment" })),
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    // Even if Tenant B uses its own project_id with Tenant A's seg_id -> still 404!
    let proj_b = create_project(&app, &tenant_b.token, "Beta Project").await;
    let (st, _, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proj_b}/segments/{seg_a}"),
        Some(&tenant_b.token),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn cross_tenant_tm_glossary_and_lqa_isolation() {
    let (_, app) = make_app();
    let tenant_a = signup_tenant(&app, "Iso TM A", "a@isotm.test").await;
    let tenant_b = signup_tenant(&app, "Iso TM B", "b@isotm.test").await;

    let proj_a = create_project(&app, &tenant_a.token, "Alpha TM").await;
    let proj_b = create_project(&app, &tenant_b.token, "Beta TM").await;

    // Tenant A adds confidential tenant-wide TM entry
    let (s, _, tm_entry) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_a}/tm/entries"),
        Some(&tenant_a.token),
        Some(json!({
            "source_locale": "en-US",
            "target_locale": "de-DE",
            "source_text": "Top secret launch codename Hyperion",
            "target_text": "Streng geheimer Codename Hyperion",
            "tenant_wide": true
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let entry_id = tm_entry["id"].as_str().unwrap();

    // Tenant B queries its own TM for the exact phrase -> 0 matches!
    let (s, _, query_b) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_b}/tm/query"),
        Some(&tenant_b.token),
        Some(json!({
            "source_locale": "en-US",
            "target_locale": "de-DE",
            "source_text": "Top secret launch codename Hyperion",
            "min_score": 50
        })),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(query_b["total_tm_units"], 0);
    assert_eq!(query_b["matches"].as_array().unwrap().len(), 0);

    // Tenant B cannot query/delete against Tenant A's project or delete entry via proj_b
    let (s, _, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{proj_b}/tm/entries/{entry_id}"),
        Some(&tenant_b.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    let (s, _, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proj_a}/tm/export-tmx"),
        Some(&tenant_b.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // Tenant A imports doc and runs LQA -> Tenant B cannot access run or SARIF
    let (_, _, imported) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_a}/documents/import"),
        Some(&tenant_a.token),
        Some(json!({
            "name": "doc.xlf",
            "format": "xliff21",
            "content": SAMPLE_XLIFF21
        })),
    )
    .await;
    let doc_a = imported["document"]["id"].as_str().unwrap();
    let (s, _, lqa_res) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_a}/documents/{doc_a}/lqa"),
        Some(&tenant_a.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let run_id = lqa_res["run"]["id"].as_str().unwrap();

    let (s, _, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proj_a}/lqa/{run_id}/sarif"),
        Some(&tenant_b.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    let (s, _, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proj_b}/lqa/{run_id}/sarif"),
        Some(&tenant_b.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn cross_tenant_members_and_audit_logs_isolation() {
    let (_, app) = make_app();
    let tenant_a = signup_tenant(&app, "Audit A", "a@aud.test").await;
    let tenant_b = signup_tenant(&app, "Audit B", "b@aud.test").await;

    // Tenant B Admin cannot modify Tenant A's user
    let (s, _, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/auth/members/{}", tenant_a.user_id),
        Some(&tenant_b.token),
        Some(json!({ "active": false })),
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // Tenant B audit logs contain ONLY tenant B records
    let (s, _, logs_b) = send_json(
        &app,
        Method::GET,
        "/api/v1/audit-logs",
        Some(&tenant_b.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    for entry in logs_b.as_array().unwrap() {
        assert_eq!(entry["tenant_id"], tenant_b.tenant_id);
    }
}

#[tokio::test]
async fn cross_tenant_websocket_rejected_before_upgrade() {
    let (_, app) = make_app();
    let tenant_a = signup_tenant(&app, "WS A", "a@ws.test").await;
    let tenant_b = signup_tenant(&app, "WS B", "b@ws.test").await;
    let proj_a = create_project(&app, &tenant_a.token, "WS Room A").await;

    // Unauthenticated WS rejected with 401
    let (s, _, _) = send_raw(
        &app,
        Method::GET,
        &format!("/ws/projects/{proj_a}"),
        None,
        &[
            ("connection", "Upgrade"),
            ("upgrade", "websocket"),
            ("sec-websocket-version", "13"),
            ("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ=="),
        ],
        Vec::new(),
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // Tenant B attempting WS on Tenant A's project rejected with 404
    let (s, _, _) = send_raw(
        &app,
        Method::GET,
        &format!("/ws/projects/{proj_a}?token={}", tenant_b.token),
        None,
        &[
            ("connection", "Upgrade"),
            ("upgrade", "websocket"),
            ("sec-websocket-version", "13"),
            ("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ=="),
        ],
        Vec::new(),
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

// ===========================================================================
// 4. RBAC Matrix Tests
// ===========================================================================

#[tokio::test]
async fn rbac_matrix_translator_reviewer_manager_admin_and_seat_quotas() {
    let (_, app) = make_app();
    let admin = signup_tenant(&app, "RBAC Studio", "admin@rbac.test").await;

    // Free plan has 1 seat: adding a 2nd member fails with 402 QuotaExceeded
    let (s, _, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/auth/members",
        Some(&admin.token),
        Some(json!({
            "email": "blocked@rbac.test",
            "password": "Password!2026",
            "role": "translator"
        })),
    )
    .await;
    assert_eq!(s, StatusCode::PAYMENT_REQUIRED);

    // Upgrade to Team (5 seats) via verified webhook
    upgrade_tenant_via_webhook(&app, &admin.tenant_id, "team", 5, "evt_rbac_team").await;

    // Helper to create & login a role
    async fn create_role_token(app: &Router, admin_tok: &str, email: &str, role: &str) -> String {
        let (s, _, body) = send_json(
            app,
            Method::POST,
            "/api/v1/auth/members",
            Some(admin_tok),
            Some(json!({
                "email": email,
                "password": "RolePassword!2026",
                "role": role
            })),
        )
        .await;
        assert_eq!(s, StatusCode::CREATED, "create {role} failed: {body}");

        let (s, _, login) = send_json(
            app,
            Method::POST,
            "/api/v1/auth/login",
            None,
            Some(json!({ "email": email, "password": "RolePassword!2026" })),
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        login["token"].as_str().unwrap().to_string()
    }

    let translator_tok =
        create_role_token(&app, &admin.token, "translator@rbac.test", "translator").await;
    let reviewer_tok =
        create_role_token(&app, &admin.token, "reviewer@rbac.test", "reviewer").await;
    let manager_tok = create_role_token(&app, &admin.token, "manager@rbac.test", "manager").await;

    // Manager CAN create project & import document
    let proj_id = create_project(&app, &manager_tok, "Managed Project").await;
    let (s, _, imported) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/documents/import"),
        Some(&manager_tok),
        Some(json!({
            "name": "app.xlf",
            "format": "xliff21",
            "content": SAMPLE_XLIFF21
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let seg_id = imported["segments"][0]["id"].as_str().unwrap();

    // Translator CANNOT create project, import doc, delete project, invite members, view billing/audit
    let (s, _, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        Some(&translator_tok),
        Some(json!({ "name": "Unauth Proj", "source_locale": "en" })),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    let (s, _, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{proj_id}"),
        Some(&translator_tok),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    let (s, _, _) = send_json(
        &app,
        Method::GET,
        "/api/v1/billing/subscription",
        Some(&translator_tok),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    let (s, _, _) = send_json(
        &app,
        Method::GET,
        "/api/v1/audit-logs",
        Some(&translator_tok),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // Translator CAN edit segment target text
    let (s, _, patched) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{proj_id}/segments/{seg_id}"),
        Some(&translator_tok),
        Some(json!({ "target_text": "Änderungen an {fileName} speichern" })),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(patched["segment"]["state"], "translated");

    // Translator CANNOT approve or lock a segment (403)
    let (s, _, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{proj_id}/segments/{seg_id}"),
        Some(&translator_tok),
        Some(json!({ "approved": true, "state": "reviewed" })),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // Reviewer CAN approve and lock the segment
    let (s, _, reviewed) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{proj_id}/segments/{seg_id}"),
        Some(&reviewer_tok),
        Some(json!({ "approved": true, "locked": true, "state": "reviewed" })),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(reviewed["segment"]["approved"], true);
    assert_eq!(reviewed["segment"]["locked"], true);

    // Translator CANNOT edit a locked segment (403)
    let (s, _, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{proj_id}/segments/{seg_id}"),
        Some(&translator_tok),
        Some(json!({ "target_text": "Attempt overwrite" })),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // Manager CAN view subscription & audit logs, CANNOT delete project or apply licence
    let (s, _, _) = send_json(
        &app,
        Method::GET,
        "/api/v1/billing/subscription",
        Some(&manager_tok),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    let (s, _, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{proj_id}"),
        Some(&manager_tok),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    let (s, _, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/billing/licence",
        Some(&manager_tok),
        Some(json!({ "licence_key": "BFL1.bad.sig" })),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // Admin CAN delete project
    let (s, _, del) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{proj_id}"),
        Some(&admin.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(del["deleted"], true);
}

// ===========================================================================
// 5. Rate Limiting & Request Body Size Limits
// ===========================================================================

#[tokio::test]
async fn rate_limiter_burst_returns_429_and_retry_after() {
    let mut cfg = ServerConfig::for_tests();
    cfg.rate_limit = RateLimitConfig {
        capacity: 3,
        refill_per_sec: 0.1,
        enabled: true,
    };
    let (_, app) = make_app_with_config(cfg);

    for i in 0..3 {
        let (status, headers, _) = send_raw(
            &app,
            Method::GET,
            "/api/v1/projects",
            None,
            &[("x-forwarded-for", "198.51.100.10")],
            Vec::new(),
        )
        .await;
        assert_eq!(
            status,
            StatusCode::UNAUTHORIZED,
            "request {i} should pass limiter"
        );
        assert_eq!(headers.get("x-ratelimit-limit").unwrap(), "3");
    }

    // 4th burst request hits 429 Too Many Requests + Retry-After
    let (status, headers, bytes) = send_raw(
        &app,
        Method::GET,
        "/api/v1/projects",
        None,
        &[("x-forwarded-for", "198.51.100.10")],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert!(headers.get("retry-after").is_some());
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["error"]["code"], "rate_limited");

    // Different IP is unaffected
    let (status, _, _) = send_raw(
        &app,
        Method::GET,
        "/api/v1/projects",
        None,
        &[("x-forwarded-for", "198.51.100.99")],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn body_size_limit_rejects_oversized_request() {
    let mut cfg = ServerConfig::for_tests();
    cfg.max_body_bytes = 512;
    let (_, app) = make_app_with_config(cfg);

    let huge = vec![b'a'; 2048];
    let (status, _, _) = send_raw(
        &app,
        Method::POST,
        "/api/v1/auth/signup",
        None,
        &[("content-type", "application/json")],
        huge,
    )
    .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}

// ===========================================================================
// 6. End-to-End Real Engine Pipeline Tests (Format, SRX, ICU, TM, LQA)
// ===========================================================================

#[tokio::test]
async fn e2e_document_import_edit_tm_query_lqa_and_lossless_export() {
    let (_, app) = make_app();
    let admin = signup_tenant(&app, "E2E Cat Co", "e2e@cat.test").await;
    let proj_id = create_project(&app, &admin.token, "Desktop App").await;

    // 1. Import XLIFF 2.1 document via bifolio-format
    let (s, _, imp) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/documents/import"),
        Some(&admin.token),
        Some(json!({
            "name": "messages.xlf",
            "original_path": "ui/messages.xlf",
            "format": "xliff21",
            "content": SAMPLE_XLIFF21
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let doc_id = imp["document"]["id"].as_str().unwrap();
    let seg_id = imp["segments"][0]["id"].as_str().unwrap();
    assert_eq!(imp["document"]["segment_count"], 2);

    // 2. Edit segment 1 target & save to tenant TM
    let (s, _, patch) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{proj_id}/segments/{seg_id}"),
        Some(&admin.token),
        Some(json!({
            "target_text": "Änderungen an {fileName} speichern",
            "state": "translated",
            "comment": "Initial German translation",
            "save_to_tm": true
        })),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(patch["saved_to_tm"], true);
    assert_eq!(patch["revision"]["revision_no"], 1);

    // 3. Add comment and inspect segment detail (revisions + comments)
    let (s, _, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/segments/{seg_id}/comments"),
        Some(&admin.token),
        Some(json!({ "body": "Verified placeholder {fileName}" })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);

    let (s, _, detail) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proj_id}/segments/{seg_id}"),
        Some(&admin.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(detail["revisions"].as_array().unwrap().len(), 1);
    assert_eq!(detail["comments"].as_array().unwrap().len(), 1);

    // 4. Query bifolio-tm for exact & fuzzy match
    let (s, _, tm_res) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/tm/query"),
        Some(&admin.token),
        Some(json!({
            "source_locale": "en-US",
            "target_locale": "de-DE",
            "source_text": "Save changes to {fileName}",
            "min_score": 70
        })),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(tm_res["matches"][0]["score"], 100);
    assert_eq!(
        tm_res["matches"][0]["target"]["parts"][0]["value"],
        "Änderungen an {fileName} speichern"
    );

    // 5. Run TM leverage analysis over stored document
    let (s, _, lev) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/tm/leverage"),
        Some(&admin.token),
        Some(json!({ "document_id": doc_id, "min_score": 50 })),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(lev["total"]["segments"], 2);
    assert!(lev["estimated_savings_pct"].as_f64().unwrap() > 0.0);

    // 6. Run bifolio-lqa -> clean MQM 100 & SARIF 2.1.0
    let (s, _, lqa) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/documents/{doc_id}/lqa"),
        Some(&admin.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    assert_eq!(lqa["report"]["passed"], true);
    assert_eq!(lqa["sarif"]["version"], "2.1.0");
    let run_id = lqa["run"]["id"].as_str().unwrap();

    // Download SARIF endpoint returns application/sarif+json
    let (s, headers, sarif_bytes) = send_raw(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proj_id}/lqa/{run_id}/sarif"),
        Some(&admin.token),
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert!(
        headers
            .get("content-type")
            .unwrap()
            .to_str()
            .unwrap()
            .contains("sarif+json")
    );
    let sarif_doc: Value = serde_json::from_slice(&sarif_bytes).unwrap();
    assert_eq!(sarif_doc["version"], "2.1.0");

    // 7. Lossless export via bifolio-format includes our live translated target!
    let (s, headers, exported_bytes) = send_raw(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proj_id}/documents/{doc_id}/export"),
        Some(&admin.token),
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert!(headers.get("content-disposition").is_some());
    let exported_str = String::from_utf8(exported_bytes).unwrap();
    assert!(exported_str.contains("Änderungen an {fileName} speichern"));
    assert!(exported_str.contains("Projekt dauerhaft löschen?"));

    // 8. Project stats reflect documents, segments, TM, and LQA
    let (s, _, stats) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proj_id}/stats"),
        Some(&admin.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(stats["document_count"], 1);
    assert_eq!(stats["segment_count"], 2);
    assert_eq!(stats["translated_count"], 2);
    assert_eq!(stats["tm_entry_count"], 1);
    assert_eq!(stats["lqa_run_count"], 1);
}

#[tokio::test]
async fn e2e_import_with_srx_segmentation_splits_multi_sentence_po() {
    let (_, app) = make_app();
    let admin = signup_tenant(&app, "SRX Org", "srx@org.test").await;
    let proj_id = create_project(&app, &admin.token, "Docs").await;

    let po = r#"msgid ""
msgstr ""
"Language: de\n"

msgid "Dr. Smith opened the file. He reviewed all strings!"
msgstr ""
"#;

    let (s, _, imp) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/documents/import"),
        Some(&admin.token),
        Some(json!({
            "name": "guide.po",
            "format": "po",
            "content": po,
            "source_locale": "en-US",
            "target_locale": "de-DE",
            "segment_with_srx": true
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    assert_eq!(imp["srx_segmented"], true);
    let segs = imp["segments"].as_array().unwrap();
    assert_eq!(
        segs.len(),
        2,
        "expected Dr. abbreviation preserved & 2 sentences: {segs:?}"
    );
    assert_eq!(segs[0]["source_plain"], "Dr. Smith opened the file.");
    assert_eq!(segs[1]["source_plain"], "He reviewed all strings!");
}

#[tokio::test]
async fn e2e_segment_icu_endpoint_parses_ast_cldr_plurals_and_missing_placeholders() {
    let (_, app) = make_app();
    let admin = signup_tenant(&app, "ICU Org", "icu@org.test").await;
    let proj_id = create_project(&app, &admin.token, "ICU App").await;

    let xlf = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="2.1" xmlns="urn:oasis:names:tc:xliff:document:2.0" srcLang="en-US" trgLang="pl-PL">
  <file id="f1" original="plurals.xlf">
    <unit id="u1">
      <segment id="s1">
        <source>{count, plural, one {# file in {folder}} other {# files in {folder}}}</source>
        <target>{count, plural, one {# plik} few {# pliki} many {# plików} other {# pliku}}</target>
      </segment>
    </unit>
  </file>
</xliff>"#;

    let (s, _, imp) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/documents/import"),
        Some(&admin.token),
        Some(json!({
            "name": "plurals.xlf",
            "format": "xliff21",
            "content": xlf
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let seg_id = imp["segments"][0]["id"].as_str().unwrap();

    let (s, _, icu) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proj_id}/segments/{seg_id}/icu?sample_number=2&pseudo=true"),
        Some(&admin.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(icu["source_icu_valid"], true);
    assert_eq!(icu["target_icu_valid"], true);
    assert_eq!(icu["sample_cardinal_category"], "few"); // Polish cardinal(2) == few
    assert!(
        icu["missing_placeholders_in_target"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "folder")
    );
    assert!(icu["pseudo_preview"]["transformed"].as_str().is_some());
}

#[tokio::test]
async fn e2e_tmx_import_export_concordance_and_tbx_glossary_lqa_violation() {
    let (_, app) = make_app();
    let admin = signup_tenant(&app, "Glossary Co", "gloss@co.test").await;
    let proj_id = create_project(&app, &admin.token, "Enterprise UI").await;

    // Import TMX 1.4b
    let (s, _, tmx_res) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/tm/import-tmx"),
        Some(&admin.token),
        Some(json!({ "tmx_xml": SAMPLE_TMX })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    assert_eq!(tmx_res["imported"], 2);

    // Concordance search via bifolio-tm
    let (s, _, conc) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/tm/concordance"),
        Some(&admin.token),
        Some(json!({ "term": "dashboard", "locale": "en-US" })),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(conc.as_array().unwrap().len(), 1);

    // Export TMX 1.4b
    let (s, _, tmx_bytes) = send_raw(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proj_id}/tm/export-tmx"),
        Some(&admin.token),
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let tmx_out = String::from_utf8(tmx_bytes).unwrap();
    assert!(tmx_out.contains("<tmx version=\"1.4\">"));
    assert!(tmx_out.contains("Lokalisierungs-Dashboard öffnen"));

    // Import TBX v3 glossary with preferred ("Arbeitsbereich") & forbidden ("Raum") German terms
    let (s, _, gloss) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/glossaries"),
        Some(&admin.token),
        Some(json!({ "name": "Brand Terms", "tbx_xml": SAMPLE_TBX })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    assert_eq!(gloss["entry_count"], 1);

    // Import XLIFF using the forbidden German term "Raum" for "workspace"
    let bad_xlf = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="2.1" xmlns="urn:oasis:names:tc:xliff:document:2.0" srcLang="en-US" trgLang="de-DE">
  <file id="f1" original="terms.xlf">
    <unit id="u1">
      <segment id="s1">
        <source>Open your workspace settings</source>
        <target>Öffnen Sie Ihren Raum</target>
      </segment>
    </unit>
  </file>
</xliff>"#;

    let (s, _, imp) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/documents/import"),
        Some(&admin.token),
        Some(json!({
            "name": "terms.xlf",
            "format": "xliff21",
            "content": bad_xlf
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let doc_id = imp["document"]["id"].as_str().unwrap();

    let (s, _, lqa) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/documents/{doc_id}/lqa"),
        Some(&admin.token),
        Some(json!({ "use_glossary": true })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let issues = lqa["report"]["issues"].as_array().unwrap();
    assert!(
        issues.iter().any(|i| i["category"] == "terminology"),
        "expected TBX terminology violation in LQA issues: {issues:?}"
    );
    assert!(
        !lqa["sarif"]["runs"][0]["results"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn e2e_free_tier_segment_limit_enforced_and_lifted_after_upgrade() {
    let (_, app) = make_app();
    let admin = signup_tenant(&app, "Quota Corp", "quota@corp.test").await;
    let proj_id = create_project(&app, &admin.token, "Large File").await;

    // Build a 505-entry flat JSON file (> 500 Free limit)
    let mut map = serde_json::Map::new();
    for i in 0..505 {
        map.insert(format!("key_{i:04}"), json!(format!("String number {i}")));
    }
    let big_json = Value::Object(map).to_string();

    // Free plan rejects > 500 segments with 402 Payment Required
    let (s, _, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/documents/import"),
        Some(&admin.token),
        Some(json!({
            "name": "large.json",
            "format": "json_flat",
            "content": big_json
        })),
    )
    .await;
    assert_eq!(s, StatusCode::PAYMENT_REQUIRED);

    // Upgrade to Pro via Stripe webhook -> unlimited segments allowed
    upgrade_tenant_via_webhook(&app, &admin.tenant_id, "pro", 1, "evt_pro_upgrade").await;

    let (s, _, imp) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/documents/import"),
        Some(&admin.token),
        Some(json!({
            "name": "large.json",
            "format": "json_flat",
            "content": big_json
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    assert_eq!(imp["document"]["segment_count"], 505);
}

// ===========================================================================
// 7. Stripe Webhook Verification, Idempotency & Live-Key Code Guard
// ===========================================================================

#[tokio::test]
async fn stripe_webhook_verifies_signature_updates_plan_and_deduplicates_replay() {
    let (_, app) = make_app();
    let admin = signup_tenant(&app, "Billing Org", "billing@org.test").await;
    let secret = ServerConfig::for_tests().stripe_webhook_secret.unwrap();

    let payload = json!({
        "id": "evt_test_idempotent_001",
        "type": "checkout.session.completed",
        "livemode": false,
        "data": {
            "object": {
                "id": "cs_test_001",
                "customer": "cus_test_bill_1",
                "subscription": "sub_test_bill_1",
                "status": "active",
                "metadata": {
                    "tenant_id": admin.tenant_id,
                    "plan": "team",
                    "seats": "8"
                }
            }
        }
    })
    .to_string();
    let sig = compute_stripe_signature_header(&secret, Utc::now().timestamp(), payload.as_bytes());

    // First delivery applies upgrade
    let (s, _, bytes) = send_raw(
        &app,
        Method::POST,
        "/api/v1/billing/webhook",
        None,
        &[
            ("content-type", "application/json"),
            ("stripe-signature", &sig),
        ],
        payload.as_bytes().to_vec(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["received"], true);
    assert_eq!(body["idempotent_replay"], false);
    assert_eq!(body["updated_plan"], "team");
    assert_eq!(body["updated_seats"], 8);

    // Exact replay returns 200 OK with idempotent_replay: true and no duplicate mutation
    let (s, _, bytes2) = send_raw(
        &app,
        Method::POST,
        "/api/v1/billing/webhook",
        None,
        &[
            ("content-type", "application/json"),
            ("stripe-signature", &sig),
        ],
        payload.into_bytes(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let body2: Value = serde_json::from_slice(&bytes2).unwrap();
    assert_eq!(body2["idempotent_replay"], true);

    // Verify subscription endpoint reflects Team / 8 seats
    let (s, _, sub) = send_json(
        &app,
        Method::GET,
        "/api/v1/billing/subscription",
        Some(&admin.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(sub["tenant"]["plan"], "team");
    assert_eq!(sub["seat_limit"], 8);
    assert_eq!(sub["allows_team_features"], true);
}

#[tokio::test]
async fn stripe_webhook_rejects_tampered_sig_missing_header_and_stale_timestamp() {
    let (_, app) = make_app();
    let admin = signup_tenant(&app, "Tamper Org", "tamper@org.test").await;
    let secret = ServerConfig::for_tests().stripe_webhook_secret.unwrap();

    let payload = json!({
        "id": "evt_test_tamper",
        "type": "checkout.session.completed",
        "livemode": false,
        "data": { "object": { "metadata": { "tenant_id": admin.tenant_id, "plan": "site" } } }
    })
    .to_string();

    // 1. Missing Stripe-Signature header -> 401
    let (s, _, _) = send_raw(
        &app,
        Method::POST,
        "/api/v1/billing/webhook",
        None,
        &[("content-type", "application/json")],
        payload.as_bytes().to_vec(),
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // 2. Tampered signature -> 401
    let valid_sig =
        compute_stripe_signature_header(&secret, Utc::now().timestamp(), payload.as_bytes());
    let tampered_payload = payload.replace("\"site\"", "\"pro\"");
    let (s, _, _) = send_raw(
        &app,
        Method::POST,
        "/api/v1/billing/webhook",
        None,
        &[
            ("content-type", "application/json"),
            ("stripe-signature", &valid_sig),
        ],
        tampered_payload.into_bytes(),
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // 3. Stale timestamp (> 300s old) -> 401
    let stale_ts = Utc::now().timestamp() - 600;
    let stale_sig = compute_stripe_signature_header(&secret, stale_ts, payload.as_bytes());
    let (s, _, _) = send_raw(
        &app,
        Method::POST,
        "/api/v1/billing/webhook",
        None,
        &[
            ("content-type", "application/json"),
            ("stripe-signature", &stale_sig),
        ],
        payload.into_bytes(),
    )
    .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // Tenant remains on Free tier
    let (_, _, sub) = send_json(
        &app,
        Method::GET,
        "/api/v1/billing/subscription",
        Some(&admin.token),
        None,
    )
    .await;
    assert_eq!(sub["tenant"]["plan"], "free");
}

#[tokio::test]
async fn stripe_webhook_subscription_update_and_cancellation_lifecycle() {
    let (_, app) = make_app();
    let admin = signup_tenant(&app, "Lifecycle Co", "life@co.test").await;
    let secret = ServerConfig::for_tests().stripe_webhook_secret.unwrap();

    // Initial checkout links stripe_customer_id = cus_life_1
    upgrade_tenant_via_webhook(&app, &admin.tenant_id, "team", 5, "evt_life_1").await;

    // Subscription updated (matched via customer ID alone -> Site plan, 50 seats)
    let update_payload = json!({
        "id": "evt_life_2",
        "type": "customer.subscription.updated",
        "livemode": false,
        "data": {
            "object": {
                "id": format!("sub_test_{}", admin.tenant_id),
                "customer": format!("cus_test_{}", admin.tenant_id),
                "status": "active",
                "metadata": { "plan": "site", "seats": "50" }
            }
        }
    })
    .to_string();
    let sig =
        compute_stripe_signature_header(&secret, Utc::now().timestamp(), update_payload.as_bytes());
    let (s, _, _) = send_raw(
        &app,
        Method::POST,
        "/api/v1/billing/webhook",
        None,
        &[
            ("content-type", "application/json"),
            ("stripe-signature", &sig),
        ],
        update_payload.into_bytes(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    let (_, _, sub) = send_json(
        &app,
        Method::GET,
        "/api/v1/billing/subscription",
        Some(&admin.token),
        None,
    )
    .await;
    assert_eq!(sub["tenant"]["plan"], "site");
    assert_eq!(sub["seat_limit"], 50);

    // Subscription deleted -> cleanly downgrades to Free (1 seat)
    let cancel_payload = json!({
        "id": "evt_life_3",
        "type": "customer.subscription.deleted",
        "livemode": false,
        "data": {
            "object": {
                "id": format!("sub_test_{}", admin.tenant_id),
                "customer": format!("cus_test_{}", admin.tenant_id),
                "status": "canceled"
            }
        }
    })
    .to_string();
    let sig2 =
        compute_stripe_signature_header(&secret, Utc::now().timestamp(), cancel_payload.as_bytes());
    let (s, _, _) = send_raw(
        &app,
        Method::POST,
        "/api/v1/billing/webhook",
        None,
        &[
            ("content-type", "application/json"),
            ("stripe-signature", &sig2),
        ],
        cancel_payload.into_bytes(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    let (_, _, sub2) = send_json(
        &app,
        Method::GET,
        "/api/v1/billing/subscription",
        Some(&admin.token),
        None,
    )
    .await;
    assert_eq!(sub2["tenant"]["plan"], "free");
    assert_eq!(sub2["seat_limit"], 1);
}

#[tokio::test]
async fn stripe_live_key_and_livemode_webhook_code_guard() {
    // 1. Live Stripe key refused at startup without ALLOW_LIVE_STRIPE=1
    let mut bad_cfg = ServerConfig::for_tests();
    bad_cfg.stripe_api_key = Some("sk_live_51ShouldNeverStart".to_string());
    bad_cfg.allow_live_stripe = false;
    assert!(AppState::from_config(bad_cfg).is_err());

    // 2. Webhook with livemode: true refused with 403 unless ALLOW_LIVE_STRIPE=1
    let (_, app) = make_app();
    let admin = signup_tenant(&app, "Guard Co", "guard@co.test").await;
    let secret = ServerConfig::for_tests().stripe_webhook_secret.unwrap();
    let live_payload = json!({
        "id": "evt_live_blocked",
        "type": "checkout.session.completed",
        "livemode": true,
        "data": {
            "object": { "metadata": { "tenant_id": admin.tenant_id, "plan": "site" } }
        }
    })
    .to_string();
    let sig =
        compute_stripe_signature_header(&secret, Utc::now().timestamp(), live_payload.as_bytes());
    let (s, _, _) = send_raw(
        &app,
        Method::POST,
        "/api/v1/billing/webhook",
        None,
        &[
            ("content-type", "application/json"),
            ("stripe-signature", &sig),
        ],
        live_payload.into_bytes(),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn billing_rejects_invalid_and_tampered_ed25519_licence_keys() {
    let (_, app) = make_app();
    let admin = signup_tenant(&app, "Licence Co", "lic@co.test").await;

    let (s, _, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/billing/licence",
        Some(&admin.token),
        Some(json!({ "licence_key": "BFL1.eyJ0aWVyIjoic2l0ZSJ9.invalid_sig" })),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

// ===========================================================================
// 8. Live Tenant-Scoped WebSocket Broadcast Test
// ===========================================================================

async fn read_ws_text_frame(stream: &mut TcpStream) -> String {
    let mut header = [0u8; 2];
    stream.read_exact(&mut header).await.unwrap();
    let opcode = header[0] & 0x0f;
    assert_eq!(opcode, 1, "expected WebSocket text frame");
    let len_byte = header[1] & 0x7f;
    let len = if len_byte < 126 {
        len_byte as usize
    } else if len_byte == 126 {
        let mut ext = [0u8; 2];
        stream.read_exact(&mut ext).await.unwrap();
        u16::from_be_bytes(ext) as usize
    } else {
        let mut ext = [0u8; 8];
        stream.read_exact(&mut ext).await.unwrap();
        u64::from_be_bytes(ext) as usize
    };
    let mut payload = vec![0u8; len];
    stream.read_exact(&mut payload).await.unwrap();
    String::from_utf8(payload).unwrap()
}

#[tokio::test]
async fn live_websocket_broadcasts_segment_edits_only_to_same_tenant() {
    let (_, app) = make_app();
    let tenant_a = signup_tenant(&app, "Realtime A", "a@rt.test").await;
    let tenant_b = signup_tenant(&app, "Realtime B", "b@rt.test").await;

    let proj_a = create_project(&app, &tenant_a.token, "RT Project A").await;
    let proj_b = create_project(&app, &tenant_b.token, "RT Project B").await;

    let (_, _, imp_a) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_a}/documents/import"),
        Some(&tenant_a.token),
        Some(json!({ "name": "a.xlf", "format": "xliff21", "content": SAMPLE_XLIFF21 })),
    )
    .await;
    let seg_a = imp_a["segments"][0]["id"].as_str().unwrap().to_string();

    let (_, _, imp_b) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_b}/documents/import"),
        Some(&tenant_b.token),
        Some(json!({ "name": "b.xlf", "format": "xliff21", "content": SAMPLE_XLIFF21 })),
    )
    .await;
    let seg_b = imp_b["segments"][0]["id"].as_str().unwrap().to_string();

    // Bind real ephemeral HTTP/WS server
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server_app = app.clone();
    let server_task = tokio::spawn(async move {
        let _ = axum::serve(listener, server_app).await;
    });

    // Perform RFC 6455 WebSocket upgrade handshake for Tenant A on proj_a
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let key = BASE64_STD.encode(b"0123456789abcdef");
    let handshake = format!(
        "GET /ws/projects/{proj_a}?token={} HTTP/1.1\r\n\
         Host: {addr}\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Key: {key}\r\n\
         Sec-WebSocket-Version: 13\r\n\r\n",
        tenant_a.token
    );
    stream.write_all(handshake.as_bytes()).await.unwrap();

    // Read HTTP 101 Switching Protocols response headers
    let mut resp_buf = Vec::new();
    let mut byte = [0u8; 1];
    while !resp_buf.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).await.unwrap();
        resp_buf.push(byte[0]);
    }
    let resp_head = String::from_utf8(resp_buf).unwrap();
    assert!(
        resp_head.starts_with("HTTP/1.1 101"),
        "expected 101: {resp_head}"
    );

    // Trigger edit in Tenant B first (must NOT arrive on Tenant A's socket!)
    let (s, _, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{proj_b}/segments/{seg_b}"),
        Some(&tenant_b.token),
        Some(json!({ "target_text": "Tenant B Secret Edit" })),
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    // Trigger edit in Tenant A (MUST arrive on Tenant A's socket!)
    let (s, _, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{proj_a}/segments/{seg_a}"),
        Some(&tenant_a.token),
        Some(json!({ "target_text": "Live Broadcast Translation" })),
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    // Read frames until we observe `segment_updated` (ignoring initial `presence_joined`)
    let mut saw_update = false;
    for _ in 0..4 {
        let frame = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            read_ws_text_frame(&mut stream),
        )
        .await
        .expect("timed out waiting for WS frame");
        let evt: Value = serde_json::from_str(&frame).unwrap();
        assert_eq!(
            evt["tenant_id"], tenant_a.tenant_id,
            "received cross-tenant WS event: {evt}"
        );
        if evt["event_type"] == "segment_updated" {
            assert_eq!(evt["segment_id"], seg_a);
            assert_eq!(evt["payload"]["target_plain"], "Live Broadcast Translation");
            saw_update = true;
            break;
        }
    }
    assert!(saw_update, "expected segment_updated WS notification");

    server_task.abort();
}

// ===========================================================================
// 9. Audit Log Immutability & Persistent WAL Database Reopen
// ===========================================================================

#[tokio::test]
async fn audit_log_records_events_and_sqlite_wal_persists_across_reopen() {
    let tmp_dir =
        std::env::temp_dir().join(format!("bifolio-server-test-{}", uuid::Uuid::new_v4()));
    let db_path = tmp_dir.join("tms.sqlite");

    {
        let mut cfg = ServerConfig::for_tests();
        cfg.db_path = Some(db_path.clone());
        let (_, app) = make_app_with_config(cfg);
        let admin = signup_tenant(&app, "Persist Org", "persist@org.test").await;
        let _proj = create_project(&app, &admin.token, "Persisted Project").await;

        let (s, _, logs) = send_json(
            &app,
            Method::GET,
            "/api/v1/audit-logs",
            Some(&admin.token),
            None,
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        let actions: Vec<&str> = logs
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v["action"].as_str())
            .collect();
        assert!(actions.contains(&"auth.signup"));
        assert!(actions.contains(&"project.created"));
    }

    // Directly verify SQLite triggers enforce immutable audit_logs
    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        let upd = conn.execute("UPDATE audit_logs SET action = 'tampered'", []);
        assert!(upd.is_err(), "audit_logs UPDATE must be aborted by trigger");
        let del = conn.execute("DELETE FROM audit_logs", []);
        assert!(del.is_err(), "audit_logs DELETE must be aborted by trigger");
    }

    // Reopen server on same WAL DB and login -> project still exists!
    {
        let mut cfg = ServerConfig::for_tests();
        cfg.db_path = Some(db_path.clone());
        let (_, app) = make_app_with_config(cfg);
        let (s, _, login) = send_json(
            &app,
            Method::POST,
            "/api/v1/auth/login",
            None,
            Some(json!({ "email": "persist@org.test", "password": "StrongPassword!2026" })),
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        let tok = login["token"].as_str().unwrap();
        let (s, _, projects) =
            send_json(&app, Method::GET, "/api/v1/projects", Some(tok), None).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(projects.as_array().unwrap().len(), 1);
        assert_eq!(projects[0]["name"], "Persisted Project");
    }

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[tokio::test]
async fn segment_search_and_pagination_work_within_tenant() {
    let (_, app) = make_app();
    let admin = signup_tenant(&app, "Search Org", "search@org.test").await;
    let proj_id = create_project(&app, &admin.token, "Search Project").await;

    let (s, _, imp) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/documents/import"),
        Some(&admin.token),
        Some(json!({
            "name": "search.xlf",
            "format": "xliff21",
            "content": SAMPLE_XLIFF21
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let doc_id = imp["document"]["id"].as_str().unwrap();

    let (s, _, filtered) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proj_id}/documents/{doc_id}/segments?search=permanently"),
        Some(&admin.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let arr = filtered.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    assert!(
        arr[0]["source_plain"]
            .as_str()
            .unwrap()
            .contains("permanently")
    );
}

#[tokio::test]
async fn format_conversion_export_from_po_to_xliff21() {
    let (_, app) = make_app();
    let admin = signup_tenant(&app, "Convert Org", "conv@org.test").await;
    let proj_id = create_project(&app, &admin.token, "Convert Project").await;

    let po = "msgid \"Hello\"\nmsgstr \"Hallo\"\n";
    let (s, _, imp) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/documents/import"),
        Some(&admin.token),
        Some(json!({
            "name": "hello.po",
            "format": "po",
            "content": po,
            "source_locale": "en-US",
            "target_locale": "de-DE"
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let doc_id = imp["document"]["id"].as_str().unwrap();

    let (s, _, bytes) = send_raw(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proj_id}/documents/{doc_id}/export?format=xliff21"),
        Some(&admin.token),
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let xlf = String::from_utf8(bytes).unwrap();
    assert!(xlf.contains("<xliff"));
    assert!(xlf.contains("Hello"));
    assert!(xlf.contains("Hallo"));
}

#[tokio::test]
async fn validation_rejects_malformed_xliff_and_invalid_locales() {
    let (_, app) = make_app();
    let admin = signup_tenant(&app, "Valid Org", "valid@org.test").await;

    // Invalid BCP-47 locale rejected
    let (s, _, _) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        Some(&admin.token),
        Some(json!({ "name": "Bad Locale", "source_locale": "12345" })),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);

    let proj_id = create_project(&app, &admin.token, "Valid Project").await;

    // Malformed XLIFF rejected with 422
    let (s, _, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/documents/import"),
        Some(&admin.token),
        Some(json!({
            "name": "broken.xlf",
            "format": "xliff21",
            "content": "<not-xliff><broken"
        })),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn delete_document_and_tm_entry_enforce_tenant_and_rbac() {
    let (_, app) = make_app();
    let admin = signup_tenant(&app, "Cleanup Org", "clean@org.test").await;
    let proj_id = create_project(&app, &admin.token, "Cleanup Project").await;

    let (_, _, imp) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/documents/import"),
        Some(&admin.token),
        Some(json!({ "name": "tmp.xlf", "format": "xliff21", "content": SAMPLE_XLIFF21 })),
    )
    .await;
    let doc_id = imp["document"]["id"].as_str().unwrap();

    let (s, _, del) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{proj_id}/documents/{doc_id}"),
        Some(&admin.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(del["deleted"], true);

    let (s, _, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proj_id}/documents/{doc_id}"),
        Some(&admin.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    let (_, _, tm) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/tm/entries"),
        Some(&admin.token),
        Some(json!({
            "source_locale": "en-US",
            "target_locale": "de-DE",
            "source_text": "Temp",
            "target_text": "Temporär"
        })),
    )
    .await;
    let entry_id = tm["id"].as_str().unwrap();

    let (s, _, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/v1/projects/{proj_id}/tm/entries/{entry_id}"),
        Some(&admin.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
}

#[tokio::test]
async fn tenant_id_spoofing_in_request_body_is_ignored() {
    let (_, app) = make_app();
    let tenant_a = signup_tenant(&app, "Victim Org", "victim@spoof.test").await;
    let tenant_b = signup_tenant(&app, "Attacker Org", "attacker@spoof.test").await;

    // Attacker tries to inject Victim's tenant_id into project creation JSON
    let (s, _, created) = send_json(
        &app,
        Method::POST,
        "/api/v1/projects",
        Some(&tenant_b.token),
        Some(json!({
            "tenant_id": tenant_a.tenant_id,
            "name": "Spoof Attempt",
            "source_locale": "en-US"
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    // Must belong strictly to Tenant B (from verified token), NEVER Tenant A
    assert_eq!(created["tenant_id"], tenant_b.tenant_id);
    assert_ne!(created["tenant_id"], tenant_a.tenant_id);

    // Tenant A's project list remains empty
    let (s, _, list_a) = send_json(
        &app,
        Method::GET,
        "/api/v1/projects",
        Some(&tenant_a.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(list_a.as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn sql_injection_payloads_are_safely_parameterized() {
    let (_, app) = make_app();
    let tenant_a = signup_tenant(&app, "SQLi Victim", "victim@sqli.test").await;
    let tenant_b = signup_tenant(&app, "SQLi Tester", "tester@sqli.test").await;

    let proj_a = create_project(&app, &tenant_a.token, "Secret Vault").await;
    let _ = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_a}/documents/import"),
        Some(&tenant_a.token),
        Some(json!({ "name": "vault.xlf", "format": "xliff21", "content": SAMPLE_XLIFF21 })),
    )
    .await;

    // Tenant B sends SQLi payloads in project name, doc name, and segment search query
    let proj_b = create_project(&app, &tenant_b.token, "'; DROP TABLE projects; --").await;
    let (s, _, imp_b) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_b}/documents/import"),
        Some(&tenant_b.token),
        Some(json!({
            "name": "x' OR '1'='1.xlf",
            "format": "xliff21",
            "content": SAMPLE_XLIFF21
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let doc_b = imp_b["document"]["id"].as_str().unwrap();

    let (s, _, search_res) = send_json(
        &app,
        Method::GET,
        &format!(
            "/api/v1/projects/{proj_b}/documents/{doc_b}/segments?search=%27%20OR%201%3D1%20--"
        ),
        Some(&tenant_b.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(search_res.as_array().unwrap().len(), 0);

    // Victim's project table and data remain completely intact
    let (s, _, got_a) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proj_a}"),
        Some(&tenant_a.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(got_a["name"], "Secret Vault");
}

#[tokio::test]
async fn e2e_fluent_ftl_and_android_xml_import_edit_export() {
    let (_, app) = make_app();
    let admin = signup_tenant(&app, "MultiFmt Org", "fmt@org.test").await;
    let proj_id = create_project(&app, &admin.token, "Mobile & Web").await;

    // 1. Mozilla Fluent .ftl import -> edit -> export
    let ftl = "welcome = Welcome back, { $name }!\nlogout = Sign out\n";
    let (s, _, imp_ftl) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/documents/import"),
        Some(&admin.token),
        Some(json!({
            "name": "app.ftl",
            "format": "ftl",
            "content": ftl,
            "source_locale": "en-US",
            "target_locale": "fr-FR"
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let ftl_doc = imp_ftl["document"]["id"].as_str().unwrap();
    let ftl_seg = imp_ftl["segments"][0]["id"].as_str().unwrap();

    let (s, _, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{proj_id}/segments/{ftl_seg}"),
        Some(&admin.token),
        Some(json!({ "target_text": "Bon retour, { $name } !" })),
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    let (s, _, ftl_bytes) = send_raw(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proj_id}/documents/{ftl_doc}/export"),
        Some(&admin.token),
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let ftl_out = String::from_utf8(ftl_bytes).unwrap();
    assert!(ftl_out.contains("Bon retour, { $name } !"));

    // 2. Android strings.xml import -> edit -> export
    let android_xml = r#"<?xml version="1.0" encoding="utf-8"?>
<resources>
    <string name="app_name">Bifolio</string>
    <string name="save_btn">Save</string>
</resources>"#;
    let (s, _, imp_and) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{proj_id}/documents/import"),
        Some(&admin.token),
        Some(json!({
            "name": "strings.xml",
            "format": "android",
            "content": android_xml,
            "source_locale": "en-US",
            "target_locale": "de-DE"
        })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let and_doc = imp_and["document"]["id"].as_str().unwrap();
    let save_seg = imp_and["segments"][1]["id"].as_str().unwrap();

    let (s, _, _) = send_json(
        &app,
        Method::PATCH,
        &format!("/api/v1/projects/{proj_id}/segments/{save_seg}"),
        Some(&admin.token),
        Some(json!({ "target_text": "Speichern" })),
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    let (s, _, and_bytes) = send_raw(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proj_id}/documents/{and_doc}/export"),
        Some(&admin.token),
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let and_out = String::from_utf8(and_bytes).unwrap();
    assert!(and_out.contains("Speichern"));
}

#[tokio::test]
async fn billing_apply_valid_ed25519_licence_upgrades_tenant_to_site() {
    use bifolio_core::{LicenceClaims, LicenceTier};
    use bifolio_licence::sign_licence;
    use ed25519_dalek::SigningKey;

    let (_, app) = make_app();
    let admin = signup_tenant(&app, "Enterprise Licence Org", "ent@lic.test").await;

    // Embedded dev public key corresponds to all-zeros Ed25519 test seed.
    let signing_key = SigningKey::from_bytes(&[0u8; 32]);
    let claims = LicenceClaims {
        licence_id: "BFL-2026-TEST-001".to_string(),
        tier: LicenceTier::Site,
        holder_email: "ent@lic.test".to_string(),
        holder_org: Some("Enterprise Licence Org".to_string()),
        seats: 50,
        issued_at: "2026-01-01T00:00:00Z".to_string(),
        expires_at: "2030-01-01T00:00:00Z".to_string(),
        key_id: "dev-1".to_string(),
        features: vec!["tms".to_string(), "sso".to_string()],
    };
    let key = sign_licence(&claims, &signing_key).expect("sign licence");

    let (s, _, resp) = send_json(
        &app,
        Method::POST,
        "/api/v1/billing/licence",
        Some(&admin.token),
        Some(json!({ "licence_key": key })),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "apply valid licence failed: {resp}");
    assert_eq!(resp["tenant"]["plan"], "site");
    assert_eq!(resp["tenant"]["seat_limit"], 50);
}

// ===========================================================================
// 11. Static SPA Hosting & API/Tenant Boundary Isolation
// ===========================================================================

#[test]
fn cli_args_parse_static_dir_bind_and_db() {
    let mut cfg = ServerConfig::for_tests();
    let help = cfg
        .apply_cli_args([
            "--static-dir",
            "/tmp/bifolio-web-dist",
            "--bind=127.0.0.1:9091",
            "--db",
            "/tmp/bifolio-test.sqlite",
        ])
        .expect("parse valid CLI args");
    assert!(!help);
    assert_eq!(
        cfg.static_dir.as_deref(),
        Some(std::path::Path::new("/tmp/bifolio-web-dist"))
    );
    assert_eq!(cfg.bind_addr.to_string(), "127.0.0.1:9091");
    assert_eq!(
        cfg.db_path.as_deref(),
        Some(std::path::Path::new("/tmp/bifolio-test.sqlite"))
    );

    let err = cfg
        .apply_cli_args(["--static-dir"])
        .expect_err("missing value should fail");
    assert!(err.contains("--static-dir"));
}

#[tokio::test]
async fn static_spa_hosting_serves_assets_with_wasm_mime_and_preserves_api_tenant_isolation() {
    let tmp_dir =
        std::env::temp_dir().join(format!("bifolio-static-test-{}", uuid::Uuid::new_v4()));
    let assets_dir = tmp_dir.join("assets");
    let tms_dir = tmp_dir.join("tms");
    std::fs::create_dir_all(&assets_dir).expect("create assets dir");
    std::fs::create_dir_all(&tms_dir).expect("create tms dir");

    std::fs::write(
        tmp_dir.join("index.html"),
        "<!doctype html><html><body>ROOT_INDEX</body></html>",
    )
    .expect("write root index");
    std::fs::write(
        tms_dir.join("index.html"),
        "<!doctype html><html><body>TMS_PRERENDER</body></html>",
    )
    .expect("write tms index");
    std::fs::write(assets_dir.join("app.js"), "console.log('bifolio');").expect("write js");
    std::fs::write(assets_dir.join("engine.wasm"), b"\0asm\x01\0\0\0").expect("write wasm");

    let mut cfg = ServerConfig::for_tests();
    cfg.static_dir = Some(tmp_dir.clone());
    let state = AppState::from_config(cfg).expect("init app state with static_dir");
    let app = build_router(state);

    // 1. Root index HTML
    let (s, hdrs, bytes) = send_raw(&app, Method::GET, "/", None, &[], Vec::new()).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        hdrs.get("content-type").unwrap().to_str().unwrap(),
        "text/html; charset=utf-8"
    );
    assert!(String::from_utf8(bytes).unwrap().contains("ROOT_INDEX"));

    // 2. Prerendered /tms route
    let (s, hdrs, bytes) = send_raw(&app, Method::GET, "/tms", None, &[], Vec::new()).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        hdrs.get("content-type").unwrap().to_str().unwrap(),
        "text/html; charset=utf-8"
    );
    assert!(String::from_utf8(bytes).unwrap().contains("TMS_PRERENDER"));

    // 3. SPA fallback for unknown client route
    let (s, _, bytes) = send_raw(
        &app,
        Method::GET,
        "/tms/projects/some-client-view",
        None,
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert!(String::from_utf8(bytes).unwrap().contains("ROOT_INDEX"));

    // 4. Proper JS & WASM MIME types
    let (s, hdrs, _) = send_raw(&app, Method::GET, "/assets/app.js", None, &[], Vec::new()).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        hdrs.get("content-type").unwrap().to_str().unwrap(),
        "application/javascript; charset=utf-8"
    );

    let (s, hdrs, wasm_bytes) = send_raw(
        &app,
        Method::GET,
        "/assets/engine.wasm",
        None,
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        hdrs.get("content-type").unwrap().to_str().unwrap(),
        "application/wasm"
    );
    assert_eq!(wasm_bytes, b"\0asm\x01\0\0\0");

    // 5. Missing file asset with extension returns 404 (not HTML)
    let (s, _, _) = send_raw(
        &app,
        Method::GET,
        "/assets/missing.wasm",
        None,
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // 6. Path traversal attempt is rejected
    let (s, _, _) = send_raw(
        &app,
        Method::GET,
        "/assets/../../etc/passwd",
        None,
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    // 7. Unknown /api/v1/* returns JSON 404 (never SPA HTML)
    let (s, hdrs, body) = send_json(&app, Method::GET, "/api/v1/nonexistent", None, None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert!(
        hdrs.get("content-type")
            .unwrap()
            .to_str()
            .unwrap()
            .contains("application/json")
    );
    assert_eq!(body["error"]["code"], "not_found");

    // 8. Existing /api/v1/* auth and tenant isolation still hold with static_dir active
    let (s, _, _) = send_json(&app, Method::GET, "/api/v1/projects", None, None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    let tenant_a = signup_tenant(&app, "Static Org A", "a@static.test").await;
    let tenant_b = signup_tenant(&app, "Static Org B", "b@static.test").await;
    let proj_a = create_project(&app, &tenant_a.token, "Tenant A Static Project").await;

    let (s, _, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{proj_a}"),
        Some(&tenant_b.token),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // 9. /health remains JSON
    let (s, _, health_body) = send_json(&app, Method::GET, "/health", None, None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(health_body["status"], "ok");

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

async fn import_document(
    app: &Router,
    token: &str,
    project_id: &str,
    name: &str,
    content: &str,
) -> Value {
    let (s, _, body) = send_json(
        app,
        Method::POST,
        &format!("/api/v1/projects/{project_id}/documents/import"),
        Some(token),
        Some(json!({ "name": name, "format": "auto", "content": content })),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "import {name}: {body}");
    body
}

#[tokio::test]
async fn auto_import_reads_the_xliff_version_from_the_file() {
    let (_, app) = make_app();
    let admin = signup_tenant(&app, "XLIFF Studio", "admin@xliff.test").await;
    let project = create_project(&app, &admin.token, "XLIFF").await;
    let xliff12 = r#"<?xml version="1.0"?><xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2"><file original="a.txt" source-language="en" target-language="de" datatype="plaintext"><body><trans-unit id="1"><source>Save</source><target>Speichern</target></trans-unit></body></file></xliff>"#;
    for name in ["app.xlf", "app.xliff"] {
        let imported = import_document(&app, &admin.token, &project, name, xliff12).await;
        assert_eq!(imported["segments"].as_array().map(Vec::len), Some(1));
        assert_eq!(imported["segments"][0]["target_plain"], "Speichern");
    }
    let imported = import_document(&app, &admin.token, &project, "v2.xlf", SAMPLE_XLIFF21).await;
    assert!(!imported["segments"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn trados_comments_reach_reviewers_and_the_exported_file() {
    let (_, app) = make_app();
    let admin = signup_tenant(&app, "Trados Studio", "admin@trados.test").await;
    let project = create_project(&app, &admin.token, "Trados").await;
    let content = r#"<xliff xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" xmlns="urn:oasis:names:tc:xliff:document:1.2" version="1.2"><doc-info xmlns="http://sdl.com/FileTypes/SdlXliff/1.0"><cmt-defs><cmt-def id="c1"><Comments><Comment severity="High" user="Ana" date="2026-11-04T10:00:00" version="1.0">Wrong product name.</Comment></Comments></cmt-def></cmt-defs></doc-info><file original="a.docx" source-language="en" target-language="nl" datatype="x"><body><trans-unit id="u"><source>Small.</source><seg-source><mrk mtype="seg" mid="1">Small.</mrk></seg-source><target><mrk mtype="seg" mid="1"><mrk mtype="x-sdl-comment" sdl:cid="c1">Klein.</mrk></mrk></target><sdl:seg-defs><sdl:seg id="1" conf="Draft"/></sdl:seg-defs></trans-unit></body></file></xliff>"#;
    let imported = import_document(&app, &admin.token, &project, "a.sdlxliff", content).await;
    let seg_id = imported["segments"][0]["id"].as_str().unwrap();
    let doc_id = imported["segments"][0]["document_id"].as_str().unwrap();
    let seg_url = format!("/api/v1/projects/{project}/segments/{seg_id}");

    let (s, _, detail) = send_json(&app, Method::GET, &seg_url, Some(&admin.token), None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(detail["imported_notes"][0]["author"], "Ana");
    assert_eq!(detail["imported_notes"][0]["text"], "Wrong product name.");

    let (s, _, _) = send_json(
        &app,
        Method::PATCH,
        &seg_url,
        Some(&admin.token),
        Some(json!({ "target_text": "Mini.", "approved": true, "state": "reviewed" })),
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    let (s, _, bytes) = send_raw(
        &app,
        Method::GET,
        &format!("/api/v1/projects/{project}/documents/{doc_id}/export"),
        Some(&admin.token),
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let exported = String::from_utf8(bytes).unwrap();
    for expected in [
        r#"<cmt-def id="c1">"#,
        "Wrong product name.",
        r#"sdl:cid="c1">Mini.</mrk>"#,
        r#"conf="ApprovedTranslation""#,
    ] {
        assert!(
            exported.contains(expected),
            "missing {expected}: {exported}"
        );
    }
}

#[tokio::test]
async fn nested_documents_do_not_stop_the_server() {
    let (_, app) = make_app();
    let admin = signup_tenant(&app, "Nested", "admin@nested.test").await;
    let project = create_project(&app, &admin.token, "Nested").await;
    let message = format!(
        "{}x{}",
        "{a, select, other {".repeat(5_000),
        "}}".repeat(5_000)
    );
    let content = format!(
        r#"<xliff version="1.2"><file original="a" source-language="en" target-language="de"><body><trans-unit id="1"><source>{message}</source><target>{message}</target></trans-unit></body></file></xliff>"#
    );
    let imported = import_document(&app, &admin.token, &project, "a.xlf", &content).await;
    let doc_id = imported["segments"][0]["document_id"].as_str().unwrap();
    let (s, _, report) = send_json(
        &app,
        Method::POST,
        &format!("/api/v1/projects/{project}/documents/{doc_id}/lqa"),
        Some(&admin.token),
        Some(json!({})),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED, "{report}");
    assert!(report.to_string().contains("nested too deeply"));
}

#[tokio::test]
async fn tm_lookups_see_every_write_at_once() {
    let dir = std::env::temp_dir().join(format!("bifolio-tm-{}", uuid::Uuid::new_v4()));
    let mut on_disk = ServerConfig::for_tests();
    on_disk.db_path = Some(dir.join("server.db"));
    for cfg in [ServerConfig::for_tests(), on_disk] {
        let (_, app) = make_app_with_config(cfg);
        let admin = signup_tenant(&app, "TM Studio", "admin@tm.test").await;
        let a = create_project(&app, &admin.token, "Project A").await;
        let b = create_project(&app, &admin.token, "Project B").await;
        let query = async |project: &str| {
            let (s, _, body) = send_json(
                &app,
                Method::POST,
                &format!("/api/v1/projects/{project}/tm/query"),
                Some(&admin.token),
                Some(json!({ "source_text": "Open the file", "source_locale": "en", "target_locale": "de" })),
            )
            .await;
            assert_eq!(s, StatusCode::OK, "{body}");
            let target = body["matches"].to_string();
            (body["total_tm_units"].as_u64().unwrap(), target)
        };
        let save = async |project: &str, id: Option<&str>, target: &str, tenant_wide: bool| {
            let (s, _, body) = send_json(
                &app,
                Method::POST,
                &format!("/api/v1/projects/{project}/tm/entries"),
                Some(&admin.token),
                Some(json!({
                    "id": id, "source_text": "Open the file", "target_text": target,
                    "source_locale": "en", "target_locale": "de", "tenant_wide": tenant_wide
                })),
            )
            .await;
            assert!(s.is_success(), "{body}");
            body["id"].as_str().unwrap().to_string()
        };

        // Load both memories while empty, so every later answer depends on the updates.
        assert_eq!(query(&a).await.0, 0);
        assert_eq!(query(&b).await.0, 0);

        let id = save(&a, None, "Datei erste", false).await;
        let (count, target) = query(&a).await;
        assert_eq!(count, 1);
        assert!(target.contains("Datei erste"), "{target}");
        assert_eq!(
            query(&b).await.0,
            0,
            "project entries stay in their project"
        );

        // Updating from another project keeps the entry where it was.
        save(&b, Some(&id), "Datei zweite", false).await;
        let (count, target) = query(&a).await;
        assert_eq!(count, 1);
        assert!(target.contains("Datei zweite"), "{target}");
        assert_eq!(query(&b).await.0, 0);

        save(&a, None, "Datei alle", true).await;
        assert_eq!(query(&a).await.0, 2);
        assert_eq!(query(&b).await.0, 1);

        let (s, _, _) = send_json(
            &app,
            Method::DELETE,
            &format!("/api/v1/projects/{a}/tm/entries/{id}"),
            Some(&admin.token),
            None,
        )
        .await;
        assert!(s.is_success());
        assert_eq!(query(&a).await.0, 1);
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn seat_limit_holds_for_reactivation_and_after_a_downgrade() {
    let (_, app) = make_app();
    let admin = signup_tenant(&app, "Seats", "admin@seats.test").await;
    upgrade_tenant_via_webhook(&app, &admin.tenant_id, "team", 3, "evt_seats_up").await;

    let add = async |email: &str| {
        send_json(
            &app,
            Method::POST,
            "/api/v1/auth/members",
            Some(&admin.token),
            Some(json!({ "email": email, "password": "RolePassword!2026", "role": "translator" })),
        )
        .await
    };
    let set_active = async |id: &str, active: bool| {
        send_json(
            &app,
            Method::PATCH,
            &format!("/api/v1/auth/members/{id}"),
            Some(&admin.token),
            Some(json!({ "active": active })),
        )
        .await
        .0
    };
    let login = async |email: &str| {
        let (s, _, body) = send_json(
            &app,
            Method::POST,
            "/api/v1/auth/login",
            None,
            Some(json!({ "email": email, "password": "RolePassword!2026" })),
        )
        .await;
        (s, body["token"].as_str().unwrap_or_default().to_string())
    };
    let me = async |token: &str| {
        send_json(&app, Method::GET, "/api/v1/auth/me", Some(token), None)
            .await
            .0
    };

    let first = add("first@seats.test").await.2["id"]
        .as_str()
        .unwrap()
        .to_string();
    let second = add("second@seats.test").await.2["id"]
        .as_str()
        .unwrap()
        .to_string();

    // Swap a member out, fill the seat, then try to bring the first one back.
    assert_eq!(set_active(&first, false).await, StatusCode::OK);
    assert_eq!(add("third@seats.test").await.0, StatusCode::CREATED);
    assert_eq!(set_active(&first, true).await, StatusCode::PAYMENT_REQUIRED);
    assert_eq!(
        add("fourth@seats.test").await.0,
        StatusCode::PAYMENT_REQUIRED
    );
    // Updating a member who is already active needs no free seat.
    assert_eq!(set_active(&second, true).await, StatusCode::OK);

    let (_, second_token) = login("second@seats.test").await;
    let (_, third_token) = login("third@seats.test").await;
    assert_eq!(me(&second_token).await, StatusCode::OK);
    assert_eq!(me(&third_token).await, StatusCode::OK);

    // Two seats for three active members: the admin and the longest-standing member keep theirs.
    upgrade_tenant_via_webhook(&app, &admin.tenant_id, "team", 2, "evt_seats_down").await;
    assert_eq!(me(&admin.token).await, StatusCode::OK);
    assert_eq!(me(&second_token).await, StatusCode::OK);
    assert_eq!(me(&third_token).await, StatusCode::PAYMENT_REQUIRED);
    assert_eq!(
        login("third@seats.test").await.0,
        StatusCode::PAYMENT_REQUIRED
    );

    // The admin chooses who works by deactivating someone else.
    assert_eq!(set_active(&second, false).await, StatusCode::OK);
    assert_eq!(me(&third_token).await, StatusCode::OK);
    assert_eq!(
        set_active(&second, true).await,
        StatusCode::PAYMENT_REQUIRED
    );

    // Paying for the seat again restores access with nothing else to do.
    upgrade_tenant_via_webhook(&app, &admin.tenant_id, "team", 3, "evt_seats_up_again").await;
    assert_eq!(set_active(&second, true).await, StatusCode::OK);
    assert_eq!(me(&second_token).await, StatusCode::OK);
}
