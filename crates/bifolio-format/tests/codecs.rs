//! Comprehensive integration & round-trip test suite for `bifolio-format`.

use bifolio_core::{FormatCodec, LocaleId, PluralCategory, SegmentState, SourceFormat};
use bifolio_format::{
    MultiFormatCodec, emit_tbx_glossary, emit_tmx_units, parse_ftl_summary, parse_tbx_glossary,
    parse_tmx_units,
};

#[test]
fn tbx_v3_forbidden_term_after_term_element() {
    // ISO 30042 TBX v3 places `<termNote>` AFTER `<term>` inside `<termSec>`.
    let tbx = r#"<?xml version="1.0" encoding="UTF-8"?>
<tbx style="dca" type="TBX-Basic" xml:lang="en" xmlns="urn:iso:std:iso:30042:ed-2">
  <tbxHeader><fileDesc><titleStmt><title>Product Glossary</title></titleStmt></fileDesc></tbxHeader>
  <text><body>
    <conceptEntry id="c1">
      <descrip type="subjectField">UI</descrip>
      <langSec xml:lang="en">
        <termSec>
          <term>Workspace</term>
          <termNote type="partOfSpeech">noun</termNote>
        </termSec>
      </langSec>
      <langSec xml:lang="de">
        <termSec>
          <term>Arbeitsbereich</term>
          <termNote type="administrativeStatus">preferredTerm-admn-sts</termNote>
        </termSec>
        <termSec>
          <term>Workspatz</term>
          <termNote type="administrativeStatus">notRecommendedTerm-admn-sts</termNote>
        </termSec>
      </langSec>
    </conceptEntry>
  </body></text>
</tbx>
"#;
    let glossary = parse_tbx_glossary(tbx).expect("valid TBX v3");
    assert_eq!(glossary.name, "Product Glossary");
    assert_eq!(glossary.entries.len(), 1);
    let entry = &glossary.entries[0];
    assert_eq!(entry.domain.as_deref(), Some("UI"));
    assert_eq!(entry.terms.len(), 3);

    let de_ok = entry
        .terms
        .iter()
        .find(|t| t.term == "Arbeitsbereich")
        .unwrap();
    assert!(!de_ok.forbidden);

    let de_bad = entry.terms.iter().find(|t| t.term == "Workspatz").unwrap();
    assert!(
        de_bad.forbidden,
        "forbidden termNote after <term> must be detected"
    );

    // Round-trip via emit_tbx_glossary
    let emitted = emit_tbx_glossary(&glossary);
    let reparsed = parse_tbx_glossary(&emitted).expect("reparse emitted TBX");
    let de_bad2 = reparsed.entries[0]
        .terms
        .iter()
        .find(|t| t.term == "Workspatz")
        .unwrap();
    assert!(de_bad2.forbidden);
}

