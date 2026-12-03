//! High-speed in-memory Translation Memory index:
//! - O(1) hash lookup for 101% ICE and 100% exact matches
//! - Length-sorted contiguous `SourceEntry` arena for exact `[L_q * tau, L_q / tau]` windowing
//! - 64-bit character-presence bitmask lower bound (1ns exact pruning before Myers)
//! - Compressed Sparse Row (CSR) packed Unicode trigram + short-string bigram inverted indices
//! - Adaptive two-phase rare-gram prefix filtering + dynamic threshold tightening + bit-parallel Myers

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};

use bifolio_core::{
    LocaleId, MatchBand, MatchOrigin, MatchPenalty, RichText, TmMatch, TmQuery, TmUnit,
};

use crate::distance::{
    DpScratch, QueryPattern, char_presence_mask, compute_diff_hints, inline_tag_penalty,
    normalize_text,
};

/// Fast non-cryptographic multiplicative hasher (FxHash-style) for internal integer/byte maps.
#[derive(Debug, Default, Clone)]
pub struct FastBuildHasher;

#[derive(Debug, Default)]
pub struct FastHasher(u64);

const FX_K: u64 = 0x517c_c1b7_2722_0a95;

impl Hasher for FastHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }

    #[inline]
    fn write(&mut self, mut bytes: &[u8]) {
        let mut h = self.0;
        while bytes.len() >= 8 {
            let v = u64::from_ne_bytes([
                bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
            ]);
            h = (h.rotate_left(5) ^ v).wrapping_mul(FX_K);
            bytes = &bytes[8..];
        }
        for &b in bytes {
            h = (h.rotate_left(5) ^ (b as u64)).wrapping_mul(FX_K);
        }
        self.0 = h;
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(FX_K);
    }
}

impl BuildHasher for FastBuildHasher {
    type Hasher = FastHasher;

    #[inline]
    fn build_hasher(&self) -> Self::Hasher {
        FastHasher(0)
    }
}

#[inline]
fn hash_bytes(bytes: &[u8]) -> u64 {
    let mut h = FastHasher(0);
    h.write(bytes);
    h.finish()
}

/// Compact in-memory representation of a stored TM unit.
#[derive(Debug, Clone)]
pub struct StoredUnit {
    pub id: String,
    pub source_locale_idx: u16,
    pub target_locale_idx: u16,
    pub source_text: String,
    pub target_text: String,
    pub source_rich: Option<Box<RichText>>,
    pub target_rich: Option<Box<RichText>>,
    pub prev_context: Option<String>,
    pub next_context: Option<String>,
    pub key_context: Option<String>,
    pub origin: MatchOrigin,
    pub domain: Option<String>,
    pub usage_count: u64,
}

impl StoredUnit {
    #[inline]
    pub fn source_rich_text(&self) -> RichText {
        match &self.source_rich {
            Some(rt) => (**rt).clone(),
            None => RichText::plain(self.source_text.clone()),
        }
    }

    #[inline]
    pub fn target_rich_text(&self) -> RichText {
        match &self.target_rich {
            Some(rt) => (**rt).clone(),
            None => RichText::plain(self.target_text.clone()),
        }
    }

    pub fn to_tm_unit(&self, locales: &[LocaleId]) -> TmUnit {
        TmUnit {
            id: self.id.clone(),
            source_locale: locales[self.source_locale_idx as usize].clone(),
            target_locale: locales[self.target_locale_idx as usize].clone(),
            source: self.source_rich_text(),
            target: self.target_rich_text(),
            prev_context: self.prev_context.clone(),
            next_context: self.next_context.clone(),
            key_context: self.key_context.clone(),
            origin: self.origin,
            domain: self.domain.clone(),
            project: None,
            created_by: None,
            created_at: None,
            updated_by: None,
            updated_at: None,
            usage_count: self.usage_count,
            metadata: Default::default(),
        }
    }
}

/// Unique normalized source entry inside a `LocaleIndex`, sorted by `char_len` ascending.
#[derive(Debug, Clone, Copy)]
struct SourceEntry {
    char_mask: u64,
    norm_start: u32,
    norm_len: u32,
    char_len: u32,
    unit_start: u32,
    unit_len: u16,
    is_ascii: bool,
}

#[derive(Debug, Clone)]
enum ExactSlot {
    Single(u32),
    Multi(Vec<u32>),
}

/// Search index for a single `(source_language, target_language)` pair.
#[derive(Debug)]
struct LocaleIndex {
    entries: Vec<SourceEntry>,
    norm_bytes: Vec<u8>,
    units: Vec<StoredUnit>,
    len_offsets: Vec<u32>,
    max_char_len: usize,
    exact_map: HashMap<u64, ExactSlot, FastBuildHasher>,
    tri_map: HashMap<u64, u32, FastBuildHasher>,
    tri_offsets: Vec<u32>,
    tri_postings: Vec<u32>,
    bi_map: HashMap<u64, u32, FastBuildHasher>,
    bi_offsets: Vec<u32>,
    bi_postings: Vec<u32>,
}

/// Maximum `char_len` of entries indexed in the short-string bigram index.
const BIGRAM_MAX_LEN: usize = 20;

/// Top bit of `counts[doc]` marks that `doc` has already been evaluated by Myers in this query.
const EVAL_BIT: u16 = 0x8000;
const SCORE_MASK: u16 = 0x7FFF;

/// Posting budget for Phase A (rare-trigram seed).
const SEED_POSTING_BUDGET: usize = 2_600;
/// Maximum Myers evaluations during Phase A seed.
const SEED_EVAL_CAP: usize = 56;

