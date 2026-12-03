//! Bilingual corpus sentence aligner combining Gale-Church (1993) statistical length alignment
//! with anchor-word, number, placeholder, and cognate matching to produce TMX-ready [`TmUnit`] pairs.
//!
//! Supports `1:1`, `1:2`, `2:1`, `2:2`, `1:0`, and `0:1` alignment beads with calibrated
//! confidence scores and automatic ICE `prev_context` / `next_context` chaining.

use std::collections::{BTreeMap, BTreeSet};

use bifolio_core::{LocaleId, MatchOrigin, Result, RichText, TmUnit};
use serde::{Deserialize, Serialize};

/// Alignment bead cardinality between source and target sentence sequences.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlignmentBead {
    /// 1 source sentence aligned to 1 target sentence.
    OneToOne,
    /// 1 source sentence split into 2 target sentences.
    OneToTwo,
    /// 2 source sentences merged into 1 target sentence.
    TwoToOne,
    /// 2 source sentences aligned to 2 target sentences.
    TwoToTwo,
    /// 1 source sentence with no corresponding target sentence (deletion).
    OneToZero,
    /// 1 target sentence with no corresponding source sentence (insertion).
    ZeroToOne,
}

impl AlignmentBead {
    /// Canonical string label (e.g. `"1:1"`, `"1:2"`, `"2:1"`, `"2:2"`).
    pub fn label(&self) -> &'static str {
        match self {
            Self::OneToOne => "1:1",
            Self::OneToTwo => "1:2",
            Self::TwoToOne => "2:1",
            Self::TwoToTwo => "2:2",
            Self::OneToZero => "1:0",
            Self::ZeroToOne => "0:1",
        }
    }

    /// Source and target sentence step counts `(ds, dt)`.
    pub fn step(&self) -> (usize, usize) {
        match self {
            Self::OneToOne => (1, 1),
            Self::OneToTwo => (1, 2),
            Self::TwoToOne => (2, 1),
            Self::TwoToTwo => (2, 2),
            Self::OneToZero => (1, 0),
            Self::ZeroToOne => (0, 1),
        }
    }

    /// Gale-Church (1993) empirical prior probability for this bead type.
    pub fn prior_prob(&self) -> f64 {
        match self {
            Self::OneToOne => 0.89,
            Self::OneToTwo | Self::TwoToOne => 0.089,
            Self::TwoToTwo => 0.011,
            Self::OneToZero | Self::ZeroToOne => 0.0099,
        }
    }
}

/// Configuration for the Gale-Church + anchor/cognate sentence aligner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AlignConfig {
    /// Optional explicit target/source character-length expansion ratio `c`.
    /// When `None`, estimated from corpus lengths blended with locale-pair priors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_ratio: Option<f64>,
    /// Variance parameter `s^2` from Gale & Church (1993), default `6.8`.
    pub variance: f64,
    /// Minimum confidence `[0.0, 1.0]` required to emit a pair into `tm_units`.
    pub min_confidence: f64,
    /// Enable number, placeholder, acronym, and cognate anchor scoring.
    pub use_anchors: bool,
    /// Weight multiplier for anchor/cognate rewards (default `1.0`).
    pub anchor_weight: f64,
    /// Optional bilingual glossary/anchor pairs `(source_term, target_term)` that boost alignment.
    #[serde(default)]
    pub anchor_pairs: Vec<(String, String)>,
    /// Allow `1:0` and `0:1` omission/insertion beads.
    pub allow_insertions_deletions: bool,
    /// Allow `2:2` beads.
    pub allow_two_to_two: bool,
    /// Optional domain tag stamped onto emitted `TmUnit`s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    /// Optional project identifier stamped onto emitted `TmUnit`s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// Separator used when joining multiple sentences inside `1:2` / `2:1` / `2:2` beads.
    pub join_separator: String,
}

impl Default for AlignConfig {
    fn default() -> Self {
        Self {
            length_ratio: None,
            variance: 6.8,
            min_confidence: 0.25,
            use_anchors: true,
            anchor_weight: 1.0,
            anchor_pairs: Vec::new(),
            allow_insertions_deletions: true,
            allow_two_to_two: true,
            domain: None,
            project: None,
            join_separator: " ".to_string(),
        }
    }
}

