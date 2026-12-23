//! Quality checks must survive deeply nested ICU messages.
//!
//! A stack overflow aborts the whole process, so one document could stop a Team server
//! every time its checks ran. Each case runs on a 2 MiB thread, as on a Tokio worker.

use bifolio_core::{FormatCodec, LqaChecker, LqaConfig, SourceFormat};
use bifolio_format::MultiFormatCodec;
use bifolio_lqa::DefaultLqaChecker;

fn checked(message: String) -> Vec<String> {
    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(move || {
            let xliff = format!(
                r#"<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2"><file original="a" source-language="en" target-language="de" datatype="plaintext"><body><trans-unit id="1"><source>{message}</source><target>{message}</target></trans-unit></body></file></xliff>"#
            );
            let doc = MultiFormatCodec
                .parse(xliff.as_bytes(), SourceFormat::Xliff12)
                .expect("parse");
            let report = DefaultLqaChecker
                .check(&doc, &LqaConfig::default(), None)
                .expect("check");
            report.issues.into_iter().map(|i| i.message).collect()
        })
        .expect("spawn checker thread")
        .join()
        .expect("checker must not panic")
}

fn nested_select(depth: usize) -> String {
    format!(
        "{}x{}",
        "{a, select, other {".repeat(depth),
        "}}".repeat(depth)
    )
}

#[test]
fn deep_nesting_is_reported_not_fatal() {
    for depth in [100, 20_000] {
        let messages = checked(nested_select(depth));
        assert!(
            messages.iter().any(|m| m.contains("nested too deeply")),
            "depth {depth}: {messages:?}"
        );
    }
    // Unclosed and plural forms take the same path.
    checked("{a, select, other {".repeat(20_000));
    checked("{a, plural, one {# x} other {".repeat(20_000));
    checked("{".repeat(100_000));
}

#[test]
fn realistic_nesting_is_still_accepted() {
    let messages = checked(nested_select(10));
    assert!(!messages.iter().any(|m| m.contains("ICU")), "{messages:?}");
}