/// High-confidence Phase B budgets (when Phase A already found a >= 82% match).
const FAST_EXPAND_POSTING_BUDGET: usize = 4_200;
const FAST_EXPAND_EVAL_CAP: usize = 110;
const FAST_STALE_LIMIT: usize = 48;

/// High-recall Phase B budgets (for harder < 82% / held-out queries).
const DEEP_EXPAND_POSTING_BUDGET: usize = 18_000;
const DEEP_EXPAND_EVAL_CAP: usize = 380;
const DEEP_STALE_LIMIT: usize = 140;

/// Number of direct Dice-normalized score buckets for O(N) candidate ordering.
const NUM_BUCKETS: usize = 128;

/// Fixed-point reciprocal table `INV_LEN[L] = 65536 / max(L, 1)` for division-free Dice bucketing.
const INV_LEN: [u32; 257] = {
    let mut tbl = [0u32; 257];
    let mut i = 1usize;
    while i <= 256 {
        tbl[i] = 65536 / (i as u32);
        i += 1;
    }
    tbl
};

#[inline]
fn inv_len_fixed(len: usize) -> u32 {
    if len <= 256 {
        INV_LEN[len.max(1)]
    } else {
        65536 / (len as u32)
    }
}

#[inline]
fn brute_force_limit(q_len: usize) -> usize {
    if q_len <= 24 {
        900
    } else if q_len <= 64 {
        350
    } else {
        120
    }
}

/// Reusable per-thread query scratch buffers (zero heap allocations per query).
#[derive(Debug)]
struct QueryScratch {
    /// Lower 15 bits = weighted trigram overlap score; bit 15 (`EVAL_BIT`) = already evaluated.
    counts: Vec<u16>,
    touched: Vec<u32>,
    q_grams: Vec<u64>,
    buckets: Vec<Vec<u32>>,
    dp: DpScratch,
}

impl Default for QueryScratch {
    fn default() -> Self {
        Self {
            counts: Vec::new(),
            touched: Vec::with_capacity(2048),
            q_grams: Vec::with_capacity(128),
            buckets: (0..NUM_BUCKETS).map(|_| Vec::new()).collect(),
            dp: DpScratch::default(),
        }
    }
}

impl QueryScratch {
    #[inline]
    fn prepare(&mut self, num_docs: usize) {
        if self.counts.len() < num_docs {
            self.counts.resize(num_docs, 0);
        }
        self.touched.clear();
        self.q_grams.clear();
    }

    #[inline]
    fn cleanup(&mut self) {
        for &doc in &self.touched {
            self.counts[doc as usize] = 0;
        }
        self.touched.clear();
    }
}

thread_local! {
    static QUERY_SCRATCH: RefCell<QueryScratch> = RefCell::new(QueryScratch::default());
}

#[inline]
fn pack_trigram(c0: u32, c1: u32, c2: u32) -> u64 {
    ((c0 as u64) & 0x1F_FFFF)
        | (((c1 as u64) & 0x1F_FFFF) << 21)
        | (((c2 as u64) & 0x1F_FFFF) << 42)
}

#[inline]
fn pack_bigram(c0: u32, c1: u32) -> u64 {
    ((c0 as u64) & 0x1F_FFFF) | (((c1 as u64) & 0x1F_FFFF) << 21)
}

fn extract_unique_trigrams(text: &str, is_ascii: bool, out: &mut Vec<u64>) {
    out.clear();
    if is_ascii {
        let b = text.as_bytes();
        if b.len() < 3 {
            return;
        }
        out.reserve(b.len() - 2);
        for w in b.windows(3) {
            out.push(pack_trigram(w[0] as u32, w[1] as u32, w[2] as u32));
        }
    } else {
        let mut iter = text.chars();
        let Some(mut c0) = iter.next() else { return };
        let Some(mut c1) = iter.next() else { return };
        for c2 in iter {
            out.push(pack_trigram(c0 as u32, c1 as u32, c2 as u32));
            c0 = c1;
            c1 = c2;
        }
    }
    out.sort_unstable();
    out.dedup();
}

fn extract_unique_bigrams(text: &str, is_ascii: bool, out: &mut Vec<u64>) {
    out.clear();
    if is_ascii {
        let b = text.as_bytes();
        if b.len() < 2 {
            return;
        }
        out.reserve(b.len() - 1);
        for w in b.windows(2) {
            out.push(pack_bigram(w[0] as u32, w[1] as u32));
        }
    } else {
        let mut iter = text.chars();
        let Some(mut c0) = iter.next() else { return };
        for c1 in iter {
            out.push(pack_bigram(c0 as u32, c1 as u32));
            c0 = c1;
        }
    }
    out.sort_unstable();
    out.dedup();
}

