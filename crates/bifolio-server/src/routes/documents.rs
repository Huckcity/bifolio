//! Document import/export (`bifolio-format` + `bifolio-srx`), CAT segment editing,
//! revision history, comments, and ICU inspection (`bifolio-icu`).

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use bifolio_core::{
    Document, FormatCodec, IcuEngine, IcuNode, LocaleId, MatchOrigin, Note, Placeholder,
    PluralCategory, PseudoConfig, PseudoResult, RichText, Segment, SegmentState, Segmenter,
    SourceFormat,
};
use bifolio_format::MultiFormatCodec;
use bifolio_icu::DefaultIcuEngine;
use bifolio_srx::SrxSegmenter;
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::auth::{AuthContext, Role};
use crate::db::{
    DocumentRecord, NewAuditLogInput, NewDocumentInput, NewSegmentCommentInput,
    SegmentCommentRecord, SegmentRecord, SegmentRevisionRecord, UpdateSegmentInput,
    UpsertTmEntryInput,
};
use crate::error::{ApiError, ApiResult};
use crate::ws::WsEvent;

/// Request body for `POST /api/v1/projects/{id}/documents/import`.
#[derive(Debug, Deserialize)]
pub struct ImportDocumentRequest {
    pub name: String,
    pub original_path: Option<String>,
    /// Format identifier (e.g. `"xliff21"`, `"po"`, `"ftl"`, `"android"`, `"json"`, `"auto"`).
    #[serde(default = "default_auto")]
    pub format: String,
    /// UTF-8 document text content to import.
    pub content: String,
    pub source_locale: Option<String>,
    pub target_locale: Option<String>,
    /// When `true`, splits multi-sentence source segments via `bifolio-srx` LISA SRX 2.0 rules.
    #[serde(default)]
    pub segment_with_srx: bool,
}

fn default_auto() -> String {
    "auto".to_string()
}

/// Response returned after importing a document.
#[derive(Debug, Serialize)]
pub struct ImportDocumentResponse {
    pub document: DocumentRecord,
    pub segments: Vec<SegmentRecord>,
    pub srx_segmented: bool,
}

/// Query params for `GET /api/v1/projects/{id}/documents/{doc_id}/export`.
#[derive(Debug, Deserialize)]
pub struct ExportQuery {
    pub format: Option<String>,
}

/// Query params for `GET /api/v1/projects/{id}/documents/{doc_id}/segments`.
#[derive(Debug, Deserialize)]
pub struct ListSegmentsQuery {
    pub offset: Option<usize>,
    pub limit: Option<usize>,
    pub search: Option<String>,
}

/// Request body for `PATCH /api/v1/projects/{id}/segments/{seg_id}`.
#[derive(Debug, Deserialize)]
pub struct PatchSegmentRequest {
    /// Plain-text target update (convenience for web/CLI clients).
    pub target_text: Option<String>,
    /// Structured `RichText` target update (preserves inline tags; overrides `target_text`).
    pub target: Option<RichText>,
    pub state: Option<SegmentState>,
    pub approved: Option<bool>,
    pub locked: Option<bool>,
    pub match_origin: Option<MatchOrigin>,
    pub match_score: Option<u8>,
    pub comment: Option<String>,
    /// When `true` and target is non-empty, also upserts the confirmed pair into tenant TM.
    #[serde(default)]
    pub save_to_tm: bool,
}

/// Response for `PATCH /api/v1/projects/{id}/segments/{seg_id}`.
#[derive(Debug, Serialize)]
pub struct PatchSegmentResponse {
    pub segment: SegmentRecord,
    pub revision: SegmentRevisionRecord,
    pub saved_to_tm: bool,
}

/// Detailed segment view including revisions and comments.
#[derive(Debug, Serialize)]
pub struct SegmentDetailResponse {
    pub segment: SegmentRecord,
    pub revisions: Vec<SegmentRevisionRecord>,
    pub comments: Vec<SegmentCommentRecord>,
    /// Comments that came with the imported file, such as Trados or memoQ reviewer comments.
    pub imported_notes: Vec<Note>,
}

/// Request body for `POST /api/v1/projects/{id}/segments/{seg_id}/comments`.
#[derive(Debug, Deserialize)]
pub struct CreateCommentRequest {
    pub body: String,
}