/// Single aligned source/target sentence bead with confidence score and matched anchors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AlignedPair {
    pub source_indices: Vec<usize>,
    pub target_indices: Vec<usize>,
    pub bead: AlignmentBead,
    pub source_text: String,
    pub target_text: String,
    /// Calibrated confidence score in `[0.0, 1.0]`.
    pub confidence: f64,
    /// Raw Gale-Church + anchor alignment cost (lower is better).
    pub cost: f64,
    /// Numbers, placeholders, acronyms, glossary terms, or cognates matched across this pair.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub matched_anchors: Vec<String>,
}

/// Breakdown of bead counts produced by an alignment run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BeadCounts {
    pub one_to_one: usize,
    pub one_to_two: usize,
    pub two_to_one: usize,
    pub two_to_two: usize,
    pub one_to_zero: usize,
    pub zero_to_one: usize,
}

/// Complete outcome of bilingual corpus alignment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AlignmentResult {
    pub source_locale: LocaleId,
    pub target_locale: LocaleId,
    pub estimated_length_ratio: f64,
    pub pairs: Vec<AlignedPair>,
    pub tm_units: Vec<TmUnit>,
    pub bead_counts: BeadCounts,
    pub mean_confidence: f64,
}

/// Align two parallel monolingual texts by splitting each into sentences and running
/// Gale-Church + anchor/cognate alignment.
pub fn align_parallel_texts(
    source_text: &str,
    target_text: &str,
    source_locale: &LocaleId,
    target_locale: &LocaleId,
    config: &AlignConfig,
) -> Result<AlignmentResult> {
    let src_sents = split_sentences(source_text);
    let trg_sents = split_sentences(target_text);
    let src_refs: Vec<&str> = src_sents.iter().map(String::as_str).collect();
    let trg_refs: Vec<&str> = trg_sents.iter().map(String::as_str).collect();
    align_sentences(&src_refs, &trg_refs, source_locale, target_locale, config)
}