impl LocaleIndex {
    fn build(raw_units: Vec<StoredUnit>) -> Self {
        // Group units by normalized source text.
        let mut groups: HashMap<String, Vec<StoredUnit>, FastBuildHasher> =
            HashMap::with_capacity_and_hasher(raw_units.len(), FastBuildHasher);
        for unit in raw_units {
            let norm = normalize_text(&unit.source_text);
            if norm.is_empty() {
                continue;
            }
            groups.entry(norm).or_default().push(unit);
        }

        // Collect and sort unique normalized sources by char_len ascending.
        let mut grouped: Vec<(usize, String, Vec<StoredUnit>)> = groups
            .into_iter()
            .map(|(norm, us)| {
                let clen = if norm.is_ascii() {
                    norm.len()
                } else {
                    norm.chars().count()
                };
                (clen, norm, us)
            })
            .collect();
        grouped.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        let num_entries = grouped.len();
        let total_bytes: usize = grouped.iter().map(|(_, s, _)| s.len()).sum();
        let total_units: usize = grouped.iter().map(|(_, _, u)| u.len()).sum();

        let mut entries = Vec::with_capacity(num_entries);
        let mut norm_bytes = Vec::with_capacity(total_bytes);
        let mut units = Vec::with_capacity(total_units);
        let mut exact_map: HashMap<u64, ExactSlot, FastBuildHasher> =
            HashMap::with_capacity_and_hasher(num_entries, FastBuildHasher);

        let max_char_len = grouped.last().map(|(l, _, _)| *l).unwrap_or(0);
        let mut len_offsets = vec![0u32; max_char_len + 2];

        let mut cur_len = 0usize;
        for (doc_idx, (clen, norm, mut us)) in grouped.into_iter().enumerate() {
            while cur_len <= clen {
                len_offsets[cur_len] = doc_idx as u32;
                cur_len += 1;
            }
            let norm_start = norm_bytes.len() as u32;
            let norm_len = norm.len() as u32;
            let is_ascii = norm.is_ascii();
            let char_mask = char_presence_mask(&norm, is_ascii);
            let h = hash_bytes(norm.as_bytes());
            norm_bytes.extend_from_slice(norm.as_bytes());

            let unit_start = units.len() as u32;
            let unit_len = us.len().min(u16::MAX as usize) as u16;
            units.append(&mut us);

            entries.push(SourceEntry {
                char_mask,
                norm_start,
                norm_len,
                char_len: clen as u32,
                unit_start,
                unit_len,
                is_ascii,
            });

            exact_map
                .entry(h)
                .and_modify(|slot| match slot {
                    ExactSlot::Single(first) => {
                        let prev = *first;
                        *slot = ExactSlot::Multi(vec![prev, doc_idx as u32]);
                    }
                    ExactSlot::Multi(v) => v.push(doc_idx as u32),
                })
                .or_insert(ExactSlot::Single(doc_idx as u32));
        }
        while cur_len <= max_char_len + 1 {
            len_offsets[cur_len] = num_entries as u32;
            cur_len += 1;
        }

        // Build trigram & short-string bigram CSR inverted indices (two-pass: count df -> fill CSR).
        let mut tri_map: HashMap<u64, u32, FastBuildHasher> =
            HashMap::with_capacity_and_hasher(32768, FastBuildHasher);
        let mut tri_df: Vec<u32> = Vec::with_capacity(32768);
        let mut bi_map: HashMap<u64, u32, FastBuildHasher> =
            HashMap::with_capacity_and_hasher(4096, FastBuildHasher);
        let mut bi_df: Vec<u32> = Vec::with_capacity(4096);
        let mut grams = Vec::with_capacity(256);

        for entry in &entries {
            let s = entry_str(&norm_bytes, entry);
            if entry.char_len >= 3 {
                extract_unique_trigrams(s, entry.is_ascii, &mut grams);
                for &g in &grams {
                    if let Some(&tid) = tri_map.get(&g) {
                        tri_df[tid as usize] += 1;
                    } else {
                        let tid = tri_df.len() as u32;
                        tri_map.insert(g, tid);
                        tri_df.push(1);
                    }
                }
            }
            if (entry.char_len as usize) <= BIGRAM_MAX_LEN && entry.char_len >= 2 {
                extract_unique_bigrams(s, entry.is_ascii, &mut grams);
                for &g in &grams {
                    if let Some(&bid) = bi_map.get(&g) {
                        bi_df[bid as usize] += 1;
                    } else {
                        let bid = bi_df.len() as u32;
                        bi_map.insert(g, bid);
                        bi_df.push(1);
                    }
                }
            }
        }

        let mut tri_offsets = Vec::with_capacity(tri_df.len() + 1);
        let mut total_tri = 0u32;
        for &df in &tri_df {
            tri_offsets.push(total_tri);
            total_tri += df;
        }
        tri_offsets.push(total_tri);
        let mut tri_postings = vec![0u32; total_tri as usize];
        let mut tri_cursor = tri_offsets[..tri_df.len()].to_vec();

        let mut bi_offsets = Vec::with_capacity(bi_df.len() + 1);
        let mut total_bi = 0u32;
        for &df in &bi_df {
            bi_offsets.push(total_bi);
            total_bi += df;
        }
        bi_offsets.push(total_bi);
        let mut bi_postings = vec![0u32; total_bi as usize];
        let mut bi_cursor = bi_offsets[..bi_df.len()].to_vec();

        for (doc_id, entry) in entries.iter().enumerate() {
            let s = entry_str(&norm_bytes, entry);
            let doc_u32 = doc_id as u32;
            if entry.char_len >= 3 {
                extract_unique_trigrams(s, entry.is_ascii, &mut grams);
                for &g in &grams {
                    let tid = tri_map[&g] as usize;
                    let pos = tri_cursor[tid] as usize;
                    tri_postings[pos] = doc_u32;
                    tri_cursor[tid] += 1;
                }
            }
            if (entry.char_len as usize) <= BIGRAM_MAX_LEN && entry.char_len >= 2 {
                extract_unique_bigrams(s, entry.is_ascii, &mut grams);
                for &g in &grams {
                    let bid = bi_map[&g] as usize;
                    let pos = bi_cursor[bid] as usize;
                    bi_postings[pos] = doc_u32;
                    bi_cursor[bid] += 1;
                }
            }
        }

        Self {
            entries,
            norm_bytes,
            units,
            len_offsets,
            max_char_len,
            exact_map,
            tri_map,
            tri_offsets,
            tri_postings,
            bi_map,
            bi_offsets,
            bi_postings,
        }
    }

