#![no_main]

use bifolio_core::{FormatCodec, SourceFormat};
use bifolio_format::MultiFormatCodec;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let codec = MultiFormatCodec;

    // Android strings.xml: parse, validate, reconstruct, and re-parse emitted bytes.
    if let Ok(doc) = codec.parse(data, SourceFormat::AndroidXml) {
        if let Ok(emitted) = codec.emit(&doc, SourceFormat::AndroidXml) {
            let _ = codec.parse(&emitted, SourceFormat::AndroidXml);
        }
    }
    let _ = codec.validate(data, SourceFormat::AndroidXml);
});
