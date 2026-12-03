#![no_main]

use std::collections::BTreeMap;
use std::sync::OnceLock;

use bifolio_core::{FormatCodec, LocaleId, SourceFormat};
use bifolio_format::MultiFormatCodec;
use bifolio_sync::{
    crowdin_pattern_to_bifolio, emit_mqxliff, emit_sdlxliff, import_crowdin_bundle,
    import_lokalise_json, parse_crowdin_yml, parse_mqxliff, parse_sdlxliff,
};
use libfuzzer_sys::fuzz_target;

struct SyncFixtures {
    en: LocaleId,
    de: LocaleId,
    bundle: BTreeMap<String, String>,
}

fn fixtures() -> &'static SyncFixtures {
    static FIX: OnceLock<SyncFixtures> = OnceLock::new();
    FIX.get_or_init(|| {
        let mut bundle = BTreeMap::new();
        bundle.insert(
            "locales/en/app.json".to_string(),
            r#"{"hello": "Hello {name}", "bye": "Goodbye"}"#.to_string(),
        );
        bundle.insert(
            "locales/de/app.json".to_string(),
            r#"{"hello": "Hallo {name}", "bye": "Tschüss"}"#.to_string(),
        );
        SyncFixtures {
            en: LocaleId::parse("en").expect("valid en"),
            de: LocaleId::parse("de").expect("valid de"),
            bundle,
        }
    })
}

fuzz_target!(|data: &[u8]| {
    let codec = MultiFormatCodec;
    let fix = fixtures();

    // 1. RWS Trados .sdlxliff importer & round-trip exporter
    if let Ok(doc) = parse_sdlxliff(data) {
        if let Ok(emitted) = emit_sdlxliff(&doc) {
            let _ = parse_sdlxliff(&emitted);
        }
    }
    if let Ok(doc) = codec.parse(data, SourceFormat::SdlXliff) {
        let _ = codec.emit(&doc, SourceFormat::SdlXliff);
    }

    // 2. memoQ .mqxliff importer & round-trip exporter
    if let Ok(doc) = parse_mqxliff(data) {
        if let Ok(emitted) = emit_mqxliff(&doc) {
            let _ = parse_mqxliff(&emitted);
        }
    }
    if let Ok(doc) = codec.parse(data, SourceFormat::MqXliff) {
        let _ = codec.emit(&doc, SourceFormat::MqXliff);
    }

    // 3. Lokalise JSON & Crowdin YAML / bundle importers
    if let Ok(s) = std::str::from_utf8(data) {
        let _ = import_lokalise_json(s, Some(&fix.en));

        if let Ok(cfg) = parse_crowdin_yml(s) {
            for entry in &cfg.files {
                let _ = crowdin_pattern_to_bifolio(&entry.translation);
            }
            let _ = import_crowdin_bundle(
                s,
                &fix.bundle,
                &fix.en,
                std::slice::from_ref(&fix.de),
                "fuzz-project",
            );
        }
    }
});