/// Query parameters for `GET /api/v1/projects/{id}/segments/{seg_id}/icu`.
#[derive(Debug, Deserialize)]
pub struct IcuInspectQuery {
    /// Optional numeric value to evaluate CLDR 49 cardinal/ordinal plural category for.
    pub sample_number: Option<String>,
    /// Include pseudo-localized preview (`true` by default).
    pub pseudo: Option<bool>,
}

/// Structured ICU / CLDR / Placeholder / Pseudo-L10n inspection result for a segment.
#[derive(Debug, Serialize)]
pub struct SegmentIcuResponse {
    pub segment_id: String,
    pub source_locale: String,
    pub target_locale: Option<String>,
    pub source_icu_valid: bool,
    pub source_icu_error: Option<String>,
    pub source_ast: Vec<IcuNode>,
    pub source_placeholders: Vec<Placeholder>,
    pub target_icu_valid: Option<bool>,
    pub target_icu_error: Option<String>,
    pub target_ast: Vec<IcuNode>,
    pub target_placeholders: Vec<Placeholder>,
    pub missing_placeholders_in_target: Vec<String>,
    pub target_required_cardinal_categories: Vec<PluralCategory>,
    pub sample_cardinal_category: Option<PluralCategory>,
    pub sample_ordinal_category: Option<PluralCategory>,
    pub pseudo_preview: Option<PseudoResult>,
}

/// `POST /api/v1/projects/{id}/documents/import` — parse via `bifolio-format`, optionally segment
/// via `bifolio-srx`, enforce plan segment limits, and persist to SQLite.
pub async fn import_document(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(project_id): Path<String>,
    Json(req): Json<ImportDocumentRequest>,
) -> ApiResult<(StatusCode, Json<ImportDocumentResponse>)> {
    auth.require(Role::can_manage_projects, "import documents")?;

    let project = state
        .db
        .get_project(&auth.tenant_id, &project_id)?
        .ok_or_else(|| ApiError::NotFound("project not found".to_string()))?;

    let name = req.name.trim();
    if name.is_empty() || name.len() > 200 {
        return Err(ApiError::BadRequest(
            "document name must be between 1 and 200 characters".to_string(),
        ));
    }
    if req.content.is_empty() {
        return Err(ApiError::BadRequest(
            "document content must not be empty".to_string(),
        ));
    }

    let original_path = req
        .original_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(name);

    let format = resolve_source_format(&req.format, original_path, Some(&req.content))?;
    let codec = MultiFormatCodec;
    let mut doc = codec.parse(req.content.as_bytes(), format)?;

    if let Some(ref sl) = req.source_locale {
        doc.source_locale = LocaleId::parse(sl)?;
    } else if doc.source_locale.canonical() == "en"
        && let Ok(proj_src) = LocaleId::parse(&project.source_locale)
    {
        doc.source_locale = proj_src;
    }

    if let Some(ref tl) = req.target_locale {
        doc.target_locale = Some(LocaleId::parse(tl)?);
    } else if doc.target_locale.is_none()
        && let Some(first_target) = project.target_locales.first()
        && let Ok(parsed) = LocaleId::parse(first_target)
    {
        doc.target_locale = Some(parsed);
    }

    if req.segment_with_srx {
        apply_srx_segmentation(&mut doc)?;
    }

    // Enforce Free tier segment-per-file quota (Pro/Team/Site are unlimited).
    let tenant = state
        .db
        .get_tenant(&auth.tenant_id)?
        .ok_or_else(|| ApiError::NotFound("tenant not found".to_string()))?;
    if let Some(max_segs) = tenant.plan.max_segments_per_file() {
        let total = doc.total_segments();
        if total > max_segs {
            return Err(ApiError::QuotaExceeded(format!(
                "document has {total} segments which exceeds the Free plan limit of {max_segs} segments per file"
            )));
        }
    }

    let (document, segments) = state.db.create_document_with_segments(NewDocumentInput {
        tenant_id: &auth.tenant_id,
        project_id: &project_id,
        name,
        original_path,
        doc: &doc,
        created_by: &auth.user_id,
    })?;

    let _ = state.db.append_audit_log(NewAuditLogInput {
        tenant_id: &auth.tenant_id,
        actor_user_id: Some(&auth.user_id),
        actor_email: Some(&auth.email),
        action: "document.imported",
        resource_type: "document",
        resource_id: Some(&document.id),
        detail: serde_json::json!({
            "project_id": project_id,
            "format": document.source_format,
            "segment_count": document.segment_count,
            "srx_segmented": req.segment_with_srx,
        }),
        ip_addr: None,
    });

    state.ws_hub.publish(WsEvent {
        event_type: "document_imported".to_string(),
        tenant_id: auth.tenant_id.clone(),
        project_id,
        document_id: Some(document.id.clone()),
        segment_id: None,
        actor_user_id: auth.user_id,
        actor_email: auth.email,
        payload: serde_json::json!({
            "name": document.name,
            "segment_count": document.segment_count,
        }),
        timestamp: Utc::now().to_rfc3339(),
    });

    Ok((
        StatusCode::CREATED,
        Json(ImportDocumentResponse {
            document,
            segments,
            srx_segmented: req.segment_with_srx,
        }),
    ))
}