    #[inline]
    fn length_window(&self, q_len: usize, tau: f64) -> (u32, u32) {
        if self.entries.is_empty() {
            return (0, 0);
        }
        let lo_len = ((q_len as f64) * tau).floor().max(1.0) as usize;
        let hi_len = if tau > 1e-9 {
            ((q_len as f64) / tau).ceil() as usize
        } else {
            self.max_char_len
        };
        if lo_len > self.max_char_len {
            return (self.entries.len() as u32, self.entries.len() as u32);
        }
        let lo_doc = self.len_offsets[lo_len];
        let hi_doc = self.len_offsets[(hi_len + 1).min(self.max_char_len + 1)];
        (lo_doc, hi_doc)
    }

    #[inline]
    fn lookup_exact(&self, norm_q: &str) -> Option<u32> {
        let q_bytes = norm_q.as_bytes();
        let h = hash_bytes(q_bytes);
        match self.exact_map.get(&h)? {
            ExactSlot::Single(doc_id) => {
                let e = &self.entries[*doc_id as usize];
                if entry_bytes(&self.norm_bytes, e) == q_bytes {
                    Some(*doc_id)
                } else {
                    None
                }
            }
            ExactSlot::Multi(ids) => {
                for &doc_id in ids {
                    let e = &self.entries[doc_id as usize];
                    if entry_bytes(&self.norm_bytes, e) == q_bytes {
                        return Some(doc_id);
                    }
                }
                None
            }
        }
    }

    #[inline]
    fn entry_has_domain(&self, entry: &SourceEntry, domain: Option<&str>) -> bool {
        let Some(dom) = domain else {
            return true;
        };
        let start = entry.unit_start as usize;
        let end = start + entry.unit_len as usize;
        self.units[start..end]
            .iter()
            .any(|u| u.domain.as_deref() == Some(dom))
    }

