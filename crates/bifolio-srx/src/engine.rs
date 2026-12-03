//! Core LISA SRX 2.0 compilation and rule-execution engine.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};

use bifolio_core::{
    LocaleId, Result, Segment, SegmentationResult, SegmentedSpan, Segmenter, SrxDocument, SrxRule,
};

use crate::regex_compat::{AfterMatcher, BeforeMatcher, BreakRuleMatcher, LanguagePatternMatcher};
use crate::rich_text::{merge_segments, split_segment_with_handles};
use crate::uax29;
use crate::xml::{SrxOptions, parse_srx_with_options, serialize_srx};

#[derive(Debug)]
struct CompiledBreakRule {
    local_idx: usize,
    matcher: BreakRuleMatcher,
}

#[derive(Debug)]
struct CompiledNoBreakRule {
    local_idx: usize,
    before: BeforeMatcher,
    after: AfterMatcher,
}

/// Compiled rules for a single `<languagerule>`, compiled once and shared across
/// all locales that reference it (e.g. `Default`).
#[derive(Debug)]
struct CompiledRuleBlock {
    raw_len: usize,
    break_rules: Vec<CompiledBreakRule>,
    no_break_rules: Vec<CompiledNoBreakRule>,
}

/// Cascaded rule stack for a resolved locale: `(global_rule_offset, shared_block)`.
#[derive(Debug)]
struct CompiledLocaleRules {
    blocks: Vec<(usize, Arc<CompiledRuleBlock>)>,
}

#[derive(Debug)]
struct CompiledLanguageMap {
    pattern: LanguagePatternMatcher,
    rule_name: String,
}

/// Production LISA SRX 2.0 segmentation engine with lazy per-rule-group and
/// per-locale compilation caching.
#[derive(Debug)]
pub struct SrxEngine {
    document: SrxDocument,
    options: SrxOptions,
    compiled_maps: Vec<CompiledLanguageMap>,
    rules_by_name: HashMap<String, Vec<SrxRule>>,
    rule_block_cache: RwLock<HashMap<String, Arc<CompiledRuleBlock>>>,
    locale_cache: RwLock<HashMap<String, Arc<CompiledLocaleRules>>>,
}

impl SrxEngine {
    /// Parse and compile an SRX 2.0 XML document.
    pub fn from_srx_xml(xml: &str) -> Result<Self> {
        let (doc, options) = parse_srx_with_options(xml)?;
        Self::from_document_with_options(doc, options)
    }

    /// Construct an SRX engine from an already-parsed `SrxDocument` (pure SRX 2.0 mode).
    pub fn from_document(document: SrxDocument) -> Result<Self> {
        Self::from_document_with_options(document, SrxOptions::default())
    }

    /// Construct an SRX engine from a `SrxDocument` with explicit execution options.
    pub fn from_document_with_options(document: SrxDocument, options: SrxOptions) -> Result<Self> {
        let mut compiled_maps = Vec::with_capacity(document.language_maps.len());
        for lm in &document.language_maps {
            compiled_maps.push(CompiledLanguageMap {
                pattern: LanguagePatternMatcher::compile(&lm.language_pattern)?,
                rule_name: lm.language_rule_name.clone(),
            });
        }

        let mut rules_by_name: HashMap<String, Vec<SrxRule>> =
            HashMap::with_capacity(document.language_rules.len());
        for lr in &document.language_rules {
            rules_by_name
                .entry(lr.name.clone())
                .or_default()
                .extend(lr.rules.iter().cloned());
        }

        Ok(Self {
            document,
            options,
            compiled_maps,
            rules_by_name,
            rule_block_cache: RwLock::new(HashMap::new()),
            locale_cache: RwLock::new(HashMap::new()),
        })
    }

    /// Access the underlying `SrxDocument`.
    pub fn document(&self) -> &SrxDocument {
        &self.document
    }

    /// Access the active `SrxOptions`.
    pub fn options(&self) -> SrxOptions {
        self.options
    }

    /// Serialize this engine's `SrxDocument` to `srx20.xsd`-compliant XML.
    pub fn to_srx_xml(&self) -> String {
        serialize_srx(&self.document)
    }

