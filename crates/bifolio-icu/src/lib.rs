//! ICU MessageFormat 1 & 2, CLDR 49 plural/ordinal, placeholder, and pseudo-l10n engine (stub — WS-3).

use bifolio_core::{
    IcuEngine, IcuNode, LocaleId, Placeholder, PluralCategory, PseudoConfig, PseudoResult, Result,
};

/// Placeholder ICU/CLDR engine implementing `bifolio_core::IcuEngine`.
#[derive(Debug, Default, Clone)]
pub struct DefaultIcuEngine;

impl IcuEngine for DefaultIcuEngine {
    fn parse_icu(&self, _input: &str) -> Result<Vec<IcuNode>> {
        todo!("WS-3: implement ICU MessageFormat 1 & 2 parser")
    }

    fn validate_icu(&self, _input: &str) -> Result<()> {
        todo!("WS-3: implement ICU MessageFormat validator")
    }

    fn plural_category(
        &self,
        _locale: &LocaleId,
        _value: f64,
        _ordinal: bool,
    ) -> Result<PluralCategory> {
        todo!("WS-3: implement CLDR 49 plural/ordinal evaluator")
    }

    fn extract_placeholders(&self, _input: &str) -> Vec<Placeholder> {
        todo!("WS-3: implement placeholder extractor")
    }

    fn pseudo_localize(&self, _input: &str, _config: &PseudoConfig) -> Result<PseudoResult> {
        todo!("WS-3: implement deterministic pseudo-localization")
    }
}