    fn search(&self, query: &TmQuery, locales: &[LocaleId]) -> Vec<TmMatch> {
        if self.entries.is_empty() || query.max_results == 0 {
            return Vec::new();
        }
        let q_plain = query.source.plain_text();
        let norm_q = normalize_text(&q_plain);
        if norm_q.is_empty() {
            return Vec::new();
        }
        let q_is_ascii = norm_q.is_ascii();
        let q_len = if q_is_ascii {
            norm_q.len()
        } else {
            norm_q.chars().count()
        };
        let q_mask = char_presence_mask(&norm_q, q_is_ascii);
        let domain_filter = query.domain.as_deref();
        let k = query.max_results;
        let has_query_tags = !query.source.tags().is_empty();
        let top_cap = if has_query_tags { k + 3 } else { k };

        let base_tau = ((query.min_score as f64) - 0.5).max(0.0) / 100.0;

        // Stage 0: O(1) exact normalized lookup.
        let mut top: Vec<(f64, u32)> = Vec::with_capacity(top_cap + 1);
        let exact_doc = self.lookup_exact(&norm_q);
        if let Some(doc_id) = exact_doc
            && self.entry_has_domain(&self.entries[doc_id as usize], domain_filter)
        {
            top.push((1.0, doc_id));
            if k == 1 && !has_query_tags {
                return self.materialize_matches(&top, query, &q_plain, locales);
            }
        }

        let mut cur_tau = if top.len() >= top_cap {
            top[top_cap - 1].0.max(base_tau)
        } else {
            base_tau
        };

        let (mut lo_doc, mut hi_doc) = self.length_window(q_len, cur_tau);
        if lo_doc >= hi_doc {
            return self.materialize_matches(&top, query, &q_plain, locales);
        }

        let pattern = QueryPattern::new(&norm_q);
        let bf_limit = brute_force_limit(q_len);

        QUERY_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            scratch.prepare(self.entries.len());
            if let Some(doc_id) = exact_doc {
                scratch.counts[doc_id as usize] = EVAL_BIT;
                scratch.touched.push(doc_id);
            }

            let window_size = (hi_doc - lo_doc) as usize;

            if window_size <= bf_limit {
                // Exact linear scan over small length window (100% exact recall).
                let mut doc = lo_doc;
                while doc < hi_doc {
                    if Some(doc) != exact_doc {
                        self.eval_candidate_direct(
                            doc,
                            q_len,
                            q_mask,
                            &pattern,
                            domain_filter,
                            base_tau,
                            top_cap,
                            &mut cur_tau,
                            &mut top,
                            &mut scratch.dp,
                        );
                        if top.len() >= top_cap {
                            let (new_lo, new_hi) = self.length_window(q_len, cur_tau);
                            if new_lo > doc {
                                doc = new_lo;
                                hi_doc = hi_doc.min(new_hi);
                                continue;
                            }
                            hi_doc = hi_doc.min(new_hi);
                        }
                    }
                    doc += 1;
                }
            } else if q_len <= 10 {
                // Short-string bigram retrieval (catches 60-67% short-word matches with few trigrams).
                if q_len < 2 {
                    for doc in lo_doc..hi_doc {
                        if Some(doc) != exact_doc {
                            self.eval_candidate_direct(
                                doc,
                                q_len,
                                q_mask,
                                &pattern,
                                domain_filter,
                                base_tau,
                                top_cap,
                                &mut cur_tau,
                                &mut top,
                                &mut scratch.dp,
                            );
                        }
                    }
                } else {
                    extract_unique_bigrams(&norm_q, q_is_ascii, &mut scratch.q_grams);
                    let mut slices: Vec<&[u32]> = Vec::with_capacity(scratch.q_grams.len());
                    for &g in &scratch.q_grams {
                        if let Some(&bid) = self.bi_map.get(&g) {
                            let s = self.bi_offsets[bid as usize] as usize;
                            let e = self.bi_offsets[bid as usize + 1] as usize;
                            let sl = slice_range(&self.bi_postings[s..e], lo_doc, hi_doc);
                            if !sl.is_empty() {
                                slices.push(sl);
                            }
                        }
                    }
                    slices.sort_unstable_by_key(|sl| sl.len());
                    {
                        let sc = &mut *scratch;
                        for sl in slices {
                            let w = posting_weight(sl.len());
                            for &doc in sl {
                                let slot = &mut sc.counts[doc as usize];
                                if *slot == 0 {
                                    sc.touched.push(doc);
                                }
                                let score = (*slot & SCORE_MASK).saturating_add(w).min(SCORE_MASK);
                                *slot = (*slot & EVAL_BIT) | score;
                            }
                        }
                    }
                    self.eval_touched_bucketed(
                        lo_doc,
                        hi_doc,
                        q_len,
                        q_mask,
                        &pattern,
                        domain_filter,
                        base_tau,
                        top_cap,
                        DEEP_EXPAND_EVAL_CAP,
                        DEEP_STALE_LIMIT,
                        &mut cur_tau,
                        &mut top,
                        &mut scratch,
                    );
                }
            } else {
                // Standard adaptive two-phase trigram search.
                extract_unique_trigrams(&norm_q, q_is_ascii, &mut scratch.q_grams);
                let num_tris = scratch.q_grams.len();

                let mut postings: Vec<(&[u32], &[u32])> = Vec::with_capacity(num_tris);
                for &g in &scratch.q_grams {
                    if let Some(&tid) = self.tri_map.get(&g) {
                        let s = self.tri_offsets[tid as usize] as usize;
                        let e = self.tri_offsets[tid as usize + 1] as usize;
                        let full = &self.tri_postings[s..e];
                        let win = slice_range(full, lo_doc, hi_doc);
                        if !win.is_empty() {
                            postings.push((full, win));
                        }
                    }
                }
                postings.sort_unstable_by_key(|(_, win)| win.len());

                // Phase A: Rare-trigram seed to elevate `cur_tau` rapidly.
                let mut scanned_tris = 0usize;
                let mut seed_postings = 0usize;
                let min_seed_tris = postings.len().min(5);
                while scanned_tris < postings.len() {
                    let win = postings[scanned_tris].1;
                    if scanned_tris >= min_seed_tris
                        && seed_postings + win.len() > SEED_POSTING_BUDGET
                    {
                        break;
                    }
                    let w = posting_weight(win.len());
                    {
                        let sc = &mut *scratch;
                        for &doc in win {
                            let slot = &mut sc.counts[doc as usize];
                            if *slot == 0 {
                                sc.touched.push(doc);
                            }
                            let score = (*slot & SCORE_MASK).saturating_add(w).min(SCORE_MASK);
                            *slot = (*slot & EVAL_BIT) | score;
                        }
                    }
                    seed_postings += win.len();
                    scanned_tris += 1;
                }

                // Evaluate top seed candidates immediately.
                self.eval_touched_bucketed(
                    lo_doc,
                    hi_doc,
                    q_len,
                    q_mask,
                    &pattern,
                    domain_filter,
                    base_tau,
                    top_cap,
                    SEED_EVAL_CAP,
                    FAST_STALE_LIMIT,
                    &mut cur_tau,
                    &mut top,
                    &mut scratch,
                );

                // Tighten length window using elevated `cur_tau`.
                let (new_lo, new_hi) = self.length_window(q_len, cur_tau);
                lo_doc = lo_doc.max(new_lo);
                hi_doc = hi_doc.min(new_hi);

                // Confidence-adaptive Phase B budgets: strong matches need little expansion,
                // while hard/held-out queries get deeper recall coverage.
                let best_sim = top.first().map(|x| x.0).unwrap_or(0.0);
                let (expand_budget, expand_eval_cap, stale_limit) = if best_sim >= 0.82 {
                    (
                        FAST_EXPAND_POSTING_BUDGET,
                        FAST_EXPAND_EVAL_CAP,
                        FAST_STALE_LIMIT,
                    )
                } else {
                    (
                        DEEP_EXPAND_POSTING_BUDGET,
                        DEEP_EXPAND_EVAL_CAP,
                        DEEP_STALE_LIMIT,
                    )
                };

                // Phase B: Tightened-window pigeonhole / high-recall expansion.
                if lo_doc < hi_doc && scanned_tris < postings.len() {
                    let tightened_window = (hi_doc - lo_doc) as usize;
                    if tightened_window <= bf_limit {
                        for doc in lo_doc..hi_doc {
                            if (scratch.counts[doc as usize] & EVAL_BIT) == 0 {
                                self.eval_candidate_direct(
                                    doc,
                                    q_len,
                                    q_mask,
                                    &pattern,
                                    domain_filter,
                                    base_tau,
                                    top_cap,
                                    &mut cur_tau,
                                    &mut top,
                                    &mut scratch.dp,
                                );
                            }
                        }
                    } else {
                        let hi_len_now = if cur_tau > 1e-9 {
                            ((q_len as f64) / cur_tau).ceil() as usize
                        } else {
                            self.max_char_len
                        };
                        let max_d = ((hi_len_now as f64) * (1.0 - cur_tau) + 1e-9)
                            .floor()
                            .max(0.0) as usize;
                        let need_tris = (3 * max_d + 1).min(postings.len());

                        let remaining = &mut postings[scanned_tris..];
                        for (full, win) in remaining.iter_mut() {
                            *win = slice_range(full, lo_doc, hi_doc);
                        }
                        remaining.sort_unstable_by_key(|(_, win)| win.len());

                        let mut expand_postings = 0usize;
                        for (_, win) in remaining.iter() {
                            if scanned_tris >= need_tris {
                                break;
                            }
                            if win.is_empty() {
                                scanned_tris += 1;
                                continue;
                            }
                            if expand_postings > 0 && expand_postings + win.len() > expand_budget {
                                break;
                            }
                            let w = posting_weight(win.len());
                            {
                                let sc = &mut *scratch;
                                for &doc in *win {
                                    let slot = &mut sc.counts[doc as usize];
                                    if *slot == 0 {
                                        sc.touched.push(doc);
                                    }
                                    let score =
                                        (*slot & SCORE_MASK).saturating_add(w).min(SCORE_MASK);
                                    *slot = (*slot & EVAL_BIT) | score;
                                }
                            }
                            expand_postings += win.len();
                            scanned_tris += 1;
                        }

                        self.eval_touched_bucketed(
                            lo_doc,
                            hi_doc,
                            q_len,
                            q_mask,
                            &pattern,
                            domain_filter,
                            base_tau,
                            top_cap,
                            expand_eval_cap,
                            stale_limit,
                            &mut cur_tau,
                            &mut top,
                            &mut scratch,
                        );
                    }
                } else if lo_doc < hi_doc {
                    self.eval_touched_bucketed(
                        lo_doc,
                        hi_doc,
                        q_len,
                        q_mask,
                        &pattern,
                        domain_filter,
                        base_tau,
                        top_cap,
                        expand_eval_cap,
                        stale_limit,
                        &mut cur_tau,
                        &mut top,
                        &mut scratch,
                    );
                }
            }

            scratch.cleanup();
        });

        self.materialize_matches(&top, query, &q_plain, locales)
    }

    /// Evaluate a single candidate (caller guarantees it has not been evaluated yet).
    /// Returns `true` if the candidate entered `top`.
    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn eval_candidate_direct(
        &self,
        doc_id: u32,
        q_len: usize,
        q_mask: u64,
        pattern: &QueryPattern,
        domain_filter: Option<&str>,
        base_tau: f64,
        top_cap: usize,
        cur_tau: &mut f64,
        top: &mut Vec<(f64, u32)>,
        dp: &mut DpScratch,
    ) -> bool {
        let entry = &self.entries[doc_id as usize];
        if domain_filter.is_some() && !self.entry_has_domain(entry, domain_filter) {
            return false;
        }

        let c_len = entry.char_len as usize;
        let max_len = q_len.max(c_len);
        let min_len = q_len.min(c_len);
        if max_len == 0 {
            return false;
        }
        // Exact length-ratio upper bound: sim <= min_len / max_len.
        if (min_len as f64) / (max_len as f64) < *cur_tau - 1e-12 {
            return false;
        }

        let max_dist = ((max_len as f64) * (1.0 - *cur_tau) + 1e-9)
            .floor()
            .max(0.0) as usize;

        // Exact 1ns character-presence lower bound before touching `norm_bytes` or Myers!
        let c_mask = entry.char_mask;
        let missing_q = (q_mask & !c_mask).count_ones() as usize;
        let missing_c = (c_mask & !q_mask).count_ones() as usize;
        if missing_q.max(missing_c) > max_dist {
            return false;
        }

        let cand_str = entry_str(&self.norm_bytes, entry);
        let d = pattern.distance_bounded(cand_str, entry.is_ascii, c_len, max_dist, dp);
        if d > max_dist {
            return false;
        }

        let sim = 1.0 - (d as f64 / max_len as f64);
        if sim < base_tau - 1e-12 {
            return false;
        }

        if top.len() < top_cap || sim > top[top.len() - 1].0 + 1e-12 {
            let pos = top
                .iter()
                .position(|&(s, id)| sim > s + 1e-12 || ((sim - s).abs() <= 1e-12 && doc_id < id))
                .unwrap_or(top.len());
            if pos < top_cap {
                top.insert(pos, (sim, doc_id));
                if top.len() > top_cap {
                    top.truncate(top_cap);
                }
                if top.len() == top_cap {
                    *cur_tau = top[top_cap - 1].0.max(base_tau);
                }
                return true;
            }
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    fn eval_touched_bucketed(
        &self,
        mut lo_doc: u32,
        mut hi_doc: u32,
        q_len: usize,
        q_mask: u64,
        pattern: &QueryPattern,
        domain_filter: Option<&str>,
        base_tau: f64,
        top_cap: usize,
        eval_cap: usize,
        stale_limit: usize,
        cur_tau: &mut f64,
        top: &mut Vec<(f64, u32)>,
        scratch: &mut QueryScratch,
    ) {
        if scratch.touched.is_empty() || lo_doc >= hi_doc {
            return;
        }

        // Single-pass O(N) Dice/length-normalized bucket distribution (zero division).
        let mut highest_bucket = 0usize;
        let mut any = false;
        for b in &mut scratch.buckets {
            b.clear();
        }
        {
            let sc = &mut *scratch;
            for &doc in &sc.touched {
                if doc >= lo_doc && doc < hi_doc {
                    let slot = sc.counts[doc as usize];
                    if (slot & EVAL_BIT) == 0 {
                        let raw_score = (slot & SCORE_MASK) as u32;
                        if raw_score > 0 {
                            let c_len = self.entries[doc as usize].char_len as usize;
                            let denom = q_len.max(c_len);
                            // Normalized score scaled into 0..127 (division-free fixed point).
                            let norm_score = ((raw_score * inv_len_fixed(denom)) >> 11) as usize;
                            let b_idx = norm_score.min(NUM_BUCKETS - 1);
                            sc.buckets[b_idx].push(doc);
                            if b_idx > highest_bucket {
                                highest_bucket = b_idx;
                            }
                            any = true;
                        }
                    }
                }
            }
        }
        if !any {
            return;
        }

        // Evaluate from highest normalized overlap bucket down to lowest.
        let mut evals = 0usize;
        let mut stale = 0usize;
        let mut b_idx = highest_bucket + 1;
        while b_idx > 0 && evals < eval_cap {
            b_idx -= 1;
            let len = scratch.buckets[b_idx].len();
            for j in 0..len {
                if evals >= eval_cap {
                    break;
                }
                let doc = scratch.buckets[b_idx][j];
                if doc < lo_doc || doc >= hi_doc {
                    continue;
                }
                if (scratch.counts[doc as usize] & EVAL_BIT) != 0 {
                    continue;
                }
                scratch.counts[doc as usize] |= EVAL_BIT;

                let prev_tau = *cur_tau;
                let improved = self.eval_candidate_direct(
                    doc,
                    q_len,
                    q_mask,
                    pattern,
                    domain_filter,
                    base_tau,
                    top_cap,
                    cur_tau,
                    top,
                    &mut scratch.dp,
                );
                evals += 1;
                if improved {
                    stale = 0;
                    if *cur_tau > prev_tau + 1e-12 {
                        let (new_lo, new_hi) = self.length_window(q_len, *cur_tau);
                        lo_doc = lo_doc.max(new_lo);
                        hi_doc = hi_doc.min(new_hi);
                    }
                } else if top.len() >= top_cap {
                    stale += 1;
                    if stale >= stale_limit {
                        return;
                    }
                }
            }
        }
    }

    fn materialize_matches(
        &self,
        top: &[(f64, u32)],
        query: &TmQuery,
        q_plain: &str,
        locales: &[LocaleId],
    ) -> Vec<TmMatch> {
        let mut ranked: Vec<(u8, f64, bool, bool, u64, TmMatch)> = Vec::with_capacity(top.len());

        for &(sim, doc_id) in top {
            let entry = &self.entries[doc_id as usize];
            let u_start = entry.unit_start as usize;
            let u_end = u_start + entry.unit_len as usize;

            for unit in &self.units[u_start..u_end] {
                if let Some(ref dom) = query.domain
                    && unit.domain.as_deref() != Some(dom.as_str())
                {
                    continue;
                }

                let mut penalties: Vec<MatchPenalty> = Vec::new();
                let unit_source_rt = unit.source_rich_text();

                if let Some(tag_pen) = inline_tag_penalty(&query.source, &unit_source_rt) {
                    penalties.push(tag_pen);
                }

                let raw_exact = q_plain == unit.source_text;
                let norm_exact = (sim - 1.0).abs() < 1e-12;

                let (raw_score, context_matched) = if norm_exact && penalties.is_empty() {
                    if raw_exact {
                        let ctx = (query.prev_context.is_some()
                            && query.prev_context == unit.prev_context)
                            || (query.next_context.is_some()
                                && query.next_context == unit.next_context)
                            || (query.key_context.is_some()
                                && query.key_context == unit.key_context);
                        if ctx { (101u8, true) } else { (100u8, false) }
                    } else {
                        penalties.push(MatchPenalty {
                            reason: "casing_or_whitespace".to_string(),
                            points: 1,
                        });
                        (99u8, false)
                    }
                } else {
                    let base = if norm_exact {
                        100u8
                    } else {
                        (sim * 100.0).round().clamp(0.0, 99.0) as u8
                    };
                    let total_pen: u8 = penalties.iter().map(|p| p.points).sum();
                    (base.saturating_sub(total_pen), false)
                };

                if raw_score < query.min_score {
                    continue;
                }

                let exact_locale = locales[unit.source_locale_idx as usize] == query.source_locale
                    && locales[unit.target_locale_idx as usize] == query.target_locale;

                let origin = if context_matched && unit.origin == MatchOrigin::Tm {
                    MatchOrigin::ContextTm
                } else {
                    unit.origin
                };

                let diff_hints = if raw_exact {
                    Vec::new()
                } else {
                    compute_diff_hints(q_plain, &unit.source_text)
                };

                let m = TmMatch {
                    unit_id: unit.id.clone(),
                    source: unit_source_rt,
                    target: unit.target_rich_text(),
                    score: raw_score,
                    band: MatchBand::from_score(raw_score, context_matched),
                    origin,
                    penalties,
                    context_matched,
                    diff_hints,
                };
                ranked.push((
                    raw_score,
                    sim,
                    context_matched,
                    exact_locale,
                    unit.usage_count,
                    m,
                ));
            }
        }

        ranked.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.total_cmp(&a.1))
                .then_with(|| b.2.cmp(&a.2))
                .then_with(|| b.3.cmp(&a.3))
                .then_with(|| b.4.cmp(&a.4))
                .then_with(|| a.5.unit_id.cmp(&b.5.unit_id))
        });
        ranked.truncate(query.max_results);
        ranked.into_iter().map(|r| r.5).collect()
    }
}

