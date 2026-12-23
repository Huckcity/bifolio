//! OASIS XLIFF 2.0 / 2.1 parser, strict Core + Module conformance validator, and XSD-valid emitter.

use std::collections::{BTreeMap, HashMap, HashSet};

use bifolio_core::{
    BifolioError, Document, FileUnit, InlineTag, LocaleId, Note, NoteTarget, Result, RichText,
    Segment, SegmentState, Skeleton, SourceFormat, TagKind, TextPart, TranslationUnit,
};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::util::{
    decode_skeleton_b64, encode_skeleton_b64, is_valid_bcp47_strict, is_valid_nmtoken,
    push_xml_escaped_attr, push_xml_escaped_xliff2, sanitize_nmtoken,
};

const XLF_NS: &str = "urn:oasis:names:tc:xliff:document:2.0";
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";
const FS_NS: &str = "urn:oasis:names:tc:xliff:fs:2.0";
const GLS_NS: &str = "urn:oasis:names:tc:xliff:glossary:2.0";
const MDA_NS: &str = "urn:oasis:names:tc:xliff:metadata:2.0";
const MTC_NS: &str = "urn:oasis:names:tc:xliff:matches:2.0";
const CTR_NS: &str = "urn:oasis:names:tc:xliff:changetracking:2.0";
const VAL_NS: &str = "urn:oasis:names:tc:xliff:validation:2.0";
const SLR_NS: &str = "urn:oasis:names:tc:xliff:sizerestriction:2.0";
const RES_NS: &str = "urn:oasis:names:tc:xliff:resourcedata:2.0";
const ITS_NS: &str = "http://www.w3.org/2005/11/its";
const ITSM_NS: &str = "urn:oasis:names:tc:xliff:itsm:2.1";

const MODULE_NAMESPACES: &[&str] = &[
    FS_NS, GLS_NS, MDA_NS, MTC_NS, CTR_NS, VAL_NS, SLR_NS, RES_NS, ITS_NS, ITSM_NS,
];

const FS_VALID_VALUES: &[&str] = &[
    "a",
    "b",
    "bdo",
    "big",
    "blockquote",
    "body",
    "br",
    "button",
    "caption",
    "center",
    "cite",
    "code",
    "col",
    "colgroup",
    "dd",
    "del",
    "div",
    "dl",
    "dt",
    "em",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "hr",
    "html",
    "i",
    "img",
    "label",
    "legend",
    "li",
    "ol",
    "p",
    "pre",
    "q",
    "s",
    "samp",
    "select",
    "small",
    "span",
    "strike",
    "strong",
    "sub",
    "sup",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "title",
    "tr",
    "tt",
    "u",
    "ul",
];

#[derive(Debug, Clone)]
struct XmlAttr {
    local: String,
    ns: String,
    value: String,
}

#[derive(Debug, Clone)]
enum XmlNode {
    Text(String),
    Elem(XmlElem),
}

#[derive(Debug, Clone)]
struct XmlElem {
    local: String,
    ns: String,
    attrs: Vec<XmlAttr>,
    children: Vec<XmlNode>,
}

impl XmlElem {
    fn attr(&self, local: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|a| a.ns.is_empty() && a.local == local)
            .map(|a| a.value.as_str())
    }

    fn attr_ns(&self, ns: &str, local: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|a| a.ns == ns && a.local == local)
            .map(|a| a.value.as_str())
    }

    fn child_elems(&self) -> impl Iterator<Item = &XmlElem> {
        self.children.iter().filter_map(|n| match n {
            XmlNode::Elem(e) => Some(e),
            XmlNode::Text(_) => None,
        })
    }

    fn text_content(&self) -> String {
        let mut out = String::new();
        for c in &self.children {
            match c {
                XmlNode::Text(t) => out.push_str(t),
                XmlNode::Elem(e) => out.push_str(&e.text_content()),
            }
        }
        out
    }

    fn has_any_content(&self) -> bool {
        self.children.iter().any(|c| match c {
            XmlNode::Elem(_) => true,
            XmlNode::Text(t) => !t.is_empty(),
        })
    }

    fn is_xlf(&self, local: &str) -> bool {
        self.ns == XLF_NS && self.local == local
    }
}

fn err(format: SourceFormat, msg: impl Into<String>) -> BifolioError {
    BifolioError::FormatParse {
        format: format!("{format:?}"),
        message: msg.into(),
        line: None,
        column: None,
    }
}

/// Deepest element nesting accepted. Validation and extraction recurse over the tree, so an
/// unbounded depth would let one file overflow the stack and abort the process.
const MAX_ELEMENT_DEPTH: usize = 128;

/// Parse raw XML text into a namespace-resolved `XmlElem` tree.
fn parse_xml_dom(text: &str, format: SourceFormat) -> Result<XmlElem> {
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut reader = Reader::from_str(body);
    reader.config_mut().trim_text(false);
    reader.config_mut().check_end_names = true;

    let mut ns_stack: Vec<HashMap<String, String>> = vec![{
        let mut root_ns = HashMap::new();
        root_ns.insert("xml".to_string(), XML_NS.to_string());
        root_ns
    }];
    let mut elem_stack: Vec<XmlElem> = Vec::new();
    let mut root: Option<XmlElem> = None;

    let build_elem = |e: &BytesStart<'_>,
                      ns_stack: &mut Vec<HashMap<String, String>>|
     -> Result<XmlElem> {
        let mut scope = ns_stack.last().cloned().unwrap_or_default();
        let mut raw_attrs: Vec<(String, String)> = Vec::new();

        for attr_res in e.attributes() {
            let attr = attr_res.map_err(|ae| err(format, format!("XML attribute error: {ae}")))?;
            let qname = String::from_utf8_lossy(attr.key.as_ref()).to_string();
            let val = attr
                .unescape_value()
                .map_err(|ae| err(format, format!("XML attribute value error: {ae}")))?
                .to_string();
            if qname == "xmlns" {
                scope.insert(String::new(), val);
            } else if let Some(pfx) = qname.strip_prefix("xmlns:") {
                scope.insert(pfx.to_string(), val);
            } else {
                raw_attrs.push((qname, val));
            }
        }

        let elem_qname = String::from_utf8_lossy(e.name().as_ref()).to_string();
        let (elem_ns, elem_local) = if let Some((pfx, loc)) = elem_qname.split_once(':') {
            let uri = scope
                .get(pfx)
                .cloned()
                .ok_or_else(|| err(format, format!("unbound namespace prefix '{pfx}'")))?;
            (uri, loc.to_string())
        } else {
            (scope.get("").cloned().unwrap_or_default(), elem_qname)
        };

        let mut attrs = Vec::with_capacity(raw_attrs.len());
        let mut seen_attr_keys: HashSet<(String, String)> = HashSet::new();
        for (qname, value) in raw_attrs {
            let (ans, aloc) = if let Some((pfx, loc)) = qname.split_once(':') {
                let uri = scope
                    .get(pfx)
                    .cloned()
                    .ok_or_else(|| err(format, format!("unbound attribute prefix '{pfx}'")))?;
                (uri, loc.to_string())
            } else {
                (String::new(), qname)
            };
            if !seen_attr_keys.insert((ans.clone(), aloc.clone())) {
                return Err(err(format, format!("duplicate attribute '{aloc}'")));
            }
            attrs.push(XmlAttr {
                local: aloc,
                ns: ans,
                value,
            });
        }

        ns_stack.push(scope);
        Ok(XmlElem {
            local: elem_local,
            ns: elem_ns,
            attrs,
            children: Vec::new(),
        })
    };

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                if elem_stack.len() >= MAX_ELEMENT_DEPTH {
                    return Err(err(
                        format,
                        format!("elements are nested too deeply (limit {MAX_ELEMENT_DEPTH})"),
                    ));
                }
                let elem = build_elem(e, &mut ns_stack)?;
                elem_stack.push(elem);
            }
            Ok(Event::Empty(ref e)) => {
                let elem = build_elem(e, &mut ns_stack)?;
                ns_stack.pop();
                if let Some(parent) = elem_stack.last_mut() {
                    parent.children.push(XmlNode::Elem(elem));
                } else if root.is_none() {
                    root = Some(elem);
                } else {
                    return Err(err(format, "multiple root XML elements"));
                }
            }
            Ok(Event::Text(e)) => {
                let s = e
                    .unescape()
                    .map_err(|te| err(format, format!("XML entity error: {te}")))?
                    .to_string();
                if let Some(parent) = elem_stack.last_mut()
                    && !s.is_empty()
                {
                    if let Some(XmlNode::Text(prev)) = parent.children.last_mut() {
                        prev.push_str(&s);
                    } else {
                        parent.children.push(XmlNode::Text(s));
                    }
                }
            }
            Ok(Event::CData(e)) => {
                let s = String::from_utf8_lossy(e.as_ref()).to_string();
                if let Some(parent) = elem_stack.last_mut()
                    && !s.is_empty()
                {
                    if let Some(XmlNode::Text(prev)) = parent.children.last_mut() {
                        prev.push_str(&s);
                    } else {
                        parent.children.push(XmlNode::Text(s));
                    }
                }
            }
            Ok(Event::End(_)) => {
                ns_stack.pop();
                let finished = elem_stack
                    .pop()
                    .ok_or_else(|| err(format, "unexpected XML closing tag"))?;
                if let Some(parent) = elem_stack.last_mut() {
                    parent.children.push(XmlNode::Elem(finished));
                } else if root.is_none() {
                    root = Some(finished);
                } else {
                    return Err(err(format, "multiple root XML elements"));
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(err(format, format!("XML parse error: {e}"))),
            _ => {}
        }
    }

    if !elem_stack.is_empty() {
        return Err(err(format, "unclosed XML elements"));
    }

    root.ok_or_else(|| err(format, "empty XML document"))
}

/// Parse and strictly validate an OASIS XLIFF 2.0 / 2.1 document.
pub fn parse_xliff2(text: &str, format: SourceFormat) -> Result<Document> {
    let root = parse_xml_dom(text, format)?;
    validate_xliff2_dom(&root, format)?;
    extract_xliff2_document(&root, format)
}

fn validate_yes_no(v: &str, attr: &str, format: SourceFormat) -> Result<()> {
    if matches!(v, "yes" | "no") {
        Ok(())
    } else {
        Err(err(
            format,
            format!("invalid {attr}='{v}' (expected yes|no)"),
        ))
    }
}

fn validate_yes_no_first_no(v: &str, attr: &str, format: SourceFormat) -> Result<()> {
    if matches!(v, "yes" | "no" | "firstNo") {
        Ok(())
    } else {
        Err(err(
            format,
            format!("invalid {attr}='{v}' (expected yes|no|firstNo)"),
        ))
    }
}

fn validate_dir(v: &str, attr: &str, format: SourceFormat) -> Result<()> {
    if matches!(v, "ltr" | "rtl" | "auto") {
        Ok(())
    } else {
        Err(err(
            format,
            format!("invalid {attr}='{v}' (expected ltr|rtl|auto)"),
        ))
    }
}

fn validate_xml_space(v: &str, format: SourceFormat) -> Result<()> {
    if matches!(v, "default" | "preserve") {
        Ok(())
    } else {
        Err(err(
            format,
            format!("invalid xml:space='{v}' (expected default|preserve)"),
        ))
    }
}

fn is_user_defined_value(v: &str) -> bool {
    let Some((prefix, rest)) = v.split_once(':') else {
        return false;
    };
    !prefix.is_empty()
        && !rest.is_empty()
        && !prefix.chars().any(char::is_whitespace)
        && !rest.chars().any(char::is_whitespace)
        && !rest.contains(':')
}

fn validate_inline_type_subtype(
    t: Option<&str>,
    st: Option<&str>,
    format: SourceFormat,
) -> Result<()> {
    if let Some(tv) = t
        && !matches!(tv, "fmt" | "ui" | "quote" | "link" | "image" | "other")
    {
        return Err(err(format, format!("invalid inline code type='{tv}'")));
    }
    if let Some(stv) = st {
        let Some(tv) = t else {
            return Err(err(format, "subType requires type attribute"));
        };
        if !is_user_defined_value(stv) {
            return Err(err(
                format,
                format!("invalid subType='{stv}' (expected prefix:value)"),
            ));
        }
        if let Some(xlf_sub) = stv.strip_prefix("xlf:") {
            let ok = match tv {
                "fmt" => matches!(xlf_sub, "b" | "i" | "u" | "lb" | "pb"),
                "ui" => matches!(xlf_sub, "var"),
                _ => false,
            };
            if !ok {
                return Err(err(
                    format,
                    format!("invalid xlf subType '{stv}' for type='{tv}'"),
                ));
            }
        }
    }
    Ok(())
}

fn validate_fs_attrs(elem: &XmlElem, is_ec: bool, format: SourceFormat) -> Result<()> {
    let mut has_fs = false;
    let mut has_sub_fs = false;
    for a in &elem.attrs {
        if a.ns == FS_NS {
            match a.local.as_str() {
                "fs" => {
                    has_fs = true;
                    if !FS_VALID_VALUES.contains(&a.value.as_str()) {
                        return Err(err(format, format!("invalid fs:fs='{}'", a.value)));
                    }
                }
                "subFs" => {
                    has_sub_fs = true;
                }
                other => {
                    return Err(err(format, format!("unknown fs attribute fs:{other}")));
                }
            }
        }
    }
    if has_sub_fs && !has_fs {
        return Err(err(format, "fs:subFs requires fs:fs"));
    }
    if is_ec && (has_fs || has_sub_fs) && elem.attr("isolated") != Some("yes") {
        return Err(err(
            format,
            "fs:fs / fs:subFs on <ec> requires isolated='yes'",
        ));
    }
    Ok(())
}

