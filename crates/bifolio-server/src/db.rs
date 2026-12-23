//! Multi-tenant SQLite WAL persistence layer for `bifolio-server`.
//!
//! Security invariant: every tenant-scoped query explicitly requires `tenant_id` extracted from a
//! verified `AuthContext` and binds all values via parameterized `rusqlite::params![]` — never via
//! string interpolation.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use bifolio_core::{
    Document, Glossary, LicenceTier, LocaleId, MatchOrigin, RichText, SegmentState, SourceFormat,
    TmUnit,
};
use bifolio_tm::SqliteTmStore;
use chrono::Utc;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::Role;
use crate::error::{ApiError, ApiResult};
use crate::tm_cache::TmCache;

/// Tenant / organization record with subscription tier and seat quota.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TenantRecord {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub plan: LicenceTier,
    pub seat_limit: u32,
    pub stripe_customer_id: Option<String>,
    pub stripe_subscription_id: Option<String>,
    pub licence_key: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// Tenant user record (password hash intentionally never serialized to API responses).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserRecord {
    pub id: String,
    pub tenant_id: String,
    pub email: String,
    pub display_name: String,
    #[serde(skip_serializing)]
    pub password_hash: String,
    pub role: Role,
    pub active: bool,
    pub created_at: String,
    pub updated_at: String,
}

/// Multi-locale localization project scoped to a tenant.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectRecord {
    pub id: String,
    pub tenant_id: String,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub source_locale: String,
    pub target_locales: Vec<String>,
    pub created_by: String,
    pub created_at: String,
    pub updated_at: String,
}

/// Summary statistics for a project.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectStats {
    pub project_id: String,
    pub document_count: usize,
    pub segment_count: usize,
    pub translated_count: usize,
    pub approved_count: usize,
    pub tm_entry_count: usize,
    pub glossary_count: usize,
    pub lqa_run_count: usize,
    pub latest_mqm_score: Option<f64>,
}

/// Stored localization document metadata (IR payload kept separate on list views).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentRecord {
    pub id: String,
    pub tenant_id: String,
    pub project_id: String,
    pub name: String,
    pub original_path: String,
    pub source_format: SourceFormat,
    pub source_locale: String,
    pub target_locale: Option<String>,
    pub segment_count: usize,
    pub translated_count: usize,
    pub approved_count: usize,
    pub created_by: String,
    pub created_at: String,
    pub updated_at: String,
}

/// Full document payload including serialized `bifolio_core::Document` IR.
#[derive(Debug, Clone)]
pub struct DocumentWithIr {
    pub meta: DocumentRecord,
    pub document_ir_json: String,
}

/// Indexed translation segment stored in SQLite for fast CAT editing and revision history.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentRecord {
    pub id: String,
    pub tenant_id: String,
    pub project_id: String,
    pub document_id: String,
    pub file_id: String,
    pub unit_id: String,
    pub segment_key: String,
    pub ord: i64,
    pub source: RichText,
    pub source_plain: String,
    pub target: Option<RichText>,
    pub target_plain: Option<String>,
    pub state: SegmentState,
    pub locked: bool,
    pub approved: bool,
    pub match_origin: Option<MatchOrigin>,
    pub match_score: Option<u8>,
    pub updated_by: Option<String>,
    pub updated_at: String,
}

/// Immutable segment edit revision record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentRevisionRecord {
    pub id: String,
    pub tenant_id: String,
    pub segment_id: String,
    pub revision_no: i64,
    pub previous_target_plain: Option<String>,
    pub new_target_plain: Option<String>,
    pub previous_state: SegmentState,
    pub new_state: SegmentState,
    pub edited_by: String,
    pub comment: Option<String>,
    pub created_at: String,
}

/// Translator / reviewer comment attached to a segment.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentCommentRecord {
    pub id: String,
    pub tenant_id: String,
    pub project_id: String,
    pub document_id: String,
    pub segment_id: String,
    pub author_id: String,
    pub author_email: String,
    pub body: String,
    pub resolved: bool,
    pub created_at: String,
}

/// Shared tenant-scoped Translation Memory entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TmEntryRecord {
    pub id: String,
    pub tenant_id: String,
    pub project_id: Option<String>,
    pub source_locale: String,
    pub target_locale: String,
    pub source: RichText,
    pub source_plain: String,
    pub target: RichText,
    pub target_plain: String,
    pub prev_context: Option<String>,
    pub next_context: Option<String>,
    pub key_context: Option<String>,
    pub origin: MatchOrigin,
    pub domain: Option<String>,
    pub usage_count: u64,
    pub created_by: String,
    pub created_at: String,
    pub updated_at: String,
}

/// Stored TBX v3 glossary scoped to a tenant/project.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlossaryRecord {
    pub id: String,
    pub tenant_id: String,
    pub project_id: Option<String>,
    pub name: String,
    pub source_locale: String,
    pub entry_count: usize,
    pub created_by: String,
    pub created_at: String,
    pub updated_at: String,
}

/// Stored LQA run summary and report payloads.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LqaRunRecord {
    pub id: String,
    pub tenant_id: String,
    pub project_id: String,
    pub document_id: String,
    pub mqm_score: f64,
    pub passed: bool,
    pub issue_count: usize,
    pub critical_count: usize,
    pub error_count: usize,
    pub warning_count: usize,
    pub triggered_by: String,
    pub created_at: String,
}

/// Full LQA run including serialized report and SARIF JSON.
#[derive(Debug, Clone)]
pub struct LqaRunWithPayloads {
    pub summary: LqaRunRecord,
    pub report_json: String,
    pub sarif_json: String,
}

/// Append-only audit log entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditLogRecord {
    pub id: String,
    pub tenant_id: String,
    pub actor_user_id: Option<String>,
    pub actor_email: Option<String>,
    pub action: String,
    pub resource_type: String,
    pub resource_id: Option<String>,
    pub detail: serde_json::Value,
    pub ip_addr: Option<String>,
    pub created_at: String,
}

/// Input parameters for creating a document with its initial segments.
#[derive(Debug)]
pub struct NewDocumentInput<'a> {
    pub tenant_id: &'a str,
    pub project_id: &'a str,
    pub name: &'a str,
    pub original_path: &'a str,
    pub doc: &'a Document,
    pub created_by: &'a str,
}

/// Input parameters for updating a segment and recording a revision.
#[derive(Debug)]
pub struct UpdateSegmentInput<'a> {
    pub tenant_id: &'a str,
    pub project_id: &'a str,
    pub segment_id: &'a str,
    pub target: Option<RichText>,
    pub state: Option<SegmentState>,
    pub approved: Option<bool>,
    pub locked: Option<bool>,
    pub match_origin: Option<MatchOrigin>,
    pub match_score: Option<u8>,
    pub edited_by: &'a str,
    pub comment: Option<&'a str>,
}

/// Input parameters for adding a collaboration comment on a segment.
#[derive(Debug)]
pub struct NewSegmentCommentInput<'a> {
    pub tenant_id: &'a str,
    pub project_id: &'a str,
    pub document_id: &'a str,
    pub segment_id: &'a str,
    pub author_id: &'a str,
    pub author_email: &'a str,
    pub body: &'a str,
}

/// Input parameters for inserting/upserting a TM entry.
#[derive(Debug)]
pub struct UpsertTmEntryInput<'a> {
    pub id: Option<&'a str>,
    pub tenant_id: &'a str,
    pub project_id: Option<&'a str>,
    pub source_locale: &'a str,
    pub target_locale: &'a str,
    pub source: &'a RichText,
    pub target: &'a RichText,
    pub prev_context: Option<&'a str>,
    pub next_context: Option<&'a str>,
    pub key_context: Option<&'a str>,
    pub origin: MatchOrigin,
    pub domain: Option<&'a str>,
    pub created_by: &'a str,
}

/// Input parameters for persisting an LQA run.
#[derive(Debug)]
pub struct NewLqaRunInput<'a> {
    pub tenant_id: &'a str,
    pub project_id: &'a str,
    pub document_id: &'a str,
    pub mqm_score: f64,
    pub passed: bool,
    pub issue_count: usize,
    pub critical_count: usize,
    pub error_count: usize,
    pub warning_count: usize,
    pub report_json: &'a str,
    pub sarif_json: &'a str,
    pub triggered_by: &'a str,
}

/// Input parameters for appending an immutable audit log record.
#[derive(Debug)]
pub struct NewAuditLogInput<'a> {
    pub tenant_id: &'a str,
    pub actor_user_id: Option<&'a str>,
    pub actor_email: Option<&'a str>,
    pub action: &'a str,
    pub resource_type: &'a str,
    pub resource_id: Option<&'a str>,
    pub detail: serde_json::Value,
    pub ip_addr: Option<&'a str>,
}

/// Thread-safe multi-tenant SQLite WAL store.
#[derive(Debug, Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
    /// Path of the database file, or `None` for an in-memory database.
    path: Option<Arc<Path>>,
    /// Loaded translation memories, kept current by every TM write below.
    tm_cache: TmCache,
}