/// `GET /api/v1/projects/{id}/documents` — list documents in a project owned by caller's tenant.
pub async fn list_documents(
    State(state): State<AppState>,
    auth: AuthContext,
    Path(project_id): Path<String>,
) -> ApiResult<Json<Vec<DocumentRecord>>> {
    if state
        .db
        .get_project(&auth.tenant_id, &project_id)?
        .is_none()
    {
        return Err(ApiError::NotFound("project not found".to_string()));
    }
    let docs = state.db.list_documents(&auth.tenant_id, &project_id)?;
    Ok(Json(docs))
}

/// `GET /api/v1/projects/{id}/documents/{doc_id}` — fetch document metadata.
pub async fn get_document(
    State(state): State<AppState>,
    auth: AuthContext,
    Path((project_id, doc_id)): Path<(String, String)>,
) -> ApiResult<Json<DocumentRecord>> {
    let doc = state
        .db
        .get_document_with_ir(&auth.tenant_id, &project_id, &doc_id)?
        .ok_or_else(|| ApiError::NotFound("document not found".to_string()))?;
    Ok(Json(doc.meta))
}

/// `DELETE /api/v1/projects/{id}/documents/{doc_id}` — delete a document (Admin/Manager).
pub async fn delete_document(
    State(state): State<AppState>,
    auth: AuthContext,
    Path((project_id, doc_id)): Path<(String, String)>,
) -> ApiResult<Json<serde_json::Value>> {
    auth.require(Role::can_manage_projects, "delete documents")?;
    let deleted = state
        .db
        .delete_document(&auth.tenant_id, &project_id, &doc_id)?;
    if !deleted {
        return Err(ApiError::NotFound("document not found".to_string()));
    }
    let _ = state.db.append_audit_log(NewAuditLogInput {
        tenant_id: &auth.tenant_id,
        actor_user_id: Some(&auth.user_id),
        actor_email: Some(&auth.email),
        action: "document.deleted",
        resource_type: "document",
        resource_id: Some(&doc_id),
        detail: serde_json::json!({ "project_id": project_id }),
        ip_addr: None,
    });
    Ok(Json(serde_json::json!({ "deleted": true, "id": doc_id })))
}

