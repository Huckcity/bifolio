#![no_main]

use bifolio_core::{FormatCodec, SourceFormat};
use bifolio_format::MultiFormatCodec;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let codec = MultiFormatCodec;

    // XLIFF 2.1: parse, validate, reconstruct, and re-parse emitted bytes.
    if let Ok(doc) = codec.parse(data, SourceFormat::Xliff21) {
        if let Ok(emitted) = codec.emit(&doc, SourceFormat::Xliff21) {
            let _ = codec.parse(&emitted, SourceFormat::Xliff21);
        }
    }
    let _ = codec.validate(data, SourceFormat::Xliff21);

    // XLIFF 2.0: parse and reconstruct.
    if let Ok(doc) = codec.parse(data, SourceFormat::Xliff20) {
        let _ = codec.emit(&doc, SourceFormat::Xliff20);
    }
});