/// Align pre-segmented source and target sentence slices using Gale-Church DP + anchor/cognate
/// scoring, returning both detailed [`AlignedPair`]s and TMX-ready [`TmUnit`]s.
pub fn align_sentences(
    source_sentences: &[&str],
    target_sentences: &[&str],
    source_locale: &LocaleId,
    target_locale: &LocaleId,
    config: &AlignConfig,
) -> Result<AlignmentResult> {
    let n = source_sentences.len();
    let m = target_sentences.len();

    let ratio = resolve_length_ratio(
        source_sentences,
        target_sentences,
        source_locale,
        target_locale,
        config,
    );

    if n == 0 && m == 0 {
        return Ok(AlignmentResult {
            source_locale: source_locale.clone(),
            target_locale: target_locale.clone(),
            estimated_length_ratio: ratio,
            pairs: Vec::new(),
            tm_units: Vec::new(),
            bead_counts: BeadCounts::default(),
            mean_confidence: 1.0,
        });
    }

    // Pre-extract anchor features per sentence for fast DP evaluation.
    let src_features: Vec<SentenceFeatures> = source_sentences
        .iter()
        .map(|s| SentenceFeatures::extract(s))
        .collect();
    let trg_features: Vec<SentenceFeatures> = target_sentences
        .iter()
        .map(|s| SentenceFeatures::extract(s))
        .collect();

    let mut allowed_beads = vec![
        AlignmentBead::OneToOne,
        AlignmentBead::OneToTwo,
        AlignmentBead::TwoToOne,
    ];
    if config.allow_two_to_two {
        allowed_beads.push(AlignmentBead::TwoToTwo);
    }
    if config.allow_insertions_deletions {
        allowed_beads.push(AlignmentBead::OneToZero);
        allowed_beads.push(AlignmentBead::ZeroToOne);
    }

    // Banded dynamic programming table.
    let inf = f64::INFINITY;
    let band_half = (n as isize - m as isize).unsigned_abs() + 32;
    let mut dp = vec![vec![inf; m + 1]; n + 1];
    let mut back: Vec<Vec<Option<AlignmentBead>>> = vec![vec![None; m + 1]; n + 1];
    dp[0][0] = 0.0;

    let slope = if n > 0 { m as f64 / n as f64 } else { 1.0 };

    for i in 0..=n {
        let center_j = (i as f64 * slope).round() as usize;
        let j_min = center_j.saturating_sub(band_half);
        let j_max = (center_j + band_half).min(m);

        for j in j_min..=j_max {
            let cur_cost = dp[i][j];
            if !cur_cost.is_finite() {
                continue;
            }
            for &bead in &allowed_beads {
                let (ds, dt) = bead.step();
                let ni = i + ds;
                let nj = j + dt;
                if ni > n || nj > m {
                    continue;
                }
                let (step_cost, _) = score_bead(
                    &src_features[i..ni],
                    &trg_features[j..nj],
                    bead,
                    ratio,
                    config,
                );
                let cand = cur_cost + step_cost;
                if cand < dp[ni][nj] {
                    dp[ni][nj] = cand;
                    back[ni][nj] = Some(bead);
                }
            }
        }
    }

    // Backtrack optimal path from (n, m) to (0, 0).
    let mut path: Vec<(usize, usize, AlignmentBead)> = Vec::new();
    let mut ci = n;
    let mut cj = m;

    // Fallback in degenerate edge cases where band didn't reach (n, m)
    if back[ci][cj].is_none() && (ci > 0 || cj > 0) {
        while ci > 0 && cj > 0 {
            path.push((ci - 1, cj - 1, AlignmentBead::OneToOne));
            ci -= 1;
            cj -= 1;
        }
        while ci > 0 {
            path.push((ci - 1, cj, AlignmentBead::OneToZero));
            ci -= 1;
        }
        while cj > 0 {
            path.push((ci, cj - 1, AlignmentBead::ZeroToOne));
            cj -= 1;
        }
    } else {
        while ci > 0 || cj > 0 {
            let Some(bead) = back[ci][cj] else {
                break;
            };
            let (ds, dt) = bead.step();
            let pi = ci - ds;
            let pj = cj - dt;
            path.push((pi, pj, bead));
            ci = pi;
            cj = pj;
        }
    }
    path.reverse();

    let mut pairs = Vec::with_capacity(path.len());
    let mut bead_counts = BeadCounts::default();

    for (si, ti, bead) in path {
        let (ds, dt) = bead.step();
        let src_indices: Vec<usize> = (si..si + ds).collect();
        let trg_indices: Vec<usize> = (ti..ti + dt).collect();
        let src_text = source_sentences[si..si + ds].join(&config.join_separator);
        let trg_text = target_sentences[ti..ti + dt].join(&config.join_separator);

        let (cost, matched_anchors) = score_bead(
            &src_features[si..si + ds],
            &trg_features[ti..ti + dt],
            bead,
            ratio,
            config,
        );
        let confidence = cost_to_confidence(cost, bead, matched_anchors.len());

        match bead {
            AlignmentBead::OneToOne => bead_counts.one_to_one += 1,
            AlignmentBead::OneToTwo => bead_counts.one_to_two += 1,
            AlignmentBead::TwoToOne => bead_counts.two_to_one += 1,
            AlignmentBead::TwoToTwo => bead_counts.two_to_two += 1,
            AlignmentBead::OneToZero => bead_counts.one_to_zero += 1,
            AlignmentBead::ZeroToOne => bead_counts.zero_to_one += 1,
        }

        pairs.push(AlignedPair {
            source_indices: src_indices,
            target_indices: trg_indices,
            bead,
            source_text: src_text,
            target_text: trg_text,
            confidence,
            cost,
            matched_anchors,
        });
    }

    let mean_confidence = if pairs.is_empty() {
        1.0
    } else {
        pairs.iter().map(|p| p.confidence).sum::<f64>() / pairs.len() as f64
    };

    // Build TMX-ready TmUnits for valid bilingual pairs meeting min_confidence.
    let eligible: Vec<(usize, &AlignedPair)> = pairs
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            !matches!(p.bead, AlignmentBead::OneToZero | AlignmentBead::ZeroToOne)
                && !p.source_text.trim().is_empty()
                && !p.target_text.trim().is_empty()
                && p.confidence >= config.min_confidence
        })
        .collect();

    let mut tm_units = Vec::with_capacity(eligible.len());
    for (pos, (pair_idx, pair)) in eligible.iter().enumerate() {
        let prev_context = if pos > 0 {
            Some(eligible[pos - 1].1.source_text.clone())
        } else {
            None
        };
        let next_context = if pos + 1 < eligible.len() {
            Some(eligible[pos + 1].1.source_text.clone())
        } else {
            None
        };

        let mut metadata = BTreeMap::new();
        metadata.insert("align_bead".to_string(), pair.bead.label().to_string());
        metadata.insert(
            "align_confidence".to_string(),
            format!("{:.4}", pair.confidence),
        );
        if !pair.matched_anchors.is_empty() {
            metadata.insert("align_anchors".to_string(), pair.matched_anchors.join(","));
        }

        tm_units.push(TmUnit {
            id: format!("align-{}", pair_idx + 1),
            source_locale: source_locale.clone(),
            target_locale: target_locale.clone(),
            source: RichText::plain(pair.source_text.clone()),
            target: RichText::plain(pair.target_text.clone()),
            prev_context,
            next_context,
            key_context: None,
            origin: MatchOrigin::Migrated,
            domain: config.domain.clone(),
            project: config.project.clone(),
            created_by: Some("bifolio-align".to_string()),
            created_at: None,
            updated_by: None,
            updated_at: None,
            usage_count: 0,
            metadata,
        });
    }

    Ok(AlignmentResult {
        source_locale: source_locale.clone(),
        target_locale: target_locale.clone(),
        estimated_length_ratio: ratio,
        pairs,
        tm_units,
        bead_counts,
        mean_confidence,
    })
}