#[inline]
fn entry_bytes<'a>(arena: &'a [u8], entry: &SourceEntry) -> &'a [u8] {
    let s = entry.norm_start as usize;
    &arena[s..s + entry.norm_len as usize]
}

#[inline]
fn entry_str<'a>(arena: &'a [u8], entry: &SourceEntry) -> &'a str {
    std::str::from_utf8(entry_bytes(arena, entry)).unwrap_or("")
}

#[inline]
fn slice_range(postings: &[u32], lo_doc: u32, hi_doc: u32) -> &[u32] {
    if postings.is_empty() || postings[postings.len() - 1] < lo_doc || postings[0] >= hi_doc {
        return &[];
    }
    let start = postings.partition_point(|&d| d < lo_doc);
    let end = start + postings[start..].partition_point(|&d| d < hi_doc);
    &postings[start..end]
}

#[inline]
fn posting_weight(len: usize) -> u16 {
    if len <= 24 {
        10
    } else if len <= 100 {
        6
    } else if len <= 400 {
        4
    } else if len <= 1500 {
        2
    } else {
        1
    }
}

/// Complete multi-locale in-memory Translation Memory search index (`Send + Sync`).
#[derive(Debug, Default)]
pub struct TmIndex {
    locales: Vec<LocaleId>,
    by_pair: Vec<(String, String, LocaleIndex)>,
    total_units: usize,
}