/// Check that extension element IDs within a container (`file`, `group`, `unit`) are unique per NS.
fn validate_ext_elem_ids(ext_elems: &[&XmlElem], format: SourceFormat) -> Result<()> {
    fn walk(
        elem: &XmlElem,
        seen: &mut HashMap<String, HashSet<String>>,
        format: SourceFormat,
    ) -> Result<()> {
        // Skip official modules that have their own dedicated ID-uniqueness rules (gls/mda/mtc/ctr)
        if !matches!(elem.ns.as_str(), XLF_NS | GLS_NS | MDA_NS | MTC_NS | CTR_NS) {
            if let Some(id) = elem.attr("id").or_else(|| elem.attr_ns(XML_NS, "id")) {
                let set = seen.entry(elem.ns.clone()).or_default();
                if !set.insert(id.to_string()) {
                    return Err(err(
                        format,
                        format!(
                            "duplicate extension element id '{id}' in namespace '{}'",
                            elem.ns
                        ),
                    ));
                }
            }
            for ch in elem.child_elems() {
                walk(ch, seen, format)?;
            }
        }
        Ok(())
    }
    let mut seen: HashMap<String, HashSet<String>> = HashMap::new();
    for e in ext_elems {
        walk(e, &mut seen, format)?;
    }
    Ok(())
}

/// Validate core + module constraints over the entire XLIFF 2.0/2.1 DOM.
fn validate_xliff2_dom(root: &XmlElem, format: SourceFormat) -> Result<()> {
    if !root.is_xlf("xliff") {
        return Err(err(
            format,
            format!(
                "expected <xliff> in namespace {XLF_NS}, got <{}> in '{}'",
                root.local, root.ns
            ),
        ));
    }

    // Validate root attributes
    let version = root
        .attr("version")
        .ok_or_else(|| err(format, "missing required version attribute on <xliff>"))?;
    if !matches!(version, "2.0" | "2.1") {
        return Err(err(
            format,
            format!("unsupported XLIFF 2.x version '{version}'"),
        ));
    }

    let src_lang = root
        .attr("srcLang")
        .ok_or_else(|| err(format, "missing required srcLang attribute on <xliff>"))?;
    if !is_valid_bcp47_strict(src_lang) {
        return Err(err(format, format!("invalid BCP-47 srcLang '{src_lang}'")));
    }

    let trg_lang = root.attr("trgLang");
    if let Some(tl) = trg_lang
        && !is_valid_bcp47_strict(tl)
    {
        return Err(err(format, format!("invalid BCP-47 trgLang '{tl}'")));
    }

    let mut root_xml_lang: Option<&str> = None;
    let mut root_xml_space = "default";
    for a in &root.attrs {
        if a.ns.is_empty() {
            if !matches!(a.local.as_str(), "version" | "srcLang" | "trgLang") {
                return Err(err(
                    format,
                    format!("invalid attribute '{}' on <xliff>", a.local),
                ));
            }
        } else if a.ns == XML_NS {
            match a.local.as_str() {
                "space" => {
                    validate_xml_space(&a.value, format)?;
                    root_xml_space = &a.value;
                }
                "lang" => {
                    if !is_valid_bcp47_strict(&a.value) {
                        return Err(err(format, format!("invalid xml:lang '{}'", a.value)));
                    }
                    root_xml_lang = Some(&a.value);
                }
                _ => {}
            }
        } else if a.ns == FS_NS {
            return Err(err(format, "fs attributes are not allowed on <xliff>"));
        }
    }

    // Root must contain 1+ <file> and NO other elements
    let mut file_ids: HashSet<String> = HashSet::new();
    let mut file_count = 0usize;
    for child in root.child_elems() {
        if !child.is_xlf("file") {
            return Err(err(
                format,
                format!(
                    "unexpected element <{}> inside <xliff> (only <file> allowed)",
                    child.local
                ),
            ));
        }
        file_count += 1;
        let fid = child
            .attr("id")
            .ok_or_else(|| err(format, "missing required id on <file>"))?;
        if !is_valid_nmtoken(fid) {
            return Err(err(format, format!("invalid NMTOKEN file id '{fid}'")));
        }
        if !file_ids.insert(fid.to_string()) {
            return Err(err(format, format!("duplicate <file> id '{fid}'")));
        }
    }
    if file_count == 0 {
        return Err(err(format, "<xliff> must contain at least one <file>"));
    }

    // Validate each <file>
    for file_el in root.child_elems() {
        validate_file(
            file_el,
            src_lang,
            trg_lang,
            root_xml_lang,
            root_xml_space,
            format,
        )?;
    }

    Ok(())
}

fn validate_file(
    file_el: &XmlElem,
    src_lang: &str,
    trg_lang: Option<&str>,
    inherited_lang: Option<&str>,
    inherited_space: &str,
    format: SourceFormat,
) -> Result<()> {
    let mut cur_lang = inherited_lang;
    let mut cur_space = inherited_space;

    for a in &file_el.attrs {
        if a.ns.is_empty() {
            match a.local.as_str() {
                "id" | "original" => {}
                "canResegment" | "translate" => validate_yes_no(&a.value, &a.local, format)?,
                "srcDir" | "trgDir" => validate_dir(&a.value, &a.local, format)?,
                other => {
                    return Err(err(
                        format,
                        format!("invalid attribute '{other}' on <file>"),
                    ));
                }
            }
        } else if a.ns == XML_NS {
            match a.local.as_str() {
                "space" => {
                    validate_xml_space(&a.value, format)?;
                    cur_space = &a.value;
                }
                "lang" => {
                    if !is_valid_bcp47_strict(&a.value) {
                        return Err(err(format, format!("invalid xml:lang '{}'", a.value)));
                    }
                    cur_lang = Some(&a.value);
                }
                _ => {}
            }
        }
    }
    validate_fs_attrs(file_el, false, format)?;

    // Collect all unit IDs and group IDs across the file for subFlows & uniqueness checks
    let mut all_unit_ids: HashSet<String> = HashSet::new();
    let mut all_group_ids: HashSet<String> = HashSet::new();
    collect_file_unit_and_group_ids(file_el, &mut all_unit_ids, &mut all_group_ids, format)?;

    // Check child ordering: optional <skeleton>, 0+ other-ns, optional <notes>, 1+ <unit>|<group>
    // Stage: 0=start/skeleton, 1=ext, 2=notes, 3=unit/group
    let mut stage = 0u8;
    let mut saw_skeleton = false;
    let mut saw_notes = false;
    let mut unit_or_group_count = 0usize;
    let mut ext_elems: Vec<&XmlElem> = Vec::new();
    let mut file_note_ids: HashSet<String> = HashSet::new();

    for ch in file_el.child_elems() {
        if ch.ns == XLF_NS {
            match ch.local.as_str() {
                "skeleton" => {
                    if stage > 0 || saw_skeleton {
                        return Err(err(format, "misplaced or duplicate <skeleton> in <file>"));
                    }
                    saw_skeleton = true;
                    stage = 1;
                    validate_skeleton(ch, format)?;
                }
                "notes" => {
                    if stage > 2 || saw_notes {
                        return Err(err(format, "misplaced or duplicate <notes> in <file>"));
                    }
                    saw_notes = true;
                    stage = 2;
                    validate_notes(ch, &mut file_note_ids, format)?;
                }
                "unit" | "group" => {
                    stage = 3;
                    unit_or_group_count += 1;
                }
                other => {
                    return Err(err(
                        format,
                        format!("unexpected element <{other}> in <file>"),
                    ));
                }
            }
        } else {
            if stage > 1 {
                return Err(err(
                    format,
                    format!(
                        "extension/module element <{}> misplaced in <file>",
                        ch.local
                    ),
                ));
            }
            stage = 1;
            ext_elems.push(ch);
        }
    }

    if unit_or_group_count == 0 {
        return Err(err(
            format,
            "<file> must contain at least one <unit> or <group>",
        ));
    }

    validate_ext_elem_ids(&ext_elems, format)?;
    for ext in &ext_elems {
        validate_module_element(ext, "file", None, &file_note_ids, format)?;
    }

    // Validate groups & units recursively
    for ch in file_el.child_elems() {
        if ch.is_xlf("group") {
            validate_group(
                ch,
                src_lang,
                trg_lang,
                cur_lang,
                cur_space,
                &all_unit_ids,
                &file_note_ids,
                format,
            )?;
        } else if ch.is_xlf("unit") {
            validate_unit(
                ch,
                src_lang,
                trg_lang,
                cur_lang,
                cur_space,
                &all_unit_ids,
                &file_note_ids,
                format,
            )?;
        }
    }

    Ok(())
}

fn collect_file_unit_and_group_ids(
    container: &XmlElem,
    unit_ids: &mut HashSet<String>,
    group_ids: &mut HashSet<String>,
    format: SourceFormat,
) -> Result<()> {
    for ch in container.child_elems() {
        if ch.is_xlf("group") {
            let gid = ch
                .attr("id")
                .ok_or_else(|| err(format, "missing required id on <group>"))?;
            if !is_valid_nmtoken(gid) {
                return Err(err(format, format!("invalid NMTOKEN group id '{gid}'")));
            }
            if !group_ids.insert(gid.to_string()) {
                return Err(err(format, format!("duplicate <group> id '{gid}'")));
            }
            collect_file_unit_and_group_ids(ch, unit_ids, group_ids, format)?;
        } else if ch.is_xlf("unit") {
            let uid = ch
                .attr("id")
                .ok_or_else(|| err(format, "missing required id on <unit>"))?;
            if !is_valid_nmtoken(uid) {
                return Err(err(format, format!("invalid NMTOKEN unit id '{uid}'")));
            }
            if !unit_ids.insert(uid.to_string()) {
                return Err(err(format, format!("duplicate <unit> id '{uid}'")));
            }
        }
    }
    Ok(())
}

fn validate_skeleton(skel_el: &XmlElem, format: SourceFormat) -> Result<()> {
    for a in &skel_el.attrs {
        if !a.ns.is_empty() || a.local != "href" {
            return Err(err(
                format,
                format!("invalid attribute '{}' on <skeleton>", a.local),
            ));
        }
    }
    let has_href = skel_el.attr("href").is_some();
    let has_content = skel_el.has_any_content();
    if has_href && has_content {
        return Err(err(format, "<skeleton> with href attribute must be empty"));
    }
    if !has_href && !has_content {
        return Err(err(
            format,
            "<skeleton> without href attribute must not be empty",
        ));
    }
    Ok(())
}