/// Estimate or resolve the target/source character-length ratio `c`.
fn resolve_length_ratio(
    src: &[&str],
    trg: &[&str],
    src_locale: &LocaleId,
    trg_locale: &LocaleId,
    config: &AlignConfig,
) -> f64 {
    if let Some(explicit) = config.length_ratio
        && explicit > 0.05
    {
        return explicit;
    }

    let prior = locale_pair_length_prior(src_locale, trg_locale);
    let src_chars: usize = src.iter().map(|s| content_char_len(s)).sum();
    let trg_chars: usize = trg.iter().map(|s| content_char_len(s)).sum();

    if src_chars == 0 || trg_chars == 0 {
        return prior;
    }

    let empirical = (trg_chars as f64 / src_chars as f64).clamp(0.30, 3.0);
    // Smooth empirical ratio with prior for very short inputs.
    let weight = (src_chars as f64 / (src_chars as f64 + 200.0)).clamp(0.25, 0.95);
    weight * empirical + (1.0 - weight) * prior
}

/// Empirical target/source character length priors for common language pairs.
fn locale_pair_length_prior(src: &LocaleId, trg: &LocaleId) -> f64 {
    match (src.language.as_str(), trg.language.as_str()) {
        ("en", "fr") => 1.12,
        ("fr", "en") => 0.89,
        ("en", "de") => 1.15,
        ("de", "en") => 0.87,
        ("en", "es") | ("en", "it") | ("en", "pt") => 1.10,
        ("es", "en") | ("it", "en") | ("pt", "en") => 0.91,
        ("en", "ja") => 0.48,
        ("ja", "en") => 2.08,
        ("en", "zh") => 0.38,
        ("zh", "en") => 2.55,
        ("en", "ko") => 0.55,
        ("ko", "en") => 1.80,
        ("en", "ru") | ("en", "pl") | ("en", "uk") => 1.08,
        ("en", "ar") | ("en", "he") => 0.92,
        _ => 1.0,
    }
}

fn content_char_len(s: &str) -> usize {
    s.chars().filter(|c| !c.is_whitespace()).count()
}

/// Precomputed lexical & anchor features for one sentence.
#[derive(Debug, Clone)]
struct SentenceFeatures {
    char_len: usize,
    raw_lower: String,
    numbers: BTreeSet<String>,
    placeholders: BTreeSet<String>,
    acronyms: BTreeSet<String>,
    /// Folded lowercase words (len >= 4) used for cognate similarity.
    cognate_words: Vec<String>,
    /// Terminal punctuation marker (`.`, `?`, `!`, `:`).
    end_punct: Option<char>,
}

