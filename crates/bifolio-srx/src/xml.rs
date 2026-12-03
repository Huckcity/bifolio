//! LISA SRX 2.0 XML parser and `srx20.xsd`-compliant serializer.

use std::fmt::Write as _;

use bifolio_core::{BifolioError, LanguageMap, LanguageRule, Result, SrxDocument, SrxRule};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

/// Optional engine execution flags parsed from SRX header extensions (such as
/// `<okpsrx:options .../>`) or configured programmatically.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SrxOptions {
    /// Whether to apply Unicode UAX #29 sentence boundaries as baseline break proposals
    /// underneath explicit SRX rules (mirrors Okapi's `useIcu4jBreakRules`).
    pub use_uax29_baseline: bool,
    /// Trim leading whitespace from emitted `SegmentedSpan::text` (preserved in `leading_ws`).
    pub trim_leading_ws: bool,
    /// Trim trailing whitespace from emitted `SegmentedSpan::text` (preserved in `trailing_ws`).
    pub trim_trailing_ws: bool,
}

impl Default for SrxOptions {
    fn default() -> Self {
        Self {
            use_uax29_baseline: false,
            trim_leading_ws: true,
            trim_trailing_ws: true,
        }
    }
}

/// Parse a LISA SRX 2.0 XML document into `bifolio_core::SrxDocument`.
pub fn parse_srx(xml: &str) -> Result<SrxDocument> {
    parse_srx_with_options(xml).map(|(doc, _)| doc)
}

