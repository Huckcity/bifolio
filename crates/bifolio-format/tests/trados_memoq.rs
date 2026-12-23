//! Trados and memoQ files through `MultiFormatCodec`, which the server, the browser studio
//! and the CLI all use. Markup follows files written by the tools themselves.

use bifolio_core::{
    Document, FormatCodec, MatchOrigin, NoteTarget, RichText, Segment, SegmentState, SourceFormat,
};
use bifolio_format::MultiFormatCodec;

fn parse(input: &str, format: SourceFormat) -> Document {
    MultiFormatCodec
        .parse(input.as_bytes(), format)
        .unwrap_or_else(|e| panic!("{e}\n{input}"))
}

fn emit(doc: &Document, format: SourceFormat) -> String {
    String::from_utf8(MultiFormatCodec.emit(doc, format).expect("emit")).expect("UTF-8")
}

fn segments(doc: &Document) -> Vec<&Segment> {
    doc.all_segments().map(|(_, _, seg)| seg).collect()
}

fn comments(seg: &Segment) -> Vec<(&str, &str, Option<NoteTarget>)> {
    seg.notes
        .iter()
        .map(|n| {
            (
                n.author.as_deref().unwrap_or(""),
                n.text.as_str(),
                n.applies_to,
            )
        })
        .collect()
}

const SDL: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<xliff xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" xmlns="urn:oasis:names:tc:xliff:document:1.2" version="1.2" sdl:version="1.0">
<doc-info xmlns="http://sdl.com/FileTypes/SdlXliff/1.0"><cmt-defs>
<cmt-def id="c1"><Comments><Comment severity="Medium" user="Ana" date="2026-11-04T10:00:00" version="1.0">Check the style guide.</Comment><Comment severity="Low" user="Ben" date="2026-11-05T09:30:00" version="1.0">Checked, looks right.</Comment></Comments></cmt-def>
<cmt-def id="c2"><Comments><Comment severity="High" user="Ana" date="2026-11-06T08:00:00" version="1.0">Wrong product name.</Comment></Comments></cmt-def>
<cmt-def id="c3"><Comments><Comment severity="Low" user="" date="2026-11-07T08:00:00" version="1.0">Button label.</Comment></Comments></cmt-def>
</cmt-defs></doc-info>
<file original="a.docx" source-language="en-US" target-language="nl-NL" datatype="x-sdlfilterframework2"><body>
<trans-unit id="structure" translate="no"><source><x id="0"/></source></trans-unit>
<trans-unit id="u1">
<source><g id="5">It is small. It fits.</g></source>
<seg-source><g id="5"><mrk mtype="x-sdl-comment" sdl:cid="c1"><mrk mtype="seg" mid="2">It is small.</mrk> <mrk mtype="seg" mid="10">It <g id="6"><g id="7">fits</g></g>.</mrk></mrk></g></seg-source>
<target><g id="5"><mrk mtype="seg" mid="2">Het is klein.</mrk> <mrk mtype="seg" mid="10">Het <mrk mtype="x-sdl-comment" sdl:cid="c2"><g id="6"><g id="7">past</g></g></mrk>.</mrk></g></target>
<sdl:seg-defs><sdl:seg id="2" conf="Draft" origin="tm" origin-system="Main TM" percent="92"><sdl:prev-origin origin="source"/></sdl:seg><sdl:seg id="10" conf="Translated" origin="interactive"/></sdl:seg-defs>
<sdl:cmt id="c3"/>
</trans-unit>
</body></file></xliff>"#;