impl SentenceFeatures {
    fn extract(text: &str) -> Self {
        let char_len = content_char_len(text);
        let raw_lower = text.to_lowercase();
        let numbers = extract_numbers(text);
        let placeholders = extract_placeholders_fast(text);
        let acronyms = extract_acronyms(text);
        let cognate_words = extract_cognate_words(text);
        let end_punct = text
            .trim_end()
            .chars()
            .rev()
            .find(|c| matches!(c, '.' | '?' | '!' | ':' | '。' | '？' | '！'))
            .map(|c| match c {
                '。' => '.',
                '？' => '?',
                '！' => '!',
                other => other,
            });
        Self {
            char_len,
            raw_lower,
            numbers,
            placeholders,
            acronyms,
            cognate_words,
            end_punct,
        }
    }
}

fn score_bead(
    src_slice: &[SentenceFeatures],
    trg_slice: &[SentenceFeatures],
    bead: AlignmentBead,
    ratio: f64,
    config: &AlignConfig,
) -> (f64, Vec<String>) {
    let l1: usize = src_slice.iter().map(|f| f.char_len).sum();
    let l2: usize = trg_slice.iter().map(|f| f.char_len).sum();
    let (ds, dt) = bead.step();

    let prior_penalty = -bead.prior_prob().ln();
    // Additive per-sentence baseline ensures merging two clean 1:1 beads into 2:2 never
    // artificially lowers cost via lower-bound clamping.
    let step_baseline = 0.5 * ((ds + dt) as f64 / 2.0);

    // Insertion / deletion beads have no cross-lingual length comparison.
    if l1 == 0 || l2 == 0 {
        let len_penalty = ((l1.max(l2)) as f64 * 0.03).min(4.0);
        return (prior_penalty + step_baseline + len_penalty, Vec::new());
    }

    let length_cost = gale_church_distance(l1 as f64, l2 as f64, ratio, config.variance);
    let mut lexical_cost = length_cost;
    let mut matched_anchors = Vec::new();

    if config.use_anchors {
        let (anchor_delta, anchors) = compute_anchor_delta(src_slice, trg_slice, config);
        // Apply anchor reward/penalty to the length/lexical evidence without erasing the bead prior.
        lexical_cost = (lexical_cost + anchor_delta * config.anchor_weight).max(0.0);
        matched_anchors = anchors;
    }

    // Small punctuation alignment adjustment for `?` and `!`.
    if let (Some(sf), Some(tf)) = (src_slice.last(), trg_slice.last())
        && matches!(sf.end_punct, Some('?') | Some('!'))
    {
        if sf.end_punct == tf.end_punct {
            lexical_cost = (lexical_cost - 0.30).max(0.0);
        } else if tf.end_punct.is_some() {
            lexical_cost += 0.35;
        }
    }

    (
        prior_penalty + step_baseline + lexical_cost,
        matched_anchors,
    )
}

/// Core Gale-Church (1993) negative log-likelihood length distance `-ln(2 * (1 - Phi(|delta|)))`.
pub fn gale_church_distance(l1: f64, l2: f64, ratio: f64, variance: f64) -> f64 {
    if l1 <= 0.0 && l2 <= 0.0 {
        return 0.0;
    }
    let mean = ((l1 + l2 / ratio) / 2.0).max(1.0);
    let z = (l2 - l1 * ratio).abs() / (mean * variance).sqrt();
    let p = erfc_approx(z / std::f64::consts::SQRT_2).clamp(1e-12, 1.0);
    -p.ln()
}

/// Complementary error function `erfc(x)` using Abramowitz & Stegun formula 7.1.26 (error < 1.5e-7).
fn erfc_approx(x: f64) -> f64 {
    let z = x.abs();
    let t = 1.0 / (1.0 + 0.5 * z);
    let poly = -1.26551223
        + t * (1.00002368
            + t * (0.37409196
                + t * (0.09678418
                    + t * (-0.18628806
                        + t * (0.27886807
                            + t * (-1.13520398
                                + t * (1.48851587 + t * (-0.82215223 + t * 0.17087277))))))));
    let ans = t * (-z * z + poly).exp();
    if x >= 0.0 { ans } else { 2.0 - ans }
}

