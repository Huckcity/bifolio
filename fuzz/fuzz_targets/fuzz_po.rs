#![no_main]

use bifolio_core::{FormatCodec, SourceFormat};
use bifolio_format::MultiFormatCodec;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let codec = MultiFormatCodec;

    // GNU Gettext .po: parse, reconstruct, and re-parse emitted bytes.
    if let Ok(doc) = codec.parse(data, SourceFormat::GettextPo) {
        if let Ok(emitted) = codec.emit(&doc, SourceFormat::GettextPo) {
            let _ = codec.parse(&emitted, SourceFormat::GettextPo);
        }
    }

    // GNU Gettext .pot template: parse and reconstruct.
    if let Ok(doc) = codec.parse(data, SourceFormat::GettextPot) {
        let _ = codec.emit(&doc, SourceFormat::GettextPot);
    }
});
