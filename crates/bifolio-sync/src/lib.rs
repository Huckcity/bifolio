//! Git/PR bilingual diff and external TMS migration engine (stub — implemented in WS-6).

use bifolio_core::{BilingualDiff, Document, Result, SyncDiffer};

/// Placeholder bilingual diff engine implementing `bifolio_core::SyncDiffer`.
#[derive(Debug, Default, Clone)]
pub struct DefaultSyncDiffer;

impl SyncDiffer for DefaultSyncDiffer {
    fn diff(
        &self,
        _base: &Document,
        _head: &Document,
        _base_ref: &str,
        _head_ref: &str,
    ) -> Result<BilingualDiff> {
        todo!("WS-6: implement bilingual diff engine")
    }
}
