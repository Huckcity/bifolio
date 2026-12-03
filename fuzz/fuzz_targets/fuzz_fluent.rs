#![no_main]

use bifolio_core::{FormatCodec, SourceFormat};
use bifolio_format::{MultiFormatCodec, parse_ftl_summary as format_parse_ftl_summary};
use bifolio_icu::{parse_ftl, parse_ftl_summary};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let codec = MultiFormatCodec;

    // bifolio-format lossless Fluent codec (parse + emit + re-parse)
    if let Ok(doc) = codec.parse(data, SourceFormat::FluentFtl) {
        if let Ok(emitted) = codec.emit(&doc, SourceFormat::FluentFtl) {
            let _ = codec.parse(&emitted, SourceFormat::FluentFtl);
        }
    }

    // bifolio-icu full Fluent 1.0 AST parser & summaries
    if let Ok(s) = std::str::from_utf8(data) {
        let _ = parse_ftl(s);
        let _ = parse_ftl_summary(s);
        let _ = format_parse_ftl_summary(s);
    }
});