#[test]
fn po_lossless_roundtrip_plurals_context_fuzzy_obsolete() {
    let po = r#"# Translator comment
msgid ""
msgstr ""
"Content-Type: text/plain; charset=UTF-8\n"
"Language: pl\n"
"Plural-Forms: nplurals=3; plural=(n==1 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2);\n"

#. Extracted comment
#: src/main.c:42
#, c-format, fuzzy
msgctxt "menu"
msgid "Open %d file"
msgid_plural "Open %d files"
msgstr[0] "Otwórz %d plik"
msgstr[1] "Otwórz %d pliki"
msgstr[2] "Otwórz %d plików"

msgid "Line one\nLine two\t\"quoted\""
msgstr "Wiersz jeden\nWiersz dwa\t\"cytowany\""

#~ msgid "Obsolete entry"
#~ msgstr "Przestarzały wpis"
"#;
    let codec = MultiFormatCodec;
    let doc = codec
        .parse(po.as_bytes(), SourceFormat::GettextPo)
        .expect("parse PO");
    assert_eq!(doc.target_locale.as_ref().unwrap().canonical(), "pl");
    assert_eq!(doc.files[0].units.len(), 2);

    let u0 = &doc.files[0].units[0];
    assert_eq!(u0.context.as_deref(), Some("menu"));
    assert_eq!(u0.segments.len(), 3);
    assert_eq!(u0.segments[0].state, SegmentState::NeedsReview);
    assert_eq!(
        u0.segments[2].target.as_ref().unwrap().plain_text(),
        "Otwórz %d plików"
    );

    // Round-trip directly
    let out = codec.emit(&doc, SourceFormat::GettextPo).expect("emit PO");
    let out_str = String::from_utf8(out).unwrap();
    assert!(out_str.contains("#, c-format, fuzzy"));
    assert!(out_str.contains("#~ msgid \"Obsolete entry\""));
    assert!(out_str.contains("msgstr[2] \"Otwórz %d plików\""));

    // Extract to XLIFF 2.1 and reconstruct back to PO losslessly
    let xlf = codec
        .emit(&doc, SourceFormat::Xliff21)
        .expect("extract XLIFF2");
    let xlf_doc = codec
        .parse(&xlf, SourceFormat::Xliff21)
        .expect("parse extracted XLIFF2");
    let rec = codec
        .emit(&xlf_doc, SourceFormat::GettextPo)
        .expect("reconstruct PO");
    let rec_str = String::from_utf8(rec).unwrap();
    assert!(rec_str.contains("msgstr[1] \"Otwórz %d pliki\""));
    assert!(rec_str.contains("#~ msgid \"Obsolete entry\""));
}

#[test]
fn android_xml_lossless_roundtrip_string_plurals_array_inline() {
    let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<resources xmlns:xliff="urn:oasis:names:tc:xliff:document:1.2">
    <!-- App title -->
    <string name="app_name" translatable="false">Bifolio</string>
    <string name="greeting">Hello <xliff:g id="user">%1$s</xliff:g>!</string>
    <plurals name="items_count">
        <item quantity="one">%d item</item>
        <item quantity="other">%d items</item>
    </plurals>
    <string-array name="planets">
        <item>Mercury</item>
        <item>Venus</item>
    </string-array>
</resources>
"#;
    let codec = MultiFormatCodec;
    let doc = codec
        .parse(xml.as_bytes(), SourceFormat::AndroidXml)
        .expect("parse Android XML");
    assert_eq!(doc.files[0].units.len(), 4);
    assert!(!doc.files[0].units[0].translate);
    assert_eq!(
        doc.files[0].units[1].segments[0].source.plain_text(),
        "Hello %1$s!"
    );
    assert!(doc.files[0].units[2].plurals.is_some());
    assert_eq!(doc.files[0].units[3].segments.len(), 2);

    let emitted = String::from_utf8(
        codec
            .emit(&doc, SourceFormat::AndroidXml)
            .expect("emit Android XML"),
    )
    .unwrap();
    assert!(emitted.contains("<xliff:g id=\"user\">%1$s</xliff:g>"));
    assert!(emitted.contains("<plurals name=\"items_count\">"));
    assert!(emitted.contains("<string-array name=\"planets\">"));
    assert!(emitted.contains("translatable=\"false\""));
}