/// `GET /api/v1/projects/{id}/documents/{doc_id}/export` — lossless export via `bifolio-format`.
pub async fn export_document(
    State(state): State<AppState>,
    auth: AuthContext,
    Path((project_id, doc_id)): Path<(String, String)>,
    Query(query): Query<ExportQuery>,
) -> ApiResult<Response> {
    let (meta, live_doc) = state
        .db
        .load_live_document(&auth.tenant_id, &project_id, &doc_id)?
        .ok_or_else(|| ApiError::NotFound("document not found".to_string()))?;

    let target_format = match query.format.as_deref() {
        Some(f) if !f.trim().is_empty() && !f.eq_ignore_ascii_case("auto") => {
            resolve_source_format(f, &meta.original_path, None)?
        }
        _ => meta.source_format,
    };

    let codec = MultiFormatCodec;
    let bytes = codec.emit(&live_doc, target_format)?;

    let content_type = match target_format {
        SourceFormat::Xliff21
        | SourceFormat::Xliff20
        | SourceFormat::Xliff12
        | SourceFormat::SdlXliff
        | SourceFormat::MqXliff
        | SourceFormat::AndroidXml
        | SourceFormat::Tmx14b
        | SourceFormat::TbxV3 => "application/xml; charset=utf-8",
        SourceFormat::JsonFlat
        | SourceFormat::JsonNested
        | SourceFormat::I18nextJson
        | SourceFormat::FlutterArb
        | SourceFormat::AppleXcstrings => "application/json; charset=utf-8",
        _ => "text/plain; charset=utf-8",
    };

    let safe_filename = sanitize_filename(&meta.name, target_format.extension());
    let mut resp = (StatusCode::OK, bytes).into_response();
    resp.headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
    if let Ok(cd) = HeaderValue::from_str(&format!("attachment; filename=\"{safe_filename}\"")) {
        resp.headers_mut().insert(CONTENT_DISPOSITION, cd);
    }
    Ok(resp)
}

/// `GET /api/v1/projects/{id}/documents/{doc_id}/segments` — list document segments.
pub async fn list_segments(
    State(state): State<AppState>,
    auth: AuthContext,
    Path((project_id, doc_id)): Path<(String, String)>,
    Query(query): Query<ListSegmentsQuery>,
) -> ApiResult<Json<Vec<SegmentRecord>>> {
    if state
        .db
        .get_document_with_ir(&auth.tenant_id, &project_id, &doc_id)?
        .is_none()
    {
        return Err(ApiError::NotFound("document not found".to_string()));
    }
    let segments = state.db.list_segments(
        &auth.tenant_id,
        &project_id,
        &doc_id,
        query.offset.unwrap_or(0),
        query.limit.unwrap_or(100),
        query.search.as_deref(),
    )?;
    Ok(Json(segments))
}

/// `GET /api/v1/projects/{id}/segments/{seg_id}` — fetch segment + revision history + comments.
pub async fn get_segment(
    State(state): State<AppState>,
    auth: AuthContext,
    Path((project_id, seg_id)): Path<(String, String)>,
) -> ApiResult<Json<SegmentDetailResponse>> {
    let segment = state
        .db
        .get_segment(&auth.tenant_id, &project_id, &seg_id)?
        .ok_or_else(|| ApiError::NotFound("segment not found".to_string()))?;
    let revisions = state.db.list_segment_revisions(&auth.tenant_id, &seg_id)?;
    let comments = state.db.list_segment_comments(&auth.tenant_id, &seg_id)?;
    let imported_notes = state
        .db
        .get_document_with_ir(&auth.tenant_id, &project_id, &segment.document_id)?
        .and_then(|stored| serde_json::from_str::<Document>(&stored.document_ir_json).ok())
        .and_then(|doc| {
            doc.all_segments()
                .find(|(file, unit, seg)| {
                    file.id == segment.file_id
                        && unit.id == segment.unit_id
                        && seg.id == segment.segment_key
                })
                .map(|(_, _, seg)| seg.notes.clone())
        })
        .unwrap_or_default();
    Ok(Json(SegmentDetailResponse {
        segment,
        revisions,
        comments,
        imported_notes,
    }))
}