#[test]
fn trados_comments_are_read_and_written_back() {
    let original = parse(SDL, SourceFormat::SdlXliff);
    let xml = emit(&original, SourceFormat::SdlXliff);
    for doc in [&original, &parse(&xml, SourceFormat::SdlXliff)] {
        let segs = segments(doc);
        assert_eq!(segs.len(), 3);
        let thread = [
            ("Ana", "Check the style guide.", Some(NoteTarget::Source)),
            ("Ben", "Checked, looks right.", Some(NoteTarget::Source)),
        ];
        assert_eq!(comments(segs[0]), []);
        assert_eq!(
            comments(segs[1]),
            [
                thread[0],
                thread[1],
                ("", "Button label.", Some(NoteTarget::Unit))
            ]
        );
        assert_eq!(
            comments(segs[2]),
            [
                thread[0],
                thread[1],
                ("Ana", "Wrong product name.", Some(NoteTarget::Target))
            ]
        );
    }
    assert_eq!(xml.matches("<cmt-def id=").count(), 3, "{xml}");
    for detail in [
        r#"severity="Medium" user="Ana" date="2026-11-04T10:00:00""#,
        r#"severity="Low" user="Ben" date="2026-11-05T09:30:00""#,
        r#"severity="High" user="Ana" date="2026-11-06T08:00:00""#,
    ] {
        assert!(xml.contains(detail), "missing {detail} in {xml}");
    }
}