#[test]
fn xliff12_sdlxliff_and_xliff21_validation() {
    let codec = MultiFormatCodec;

    // Valid XLIFF 1.2 / SDLXLIFF segmented file
    let sdl = r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:sdl="http://sdl.com/FileTypes/SdlXliff/1.0" version="1.2">
  <file original="guide.docx" source-language="en-US" target-language="de-DE" datatype="plaintext">
    <body>
      <trans-unit id="tu1">
        <source>Save <g id="1">all</g> files.</source>
        <seg-source><mrk mtype="seg" mid="1">Save <g id="1">all</g> files.</mrk></seg-source>
        <target><mrk mtype="seg" mid="1">Alle Dateien <g id="1">speichern</g>.</mrk></target>
        <sdl:seg-defs><sdl:seg id="1" conf="ApprovedTranslation" percent="100"/></sdl:seg-defs>
      </trans-unit>
    </body>
  </file>
</xliff>
"#;
    let doc = codec
        .parse(sdl.as_bytes(), SourceFormat::SdlXliff)
        .expect("parse SDLXLIFF");
    assert_eq!(
        doc.files[0].units[0].segments[0].state,
        SegmentState::Reviewed
    );
    assert_eq!(doc.files[0].units[0].segments[0].match_score, Some(100));

    // Invalid XLIFF 2.1: <target> without trgLang must be rejected
    let bad_xlf2 = r#"<?xml version="1.0"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:2.0" version="2.0" srcLang="en">
  <file id="f1"><unit id="u1"><segment><source>Hi</source><target>Hallo</target></segment></unit></file>
</xliff>"#;
    assert!(
        codec
            .parse(bad_xlf2.as_bytes(), SourceFormat::Xliff21)
            .is_err()
    );

    // Invalid XLIFF 2.1: <cp hex="00A0"/> (valid XML 1.0 char) must be rejected
    let bad_cp = r#"<?xml version="1.0"?>
<xliff xmlns="urn:oasis:names:tc:xliff:document:2.0" version="2.0" srcLang="en">
  <file id="f1"><unit id="u1"><segment><source><cp hex="00A0"/></source></segment></unit></file>
</xliff>"#;
    assert!(
        codec
            .parse(bad_cp.as_bytes(), SourceFormat::Xliff21)
            .is_err()
    );
}

#[test]
fn tmx_14b_inline_tags_and_doctype() {
    let tmx = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE tmx SYSTEM "tmx14.dtd">
<tmx version="1.4">
  <header creationtool="Test" creationtoolversion="1.0" datatype="PlainText" segtype="sentence" adminlang="en" srclang="en" o-tmf="Test"/>
  <body>
    <tu tuid="tu1">
      <prop type="domain">legal</prop>
      <tuv xml:lang="en"><seg>Click <bpt i="1">&lt;b&gt;</bpt>Save<ept i="1">&lt;/b&gt;</ept></seg></tuv>
      <tuv xml:lang="fr"><seg>Cliquez sur <bpt i="1">&lt;b&gt;</bpt>Enregistrer<ept i="1">&lt;/b&gt;</ept></seg></tuv>
    </tu>
  </body>
</tmx>
"#;
    let units = parse_tmx_units(tmx).expect("parse TMX");
    assert_eq!(units.len(), 1);
    assert_eq!(units[0].domain.as_deref(), Some("legal"));
    assert_eq!(units[0].source.plain_text(), "Click Save");
    assert_eq!(units[0].source.tags().len(), 2);

    let emitted = emit_tmx_units(&units, &LocaleId::parse("en").unwrap());
    assert!(emitted.contains("<!DOCTYPE tmx SYSTEM \"tmx14.dtd\">"));
    assert!(emitted.contains("<bpt i=\"1\""));
    assert!(emitted.contains("<ept i=\"1\">"));
}