fn validate_notes(
    notes_el: &XmlElem,
    out_ids: &mut HashSet<String>,
    format: SourceFormat,
) -> Result<()> {
    if !notes_el.attrs.is_empty() {
        return Err(err(format, "<notes> does not allow attributes"));
    }
    let mut note_count = 0usize;
    for ch in notes_el.child_elems() {
        if !ch.is_xlf("note") {
            return Err(err(
                format,
                format!("unexpected element <{}> inside <notes>", ch.local),
            ));
        }
        note_count += 1;
        for a in &ch.attrs {
            if a.ns.is_empty() {
                match a.local.as_str() {
                    "id" => {
                        if !is_valid_nmtoken(&a.value) {
                            return Err(err(
                                format,
                                format!("invalid NMTOKEN note id '{}'", a.value),
                            ));
                        }
                        if !out_ids.insert(a.value.clone()) {
                            return Err(err(format, format!("duplicate <note> id '{}'", a.value)));
                        }
                    }
                    "appliesTo" => {
                        if !matches!(a.value.as_str(), "source" | "target") {
                            return Err(err(
                                format,
                                format!("invalid appliesTo='{}' on <note>", a.value),
                            ));
                        }
                    }
                    "priority" => {
                        let p = a.value.parse::<u8>().unwrap_or(0);
                        if !(1..=10).contains(&p) {
                            return Err(err(
                                format,
                                format!("invalid priority='{}' on <note>", a.value),
                            ));
                        }
                    }
                    "category" => {}
                    other => {
                        return Err(err(
                            format,
                            format!("invalid attribute '{other}' on <note>"),
                        ));
                    }
                }
            }
        }
        validate_fs_attrs(ch, false, format)?;
    }
    if note_count == 0 {
        return Err(err(format, "<notes> must contain at least one <note>"));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn validate_group(
    group_el: &XmlElem,
    src_lang: &str,
    trg_lang: Option<&str>,
    inherited_lang: Option<&str>,
    inherited_space: &str,
    all_unit_ids: &HashSet<String>,
    parent_note_ids: &HashSet<String>,
    format: SourceFormat,
) -> Result<()> {
    let mut cur_lang = inherited_lang;
    let mut cur_space = inherited_space;

    for a in &group_el.attrs {
        if a.ns.is_empty() {
            match a.local.as_str() {
                "id" | "name" => {}
                "canResegment" | "translate" => validate_yes_no(&a.value, &a.local, format)?,
                "srcDir" | "trgDir" => validate_dir(&a.value, &a.local, format)?,
                "type" => {
                    if !is_user_defined_value(&a.value) {
                        return Err(err(format, format!("invalid <group> type='{}'", a.value)));
                    }
                }
                other => {
                    return Err(err(
                        format,
                        format!("invalid attribute '{other}' on <group>"),
                    ));
                }
            }
        } else if a.ns == XML_NS {
            match a.local.as_str() {
                "space" => {
                    validate_xml_space(&a.value, format)?;
                    cur_space = &a.value;
                }
                "lang" => {
                    if !is_valid_bcp47_strict(&a.value) {
                        return Err(err(format, format!("invalid xml:lang '{}'", a.value)));
                    }
                    cur_lang = Some(&a.value);
                }
                _ => {}
            }
        }
    }
    validate_fs_attrs(group_el, false, format)?;

    let mut stage = 0u8; // 0=ext, 1=notes, 2=unit/group
    let mut saw_notes = false;
    let mut ext_elems: Vec<&XmlElem> = Vec::new();
    let mut group_note_ids: HashSet<String> = HashSet::new();

    for ch in group_el.child_elems() {
        if ch.ns == XLF_NS {
            match ch.local.as_str() {
                "notes" => {
                    if stage > 1 || saw_notes {
                        return Err(err(format, "misplaced or duplicate <notes> in <group>"));
                    }
                    saw_notes = true;
                    stage = 1;
                    validate_notes(ch, &mut group_note_ids, format)?;
                }
                "unit" | "group" => {
                    stage = 2;
                }
                other => {
                    return Err(err(
                        format,
                        format!("unexpected element <{other}> in <group>"),
                    ));
                }
            }
        } else {
            if stage > 0 {
                return Err(err(
                    format,
                    format!(
                        "extension/module element <{}> misplaced in <group>",
                        ch.local
                    ),
                ));
            }
            ext_elems.push(ch);
        }
    }

    validate_ext_elem_ids(&ext_elems, format)?;
    for ext in &ext_elems {
        validate_module_element(ext, "group", None, &group_note_ids, format)?;
    }

    let mut combined_notes = parent_note_ids.clone();
    combined_notes.extend(group_note_ids);

    for ch in group_el.child_elems() {
        if ch.is_xlf("group") {
            validate_group(
                ch,
                src_lang,
                trg_lang,
                cur_lang,
                cur_space,
                all_unit_ids,
                &combined_notes,
                format,
            )?;
        } else if ch.is_xlf("unit") {
            validate_unit(
                ch,
                src_lang,
                trg_lang,
                cur_lang,
                cur_space,
                all_unit_ids,
                &combined_notes,
                format,
            )?;
        }
    }

    Ok(())
}

#[derive(Debug, Clone)]
struct InlineCodeInfo {
    elem: String, // "ph", "pc", "pc_end", "sc", "ec", "mrk", "sm", "em"
    id: Option<String>,
    start_ref: Option<String>,
    isolated: bool,
    can_copy: String,
    can_delete: String,
    can_overlap: String,
    can_reorder: String,
    copy_of: Option<String>,
    dir: Option<String>,
    code_type: Option<String>,
    sub_type: Option<String>,
    translate: Option<String>,
}

#[allow(clippy::too_many_arguments)]
fn validate_unit(
    unit_el: &XmlElem,
    src_lang: &str,
    trg_lang: Option<&str>,
    inherited_lang: Option<&str>,
    inherited_space: &str,
    all_unit_ids: &HashSet<String>,
    _parent_note_ids: &HashSet<String>,
    format: SourceFormat,
) -> Result<()> {
    let mut cur_lang = inherited_lang;
    let mut cur_space = inherited_space;

    for a in &unit_el.attrs {
        if a.ns.is_empty() {
            match a.local.as_str() {
                "id" | "name" => {}
                "canResegment" | "translate" => validate_yes_no(&a.value, &a.local, format)?,
                "srcDir" | "trgDir" => validate_dir(&a.value, &a.local, format)?,
                "type" => {
                    if !is_user_defined_value(&a.value) {
                        return Err(err(format, format!("invalid <unit> type='{}'", a.value)));
                    }
                }
                other => {
                    return Err(err(
                        format,
                        format!("invalid attribute '{other}' on <unit>"),
                    ));
                }
            }
        } else if a.ns == XML_NS {
            match a.local.as_str() {
                "space" => {
                    validate_xml_space(&a.value, format)?;
                    cur_space = &a.value;
                }
                "lang" => {
                    if !is_valid_bcp47_strict(&a.value) {
                        return Err(err(format, format!("invalid xml:lang '{}'", a.value)));
                    }
                    cur_lang = Some(&a.value);
                }
                _ => {}
            }
        }
    }
    validate_fs_attrs(unit_el, false, format)?;

    // Child ordering: 0+ other-ns, optional <notes>, optional <originalData>, 1+ <segment>|<ignorable>
    let mut stage = 0u8; // 0=ext, 1=notes, 2=originalData, 3=segment/ignorable
    let mut saw_notes = false;
    let mut saw_orig_data = false;
    let mut seg_count = 0usize;
    let mut ext_elems: Vec<&XmlElem> = Vec::new();
    let mut unit_note_ids: HashSet<String> = HashSet::new();
    let mut orig_data_ids: HashSet<String> = HashSet::new();
    let mut parts: Vec<&XmlElem> = Vec::new();

    for ch in unit_el.child_elems() {
        if ch.ns == XLF_NS {
            match ch.local.as_str() {
                "notes" => {
                    if stage > 1 || saw_notes {
                        return Err(err(format, "misplaced or duplicate <notes> in <unit>"));
                    }
                    saw_notes = true;
                    stage = 1;
                    validate_notes(ch, &mut unit_note_ids, format)?;
                }
                "originalData" => {
                    if stage > 2 || saw_orig_data {
                        return Err(err(
                            format,
                            "misplaced or duplicate <originalData> in <unit>",
                        ));
                    }
                    saw_orig_data = true;
                    stage = 2;
                    validate_original_data(ch, &mut orig_data_ids, format)?;
                }
                "segment" => {
                    stage = 3;
                    seg_count += 1;
                    parts.push(ch);
                }
                "ignorable" => {
                    stage = 3;
                    parts.push(ch);
                }
                other => {
                    return Err(err(
                        format,
                        format!("unexpected element <{other}> in <unit>"),
                    ));
                }
            }
        } else {
            if stage > 0 {
                return Err(err(
                    format,
                    format!(
                        "extension/module element <{}> misplaced in <unit>",
                        ch.local
                    ),
                ));
            }
            ext_elems.push(ch);
        }
    }

    if seg_count == 0 {
        return Err(err(format, "<unit> must contain at least one <segment>"));
    }

    // Collect segment/ignorable IDs and validate each part's structure, source, target, order
    let mut part_ids: HashSet<String> = HashSet::new();
    let mut used_orders: HashSet<usize> = HashSet::new();
    let total_parts = parts.len();
    let mut has_any_target = false;

    let mut src_inlines: Vec<InlineCodeInfo> = Vec::new();
    let mut trg_inlines: Vec<InlineCodeInfo> = Vec::new();

    for (part_idx, part) in parts.iter().enumerate() {
        let is_seg = part.local == "segment";
        let mut has_state = false;
        let mut has_sub_state = false;

        for a in &part.attrs {
            if !a.ns.is_empty() {
                return Err(err(
                    format,
                    format!(
                        "extension attribute '{}' not allowed on <{}>",
                        a.local, part.local
                    ),
                ));
            }
            match a.local.as_str() {
                "id" => {
                    if !is_valid_nmtoken(&a.value) {
                        return Err(err(
                            format,
                            format!("invalid NMTOKEN id '{}' on <{}>", a.value, part.local),
                        ));
                    }
                    if !part_ids.insert(a.value.clone()) {
                        return Err(err(
                            format,
                            format!("duplicate segment/ignorable id '{}'", a.value),
                        ));
                    }
                }
                "canResegment" if is_seg => validate_yes_no(&a.value, "canResegment", format)?,
                "state" if is_seg => {
                    has_state = true;
                    if !matches!(
                        a.value.as_str(),
                        "initial" | "translated" | "reviewed" | "final"
                    ) {
                        return Err(err(
                            format,
                            format!("invalid state='{}' on <segment>", a.value),
                        ));
                    }
                }
                "subState" if is_seg => {
                    has_sub_state = true;
                    if !is_user_defined_value(&a.value) {
                        return Err(err(
                            format,
                            format!("invalid subState='{}' on <segment>", a.value),
                        ));
                    }
                }
                other => {
                    return Err(err(
                        format,
                        format!("invalid attribute '{other}' on <{}>", part.local),
                    ));
                }
            }
        }
        if has_sub_state && !has_state {
            return Err(err(
                format,
                "subState on <segment> requires state attribute",
            ));
        }

        // Children of <segment>/<ignorable>: exactly 1 <source>, optional 1 <target> (in that order)
        let mut src_el: Option<&XmlElem> = None;
        let mut trg_el: Option<&XmlElem> = None;
        for ch in part.child_elems() {
            if ch.is_xlf("source") {
                if src_el.is_some() || trg_el.is_some() {
                    return Err(err(
                        format,
                        format!("duplicate or misplaced <source> in <{}>", part.local),
                    ));
                }
                src_el = Some(ch);
            } else if ch.is_xlf("target") {
                if trg_el.is_some() || src_el.is_none() {
                    return Err(err(
                        format,
                        format!("duplicate or misplaced <target> in <{}>", part.local),
                    ));
                }
                trg_el = Some(ch);
            } else {
                return Err(err(
                    format,
                    format!("unexpected element <{}> in <{}>", ch.local, part.local),
                ));
            }
        }

        let Some(src) = src_el else {
            return Err(err(
                format,
                format!("<{}> missing required <source>", part.local),
            ));
        };

        let src_space = validate_source_or_target_attrs(
            src,
            false,
            src_lang,
            trg_lang,
            cur_lang,
            cur_space,
            total_parts,
            part_idx,
            &mut used_orders,
            format,
        )?;
        collect_and_validate_inlines(
            src,
            &orig_data_ids,
            all_unit_ids,
            &unit_note_ids,
            &mut src_inlines,
            format,
        )?;

        if let Some(trg) = trg_el {
            has_any_target = true;
            if trg_lang.is_none() {
                return Err(err(
                    format,
                    "<target> present without trgLang attribute on <xliff>",
                ));
            }
            let trg_space = validate_source_or_target_attrs(
                trg,
                true,
                src_lang,
                trg_lang,
                cur_lang,
                cur_space,
                total_parts,
                part_idx,
                &mut used_orders,
                format,
            )?;
            if src_space != trg_space {
                return Err(err(
                    format,
                    format!(
                        "xml:space mismatch between <source> ('{src_space}') and <target> ('{trg_space}')"
                    ),
                ));
            }
            collect_and_validate_inlines(
                trg,
                &orig_data_ids,
                all_unit_ids,
                &unit_note_ids,
                &mut trg_inlines,
                format,
            )?;
        }
    }

    // Validate inline ID uniqueness, pairing, sc/ec agreement, copyOf, canReorder, and correspondence
    let src_id_map = validate_inline_stream(&src_inlines, &part_ids, "source", format)?;
    let trg_id_map = if has_any_target {
        validate_inline_stream(&trg_inlines, &part_ids, "target", format)?
    } else {
        HashMap::new()
    };

    if has_any_target {
        validate_source_target_inline_correspondence(
            &src_inlines,
            &trg_inlines,
            &src_id_map,
            &trg_id_map,
            format,
        )?;
    }

    // Validate extension & module elements in <unit>
    validate_ext_elem_ids(&ext_elems, format)?;
    let mut unit_resolvable_ids: HashSet<String> = part_ids.clone();
    unit_resolvable_ids.extend(src_id_map.keys().cloned());
    unit_resolvable_ids.extend(trg_id_map.keys().cloned());
    for ext in &ext_elems {
        validate_module_element(
            ext,
            "unit",
            Some((unit_el, &unit_resolvable_ids, &orig_data_ids, all_unit_ids)),
            &unit_note_ids,
            format,
        )?;
    }

    Ok(())
}

fn validate_original_data(
    od_el: &XmlElem,
    out_ids: &mut HashSet<String>,
    format: SourceFormat,
) -> Result<()> {
    if !od_el.attrs.is_empty() {
        return Err(err(format, "<originalData> does not allow attributes"));
    }
    let mut count = 0usize;
    for ch in od_el.child_elems() {
        if !ch.is_xlf("data") {
            return Err(err(
                format,
                format!("unexpected element <{}> inside <originalData>", ch.local),
            ));
        }
        count += 1;
        let did = ch
            .attr("id")
            .ok_or_else(|| err(format, "missing required id on <data>"))?;
        if !is_valid_nmtoken(did) {
            return Err(err(format, format!("invalid NMTOKEN data id '{did}'")));
        }
        if !out_ids.insert(did.to_string()) {
            return Err(err(format, format!("duplicate <data> id '{did}'")));
        }
        for a in &ch.attrs {
            if a.ns.is_empty() {
                match a.local.as_str() {
                    "id" => {}
                    "dir" => validate_dir(&a.value, "dir", format)?,
                    other => {
                        return Err(err(
                            format,
                            format!("invalid attribute '{other}' on <data>"),
                        ));
                    }
                }
            } else if a.ns == XML_NS && a.local == "space" {
                if a.value != "preserve" {
                    return Err(err(
                        format,
                        format!("xml:space on <data> must be 'preserve', got '{}'", a.value),
                    ));
                }
            } else {
                return Err(err(
                    format,
                    format!("extension attribute '{}' not allowed on <data>", a.local),
                ));
            }
        }
        for dch in ch.child_elems() {
            if dch.is_xlf("cp") {
                validate_cp(dch, format)?;
            } else {
                return Err(err(
                    format,
                    format!("unexpected element <{}> inside <data>", dch.local),
                ));
            }
        }
    }
    if count == 0 {
        return Err(err(
            format,
            "<originalData> must contain at least one <data>",
        ));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn validate_source_or_target_attrs<'a>(
    el: &'a XmlElem,
    is_target: bool,
    src_lang: &str,
    trg_lang: Option<&str>,
    inherited_lang: Option<&str>,
    inherited_space: &'a str,
    total_parts: usize,
    part_idx: usize,
    used_orders: &mut HashSet<usize>,
    format: SourceFormat,
) -> Result<&'a str> {
    let mut eff_lang = inherited_lang;
    let mut eff_space = inherited_space;
    let mut order_val: Option<usize> = None;

    for a in &el.attrs {
        if a.ns == XML_NS {
            match a.local.as_str() {
                "lang" => {
                    if !is_valid_bcp47_strict(&a.value) {
                        return Err(err(format, format!("invalid xml:lang '{}'", a.value)));
                    }
                    eff_lang = Some(&a.value);
                }
                "space" => {
                    validate_xml_space(&a.value, format)?;
                    eff_space = &a.value;
                }
                other => {
                    return Err(err(
                        format,
                        format!("invalid xml:{other} on <{}>", el.local),
                    ));
                }
            }
        } else if a.ns.is_empty() && is_target && a.local == "order" {
            let ord = a.value.parse::<usize>().unwrap_or(0);
            if ord == 0 || ord > total_parts {
                return Err(err(
                    format,
                    format!(
                        "invalid target order='{}' (expected 1..={total_parts})",
                        a.value
                    ),
                ));
            }
            order_val = Some(ord);
        } else {
            return Err(err(
                format,
                format!("attribute '{}' not allowed on <{}>", a.local, el.local),
            ));
        }
    }

    if is_target {
        let effective_order = order_val.unwrap_or(part_idx + 1);
        if !used_orders.insert(effective_order) {
            return Err(err(
                format,
                format!("duplicate target order value {effective_order}"),
            ));
        }
    }

    if let Some(lang) = eff_lang {
        let expected = if is_target {
            trg_lang.unwrap_or("")
        } else {
            src_lang
        };
        if !lang.eq_ignore_ascii_case(expected) {
            return Err(err(
                format,
                format!(
                    "effective xml:lang '{lang}' on <{}> does not match expected '{expected}'",
                    el.local
                ),
            ));
        }
    }

    Ok(eff_space)
}

fn validate_cp(cp_el: &XmlElem, format: SourceFormat) -> Result<()> {
    if cp_el.has_any_content() {
        return Err(err(format, "<cp> element must be empty"));
    }
    let mut hex_val: Option<&str> = None;
    for a in &cp_el.attrs {
        if a.ns.is_empty() && a.local == "hex" {
            hex_val = Some(&a.value);
        } else {
            return Err(err(
                format,
                format!("invalid attribute '{}' on <cp>", a.local),
            ));
        }
    }
    let hex = hex_val.ok_or_else(|| err(format, "missing required hex attribute on <cp>"))?;
    if hex.len() < 4 || hex.len() % 2 != 0 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(err(format, format!("invalid hex value '{hex}' on <cp>")));
    }
    let cp = u32::from_str_radix(hex, 16)
        .map_err(|_| err(format, format!("invalid hex integer '{hex}' on <cp>")))?;
    if cp > 0x10FFFF || (0xD800..=0xDFFF).contains(&cp) {
        return Err(err(
            format,
            format!("out-of-range Unicode code point '{hex}' on <cp>"),
        ));
    }
    if let Some(ch) = char::from_u32(cp)
        && crate::util::is_valid_xml10_char(ch)
    {
        return Err(err(
            format,
            format!("<cp hex='{hex}'> must only encode characters invalid in XML 1.0"),
        ));
    }
    Ok(())
}

fn validate_fragment_id(
    ref_val: &str,
    unit_note_ids: &HashSet<String>,
    is_comment_ref: bool,
    format: SourceFormat,
) -> Result<()> {
    if !ref_val.starts_with('#') {
        return Ok(()); // External URI (http://..., urn:..., etc.)
    }
    let frag = &ref_val[1..];
    if frag.is_empty() {
        return Err(err(format, "empty fragment identifier '#'"));
    }
    let body = frag.strip_prefix('/').unwrap_or(frag);
    let segments: Vec<&str> = body.split('/').collect();

    const CORE_PREFIXES: &[&str] = &["f", "g", "u", "n", "d", "t"];
    const MOD_PREFIXES: &[&str] = &[
        "gls", "mtc", "mda", "res", "ctr", "slr", "val", "its", "tbx", "fs",
    ];

    // Comment annotation `ref` MUST point to a `<note>` inside a `<unit>`: either `#n=<id>`
    // (in the enclosing `<unit>`) or `#f=<fid>/.../u=<uid>/n=<id>` (never a file/group note
    // like `#f=f1/n=n1` or `#g=g1/n=n1`, and never missing `n=` like `#n1`).
    if is_comment_ref {
        let Some(last) = segments.last() else {
            return Err(err(format, format!("empty comment ref '{ref_val}'")));
        };
        let Some(note_id) = last.strip_prefix("n=") else {
            return Err(err(
                format,
                format!("comment annotation ref='{ref_val}' must target a note via 'n=<id>'"),
            ));
        };
        if !is_valid_nmtoken(note_id) {
            return Err(err(
                format,
                format!("invalid note id '{note_id}' in comment ref '{ref_val}'"),
            ));
        }
        if segments.len() == 1 {
            if !unit_note_ids.contains(note_id) {
                return Err(err(
                    format,
                    format!(
                        "comment annotation ref='{ref_val}' does not resolve to a note in enclosing <unit>"
                    ),
                ));
            }
        } else {
            let parent_seg = segments[segments.len() - 2];
            if !parent_seg.starts_with("u=") {
                return Err(err(
                    format,
                    format!(
                        "comment annotation ref='{ref_val}' must reference a unit note (preceded by u=<id>)"
                    ),
                ));
            }
        }
    }

    let mut seen_prefixes: HashSet<&str> = HashSet::new();
    let mut saw_leaf = false;
    let mut rank: u8 = 0; // f=1, g=2, u=3, leaf=4

    for (idx, seg) in segments.iter().enumerate() {
        if seg.is_empty() {
            return Err(err(
                format,
                format!("empty segment in fragment id '{ref_val}'"),
            ));
        }
        if saw_leaf {
            return Err(err(
                format,
                format!("leaf selector must be final in fragment id '{ref_val}'"),
            ));
        }

        if let Some((pfx, id_val)) = seg.split_once('=') {
            if pfx.is_empty()
                || id_val.is_empty()
                || !is_valid_nmtoken(pfx)
                || !is_valid_nmtoken(id_val)
            {
                return Err(err(
                    format,
                    format!("invalid prefix=id '{seg}' in fragment id '{ref_val}'"),
                ));
            }
            if !seen_prefixes.insert(pfx) {
                return Err(err(
                    format,
                    format!("duplicate prefix '{pfx}' in fragment id '{ref_val}'"),
                ));
            }
            if !CORE_PREFIXES.contains(&pfx) && !MOD_PREFIXES.contains(&pfx) {
                return Err(err(
                    format,
                    format!("unknown fragment prefix '{pfx}' in '{ref_val}'"),
                ));
            }

            let seg_rank = match pfx {
                "f" => 1,
                "g" => 2,
                "u" => 3,
                _ => 4,
            };
            if seg_rank < rank {
                return Err(err(
                    format,
                    format!("misordered prefix '{pfx}' in fragment id '{ref_val}'"),
                ));
            }
            rank = seg_rank;
            if seg_rank == 4 {
                saw_leaf = true;
            }
            if is_comment_ref
                && pfx == "n"
                && segments.len() == 1
                && !unit_note_ids.contains(id_val)
            {
                return Err(err(
                    format,
                    format!("comment ref '{ref_val}' points to unknown note '{id_val}'"),
                ));
            }
        } else {
            // Bare leaf ID (no `=`): only valid as a single leaf (`#id`), never after `/` unless
            // preceded by container prefix (e.g. `#f=f1/u=u1/s1`)
            if !is_valid_nmtoken(seg) {
                return Err(err(
                    format,
                    format!("invalid NMTOKEN '{seg}' in fragment id '{ref_val}'"),
                ));
            }
            if idx + 1 < segments.len() {
                return Err(err(
                    format,
                    format!("bare leaf '{seg}' cannot precede more segments in '{ref_val}'"),
                ));
            }
            saw_leaf = true;
        }
    }

    Ok(())
}

fn collect_and_validate_inlines(
    container: &XmlElem,
    orig_data_ids: &HashSet<String>,
    all_unit_ids: &HashSet<String>,
    unit_note_ids: &HashSet<String>,
    out: &mut Vec<InlineCodeInfo>,
    format: SourceFormat,
) -> Result<()> {
    for ch in container.child_elems() {
        if ch.ns != XLF_NS {
            return Err(err(
                format,
                format!(
                    "extension element <{}> not allowed in inline content",
                    ch.local
                ),
            ));
        }
        match ch.local.as_str() {
            "cp" => validate_cp(ch, format)?,
            "ph" | "pc" | "sc" | "ec" => {
                let info = validate_inline_code_elem(ch, orig_data_ids, all_unit_ids, format)?;
                let pc_end_info = if ch.local == "pc" {
                    let end_reorder = if info.can_reorder == "firstNo" {
                        "no".to_string()
                    } else {
                        info.can_reorder.clone()
                    };
                    Some(InlineCodeInfo {
                        elem: "pc_end".to_string(),
                        id: None,
                        start_ref: info.id.clone(),
                        isolated: false,
                        can_copy: info.can_copy.clone(),
                        can_delete: info.can_delete.clone(),
                        can_overlap: info.can_overlap.clone(),
                        can_reorder: end_reorder,
                        copy_of: info.copy_of.clone(),
                        dir: None,
                        code_type: None,
                        sub_type: None,
                        translate: None,
                    })
                } else {
                    None
                };
                out.push(info);
                if ch.local == "pc" {
                    collect_and_validate_inlines(
                        ch,
                        orig_data_ids,
                        all_unit_ids,
                        unit_note_ids,
                        out,
                        format,
                    )?;
                    if let Some(end_info) = pc_end_info {
                        out.push(end_info);
                    }
                } else if ch.has_any_content() {
                    return Err(err(format, format!("<{}> element must be empty", ch.local)));
                }
            }
            "mrk" | "sm" | "em" => {
                let info = validate_inline_marker_elem(ch, unit_note_ids, format)?;
                out.push(info);
                if ch.local == "mrk" {
                    collect_and_validate_inlines(
                        ch,
                        orig_data_ids,
                        all_unit_ids,
                        unit_note_ids,
                        out,
                        format,
                    )?;
                } else if ch.has_any_content() {
                    return Err(err(format, format!("<{}> element must be empty", ch.local)));
                }
            }
            other => {
                return Err(err(
                    format,
                    format!("unexpected element <{other}> in inline content"),
                ));
            }
        }
    }
    Ok(())
}

fn validate_inline_code_elem(
    el: &XmlElem,
    orig_data_ids: &HashSet<String>,
    all_unit_ids: &HashSet<String>,
    format: SourceFormat,
) -> Result<InlineCodeInfo> {
    let tag = el.local.as_str();
    let is_ec = tag == "ec";
    let is_pc = tag == "pc";
    let is_sc = tag == "sc";
    let is_ph = tag == "ph";

    for a in &el.attrs {
        if !a.ns.is_empty() && !MODULE_NAMESPACES.contains(&a.ns.as_str()) {
            return Err(err(
                format,
                format!(
                    "custom extension attribute '{}' (ns '{}') not allowed on <{tag}>",
                    a.local, a.ns
                ),
            ));
        }
        if a.ns.is_empty() {
            let allowed = match tag {
                "ph" => matches!(
                    a.local.as_str(),
                    "id" | "canCopy"
                        | "canDelete"
                        | "canReorder"
                        | "copyOf"
                        | "disp"
                        | "equiv"
                        | "dataRef"
                        | "subFlows"
                        | "subType"
                        | "type"
                ),
                "pc" => matches!(
                    a.local.as_str(),
                    "id" | "canCopy"
                        | "canDelete"
                        | "canOverlap"
                        | "canReorder"
                        | "copyOf"
                        | "dispEnd"
                        | "dispStart"
                        | "equivEnd"
                        | "equivStart"
                        | "dataRefEnd"
                        | "dataRefStart"
                        | "subFlowsEnd"
                        | "subFlowsStart"
                        | "subType"
                        | "type"
                        | "dir"
                ),
                "sc" => matches!(
                    a.local.as_str(),
                    "id" | "canCopy"
                        | "canDelete"
                        | "canOverlap"
                        | "canReorder"
                        | "copyOf"
                        | "dataRef"
                        | "dir"
                        | "disp"
                        | "equiv"
                        | "isolated"
                        | "subFlows"
                        | "subType"
                        | "type"
                ),
                "ec" => matches!(
                    a.local.as_str(),
                    "id" | "canCopy"
                        | "canDelete"
                        | "canOverlap"
                        | "canReorder"
                        | "copyOf"
                        | "dataRef"
                        | "dir"
                        | "disp"
                        | "equiv"
                        | "isolated"
                        | "startRef"
                        | "subFlows"
                        | "subType"
                        | "type"
                ),
                _ => false,
            };
            if !allowed {
                return Err(err(
                    format,
                    format!("invalid attribute '{}' on <{tag}>", a.local),
                ));
            }
        }
    }

    validate_fs_attrs(el, is_ec, format)?;

    let id = el.attr("id").map(str::to_string);
    if let Some(ref iv) = id
        && !is_valid_nmtoken(iv)
    {
        return Err(err(format, format!("invalid NMTOKEN id '{iv}' on <{tag}>")));
    }
    let start_ref = el.attr("startRef").map(str::to_string);
    if let Some(ref sr) = start_ref
        && !is_valid_nmtoken(sr)
    {
        return Err(err(
            format,
            format!("invalid NMTOKEN startRef '{sr}' on <ec>"),
        ));
    }

    let isolated = if let Some(iso) = el.attr("isolated") {
        validate_yes_no(iso, "isolated", format)?;
        iso == "yes"
    } else {
        false
    };

    if !is_ec && id.is_none() {
        return Err(err(format, format!("missing required id on <{tag}>")));
    }
    if is_ec {
        if isolated {
            if id.is_none() {
                return Err(err(format, "isolated <ec> requires id attribute"));
            }
            if start_ref.is_some() {
                return Err(err(
                    format,
                    "isolated <ec> must not have startRef attribute",
                ));
            }
        } else {
            if id.is_some() {
                return Err(err(format, "non-isolated <ec> must not have id attribute"));
            }
            if start_ref.is_none() {
                return Err(err(format, "non-isolated <ec> requires startRef attribute"));
            }
        }
    }

    let can_copy = el.attr("canCopy").unwrap_or("yes").to_string();
    validate_yes_no(&can_copy, "canCopy", format)?;
    let can_delete = el.attr("canDelete").unwrap_or("yes").to_string();
    validate_yes_no(&can_delete, "canDelete", format)?;
    let default_overlap = if is_pc { "no" } else { "yes" };
    let can_overlap = el.attr("canOverlap").unwrap_or(default_overlap).to_string();
    validate_yes_no(&can_overlap, "canOverlap", format)?;
    let can_reorder = el.attr("canReorder").unwrap_or("yes").to_string();
    validate_yes_no_first_no(&can_reorder, "canReorder", format)?;

    // XLIFF 2.0 Section 4.7.3.1.2: when canReorder is "no" or "firstNo", canCopy and canDelete
    // MUST both be "no"!
    if can_reorder != "yes" && (can_copy != "no" || can_delete != "no") {
        return Err(err(
            format,
            format!(
                "<{tag}> with canReorder='{can_reorder}' must have canCopy='no' and canDelete='no'"
            ),
        ));
    }

    let dir = el.attr("dir").map(str::to_string);
    if let Some(ref d) = dir {
        validate_dir(d, "dir", format)?;
    }

    let code_type = el.attr("type").map(str::to_string);
    let sub_type = el.attr("subType").map(str::to_string);
    validate_inline_type_subtype(code_type.as_deref(), sub_type.as_deref(), format)?;

    // OASIS XLIFF 2.0/2.1 Section 4.2.2.4: `dir`, `type`, `subType` on `<ec>` are ONLY allowed
    // when `isolated="yes"`.
    if is_ec && !isolated && (dir.is_some() || code_type.is_some() || sub_type.is_some()) {
        return Err(err(
            format,
            "non-isolated <ec> must not specify dir, type, or subType attributes",
        ));
    }

    let copy_of = el.attr("copyOf").map(str::to_string);
    if let Some(ref co) = copy_of
        && !is_valid_nmtoken(co)
    {
        return Err(err(format, format!("invalid NMTOKEN copyOf '{co}'")));
    }

    let data_ref = el.attr("dataRef").map(str::to_string);
    let data_ref_start = el.attr("dataRefStart").map(str::to_string);
    let data_ref_end = el.attr("dataRefEnd").map(str::to_string);

    if copy_of.is_some()
        && (data_ref.is_some() || data_ref_start.is_some() || data_ref_end.is_some())
    {
        return Err(err(
            format,
            format!("<{tag}> with copyOf must not also have dataRef/dataRefStart/dataRefEnd"),
        ));
    }

    for (aname, aval) in [
        ("dataRef", &data_ref),
        ("dataRefStart", &data_ref_start),
        ("dataRefEnd", &data_ref_end),
    ] {
        if let Some(dv) = aval {
            if !is_valid_nmtoken(dv) {
                return Err(err(format, format!("invalid NMTOKEN {aname}='{dv}'")));
            }
            if !orig_data_ids.contains(dv) {
                return Err(err(
                    format,
                    format!("{aname}='{dv}' does not match any <data> in <originalData>"),
                ));
            }
        }
    }

    // Validate subFlows / subFlowsStart / subFlowsEnd
    for attr_name in ["subFlows", "subFlowsStart", "subFlowsEnd"] {
        if let Some(sf) = el.attr(attr_name) {
            let tokens: Vec<&str> = sf.split_whitespace().collect();
            if tokens.is_empty() {
                return Err(err(format, format!("empty {attr_name} attribute")));
            }
            for tok in tokens {
                if !is_valid_nmtoken(tok) {
                    return Err(err(
                        format,
                        format!("invalid NMTOKEN '{tok}' in {attr_name}"),
                    ));
                }
                if !all_unit_ids.contains(tok) {
                    return Err(err(
                        format,
                        format!("{attr_name} references unknown unit '{tok}'"),
                    ));
                }
            }
        }
    }

    let _ = (is_sc, is_ph);
    Ok(InlineCodeInfo {
        elem: tag.to_string(),
        id,
        start_ref,
        isolated,
        can_copy,
        can_delete,
        can_overlap,
        can_reorder,
        copy_of,
        dir,
        code_type,
        sub_type,
        translate: None,
    })
}

fn validate_inline_marker_elem(
    el: &XmlElem,
    unit_note_ids: &HashSet<String>,
    format: SourceFormat,
) -> Result<InlineCodeInfo> {
    let tag = el.local.as_str();
    let is_em = tag == "em";

    for a in &el.attrs {
        if a.ns.is_empty() {
            let allowed = if is_em {
                a.local == "startRef"
            } else {
                matches!(
                    a.local.as_str(),
                    "id" | "translate" | "type" | "ref" | "value"
                )
            };
            if !allowed {
                return Err(err(
                    format,
                    format!("invalid attribute '{}' on <{tag}>", a.local),
                ));
            }
        } else if is_em {
            return Err(err(
                format,
                format!("extension attribute '{}' not allowed on <em>", a.local),
            ));
        }
    }
    validate_fs_attrs(el, false, format)?;

    let id = el.attr("id").map(str::to_string);
    let start_ref = el.attr("startRef").map(str::to_string);

    if is_em {
        let Some(ref sr) = start_ref else {
            return Err(err(format, "<em> requires startRef attribute"));
        };
        if !is_valid_nmtoken(sr) {
            return Err(err(
                format,
                format!("invalid NMTOKEN startRef '{sr}' on <em>"),
            ));
        }
    } else {
        let Some(ref iv) = id else {
            return Err(err(format, format!("<{tag}> requires id attribute")));
        };
        if !is_valid_nmtoken(iv) {
            return Err(err(format, format!("invalid NMTOKEN id '{iv}' on <{tag}>")));
        }
        if let Some(tr) = el.attr("translate") {
            validate_yes_no(tr, "translate", format)?;
        }
        let mtype = el.attr("type").unwrap_or("generic");
        if !matches!(mtype, "generic" | "comment" | "term") && !is_user_defined_value(mtype) {
            return Err(err(format, format!("invalid type='{mtype}' on <{tag}>")));
        }
        let has_ref = el.attr("ref").is_some();
        let has_val = el.attr("value").is_some();
        if mtype == "comment" {
            if has_ref && has_val {
                return Err(err(
                    format,
                    format!("<{tag} type='comment'> cannot have both ref and value"),
                ));
            }
            if !has_ref && !has_val {
                return Err(err(
                    format,
                    format!("<{tag} type='comment'> must have either ref or value"),
                ));
            }
        }
        if let Some(r) = el.attr("ref") {
            validate_fragment_id(r, unit_note_ids, mtype == "comment", format)?;
        }
    }

    Ok(InlineCodeInfo {
        elem: tag.to_string(),
        id,
        start_ref,
        isolated: false,
        can_copy: "yes".to_string(),
        can_delete: "yes".to_string(),
        can_overlap: "yes".to_string(),
        can_reorder: "yes".to_string(),
        copy_of: None,
        dir: None,
        code_type: el.attr("type").map(str::to_string),
        sub_type: None,
        translate: el.attr("translate").map(str::to_string),
    })
}

/// Validate inline code stream (either all `<source>` or all `<target>` in a `<unit>`).
fn validate_inline_stream<'a>(
    items: &'a [InlineCodeInfo],
    part_ids: &HashSet<String>,
    side: &str,
    format: SourceFormat,
) -> Result<HashMap<String, &'a InlineCodeInfo>> {
    let mut id_map: HashMap<String, &InlineCodeInfo> = HashMap::new();
    let mut open_sc: HashMap<&str, &InlineCodeInfo> = HashMap::new();
    let mut matched_sc: HashSet<&str> = HashSet::new();
    let mut open_sm: HashSet<&str> = HashSet::new();
    let mut matched_sm: HashSet<&str> = HashSet::new();

    // Track canReorder sequence state: cannot see `no` without a preceding `firstNo`!
    let mut in_fixed_seq = false;

    for item in items {
        // ID uniqueness within side & disjoint from segment/ignorable IDs
        if let Some(ref iv) = item.id {
            if part_ids.contains(iv) {
                return Err(err(
                    format,
                    format!("inline id '{iv}' collides with segment/ignorable id in {side}"),
                ));
            }
            if id_map.insert(iv.clone(), item).is_some() {
                return Err(err(format, format!("duplicate inline id '{iv}' in {side}")));
            }
        }

        // canReorder sequence validity (only applies to codes ph/pc/pc_end/sc/ec)
        if matches!(item.elem.as_str(), "ph" | "pc" | "pc_end" | "sc" | "ec") {
            match item.can_reorder.as_str() {
                "firstNo" => {
                    in_fixed_seq = true;
                }
                "no" => {
                    if !in_fixed_seq {
                        return Err(err(
                            format,
                            format!(
                                "<{}> has canReorder='no' without a preceding canReorder='firstNo' in {side}",
                                item.elem
                            ),
                        ));
                    }
                }
                _ => {
                    in_fixed_seq = false;
                }
            }
        }

        match item.elem.as_str() {
            "sc" => {
                if !item.isolated
                    && let Some(ref iv) = item.id
                {
                    open_sc.insert(iv.as_str(), item);
                }
            }
            "ec" => {
                if !item.isolated {
                    let sr = item
                        .start_ref
                        .as_deref()
                        .ok_or_else(|| err(format, "non-isolated <ec> missing startRef"))?;
                    let Some(sc) = open_sc.get(sr).copied() else {
                        return Err(err(
                            format,
                            format!(
                                "<ec startRef='{sr}'> has no preceding non-isolated <sc id='{sr}'> in {side}"
                            ),
                        ));
                    };
                    if !matched_sc.insert(sr) {
                        return Err(err(
                            format,
                            format!("duplicate <ec startRef='{sr}'> in {side}"),
                        ));
                    }
                    // sc and ec attribute agreement checks
                    if sc.can_copy != item.can_copy {
                        return Err(err(format, "canCopy mismatch between <sc> and <ec>"));
                    }
                    if sc.can_delete != item.can_delete {
                        return Err(err(format, "canDelete mismatch between <sc> and <ec>"));
                    }
                    if sc.can_overlap != item.can_overlap {
                        return Err(err(format, "canOverlap mismatch between <sc> and <ec>"));
                    }
                    let reorder_ok = matches!(
                        (sc.can_reorder.as_str(), item.can_reorder.as_str()),
                        ("yes", "yes") | ("no", "no") | ("firstNo", "no")
                    );
                    if !reorder_ok {
                        return Err(err(
                            format,
                            format!(
                                "canReorder mismatch between <sc canReorder='{}'> and <ec canReorder='{}'>",
                                sc.can_reorder, item.can_reorder
                            ),
                        ));
                    }
                    if sc.copy_of != item.copy_of {
                        return Err(err(format, "copyOf mismatch between <sc> and <ec>"));
                    }
                    if sc.dir != item.dir {
                        return Err(err(format, "dir mismatch between <sc> and <ec>"));
                    }
                    if sc.code_type != item.code_type {
                        return Err(err(format, "type mismatch between <sc> and <ec>"));
                    }
                    if sc.sub_type != item.sub_type {
                        return Err(err(format, "subType mismatch between <sc> and <ec>"));
                    }
                }
            }
            "sm" => {
                if let Some(ref iv) = item.id {
                    open_sm.insert(iv.as_str());
                }
            }
            "em" => {
                let sr = item
                    .start_ref
                    .as_deref()
                    .ok_or_else(|| err(format, "<em> missing startRef"))?;
                if !open_sm.contains(sr) {
                    return Err(err(
                        format,
                        format!("<em startRef='{sr}'> has no preceding <sm id='{sr}'> in {side}"),
                    ));
                }
                if !matched_sm.insert(sr) {
                    return Err(err(
                        format,
                        format!("duplicate <em startRef='{sr}'> in {side}"),
                    ));
                }
            }
            _ => {}
        }
    }

    // Check for unmatched non-isolated <sc> or <sm>
    for sc_id in open_sc.keys() {
        if !matched_sc.contains(sc_id) {
            return Err(err(
                format,
                format!("non-isolated <sc id='{sc_id}'> has no matching <ec> in {side}"),
            ));
        }
    }
    for sm_id in &open_sm {
        if !matched_sm.contains(sm_id) {
            return Err(err(
                format,
                format!("<sm id='{sm_id}'> has no matching <em> in {side}"),
            ));
        }
    }

    // Validate copyOf references within this stream (note: target copyOf may reference source ID;
    // that's also checked in source-target correspondence when side=="target")
    if side == "source" {
        for item in items {
            if let Some(ref co) = item.copy_of {
                let Some(orig) = id_map.get(co) else {
                    return Err(err(
                        format,
                        format!("copyOf='{co}' does not reference any code in unit"),
                    ));
                };
                if orig.can_copy == "no" {
                    return Err(err(
                        format,
                        format!("copyOf='{co}' references code with canCopy='no'"),
                    ));
                }
            }
        }
    }

    Ok(id_map)
}