fn compute_anchor_delta(
    src_slice: &[SentenceFeatures],
    trg_slice: &[SentenceFeatures],
    config: &AlignConfig,
) -> (f64, Vec<String>) {
    let mut src_nums = BTreeSet::new();
    let mut trg_nums = BTreeSet::new();
    let mut src_phs = BTreeSet::new();
    let mut trg_phs = BTreeSet::new();
    let mut src_acros = BTreeSet::new();
    let mut trg_acros = BTreeSet::new();
    let mut src_words: Vec<&str> = Vec::new();
    let mut trg_words: Vec<&str> = Vec::new();

    for f in src_slice {
        src_nums.extend(f.numbers.iter().cloned());
        src_phs.extend(f.placeholders.iter().cloned());
        src_acros.extend(f.acronyms.iter().cloned());
        src_words.extend(f.cognate_words.iter().map(String::as_str));
    }
    for f in trg_slice {
        trg_nums.extend(f.numbers.iter().cloned());
        trg_phs.extend(f.placeholders.iter().cloned());
        trg_acros.extend(f.acronyms.iter().cloned());
        trg_words.extend(f.cognate_words.iter().map(String::as_str));
    }

    let mut delta = 0.0f64;
    let mut matched = Vec::new();

    // 1. Numeric anchors.
    let mut num_matches = 0usize;
    for num in &src_nums {
        if trg_nums.contains(num) {
            num_matches += 1;
            matched.push(format!("num:{num}"));
        }
    }
    let num_unmatched = (src_nums.len() + trg_nums.len()).saturating_sub(2 * num_matches);
    delta -= (num_matches as f64 * 1.15).min(3.45);
    delta += (num_unmatched as f64 * 0.65).min(2.6);

    // 2. Placeholder anchors.
    let mut ph_matches = 0usize;
    for ph in &src_phs {
        if trg_phs.contains(ph) {
            ph_matches += 1;
            matched.push(format!("ph:{ph}"));
        }
    }
    let ph_unmatched = (src_phs.len() + trg_phs.len()).saturating_sub(2 * ph_matches);
    delta -= (ph_matches as f64 * 1.4).min(4.2);
    delta += (ph_unmatched as f64 * 0.8).min(2.4);

    // 3. Uppercase acronyms / identifiers.
    let mut acro_matches = 0usize;
    for a in &src_acros {
        if trg_acros.contains(a) {
            acro_matches += 1;
            matched.push(format!("acr:{a}"));
        }
    }
    delta -= (acro_matches as f64 * 0.75).min(2.25);

    // 4. Explicit bilingual anchor-word pairs (e.g. glossary).
    if !config.anchor_pairs.is_empty() {
        let mut pair_hits = 0usize;
        for (sa, ta) in &config.anchor_pairs {
            let sa_l = sa.to_lowercase();
            let ta_l = ta.to_lowercase();
            let in_src = src_slice.iter().any(|f| f.raw_lower.contains(&sa_l));
            let in_trg = trg_slice.iter().any(|f| f.raw_lower.contains(&ta_l));
            if in_src && in_trg {
                pair_hits += 1;
                matched.push(format!("lex:{sa}={ta}"));
            }
        }
        delta -= (pair_hits as f64 * 1.1).min(3.3);
    }

    // 5. Latin-script cognate overlap (prefix + character trigram Dice similarity).
    let (cognate_ratio, sample_cognates) = compute_cognate_score(&src_words, &trg_words);
    if cognate_ratio > 0.0 {
        delta -= (cognate_ratio * 1.6).min(1.8);
        for c in sample_cognates.into_iter().take(3) {
            matched.push(format!("cog:{c}"));
        }
    }

    (delta, matched)
}

fn cost_to_confidence(cost: f64, bead: AlignmentBead, anchor_hits: usize) -> f64 {
    if matches!(bead, AlignmentBead::OneToZero | AlignmentBead::ZeroToOne) {
        return 0.0;
    }
    let base = (-cost / 4.2).exp();
    let boost = (anchor_hits as f64 * 0.04).min(0.15);
    (base + boost).clamp(0.01, 1.0)
}