/// `PATCH /api/v1/projects/{id}/segments/{seg_id}` — edit segment target/state, record revision,
/// optionally write to TM, and broadcast a live WebSocket event to collaborators in the same tenant.
pub async fn update_segment(
    State(state): State<AppState>,
    auth: AuthContext,
    Path((project_id, seg_id)): Path<(String, String)>,
    Json(req): Json<PatchSegmentRequest>,
) -> ApiResult<Json<PatchSegmentResponse>> {
    auth.require(Role::can_edit_segments, "edit segments")?;

    let existing = state
        .db
        .get_segment(&auth.tenant_id, &project_id, &seg_id)?
        .ok_or_else(|| ApiError::NotFound("segment not found".to_string()))?;

    // Locked segments can only be edited or unlocked by Reviewer / Manager / Admin.
    if existing.locked && !auth.role.can_approve_segments() {
        return Err(ApiError::Forbidden(
            "locked segment cannot be modified by translator role".to_string(),
        ));
    }

    // Approval or reviewer-level states require Reviewer / Manager / Admin.
    let requires_reviewer = req.approved == Some(true)
        || req.locked.is_some()
        || matches!(
            req.state,
            Some(
                SegmentState::Reviewed
                    | SegmentState::Final
                    | SegmentState::SignedOff
                    | SegmentState::Locked
            )
        );
    if requires_reviewer {
        auth.require(
            Role::can_approve_segments,
            "approve, lock, or sign off segments",
        )?;
    }

    let target_rt = match (req.target, req.target_text) {
        (Some(rt), _) => Some(rt),
        (None, Some(plain)) => Some(RichText::plain(plain)),
        (None, None) => None,
    };

    let (segment, revision) = state.db.update_segment(UpdateSegmentInput {
        tenant_id: &auth.tenant_id,
        project_id: &project_id,
        segment_id: &seg_id,
        target: target_rt,
        state: req.state,
        approved: req.approved,
        locked: req.locked,
        match_origin: req.match_origin.or(Some(MatchOrigin::Human)),
        match_score: req.match_score,
        edited_by: &auth.user_id,
        comment: req.comment.as_deref(),
    })?;

    let mut saved_to_tm = false;
    if req.save_to_tm
        && let Some(ref trg) = segment.target
        && !trg.is_empty()
        && let Some(doc) =
            state
                .db
                .get_document_with_ir(&auth.tenant_id, &project_id, &segment.document_id)?
        && let Some(ref target_locale) = doc.meta.target_locale
    {
        state.db.upsert_tm_entry(UpsertTmEntryInput {
            id: None,
            tenant_id: &auth.tenant_id,
            project_id: Some(&project_id),
            source_locale: &doc.meta.source_locale,
            target_locale,
            source: &segment.source,
            target: trg,
            prev_context: None,
            next_context: None,
            key_context: Some(&segment.unit_id),
            origin: MatchOrigin::Human,
            domain: None,
            created_by: &auth.user_id,
        })?;
        saved_to_tm = true;
    }

    state.ws_hub.publish(WsEvent {
        event_type: "segment_updated".to_string(),
        tenant_id: auth.tenant_id.clone(),
        project_id,
        document_id: Some(segment.document_id.clone()),
        segment_id: Some(segment.id.clone()),
        actor_user_id: auth.user_id,
        actor_email: auth.email,
        payload: serde_json::json!({
            "target_plain": segment.target_plain,
            "state": segment.state,
            "approved": segment.approved,
            "revision_no": revision.revision_no,
        }),
        timestamp: Utc::now().to_rfc3339(),
    });

    Ok(Json(PatchSegmentResponse {
        segment,
        revision,
        saved_to_tm,
    }))
}

/// `GET /api/v1/projects/{id}/segments/{seg_id}/revisions` — list edit revisions for a segment.
pub async fn list_segment_revisions(
    State(state): State<AppState>,
    auth: AuthContext,
    Path((project_id, seg_id)): Path<(String, String)>,
) -> ApiResult<Json<Vec<SegmentRevisionRecord>>> {
    if state
        .db
        .get_segment(&auth.tenant_id, &project_id, &seg_id)?
        .is_none()
    {
        return Err(ApiError::NotFound("segment not found".to_string()));
    }
    let revisions = state.db.list_segment_revisions(&auth.tenant_id, &seg_id)?;
    Ok(Json(revisions))
}

/// `POST /api/v1/projects/{id}/segments/{seg_id}/comments` — add a collaboration comment.
pub async fn add_segment_comment(
    State(state): State<AppState>,
    auth: AuthContext,
    Path((project_id, seg_id)): Path<(String, String)>,
    Json(req): Json<CreateCommentRequest>,
) -> ApiResult<(StatusCode, Json<SegmentCommentRecord>)> {
    let body = req.body.trim();
    if body.is_empty() || body.len() > 4000 {
        return Err(ApiError::BadRequest(
            "comment body must be between 1 and 4000 characters".to_string(),
        ));
    }

    let segment = state
        .db
        .get_segment(&auth.tenant_id, &project_id, &seg_id)?
        .ok_or_else(|| ApiError::NotFound("segment not found".to_string()))?;

    let comment = state.db.add_segment_comment(NewSegmentCommentInput {
        tenant_id: &auth.tenant_id,
        project_id: &project_id,
        document_id: &segment.document_id,
        segment_id: &seg_id,
        author_id: &auth.user_id,
        author_email: &auth.email,
        body,
    })?;

    state.ws_hub.publish(WsEvent {
        event_type: "segment_commented".to_string(),
        tenant_id: auth.tenant_id,
        project_id,
        document_id: Some(segment.document_id),
        segment_id: Some(seg_id),
        actor_user_id: auth.user_id,
        actor_email: auth.email,
        payload: serde_json::json!({
            "comment_id": comment.id,
            "body": comment.body,
        }),
        timestamp: Utc::now().to_rfc3339(),
    });

    Ok((StatusCode::CREATED, Json(comment)))
}

