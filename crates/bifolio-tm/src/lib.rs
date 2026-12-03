//! SQLite-backed Translation Memory & leverage engine (Walking Skeleton).

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use bifolio_core::{
    BifolioError, Document, LeverageBucket, LeverageReport, LocaleId, MatchBand, MatchOrigin,
    Result, RichText, TmMatch, TmQuery, TmStore, TmUnit, WordCountStats,
};
use rusqlite::{Connection, params};

/// Walking-skeleton SQLite TM store implementing `bifolio_core::TmStore`.
#[derive(Debug)]
pub struct SqliteTmStore {
    conn: Connection,
}

impl SqliteTmStore {
    /// Open or create a persistent SQLite TM database at `path`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path).map_err(|e| BifolioError::Storage(e.to_string()))?;
        let store = Self { conn };
        store.init_schema()?;
        Ok(store)
    }

    /// Create an in-memory SQLite TM database (for tests or transient pipeline runs).
    pub fn open_in_memory() -> Result<Self> {
        let conn =
            Connection::open_in_memory().map_err(|e| BifolioError::Storage(e.to_string()))?;
        let store = Self { conn };
        store.init_schema()?;
        Ok(store)
    }

    fn init_schema(&self) -> Result<()> {
        self.conn
            .execute_batch(
                "PRAGMA journal_mode = WAL;
                 CREATE TABLE IF NOT EXISTS tm_units (
                     id TEXT PRIMARY KEY,
                     source_locale TEXT NOT NULL,
                     target_locale TEXT NOT NULL,
                     source_text TEXT NOT NULL,
                     target_text TEXT NOT NULL,
                     source_len INTEGER NOT NULL,
                     prev_context TEXT,
                     next_context TEXT,
                     key_context TEXT,
                     origin TEXT NOT NULL,
                     domain TEXT,
                     usage_count INTEGER NOT NULL DEFAULT 1
                 );
                 CREATE INDEX IF NOT EXISTS idx_tm_locales_len
                     ON tm_units(source_locale, target_locale, source_len);
                 CREATE INDEX IF NOT EXISTS idx_tm_exact
                     ON tm_units(source_locale, target_locale, source_text);",
            )
            .map_err(|e| BifolioError::Storage(e.to_string()))
    }

    /// Bulk-insert `TmUnit`s inside a single SQLite transaction.
    pub fn insert_batch(&mut self, units: &[TmUnit]) -> Result<usize> {
        let tx = self
            .conn
            .transaction()
            .map_err(|e| BifolioError::Storage(e.to_string()))?;
        {
            let mut stmt = tx
                .prepare(
                    "INSERT OR REPLACE INTO tm_units
                     (id, source_locale, target_locale, source_text, target_text, source_len,
                      prev_context, next_context, key_context, origin, domain, usage_count)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                )
                .map_err(|e| BifolioError::Storage(e.to_string()))?;

            for u in units {
                let src = u.source.plain_text();
                let trg = u.target.plain_text();
                let origin =
                    serde_json::to_string(&u.origin).unwrap_or_else(|_| "\"tm\"".to_string());
                stmt.execute(params![
                    u.id,
                    u.source_locale.canonical(),
                    u.target_locale.canonical(),
                    src,
                    trg,
                    src.chars().count() as i64,
                    u.prev_context,
                    u.next_context,
                    u.key_context,
                    origin,
                    u.domain,
                    u.usage_count as i64,
                ])
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            }
        }
        tx.commit()
            .map_err(|e| BifolioError::Storage(e.to_string()))?;
        Ok(units.len())
    }

    /// Export all stored `TmUnit`s (optionally filtered by source/target locale).
    pub fn export_units(
        &self,
        source_locale: Option<&LocaleId>,
        target_locale: Option<&LocaleId>,
    ) -> Result<Vec<TmUnit>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, source_locale, target_locale, source_text, target_text,
                        prev_context, next_context, key_context, origin, domain, usage_count
                 FROM tm_units",
            )
            .map_err(|e| BifolioError::Storage(e.to_string()))?;

        let rows = stmt
            .query_map([], |row| {
                let id: String = row.get(0)?;
                let src_l: String = row.get(1)?;
                let trg_l: String = row.get(2)?;
                let src_t: String = row.get(3)?;
                let trg_t: String = row.get(4)?;
                let prev_c: Option<String> = row.get(5)?;
                let next_c: Option<String> = row.get(6)?;
                let key_c: Option<String> = row.get(7)?;
                let origin_s: String = row.get(8)?;
                let domain: Option<String> = row.get(9)?;
                let usage: i64 = row.get(10)?;
                Ok((
                    id, src_l, trg_l, src_t, trg_t, prev_c, next_c, key_c, origin_s, domain, usage,
                ))
            })
            .map_err(|e| BifolioError::Storage(e.to_string()))?;

        let mut out = Vec::new();
        for row in rows {
            let (id, src_l, trg_l, src_t, trg_t, prev_c, next_c, key_c, origin_s, domain, usage) =
                row.map_err(|e| BifolioError::Storage(e.to_string()))?;
            let sl = LocaleId::parse(&src_l)?;
            let tl = LocaleId::parse(&trg_l)?;
            if source_locale.is_some_and(|f| !sl.same_language(f)) {
                continue;
            }
            if target_locale.is_some_and(|f| !tl.same_language(f)) {
                continue;
            }
            let origin: MatchOrigin = serde_json::from_str(&origin_s).unwrap_or(MatchOrigin::Tm);
            out.push(TmUnit {
                id,
                source_locale: sl,
                target_locale: tl,
                source: RichText::plain(src_t),
                target: RichText::plain(trg_t),
                prev_context: prev_c,
                next_context: next_c,
                key_context: key_c,
                origin,
                domain,
                project: None,
                created_by: None,
                created_at: None,
                updated_by: None,
                updated_at: None,
                usage_count: usage.max(0) as u64,
                metadata: BTreeMap::new(),
            });
        }
        Ok(out)
    }
}