#[test]
fn trados_text_and_tags_survive_unchanged() {
    let original = parse(SDL, SourceFormat::SdlXliff);
    let xml = emit(&original, SourceFormat::SdlXliff);
    let again = parse(&xml, SourceFormat::SdlXliff);
    let text = |doc: &Document| -> Vec<(RichText, Option<RichText>)> {
        segments(doc)
            .into_iter()
            .map(|s| (s.source.clone(), s.target.clone()))
            .collect()
    };
    assert_eq!(text(&original), text(&again));
    assert_eq!(xml, emit(&again, SourceFormat::SdlXliff));
    let targets: Vec<_> = segments(&original)
        .iter()
        .map(|s| s.target.as_ref().map(RichText::plain_text))
        .collect();
    assert_eq!(
        targets,
        [
            None,
            Some("Het is klein.".to_string()),
            Some("Het past.".to_string())
        ]
    );
    // Trados formatting tags stay `<g>`, and structure stays unsegmented.
    assert!(
        xml.contains(r#">It <g id="6"><g id="7">fits</g></g>.</mrk>"#),
        "{xml}"
    );
    assert_eq!(xml.matches("<seg-source>").count(), 1, "{xml}");
}

#[test]
fn trados_status_follows_edits() {
    let mut doc = parse(SDL, SourceFormat::SdlXliff);
    let untouched = emit(&doc, SourceFormat::SdlXliff);
    assert!(
        untouched
            .contains(r#"id="2" conf="Draft" origin="tm" percent="92" origin-system="Main TM""#),
        "{untouched}"
    );
    // What the server does when a reviewer retranslates and approves the segment.
    let seg = &mut doc.files[0].units[1].segments[0];
    seg.target = Some(RichText::plain("Hij is klein."));
    seg.state = SegmentState::Reviewed;
    seg.approved = true;
    seg.match_origin = Some(MatchOrigin::Human);
    let edited = emit(&doc, SourceFormat::SdlXliff);
    assert!(
        edited.contains(r#"id="2" conf="ApprovedTranslation" origin="interactive""#),
        "{edited}"
    );
    assert!(!edited.contains("Main TM"), "{edited}");
}

const MEMOQ: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:mq="MQXliff"><file original="a.xlsx" source-language="en" target-language="ja" datatype="x-memoq"><body>
<trans-unit id="3" mq:status="PreTranslated" mq:percent="101">
<source xml:space="preserve">Current <bpt id="1" ctype="bold">{}</bpt>source<ept id="2" rid="1">{}</ept></source>
<target xml:space="preserve">Current <bpt id="1" ctype="bold">{}</bpt>target<ept id="2" rid="1">{}</ept></target>
<note>standard note</note>
<mq:minorversions><mq:historical-unit><source>Old source</source><target>Old target</target><mq:comments><mq:comment id="old" creatoruser="Zoe" time="2025-01-01T00:00:00Z" deleted="false" category="0" appliesto="Row" origin="User">old comment</mq:comment></mq:comments></mq:historical-unit></mq:minorversions>
<mq:comments>
<mq:comment id="m1" creatoruser="Ikue" time="2026-05-16T11:07:05Z" deleted="false" category="0" appliesto="Row" origin="SourceFile">first</mq:comment>
<mq:comment id="m2" creatoruser="Jean" time="2026-05-17T12:00:00Z" deleted="false" category="2" appliesto="Target" origin="User">second</mq:comment>
<mq:comment id="m3" creatoruser="Jean" time="2026-05-18T12:00:00Z" deleted="true" category="0" appliesto="Target" origin="User">withdrawn</mq:comment>
</mq:comments>
<mq:insertedmatch matchtype="0" source="TM / Ikue" matchrate="101"><source>Match source</source><target>Match target</target></mq:insertedmatch>
</trans-unit>
</body></file></xliff>"#;

#[test]
fn memoq_comments_and_text_are_read_and_written_back() {
    let original = parse(MEMOQ, SourceFormat::MqXliff);
    let xml = emit(&original, SourceFormat::MqXliff);
    for doc in [&original, &parse(&xml, SourceFormat::MqXliff)] {
        let segs = segments(doc);
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].source.plain_text(), "Current source");
        assert_eq!(
            segs[0].target.as_ref().map(RichText::plain_text).as_deref(),
            Some("Current target")
        );
        assert_eq!(
            comments(segs[0]),
            [
                ("Ikue", "first", Some(NoteTarget::Unit)),
                ("Jean", "second", Some(NoteTarget::Target)),
            ]
        );
    }
    for comment in [
        r#"<mq:comment id="m1" creatoruser="Ikue" time="2026-05-16T11:07:05Z" deleted="false" category="0" appliesto="Row" origin="SourceFile">first<"#,
        r#"<mq:comment id="m2" creatoruser="Jean" time="2026-05-17T12:00:00Z" deleted="false" category="2" appliesto="Target" origin="User">second<"#,
        r#"<bpt id="1" ctype="bold">{}</bpt>source<ept id="2" rid="1">{}</ept></source>"#,
        r#"mq:status="PreTranslated""#,
    ] {
        assert!(xml.contains(comment), "missing {comment} in {xml}");
    }
    let mut edited = original;
    edited.files[0].units[0].segments[0].state = SegmentState::Reviewed;
    assert!(emit(&edited, SourceFormat::MqXliff).contains(r#"mq:status="Reviewer1Confirmed""#));
}

#[test]
fn files_written_by_bifolio_0_3_still_open() {
    let sdl = SDL
        .replace("cmt-def ", "cmt ")
        .replace("</cmt-def>", "</cmt>");
    assert_eq!(
        segments(&parse(&sdl, SourceFormat::SdlXliff))[2]
            .notes
            .len(),
        3
    );

    let memoq = r#"<xliff version="1.2" xmlns:mq="MQXliff"><file original="a" source-language="en" target-language="fr"><body><trans-unit id="1" approved="yes"><source>a</source><target state="signed-off">b</target><mq:comments><mq:comment creator="jean" created="2026-04-01T08:00:00Z" severity="Warning" appliesTo="target">Keep it short</mq:comment></mq:comments></trans-unit></body></file></xliff>"#;
    let doc = parse(memoq, SourceFormat::MqXliff);
    let seg = segments(&doc)[0];
    assert_eq!(
        comments(seg),
        [("jean", "Keep it short", Some(NoteTarget::Target))]
    );
    assert_eq!(seg.metadata["mq:comment_created"], "2026-04-01T08:00:00Z");
    assert_eq!((seg.state, seg.approved), (SegmentState::SignedOff, true));
    assert!(emit(&doc, SourceFormat::MqXliff).contains(r#"time="2026-04-01T08:00:00Z""#));
}

#[test]
fn characters_xml_cannot_hold_are_dropped_on_export() {
    for (input, format) in [
        (SDL, SourceFormat::SdlXliff),
        (MEMOQ, SourceFormat::MqXliff),
    ] {
        let mut doc = parse(input, format);
        for unit in &mut doc.files[0].units {
            unit.segments[0].target = Some(RichText::plain("a\u{1}b\u{b}c & <d>"));
        }
        let again = parse(&emit(&doc, format), format);
        let last = segments(&again).pop().and_then(|s| s.target.clone());
        if format == SourceFormat::MqXliff {
            assert_eq!(last.map(|t| t.plain_text()).as_deref(), Some("abc & <d>"));
        }
    }
}