impl TmIndex {
    /// Build a `TmIndex` from raw stored units and interned locale table.
    pub fn build(locales: Vec<LocaleId>, units: Vec<StoredUnit>) -> Self {
        let total_units = units.len();
        let mut grouped: HashMap<(String, String), Vec<StoredUnit>> = HashMap::new();
        for u in units {
            let sl = locales[u.source_locale_idx as usize].language.clone();
            let tl = locales[u.target_locale_idx as usize].language.clone();
            grouped.entry((sl, tl)).or_default().push(u);
        }

        let by_pair = grouped
            .into_iter()
            .map(|((sl, tl), group)| (sl, tl, LocaleIndex::build(group)))
            .collect();

        Self {
            locales,
            by_pair,
            total_units,
        }
    }

    /// Total number of indexed TM units across all locale pairs.
    pub fn len(&self) -> usize {
        self.total_units
    }

    /// True if no TM units are indexed.
    pub fn is_empty(&self) -> bool {
        self.total_units == 0
    }

    /// Query ranked exact (101%/100%) and fuzzy matches for `query`.
    #[inline]
    pub fn query(&self, query: &TmQuery) -> Vec<TmMatch> {
        let sl = query.source_locale.language.as_str();
        let tl = query.target_locale.language.as_str();
        for (pair_s, pair_t, idx) in &self.by_pair {
            if pair_s == sl && pair_t == tl {
                return idx.search(query, &self.locales);
            }
        }
        Vec::new()
    }