fn code_family(elem: &str, isolated: bool) -> &'static str {
    match elem {
        "ph" => "ph",
        "pc" => "span",
        "sc" => {
            if isolated {
                "sc_iso"
            } else {
                "span"
            }
        }
        "ec" => {
            if isolated {
                "ec_iso"
            } else {
                "span_end"
            }
        }
        "mrk" | "sm" => "marker",
        "em" => "marker_end",
        _ => "other",
    }
}

fn validate_source_target_inline_correspondence(
    src_inlines: &[InlineCodeInfo],
    trg_inlines: &[InlineCodeInfo],
    src_id_map: &HashMap<String, &InlineCodeInfo>,
    trg_id_map: &HashMap<String, &InlineCodeInfo>,
    format: SourceFormat,
) -> Result<()> {
    // 1. Validate copyOf in target (must reference existing code in source or target with canCopy!="no")
    for t in trg_inlines {
        if let Some(ref co) = t.copy_of {
            let orig = src_id_map.get(co).or_else(|| trg_id_map.get(co)).copied();
            let Some(orig_code) = orig else {
                return Err(err(
                    format,
                    format!("target copyOf='{co}' does not reference any code in unit"),
                ));
            };
            if orig_code.can_copy == "no" {
                return Err(err(
                    format,
                    format!("target copyOf='{co}' references code with canCopy='no'"),
                ));
            }
        }
    }

    // 2. Corresponding IDs between source and target must match tag kind / attributes
    for (id, t_info) in trg_id_map {
        if let Some(s_info) = src_id_map.get(id) {
            let sf = code_family(&s_info.elem, s_info.isolated);
            let tf = code_family(&t_info.elem, t_info.isolated);
            if sf != tf {
                return Err(err(
                    format,
                    format!(
                        "target <{}> id='{id}' does not correspond to source <{}>",
                        t_info.elem, s_info.elem
                    ),
                ));
            }
            if sf == "marker" && s_info.translate != t_info.translate {
                return Err(err(
                    format,
                    format!("target marker id='{id}' changed translate attribute vs source"),
                ));
            }
            if sf != "marker" && s_info.can_reorder != t_info.can_reorder {
                return Err(err(
                    format,
                    format!("target inline id='{id}' changed canReorder vs source"),
                ));
            }
        }
    }

    // 3. Non-removable source codes (canDelete="no") must exist in target
    for s in src_inlines {
        if matches!(s.elem.as_str(), "ph" | "pc" | "sc" | "ec")
            && s.can_delete == "no"
            && let Some(ref sid) = s.id
            && !trg_id_map.contains_key(sid)
        {
            return Err(err(
                format,
                format!("non-removable source code id='{sid}' (canDelete='no') missing in target"),
            ));
        }
    }

    // 4. Non-reorderable sequences (firstNo + following no) must maintain exact relative order in target
    let extract_sequences = |stream: &[InlineCodeInfo]| -> Vec<Vec<String>> {
        let mut seqs: Vec<Vec<String>> = Vec::new();
        let mut cur: Vec<String> = Vec::new();
        for item in stream {
            if !matches!(item.elem.as_str(), "ph" | "pc" | "pc_end" | "sc" | "ec") {
                continue;
            }
            let key = item
                .id
                .clone()
                .or_else(|| item.start_ref.as_ref().map(|r| format!("end:{r}")))
                .unwrap_or_default();
            match item.can_reorder.as_str() {
                "firstNo" => {
                    if !cur.is_empty() {
                        seqs.push(std::mem::take(&mut cur));
                    }
                    cur.push(key);
                }
                "no" => {
                    cur.push(key);
                }
                _ => {
                    if !cur.is_empty() {
                        seqs.push(std::mem::take(&mut cur));
                    }
                }
            }
        }
        if !cur.is_empty() {
            seqs.push(cur);
        }
        seqs
    };

    let src_seqs = extract_sequences(src_inlines);
    let trg_seqs = extract_sequences(trg_inlines);
    for seq in &src_seqs {
        if !trg_seqs.contains(seq) {
            return Err(err(
                format,
                format!("non-reorderable code sequence {seq:?} violated in target"),
            ));
        }
    }

    Ok(())
}

