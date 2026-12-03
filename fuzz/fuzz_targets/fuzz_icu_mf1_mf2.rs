#![no_main]

use std::sync::OnceLock;

use bifolio_core::{IcuEngine, LocaleId, PseudoConfig};
use bifolio_icu::{
    DefaultIcuEngine, PluralOperands, eval_ldml_condition, evaluate_plural,
    extract_all_placeholders, extract_icu_placeholders, parse_icu_mf1, parse_mf2, parse_mf2_ast,
};
use libfuzzer_sys::fuzz_target;

struct CachedLocales {
    en: LocaleId,
    ru: LocaleId,
    ar: LocaleId,
    fr: LocaleId,
    sample_op: PluralOperands,
}

fn locales() -> &'static CachedLocales {
    static LOCS: OnceLock<CachedLocales> = OnceLock::new();
    LOCS.get_or_init(|| CachedLocales {
        en: LocaleId::parse("en-US").expect("valid en-US"),
        ru: LocaleId::parse("ru").expect("valid ru"),
        ar: LocaleId::parse("ar").expect("valid ar"),
        fr: LocaleId::parse("fr").expect("valid fr"),
        sample_op: PluralOperands::parse("21.50").expect("valid operands"),
    })
}

fuzz_target!(|data: &[u8]| {
    let Ok(s) = std::str::from_utf8(data) else {
        return;
    };

    let engine = DefaultIcuEngine;
    let locs = locales();

    // ICU MessageFormat 1 & 2 parsing + validation
    let _ = parse_icu_mf1(s);
    let _ = extract_icu_placeholders(s);
    let _ = parse_mf2(s);
    let _ = parse_mf2_ast(s);
    let _ = engine.parse_icu(s);
    let _ = engine.validate_icu(s);

    // Multi-format placeholder extraction
    let _ = extract_all_placeholders(s);

    // CLDR 49 plural string operands & multi-locale cardinal/ordinal evaluation
    if let Ok(ops) = PluralOperands::parse(s) {
        let _ = evaluate_plural(&locs.en, &ops, false);
        let _ = evaluate_plural(&locs.en, &ops, true);
        let _ = evaluate_plural(&locs.ru, &ops, false);
        let _ = evaluate_plural(&locs.ar, &ops, false);
        let _ = evaluate_plural(&locs.fr, &ops, false);
    }

    // Dynamic LDML plural condition evaluator & BCP-47 locale parser
    if s.len() <= 512 {
        let _ = eval_ldml_condition(s, &locs.sample_op);
        let _ = LocaleId::parse(s);
    }

    // Deterministic pseudo-localization (bounded length)
    if s.len() <= 1024 {
        let _ = engine.pseudo_localize(s, &PseudoConfig::default());
    }
});