impl TmStore for SqliteTmStore {
    fn upsert(&mut self, unit: TmUnit) -> Result<String> {
        let id = unit.id.clone();
        self.insert_batch(&[unit])?;
        Ok(id)
    }

    fn query(&self, query: &TmQuery) -> Result<Vec<TmMatch>> {
        let q_text = query.source.plain_text();
        let q_len = q_text.chars().count();
        if q_len == 0 {
            return Ok(Vec::new());
        }

        let min_ratio = (query.min_score as f64) / 100.0;
        let min_len = ((q_len as f64) * min_ratio).floor().max(1.0) as i64;
        let max_len = if min_ratio > 0.0 {
            ((q_len as f64) / min_ratio).ceil() as i64
        } else {
            i64::MAX
        };

        let src_prefix = format!("{}%", query.source_locale.language);
        let trg_prefix = format!("{}%", query.target_locale.language);

        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, source_text, target_text, prev_context, next_context, key_context, origin
                 FROM tm_units
                 WHERE source_locale LIKE ?1 AND target_locale LIKE ?2
                   AND source_len BETWEEN ?3 AND ?4
                 LIMIT 2500",
            )
            .map_err(|e| BifolioError::Storage(e.to_string()))?;

        let rows = stmt
            .query_map(params![src_prefix, trg_prefix, min_len, max_len], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, String>(6)?,
                ))
            })
            .map_err(|e| BifolioError::Storage(e.to_string()))?;

        let mut matches = Vec::new();
        for row in rows {
            let (id, src, trg, prev_c, next_c, key_c, origin_s) =
                row.map_err(|e| BifolioError::Storage(e.to_string()))?;
            let raw_score = similarity_pct(&q_text, &src);
            if raw_score < query.min_score {
                continue;
            }
            let context_matched = raw_score == 100
                && ((query.prev_context.is_some() && query.prev_context == prev_c)
                    || (query.next_context.is_some() && query.next_context == next_c)
                    || (query.key_context.is_some() && query.key_context == key_c));
            let score = if context_matched { 101 } else { raw_score };
            let origin: MatchOrigin = serde_json::from_str(&origin_s).unwrap_or(MatchOrigin::Tm);
            matches.push(TmMatch {
                unit_id: id,
                source: RichText::plain(src),
                target: RichText::plain(trg),
                score,
                band: MatchBand::from_score(score, context_matched),
                origin,
                penalties: Vec::new(),
                context_matched,
                diff_hints: Vec::new(),
            });
        }

        matches.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| a.unit_id.cmp(&b.unit_id))
        });
        matches.truncate(query.max_results);
        Ok(matches)
    }

    fn concordance(&self, term: &str, locale: &LocaleId, limit: usize) -> Result<Vec<TmUnit>> {
        let like_term = format!("%{term}%");
        let lang_like = format!("{}%", locale.language);
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, source_locale, target_locale, source_text, target_text, origin, usage_count
                 FROM tm_units
                 WHERE (source_locale LIKE ?1 AND source_text LIKE ?2)
                    OR (target_locale LIKE ?1 AND target_text LIKE ?2)
                 LIMIT ?3",
            )
            .map_err(|e| BifolioError::Storage(e.to_string()))?;

        let rows = stmt
            .query_map(params![lang_like, like_term, limit as i64], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, i64>(6)?,
                ))
            })
            .map_err(|e| BifolioError::Storage(e.to_string()))?;

        let mut out = Vec::new();
        for row in rows {
            let (id, sl, tl, st, tt, orig, usage) =
                row.map_err(|e| BifolioError::Storage(e.to_string()))?;
            out.push(TmUnit {
                id,
                source_locale: LocaleId::parse(&sl)?,
                target_locale: LocaleId::parse(&tl)?,
                source: RichText::plain(st),
                target: RichText::plain(tt),
                prev_context: None,
                next_context: None,
                key_context: None,
                origin: serde_json::from_str(&orig).unwrap_or(MatchOrigin::Tm),
                domain: None,
                project: None,
                created_by: None,
                created_at: None,
                updated_by: None,
                updated_at: None,
                usage_count: usage.max(0) as u64,
                metadata: BTreeMap::new(),
            });
        }
        Ok(out)
    }

    fn leverage(&self, doc: &Document, min_score: u8) -> Result<LeverageReport> {
        let target_locale = doc
            .target_locale
            .clone()
            .unwrap_or_else(|| doc.source_locale.clone());
        let mut total = WordCountStats::default();
        let mut repetitions = WordCountStats::default();
        let mut seen_sources: HashSet<String> = HashSet::new();
        let mut band_counts: BTreeMap<MatchBand, (usize, usize, usize)> = BTreeMap::new();

        for (_, unit, seg) in doc.all_segments() {
            let src_txt = seg.source.plain_text();
            let words = count_words(&src_txt);
            let chars = src_txt.chars().count();
            total.segments += 1;
            total.source_words += words;
            total.source_chars += chars;
            if let Some(ref trg) = seg.target {
                let tt = trg.plain_text();
                total.target_words += count_words(&tt);
                total.target_chars += tt.chars().count();
            }

            let band = if !seen_sources.insert(src_txt.clone()) {
                repetitions.segments += 1;
                repetitions.source_words += words;
                repetitions.source_chars += chars;
                MatchBand::Repetition
            } else {
                let q = TmQuery {
                    source: seg.source.clone(),
                    source_locale: doc.source_locale.clone(),
                    target_locale: target_locale.clone(),
                    prev_context: None,
                    next_context: None,
                    key_context: unit.key.clone(),
                    min_score,
                    max_results: 1,
                    domain: None,
                };
                self.query(&q)?
                    .first()
                    .map(|m| m.band)
                    .unwrap_or(MatchBand::NoMatch)
            };

            let entry = band_counts.entry(band).or_insert((0, 0, 0));
            entry.0 += 1;
            entry.1 += words;
            entry.2 += chars;
        }

        let mut buckets = Vec::new();
        let mut weighted_total = 0.0f64;
        for (band, (segs, words, chars)) in band_counts {
            let ww = (words as f64) * band.default_weight();
            weighted_total += ww;
            buckets.push(LeverageBucket {
                band,
                segments: segs,
                words,
                chars,
                weighted_words: ww,
            });
        }

        let savings_pct = if total.source_words > 0 {
            ((1.0 - (weighted_total / total.source_words as f64)) * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };

        Ok(LeverageReport {
            source_locale: doc.source_locale.clone(),
            target_locale,
            total,
            buckets,
            repetitions,
            weighted_word_count: weighted_total,
            estimated_savings_pct: savings_pct,
        })
    }

    fn count(&self) -> Result<usize> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM tm_units", [], |row| row.get(0))
            .map_err(|e| BifolioError::Storage(e.to_string()))?;
        Ok(count.max(0) as usize)
    }
}

fn count_words(text: &str) -> usize {
    text.split_whitespace().count()
}

fn similarity_pct(a: &str, b: &str) -> u8 {
    if a == b {
        return 100;
    }
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let max_len = a_chars.len().max(b_chars.len());
    if max_len == 0 {
        return 100;
    }
    let dist = levenshtein(&a_chars, &b_chars);
    let sim = 1.0 - (dist as f64 / max_len as f64);
    (sim * 100.0).round().clamp(0.0, 99.0) as u8
}

fn levenshtein(a: &[char], b: &[char]) -> usize {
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