type UnitModuleCtx<'a> = (
    &'a XmlElem,
    &'a HashSet<String>,
    &'a HashSet<String>,
    &'a HashSet<String>,
);

/// Validate XLIFF 2.1 official modules: `val`, `gls`, `mda`, `mtc`, `ctr`.
fn validate_module_element(
    ext: &XmlElem,
    parent_kind: &str,
    unit_ctx: Option<UnitModuleCtx<'_>>,
    note_ids: &HashSet<String>,
    format: SourceFormat,
) -> Result<()> {
    match ext.ns.as_str() {
        VAL_NS => validate_val_module(ext, parent_kind, format),
        GLS_NS => validate_gls_module(ext, unit_ctx, format),
        MDA_NS => validate_mda_module(ext, format),
        MTC_NS => validate_mtc_module(ext, unit_ctx, format),
        CTR_NS => validate_ctr_module(ext, unit_ctx, note_ids, format),
        _ => Ok(()),
    }
}

fn validate_val_module(ext: &XmlElem, parent_kind: &str, format: SourceFormat) -> Result<()> {
    if ext.local != "validation" {
        return Err(err(
            format,
            format!("unexpected validation module root <val:{}>", ext.local),
        ));
    }
    let mut rule_count = 0usize;
    for ch in ext.child_elems() {
        if ch.ns != VAL_NS || ch.local != "rule" {
            return Err(err(
                format,
                format!("unexpected element <{}> inside <val:validation>", ch.local),
            ));
        }
        rule_count += 1;
        let has_is_present = ch.attr("isPresent").is_some();
        let has_is_not_present = ch.attr("isNotPresent").is_some();
        let has_starts_with = ch.attr("startsWith").is_some();
        let has_ends_with = ch.attr("endsWith").is_some();
        let core_rule_count = [
            has_is_present,
            has_is_not_present,
            has_starts_with,
            has_ends_with,
        ]
        .into_iter()
        .filter(|&b| b)
        .count();
        let has_custom_attr = ch.attrs.iter().any(|a| !a.ns.is_empty() && a.ns != VAL_NS);

        if core_rule_count > 1 {
            return Err(err(
                format,
                "<val:rule> must specify at most one of isPresent, isNotPresent, startsWith, endsWith",
            ));
        }
        if core_rule_count == 0 && !has_custom_attr {
            return Err(err(
                format,
                "<val:rule> must specify one rule attribute or a custom extension attribute",
            ));
        }
        if let Some(cs) = ch.attr("caseSensitive") {
            validate_yes_no(cs, "caseSensitive", format)?;
        }
        if let Some(dis) = ch.attr("disabled") {
            validate_yes_no(dis, "disabled", format)?;
            if dis == "yes" && parent_kind == "file" {
                return Err(err(
                    format,
                    "<val:rule disabled='yes'> is not allowed at <file> level",
                ));
            }
        }
        if let Some(norm) = ch.attr("normalization")
            && !matches!(norm, "none" | "nfc" | "nfd")
        {
            return Err(err(
                format,
                format!("invalid normalization='{norm}' on <val:rule>"),
            ));
        }
        if let Some(occ) = ch.attr("occurs") {
            let n = occ.parse::<usize>().unwrap_or(0);
            if n == 0 {
                return Err(err(
                    format,
                    format!("invalid occurs='{occ}' on <val:rule> (must be positive integer)"),
                ));
            }
        }
        if let Some(eis) = ch.attr("existsInSource") {
            validate_yes_no(eis, "existsInSource", format)?;
            if !(has_is_present || has_starts_with || has_ends_with) || has_is_not_present {
                return Err(err(
                    format,
                    "existsInSource on <val:rule> requires isPresent, startsWith, or endsWith",
                ));
            }
        }
    }
    if rule_count == 0 {
        return Err(err(
            format,
            "<val:validation> must contain at least one <val:rule>",
        ));
    }
    Ok(())
}

