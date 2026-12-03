#![no_main]

use std::sync::OnceLock;

use bifolio_core::{LocaleId, Segmenter};
use bifolio_srx::{
    SrxEngine, SrxSegmenter, parse_srx_with_options, regex_compat::translate_icu_regex,
    serialize_srx,
};
use libfuzzer_sys::fuzz_target;

struct SrxLocales {
    en: LocaleId,
    de: LocaleId,
    ja: LocaleId,
}

fn srx_locales() -> &'static SrxLocales {
    static LOCS: OnceLock<SrxLocales> = OnceLock::new();
    LOCS.get_or_init(|| SrxLocales {
        en: LocaleId::parse("en-US").expect("valid en-US"),
        de: LocaleId::parse("de-DE").expect("valid de-DE"),
        ja: LocaleId::parse("ja-JP").expect("valid ja-JP"),
    })
}

fuzz_target!(|data: &[u8]| {
    // Keep input bounded for regex compilation & segmentation to avoid artificial DoS timeouts.
    if data.len() > 4096 {
        return;
    }

    let Ok(s) = std::str::from_utf8(data) else {
        return;
    };

    let locs = srx_locales();

    // 1. Default SRX 2.0 segmenter on arbitrary UTF-8 text (EN, DE, JA)
    let _ = SrxSegmenter.segment(s, &locs.en);
    if s.len() <= 1024 {
        let _ = SrxSegmenter.segment(s, &locs.de);
        let _ = SrxSegmenter.segment(s, &locs.ja);
    }

    // 2. SRX 2.0 XML parser + serializer round-trip
    if let Ok((doc, _opts)) = parse_srx_with_options(s) {
        let serialized = serialize_srx(&doc);
        let _ = parse_srx_with_options(&serialized);

        // Compile custom ruleset & run on a short probe sentence if rule count is reasonable
        let total_rules: usize = doc.language_rules.iter().map(|lr| lr.rules.len()).sum();
        if total_rules <= 32 {
            if let Ok(engine) = SrxEngine::from_srx_xml(s) {
                let _ = engine.segment("Dr. Smith went home. He rested! Ready?", &locs.en);
            }
        }
    }

    // 3. ICU/Java regex compatibility translator
    if s.len() <= 256 {
        let _ = translate_icu_regex(s);
    }
});