fn extract_numbers(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() || ((ch == '.' || ch == ',') && !cur.is_empty()) {
            cur.push(ch);
        } else if !cur.is_empty() {
            let cleaned = cur.trim_matches(|c| c == '.' || c == ',').replace(',', ".");
            if cleaned.chars().any(|c| c.is_ascii_digit()) {
                out.insert(cleaned);
            }
            cur.clear();
        }
    }
    if !cur.is_empty() {
        let cleaned = cur.trim_matches(|c| c == '.' || c == ',').replace(',', ".");
        if cleaned.chars().any(|c| c.is_ascii_digit()) {
            out.insert(cleaned);
        }
    }
    out
}

fn extract_placeholders_fast(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            if let Some(rel_end) = text[i..].find('}') {
                let candidate = &text[i..=i + rel_end];
                if candidate.len() <= 32 && !candidate.contains(' ') {
                    out.insert(candidate.to_string());
                }
                i += rel_end + 1;
                continue;
            }
        } else if bytes[i] == b'%' && i + 1 < bytes.len() {
            let next = bytes[i + 1];
            if matches!(next, b's' | b'd' | b'f' | b'@' | b'1'..=b'9') {
                let mut end = i + 2;
                while end < bytes.len()
                    && (bytes[end].is_ascii_alphanumeric()
                        || bytes[end] == b'$'
                        || bytes[end] == b'.')
                {
                    let c = bytes[end];
                    end += 1;
                    if matches!(c, b's' | b'd' | b'f' | b'@' | b'u' | b'i') {
                        break;
                    }
                }
                out.insert(text[i..end].to_string());
                i = end;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn extract_acronyms(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for raw in text.split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_') {
        if raw.len() >= 2
            && raw.len() <= 16
            && raw.chars().filter(|c| c.is_ascii_uppercase()).count() >= 2
            && raw.chars().any(|c| c.is_ascii_alphabetic())
        {
            out.insert(raw.to_string());
        }
    }
    out
}

fn extract_cognate_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_alphabetic() {
            fold_latin_char(ch, &mut cur);
        } else if !cur.is_empty() {
            if cur.len() >= 4 {
                words.push(std::mem::take(&mut cur));
            } else {
                cur.clear();
            }
        }
    }
    if cur.len() >= 4 {
        words.push(cur);
    }
    words
}

fn fold_latin_char(ch: char, out: &mut String) {
    match ch.to_lowercase().next().unwrap_or(ch) {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => out.push('a'),
        'ç' => out.push('c'),
        'è' | 'é' | 'ê' | 'ë' => out.push('e'),
        'ì' | 'í' | 'î' | 'ï' => out.push('i'),
        'ñ' => out.push('n'),
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => out.push('o'),
        'ù' | 'ú' | 'û' | 'ü' => out.push('u'),
        'ý' | 'ÿ' => out.push('y'),
        'ß' => out.push_str("ss"),
        'œ' => out.push_str("oe"),
        'æ' => out.push_str("ae"),
        c if c.is_ascii_alphabetic() => out.push(c),
        _ => {}
    }
}

fn compute_cognate_score(src_words: &[&str], trg_words: &[&str]) -> (f64, Vec<String>) {
    if src_words.is_empty() || trg_words.is_empty() {
        return (0.0, Vec::new());
    }

    let mut matched = 0usize;
    let mut samples = Vec::new();

    for &sw in src_words {
        let mut best_sim = 0.0f64;
        let mut best_tw = "";
        for &tw in trg_words {
            let sim = word_cognate_similarity(sw, tw);
            if sim > best_sim {
                best_sim = sim;
                best_tw = tw;
            }
        }
        if best_sim >= 0.65 {
            matched += 1;
            if samples.len() < 4 {
                samples.push(format!("{sw}~{best_tw}"));
            }
        }
    }

    let denom = src_words.len().max(trg_words.len()) as f64;
    (matched as f64 / denom, samples)
}

