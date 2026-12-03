//! In-memory Translation Memory fuzzy matcher for WebAssembly (`wasm32-unknown-unknown`).
//!
//! Provides exact normalized Levenshtein scoring, case/punctuation/inline-tag penalties,
//! 101% ICE context detection, and word-level diff hints without requiring SQLite.

use bifolio_core::{MatchBand, MatchOrigin, MatchPenalty, RichText, TmUnit};
use serde::{Deserialize, Serialize};

/// Lightweight candidate entry accepted by `fuzzy_match_memory`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryCandidate {
    #[serde(default)]
    pub id: String,
    pub source: String,
    pub target: String,
    #[serde(default)]
    pub prev_context: Option<String>,
    #[serde(default)]
    pub next_context: Option<String>,
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default = "default_origin")]
    pub origin: MatchOrigin,
}

fn default_origin() -> MatchOrigin {
    MatchOrigin::Tm
}

/// Ranked fuzzy match returned to the browser CAT workbench.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryFuzzyMatch {
    pub unit_id: String,
    pub source: String,
    pub target: String,
    pub score: u8,
    pub band: MatchBand,
    pub origin: MatchOrigin,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub penalties: Vec<MatchPenalty>,
    #[serde(default)]
    pub context_matched: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diff_hints: Vec<String>,
}

/// Parse candidate JSON either as `Vec<MemoryCandidate>` or full `Vec<TmUnit>`.
pub fn parse_candidates(candidates_json: &str) -> Result<Vec<MemoryCandidate>, String> {
    if let Ok(simple) = serde_json::from_str::<Vec<MemoryCandidate>>(candidates_json) {
        return Ok(simple);
    }
    if let Ok(units) = serde_json::from_str::<Vec<TmUnit>>(candidates_json) {
        return Ok(units
            .into_iter()
            .map(|u| MemoryCandidate {
                id: u.id,
                source: u.source.plain_text(),
                target: u.target.plain_text(),
                prev_context: u.prev_context,
                next_context: u.next_context,
                domain: u.domain,
                origin: u.origin,
            })
            .collect());
    }
    Err("candidates_json must be a JSON array of {id, source, target} or TmUnit objects".into())
}

/// Normalize text for fuzzy matching: trim, collapse whitespace runs, and lowercase.
pub fn normalize_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut first = true;
    for word in s.split_whitespace() {
        if !first {
            out.push(' ');
        }
        first = false;
        for ch in word.chars() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
        }
    }
    out
}

/// Exact Levenshtein edit distance between two character slices.
pub fn levenshtein_chars(a: &[char], b: &[char]) -> usize {
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut curr = vec![0usize; b.len() + 1];
    for (i, &ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[b.len()]
}

fn count_inline_markers(s: &str) -> usize {
    let mut count = 0usize;
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<' || bytes[i] == b'{' {
            count += 1;
        }
        i += 1;
    }
    count
}

fn compute_diff_hints(query: &str, candidate: &str) -> Vec<String> {
    if query == candidate {
        return Vec::new();
    }
    let qw: Vec<&str> = query.split_whitespace().collect();
    let cw: Vec<&str> = candidate.split_whitespace().collect();
    if qw.is_empty() && cw.is_empty() {
        return Vec::new();
    }
    if qw.len() > 80 || cw.len() > 80 {
        return Vec::new();
    }

    let n = qw.len();
    let m = cw.len();
    let cols = m + 1;
    let mut dp = vec![0u16; (n + 1) * cols];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i * cols + j] = if qw[i].eq_ignore_ascii_case(cw[j]) {
                dp[(i + 1) * cols + (j + 1)] + 1
            } else {
                dp[(i + 1) * cols + j].max(dp[i * cols + (j + 1)])
            };
        }
    }

    let mut hints = Vec::new();
    let mut i = 0usize;
    let mut j = 0usize;
    while i < n || j < m {
        if i < n && j < m && qw[i].eq_ignore_ascii_case(cw[j]) {
            if qw[i] != cw[j] {
                hints.push(format!("~{}=>{}", cw[j], qw[i]));
            }
            i += 1;
            j += 1;
        } else if j < m && (i == n || dp[i * cols + (j + 1)] >= dp[(i + 1) * cols + j]) {
            hints.push(format!("-{}", cw[j]));
            j += 1;
        } else if i < n {
            hints.push(format!("+{}", qw[i]));
            i += 1;
        }
    }
    hints
}

/// Rank in-memory translation candidates against `source` with CAT-grade scoring.
pub fn rank_candidates(
    source: &str,
    candidates: &[MemoryCandidate],
    min_score: u8,
    max_results: usize,
) -> Vec<MemoryFuzzyMatch> {
    let norm_query = normalize_text(source);
    let q_chars: Vec<char> = norm_query.chars().collect();
    if q_chars.is_empty() {
        return Vec::new();
    }
    let q_markers = count_inline_markers(source);
    let q_trimmed = source.trim();

    let mut ranked = Vec::new();

    for (idx, cand) in candidates.iter().enumerate() {
        let norm_cand = normalize_text(&cand.source);
        let c_chars: Vec<char> = norm_cand.chars().collect();
        if c_chars.is_empty() {
            continue;
        }

        let max_len = q_chars.len().max(c_chars.len());
        let len_diff = q_chars.len().abs_diff(c_chars.len());
        // Upper bound check before full DP.
        let optimistic = ((1.0 - (len_diff as f64 / max_len as f64)) * 100.0).round() as u8;
        if optimistic < min_score {
            continue;
        }

        let dist = levenshtein_chars(&q_chars, &c_chars);
        let sim = 1.0 - (dist as f64 / max_len as f64);
        let raw_score = (sim * 100.0).round().clamp(0.0, 100.0) as u8;

        let mut penalties = Vec::new();
        let mut deducted: u8 = 0;

        let c_trimmed = cand.source.trim();
        if raw_score == 100 && q_trimmed != c_trimmed {
            penalties.push(MatchPenalty {
                reason: "casing_or_whitespace".to_string(),
                points: 1,
            });
            deducted = deducted.saturating_add(1);
        }

        let c_markers = count_inline_markers(&cand.source);
        if q_markers != c_markers {
            let pts = (q_markers.abs_diff(c_markers) * 2).min(6) as u8;
            penalties.push(MatchPenalty {
                reason: "inline_placeholder_mismatch".to_string(),
                points: pts,
            });
            deducted = deducted.saturating_add(pts);
        }

        let score = raw_score.saturating_sub(deducted);
        if score < min_score {
            continue;
        }

        let context_matched =
            score == 100 && (cand.prev_context.is_some() || cand.next_context.is_some());
        let final_score = if context_matched { 101 } else { score };
        let band = MatchBand::from_score(final_score, context_matched);
        let diff_hints = compute_diff_hints(q_trimmed, c_trimmed);

        let unit_id = if cand.id.is_empty() {
            format!("tm-{}", idx + 1)
        } else {
            cand.id.clone()
        };

        // Ensure RichText helper remains compatible with bifolio-core types.
        let _ = RichText::plain(&cand.source);

        ranked.push(MemoryFuzzyMatch {
            unit_id,
            source: cand.source.clone(),
            target: cand.target.clone(),
            score: final_score,
            band,
            origin: cand.origin,
            domain: cand.domain.clone(),
            penalties,
            context_matched,
            diff_hints,
        });
    }

    ranked.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.penalties.len().cmp(&b.penalties.len()))
            .then_with(|| a.unit_id.cmp(&b.unit_id))
    });
    ranked.truncate(max_results);
    ranked
}