    /// Resolve the ordered list of `<languagerule>` names matching `locale` according to
    /// `<maprules>` and `header/@cascade`.
    pub fn matched_rule_names(&self, locale: &LocaleId) -> Vec<&str> {
        let canonical = locale.canonical();
        let underscore = canonical.replace('-', "_");
        let mut names = Vec::new();
        for cm in &self.compiled_maps {
            if cm.pattern.is_match(&canonical)
                || (underscore != canonical && cm.pattern.is_match(&underscore))
            {
                names.push(cm.rule_name.as_str());
                if !self.document.cascade {
                    break;
                }
            }
        }
        names
    }

    /// Compute the sorted interior UTF-8 byte boundary offsets where `text` should split.
    pub fn compute_break_offsets(&self, text: &str, locale: &LocaleId) -> Result<Vec<usize>> {
        if text.len() <= 1 {
            return Ok(Vec::new());
        }
        let compiled = self.compiled_rules_for(locale)?;
        Ok(evaluate_breaks(text, &compiled, self.options))
    }

    fn compiled_block(&self, name: &str) -> Result<Option<Arc<CompiledRuleBlock>>> {
        if let Ok(guard) = self.rule_block_cache.read()
            && let Some(cached) = guard.get(name)
        {
            return Ok(Some(Arc::clone(cached)));
        }

        let Some(raw_rules) = self.rules_by_name.get(name) else {
            return Ok(None);
        };
        let compiled = Arc::new(compile_rule_block(raw_rules)?);
        if let Ok(mut guard) = self.rule_block_cache.write() {
            guard.insert(name.to_string(), Arc::clone(&compiled));
        }
        Ok(Some(compiled))
    }

    fn compiled_rules_for(&self, locale: &LocaleId) -> Result<Arc<CompiledLocaleRules>> {
        let key = locale.canonical();
        if let Ok(guard) = self.locale_cache.read()
            && let Some(cached) = guard.get(&key)
        {
            return Ok(Arc::clone(cached));
        }

        let rule_names = self.matched_rule_names(locale);
        let mut blocks = Vec::with_capacity(rule_names.len());
        let mut offset = 0usize;
        for name in rule_names {
            if let Some(block) = self.compiled_block(name)? {
                let len = block.raw_len;
                blocks.push((offset, block));
                offset += len;
            }
        }

        let compiled = Arc::new(CompiledLocaleRules { blocks });
        if let Ok(mut guard) = self.locale_cache.write() {
            guard.insert(key, Arc::clone(&compiled));
        }
        Ok(compiled)
    }
}

impl Segmenter for SrxEngine {
    fn segment(&self, text: &str, locale: &LocaleId) -> Result<SegmentationResult> {
        if text.is_empty() {
            return Ok(SegmentationResult {
                locale: locale.clone(),
                original: String::new(),
                segments: Vec::new(),
            });
        }

        let breaks = self.compute_break_offsets(text, locale)?;
        let segments = slice_spans(text, &breaks, self.options);

        Ok(SegmentationResult {
            locale: locale.clone(),
            original: text.to_string(),
            segments,
        })
    }

    fn merge(&self, segments: &[Segment]) -> Result<Segment> {
        merge_segments(segments)
    }

    fn split(&self, segment: &Segment, byte_offset: usize) -> Result<(Segment, Segment)> {
        split_segment_with_handles(
            segment,
            byte_offset,
            self.document.include_start_formatting,
            self.document.include_end_formatting,
            self.document.include_isolated_formatting,
        )
    }
}