/// `GET /api/v1/projects/{id}/segments/{seg_id}/icu` — inspect segment ICU MessageFormat AST,
/// placeholders, CLDR 49 plural categories, and pseudo-localization via `bifolio-icu`.
pub async fn inspect_segment_icu(
    State(state): State<AppState>,
    auth: AuthContext,
    Path((project_id, seg_id)): Path<(String, String)>,
    Query(query): Query<IcuInspectQuery>,
) -> ApiResult<Json<SegmentIcuResponse>> {
    let segment = state
        .db
        .get_segment(&auth.tenant_id, &project_id, &seg_id)?
        .ok_or_else(|| ApiError::NotFound("segment not found".to_string()))?;

    let doc = state
        .db
        .get_document_with_ir(&auth.tenant_id, &project_id, &segment.document_id)?
        .ok_or_else(|| ApiError::NotFound("document not found".to_string()))?;

    let engine = DefaultIcuEngine;
    let source_text = &segment.source_plain;
    let (source_icu_valid, source_icu_error, source_ast) = match engine.parse_icu(source_text) {
        Ok(ast) => (true, None, ast),
        Err(err) => (false, Some(err.to_string()), Vec::new()),
    };
    let source_placeholders = engine.extract_placeholders(source_text);

    let (target_icu_valid, target_icu_error, target_ast, target_placeholders) =
        if let Some(ref target_text) = segment.target_plain {
            let phs = engine.extract_placeholders(target_text);
            match engine.parse_icu(target_text) {
                Ok(ast) => (Some(true), None, ast, phs),
                Err(err) => (Some(false), Some(err.to_string()), Vec::new(), phs),
            }
        } else {
            (None, None, Vec::new(), Vec::new())
        };

    let missing_placeholders_in_target = if segment.target_plain.is_some() {
        source_placeholders
            .iter()
            .filter_map(|sp| {
                let key = sp.name.as_deref().unwrap_or(sp.raw.as_str());
                let present = target_placeholders
                    .iter()
                    .any(|tp| tp.name.as_deref().unwrap_or(tp.raw.as_str()) == key);
                if present { None } else { Some(key.to_string()) }
            })
            .collect()
    } else {
        Vec::new()
    };

    let active_locale_str = doc
        .meta
        .target_locale
        .as_deref()
        .unwrap_or(&doc.meta.source_locale);
    let active_locale = LocaleId::parse(active_locale_str)?;
    let target_required_cardinal_categories = engine.plural_categories(&active_locale, false);

    let (sample_cardinal_category, sample_ordinal_category) =
        if let Some(ref sample) = query.sample_number {
            let card = engine.plural_category_str(&active_locale, sample, false)?;
            let ord = engine.plural_category_str(&active_locale, sample, true)?;
            (Some(card), Some(ord))
        } else {
            (None, None)
        };

    let pseudo_preview = if query.pseudo.unwrap_or(true) {
        Some(engine.pseudo_localize(source_text, &PseudoConfig::default())?)
    } else {
        None
    };

    Ok(Json(SegmentIcuResponse {
        segment_id: segment.id,
        source_locale: doc.meta.source_locale,
        target_locale: doc.meta.target_locale,
        source_icu_valid,
        source_icu_error,
        source_ast,
        source_placeholders,
        target_icu_valid,
        target_icu_error,
        target_ast,
        target_placeholders,
        missing_placeholders_in_target,
        target_required_cardinal_categories,
        sample_cardinal_category,
        sample_ordinal_category,
        pseudo_preview,
    }))
}