fn validate_gls_module(
    ext: &XmlElem,
    unit_ctx: Option<UnitModuleCtx<'_>>,
    format: SourceFormat,
) -> Result<()> {
    if ext.local != "glossary" {
        return Err(err(
            format,
            format!("unexpected glossary module root <gls:{}>", ext.local),
        ));
    }
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut entry_count = 0usize;
    for ch in ext.child_elems() {
        if ch.ns != GLS_NS || ch.local != "glossEntry" {
            return Err(err(
                format,
                format!("unexpected element <{}> inside <gls:glossary>", ch.local),
            ));
        }
        entry_count += 1;
        if let Some(id) = ch.attr("id") {
            if !is_valid_nmtoken(id) {
                return Err(err(
                    format,
                    format!("invalid NMTOKEN gls:glossEntry id '{id}'"),
                ));
            }
            if !seen_ids.insert(id.to_string()) {
                return Err(err(
                    format,
                    format!("duplicate glossary id '{id}' in <gls:glossary>"),
                ));
            }
        }
        if let Some(r) = ch.attr("ref") {
            validate_unit_local_ref(r, unit_ctx, "gls:glossEntry", format)?;
        }

        let mut has_term = false;
        let mut has_translation_or_def = false;
        for gch in ch.child_elems() {
            if gch.ns == GLS_NS {
                match gch.local.as_str() {
                    "term" => has_term = true,
                    "translation" => {
                        has_translation_or_def = true;
                        if let Some(tid) = gch.attr("id") {
                            if !is_valid_nmtoken(tid) {
                                return Err(err(
                                    format,
                                    format!("invalid NMTOKEN gls:translation id '{tid}'"),
                                ));
                            }
                            if !seen_ids.insert(tid.to_string()) {
                                return Err(err(
                                    format,
                                    format!("duplicate glossary id '{tid}' in <gls:glossary>"),
                                ));
                            }
                        }
                        if let Some(r) = gch.attr("ref") {
                            validate_unit_local_ref(r, unit_ctx, "gls:translation", format)?;
                        }
                    }
                    "definition" => has_translation_or_def = true,
                    other => {
                        return Err(err(
                            format,
                            format!("unexpected element <gls:{other}> in <gls:glossEntry>"),
                        ));
                    }
                }
            }
        }
        if !has_term {
            return Err(err(format, "<gls:glossEntry> missing required <gls:term>"));
        }
        if !has_translation_or_def {
            return Err(err(
                format,
                "<gls:glossEntry> must contain at least one <gls:translation> or <gls:definition>",
            ));
        }
    }
    if entry_count == 0 {
        return Err(err(
            format,
            "<gls:glossary> must contain at least one <gls:glossEntry>",
        ));
    }
    Ok(())
}

fn validate_mda_module(ext: &XmlElem, format: SourceFormat) -> Result<()> {
    if ext.local != "metadata" {
        return Err(err(
            format,
            format!("unexpected metadata module root <mda:{}>", ext.local),
        ));
    }
    let mut seen_ids: HashSet<String> = HashSet::new();
    if let Some(id) = ext.attr("id") {
        if !is_valid_nmtoken(id) {
            return Err(err(
                format,
                format!("invalid NMTOKEN mda:metadata id '{id}'"),
            ));
        }
        seen_ids.insert(id.to_string());
    }

    fn walk_meta_group(
        mg: &XmlElem,
        seen_ids: &mut HashSet<String>,
        format: SourceFormat,
    ) -> Result<()> {
        for a in &mg.attrs {
            if a.ns.is_empty() {
                match a.local.as_str() {
                    "id" => {
                        if !is_valid_nmtoken(&a.value) {
                            return Err(err(
                                format,
                                format!("invalid NMTOKEN mda:metaGroup id '{}'", a.value),
                            ));
                        }
                        if !seen_ids.insert(a.value.clone()) {
                            return Err(err(
                                format,
                                format!("duplicate mda:metaGroup id '{}'", a.value),
                            ));
                        }
                    }
                    "category" => {}
                    "appliesTo" => {
                        if !matches!(a.value.as_str(), "source" | "target" | "ignorable") {
                            return Err(err(
                                format,
                                format!("invalid appliesTo='{}' on <mda:metaGroup>", a.value),
                            ));
                        }
                    }
                    other => {
                        return Err(err(
                            format,
                            format!("invalid attribute '{other}' on <mda:metaGroup>"),
                        ));
                    }
                }
            }
        }
        let mut child_count = 0usize;
        for ch in mg.child_elems() {
            if ch.ns != MDA_NS {
                return Err(err(
                    format,
                    format!("unexpected element <{}> in <mda:metaGroup>", ch.local),
                ));
            }
            child_count += 1;
            match ch.local.as_str() {
                "metaGroup" => walk_meta_group(ch, seen_ids, format)?,
                "meta" => {
                    let mut has_type = false;
                    for a in &ch.attrs {
                        if a.ns.is_empty() {
                            match a.local.as_str() {
                                "type" => has_type = !a.value.is_empty(),
                                other => {
                                    return Err(err(
                                        format,
                                        format!("invalid attribute '{other}' on <mda:meta>"),
                                    ));
                                }
                            }
                        } else {
                            return Err(err(
                                format,
                                format!(
                                    "extension attribute '{}' not allowed on <mda:meta>",
                                    a.local
                                ),
                            ));
                        }
                    }
                    if !has_type {
                        return Err(err(format, "<mda:meta> missing required type attribute"));
                    }
                }
                other => {
                    return Err(err(
                        format,
                        format!("unexpected element <mda:{other}> in <mda:metaGroup>"),
                    ));
                }
            }
        }
        if child_count == 0 {
            return Err(err(
                format,
                "<mda:metaGroup> must contain at least one <mda:meta> or <mda:metaGroup>",
            ));
        }
        Ok(())
    }

    let mut mg_count = 0usize;
    for ch in ext.child_elems() {
        if ch.ns != MDA_NS || ch.local != "metaGroup" {
            return Err(err(
                format,
                format!("unexpected element <{}> in <mda:metadata>", ch.local),
            ));
        }
        mg_count += 1;
        walk_meta_group(ch, &mut seen_ids, format)?;
    }
    if mg_count == 0 {
        return Err(err(
            format,
            "<mda:metadata> must contain at least one <mda:metaGroup>",
        ));
    }
    Ok(())
}

fn validate_unit_local_ref(
    ref_val: &str,
    unit_ctx: Option<UnitModuleCtx<'_>>,
    elem_name: &str,
    format: SourceFormat,
) -> Result<()> {
    let target_id = if let Some(stripped) = ref_val.strip_prefix('#') {
        let bare = stripped.strip_prefix("t=").unwrap_or(stripped);
        if bare.is_empty() || bare.contains('/') || bare.contains('=') || !is_valid_nmtoken(bare) {
            return Err(err(
                format,
                format!("invalid ref='{ref_val}' syntax on <{elem_name}>"),
            ));
        }
        bare
    } else if is_valid_nmtoken(ref_val) {
        ref_val
    } else {
        return Err(err(
            format,
            format!("invalid ref='{ref_val}' syntax on <{elem_name}>"),
        ));
    };

    if let Some((_, resolvable_ids, _, _)) = unit_ctx
        && !resolvable_ids.contains(target_id)
    {
        return Err(err(
            format,
            format!(
                "ref='{ref_val}' on <{elem_name}> does not resolve to an ID in enclosing <unit>"
            ),
        ));
    }
    Ok(())
}

