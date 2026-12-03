//! Automated Localization QA engine (stub — implemented in WS-5).

use bifolio_core::{Document, Glossary, LqaChecker, LqaConfig, LqaReport, Result, SarifReport};

/// Placeholder LQA checker implementing `bifolio_core::LqaChecker`.
#[derive(Debug, Default, Clone)]
pub struct DefaultLqaChecker;

impl LqaChecker for DefaultLqaChecker {
    fn check(
        &self,
        _doc: &Document,
        _config: &LqaConfig,
        _glossary: Option<&Glossary>,
    ) -> Result<LqaReport> {
        todo!("WS-5: implement 35+ rule automated LQA engine")
    }

    fn to_sarif(&self, _report: &LqaReport, _artifact_uri: &str) -> SarifReport {
        todo!("WS-5: implement SARIF 2.1.0 serializer")
    }
}