// ---------------------------------------------------------------------------
// Format & SRX helpers
// ---------------------------------------------------------------------------

/// Resolve a format name, or for "auto" the filename and, where there is one, the content.
pub(crate) fn resolve_source_format(
    format_hint: &str,
    filename: &str,
    content: Option<&str>,
) -> ApiResult<SourceFormat> {
    let lower = format_hint.trim().to_ascii_lowercase();
    let parsed = match lower.as_str() {
        "" | "auto" => match content {
            Some(content) => SourceFormat::detect(filename, content.as_bytes()),
            None => SourceFormat::from_path_hint(filename),
        }
        .ok_or_else(|| {
            ApiError::BadRequest(format!(
                "unable to infer format from filename '{filename}'; pass an explicit format"
            ))
        })?,
        "xliff" | "xliff2" | "xliff21" | "xlf" => SourceFormat::Xliff21,
        "xliff20" => SourceFormat::Xliff20,
        "xliff12" => SourceFormat::Xliff12,
        "sdlxliff" => SourceFormat::SdlXliff,
        "mqxliff" => SourceFormat::MqXliff,
        "po" | "gettext_po" => SourceFormat::GettextPo,
        "pot" | "gettext_pot" => SourceFormat::GettextPot,
        "android" | "android_xml" | "xml" => SourceFormat::AndroidXml,
        "strings" | "apple_strings" => SourceFormat::AppleStrings,
        "xcstrings" | "apple_xcstrings" => SourceFormat::AppleXcstrings,
        "ftl" | "fluent" | "fluent_ftl" => SourceFormat::FluentFtl,
        "json" | "json_nested" => SourceFormat::JsonNested,
        "json_flat" => SourceFormat::JsonFlat,
        "i18next" | "i18next_json" => SourceFormat::I18nextJson,
        "arb" | "flutter_arb" => SourceFormat::FlutterArb,
        "yaml" | "yml" => SourceFormat::Yaml,
        "properties" | "java_properties" => SourceFormat::JavaProperties,
        "tmx" | "tmx14b" => SourceFormat::Tmx14b,
        "tbx" | "tbx_v3" => SourceFormat::TbxV3,
        other => {
            return Err(ApiError::BadRequest(format!(
                "unsupported localization format '{other}'"
            )));
        }
    };
    Ok(parsed)
}

fn apply_srx_segmentation(doc: &mut Document) -> ApiResult<()> {
    let segmenter = SrxSegmenter;
    for file in &mut doc.files {
        let locale = file.source_locale.as_ref().unwrap_or(&doc.source_locale);
        for unit in &mut file.units {
            let mut new_segments = Vec::new();
            for seg in &unit.segments {
                let plain = seg.source.plain_text();
                let res = segmenter.segment(&plain, locale)?;
                if res.segments.len() <= 1 {
                    new_segments.push(seg.clone());
                } else {
                    for (idx, span) in res.segments.into_iter().enumerate() {
                        new_segments.push(Segment {
                            id: format!("{}-s{}", seg.id, idx + 1),
                            unit_id: seg.unit_id.clone(),
                            source: RichText::plain(span.text),
                            target: if idx == 0 { seg.target.clone() } else { None },
                            state: if idx == 0 {
                                seg.state
                            } else {
                                SegmentState::Initial
                            },
                            sub_state: None,
                            locked: seg.locked,
                            approved: if idx == 0 { seg.approved } else { false },
                            match_origin: if idx == 0 { seg.match_origin } else { None },
                            match_score: if idx == 0 { seg.match_score } else { None },
                            notes: if idx == 0 {
                                seg.notes.clone()
                            } else {
                                Vec::new()
                            },
                            metadata: seg.metadata.clone(),
                        });
                    }
                }
            }
            unit.segments = new_segments;
        }
    }
    Ok(())
}

fn sanitize_filename(name: &str, ext: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = clean.trim_matches('_');
    let base = if trimmed.is_empty() {
        "export"
    } else {
        trimmed
    };
    if base
        .to_ascii_lowercase()
        .ends_with(&format!(".{}", ext.to_ascii_lowercase()))
    {
        base.to_string()
    } else {
        format!("{base}.{ext}")
    }
}