impl Database {
    /// Open or create a persistent SQLite WAL database at `path`.
    pub fn open(path: impl AsRef<Path>) -> ApiResult<Self> {
        let path = path.as_ref();
        let conn = Connection::open(path)?;
        let is_file = !path.as_os_str().is_empty() && path != Path::new(":memory:");
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
            path: is_file.then(|| Arc::from(path)),
            tm_cache: TmCache::default(),
        };
        db.init_schema()?;
        Ok(db)
    }

    /// Open an isolated in-memory SQLite database (ideal for integration tests).
    pub fn open_in_memory() -> ApiResult<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
            path: None,
            tm_cache: TmCache::default(),
        };
        db.init_schema()?;
        Ok(db)
    }

    fn lock(&self) -> ApiResult<MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|e| ApiError::Internal(format!("database mutex poisoned: {e}")))
    }

    fn init_schema(&self) -> ApiResult<()> {
        let conn = self.lock()?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;
             PRAGMA temp_store = MEMORY;

             CREATE TABLE IF NOT EXISTS tenants (
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 slug TEXT NOT NULL UNIQUE,
                 plan TEXT NOT NULL DEFAULT 'free',
                 seat_limit INTEGER NOT NULL DEFAULT 1,
                 stripe_customer_id TEXT UNIQUE,
                 stripe_subscription_id TEXT,
                 licence_key TEXT,
                 created_at TEXT NOT NULL,
                 updated_at TEXT NOT NULL
             );

             CREATE TABLE IF NOT EXISTS users (
                 id TEXT PRIMARY KEY,
                 tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
                 email TEXT NOT NULL UNIQUE,
                 display_name TEXT NOT NULL,
                 password_hash TEXT NOT NULL,
                 role TEXT NOT NULL,
                 active INTEGER NOT NULL DEFAULT 1,
                 created_at TEXT NOT NULL,
                 updated_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_users_tenant ON users(tenant_id);

             CREATE TABLE IF NOT EXISTS revoked_tokens (
                 jti TEXT PRIMARY KEY,
                 tenant_id TEXT NOT NULL,
                 expires_at INTEGER NOT NULL,
                 revoked_at TEXT NOT NULL
             );

             CREATE TABLE IF NOT EXISTS projects (
                 id TEXT PRIMARY KEY,
                 tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
                 name TEXT NOT NULL,
                 slug TEXT NOT NULL,
                 description TEXT,
                 source_locale TEXT NOT NULL,
                 target_locales_json TEXT NOT NULL,
                 created_by TEXT NOT NULL,
                 created_at TEXT NOT NULL,
                 updated_at TEXT NOT NULL,
                 UNIQUE(tenant_id, slug)
             );
             CREATE INDEX IF NOT EXISTS idx_projects_tenant ON projects(tenant_id);

             CREATE TABLE IF NOT EXISTS documents (
                 id TEXT PRIMARY KEY,
                 tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
                 project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                 name TEXT NOT NULL,
                 original_path TEXT NOT NULL,
                 source_format TEXT NOT NULL,
                 source_locale TEXT NOT NULL,
                 target_locale TEXT,
                 document_ir_json TEXT NOT NULL,
                 segment_count INTEGER NOT NULL DEFAULT 0,
                 translated_count INTEGER NOT NULL DEFAULT 0,
                 approved_count INTEGER NOT NULL DEFAULT 0,
                 created_by TEXT NOT NULL,
                 created_at TEXT NOT NULL,
                 updated_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_documents_tenant_project ON documents(tenant_id, project_id);

             CREATE TABLE IF NOT EXISTS segments (
                 id TEXT PRIMARY KEY,
                 tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
                 project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                 document_id TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
                 file_id TEXT NOT NULL,
                 unit_id TEXT NOT NULL,
                 segment_key TEXT NOT NULL,
                 ord INTEGER NOT NULL,
                 source_json TEXT NOT NULL,
                 source_plain TEXT NOT NULL,
                 target_json TEXT,
                 target_plain TEXT,
                 state TEXT NOT NULL,
                 locked INTEGER NOT NULL DEFAULT 0,
                 approved INTEGER NOT NULL DEFAULT 0,
                 match_origin TEXT,
                 match_score INTEGER,
                 updated_by TEXT,
                 updated_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_segments_tenant_doc ON segments(tenant_id, document_id, ord);
             CREATE INDEX IF NOT EXISTS idx_segments_tenant_project ON segments(tenant_id, project_id);

             CREATE TABLE IF NOT EXISTS segment_revisions (
                 id TEXT PRIMARY KEY,
                 tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
                 segment_id TEXT NOT NULL REFERENCES segments(id) ON DELETE CASCADE,
                 revision_no INTEGER NOT NULL,
                 previous_target_plain TEXT,
                 new_target_plain TEXT,
                 previous_state TEXT NOT NULL,
                 new_state TEXT NOT NULL,
                 edited_by TEXT NOT NULL,
                 comment TEXT,
                 created_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_seg_rev_tenant_seg ON segment_revisions(tenant_id, segment_id, revision_no);

             CREATE TABLE IF NOT EXISTS segment_comments (
                 id TEXT PRIMARY KEY,
                 tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
                 project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                 document_id TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
                 segment_id TEXT NOT NULL REFERENCES segments(id) ON DELETE CASCADE,
                 author_id TEXT NOT NULL,
                 author_email TEXT NOT NULL,
                 body TEXT NOT NULL,
                 resolved INTEGER NOT NULL DEFAULT 0,
                 created_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_seg_comments_tenant_seg ON segment_comments(tenant_id, segment_id);

             CREATE TABLE IF NOT EXISTS tm_entries (
                 id TEXT PRIMARY KEY,
                 tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
                 project_id TEXT,
                 source_locale TEXT NOT NULL,
                 target_locale TEXT NOT NULL,
                 source_json TEXT NOT NULL,
                 source_plain TEXT NOT NULL,
                 target_json TEXT NOT NULL,
                 target_plain TEXT NOT NULL,
                 prev_context TEXT,
                 next_context TEXT,
                 key_context TEXT,
                 origin TEXT NOT NULL,
                 domain TEXT,
                 usage_count INTEGER NOT NULL DEFAULT 1,
                 created_by TEXT NOT NULL,
                 created_at TEXT NOT NULL,
                 updated_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_tm_tenant_locales ON tm_entries(tenant_id, source_locale, target_locale);

             CREATE TABLE IF NOT EXISTS glossaries (
                 id TEXT PRIMARY KEY,
                 tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
                 project_id TEXT,
                 name TEXT NOT NULL,
                 source_locale TEXT NOT NULL,
                 tbx_xml TEXT,
                 glossary_json TEXT NOT NULL,
                 entry_count INTEGER NOT NULL DEFAULT 0,
                 created_by TEXT NOT NULL,
                 created_at TEXT NOT NULL,
                 updated_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_glossaries_tenant_project ON glossaries(tenant_id, project_id);

             CREATE TABLE IF NOT EXISTS lqa_runs (
                 id TEXT PRIMARY KEY,
                 tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
                 project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                 document_id TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
                 mqm_score REAL NOT NULL,
                 passed INTEGER NOT NULL,
                 issue_count INTEGER NOT NULL,
                 critical_count INTEGER NOT NULL,
                 error_count INTEGER NOT NULL,
                 warning_count INTEGER NOT NULL,
                 report_json TEXT NOT NULL,
                 sarif_json TEXT NOT NULL,
                 triggered_by TEXT NOT NULL,
                 created_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_lqa_tenant_doc ON lqa_runs(tenant_id, document_id, created_at);

             CREATE TABLE IF NOT EXISTS audit_logs (
                 id TEXT PRIMARY KEY,
                 tenant_id TEXT NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
                 actor_user_id TEXT,
                 actor_email TEXT,
                 action TEXT NOT NULL,
                 resource_type TEXT NOT NULL,
                 resource_id TEXT,
                 detail_json TEXT NOT NULL,
                 ip_addr TEXT,
                 created_at TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_audit_tenant_created ON audit_logs(tenant_id, created_at);

             CREATE TRIGGER IF NOT EXISTS trg_audit_logs_no_update
             BEFORE UPDATE ON audit_logs
             BEGIN
                 SELECT RAISE(ABORT, 'audit_logs are immutable');
             END;

             CREATE TRIGGER IF NOT EXISTS trg_audit_logs_no_delete
             BEFORE DELETE ON audit_logs
             BEGIN
                 SELECT RAISE(ABORT, 'audit_logs are immutable');
             END;

             CREATE TABLE IF NOT EXISTS stripe_events (
                 event_id TEXT PRIMARY KEY,
                 event_type TEXT NOT NULL,
                 tenant_id TEXT,
                 payload_hash TEXT NOT NULL,
                 processed_at TEXT NOT NULL
             );",
        )?;
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Tenants & Users
    // -----------------------------------------------------------------------

    /// Atomically create a new tenant organization and its founding Admin user.
    pub fn create_tenant_with_admin(
        &self,
        org_name: &str,
        email: &str,
        display_name: &str,
        password_hash: &str,
        plan: LicenceTier,
    ) -> ApiResult<(TenantRecord, UserRecord)> {
        let now = Utc::now().to_rfc3339();
        let tenant_id = Uuid::new_v4().to_string();
        let user_id = Uuid::new_v4().to_string();
        let slug = format!(
            "{}-{}",
            slugify(org_name),
            tenant_id.split('-').next().unwrap_or("org")
        );
        let seat_limit = plan.default_seats();

        let mut conn = self.lock()?;
        let tx = conn.transaction()?;

        tx.execute(
            "INSERT INTO tenants (id, name, slug, plan, seat_limit, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                tenant_id,
                org_name,
                slug,
                tier_to_str(plan),
                i64::from(seat_limit),
                now,
                now
            ],
        )?;

        tx.execute(
            "INSERT INTO users (id, tenant_id, email, display_name, password_hash, role, active, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?8)",
            params![
                user_id,
                tenant_id,
                email,
                display_name,
                password_hash,
                Role::Admin.as_str(),
                now,
                now
            ],
        )?;

        tx.commit()?;

        let tenant = TenantRecord {
            id: tenant_id.clone(),
            name: org_name.to_string(),
            slug,
            plan,
            seat_limit,
            stripe_customer_id: None,
            stripe_subscription_id: None,
            licence_key: None,
            created_at: now.clone(),
            updated_at: now.clone(),
        };
        let user = UserRecord {
            id: user_id,
            tenant_id,
            email: email.to_string(),
            display_name: display_name.to_string(),
            password_hash: password_hash.to_string(),
            role: Role::Admin,
            active: true,
            created_at: now.clone(),
            updated_at: now,
        };
        Ok((tenant, user))
    }

    /// Fetch a tenant by its verified `tenant_id`.
    pub fn get_tenant(&self, tenant_id: &str) -> ApiResult<Option<TenantRecord>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, name, slug, plan, seat_limit, stripe_customer_id, stripe_subscription_id, licence_key, created_at, updated_at
             FROM tenants WHERE id = ?1",
            params![tenant_id],
            row_to_tenant,
        )
        .optional()
        .map_err(Into::into)
    }

    /// Look up a tenant by its linked Stripe customer ID (for billing webhooks).
    pub fn find_tenant_by_stripe_customer(
        &self,
        stripe_customer_id: &str,
    ) -> ApiResult<Option<TenantRecord>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, name, slug, plan, seat_limit, stripe_customer_id, stripe_subscription_id, licence_key, created_at, updated_at
             FROM tenants WHERE stripe_customer_id = ?1",
            params![stripe_customer_id],
            row_to_tenant,
        )
        .optional()
        .map_err(Into::into)
    }

    /// Update a tenant's subscription tier, seat limit, and optional Stripe identifiers.
    pub fn update_tenant_plan(
        &self,
        tenant_id: &str,
        plan: LicenceTier,
        seat_limit: u32,
        stripe_customer_id: Option<&str>,
        stripe_subscription_id: Option<&str>,
    ) -> ApiResult<TenantRecord> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock()?;
        let updated = conn.execute(
            "UPDATE tenants
             SET plan = ?1,
                 seat_limit = ?2,
                 stripe_customer_id = COALESCE(?3, stripe_customer_id),
                 stripe_subscription_id = COALESCE(?4, stripe_subscription_id),
                 updated_at = ?5
             WHERE id = ?6",
            params![
                tier_to_str(plan),
                i64::from(seat_limit.max(1)),
                stripe_customer_id,
                stripe_subscription_id,
                now,
                tenant_id
            ],
        )?;
        if updated == 0 {
            return Err(ApiError::NotFound("tenant not found".to_string()));
        }
        drop(conn);
        self.get_tenant(tenant_id)?
            .ok_or_else(|| ApiError::NotFound("tenant not found".to_string()))
    }

    /// Apply a verified offline Ed25519 licence key to a tenant, updating plan and seat quota.
    pub fn update_tenant_licence(
        &self,
        tenant_id: &str,
        plan: LicenceTier,
        seat_limit: u32,
        licence_key: &str,
    ) -> ApiResult<TenantRecord> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock()?;
        let updated = conn.execute(
            "UPDATE tenants
             SET plan = ?1, seat_limit = ?2, licence_key = ?3, updated_at = ?4
             WHERE id = ?5",
            params![
                tier_to_str(plan),
                i64::from(seat_limit.max(1)),
                licence_key,
                now,
                tenant_id
            ],
        )?;
        if updated == 0 {
            return Err(ApiError::NotFound("tenant not found".to_string()));
        }
        drop(conn);
        self.get_tenant(tenant_id)?
            .ok_or_else(|| ApiError::NotFound("tenant not found".to_string()))
    }

    /// Fetch user by globally unique login email.
    pub fn get_user_by_email(&self, email: &str) -> ApiResult<Option<UserRecord>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, tenant_id, email, display_name, password_hash, role, active, created_at, updated_at
             FROM users WHERE email = ?1",
            params![email],
            row_to_user,
        )
        .optional()
        .map_err(Into::into)
    }

    /// Fetch user strictly scoped to `tenant_id`.
    pub fn get_user_by_id(&self, tenant_id: &str, user_id: &str) -> ApiResult<Option<UserRecord>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, tenant_id, email, display_name, password_hash, role, active, created_at, updated_at
             FROM users WHERE tenant_id = ?1 AND id = ?2",
            params![tenant_id, user_id],
            row_to_user,
        )
        .optional()
        .map_err(Into::into)
    }

    /// Count active users in `tenant_id` (used to enforce seat quotas).
    pub fn count_active_members(&self, tenant_id: &str) -> ApiResult<u32> {
        let conn = self.lock()?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM users WHERE tenant_id = ?1 AND active = 1",
            params![tenant_id],
            |row| row.get(0),
        )?;
        Ok(count.max(0) as u32)
    }

    /// True if an active member holds one of the seats the tenant pays for.
    ///
    /// A plan downgrade can leave more active members than seats. Nobody is deactivated:
    /// seats go to admins first, then to the longest-standing members, and the rest are
    /// refused until a seat is freed or the plan is upgraded again.
    pub fn member_has_seat(&self, tenant_id: &str, user_id: &str) -> ApiResult<bool> {
        let conn = self.lock()?;
        let seat_limit = seat_limit(&conn, tenant_id)?;
        let mut stmt = conn.prepare_cached(
            "SELECT id FROM users WHERE tenant_id = ?1 AND active = 1
             ORDER BY (role = 'admin') DESC, created_at ASC, id ASC LIMIT ?2",
        )?;
        let mut seated = stmt.query_map(params![tenant_id, seat_limit], |row| {
            row.get::<_, String>(0)
        })?;
        Ok(seated.any(|id| id.is_ok_and(|id| id == user_id)))
    }

    /// Add a new member inside `tenant_id`, refusing when every seat is taken.
    pub fn create_member(
        &self,
        tenant_id: &str,
        email: &str,
        display_name: &str,
        password_hash: &str,
        role: Role,
    ) -> ApiResult<UserRecord> {
        let now = Utc::now().to_rfc3339();
        let user_id = Uuid::new_v4().to_string();
        let conn = self.lock()?;
        ensure_free_seat(&conn, tenant_id)?;
        conn.execute(
            "INSERT INTO users (id, tenant_id, email, display_name, password_hash, role, active, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?8)",
            params![
                user_id,
                tenant_id,
                email,
                display_name,
                password_hash,
                role.as_str(),
                now,
                now
            ],
        )?;
        Ok(UserRecord {
            id: user_id,
            tenant_id: tenant_id.to_string(),
            email: email.to_string(),
            display_name: display_name.to_string(),
            password_hash: password_hash.to_string(),
            role,
            active: true,
            created_at: now.clone(),
            updated_at: now,
        })
    }

    /// List all members belonging to `tenant_id`.
    pub fn list_members(&self, tenant_id: &str) -> ApiResult<Vec<UserRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, tenant_id, email, display_name, password_hash, role, active, created_at, updated_at
             FROM users WHERE tenant_id = ?1 ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map(params![tenant_id], row_to_user)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Update a tenant member's role and/or active flag.
    pub fn update_member(
        &self,
        tenant_id: &str,
        user_id: &str,
        role: Option<Role>,
        active: Option<bool>,
    ) -> ApiResult<UserRecord> {
        let existing = self
            .get_user_by_id(tenant_id, user_id)?
            .ok_or_else(|| ApiError::NotFound("member not found".to_string()))?;
        let new_role = role.unwrap_or(existing.role);
        let new_active = active.unwrap_or(existing.active);
        let now = Utc::now().to_rfc3339();
        let conn = self.lock()?;
        if new_active && !existing.active {
            ensure_free_seat(&conn, tenant_id)?;
        }
        conn.execute(
            "UPDATE users SET role = ?1, active = ?2, updated_at = ?3
             WHERE tenant_id = ?4 AND id = ?5",
            params![
                new_role.as_str(),
                if new_active { 1i64 } else { 0i64 },
                now,
                tenant_id,
                user_id
            ],
        )?;
        drop(conn);
        self.get_user_by_id(tenant_id, user_id)?
            .ok_or_else(|| ApiError::NotFound("member not found".to_string()))
    }

    // -----------------------------------------------------------------------
    // Session Revocation
    // -----------------------------------------------------------------------

    /// Record a revoked token JTI until its natural expiry.
    pub fn revoke_token(&self, jti: &str, tenant_id: &str, expires_at: i64) -> ApiResult<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock()?;
        conn.execute(
            "INSERT OR IGNORE INTO revoked_tokens (jti, tenant_id, expires_at, revoked_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![jti, tenant_id, expires_at, now],
        )?;
        Ok(())
    }

    /// Check whether a token JTI has been revoked via logout.
    pub fn is_token_revoked(&self, jti: &str) -> ApiResult<bool> {
        let conn = self.lock()?;
        let found: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM revoked_tokens WHERE jti = ?1",
                params![jti],
                |row| row.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }

    // -----------------------------------------------------------------------
    // Projects (strictly tenant-scoped)
    // -----------------------------------------------------------------------

    /// Create a localization project inside `tenant_id`.
    pub fn create_project(
        &self,
        tenant_id: &str,
        name: &str,
        description: Option<&str>,
        source_locale: &str,
        target_locales: &[String],
        created_by: &str,
    ) -> ApiResult<ProjectRecord> {
        let now = Utc::now().to_rfc3339();
        let id = Uuid::new_v4().to_string();
        let slug = format!(
            "{}-{}",
            slugify(name),
            id.split('-').next().unwrap_or("proj")
        );
        let target_locales_json = serde_json::to_string(target_locales)?;
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO projects (id, tenant_id, name, slug, description, source_locale, target_locales_json, created_by, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id,
                tenant_id,
                name,
                slug,
                description,
                source_locale,
                target_locales_json,
                created_by,
                now,
                now
            ],
        )?;
        Ok(ProjectRecord {
            id,
            tenant_id: tenant_id.to_string(),
            name: name.to_string(),
            slug,
            description: description.map(ToString::to_string),
            source_locale: source_locale.to_string(),
            target_locales: target_locales.to_vec(),
            created_by: created_by.to_string(),
            created_at: now.clone(),
            updated_at: now,
        })
    }

    /// List all projects owned by `tenant_id`.
    pub fn list_projects(&self, tenant_id: &str) -> ApiResult<Vec<ProjectRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, tenant_id, name, slug, description, source_locale, target_locales_json, created_by, created_at, updated_at
             FROM projects WHERE tenant_id = ?1 ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map(params![tenant_id], row_to_project)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Fetch a single project only if it belongs to `tenant_id`.
    pub fn get_project(
        &self,
        tenant_id: &str,
        project_id: &str,
    ) -> ApiResult<Option<ProjectRecord>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, tenant_id, name, slug, description, source_locale, target_locales_json, created_by, created_at, updated_at
             FROM projects WHERE tenant_id = ?1 AND id = ?2",
            params![tenant_id, project_id],
            row_to_project,
        )
        .optional()
        .map_err(Into::into)
    }

    /// Update a project belonging to `tenant_id`.
    pub fn update_project(
        &self,
        tenant_id: &str,
        project_id: &str,
        name: Option<&str>,
        description: Option<Option<&str>>,
        target_locales: Option<&[String]>,
    ) -> ApiResult<ProjectRecord> {
        let existing = self
            .get_project(tenant_id, project_id)?
            .ok_or_else(|| ApiError::NotFound("project not found".to_string()))?;
        let new_name = name.unwrap_or(&existing.name);
        let new_desc = match description {
            Some(opt) => opt.map(ToString::to_string),
            None => existing.description.clone(),
        };
        let new_targets = match target_locales {
            Some(list) => list.to_vec(),
            None => existing.target_locales.clone(),
        };
        let target_json = serde_json::to_string(&new_targets)?;
        let now = Utc::now().to_rfc3339();
        let conn = self.lock()?;
        conn.execute(
            "UPDATE projects
             SET name = ?1, description = ?2, target_locales_json = ?3, updated_at = ?4
             WHERE tenant_id = ?5 AND id = ?6",
            params![new_name, new_desc, target_json, now, tenant_id, project_id],
        )?;
        drop(conn);
        self.get_project(tenant_id, project_id)?
            .ok_or_else(|| ApiError::NotFound("project not found".to_string()))
    }

    /// Delete a project owned by `tenant_id`. Returns `false` if not found in this tenant.
    pub fn delete_project(&self, tenant_id: &str, project_id: &str) -> ApiResult<bool> {
        let conn = self.lock()?;
        let affected = conn.execute(
            "DELETE FROM projects WHERE tenant_id = ?1 AND id = ?2",
            params![tenant_id, project_id],
        )?;
        self.tm_cache.forget_project(tenant_id, project_id);
        Ok(affected > 0)
    }

    /// Compute aggregate progress and quality stats for a project inside `tenant_id`.
    pub fn project_stats(&self, tenant_id: &str, project_id: &str) -> ApiResult<ProjectStats> {
        let conn = self.lock()?;
        let document_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM documents WHERE tenant_id = ?1 AND project_id = ?2",
            params![tenant_id, project_id],
            |r| r.get(0),
        )?;
        let (segment_count, translated_count, approved_count): (i64, i64, i64) = conn.query_row(
            "SELECT COALESCE(SUM(segment_count), 0), COALESCE(SUM(translated_count), 0), COALESCE(SUM(approved_count), 0)
             FROM documents WHERE tenant_id = ?1 AND project_id = ?2",
            params![tenant_id, project_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let tm_entry_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM tm_entries WHERE tenant_id = ?1 AND (project_id = ?2 OR project_id IS NULL)",
            params![tenant_id, project_id],
            |r| r.get(0),
        )?;
        let glossary_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM glossaries WHERE tenant_id = ?1 AND (project_id = ?2 OR project_id IS NULL)",
            params![tenant_id, project_id],
            |r| r.get(0),
        )?;
        let lqa_run_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM lqa_runs WHERE tenant_id = ?1 AND project_id = ?2",
            params![tenant_id, project_id],
            |r| r.get(0),
        )?;
        let latest_mqm_score: Option<f64> = conn
            .query_row(
                "SELECT mqm_score FROM lqa_runs WHERE tenant_id = ?1 AND project_id = ?2 ORDER BY created_at DESC LIMIT 1",
                params![tenant_id, project_id],
                |r| r.get(0),
            )
            .optional()?;

        Ok(ProjectStats {
            project_id: project_id.to_string(),
            document_count: document_count.max(0) as usize,
            segment_count: segment_count.max(0) as usize,
            translated_count: translated_count.max(0) as usize,
            approved_count: approved_count.max(0) as usize,
            tm_entry_count: tm_entry_count.max(0) as usize,
            glossary_count: glossary_count.max(0) as usize,
            lqa_run_count: lqa_run_count.max(0) as usize,
            latest_mqm_score,
        })
    }

    // -----------------------------------------------------------------------
    // Documents & Segments (strictly tenant-scoped)
    // -----------------------------------------------------------------------

    /// Store a parsed `Document` IR and index all of its segments atomically.
    pub fn create_document_with_segments(
        &self,
        input: NewDocumentInput<'_>,
    ) -> ApiResult<(DocumentRecord, Vec<SegmentRecord>)> {
        let now = Utc::now().to_rfc3339();
        let doc_id = Uuid::new_v4().to_string();
        let ir_json = serde_json::to_string(input.doc)?;
        let source_format_str = serde_json::to_string(&input.doc.source_format)?;
        let source_locale = input.doc.source_locale.canonical();
        let target_locale = input.doc.target_locale.as_ref().map(LocaleId::canonical);

        let mut segments_out = Vec::new();
        let mut translated_count = 0usize;
        let mut approved_count = 0usize;

        let mut conn = self.lock()?;
        let tx = conn.transaction()?;

        let all_segs: Vec<_> = input.doc.all_segments().collect();
        let segment_count = all_segs.len();

        for (_, _, seg) in &all_segs {
            if seg.target.as_ref().is_some_and(|t| !t.is_empty()) {
                translated_count += 1;
            }
            if seg.approved {
                approved_count += 1;
            }
        }

        tx.execute(
            "INSERT INTO documents (
                 id, tenant_id, project_id, name, original_path, source_format,
                 source_locale, target_locale, document_ir_json,
                 segment_count, translated_count, approved_count,
                 created_by, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                doc_id,
                input.tenant_id,
                input.project_id,
                input.name,
                input.original_path,
                source_format_str,
                source_locale,
                target_locale,
                ir_json,
                segment_count as i64,
                translated_count as i64,
                approved_count as i64,
                input.created_by,
                now,
                now
            ],
        )?;

        for (ord, (file, unit, seg)) in all_segs.into_iter().enumerate() {
            let seg_uuid = Uuid::new_v4().to_string();
            let source_json = serde_json::to_string(&seg.source)?;
            let source_plain = seg.source.plain_text();
            let target_json = seg.target.as_ref().map(serde_json::to_string).transpose()?;
            let target_plain = seg.target.as_ref().map(RichText::plain_text);
            let state_json = serde_json::to_string(&seg.state)?;
            let origin_json = seg
                .match_origin
                .as_ref()
                .map(serde_json::to_string)
                .transpose()?;

            tx.execute(
                "INSERT INTO segments (
                     id, tenant_id, project_id, document_id, file_id, unit_id, segment_key, ord,
                     source_json, source_plain, target_json, target_plain,
                     state, locked, approved, match_origin, match_score, updated_by, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
                params![
                    seg_uuid,
                    input.tenant_id,
                    input.project_id,
                    doc_id,
                    file.id,
                    unit.id,
                    seg.id,
                    ord as i64,
                    source_json,
                    source_plain,
                    target_json,
                    target_plain,
                    state_json,
                    if seg.locked { 1i64 } else { 0i64 },
                    if seg.approved { 1i64 } else { 0i64 },
                    origin_json,
                    seg.match_score.map(i64::from),
                    input.created_by,
                    now
                ],
            )?;

            segments_out.push(SegmentRecord {
                id: seg_uuid,
                tenant_id: input.tenant_id.to_string(),
                project_id: input.project_id.to_string(),
                document_id: doc_id.clone(),
                file_id: file.id.clone(),
                unit_id: unit.id.clone(),
                segment_key: seg.id.clone(),
                ord: ord as i64,
                source: seg.source.clone(),
                source_plain,
                target: seg.target.clone(),
                target_plain,
                state: seg.state,
                locked: seg.locked,
                approved: seg.approved,
                match_origin: seg.match_origin,
                match_score: seg.match_score,
                updated_by: Some(input.created_by.to_string()),
                updated_at: now.clone(),
            });
        }

        tx.commit()?;

        let meta = DocumentRecord {
            id: doc_id,
            tenant_id: input.tenant_id.to_string(),
            project_id: input.project_id.to_string(),
            name: input.name.to_string(),
            original_path: input.original_path.to_string(),
            source_format: input.doc.source_format,
            source_locale,
            target_locale,
            segment_count,
            translated_count,
            approved_count,
            created_by: input.created_by.to_string(),
            created_at: now.clone(),
            updated_at: now,
        };
        Ok((meta, segments_out))
    }

    /// List documents in a project strictly scoped to `tenant_id`.
    pub fn list_documents(
        &self,
        tenant_id: &str,
        project_id: &str,
    ) -> ApiResult<Vec<DocumentRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, tenant_id, project_id, name, original_path, source_format,
                    source_locale, target_locale, segment_count, translated_count, approved_count,
                    created_by, created_at, updated_at
             FROM documents WHERE tenant_id = ?1 AND project_id = ?2 ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map(params![tenant_id, project_id], row_to_document)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Fetch a document and its stored IR strictly scoped to `tenant_id` + `project_id`.
    pub fn get_document_with_ir(
        &self,
        tenant_id: &str,
        project_id: &str,
        document_id: &str,
    ) -> ApiResult<Option<DocumentWithIr>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, tenant_id, project_id, name, original_path, source_format,
                    source_locale, target_locale, segment_count, translated_count, approved_count,
                    created_by, created_at, updated_at, document_ir_json
             FROM documents WHERE tenant_id = ?1 AND project_id = ?2 AND id = ?3",
            params![tenant_id, project_id, document_id],
            |row| {
                let meta = row_to_document(row)?;
                let document_ir_json: String = row.get(14)?;
                Ok(DocumentWithIr {
                    meta,
                    document_ir_json,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    /// Reconstruct the latest `bifolio_core::Document` IR by applying all live segment edits
    /// stored in SQLite on top of the lossless document skeleton.
    pub fn load_live_document(
        &self,
        tenant_id: &str,
        project_id: &str,
        document_id: &str,
    ) -> ApiResult<Option<(DocumentRecord, Document)>> {
        let Some(doc_with_ir) = self.get_document_with_ir(tenant_id, project_id, document_id)?
        else {
            return Ok(None);
        };
        let mut doc: Document = serde_json::from_str(&doc_with_ir.document_ir_json)?;
        let segments = self.list_all_segments_for_document(tenant_id, project_id, document_id)?;

        // Map (file_id, unit_id, segment_key) -> live edited segment record.
        let mut by_key: BTreeMap<(&str, &str, &str), &SegmentRecord> = BTreeMap::new();
        for seg in &segments {
            by_key.insert(
                (
                    seg.file_id.as_str(),
                    seg.unit_id.as_str(),
                    seg.segment_key.as_str(),
                ),
                seg,
            );
        }

        for file in &mut doc.files {
            for unit in &mut file.units {
                for seg in &mut unit.segments {
                    if let Some(live) =
                        by_key.get(&(file.id.as_str(), unit.id.as_str(), seg.id.as_str()))
                    {
                        seg.target = live.target.clone();
                        seg.state = live.state;
                        seg.locked = live.locked;
                        seg.approved = live.approved;
                        seg.match_origin = live.match_origin;
                        seg.match_score = live.match_score;
                    }
                }
            }
        }

        Ok(Some((doc_with_ir.meta, doc)))
    }

    /// Delete a document owned by `tenant_id` and `project_id`.
    pub fn delete_document(
        &self,
        tenant_id: &str,
        project_id: &str,
        document_id: &str,
    ) -> ApiResult<bool> {
        let conn = self.lock()?;
        let affected = conn.execute(
            "DELETE FROM documents WHERE tenant_id = ?1 AND project_id = ?2 AND id = ?3",
            params![tenant_id, project_id, document_id],
        )?;
        Ok(affected > 0)
    }

    /// List segments for a document with pagination and optional search filter.
    pub fn list_segments(
        &self,
        tenant_id: &str,
        project_id: &str,
        document_id: &str,
        offset: usize,
        limit: usize,
        search: Option<&str>,
    ) -> ApiResult<Vec<SegmentRecord>> {
        let conn = self.lock()?;
        let capped_limit = limit.clamp(1, 500) as i64;
        let offset_i64 = offset as i64;

        let mut out = Vec::new();
        if let Some(q) = search.filter(|s| !s.trim().is_empty()) {
            let pattern = format!("%{}%", q.trim());
            let mut stmt = conn.prepare(
                "SELECT id, tenant_id, project_id, document_id, file_id, unit_id, segment_key, ord,
                        source_json, source_plain, target_json, target_plain,
                        state, locked, approved, match_origin, match_score, updated_by, updated_at
                 FROM segments
                 WHERE tenant_id = ?1 AND project_id = ?2 AND document_id = ?3
                   AND (source_plain LIKE ?4 OR COALESCE(target_plain, '') LIKE ?4)
                 ORDER BY ord ASC LIMIT ?5 OFFSET ?6",
            )?;
            let rows = stmt.query_map(
                params![
                    tenant_id,
                    project_id,
                    document_id,
                    pattern,
                    capped_limit,
                    offset_i64
                ],
                row_to_segment,
            )?;
            for row in rows {
                out.push(row?);
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, tenant_id, project_id, document_id, file_id, unit_id, segment_key, ord,
                        source_json, source_plain, target_json, target_plain,
                        state, locked, approved, match_origin, match_score, updated_by, updated_at
                 FROM segments
                 WHERE tenant_id = ?1 AND project_id = ?2 AND document_id = ?3
                 ORDER BY ord ASC LIMIT ?4 OFFSET ?5",
            )?;
            let rows = stmt.query_map(
                params![tenant_id, project_id, document_id, capped_limit, offset_i64],
                row_to_segment,
            )?;
            for row in rows {
                out.push(row?);
            }
        }
        Ok(out)
    }

    /// Load every segment belonging to a document in original order.
    pub fn list_all_segments_for_document(
        &self,
        tenant_id: &str,
        project_id: &str,
        document_id: &str,
    ) -> ApiResult<Vec<SegmentRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, tenant_id, project_id, document_id, file_id, unit_id, segment_key, ord,
                    source_json, source_plain, target_json, target_plain,
                    state, locked, approved, match_origin, match_score, updated_by, updated_at
             FROM segments
             WHERE tenant_id = ?1 AND project_id = ?2 AND document_id = ?3
             ORDER BY ord ASC",
        )?;
        let rows = stmt.query_map(params![tenant_id, project_id, document_id], row_to_segment)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Fetch a single segment scoped strictly to `tenant_id` + `project_id`.
    pub fn get_segment(
        &self,
        tenant_id: &str,
        project_id: &str,
        segment_id: &str,
    ) -> ApiResult<Option<SegmentRecord>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, tenant_id, project_id, document_id, file_id, unit_id, segment_key, ord,
                    source_json, source_plain, target_json, target_plain,
                    state, locked, approved, match_origin, match_score, updated_by, updated_at
             FROM segments
             WHERE tenant_id = ?1 AND project_id = ?2 AND id = ?3",
            params![tenant_id, project_id, segment_id],
            row_to_segment,
        )
        .optional()
        .map_err(Into::into)
    }

    /// Atomically update a segment, append a revision entry, and refresh document progress counts.
    pub fn update_segment(
        &self,
        input: UpdateSegmentInput<'_>,
    ) -> ApiResult<(SegmentRecord, SegmentRevisionRecord)> {
        let existing = self
            .get_segment(input.tenant_id, input.project_id, input.segment_id)?
            .ok_or_else(|| ApiError::NotFound("segment not found".to_string()))?;

        let new_target = match input.target {
            Some(rt) => Some(rt),
            None => existing.target.clone(),
        };
        let new_target_json = new_target.as_ref().map(serde_json::to_string).transpose()?;
        let new_target_plain = new_target.as_ref().map(RichText::plain_text);
        let new_state = input.state.unwrap_or_else(|| {
            if new_target_plain
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
                && matches!(
                    existing.state,
                    SegmentState::Initial | SegmentState::NeedsTranslation
                )
            {
                SegmentState::Translated
            } else {
                existing.state
            }
        });
        let new_approved = input.approved.unwrap_or(existing.approved);
        let new_locked = input.locked.unwrap_or(existing.locked);
        let new_origin = input.match_origin.or(existing.match_origin);
        let new_score = input.match_score.or(existing.match_score);

        let now = Utc::now().to_rfc3339();
        let rev_id = Uuid::new_v4().to_string();

        let state_json = serde_json::to_string(&new_state)?;
        let prev_state_json = serde_json::to_string(&existing.state)?;
        let origin_json = new_origin.as_ref().map(serde_json::to_string).transpose()?;

        let mut conn = self.lock()?;
        let tx = conn.transaction()?;

        let next_rev_no: i64 = tx.query_row(
            "SELECT COALESCE(MAX(revision_no), 0) + 1 FROM segment_revisions
             WHERE tenant_id = ?1 AND segment_id = ?2",
            params![input.tenant_id, input.segment_id],
            |r| r.get(0),
        )?;

        tx.execute(
            "UPDATE segments
             SET target_json = ?1, target_plain = ?2, state = ?3,
                 locked = ?4, approved = ?5, match_origin = ?6, match_score = ?7,
                 updated_by = ?8, updated_at = ?9
             WHERE tenant_id = ?10 AND project_id = ?11 AND id = ?12",
            params![
                new_target_json,
                new_target_plain,
                state_json,
                if new_locked { 1i64 } else { 0i64 },
                if new_approved { 1i64 } else { 0i64 },
                origin_json,
                new_score.map(i64::from),
                input.edited_by,
                now,
                input.tenant_id,
                input.project_id,
                input.segment_id
            ],
        )?;

        tx.execute(
            "INSERT INTO segment_revisions (
                 id, tenant_id, segment_id, revision_no,
                 previous_target_plain, new_target_plain,
                 previous_state, new_state, edited_by, comment, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                rev_id,
                input.tenant_id,
                input.segment_id,
                next_rev_no,
                existing.target_plain,
                new_target_plain,
                prev_state_json,
                state_json,
                input.edited_by,
                input.comment,
                now
            ],
        )?;

        // Refresh denormalized progress counts on the parent document.
        tx.execute(
            "UPDATE documents
             SET translated_count = (
                     SELECT COUNT(*) FROM segments
                     WHERE tenant_id = ?1 AND document_id = ?2 AND target_plain IS NOT NULL AND LENGTH(TRIM(target_plain)) > 0
                 ),
                 approved_count = (
                     SELECT COUNT(*) FROM segments
                     WHERE tenant_id = ?1 AND document_id = ?2 AND approved = 1
                 ),
                 updated_at = ?3
             WHERE tenant_id = ?1 AND id = ?2",
            params![input.tenant_id, existing.document_id, now],
        )?;

        tx.commit()?;

        let updated_seg = SegmentRecord {
            target: new_target,
            target_plain: new_target_plain.clone(),
            state: new_state,
            locked: new_locked,
            approved: new_approved,
            match_origin: new_origin,
            match_score: new_score,
            updated_by: Some(input.edited_by.to_string()),
            updated_at: now.clone(),
            ..existing.clone()
        };

        let revision = SegmentRevisionRecord {
            id: rev_id,
            tenant_id: input.tenant_id.to_string(),
            segment_id: input.segment_id.to_string(),
            revision_no: next_rev_no,
            previous_target_plain: existing.target_plain,
            new_target_plain,
            previous_state: existing.state,
            new_state,
            edited_by: input.edited_by.to_string(),
            comment: input.comment.map(ToString::to_string),
            created_at: now,
        };

        Ok((updated_seg, revision))
    }

    /// List revision history for a segment strictly scoped to `tenant_id`.
    pub fn list_segment_revisions(
        &self,
        tenant_id: &str,
        segment_id: &str,
    ) -> ApiResult<Vec<SegmentRevisionRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, tenant_id, segment_id, revision_no,
                    previous_target_plain, new_target_plain,
                    previous_state, new_state, edited_by, comment, created_at
             FROM segment_revisions
             WHERE tenant_id = ?1 AND segment_id = ?2
             ORDER BY revision_no DESC",
        )?;
        let rows = stmt.query_map(params![tenant_id, segment_id], |row| {
            let prev_state_s: String = row.get(6)?;
            let new_state_s: String = row.get(7)?;
            Ok(SegmentRevisionRecord {
                id: row.get(0)?,
                tenant_id: row.get(1)?,
                segment_id: row.get(2)?,
                revision_no: row.get(3)?,
                previous_target_plain: row.get(4)?,
                new_target_plain: row.get(5)?,
                previous_state: serde_json::from_str(&prev_state_s)
                    .unwrap_or(SegmentState::Initial),
                new_state: serde_json::from_str(&new_state_s).unwrap_or(SegmentState::Translated),
                edited_by: row.get(8)?,
                comment: row.get(9)?,
                created_at: row.get(10)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Add a translator/reviewer comment to a segment.
    pub fn add_segment_comment(
        &self,
        input: NewSegmentCommentInput<'_>,
    ) -> ApiResult<SegmentCommentRecord> {
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO segment_comments (
                 id, tenant_id, project_id, document_id, segment_id,
                 author_id, author_email, body, resolved, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, ?9)",
            params![
                id,
                input.tenant_id,
                input.project_id,
                input.document_id,
                input.segment_id,
                input.author_id,
                input.author_email,
                input.body,
                now
            ],
        )?;
        Ok(SegmentCommentRecord {
            id,
            tenant_id: input.tenant_id.to_string(),
            project_id: input.project_id.to_string(),
            document_id: input.document_id.to_string(),
            segment_id: input.segment_id.to_string(),
            author_id: input.author_id.to_string(),
            author_email: input.author_email.to_string(),
            body: input.body.to_string(),
            resolved: false,
            created_at: now,
        })
    }

    /// List comments attached to a segment strictly scoped to `tenant_id`.
    pub fn list_segment_comments(
        &self,
        tenant_id: &str,
        segment_id: &str,
    ) -> ApiResult<Vec<SegmentCommentRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, tenant_id, project_id, document_id, segment_id,
                    author_id, author_email, body, resolved, created_at
             FROM segment_comments
             WHERE tenant_id = ?1 AND segment_id = ?2
             ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map(params![tenant_id, segment_id], |row| {
            let resolved_i: i64 = row.get(8)?;
            Ok(SegmentCommentRecord {
                id: row.get(0)?,
                tenant_id: row.get(1)?,
                project_id: row.get(2)?,
                document_id: row.get(3)?,
                segment_id: row.get(4)?,
                author_id: row.get(5)?,
                author_email: row.get(6)?,
                body: row.get(7)?,
                resolved: resolved_i != 0,
                created_at: row.get(9)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    // -----------------------------------------------------------------------
    // Translation Memory & Glossaries (strictly tenant-scoped)
    // -----------------------------------------------------------------------

    /// Insert or update a shared TM entry scoped to `tenant_id`.
    pub fn upsert_tm_entry(&self, input: UpsertTmEntryInput<'_>) -> ApiResult<TmEntryRecord> {
        let id = input
            .id
            .filter(|s| !s.trim().is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let now = Utc::now().to_rfc3339();
        let source_json = serde_json::to_string(input.source)?;
        let target_json = serde_json::to_string(input.target)?;
        let source_plain = input.source.plain_text();
        let target_plain = input.target.plain_text();
        let origin_json = serde_json::to_string(&input.origin)?;

        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO tm_entries (
                 id, tenant_id, project_id, source_locale, target_locale,
                 source_json, source_plain, target_json, target_plain,
                 prev_context, next_context, key_context, origin, domain,
                 usage_count, created_by, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 1, ?15, ?16, ?17)
             ON CONFLICT(id) DO UPDATE SET
                 source_json = excluded.source_json,
                 source_plain = excluded.source_plain,
                 target_json = excluded.target_json,
                 target_plain = excluded.target_plain,
                 prev_context = excluded.prev_context,
                 next_context = excluded.next_context,
                 key_context = excluded.key_context,
                 origin = excluded.origin,
                 domain = excluded.domain,
                 usage_count = tm_entries.usage_count + 1,
                 updated_at = excluded.updated_at
             WHERE tm_entries.tenant_id = excluded.tenant_id",
            params![
                id,
                input.tenant_id,
                input.project_id,
                input.source_locale,
                input.target_locale,
                source_json,
                source_plain,
                target_json,
                target_plain,
                input.prev_context,
                input.next_context,
                input.key_context,
                origin_json,
                input.domain,
                input.created_by,
                now,
                now
            ],
        )?;
        // Read the row back under the same lock: an update keeps the entry's original
        // project and locales, and cached memories must see writes in commit order.
        let stored = conn
            .query_row(
                "SELECT id, tenant_id, project_id, source_locale, target_locale,
                        source_json, source_plain, target_json, target_plain,
                        prev_context, next_context, key_context, origin, domain,
                        usage_count, created_by, created_at, updated_at
                 FROM tm_entries WHERE tenant_id = ?1 AND id = ?2",
                params![input.tenant_id, id],
                row_to_tm_entry,
            )
            .optional()?;
        if let Some(unit) = stored.and_then(tm_entry_to_unit) {
            self.tm_cache.record_upsert(input.tenant_id, unit);
        }
        drop(conn);

        Ok(TmEntryRecord {
            id,
            tenant_id: input.tenant_id.to_string(),
            project_id: input.project_id.map(ToString::to_string),
            source_locale: input.source_locale.to_string(),
            target_locale: input.target_locale.to_string(),
            source: input.source.clone(),
            source_plain,
            target: input.target.clone(),
            target_plain,
            prev_context: input.prev_context.map(ToString::to_string),
            next_context: input.next_context.map(ToString::to_string),
            key_context: input.key_context.map(ToString::to_string),
            origin: input.origin,
            domain: input.domain.map(ToString::to_string),
            usage_count: 1,
            created_by: input.created_by.to_string(),
            created_at: now.clone(),
            updated_at: now,
        })
    }

    /// List TM entries scoped strictly to `tenant_id` (and optionally a project).
    pub fn list_tm_entries(
        &self,
        tenant_id: &str,
        project_id: Option<&str>,
        limit: usize,
    ) -> ApiResult<Vec<TmEntryRecord>> {
        let conn = self.lock()?;
        let capped = limit.clamp(1, 500) as i64;
        let mut out = Vec::new();
        if let Some(pid) = project_id {
            let mut stmt = conn.prepare(
                "SELECT id, tenant_id, project_id, source_locale, target_locale,
                        source_json, source_plain, target_json, target_plain,
                        prev_context, next_context, key_context, origin, domain,
                        usage_count, created_by, created_at, updated_at
                 FROM tm_entries
                 WHERE tenant_id = ?1 AND (project_id = ?2 OR project_id IS NULL)
                 ORDER BY updated_at DESC LIMIT ?3",
            )?;
            let rows = stmt.query_map(params![tenant_id, pid, capped], row_to_tm_entry)?;
            for r in rows {
                out.push(r?);
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, tenant_id, project_id, source_locale, target_locale,
                        source_json, source_plain, target_json, target_plain,
                        prev_context, next_context, key_context, origin, domain,
                        usage_count, created_by, created_at, updated_at
                 FROM tm_entries
                 WHERE tenant_id = ?1
                 ORDER BY updated_at DESC LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![tenant_id, capped], row_to_tm_entry)?;
            for r in rows {
                out.push(r?);
            }
        }
        Ok(out)
    }

    /// Load all tenant-scoped TM units convertible into `bifolio_core::TmUnit` for the real
    /// `bifolio-tm` trigram + Myers engine.
    pub fn load_tm_units_for_tenant(
        &self,
        tenant_id: &str,
        project_id: Option<&str>,
    ) -> ApiResult<Vec<TmUnit>> {
        // Read through a separate connection where there is a file to open: a large memory
        // takes long enough to load that holding the shared lock would stall every request.
        let own_conn;
        let shared_conn;
        let conn: &Connection = if let Some(path) = &self.path {
            own_conn = Connection::open_with_flags(
                path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            own_conn.busy_timeout(std::time::Duration::from_secs(5))?;
            &own_conn
        } else {
            shared_conn = self.lock()?;
            &shared_conn
        };

        let entries: Vec<TmEntryRecord> = if let Some(pid) = project_id {
            let mut stmt = conn.prepare(
                "SELECT id, tenant_id, project_id, source_locale, target_locale,
                        source_json, source_plain, target_json, target_plain,
                        prev_context, next_context, key_context, origin, domain,
                        usage_count, created_by, created_at, updated_at
                 FROM tm_entries
                 WHERE tenant_id = ?1 AND (project_id = ?2 OR project_id IS NULL)",
            )?;
            let rows = stmt.query_map(params![tenant_id, pid], row_to_tm_entry)?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, tenant_id, project_id, source_locale, target_locale,
                        source_json, source_plain, target_json, target_plain,
                        prev_context, next_context, key_context, origin, domain,
                        usage_count, created_by, created_at, updated_at
                 FROM tm_entries
                 WHERE tenant_id = ?1",
            )?;
            let rows = stmt.query_map(params![tenant_id], row_to_tm_entry)?;
            rows.collect::<std::result::Result<Vec<_>, _>>()?
        };

        Ok(entries.into_iter().filter_map(tm_entry_to_unit).collect())
    }

    /// Run `f` against the loaded memory of `project_id`, including tenant-wide entries.
    ///
    /// The memory is loaded on first use and then kept current by the TM writes above.
    /// Loading and searching are CPU-bound, so call this from a blocking thread.
    pub fn with_project_tm<T>(
        &self,
        tenant_id: &str,
        project_id: &str,
        f: impl FnOnce(&SqliteTmStore) -> ApiResult<T>,
    ) -> ApiResult<T> {
        self.tm_cache.with_store(
            tenant_id,
            project_id,
            || self.load_tm_units_for_tenant(tenant_id, Some(project_id)),
            f,
        )
    }

    /// Delete a TM entry strictly scoped to `tenant_id`.
    pub fn delete_tm_entry(&self, tenant_id: &str, entry_id: &str) -> ApiResult<bool> {
        let conn = self.lock()?;
        let affected = conn.execute(
            "DELETE FROM tm_entries WHERE tenant_id = ?1 AND id = ?2",
            params![tenant_id, entry_id],
        )?;
        self.tm_cache.record_delete(tenant_id, entry_id);
        Ok(affected > 0)
    }

    /// Persist a parsed TBX v3 / JSON glossary scoped to `tenant_id` (and optionally a project).
    pub fn create_glossary(
        &self,
        tenant_id: &str,
        project_id: Option<&str>,
        name: &str,
        tbx_xml: Option<&str>,
        glossary: &Glossary,
        created_by: &str,
    ) -> ApiResult<GlossaryRecord> {
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let glossary_json = serde_json::to_string(glossary)?;
        let source_locale = glossary.source_locale.canonical();
        let entry_count = glossary.entries.len();

        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO glossaries (
                 id, tenant_id, project_id, name, source_locale, tbx_xml, glossary_json,
                 entry_count, created_by, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                id,
                tenant_id,
                project_id,
                name,
                source_locale,
                tbx_xml,
                glossary_json,
                entry_count as i64,
                created_by,
                now,
                now
            ],
        )?;

        Ok(GlossaryRecord {
            id,
            tenant_id: tenant_id.to_string(),
            project_id: project_id.map(ToString::to_string),
            name: name.to_string(),
            source_locale,
            entry_count,
            created_by: created_by.to_string(),
            created_at: now.clone(),
            updated_at: now,
        })
    }

    /// List glossaries scoped strictly to `tenant_id` (and optionally `project_id`).
    pub fn list_glossaries(
        &self,
        tenant_id: &str,
        project_id: Option<&str>,
    ) -> ApiResult<Vec<GlossaryRecord>> {
        let conn = self.lock()?;
        let mut out = Vec::new();
        if let Some(pid) = project_id {
            let mut stmt = conn.prepare(
                "SELECT id, tenant_id, project_id, name, source_locale, entry_count, created_by, created_at, updated_at
                 FROM glossaries WHERE tenant_id = ?1 AND (project_id = ?2 OR project_id IS NULL)
                 ORDER BY created_at DESC",
            )?;
            let rows = stmt.query_map(params![tenant_id, pid], row_to_glossary)?;
            for r in rows {
                out.push(r?);
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, tenant_id, project_id, name, source_locale, entry_count, created_by, created_at, updated_at
                 FROM glossaries WHERE tenant_id = ?1 ORDER BY created_at DESC",
            )?;
            let rows = stmt.query_map(params![tenant_id], row_to_glossary)?;
            for r in rows {
                out.push(r?);
            }
        }
        Ok(out)
    }

    /// Load and merge all glossaries associated with `tenant_id` and `project_id` for LQA checks.
    pub fn load_merged_glossary(
        &self,
        tenant_id: &str,
        project_id: &str,
    ) -> ApiResult<Option<Glossary>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT glossary_json FROM glossaries
             WHERE tenant_id = ?1 AND (project_id = ?2 OR project_id IS NULL)
             ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map(params![tenant_id, project_id], |r| r.get::<_, String>(0))?;

        let mut merged: Option<Glossary> = None;
        for row in rows {
            let raw = row?;
            let g: Glossary = serde_json::from_str(&raw)?;
            match merged {
                None => merged = Some(g),
                Some(ref mut acc) => acc.entries.extend(g.entries),
            }
        }
        Ok(merged)
    }

    // -----------------------------------------------------------------------
    // LQA Runs (strictly tenant-scoped)
    // -----------------------------------------------------------------------

    /// Persist an LQA run along with its MQM report and SARIF 2.1.0 JSON.
    pub fn insert_lqa_run(&self, input: NewLqaRunInput<'_>) -> ApiResult<LqaRunRecord> {
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO lqa_runs (
                 id, tenant_id, project_id, document_id, mqm_score, passed,
                 issue_count, critical_count, error_count, warning_count,
                 report_json, sarif_json, triggered_by, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                id,
                input.tenant_id,
                input.project_id,
                input.document_id,
                input.mqm_score,
                if input.passed { 1i64 } else { 0i64 },
                input.issue_count as i64,
                input.critical_count as i64,
                input.error_count as i64,
                input.warning_count as i64,
                input.report_json,
                input.sarif_json,
                input.triggered_by,
                now
            ],
        )?;
        Ok(LqaRunRecord {
            id,
            tenant_id: input.tenant_id.to_string(),
            project_id: input.project_id.to_string(),
            document_id: input.document_id.to_string(),
            mqm_score: input.mqm_score,
            passed: input.passed,
            issue_count: input.issue_count,
            critical_count: input.critical_count,
            error_count: input.error_count,
            warning_count: input.warning_count,
            triggered_by: input.triggered_by.to_string(),
            created_at: now,
        })
    }

    /// List LQA run summaries for a document strictly scoped to `tenant_id`.
    pub fn list_lqa_runs(
        &self,
        tenant_id: &str,
        project_id: &str,
        document_id: &str,
    ) -> ApiResult<Vec<LqaRunRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, tenant_id, project_id, document_id, mqm_score, passed,
                    issue_count, critical_count, error_count, warning_count, triggered_by, created_at
             FROM lqa_runs
             WHERE tenant_id = ?1 AND project_id = ?2 AND document_id = ?3
             ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map(params![tenant_id, project_id, document_id], row_to_lqa_run)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Fetch a full LQA run including SARIF payload strictly scoped to `tenant_id` + `project_id`.
    pub fn get_lqa_run(
        &self,
        tenant_id: &str,
        project_id: &str,
        run_id: &str,
    ) -> ApiResult<Option<LqaRunWithPayloads>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, tenant_id, project_id, document_id, mqm_score, passed,
                    issue_count, critical_count, error_count, warning_count, triggered_by, created_at,
                    report_json, sarif_json
             FROM lqa_runs
             WHERE tenant_id = ?1 AND project_id = ?2 AND id = ?3",
            params![tenant_id, project_id, run_id],
            |row| {
                let summary = row_to_lqa_run(row)?;
                Ok(LqaRunWithPayloads {
                    summary,
                    report_json: row.get(12)?,
                    sarif_json: row.get(13)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    // -----------------------------------------------------------------------
    // Immutable Audit Logs & Stripe Idempotency
    // -----------------------------------------------------------------------

    /// Append an immutable audit trail entry for `tenant_id`.
    pub fn append_audit_log(&self, input: NewAuditLogInput<'_>) -> ApiResult<AuditLogRecord> {
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        let detail_json = serde_json::to_string(&input.detail)?;
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO audit_logs (
                 id, tenant_id, actor_user_id, actor_email, action,
                 resource_type, resource_id, detail_json, ip_addr, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id,
                input.tenant_id,
                input.actor_user_id,
                input.actor_email,
                input.action,
                input.resource_type,
                input.resource_id,
                detail_json,
                input.ip_addr,
                now
            ],
        )?;
        Ok(AuditLogRecord {
            id,
            tenant_id: input.tenant_id.to_string(),
            actor_user_id: input.actor_user_id.map(ToString::to_string),
            actor_email: input.actor_email.map(ToString::to_string),
            action: input.action.to_string(),
            resource_type: input.resource_type.to_string(),
            resource_id: input.resource_id.map(ToString::to_string),
            detail: input.detail,
            ip_addr: input.ip_addr.map(ToString::to_string),
            created_at: now,
        })
    }

    /// Read tenant-scoped audit logs ordered newest first.
    pub fn list_audit_logs(&self, tenant_id: &str, limit: usize) -> ApiResult<Vec<AuditLogRecord>> {
        let conn = self.lock()?;
        let capped = limit.clamp(1, 500) as i64;
        let mut stmt = conn.prepare(
            "SELECT id, tenant_id, actor_user_id, actor_email, action,
                    resource_type, resource_id, detail_json, ip_addr, created_at
             FROM audit_logs
             WHERE tenant_id = ?1
             ORDER BY created_at DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![tenant_id, capped], |row| {
            let detail_s: String = row.get(7)?;
            Ok(AuditLogRecord {
                id: row.get(0)?,
                tenant_id: row.get(1)?,
                actor_user_id: row.get(2)?,
                actor_email: row.get(3)?,
                action: row.get(4)?,
                resource_type: row.get(5)?,
                resource_id: row.get(6)?,
                detail: serde_json::from_str(&detail_s).unwrap_or(serde_json::Value::Null),
                ip_addr: row.get(8)?,
                created_at: row.get(9)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Atomically claim a Stripe webhook `event_id` for idempotent processing.
    /// Returns `Ok(true)` if this event has never been processed before, or `Ok(false)` on replay.
    pub fn record_stripe_event_if_new(
        &self,
        event_id: &str,
        event_type: &str,
        tenant_id: Option<&str>,
        payload_hash: &str,
    ) -> ApiResult<bool> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock()?;
        let inserted = conn.execute(
            "INSERT OR IGNORE INTO stripe_events (event_id, event_type, tenant_id, payload_hash, processed_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![event_id, event_type, tenant_id, payload_hash, now],
        )?;
        Ok(inserted > 0)
    }
}

// ---------------------------------------------------------------------------
// Row mapping & parsing helpers
// ---------------------------------------------------------------------------

pub(crate) fn tier_to_str(tier: LicenceTier) -> &'static str {
    match tier {
        LicenceTier::Free => "free",
        LicenceTier::Pro => "pro",
        LicenceTier::Team => "team",
        LicenceTier::Site => "site",
    }
}

pub(crate) fn str_to_tier(s: &str) -> LicenceTier {
    match s.trim().to_ascii_lowercase().as_str() {
        "pro" => LicenceTier::Pro,
        "team" => LicenceTier::Team,
        "site" | "enterprise" => LicenceTier::Site,
        _ => LicenceTier::Free,
    }
}

fn slugify(input: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in input.trim().to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "workspace".to_string()
    } else {
        trimmed.chars().take(40).collect()
    }
}

fn row_to_tenant(row: &rusqlite::Row<'_>) -> rusqlite::Result<TenantRecord> {
    let plan_s: String = row.get(3)?;
    let seats: i64 = row.get(4)?;
    Ok(TenantRecord {
        id: row.get(0)?,
        name: row.get(1)?,
        slug: row.get(2)?,
        plan: str_to_tier(&plan_s),
        seat_limit: seats.max(1) as u32,
        stripe_customer_id: row.get(5)?,
        stripe_subscription_id: row.get(6)?,
        licence_key: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
    })
}

fn row_to_user(row: &rusqlite::Row<'_>) -> rusqlite::Result<UserRecord> {
    let role_s: String = row.get(5)?;
    let active_i: i64 = row.get(6)?;
    let role = Role::parse(&role_s).unwrap_or(Role::Translator);
    Ok(UserRecord {
        id: row.get(0)?,
        tenant_id: row.get(1)?,
        email: row.get(2)?,
        display_name: row.get(3)?,
        password_hash: row.get(4)?,
        role,
        active: active_i != 0,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
    })
}

fn row_to_project(row: &rusqlite::Row<'_>) -> rusqlite::Result<ProjectRecord> {
    let targets_s: String = row.get(6)?;
    let target_locales: Vec<String> = serde_json::from_str(&targets_s).unwrap_or_default();
    Ok(ProjectRecord {
        id: row.get(0)?,
        tenant_id: row.get(1)?,
        name: row.get(2)?,
        slug: row.get(3)?,
        description: row.get(4)?,
        source_locale: row.get(5)?,
        target_locales,
        created_by: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
    })
}

fn row_to_document(row: &rusqlite::Row<'_>) -> rusqlite::Result<DocumentRecord> {
    let fmt_s: String = row.get(5)?;
    let source_format: SourceFormat = serde_json::from_str(&fmt_s).unwrap_or(SourceFormat::Xliff21);
    let seg_count: i64 = row.get(8)?;
    let tr_count: i64 = row.get(9)?;
    let app_count: i64 = row.get(10)?;
    Ok(DocumentRecord {
        id: row.get(0)?,
        tenant_id: row.get(1)?,
        project_id: row.get(2)?,
        name: row.get(3)?,
        original_path: row.get(4)?,
        source_format,
        source_locale: row.get(6)?,
        target_locale: row.get(7)?,
        segment_count: seg_count.max(0) as usize,
        translated_count: tr_count.max(0) as usize,
        approved_count: app_count.max(0) as usize,
        created_by: row.get(11)?,
        created_at: row.get(12)?,
        updated_at: row.get(13)?,
    })
}

fn row_to_segment(row: &rusqlite::Row<'_>) -> rusqlite::Result<SegmentRecord> {
    let src_json: String = row.get(8)?;
    let trg_json: Option<String> = row.get(10)?;
    let state_json: String = row.get(12)?;
    let locked_i: i64 = row.get(13)?;
    let approved_i: i64 = row.get(14)?;
    let origin_json: Option<String> = row.get(15)?;
    let score_i: Option<i64> = row.get(16)?;

    Ok(SegmentRecord {
        id: row.get(0)?,
        tenant_id: row.get(1)?,
        project_id: row.get(2)?,
        document_id: row.get(3)?,
        file_id: row.get(4)?,
        unit_id: row.get(5)?,
        segment_key: row.get(6)?,
        ord: row.get(7)?,
        source: serde_json::from_str(&src_json).unwrap_or_default(),
        source_plain: row.get(9)?,
        target: trg_json.and_then(|s| serde_json::from_str(&s).ok()),
        target_plain: row.get(11)?,
        state: serde_json::from_str(&state_json).unwrap_or(SegmentState::Initial),
        locked: locked_i != 0,
        approved: approved_i != 0,
        match_origin: origin_json.and_then(|s| serde_json::from_str(&s).ok()),
        match_score: score_i.map(|v| v.clamp(0, 101) as u8),
        updated_by: row.get(17)?,
        updated_at: row.get(18)?,
    })
}

fn row_to_tm_entry(row: &rusqlite::Row<'_>) -> rusqlite::Result<TmEntryRecord> {
    let src_json: String = row.get(5)?;
    let trg_json: String = row.get(7)?;
    let origin_json: String = row.get(12)?;
    let usage: i64 = row.get(14)?;
    Ok(TmEntryRecord {
        id: row.get(0)?,
        tenant_id: row.get(1)?,
        project_id: row.get(2)?,
        source_locale: row.get(3)?,
        target_locale: row.get(4)?,
        source: serde_json::from_str(&src_json).unwrap_or_default(),
        source_plain: row.get(6)?,
        target: serde_json::from_str(&trg_json).unwrap_or_default(),
        target_plain: row.get(8)?,
        prev_context: row.get(9)?,
        next_context: row.get(10)?,
        key_context: row.get(11)?,
        origin: serde_json::from_str(&origin_json).unwrap_or(MatchOrigin::Human),
        domain: row.get(13)?,
        usage_count: usage.max(0) as u64,
        created_by: row.get(15)?,
        created_at: row.get(16)?,
        updated_at: row.get(17)?,
    })
}

fn row_to_glossary(row: &rusqlite::Row<'_>) -> rusqlite::Result<GlossaryRecord> {
    let count: i64 = row.get(5)?;
    Ok(GlossaryRecord {
        id: row.get(0)?,
        tenant_id: row.get(1)?,
        project_id: row.get(2)?,
        name: row.get(3)?,
        source_locale: row.get(4)?,
        entry_count: count.max(0) as usize,
        created_by: row.get(6)?,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
    })
}

fn row_to_lqa_run(row: &rusqlite::Row<'_>) -> rusqlite::Result<LqaRunRecord> {
    let passed_i: i64 = row.get(5)?;
    let issues: i64 = row.get(6)?;
    let critical: i64 = row.get(7)?;
    let errors: i64 = row.get(8)?;
    let warnings: i64 = row.get(9)?;
    Ok(LqaRunRecord {
        id: row.get(0)?,
        tenant_id: row.get(1)?,
        project_id: row.get(2)?,
        document_id: row.get(3)?,
        mqm_score: row.get(4)?,
        passed: passed_i != 0,
        issue_count: issues.max(0) as usize,
        critical_count: critical.max(0) as usize,
        error_count: errors.max(0) as usize,
        warning_count: warnings.max(0) as usize,
        triggered_by: row.get(10)?,
        created_at: row.get(11)?,
    })
}

fn tm_entry_to_unit(entry: TmEntryRecord) -> Option<TmUnit> {
    Some(TmUnit {
        id: entry.id,
        source_locale: LocaleId::parse(&entry.source_locale).ok()?,
        target_locale: LocaleId::parse(&entry.target_locale).ok()?,
        source: entry.source,
        target: entry.target,
        prev_context: entry.prev_context,
        next_context: entry.next_context,
        key_context: entry.key_context,
        origin: entry.origin,
        domain: entry.domain,
        project: entry.project_id,
        created_by: Some(entry.created_by),
        created_at: Some(entry.created_at),
        updated_by: None,
        updated_at: Some(entry.updated_at),
        usage_count: entry.usage_count,
        metadata: BTreeMap::new(),
    })
}

fn seat_limit(conn: &Connection, tenant_id: &str) -> ApiResult<i64> {
    conn.query_row(
        "SELECT seat_limit FROM tenants WHERE id = ?1",
        params![tenant_id],
        |row| row.get(0),
    )
    .optional()?
    .ok_or_else(|| ApiError::NotFound("tenant not found".to_string()))
}

/// Refuse when every seat is taken. Call it under the same lock as the write it guards.
fn ensure_free_seat(conn: &Connection, tenant_id: &str) -> ApiResult<()> {
    let seat_limit = seat_limit(conn, tenant_id)?;
    let active: i64 = conn.query_row(
        "SELECT COUNT(*) FROM users WHERE tenant_id = ?1 AND active = 1",
        params![tenant_id],
        |row| row.get(0),
    )?;
    if active >= seat_limit {
        return Err(ApiError::QuotaExceeded(format!(
            "seat quota reached ({active}/{seat_limit}); deactivate a member or upgrade the plan"
        )));
    }
    Ok(())
}