    /// Case-insensitive sub-segment concordance search across stored source or target text.
    pub fn concordance(&self, term: &str, locale: &LocaleId, limit: usize) -> Vec<TmUnit> {
        let needle = normalize_text(term);
        if needle.is_empty() || limit == 0 {
            return Vec::new();
        }
        let target_lang = locale.language.as_str();
        let mut exact_word_hits: Vec<TmUnit> = Vec::new();
        let mut substr_hits: Vec<TmUnit> = Vec::new();

        for (sl, tl, idx) in &self.by_pair {
            let check_src = sl == target_lang;
            let check_trg = tl == target_lang;
            if !check_src && !check_trg {
                continue;
            }
            for unit in &idx.units {
                let mut matched = false;
                let mut word_hit = false;

                if check_src {
                    let norm_s = normalize_text(&unit.source_text);
                    if let Some(pos) = norm_s.find(&needle) {
                        matched = true;
                        if is_word_boundary(&norm_s, pos, needle.len()) {
                            word_hit = true;
                        }
                    }
                }
                if !word_hit && check_trg {
                    let norm_t = normalize_text(&unit.target_text);
                    if let Some(pos) = norm_t.find(&needle) {
                        matched = true;
                        if is_word_boundary(&norm_t, pos, needle.len()) {
                            word_hit = true;
                        }
                    }
                }

                if matched {
                    if word_hit {
                        exact_word_hits.push(unit.to_tm_unit(&self.locales));
                        if exact_word_hits.len() >= limit {
                            return exact_word_hits;
                        }
                    } else if substr_hits.len() < limit {
                        substr_hits.push(unit.to_tm_unit(&self.locales));
                    }
                }
            }
        }

        let remaining = limit.saturating_sub(exact_word_hits.len());
        exact_word_hits.extend(substr_hits.into_iter().take(remaining));
        exact_word_hits
    }
}

fn is_word_boundary(haystack: &str, byte_pos: usize, byte_len: usize) -> bool {
    let before_ok = haystack[..byte_pos]
        .chars()
        .next_back()
        .is_none_or(|c| !c.is_alphanumeric());
    let after_ok = haystack[byte_pos + byte_len..]
        .chars()
        .next()
        .is_none_or(|c| !c.is_alphanumeric());
    before_ok && after_ok
}
