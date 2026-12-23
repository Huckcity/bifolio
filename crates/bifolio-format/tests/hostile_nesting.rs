//! Deeply nested input must be refused or parsed, never overflow the stack.
//!
//! A stack overflow aborts the whole process, so one document could stop a Team server.
//! Each case runs on a 2 MiB thread, the default stack of a Tokio worker.

use bifolio_core::{FormatCodec, SourceFormat};
use bifolio_format::MultiFormatCodec;

const DEPTH: usize = 20_000;

fn parse_and_emit(format: SourceFormat, input: String) {
    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(move || {
            if let Ok(doc) = MultiFormatCodec.parse(input.as_bytes(), format) {
                let _ = MultiFormatCodec.emit(&doc, format);
            }
        })
        .expect("spawn parser thread")
        .join()
        .expect("parser must not panic");
}

fn xliff12(body: &str) -> String {
    format!(
        r#"<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" xmlns:mq="MQXliff"><file original="a" source-language="en" target-language="de" datatype="plaintext"><body>{body}</body></file></xliff>"#
    )
}

fn nested(open: &str, close: &str, inner: &str) -> String {
    format!("{}{inner}{}", open.repeat(DEPTH), close.repeat(DEPTH))
}

#[test]
fn nested_xliff12_family_inline_tags() {
    for (open, close) in [
        ("<g id=\"1\">", "</g>"),
        ("<mrk mtype=\"x\">", "</mrk>"),
        ("<mq:rxt>", "</mq:rxt>"),
        ("<ph id=\"1\">", "</ph>"),
        ("<sub>", "</sub>"),
    ] {
        let rich = nested(open, close, "x");
        let doc = xliff12(&format!(
            r#"<trans-unit id="1"><source>{rich}</source><target>{rich}</target></trans-unit>"#
        ));
        for format in [
            SourceFormat::Xliff12,
            SourceFormat::SdlXliff,
            SourceFormat::MqXliff,
        ] {
            parse_and_emit(format, doc.clone());
        }
    }
}

#[test]
fn nested_xliff12_family_groups() {
    let doc = xliff12(&nested(
        "<group id=\"g\">",
        "</group>",
        r#"<trans-unit id="1"><source>x</source></trans-unit>"#,
    ));
    for format in [
        SourceFormat::Xliff12,
        SourceFormat::SdlXliff,
        SourceFormat::MqXliff,
    ] {
        parse_and_emit(format, doc.clone());
    }
}

#[test]
fn nested_xliff2() {
    let wrap = |body: String| {
        format!(
            r#"<xliff version="2.1" xmlns="urn:oasis:names:tc:xliff:document:2.0" xmlns:mda="urn:oasis:names:tc:xliff:metadata:2.0" srcLang="en" trgLang="de"><file id="f">{body}</file></xliff>"#
        )
    };
    let unit = |source: &str| {
        format!(r#"<unit id="u"><segment id="s"><source>{source}</source></segment></unit>"#)
    };
    let mut groups = String::new();
    for i in 0..DEPTH {
        groups.push_str(&format!("<group id=\"g{i}\">"));
    }
    groups.push_str(&unit("x"));
    groups.push_str(&"</group>".repeat(DEPTH));
    let mut pcs = String::new();
    for i in 0..DEPTH {
        pcs.push_str(&format!("<pc id=\"p{i}\">"));
    }
    pcs.push('x');
    pcs.push_str(&"</pc>".repeat(DEPTH));
    let meta = format!(
        "<mda:metadata>{}</mda:metadata>{}",
        nested(
            "<mda:metaGroup>",
            "</mda:metaGroup>",
            "<mda:meta type=\"a\">b</mda:meta>"
        ),
        unit("x")
    );
    for body in [groups, unit(&pcs), meta] {
        parse_and_emit(SourceFormat::Xliff21, wrap(body.clone()));
        parse_and_emit(SourceFormat::Xliff20, wrap(body));
    }
}

#[test]
fn nested_structured_and_xml_formats() {
    let json = nested("{\"a\":", "}", "\"x\"");
    for format in [
        SourceFormat::JsonFlat,
        SourceFormat::JsonNested,
        SourceFormat::I18nextJson,
        SourceFormat::FlutterArb,
        SourceFormat::AppleXcstrings,
        SourceFormat::Yaml,
    ] {
        parse_and_emit(format, json.clone());
    }
    // One key whose dotted path would nest just as deeply when written back out.
    let dotted = format!("{{\"{}a\":\"x\"}}", "a.".repeat(DEPTH));
    for format in [
        SourceFormat::JsonFlat,
        SourceFormat::JsonNested,
        SourceFormat::I18nextJson,
        SourceFormat::Yaml,
    ] {
        parse_and_emit(format, dotted.clone());
    }
    parse_and_emit(
        SourceFormat::AndroidXml,
        format!(
            "<resources><string name=\"a\">{}</string></resources>",
            nested("<b>", "</b>", "x")
        ),
    );
    parse_and_emit(
        SourceFormat::Tmx14b,
        format!(
            r#"<tmx version="1.4"><header srclang="en" datatype="plaintext" segtype="sentence" adminlang="en" creationtool="x" creationtoolversion="1" o-tmf="x"/><body><tu><tuv xml:lang="en"><seg>{0}</seg></tuv><tuv xml:lang="de"><seg>{0}</seg></tuv></tu></body></tmx>"#,
            nested("<hi>", "</hi>", "x")
        ),
    );
    parse_and_emit(
        SourceFormat::TbxV3,
        format!(
            "<tbx><text><body>{}</body></text></tbx>",
            nested("<descripGrp>", "</descripGrp>", "x")
        ),
    );
    parse_and_emit(
        SourceFormat::FluentFtl,
        format!("a = {}", nested("{", "}", "\"x\"")),
    );
}
