//! Exact normalized Levenshtein distance, bit-parallel Myers patterns, inline-tag scoring,
//! and word-level diff hints for Translation Memory fuzzy matching.

use std::collections::HashMap;

use bifolio_core::{InlineTag, MatchPenalty, RichText};

/// Normalize text for TM matching: trim, collapse runs of whitespace to a single ASCII space,
/// and convert to lowercase. Matches Python's `re.sub(r"\s+", " ", s.strip()).lower()`.
pub fn normalize_text(s: &str) -> String {
    if s.is_ascii() {
        let mut out = String::with_capacity(s.len());
        let mut in_space = true; // trims leading whitespace
        let mut pending_space = false;
        for &b in s.as_bytes() {
            if b.is_ascii_whitespace() {
                if !in_space {
                    pending_space = true;
                    in_space = true;
                }
            } else {
                if pending_space {
                    out.push(' ');
                    pending_space = false;
                }
                out.push(b.to_ascii_lowercase() as char);
                in_space = false;
            }
        }
        return out;
    }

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

/// Reusable DP buffers for banded Ukkonen fallback on long strings (> 256 chars).
#[derive(Debug, Default)]
pub struct DpScratch {
    pub prev: Vec<usize>,
    pub curr: Vec<usize>,
    pub cand_chars: Vec<char>,
}

/// Lookup table for non-ASCII characters in a Myers pattern.
#[derive(Debug, Clone)]
enum ExtraPeq<W> {
    Empty,
    Small(Vec<(char, W)>),
    Map(HashMap<char, W>),
}

impl<W: Copy + Default> ExtraPeq<W> {
    fn from_map(map: HashMap<char, W>) -> Self {
        if map.is_empty() {
            Self::Empty
        } else if map.len() <= 16 {
            Self::Small(map.into_iter().collect())
        } else {
            Self::Map(map)
        }
    }

    #[inline]
    fn get(&self, c: char) -> W {
        match self {
            Self::Empty => W::default(),
            Self::Small(v) => {
                for &(k, val) in v {
                    if k == c {
                        return val;
                    }
                }
                W::default()
            }
            Self::Map(m) => m.get(&c).copied().unwrap_or_default(),
        }
    }
}

/// Precompiled query representation for ultra-fast exact Levenshtein distance evaluation.
///
/// Uses branchless bit-parallel Myers (`u64` for `<= 64` chars, `u128` for `<= 128` chars,
/// 4x `u64` multi-word for `<= 256` chars) and banded Ukkonen with early cutoff for `> 256` chars.
#[derive(Debug, Clone)]
pub struct QueryPattern {
    inner: QueryPatternInner,
}

#[derive(Debug, Clone)]
enum QueryPatternInner {
    Empty,
    Myers64 {
        len: usize,
        shift: u32,
        peq_ascii: Box<[u64; 128]>,
        peq_extra: ExtraPeq<u64>,
    },
    Myers128 {
        len: usize,
        shift: u32,
        peq_ascii: Box<[u128; 128]>,
        peq_extra: ExtraPeq<u128>,
    },
    Myers256 {
        len: usize,
        blocks: usize,
        last_shift: u32,
        peq_ascii: Box<[[u64; 4]; 128]>,
        peq_extra: ExtraPeq<[u64; 4]>,
    },
    Banded {
        chars: Vec<char>,
    },
}

impl QueryPattern {
    /// Compile a normalized query string into a `QueryPattern`.
    pub fn new(norm_query: &str) -> Self {
        let chars: Vec<char> = norm_query.chars().collect();
        let len = chars.len();
        let inner = if len == 0 {
            QueryPatternInner::Empty
        } else if len <= 64 {
            let mut peq_ascii = Box::new([0u64; 128]);
            let mut extra_map: HashMap<char, u64> = HashMap::new();
            for (i, &c) in chars.iter().enumerate() {
                let bit = 1u64 << i;
                if (c as u32) < 128 {
                    peq_ascii[c as usize] |= bit;
                } else {
                    *extra_map.entry(c).or_insert(0) |= bit;
                }
            }
            QueryPatternInner::Myers64 {
                len,
                shift: (len - 1) as u32,
                peq_ascii,
                peq_extra: ExtraPeq::from_map(extra_map),
            }
        } else if len <= 128 {
            let mut peq_ascii = Box::new([0u128; 128]);
            let mut extra_map: HashMap<char, u128> = HashMap::new();
            for (i, &c) in chars.iter().enumerate() {
                let bit = 1u128 << i;
                if (c as u32) < 128 {
                    peq_ascii[c as usize] |= bit;
                } else {
                    *extra_map.entry(c).or_insert(0) |= bit;
                }
            }
            QueryPatternInner::Myers128 {
                len,
                shift: (len - 1) as u32,
                peq_ascii,
                peq_extra: ExtraPeq::from_map(extra_map),
            }
        } else if len <= 256 {
            let blocks = len.div_ceil(64);
            let mut peq_ascii = Box::new([[0u64; 4]; 128]);
            let mut extra_map: HashMap<char, [u64; 4]> = HashMap::new();
            for (i, &c) in chars.iter().enumerate() {
                let b = i / 64;
                let bit = 1u64 << (i % 64);
                if (c as u32) < 128 {
                    peq_ascii[c as usize][b] |= bit;
                } else {
                    extra_map.entry(c).or_insert([0u64; 4])[b] |= bit;
                }
            }
            QueryPatternInner::Myers256 {
                len,
                blocks,
                last_shift: ((len - 1) % 64) as u32,
                peq_ascii,
                peq_extra: ExtraPeq::from_map(extra_map),
            }
        } else {
            QueryPatternInner::Banded { chars }
        };
        Self { inner }
    }

    /// Character length of the compiled query.
    #[inline]
    pub fn len(&self) -> usize {
        match &self.inner {
            QueryPatternInner::Empty => 0,
            QueryPatternInner::Myers64 { len, .. }
            | QueryPatternInner::Myers128 { len, .. }
            | QueryPatternInner::Myers256 { len, .. } => *len,
            QueryPatternInner::Banded { chars } => chars.len(),
        }
    }

    /// True if the compiled query is empty.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Compute exact character Levenshtein distance (or `> max_dist` if it exceeds `max_dist`).
    ///
    /// `cand_utf8` MUST be valid UTF-8 whose character count equals `cand_char_len`, and
    /// `cand_is_ascii` must be true only when all bytes in `cand_utf8` are `< 0x80`.
    #[inline]
    pub fn distance_bounded(
        &self,
        cand_utf8: &str,
        cand_is_ascii: bool,
        cand_char_len: usize,
        max_dist: usize,
        scratch: &mut DpScratch,
    ) -> usize {
        let q_len = self.len();
        if q_len.abs_diff(cand_char_len) > max_dist {
            return max_dist + 1;
        }
        if cand_char_len == 0 {
            return q_len;
        }

        match &self.inner {
            QueryPatternInner::Empty => cand_char_len,
            QueryPatternInner::Myers64 {
                len,
                shift,
                peq_ascii,
                peq_extra,
            } => {
                if cand_is_ascii {
                    myers64_ascii(*len, *shift, peq_ascii, cand_utf8.as_bytes())
                } else {
                    myers64_unicode(*len, *shift, peq_ascii, peq_extra, cand_utf8)
                }
            }
            QueryPatternInner::Myers128 {
                len,
                shift,
                peq_ascii,
                peq_extra,
            } => {
                if cand_is_ascii {
                    myers128_ascii(*len, *shift, peq_ascii, cand_utf8.as_bytes())
                } else {
                    myers128_unicode(*len, *shift, peq_ascii, peq_extra, cand_utf8)
                }
            }
            QueryPatternInner::Myers256 {
                len,
                blocks,
                last_shift,
                peq_ascii,
                peq_extra,
            } => {
                if cand_is_ascii {
                    myers256_ascii(*len, *blocks, *last_shift, peq_ascii, cand_utf8.as_bytes())
                } else {
                    myers256_unicode(*len, *blocks, *last_shift, peq_ascii, peq_extra, cand_utf8)
                }
            }
            QueryPatternInner::Banded { chars } => {
                scratch.cand_chars.clear();
                scratch.cand_chars.extend(cand_utf8.chars());
                levenshtein_bounded(
                    chars,
                    &scratch.cand_chars,
                    max_dist,
                    &mut scratch.prev,
                    &mut scratch.curr,
                )
            }
        }
    }
}

/// Compute a 64-bit character-presence bitmask for exact O(1) edit-distance lower-bound pruning.
///
/// Every bit set in `mask(a) & !mask(b)` represents at least one character present in `a` and
/// absent from `b`, so `lev(a, b) >= max(popcnt(ma & !mb), popcnt(mb & !ma))`.
#[inline]
pub fn char_presence_mask(s: &str, is_ascii: bool) -> u64 {
    let mut mask = 0u64;
    if is_ascii {
        for &b in s.as_bytes() {
            mask |= 1u64 << (b & 63);
        }
    } else {
        for c in s.chars() {
            mask |= 1u64 << ((c as u32) & 63);
        }
    }
    mask
}

#[inline]
fn myers64_ascii(len: usize, shift: u32, peq: &[u64; 128], bytes: &[u8]) -> usize {
    let mut pv: u64 = !0;
    let mut mv: u64 = 0;
    let mut score = len as isize;
    for &b in bytes {
        let eq = peq[(b & 0x7f) as usize];
        let xv = eq | mv;
        let xh = (((eq & pv).wrapping_add(pv)) ^ pv) | eq;
        let mut ph = mv | !(xh | pv);
        let mut mh = pv & xh;
        score += ((ph >> shift) & 1) as isize;
        score -= ((mh >> shift) & 1) as isize;
        ph = (ph << 1) | 1;
        mh <<= 1;
        pv = mh | !(xv | ph);
        mv = ph & xv;
    }
    score as usize
}

#[inline]
fn myers64_unicode(
    len: usize,
    shift: u32,
    peq_ascii: &[u64; 128],
    peq_extra: &ExtraPeq<u64>,
    text: &str,
) -> usize {
    let mut pv: u64 = !0;
    let mut mv: u64 = 0;
    let mut score = len as isize;
    for c in text.chars() {
        let eq = if (c as u32) < 128 {
            peq_ascii[c as usize]
        } else {
            peq_extra.get(c)
        };
        let xv = eq | mv;
        let xh = (((eq & pv).wrapping_add(pv)) ^ pv) | eq;
        let mut ph = mv | !(xh | pv);
        let mut mh = pv & xh;
        score += ((ph >> shift) & 1) as isize;
        score -= ((mh >> shift) & 1) as isize;
        ph = (ph << 1) | 1;
        mh <<= 1;
        pv = mh | !(xv | ph);
        mv = ph & xv;
    }
    score as usize
}

#[inline]
fn myers128_ascii(len: usize, shift: u32, peq: &[u128; 128], bytes: &[u8]) -> usize {
    let mut pv: u128 = !0;
    let mut mv: u128 = 0;
    let mut score = len as isize;
    for &b in bytes {
        let eq = peq[(b & 0x7f) as usize];
        let xv = eq | mv;
        let xh = (((eq & pv).wrapping_add(pv)) ^ pv) | eq;
        let mut ph = mv | !(xh | pv);
        let mut mh = pv & xh;
        score += ((ph >> shift) & 1) as isize;
        score -= ((mh >> shift) & 1) as isize;
        ph = (ph << 1) | 1;
        mh <<= 1;
        pv = mh | !(xv | ph);
        mv = ph & xv;
    }
    score as usize
}

#[inline]
fn myers128_unicode(
    len: usize,
    shift: u32,
    peq_ascii: &[u128; 128],
    peq_extra: &ExtraPeq<u128>,
    text: &str,
) -> usize {
    let mut pv: u128 = !0;
    let mut mv: u128 = 0;
    let mut score = len as isize;
    for c in text.chars() {
        let eq = if (c as u32) < 128 {
            peq_ascii[c as usize]
        } else {
            peq_extra.get(c)
        };
        let xv = eq | mv;
        let xh = (((eq & pv).wrapping_add(pv)) ^ pv) | eq;
        let mut ph = mv | !(xh | pv);
        let mut mh = pv & xh;
        score += ((ph >> shift) & 1) as isize;
        score -= ((mh >> shift) & 1) as isize;
        ph = (ph << 1) | 1;
        mh <<= 1;
        pv = mh | !(xv | ph);
        mv = ph & xv;
    }
    score as usize
}

#[inline]
fn myers256_step(
    blocks: usize,
    last_shift: u32,
    eq_blocks: &[u64; 4],
    pv: &mut [u64; 4],
    mv: &mut [u64; 4],
    score: &mut isize,
) {
    let mut hin_p: u64 = 1;
    let mut hin_m: u64 = 0;
    let last_b = blocks - 1;
    for b in 0..blocks {
        let eq = eq_blocks[b];
        let pv_b = pv[b];
        let mv_b = mv[b];
        let xv = eq | mv_b;
        let eq_m = eq | hin_m;
        let xh = (((eq_m & pv_b).wrapping_add(pv_b)) ^ pv_b) | eq_m;
        let mut ph = mv_b | !(xh | pv_b);
        let mut mh = pv_b & xh;

        let (hout_p, hout_m) = if b == last_b {
            *score += ((ph >> last_shift) & 1) as isize;
            *score -= ((mh >> last_shift) & 1) as isize;
            (0, 0)
        } else {
            ((ph >> 63) & 1, (mh >> 63) & 1)
        };

        ph = (ph << 1) | hin_p;
        mh = (mh << 1) | hin_m;
        pv[b] = mh | !(xv | ph);
        mv[b] = ph & xv;

        hin_p = hout_p;
        hin_m = hout_m;
    }
}

#[inline]
fn myers256_ascii(
    len: usize,
    blocks: usize,
    last_shift: u32,
    peq: &[[u64; 4]; 128],
    bytes: &[u8],
) -> usize {
    let mut pv = [!0u64; 4];
    let mut mv = [0u64; 4];
    let mut score = len as isize;
    for &b in bytes {
        let eq_blocks = &peq[(b & 0x7f) as usize];
        myers256_step(blocks, last_shift, eq_blocks, &mut pv, &mut mv, &mut score);
    }
    score as usize
}

#[inline]
fn myers256_unicode(
    len: usize,
    blocks: usize,
    last_shift: u32,
    peq_ascii: &[[u64; 4]; 128],
    peq_extra: &ExtraPeq<[u64; 4]>,
    text: &str,
) -> usize {
    let mut pv = [!0u64; 4];
    let mut mv = [0u64; 4];
    let mut score = len as isize;
    for c in text.chars() {
        let eq_blocks = if (c as u32) < 128 {
            peq_ascii[c as usize]
        } else {
            peq_extra.get(c)
        };
        myers256_step(blocks, last_shift, &eq_blocks, &mut pv, &mut mv, &mut score);
    }
    score as usize
}

/// Exact Ukkonen banded Levenshtein distance with threshold cutoff.
/// Returns a value `> max_dist` if the exact edit distance exceeds `max_dist`.
pub fn levenshtein_bounded(
    a: &[char],
    b: &[char],
    max_dist: usize,
    prev: &mut Vec<usize>,
    curr: &mut Vec<usize>,
) -> usize {
    let n = a.len();
    let m = b.len();
    if n.abs_diff(m) > max_dist {
        return max_dist + 1;
    }
    if n == 0 {
        return m;
    }
    if m == 0 {
        return n;
    }

    let inf = max_dist + 1;
    prev.clear();
    prev.extend(0..=m);
    curr.resize(m + 1, inf);

    for (i_idx, &ai) in a.iter().enumerate() {
        let i = i_idx + 1;
        let lo = i.saturating_sub(max_dist).max(1);
        let hi = (i + max_dist).min(m);

        curr[0] = i;
        if lo > 1 {
            curr[lo - 1] = inf;
        }
        let mut row_min = inf;

        for j in lo..=hi {
            let cost = usize::from(ai != b[j - 1]);
            let del = prev[j] + 1;
            let ins = curr[j - 1] + 1;
            let sub = prev[j - 1] + cost;
            let v = del.min(ins).min(sub);
            curr[j] = v;
            if v < row_min {
                row_min = v;
            }
        }
        if hi < m {
            curr[hi + 1] = inf;
        }
        if row_min > max_dist {
            return inf;
        }
        std::mem::swap(prev, curr);
    }
    prev[m]
}

/// Reference exact Levenshtein distance between two character slices.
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

/// Exact normalized Levenshtein similarity in `[0.0, 1.0]` on normalized strings.
pub fn normalized_similarity(a: &str, b: &str) -> f64 {
    let na = normalize_text(a);
    let nb = normalize_text(b);
    let ac: Vec<char> = na.chars().collect();
    let bc: Vec<char> = nb.chars().collect();
    let max_len = ac.len().max(bc.len());
    if max_len == 0 {
        return 1.0;
    }
    let d = levenshtein_chars(&ac, &bc);
    1.0 - (d as f64 / max_len as f64)
}

/// Compute inline-tag mismatch penalty between two `RichText` segments.
pub fn inline_tag_penalty(query: &RichText, candidate: &RichText) -> Option<MatchPenalty> {
    let q_tags = query.tags();
    let c_tags = candidate.tags();
    if q_tags.is_empty() && c_tags.is_empty() {
        return None;
    }
    let mismatches = tag_mismatch_count(&q_tags, &c_tags);
    if mismatches == 0 {
        return None;
    }
    let points = (mismatches.saturating_mul(2)).min(10) as u8;
    Some(MatchPenalty {
        reason: "inline_tag_mismatch".to_string(),
        points,
    })
}

fn tag_mismatch_count(a: &[&InlineTag], b: &[&InlineTag]) -> usize {
    let min_len = a.len().min(b.len());
    let mut diff = a.len().abs_diff(b.len());
    for i in 0..min_len {
        if a[i].kind != b[i].kind || a[i].name != b[i].name {
            diff += 1;
        }
    }
    diff
}

/// Compute lightweight word-level diff hints for CAT editor highlighting.
pub fn compute_diff_hints(query: &str, candidate: &str) -> Vec<String> {
    if query == candidate {
        return Vec::new();
    }
    let qw: Vec<&str> = query.split_whitespace().collect();
    let cw: Vec<&str> = candidate.split_whitespace().collect();
    if qw.is_empty() && cw.is_empty() {
        return Vec::new();
    }

    // Simple LCS on words (bounded to avoid O(N^2) on pathological inputs)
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
    let mut i = 0;
    let mut j = 0;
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