fn word_cognate_similarity(a: &str, b: &str) -> f64 {
    if a == b {
        return 1.0;
    }
    let min_len = a.len().min(b.len());
    let max_len = a.len().max(b.len());
    if min_len < 4 || (max_len as f64 / min_len as f64) > 1.75 {
        return 0.0;
    }
    // Fast first-letter / phonetic prefix gate (c/k equivalence for EN-DE e.g. config/Konfig).
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let first_ok = ab[0] == bb[0]
        || matches!(
            (ab[0], bb[0]),
            (b'c', b'k') | (b'k', b'c') | (b'c', b'z') | (b'z', b'c')
        );
    if !first_ok {
        return 0.0;
    }
    // Character trigram Dice coefficient.
    let mut a_tris: BTreeSet<&[u8]> = BTreeSet::new();
    for w in ab.windows(3) {
        a_tris.insert(w);
    }
    let mut b_tris: BTreeSet<&[u8]> = BTreeSet::new();
    for w in bb.windows(3) {
        b_tris.insert(w);
    }
    let inter = a_tris.intersection(&b_tris).count();
    let total = a_tris.len() + b_tris.len();
    if total == 0 {
        0.0
    } else {
        (2 * inter) as f64 / total as f64
    }
}

/// Lightweight abbreviation-aware sentence splitter for parallel document alignment.
pub fn split_sentences(text: &str) -> Vec<String> {
    const ABBREVIATIONS: &[&str] = &[
        "mr", "mrs", "ms", "dr", "prof", "sr", "jr", "st", "vs", "etc", "fig", "no", "nr", "e.g",
        "i.e", "z.b", "d.h", "u.a", "mme", "mlle", "inc", "ltd", "corp", "vol",
    ];

    let mut sentences = Vec::new();
    for raw_para in text.split('\n') {
        let para = raw_para.trim();
        if para.is_empty() {
            continue;
        }
        let chars: Vec<char> = para.chars().collect();
        let mut start = 0usize;
        let mut i = 0usize;
        while i < chars.len() {
            let c = chars[i];
            let is_term = matches!(c, '.' | '!' | '?' | '。' | '！' | '？');
            if is_term {
                // Skip ellipsis or consecutive terminal marks.
                let mut end = i + 1;
                while end < chars.len()
                    && matches!(chars[end], '.' | '!' | '?' | '"' | '\'' | ')' | '»' | '”')
                {
                    end += 1;
                }
                let at_end = end >= chars.len();
                let next_is_space = !at_end && chars[end].is_whitespace();
                let next_non_ws = chars[end..].iter().find(|ch| !ch.is_whitespace()).copied();

                // Guard against decimal numbers like `3.14` and known abbreviations.
                let prev_digit = i > 0 && chars[i - 1].is_ascii_digit();
                let next_digit = i + 1 < chars.len() && chars[i + 1].is_ascii_digit();
                let is_decimal = c == '.' && prev_digit && next_digit;

                let is_abbr = if c == '.' && !is_decimal {
                    let prefix: String = chars[start..i].iter().collect();
                    let last_tok = prefix
                        .split_whitespace()
                        .next_back()
                        .unwrap_or("")
                        .trim_matches(|ch: char| !ch.is_alphabetic() && ch != '.')
                        .to_ascii_lowercase();
                    ABBREVIATIONS.contains(&last_tok.as_str())
                } else {
                    false
                };

                let next_starts_sentence = matches!(c, '。' | '！' | '？')
                    || at_end
                    || (next_is_space
                        && next_non_ws.is_some_and(|nc| {
                            nc.is_uppercase()
                                || nc.is_ascii_digit()
                                || matches!(nc, '"' | '\'' | '«' | '„' | '“' | '(' | '[' | '-')
                        }));

                if !is_decimal && !is_abbr && next_starts_sentence {
                    let seg: String = chars[start..end].iter().collect();
                    let trimmed = seg.trim();
                    if !trimmed.is_empty() {
                        sentences.push(trimmed.to_string());
                    }
                    start = end;
                    while start < chars.len() && chars[start].is_whitespace() {
                        start += 1;
                    }
                    i = start;
                    continue;
                }
            }
            i += 1;
        }
        if start < chars.len() {
            let tail: String = chars[start..].iter().collect();
            let trimmed = tail.trim();
            if !trimmed.is_empty() {
                sentences.push(trimmed.to_string());
            }
        }
    }
    sentences
}