#[test]
fn apple_strings_xcstrings_json_arb_yaml_properties_and_ftl() {
    let codec = MultiFormatCodec;

    // Apple .strings
    let strings = "/* Greeting */\n\"hello\" = \"Hello\\nWorld\";\n";
    let sdoc = codec
        .parse(strings.as_bytes(), SourceFormat::AppleStrings)
        .unwrap();
    assert_eq!(sdoc.files[0].units[0].notes[0].text, "Greeting");
    let semit = String::from_utf8(codec.emit(&sdoc, SourceFormat::AppleStrings).unwrap()).unwrap();
    assert_eq!(semit, strings);

    // Apple .xcstrings
    let xc = r#"{
      "sourceLanguage": "en",
      "version": "1.0",
      "strings": {
        "files_count": {
          "comment": "File counter",
          "localizations": {
            "en": {
              "variations": {
                "plural": {
                  "one": { "stringUnit": { "state": "translated", "value": "%lld file" } },
                  "other": { "stringUnit": { "state": "translated", "value": "%lld files" } }
                }
              }
            },
            "fr": {
              "stringUnit": { "state": "translated", "value": "%lld fichiers" }
            }
          }
        }
      }
    }"#;
    let xdoc = codec
        .parse(xc.as_bytes(), SourceFormat::AppleXcstrings)
        .unwrap();
    assert_eq!(xdoc.target_locale.as_ref().unwrap().canonical(), "fr");
    assert!(
        xdoc.files[0].units[0]
            .plurals
            .as_ref()
            .unwrap()
            .source_forms
            .contains_key(&PluralCategory::One)
    );
    let xemit =
        String::from_utf8(codec.emit(&xdoc, SourceFormat::AppleXcstrings).unwrap()).unwrap();
    assert!(xemit.contains("\"sourceLanguage\": \"en\""));

    // Flutter ARB
    let arb = r#"{
      "@@locale": "en",
      "welcome": "Welcome {name}",
      "@welcome": { "description": "Welcome banner" }
    }"#;
    let adoc = codec
        .parse(arb.as_bytes(), SourceFormat::FlutterArb)
        .unwrap();
    assert_eq!(adoc.files[0].units[0].notes[0].text, "Welcome banner");
    let aemit = String::from_utf8(codec.emit(&adoc, SourceFormat::FlutterArb).unwrap()).unwrap();
    assert!(aemit.contains("\"@welcome\""));

    // Nested JSON / i18next
    let nested = r#"{"nav": {"home": "Home", "about": "About"}}"#;
    let ndoc = codec
        .parse(nested.as_bytes(), SourceFormat::JsonNested)
        .unwrap();
    let nemit = String::from_utf8(codec.emit(&ndoc, SourceFormat::JsonNested).unwrap()).unwrap();
    let reparsed: serde_json::Value = serde_json::from_str(&nemit).unwrap();
    assert_eq!(reparsed["nav"]["home"], "Home");

    // YAML
    let yaml = "# Header\napp:\n  title: \"Bifolio\"\n";
    let ydoc = codec.parse(yaml.as_bytes(), SourceFormat::Yaml).unwrap();
    assert_eq!(ydoc.files[0].units[0].key.as_deref(), Some("app.title"));
    let yemit = String::from_utf8(codec.emit(&ydoc, SourceFormat::Yaml).unwrap()).unwrap();
    assert_eq!(yemit, yaml);

    // Java .properties
    let props = "# Label\ngreeting = Hello \\\n  \\u0057orld\n";
    let pdoc = codec
        .parse(props.as_bytes(), SourceFormat::JavaProperties)
        .unwrap();
    assert_eq!(
        pdoc.files[0].units[0].segments[0].source.plain_text(),
        "Hello World"
    );

    // Fluent FTL summary
    let ftl = "-brand = Bifolio\nwelcome = Hello, { $user }!\n    .title = Home\n";
    let summary = parse_ftl_summary(ftl);
    assert!(summary.ok);
    assert_eq!(summary.terms.len(), 1);
    assert_eq!(summary.messages[0].variables, vec!["user"]);
    assert_eq!(summary.messages[0].attributes, vec!["title"]);
}

#[test]
fn android_xml_multiple_leading_boms_no_panic_and_roundtrip() {
    let codec = MultiFormatCodec;

    // Exact 7-byte fuzz regression input (ef bb bf ef bb bf 6d) — must return Err, never panic.
    let fuzz_crash = b"\xef\xbb\xbf\xef\xbb\xbfm";
    assert!(codec.parse(fuzz_crash, SourceFormat::AndroidXml).is_err());

    // Valid Android XML preceded by multiple UTF-8 BOMs — lossless round-trip preserved.
    let double_bom_xml = "\u{feff}\u{feff}<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<resources>\n    <string name=\"k\">Hello</string>\n</resources>\n";
    let doc = codec
        .parse(double_bom_xml.as_bytes(), SourceFormat::AndroidXml)
        .expect("double-BOM valid Android XML parses cleanly");
    assert_eq!(doc.files[0].units.len(), 1);
    let emitted = String::from_utf8(codec.emit(&doc, SourceFormat::AndroidXml).unwrap()).unwrap();
    assert_eq!(emitted, double_bom_xml);
}