/// Parse a LISA SRX 2.0 XML document together with any Okapi/extension `<header>` options.
pub fn parse_srx_with_options(xml: &str) -> Result<(SrxDocument, SrxOptions)> {
    let mut reader = Reader::from_str(xml);
    // Preserve exact whitespace inside <beforebreak> and <afterbreak> patterns.
    reader.config_mut().trim_text(false);

    let mut version: Option<String> = None;
    let mut saw_header = false;
    let mut saw_body = false;
    let mut cascade = true;
    let mut segment_subflows = true;
    let mut include_start = false;
    let mut include_end = true;
    let mut include_isolated = false;
    let mut options = SrxOptions::default();

    let mut language_rules: Vec<LanguageRule> = Vec::new();
    let mut language_maps: Vec<LanguageMap> = Vec::new();

    let mut current_lang_rule: Option<LanguageRule> = None;
    let mut current_rule: Option<SrxRule> = None;
    let mut capture_field: Option<CaptureField> = None;
    let mut text_buf = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let name = e.local_name();
                match name.as_ref() {
                    b"srx" => {
                        version = Some(read_required_attr(e, b"version")?);
                    }
                    b"header" => {
                        saw_header = true;
                        segment_subflows = parse_yes_no_attr(e, b"segmentsubflows", Some(true))?;
                        cascade = parse_yes_no_attr(e, b"cascade", Some(true))?;
                    }
                    b"formathandle" => {
                        apply_formathandle(
                            e,
                            &mut include_start,
                            &mut include_end,
                            &mut include_isolated,
                        )?;
                    }
                    b"options" => {
                        apply_okapi_options(e, &mut options)?;
                    }
                    b"body" => {
                        saw_body = true;
                    }
                    b"languagerule" => {
                        let lr_name = read_required_attr(e, b"languagerulename")?;
                        current_lang_rule = Some(LanguageRule {
                            name: lr_name,
                            rules: Vec::new(),
                        });
                    }
                    b"rule" => {
                        if current_lang_rule.is_none() {
                            return Err(BifolioError::Srx(
                                "<rule> found outside <languagerule>".into(),
                            ));
                        }
                        let is_break = parse_yes_no_attr(e, b"break", Some(true))?;
                        current_rule = Some(SrxRule {
                            is_break,
                            before_break: None,
                            after_break: None,
                        });
                    }
                    b"beforebreak" => {
                        if current_rule.is_none() {
                            return Err(BifolioError::Srx(
                                "<beforebreak> found outside <rule>".into(),
                            ));
                        }
                        capture_field = Some(CaptureField::Before);
                        text_buf.clear();
                    }
                    b"afterbreak" => {
                        if current_rule.is_none() {
                            return Err(BifolioError::Srx(
                                "<afterbreak> found outside <rule>".into(),
                            ));
                        }
                        capture_field = Some(CaptureField::After);
                        text_buf.clear();
                    }
                    b"languagemap" => {
                        let lm = parse_languagemap(e)?;
                        language_maps.push(lm);
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let name = e.local_name();
                match name.as_ref() {
                    b"header" => {
                        saw_header = true;
                        segment_subflows = parse_yes_no_attr(e, b"segmentsubflows", Some(true))?;
                        cascade = parse_yes_no_attr(e, b"cascade", Some(true))?;
                    }
                    b"formathandle" => {
                        apply_formathandle(
                            e,
                            &mut include_start,
                            &mut include_end,
                            &mut include_isolated,
                        )?;
                    }
                    b"options" => {
                        apply_okapi_options(e, &mut options)?;
                    }
                    b"beforebreak" => {
                        if let Some(ref mut r) = current_rule {
                            r.before_break = Some(String::new());
                        }
                    }
                    b"afterbreak" => {
                        if let Some(ref mut r) = current_rule {
                            r.after_break = Some(String::new());
                        }
                    }
                    b"rule" => {
                        if let Some(ref mut lr) = current_lang_rule {
                            let is_break = parse_yes_no_attr(e, b"break", Some(true))?;
                            lr.rules.push(SrxRule {
                                is_break,
                                before_break: None,
                                after_break: None,
                            });
                        }
                    }
                    b"languagemap" => {
                        let lm = parse_languagemap(e)?;
                        language_maps.push(lm);
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                if capture_field.is_some() {
                    let unescaped = e
                        .unescape()
                        .map_err(|err| BifolioError::Srx(format!("XML unescape error: {err}")))?;
                    text_buf.push_str(&unescaped);
                }
            }
            Ok(Event::CData(e)) => {
                if capture_field.is_some() {
                    let s = std::str::from_utf8(e.as_ref()).map_err(|err| {
                        BifolioError::Srx(format!("invalid UTF-8 in CDATA: {err}"))
                    })?;
                    text_buf.push_str(s);
                }
            }
            Ok(Event::End(ref e)) => {
                let name = e.local_name();
                match name.as_ref() {
                    b"beforebreak" => {
                        if let Some(ref mut r) = current_rule {
                            r.before_break = Some(std::mem::take(&mut text_buf));
                        }
                        capture_field = None;
                    }
                    b"afterbreak" => {
                        if let Some(ref mut r) = current_rule {
                            r.after_break = Some(std::mem::take(&mut text_buf));
                        }
                        capture_field = None;
                    }
                    b"rule" => {
                        if let (Some(lr), Some(r)) =
                            (current_lang_rule.as_mut(), current_rule.take())
                        {
                            lr.rules.push(r);
                        }
                    }
                    b"languagerule" => {
                        if let Some(lr) = current_lang_rule.take() {
                            language_rules.push(lr);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => {
                return Err(BifolioError::Srx(format!(
                    "SRX XML parse error at byte {}: {err}",
                    reader.error_position()
                )));
            }
            _ => {}
        }
    }

    let version = version.ok_or_else(|| BifolioError::Srx("missing <srx> root element".into()))?;
    if version != "2.0" {
        return Err(BifolioError::Srx(format!(
            "unsupported SRX version '{version}' (expected '2.0')"
        )));
    }
    if !saw_header {
        return Err(BifolioError::Srx("missing <header> element in SRX".into()));
    }
    if !saw_body {
        return Err(BifolioError::Srx("missing <body> element in SRX".into()));
    }

    Ok((
        SrxDocument {
            version,
            cascade,
            segment_subflows,
            include_start_formatting: include_start,
            include_end_formatting: include_end,
            include_isolated_formatting: include_isolated,
            language_rules,
            language_maps,
        },
        options,
    ))
}

/// Serialize a `bifolio_core::SrxDocument` to `srx20.xsd`-compliant LISA SRX 2.0 XML.
pub fn serialize_srx(doc: &SrxDocument) -> String {
    let mut out = String::with_capacity(4096);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let ver = if doc.version.is_empty() {
        "2.0"
    } else {
        doc.version.as_str()
    };
    let _ = writeln!(
        out,
        "<srx version=\"{}\" xmlns=\"http://www.lisa.org/srx20\">",
        escape_xml_attr(ver)
    );
    let _ = writeln!(
        out,
        "  <header segmentsubflows=\"{}\" cascade=\"{}\">",
        yes_no(doc.segment_subflows),
        yes_no(doc.cascade)
    );
    let _ = writeln!(
        out,
        "    <formathandle type=\"start\" include=\"{}\"/>",
        yes_no(doc.include_start_formatting)
    );
    let _ = writeln!(
        out,
        "    <formathandle type=\"end\" include=\"{}\"/>",
        yes_no(doc.include_end_formatting)
    );
    let _ = writeln!(
        out,
        "    <formathandle type=\"isolated\" include=\"{}\"/>",
        yes_no(doc.include_isolated_formatting)
    );
    out.push_str("  </header>\n");
    out.push_str("  <body>\n");
    out.push_str("    <languagerules>\n");
    for lr in &doc.language_rules {
        if lr.rules.is_empty() {
            continue;
        }
        let _ = writeln!(
            out,
            "      <languagerule languagerulename=\"{}\">",
            escape_xml_attr(&lr.name)
        );
        for rule in &lr.rules {
            let _ = writeln!(out, "        <rule break=\"{}\">", yes_no(rule.is_break));
            if let Some(ref before) = rule.before_break {
                if before.is_empty() {
                    out.push_str("          <beforebreak/>\n");
                } else {
                    let _ = writeln!(
                        out,
                        "          <beforebreak>{}</beforebreak>",
                        escape_xml_text(before)
                    );
                }
            }
            if let Some(ref after) = rule.after_break {
                if after.is_empty() {
                    out.push_str("          <afterbreak/>\n");
                } else {
                    let _ = writeln!(
                        out,
                        "          <afterbreak>{}</afterbreak>",
                        escape_xml_text(after)
                    );
                }
            }
            out.push_str("        </rule>\n");
        }
        out.push_str("      </languagerule>\n");
    }
    out.push_str("    </languagerules>\n");
    out.push_str("    <maprules>\n");
    for lm in &doc.language_maps {
        let _ = writeln!(
            out,
            "      <languagemap languagepattern=\"{}\" languagerulename=\"{}\"/>",
            escape_xml_attr(&lm.language_pattern),
            escape_xml_attr(&lm.language_rule_name)
        );
    }
    out.push_str("    </maprules>\n");
    out.push_str("  </body>\n");
    out.push_str("</srx>\n");
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CaptureField {
    Before,
    After,
}

fn yes_no(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}

fn read_opt_attr(e: &BytesStart<'_>, target: &[u8]) -> Result<Option<String>> {
    for attr in e.attributes() {
        let attr = attr.map_err(|err| BifolioError::Srx(format!("XML attribute error: {err}")))?;
        if attr.key.local_name().as_ref() == target {
            let val = attr
                .unescape_value()
                .map_err(|err| BifolioError::Srx(format!("XML attr unescape error: {err}")))?;
            return Ok(Some(val.into_owned()));
        }
    }
    Ok(None)
}

fn read_required_attr(e: &BytesStart<'_>, target: &[u8]) -> Result<String> {
    read_opt_attr(e, target)?.ok_or_else(|| {
        BifolioError::Srx(format!(
            "missing required attribute '{}'",
            String::from_utf8_lossy(target)
        ))
    })
}

fn parse_yes_no_attr(e: &BytesStart<'_>, target: &[u8], default: Option<bool>) -> Result<bool> {
    match read_opt_attr(e, target)? {
        Some(v) if v == "yes" => Ok(true),
        Some(v) if v == "no" => Ok(false),
        Some(other) => Err(BifolioError::Srx(format!(
            "invalid boolean attribute '{}' value '{other}' (expected 'yes' or 'no')",
            String::from_utf8_lossy(target)
        ))),
        None => default.ok_or_else(|| {
            BifolioError::Srx(format!(
                "missing required yes/no attribute '{}'",
                String::from_utf8_lossy(target)
            ))
        }),
    }
}

fn apply_formathandle(
    e: &BytesStart<'_>,
    include_start: &mut bool,
    include_end: &mut bool,
    include_isolated: &mut bool,
) -> Result<()> {
    let kind = read_required_attr(e, b"type")?;
    let include = parse_yes_no_attr(e, b"include", None)?;
    match kind.as_str() {
        "start" => *include_start = include,
        "end" => *include_end = include,
        "isolated" => *include_isolated = include,
        other => {
            return Err(BifolioError::Srx(format!(
                "invalid <formathandle type='{other}'> (expected start|end|isolated)"
            )));
        }
    }
    Ok(())
}

fn apply_okapi_options(e: &BytesStart<'_>, options: &mut SrxOptions) -> Result<()> {
    if let Some(v) = read_opt_attr(e, b"useIcu4jBreakRules")? {
        options.use_uax29_baseline = v == "yes" || v.eq_ignore_ascii_case("true");
    }
    if let Some(v) = read_opt_attr(e, b"trimLeadingWhitespaces")? {
        options.trim_leading_ws = v == "yes" || v.eq_ignore_ascii_case("true");
    }
    if let Some(v) = read_opt_attr(e, b"trimTrailingWhitespaces")? {
        options.trim_trailing_ws = v == "yes" || v.eq_ignore_ascii_case("true");
    }
    Ok(())
}

fn parse_languagemap(e: &BytesStart<'_>) -> Result<LanguageMap> {
    let language_pattern = read_required_attr(e, b"languagepattern")?;
    let language_rule_name = read_required_attr(e, b"languagerulename")?;
    Ok(LanguageMap {
        language_pattern,
        language_rule_name,
    })
}

fn escape_xml_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

fn escape_xml_attr(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}