fn validate_mtc_module(
    ext: &XmlElem,
    unit_ctx: Option<UnitModuleCtx<'_>>,
    format: SourceFormat,
) -> Result<()> {
    if ext.local != "matches" {
        return Err(err(
            format,
            format!("unexpected matches module root <mtc:{}>", ext.local),
        ));
    }
    const MTC_TYPES: &[&str] = &["am", "mt", "icm", "idm", "tb", "tm", "other"];
    let mut match_ids: HashSet<String> = HashSet::new();
    let mut count = 0usize;
    for ch in ext.child_elems() {
        if ch.ns != MTC_NS || ch.local != "match" {
            return Err(err(
                format,
                format!("unexpected element <{}> inside <mtc:matches>", ch.local),
            ));
        }
        count += 1;

        // `xml:lang` is forbidden on <mtc:match>
        if ch.attr_ns(XML_NS, "lang").is_some() {
            return Err(err(format, "xml:lang is not allowed on <mtc:match>"));
        }

        if let Some(id) = ch.attr("id") {
            if !is_valid_nmtoken(id) {
                return Err(err(format, format!("invalid NMTOKEN mtc:match id '{id}'")));
            }
            if !match_ids.insert(id.to_string()) {
                return Err(err(format, format!("duplicate <mtc:match> id '{id}'")));
            }
        }

        let Some(ref_val) = ch.attr("ref") else {
            return Err(err(format, "<mtc:match> missing required ref attribute"));
        };
        // mtc:match ref MUST start with '#' (or be '#id') per XLIFF 2.0/2.1 mtc spec
        if !ref_val.starts_with('#') {
            return Err(err(
                format,
                format!("mtc:match ref='{ref_val}' must start with '#'"),
            ));
        }
        validate_unit_local_ref(ref_val, unit_ctx, "mtc:match", format)?;

        for score_attr in ["similarity", "matchQuality", "matchSuitability"] {
            if let Some(sv) = ch.attr(score_attr) {
                let parsed = sv.parse::<f64>().unwrap_or(-1.0);
                if !(0.0..=100.0).contains(&parsed) || parsed.is_nan() {
                    return Err(err(
                        format,
                        format!(
                            "invalid {score_attr}='{sv}' on <mtc:match> (expected 0.0..=100.0)"
                        ),
                    ));
                }
            }
        }

        if let Some(tv) = ch.attr("type")
            && !MTC_TYPES.contains(&tv)
        {
            return Err(err(format, format!("invalid type='{tv}' on <mtc:match>")));
        }
        if let Some(stv) = ch.attr("subType") {
            if ch.attr("type").is_none() {
                return Err(err(
                    format,
                    "subType on <mtc:match> requires type attribute",
                ));
            }
            if !is_user_defined_value(stv) {
                return Err(err(
                    format,
                    format!("invalid subType='{stv}' on <mtc:match>"),
                ));
            }
        }
        if let Some(rv) = ch.attr("reference") {
            validate_yes_no(rv, "reference", format)?;
        }

        // Validate match-local originalData & inline codes if present
        let mut match_od_ids: HashSet<String> = HashSet::new();
        let mut src_el: Option<&XmlElem> = None;
        let mut trg_el: Option<&XmlElem> = None;
        for mch in ch.child_elems() {
            if mch.is_xlf("originalData") {
                validate_original_data(mch, &mut match_od_ids, format)?;
            } else if mch.is_xlf("source") {
                src_el = Some(mch);
            } else if mch.is_xlf("target") {
                trg_el = Some(mch);
            }
        }
        let empty_set: HashSet<String> = HashSet::new();
        let all_u = unit_ctx.map(|c| c.3).unwrap_or(&empty_set);
        if let Some(se) = src_el {
            let mut s_in = Vec::new();
            collect_and_validate_inlines(se, &match_od_ids, all_u, &empty_set, &mut s_in, format)?;
            let _ = validate_inline_stream(&s_in, &empty_set, "source", format)?;
        }
        if let Some(te) = trg_el {
            let mut t_in = Vec::new();
            collect_and_validate_inlines(te, &match_od_ids, all_u, &empty_set, &mut t_in, format)?;
            let _ = validate_inline_stream(&t_in, &empty_set, "target", format)?;
        }
    }
    if count == 0 {
        return Err(err(
            format,
            "<mtc:matches> must contain at least one <mtc:match>",
        ));
    }
    Ok(())
}

fn validate_ctr_module(
    ext: &XmlElem,
    unit_ctx: Option<UnitModuleCtx<'_>>,
    note_ids: &HashSet<String>,
    format: SourceFormat,
) -> Result<()> {
    if ext.local != "changeTrack" {
        return Err(err(
            format,
            format!("unexpected changeTrack module root <ctr:{}>", ext.local),
        ));
    }

    // Valid resolvable IDs and per-element attribute sets in this container
    let mut seg_ids: HashSet<String> = HashSet::new();
    let mut note_count: usize = 0;
    let mut seg_count: usize = 0;
    let mut note_attrs_by_id: HashMap<String, HashSet<String>> = HashMap::new();
    let mut all_note_attrs: HashSet<String> = HashSet::new();
    let mut unit_attrs: HashSet<String> = HashSet::new();
    let mut seg_attrs: HashSet<String> = HashSet::new();
    let mut all_resolvable: HashSet<String> = note_ids.clone();

    if let Some((unit_el, res_ids, _, _)) = unit_ctx {
        all_resolvable.extend(res_ids.iter().cloned());
        for a in &unit_el.attrs {
            unit_attrs.insert(a.local.clone());
        }
        for ch in unit_el.child_elems() {
            if ch.is_xlf("segment") || ch.is_xlf("ignorable") {
                seg_count += 1;
                if let Some(id) = ch.attr("id") {
                    seg_ids.insert(id.to_string());
                    all_resolvable.insert(id.to_string());
                }
                for a in &ch.attrs {
                    seg_attrs.insert(a.local.clone());
                }
                for sub in ch.child_elems() {
                    if sub.is_xlf("source") || sub.is_xlf("target") {
                        for a in &sub.attrs {
                            seg_attrs.insert(a.local.clone());
                        }
                    }
                }
            } else if ch.is_xlf("notes") {
                for n in ch.child_elems() {
                    if n.is_xlf("note") {
                        note_count += 1;
                        let mut nattrs: HashSet<String> = HashSet::new();
                        for a in &n.attrs {
                            nattrs.insert(a.local.clone());
                            all_note_attrs.insert(a.local.clone());
                        }
                        if let Some(nid) = n.attr("id") {
                            note_attrs_by_id.insert(nid.to_string(), nattrs);
                        }
                    }
                }
            }
        }
    }

    for rev_group in ext.child_elems() {
        if rev_group.ns != CTR_NS || rev_group.local != "revisions" {
            return Err(err(
                format,
                format!(
                    "unexpected element <{}> in <ctr:changeTrack>",
                    rev_group.local
                ),
            ));
        }
        let applies_to = rev_group.attr("appliesTo").ok_or_else(|| {
            err(
                format,
                "<ctr:revisions> missing required appliesTo attribute",
            )
        })?;
        let rev_ref = rev_group.attr("ref");

        // XLIFF 2.0 Section 5.6.4.3 / 5.6.5.5:
        // - If `ref` is present, it MUST resolve to an ID in the enclosing element.
        // - If `appliesTo` targets a multiple-instance element (count > 1) that has IDs,
        //   `ref` MUST be used.
        if let Some(r) = rev_ref {
            if !all_resolvable.contains(r) {
                return Err(err(
                    format,
                    format!(
                        "<ctr:revisions appliesTo='{applies_to}' ref='{r}'> does not resolve to an ID in enclosing element"
                    ),
                ));
            }
        } else {
            match applies_to {
                "note" if note_count > 1 && !note_ids.is_empty() => {
                    return Err(err(
                        format,
                        "<ctr:revisions appliesTo='note'> requires ref attribute when multiple notes exist",
                    ));
                }
                "source" | "target" | "segment" if seg_count > 1 && !seg_ids.is_empty() => {
                    return Err(err(
                        format,
                        format!(
                            "<ctr:revisions appliesTo='{applies_to}'> requires ref attribute when multiple segments exist"
                        ),
                    ));
                }
                _ => {}
            }
        }

        for rev in rev_group.child_elems() {
            if rev.ns != CTR_NS || rev.local != "revision" {
                continue;
            }
            let mut seen_props: HashSet<&str> = HashSet::new();
            for item in rev.child_elems() {
                if item.ns == CTR_NS && item.local == "item" {
                    let prop = item.attr("property").ok_or_else(|| {
                        err(format, "<ctr:item> missing required property attribute")
                    })?;
                    if !seen_props.insert(prop) {
                        return Err(err(
                            format,
                            format!(
                                "duplicate <ctr:item property='{prop}'> in same <ctr:revision>"
                            ),
                        ));
                    }
                    if prop != "content" {
                        let valid_prop = match applies_to {
                            "note" => {
                                if let Some(r) = rev_ref
                                    && let Some(attrs) = note_attrs_by_id.get(r)
                                {
                                    attrs.contains(prop)
                                } else {
                                    all_note_attrs.contains(prop)
                                }
                            }
                            "segment" => seg_attrs.contains(prop),
                            "source" => matches!(prop, "xml:lang" | "xml:space" | "lang" | "space"),
                            "target" => matches!(
                                prop,
                                "xml:lang" | "xml:space" | "lang" | "space" | "order"
                            ),
                            "unit" => unit_attrs.contains(prop),
                            _ => is_valid_nmtoken(prop),
                        };
                        if !valid_prop {
                            return Err(err(
                                format,
                                format!(
                                    "invalid <ctr:item property='{prop}'> for appliesTo='{applies_to}'"
                                ),
                            ));
                        }
                    }
                }
            }
        }
    }

    Ok(())
}

/// Convert a validated XLIFF 2.0/2.1 DOM into the unified `bifolio_core::Document` IR.
fn extract_xliff2_document(root: &XmlElem, format: SourceFormat) -> Result<Document> {
    let src_lang_str = root.attr("srcLang").unwrap_or("en");
    let src_locale = LocaleId::parse(src_lang_str)?;
    let trg_locale = root
        .attr("trgLang")
        .filter(|s| !s.is_empty())
        .map(LocaleId::parse)
        .transpose()?;

    let mut files = Vec::new();
    let mut embedded_skeleton: Option<Skeleton> = None;

    for file_el in root.child_elems() {
        if !file_el.is_xlf("file") {
            continue;
        }
        let fid = file_el.attr("id").unwrap_or("f1").to_string();
        let original = file_el.attr("original").unwrap_or("document").to_string();
        let mut units = Vec::new();
        let mut file_skel: Option<Skeleton> = None;

        for ch in file_el.child_elems() {
            if ch.is_xlf("skeleton") {
                if let Some(decoded) = decode_skeleton_b64(&ch.text_content()) {
                    file_skel = Some(decoded.clone());
                    if embedded_skeleton.is_none() {
                        embedded_skeleton = Some(decoded);
                    }
                }
            } else if ch.is_xlf("group") {
                collect_units_from_group(ch, &mut units);
            } else if ch.is_xlf("unit") {
                units.push(extract_unit(ch));
            }
        }

        files.push(FileUnit {
            id: fid,
            original_path: original,
            source_locale: None,
            target_locale: None,
            units,
            skeleton: file_skel,
            metadata: BTreeMap::new(),
        });
    }

    let mut metadata = BTreeMap::new();
    if let Some(ver) = root.attr("version") {
        metadata.insert("xliff_version".to_string(), ver.to_string());
    }

    Ok(Document {
        id: "xliff-doc".to_string(),
        source_format: format,
        source_locale: src_locale,
        target_locale: trg_locale,
        files,
        skeleton: embedded_skeleton,
        metadata,
    })
}

fn collect_units_from_group(group_el: &XmlElem, out: &mut Vec<TranslationUnit>) {
    for ch in group_el.child_elems() {
        if ch.is_xlf("group") {
            collect_units_from_group(ch, out);
        } else if ch.is_xlf("unit") {
            out.push(extract_unit(ch));
        }
    }
}

fn extract_unit(unit_el: &XmlElem) -> TranslationUnit {
    let uid = unit_el.attr("id").unwrap_or("u1").to_string();
    let key = unit_el.attr("name").map(str::to_string);
    let translate = unit_el.attr("translate") != Some("no");

    let mut orig_data: HashMap<String, String> = HashMap::new();
    let mut notes = Vec::new();
    let mut segments = Vec::new();

    for ch in unit_el.child_elems() {
        if ch.is_xlf("originalData") {
            for d in ch.child_elems() {
                if d.is_xlf("data")
                    && let Some(did) = d.attr("id")
                {
                    orig_data.insert(did.to_string(), extract_data_text(d));
                }
            }
        } else if ch.is_xlf("notes") {
            for n in ch.child_elems() {
                if n.is_xlf("note") {
                    notes.push(Note {
                        id: n.attr("id").map(str::to_string),
                        applies_to: match n.attr("appliesTo") {
                            Some("source") => Some(NoteTarget::Source),
                            Some("target") => Some(NoteTarget::Target),
                            _ => Some(NoteTarget::Unit),
                        },
                        category: n.attr("category").map(str::to_string),
                        priority: n.attr("priority").and_then(|p| p.parse::<u8>().ok()),
                        author: None,
                        text: n.text_content(),
                    });
                }
            }
        } else if ch.is_xlf("segment") {
            let sid = ch
                .attr("id")
                .map(str::to_string)
                .unwrap_or_else(|| format!("s{}", segments.len() + 1));
            let mut source = RichText::empty();
            let mut target = None;
            for part_ch in ch.child_elems() {
                if part_ch.is_xlf("source") {
                    source = extract_inline_rich_text(part_ch, &orig_data);
                } else if part_ch.is_xlf("target") {
                    target = Some(extract_inline_rich_text(part_ch, &orig_data));
                }
            }
            let state = match ch.attr("state") {
                Some("initial") => SegmentState::Initial,
                Some("translated") => SegmentState::Translated,
                Some("reviewed") => SegmentState::Reviewed,
                Some("final") => SegmentState::Final,
                _ => {
                    if target.as_ref().is_some_and(|t| !t.is_empty()) {
                        SegmentState::Translated
                    } else {
                        SegmentState::Initial
                    }
                }
            };
            segments.push(Segment {
                id: sid,
                unit_id: Some(uid.clone()),
                source,
                target,
                state,
                sub_state: ch.attr("subState").map(str::to_string),
                locked: !translate,
                approved: matches!(state, SegmentState::Reviewed | SegmentState::Final),
                match_origin: None,
                match_score: None,
                notes: Vec::new(),
                metadata: BTreeMap::new(),
            });
        }
    }

    TranslationUnit {
        id: uid,
        key,
        context: None,
        segments,
        notes,
        plurals: None,
        max_length: None,
        max_width_px: None,
        translate,
        metadata: BTreeMap::new(),
    }
}

