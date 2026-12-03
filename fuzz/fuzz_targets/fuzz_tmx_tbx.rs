#![no_main]

use std::sync::OnceLock;

use bifolio_core::{FormatCodec, LocaleId, SourceFormat};
use bifolio_format::{
    MultiFormatCodec, emit_tbx_glossary, emit_tmx_units, parse_tbx_glossary, parse_tmx_units,
};
use libfuzzer_sys::fuzz_target;

fn en_locale() -> &'static LocaleId {
    static EN: OnceLock<LocaleId> = OnceLock::new();
    EN.get_or_init(|| LocaleId::parse("en-US").expect("valid static locale"))
}

fuzz_target!(|data: &[u8]| {
    let codec = MultiFormatCodec;

    // TMX 1.4b document codec
    if let Ok(doc) = codec.parse(data, SourceFormat::Tmx14b) {
        if let Ok(emitted) = codec.emit(&doc, SourceFormat::Tmx14b) {
            let _ = codec.parse(&emitted, SourceFormat::Tmx14b);
        }
    }

    // TBX v3 document codec
    if let Ok(doc) = codec.parse(data, SourceFormat::TbxV3) {
        if let Ok(emitted) = codec.emit(&doc, SourceFormat::TbxV3) {
            let _ = codec.parse(&emitted, SourceFormat::TbxV3);
        }
    }

    // Direct TMX unit and TBX glossary parsers + emitters
    if let Ok(text) = std::str::from_utf8(data) {
        if let Ok(units) = parse_tmx_units(text) {
            let rendered = emit_tmx_units(&units, en_locale());
            let _ = parse_tmx_units(&rendered);
        }

        if let Ok(glossary) = parse_tbx_glossary(text) {
            let rendered = emit_tbx_glossary(&glossary);
            let _ = parse_tbx_glossary(&rendered);
        }
    }
});
