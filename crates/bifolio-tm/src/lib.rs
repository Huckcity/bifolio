//! SQLite + trigram Translation Memory & Terminology engine (stub — implemented in WS-4).

use bifolio_core::{Document, LeverageReport, LocaleId, Result, TmMatch, TmQuery, TmStore, TmUnit};

/// Placeholder SQLite TM store implementing `bifolio_core::TmStore`.
#[derive(Debug, Default)]
pub struct SqliteTmStore;

impl TmStore for SqliteTmStore {
    fn upsert(&mut self, _unit: TmUnit) -> Result<String> {
        todo!("WS-4: implement TM unit upsert")
    }

    fn query(&self, _query: &TmQuery) -> Result<Vec<TmMatch>> {
        todo!("WS-4: implement TM fuzzy query")
    }

    fn concordance(&self, _term: &str, _locale: &LocaleId, _limit: usize) -> Result<Vec<TmUnit>> {
        todo!("WS-4: implement TM concordance search")
    }

    fn leverage(&self, _doc: &Document, _min_score: u8) -> Result<LeverageReport> {
        todo!("WS-4: implement TM leverage matrix")
    }

    fn count(&self) -> Result<usize> {
        todo!("WS-4: implement TM unit count")
    }
}