fn extract_data_text(data_el: &XmlElem) -> String {
    let mut out = String::new();
    for c in &data_el.children {
        match c {
            XmlNode::Text(t) => out.push_str(t),
            XmlNode::Elem(e) if e.is_xlf("cp") => {
                if let Some(hex) = e.attr("hex")
                    && let Ok(code) = u32::from_str_radix(hex, 16)
                    && let Some(ch) = char::from_u32(code)
                {
                    out.push(ch);
                }
            }
            _ => {}
        }
    }
    out
}

fn extract_inline_rich_text(el: &XmlElem, orig_data: &HashMap<String, String>) -> RichText {
    let mut parts = Vec::new();
    fn walk(el: &XmlElem, orig_data: &HashMap<String, String>, parts: &mut Vec<TextPart>) {
        for c in &el.children {
            match c {
                XmlNode::Text(t) => push_text(parts, t),
                XmlNode::Elem(ch) => match ch.local.as_str() {
                    "cp" => {
                        if let Some(hex) = ch.attr("hex")
                            && let Ok(code) = u32::from_str_radix(hex, 16)
                            && let Some(ch_val) = char::from_u32(code)
                        {
                            let mut s = String::new();
                            s.push(ch_val);
                            push_text(parts, &s);
                        }
                    }
                    "ph" => {
                        let id = ch.attr("id").unwrap_or("1").to_string();
                        let od = ch.attr("dataRef").and_then(|r| orig_data.get(r)).cloned();
                        parts.push(TextPart::Tag(InlineTag {
                            id,
                            kind: TagKind::Placeholder,
                            name: ch.attr("type").map(str::to_string),
                            original_data: od,
                            equiv_text: ch.attr("equiv").map(str::to_string),
                            disp: ch.attr("disp").map(str::to_string),
                            can_copy: ch.attr("canCopy") != Some("no"),
                            can_delete: ch.attr("canDelete") != Some("no"),
                            can_reorder: ch.attr("canReorder") == Some("yes")
                                || ch.attr("canReorder").is_none(),
                            paired_id: None,
                            position: None,
                        }));
                    }
                    "sc" => {
                        let id = ch.attr("id").unwrap_or("1").to_string();
                        let od = ch.attr("dataRef").and_then(|r| orig_data.get(r)).cloned();
                        parts.push(TextPart::Tag(InlineTag {
                            id: id.clone(),
                            kind: TagKind::Open,
                            name: ch.attr("type").map(str::to_string),
                            original_data: od,
                            equiv_text: ch.attr("equiv").map(str::to_string),
                            disp: ch.attr("disp").map(str::to_string),
                            can_copy: ch.attr("canCopy") != Some("no"),
                            can_delete: ch.attr("canDelete") != Some("no"),
                            can_reorder: ch.attr("canReorder") == Some("yes")
                                || ch.attr("canReorder").is_none(),
                            paired_id: Some(id),
                            position: None,
                        }));
                    }
                    "ec" => {
                        let sr = ch.attr("startRef").map(str::to_string);
                        let id = ch
                            .attr("id")
                            .map(str::to_string)
                            .or_else(|| sr.clone())
                            .unwrap_or_else(|| "1".to_string());
                        let od = ch.attr("dataRef").and_then(|r| orig_data.get(r)).cloned();
                        parts.push(TextPart::Tag(InlineTag {
                            id,
                            kind: TagKind::Close,
                            name: ch.attr("type").map(str::to_string),
                            original_data: od,
                            equiv_text: ch.attr("equiv").map(str::to_string),
                            disp: ch.attr("disp").map(str::to_string),
                            can_copy: ch.attr("canCopy") != Some("no"),
                            can_delete: ch.attr("canDelete") != Some("no"),
                            can_reorder: ch.attr("canReorder") == Some("yes")
                                || ch.attr("canReorder").is_none(),
                            paired_id: sr,
                            position: None,
                        }));
                    }
                    "pc" => {
                        let id = ch.attr("id").unwrap_or("1").to_string();
                        let od_start = ch
                            .attr("dataRefStart")
                            .and_then(|r| orig_data.get(r))
                            .cloned();
                        let od_end = ch
                            .attr("dataRefEnd")
                            .and_then(|r| orig_data.get(r))
                            .cloned();
                        parts.push(TextPart::Tag(InlineTag {
                            id: id.clone(),
                            kind: TagKind::Open,
                            name: ch.attr("type").map(str::to_string),
                            original_data: od_start,
                            equiv_text: ch.attr("equivStart").map(str::to_string),
                            disp: ch.attr("dispStart").map(str::to_string),
                            can_copy: ch.attr("canCopy") != Some("no"),
                            can_delete: ch.attr("canDelete") != Some("no"),
                            can_reorder: ch.attr("canReorder") == Some("yes")
                                || ch.attr("canReorder").is_none(),
                            paired_id: Some(id.clone()),
                            position: None,
                        }));
                        walk(ch, orig_data, parts);
                        parts.push(TextPart::Tag(InlineTag {
                            id: format!("{id}_end"),
                            kind: TagKind::Close,
                            name: ch.attr("type").map(str::to_string),
                            original_data: od_end,
                            equiv_text: ch.attr("equivEnd").map(str::to_string),
                            disp: ch.attr("dispEnd").map(str::to_string),
                            can_copy: ch.attr("canCopy") != Some("no"),
                            can_delete: ch.attr("canDelete") != Some("no"),
                            can_reorder: ch.attr("canReorder") == Some("yes")
                                || ch.attr("canReorder").is_none(),
                            paired_id: Some(id),
                            position: None,
                        }));
                    }
                    "mrk" => {
                        walk(ch, orig_data, parts);
                    }
                    _ => {}
                },
            }
        }
    }
    walk(el, orig_data, &mut parts);
    RichText { parts }
}

fn push_text(parts: &mut Vec<TextPart>, s: &str) {
    if let Some(TextPart::Text(last)) = parts.last_mut() {
        last.push_str(s);
    } else if !s.is_empty() {
        parts.push(TextPart::Text(s.to_string()));
    }
}

/// Emit a schema-valid OASIS XLIFF 2.1 document (`xliff_core_2.0.xsd`), embedding lossless skeleton
/// data when present so `extract` -> `reconstruct` round-trips cleanly.
pub fn emit_xliff21(doc: &Document) -> String {
    let est_units: usize = doc.files.iter().map(|f| f.units.len()).sum();
    let est_skel: usize = doc.skeleton.as_ref().map(|s| s.raw.len() * 2).unwrap_or(0);
    let mut out = String::with_capacity(512 + est_units * 220 + est_skel);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");

    let has_any_target = doc.all_segments().any(|(_, _, s)| s.target.is_some());
    let src_lang = doc.source_locale.canonical();
    let trg_lang = doc
        .target_locale
        .as_ref()
        .map(LocaleId::canonical)
        .or_else(|| {
            if has_any_target {
                Some(src_lang.clone())
            } else {
                None
            }
        });

    out.push_str("<xliff xmlns=\"");
    out.push_str(XLF_NS);
    out.push_str("\" version=\"2.0\" srcLang=\"");
    push_xml_escaped_attr(&mut out, &src_lang);
    out.push('"');
    if let Some(ref tl) = trg_lang {
        out.push_str(" trgLang=\"");
        push_xml_escaped_attr(&mut out, tl);
        out.push('"');
    }
    out.push_str(">\n");

    let mut used_file_ids: HashSet<String> = HashSet::new();
    let empty_files;
    let files_slice: &[FileUnit] = if doc.files.is_empty() {
        empty_files = vec![FileUnit {
            id: "f1".to_string(),
            original_path: "document".to_string(),
            source_locale: None,
            target_locale: None,
            units: Vec::new(),
            skeleton: None,
            metadata: BTreeMap::new(),
        }];
        &empty_files
    } else {
        &doc.files
    };

    for (fi, file) in files_slice.iter().enumerate() {
        let mut fid = sanitize_nmtoken(&file.id, &format!("f{}", fi + 1));
        while !used_file_ids.insert(fid.clone()) {
            fid = format!("{fid}_{}", fi + 1);
        }
        out.push_str("  <file id=\"");
        push_xml_escaped_attr(&mut out, &fid);
        out.push_str("\" original=\"");
        push_xml_escaped_attr(&mut out, &file.original_path);
        out.push_str("\">\n");

        // Embed file-level or document-level skeleton (on first file) so reconstruct is lossless!
        let skel_to_embed =
            file.skeleton
                .as_ref()
                .or(if fi == 0 { doc.skeleton.as_ref() } else { None });
        if let Some(skel) = skel_to_embed
            && let Some(encoded) = encode_skeleton_b64(skel)
        {
            out.push_str("    <skeleton>");
            out.push_str(&encoded);
            out.push_str("</skeleton>\n");
        }

        if file.units.is_empty() {
            // XSD requires at least 1 <unit> inside <file> and 1 <segment> inside <unit>
            out.push_str(
                "    <unit id=\"u_empty\" translate=\"no\">\n      <segment id=\"s1\">\n        <source/>\n      </segment>\n    </unit>\n",
            );
        } else {
            let mut used_unit_ids: HashSet<String> = HashSet::with_capacity(file.units.len());
            for (ui, unit) in file.units.iter().enumerate() {
                let mut uid = if is_valid_nmtoken(&unit.id) {
                    unit.id.clone()
                } else {
                    sanitize_nmtoken(&unit.id, &format!("u{}", ui + 1))
                };
                while !used_unit_ids.insert(uid.clone()) {
                    uid = format!("{uid}_{}", ui + 1);
                }
                out.push_str("    <unit id=\"");
                push_xml_escaped_attr(&mut out, &uid);
                out.push('"');
                if let Some(ref k) = unit.key {
                    out.push_str(" name=\"");
                    push_xml_escaped_attr(&mut out, k);
                    out.push('"');
                }
                if !unit.translate {
                    out.push_str(" translate=\"no\"");
                }
                out.push_str(">\n");

                if !unit.notes.is_empty() {
                    out.push_str("      <notes>\n");
                    for (ni, note) in unit.notes.iter().enumerate() {
                        let nid = note
                            .id
                            .as_deref()
                            .map(|s| sanitize_nmtoken(s, &format!("n{}", ni + 1)))
                            .unwrap_or_else(|| format!("n{}", ni + 1));
                        out.push_str("        <note id=\"");
                        push_xml_escaped_attr(&mut out, &nid);
                        out.push('"');
                        if let Some(ref cat) = note.category {
                            out.push_str(" category=\"");
                            push_xml_escaped_attr(&mut out, cat);
                            out.push('"');
                        }
                        if let Some(prio) = note.priority
                            && (1..=10).contains(&prio)
                        {
                            use std::fmt::Write;
                            let _ = write!(out, " priority=\"{prio}\"");
                        }
                        out.push('>');
                        push_xml_escaped_attr(&mut out, &note.text);
                        out.push_str("</note>\n");
                    }
                    out.push_str("      </notes>\n");
                }

                // Emit segments (at least 1 required by XSD)
                if unit.segments.is_empty() {
                    out.push_str(
                        "      <segment id=\"s1\">\n        <source/>\n      </segment>\n",
                    );
                } else {
                    let single_seg = unit.segments.len() == 1;
                    let mut used_seg_ids: HashSet<String> = if single_seg {
                        HashSet::new()
                    } else {
                        HashSet::with_capacity(unit.segments.len())
                    };
                    for (si, seg) in unit.segments.iter().enumerate() {
                        let sid_owned;
                        let sid: &str = if single_seg && is_valid_nmtoken(&seg.id) {
                            &seg.id
                        } else {
                            let mut s = if is_valid_nmtoken(&seg.id) {
                                seg.id.clone()
                            } else {
                                sanitize_nmtoken(&seg.id, &format!("s{}", si + 1))
                            };
                            while !used_seg_ids.insert(s.clone()) {
                                s = format!("{s}_{}", si + 1);
                            }
                            sid_owned = s;
                            &sid_owned
                        };
                        let state_str = match seg.state {
                            SegmentState::Initial | SegmentState::NeedsTranslation => "initial",
                            SegmentState::Translated | SegmentState::NeedsReview => "translated",
                            SegmentState::Reviewed => "reviewed",
                            SegmentState::Final
                            | SegmentState::SignedOff
                            | SegmentState::Locked => "final",
                        };
                        out.push_str("      <segment id=\"");
                        push_xml_escaped_attr(&mut out, sid);
                        out.push_str("\" state=\"");
                        out.push_str(state_str);
                        out.push_str("\">\n        <source xml:space=\"preserve\">");
                        push_richtext_xliff2(&mut out, &seg.source);
                        out.push_str("</source>\n");
                        if let Some(ref trg) = seg.target {
                            out.push_str("        <target xml:space=\"preserve\">");
                            push_richtext_xliff2(&mut out, trg);
                            out.push_str("</target>\n");
                        }
                        out.push_str("      </segment>\n");
                    }
                }
                out.push_str("    </unit>\n");
            }
        }
        out.push_str("  </file>\n");
    }

    out.push_str("</xliff>\n");
    out
}

fn push_richtext_xliff2(out: &mut String, rt: &RichText) {
    for part in &rt.parts {
        if let TextPart::Text(t) = part {
            push_xml_escaped_xliff2(out, t);
        }
    }
}
