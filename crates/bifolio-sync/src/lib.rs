//! Bifolio localization engineering, Git-native bilingual diff/merge, review packs,
//! statistical corpus alignment, project sync planning, and incumbent TMS migration engine.
//!
//! # Modules
//! - [`diff`] — Structural semantic bilingual diff, word/tag/note diffs, and 3-way bilingual merge
//! - [`review_pack`] — Printable diff-highlighted HTML review packs, lossless TSV/CSV sheets, and re-importer
//! - [`align`] — Gale-Church statistical sentence aligner with anchor/number/cognate scoring -> `Vec<TmUnit>`
//! - [`migrate`] — RWS Trados `.sdlxliff`, memoQ `.mqxliff`, Lokalise JSON, and Crowdin bundle migration
//! - [`project`] — `bifolio.toml` manifest parser/validator/emitter and multi-locale sync planner

pub mod align;
pub mod diff;
pub mod migrate;
pub mod project;
pub mod review_pack;

pub use align::{
    AlignConfig, AlignedPair, AlignmentBead, AlignmentResult, BeadCounts, align_parallel_texts,
    align_sentences, gale_church_distance, split_sentences,
};
pub use diff::{
    DefaultSyncDiffer, DiffSide, MergeConflict, MergeConflictKind, MergeOptions, MergeResult,
    MergeStats, MergeStrategy, NoteDiff, NoteDiffKind, SemanticDiff, SemanticDiffEntry, TagDiff,
    TagDiffKind, WordDelta, WordDiffOp, WordDiffSpan, diff_inline_tags, diff_notes, diff_words,
    format_conflict_marker, has_conflict_markers, merge_three_way, semantic_diff,
};
pub use migrate::{
    CrowdinConfig, CrowdinFileEntry, MigrationBundle, MigrationReport, crowdin_pattern_to_bifolio,
    emit_mqxliff, emit_sdlxliff, import_crowdin_bundle, import_lokalise_json, parse_crowdin_yml,
    parse_mqxliff, parse_sdlxliff,
};
pub use project::{
    CiGatePolicy, CiGateViolation, FileMapping, GlossarySection, LocaleSyncPlan, LqaProfile,
    LqaProfileSection, ManifestValidationIssue, MigrationMetadata, ProjectManifest, ProjectSection,
    SyncAction, SyncActionKind, SyncPlan, TmSection, emit_bifolio_toml, matches_glob,
    parse_bifolio_toml, plan_sync, resolve_target_path, validate_manifest,
    validate_manifest_strict,
};
pub use review_pack::{
    REVIEW_PACK_HEADERS, ReimportOptions, ReimportReport, ReviewPackOptions,
    decode_richtext_inline, encode_richtext_inline, escape_html, export_csv,
    export_html_review_pack, export_tsv, reimport_csv, reimport_tsv,
};