fn compile_rule_block(rules: &[SrxRule]) -> Result<CompiledRuleBlock> {
    let mut break_rules = Vec::new();
    let mut no_break_rules: Vec<CompiledNoBreakRule> = Vec::new();

    // Coalesce consecutive AbbrevSet break="no" rules that share the exact same
    // fast AfterMatcher variant and have no intervening break="yes" rule.
    let mut pending_abbrev: Option<(usize, bool, AfterKey, HashSet<String>, AfterMatcher)> = None;

    for (local_idx, rule) in rules.iter().enumerate() {
        if rule.is_break {
            flush_pending_abbrev(&mut pending_abbrev, &mut no_break_rules);
            let matcher = BreakRuleMatcher::compile(
                rule.before_break.as_deref(),
                rule.after_break.as_deref(),
            )?;
            break_rules.push(CompiledBreakRule { local_idx, matcher });
        } else {
            let before = BeforeMatcher::compile(rule.before_break.as_deref())?;
            let after = AfterMatcher::compile(rule.after_break.as_deref())?;

            if let (
                BeforeMatcher::AbbrevSet {
                    case_insensitive,
                    words,
                },
                Some(after_key),
            ) = (&before, fast_after_key(&after))
            {
                let can_merge = pending_abbrev
                    .as_ref()
                    .is_some_and(|(_, ci, ak, _, _)| *ci == *case_insensitive && *ak == after_key);
                if can_merge {
                    if let Some((_, _, _, ref mut acc, _)) = pending_abbrev {
                        acc.extend(words.iter().cloned());
                    }
                    continue;
                }
                flush_pending_abbrev(&mut pending_abbrev, &mut no_break_rules);
                pending_abbrev = Some((
                    local_idx,
                    *case_insensitive,
                    after_key,
                    words.clone(),
                    after,
                ));
            } else {
                flush_pending_abbrev(&mut pending_abbrev, &mut no_break_rules);
                no_break_rules.push(CompiledNoBreakRule {
                    local_idx,
                    before,
                    after,
                });
            }
        }
    }
    flush_pending_abbrev(&mut pending_abbrev, &mut no_break_rules);

    Ok(CompiledRuleBlock {
        raw_len: rules.len(),
        break_rules,
        no_break_rules,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AfterKey {
    Always,
    Whitespace,
    WsThenNonUpper,
    WsThenNonLower,
    WsThenLower,
    WsThenUpper,
}

fn fast_after_key(m: &AfterMatcher) -> Option<AfterKey> {
    match m {
        AfterMatcher::Always => Some(AfterKey::Always),
        AfterMatcher::Whitespace => Some(AfterKey::Whitespace),
        AfterMatcher::WsThenNonUpper => Some(AfterKey::WsThenNonUpper),
        AfterMatcher::WsThenNonLower => Some(AfterKey::WsThenNonLower),
        AfterMatcher::WsThenLower => Some(AfterKey::WsThenLower),
        AfterMatcher::WsThenUpper => Some(AfterKey::WsThenUpper),
        AfterMatcher::Fast(_) | AfterMatcher::Fancy(_) => None,
    }
}

fn flush_pending_abbrev(
    pending: &mut Option<(usize, bool, AfterKey, HashSet<String>, AfterMatcher)>,
    out: &mut Vec<CompiledNoBreakRule>,
) {
    if let Some((local_idx, case_insensitive, _, words, after)) = pending.take() {
        out.push(CompiledNoBreakRule {
            local_idx,
            before: BeforeMatcher::AbbrevSet {
                case_insensitive,
                words,
            },
            after,
        });
    }
}

/// Evaluate candidate break rules and exception rules against `text`.
fn evaluate_breaks(text: &str, compiled: &CompiledLocaleRules, options: SrxOptions) -> Vec<usize> {
    let mut scratch: Vec<usize> = Vec::with_capacity(16);
    // (canon_pos, actual_pos, earliest_break_rule_idx)
    let mut candidates: Vec<(usize, usize, usize)> = Vec::with_capacity(16);

    for (base_offset, block) in &compiled.blocks {
        for br in &block.break_rules {
            scratch.clear();
            br.matcher.find_breaks(text, &mut scratch);
            let global_idx = *base_offset + br.local_idx;
            for &pos in &scratch {
                let canon = rewind_horizontal_ws(text, pos);
                if canon > 0 && canon < text.len() {
                    candidates.push((canon, pos, global_idx));
                }
            }
        }
    }

    if options.use_uax29_baseline {
        scratch.clear();
        uax29::sentence_breaks(text, &mut scratch);
        for &pos in &scratch {
            let canon = rewind_horizontal_ws(text, pos);
            if canon > 0 && canon < text.len() {
                candidates.push((canon, pos, usize::MAX));
            }
        }
    }

    if candidates.is_empty() {
        return Vec::new();
    }

    // Deduplicate by canonical boundary, preserving lowest (highest-priority) rule index.
    candidates.sort_unstable_by_key(|&(canon, _, prio)| (canon, prio));
    let mut deduped: Vec<(usize, usize, usize)> = Vec::with_capacity(candidates.len());
    for cand in candidates {
        if deduped.last().is_none_or(|last| last.0 != cand.0) {
            deduped.push(cand);
        }
    }

    // Filter out any candidate blocked by a higher-priority `break="no"` rule.
    let mut final_breaks: Vec<usize> = Vec::with_capacity(deduped.len());
    for (canon_pos, actual_pos, break_prio) in deduped {
        let ws_end = advance_horizontal_ws(text, canon_pos);
        let mut suppressed = false;

        'blocks: for (base_offset, block) in &compiled.blocks {
            if *base_offset >= break_prio {
                break;
            }
            for nb in &block.no_break_rules {
                if *base_offset + nb.local_idx >= break_prio {
                    break 'blocks;
                }
                if matches_no_break_at(text, nb, canon_pos)
                    || (actual_pos != canon_pos
                        && actual_pos < text.len()
                        && matches_no_break_at(text, nb, actual_pos))
                    || (ws_end != canon_pos
                        && ws_end != actual_pos
                        && ws_end < text.len()
                        && matches_no_break_at(text, nb, ws_end))
                {
                    suppressed = true;
                    break 'blocks;
                }
            }
        }

        if !suppressed {
            final_breaks.push(actual_pos);
        }
    }

    final_breaks.sort_unstable();
    final_breaks.dedup();
    final_breaks
}

#[inline]
fn matches_no_break_at(text: &str, nb: &CompiledNoBreakRule, pos: usize) -> bool {
    let prefix = &text[..pos];
    let suffix = &text[pos..];
    match nb.before {
        BeforeMatcher::AbbrevSet { .. } => {
            if !nb.before.matches_end(prefix) {
                return false;
            }
            nb.after.matches_start(suffix)
        }
        _ => {
            if !nb.after.matches_start(suffix) {
                return false;
            }
            nb.before.matches_end(prefix)
        }
    }
}

#[inline]
fn is_horizontal_ws(c: char) -> bool {
    c == ' '
        || c == '\t'
        || matches!(
            c as u32,
            0x00A0 | 0x1680 | 0x2000..=0x200A | 0x202F | 0x205F | 0x3000
        )
}

#[inline]
fn rewind_horizontal_ws(text: &str, mut pos: usize) -> usize {
    while pos > 0 {
        let Some(ch) = text[..pos].chars().next_back() else {
            break;
        };
        if is_horizontal_ws(ch) {
            pos -= ch.len_utf8();
        } else {
            break;
        }
    }
    pos
}

#[inline]
fn advance_horizontal_ws(text: &str, mut pos: usize) -> usize {
    while pos < text.len() {
        let Some(ch) = text[pos..].chars().next() else {
            break;
        };
        if is_horizontal_ws(ch) {
            pos += ch.len_utf8();
        } else {
            break;
        }
    }
    pos
}

/// Slice `text` at `breaks` into lossless `SegmentedSpan`s respecting whitespace trimming.
fn slice_spans(text: &str, breaks: &[usize], options: SrxOptions) -> Vec<SegmentedSpan> {
    let mut spans: Vec<SegmentedSpan> = Vec::with_capacity(breaks.len() + 1);
    let mut start = 0usize;

    for &brk in breaks.iter().chain(std::iter::once(&text.len())) {
        if brk <= start || brk > text.len() {
            continue;
        }
        let raw = &text[start..brk];
        let lead_len = if options.trim_leading_ws {
            raw.len() - raw.trim_start().len()
        } else {
            0
        };
        let after_lead = &raw[lead_len..];
        let trimmed = if options.trim_trailing_ws {
            after_lead.trim_end()
        } else {
            after_lead
        };

        if trimmed.is_empty() {
            // Preserve whitespace-only chunks on the preceding segment if present.
            if let Some(prev) = spans.last_mut() {
                prev.trailing_ws.push_str(raw);
            }
        } else {
            let seg_start = start + lead_len;
            let seg_end = seg_start + trimmed.len();
            spans.push(SegmentedSpan {
                text: trimmed.to_string(),
                start_byte: seg_start,
                end_byte: seg_end,
                leading_ws: raw[..lead_len].to_string(),
                trailing_ws: raw[lead_len + trimmed.len()..].to_string(),
            });
        }
        start = brk;
    }

    spans
}
