//! Unified error and result contracts for all Bifolio engines.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Unified result alias across all Bifolio crates.
pub type Result<T> = std::result::Result<T, BifolioError>;

/// Structured, serializable error taxonomy shared across engines, CLI, server, and WASM.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Error)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum BifolioError {
    /// Input could not be parsed according to the target localization format specification.
    #[error("format parse error ({format}): {message}")]
    FormatParse {
        format: String,
        message: String,
        line: Option<usize>,
        column: Option<usize>,
    },

    /// Output could not be emitted or reconstructed cleanly into the target format.
    #[error("format emit error ({format}): {message}")]
    FormatEmit { format: String, message: String },

    /// Requested format or conversion path is not supported.
    #[error("unsupported format: {0}")]
    UnsupportedFormat(String),

    /// Invalid BCP-47 locale identifier.
    #[error("invalid BCP-47 locale '{input}': {reason}")]
    InvalidLocale { input: String, reason: String },

    /// SRX rule parsing, compilation, or segmentation error.
    #[error("SRX error: {0}")]
    Srx(String),

    /// ICU MessageFormat 1/2 or Fluent syntax/evaluation error.
    #[error("ICU/Fluent error: {message}")]
    Icu {
        message: String,
        offset: Option<usize>,
    },

    /// Translation Memory or glossary store error (including SQLite failures).
    #[error("TM/glossary storage error: {0}")]
    Storage(String),

    /// LQA engine execution or configuration error.
    #[error("LQA error: {0}")]
    Lqa(String),

    /// Bilingual diff, review pack, or external TMS migration error.
    #[error("sync/migration error: {0}")]
    Sync(String),

    /// Licence verification, signature, expiry, or tier enforcement error.
    #[error("licence error: {0}")]
    Licence(String),

    /// Tier gate exceeded (e.g. free segment limit or Pro/Team-only feature).
    #[error("tier limit reached ({required_tier} required): {message}")]
    TierRequired {
        required_tier: String,
        message: String,
    },

    /// Generic invalid argument or contract precondition violation.
    #[error("invalid argument: {0}")]
    InvalidArgument(String),

    /// Filesystem or transport I/O error represented as a message for cross-target serialization.
    #[error("I/O error: {0}")]
    Io(String),
}

impl From<std::io::Error> for BifolioError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err.to_string())
    }
}

impl From<serde_json::Error> for BifolioError {
    fn from(err: serde_json::Error) -> Self {
        Self::FormatParse {
            format: "json".to_string(),
            message: err.to_string(),
            line: Some(err.line()),
            column: Some(err.column()),
        }
    }
}
