//! High-speed Translation Memory (TMX 1.4b), fuzzy match scoring, leverage analysis,
//! and TBX v3 terminology engine (`bifolio-tm`).

pub mod distance;
pub mod glossary;
pub mod index;
pub mod tmx;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::Path;
use std::sync::RwLock;

use bifolio_core::{
    BifolioError, Document, LeverageBucket, LeverageReport, LocaleId, MatchBand, MatchOrigin,
    Result, RichText, TmMatch, TmQuery, TmStore, TmUnit, WordCountStats,
};
use rusqlite::{Connection, params};

use crate::distance::normalize_text;
use crate::index::{StoredUnit, TmIndex};

#[derive(Debug, Default)]
struct IndexCache {
    dirty: bool,
    index: TmIndex,
}

/// High-speed SQLite-backed Translation Memory store with an in-memory length-bucketed
/// trigram/bigram + Myers bit-parallel search index.
#[derive(Debug)]
pub struct SqliteTmStore {
    conn: Connection,
    cache: RwLock<IndexCache>,
}

impl SqliteTmStore {
    /// Open or create a persistent SQLite TM database at `path` and warm the in-memory search index.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path).map_err(|e| BifolioError::Storage(e.to_string()))?;
        let store = Self {
            conn,
            cache: RwLock::new(IndexCache {
                dirty: true,
                index: TmIndex::default(),
            }),
        };
        store.init_schema()?;
        store.ensure_index()?;
        Ok(store)
    }

    /// Create an in-memory SQLite TM database (for tests or transient pipeline runs).
    pub fn open_in_memory() -> Result<Self> {
        let conn =
            Connection::open_in_memory().map_err(|e| BifolioError::Storage(e.to_string()))?;
        let store = Self {
            conn,
            cache: RwLock::new(IndexCache {
                dirty: false,
                index: TmIndex::default(),
            }),
        };
        store.init_schema()?;
        Ok(store)
    }

    fn init_schema(&self) -> Result<()> {
        self.conn
            .execute_batch(
                "PRAGMA journal_mode = WAL;
                 PRAGMA synchronous = NORMAL;
                 PRAGMA temp_store = MEMORY;
                 PRAGMA cache_size = -64000;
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
                     usage_count INTEGER NOT NULL DEFAULT 1,
                     source_rich_json TEXT,
                     target_rich_json TEXT,
                     project TEXT,
                     created_by TEXT,
                     created_at TEXT,
                     updated_by TEXT,
                     updated_at TEXT,
                     metadata_json TEXT
                 );",
            )
            .map_err(|e| BifolioError::Storage(e.to_string()))?;

        // Backward-compatible schema upgrade for older walking-skeleton databases.
        let existing_cols = self.table_columns("tm_units")?;
        let extra_cols = [
            ("source_rich_json", "TEXT"),
            ("target_rich_json", "TEXT"),
            ("project", "TEXT"),
            ("created_by", "TEXT"),
            ("created_at", "TEXT"),
            ("updated_by", "TEXT"),
            ("updated_at", "TEXT"),
            ("metadata_json", "TEXT"),
        ];
        for (col, ty) in extra_cols {
            if !existing_cols.contains(col) {
                self.conn
                    .execute(&format!("ALTER TABLE tm_units ADD COLUMN {col} {ty}"), [])
                    .map_err(|e| BifolioError::Storage(e.to_string()))?;
            }
        }
        Ok(())
    }

    fn table_columns(&self, table: &str) -> Result<HashSet<String>> {
        let mut stmt = self
            .conn
            .prepare(&format!("PRAGMA table_info({table})"))
            .map_err(|e| BifolioError::Storage(e.to_string()))?;
        let cols = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(|e| BifolioError::Storage(e.to_string()))?;
        let mut set = HashSet::new();
        for col in cols {
            set.insert(col.map_err(|e| BifolioError::Storage(e.to_string()))?);
        }
        Ok(set)
    }

    fn load_index(&self) -> Result<TmIndex> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, source_locale, target_locale, source_text, target_text,
                        prev_context, next_context, key_context, origin, domain, usage_count,
                        source_rich_json, target_rich_json
                 FROM tm_units",
            )
            .map_err(|e| BifolioError::Storage(e.to_string()))?;

        let mut locale_intern: HashMap<String, u16> = HashMap::new();
        let mut locales: Vec<LocaleId> = Vec::new();
        let mut units: Vec<StoredUnit> = Vec::new();

        let mut rows = stmt
            .query([])
            .map_err(|e| BifolioError::Storage(e.to_string()))?;

        while let Some(row) = rows
            .next()
            .map_err(|e| BifolioError::Storage(e.to_string()))?
        {
            let id: String = row
                .get(0)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let src_l: String = row
                .get(1)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let trg_l: String = row
                .get(2)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let source_text: String = row
                .get(3)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let target_text: String = row
                .get(4)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let prev_context: Option<String> = row
                .get(5)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let next_context: Option<String> = row
                .get(6)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let key_context: Option<String> = row
                .get(7)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let origin_s: String = row
                .get(8)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let domain: Option<String> = row
                .get(9)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let usage: i64 = row
                .get(10)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let source_rich_json: Option<String> = row
                .get(11)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let target_rich_json: Option<String> = row
                .get(12)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;

            let source_locale_idx = intern_locale(&src_l, &mut locale_intern, &mut locales)?;
            let target_locale_idx = intern_locale(&trg_l, &mut locale_intern, &mut locales)?;

            let source_rich = source_rich_json
                .as_deref()
                .and_then(|s| serde_json::from_str::<RichText>(s).ok())
                .map(Box::new);
            let target_rich = target_rich_json
                .as_deref()
                .and_then(|s| serde_json::from_str::<RichText>(s).ok())
                .map(Box::new);

            units.push(StoredUnit {
                id,
                source_locale_idx,
                target_locale_idx,
                source_text,
                target_text,
                source_rich,
                target_rich,
                prev_context,
                next_context,
                key_context,
                origin: parse_origin_fast(&origin_s),
                domain,
                usage_count: usage.max(0) as u64,
            });
        }

        Ok(TmIndex::build(locales, units))
    }

    fn ensure_index(&self) -> Result<()> {
        {
            let guard = self
                .cache
                .read()
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            if !guard.dirty {
                return Ok(());
            }
        }
        let built = self.load_index()?;
        let mut guard = self
            .cache
            .write()
            .map_err(|e| BifolioError::Storage(e.to_string()))?;
        guard.index = built;
        guard.dirty = false;
        Ok(())
    }

    fn mark_dirty(&self) -> Result<()> {
        let mut guard = self
            .cache
            .write()
            .map_err(|e| BifolioError::Storage(e.to_string()))?;
        guard.dirty = true;
        Ok(())
    }

    /// Bulk-insert `TmUnit`s inside a single high-speed SQLite transaction.
    pub fn insert_batch(&mut self, units: &[TmUnit]) -> Result<usize> {
        if units.is_empty() {
            return Ok(0);
        }
        let bulk = units.len() >= 500;
        if bulk {
            let _ = self.conn.execute_batch("PRAGMA synchronous = OFF;");
        }

        let res = (|| -> Result<usize> {
            let tx = self
                .conn
                .transaction()
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            {
                let mut stmt = tx
                    .prepare(
                        "INSERT OR REPLACE INTO tm_units
                         (id, source_locale, target_locale, source_text, target_text, source_len,
                          prev_context, next_context, key_context, origin, domain, usage_count,
                          source_rich_json, target_rich_json, project, created_by, created_at,
                          updated_by, updated_at, metadata_json)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12,
                                 ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)",
                    )
                    .map_err(|e| BifolioError::Storage(e.to_string()))?;

                for u in units {
                    let src = u.source.plain_text();
                    let trg = u.target.plain_text();
                    let src_len = if src.is_ascii() {
                        src.len()
                    } else {
                        src.chars().count()
                    } as i64;
                    let origin = encode_origin_fast(u.origin);
                    let src_rich_json = if u.source.tags().is_empty() {
                        None
                    } else {
                        serde_json::to_string(&u.source).ok()
                    };
                    let trg_rich_json = if u.target.tags().is_empty() {
                        None
                    } else {
                        serde_json::to_string(&u.target).ok()
                    };
                    let meta_json = if u.metadata.is_empty() {
                        None
                    } else {
                        serde_json::to_string(&u.metadata).ok()
                    };

                    stmt.execute(params![
                        u.id,
                        u.source_locale.canonical(),
                        u.target_locale.canonical(),
                        src,
                        trg,
                        src_len,
                        u.prev_context,
                        u.next_context,
                        u.key_context,
                        origin,
                        u.domain,
                        u.usage_count as i64,
                        src_rich_json,
                        trg_rich_json,
                        u.project,
                        u.created_by,
                        u.created_at,
                        u.updated_by,
                        u.updated_at,
                        meta_json,
                    ])
                    .map_err(|e| BifolioError::Storage(e.to_string()))?;
                }
            }
            tx.commit()
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            Ok(units.len())
        })();

        if bulk {
            let _ = self.conn.execute_batch("PRAGMA synchronous = NORMAL;");
        }

        let count = res?;
        self.mark_dirty()?;
        Ok(count)
    }

    /// Remove the unit with this ID, returning whether it was stored.
    pub fn remove(&mut self, id: &str) -> Result<bool> {
        let removed = self
            .conn
            .execute("DELETE FROM tm_units WHERE id = ?1", params![id])
            .map_err(|e| BifolioError::Storage(e.to_string()))?;
        if removed > 0 {
            self.mark_dirty()?;
        }
        Ok(removed > 0)
    }

    /// Stream-import a TMX 1.4b file directly into this SQLite TM store.
    pub fn import_tmx_file(&mut self, path: impl AsRef<Path>) -> Result<usize> {
        let file = File::open(path)?;
        let reader = BufReader::with_capacity(64 * 1024, file);
        let units = tmx::parse_tmx_stream(reader)?;
        self.insert_batch(&units)
    }

    /// Export all stored `TmUnit`s (optionally filtered by source/target language).
    pub fn export_units(
        &self,
        source_locale: Option<&LocaleId>,
        target_locale: Option<&LocaleId>,
    ) -> Result<Vec<TmUnit>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, source_locale, target_locale, source_text, target_text,
                        prev_context, next_context, key_context, origin, domain, usage_count,
                        source_rich_json, target_rich_json, project, created_by, created_at,
                        updated_by, updated_at, metadata_json
                 FROM tm_units",
            )
            .map_err(|e| BifolioError::Storage(e.to_string()))?;

        let mut locale_cache: HashMap<String, LocaleId> = HashMap::new();
        let mut out = Vec::new();
        let mut rows = stmt
            .query([])
            .map_err(|e| BifolioError::Storage(e.to_string()))?;

        while let Some(row) = rows
            .next()
            .map_err(|e| BifolioError::Storage(e.to_string()))?
        {
            let id: String = row
                .get(0)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let src_l: String = row
                .get(1)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let trg_l: String = row
                .get(2)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;

            let sl = parse_locale_cached(&src_l, &mut locale_cache)?;
            if source_locale.is_some_and(|f| !sl.same_language(f)) {
                continue;
            }
            let tl = parse_locale_cached(&trg_l, &mut locale_cache)?;
            if target_locale.is_some_and(|f| !tl.same_language(f)) {
                continue;
            }

            let src_t: String = row
                .get(3)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let trg_t: String = row
                .get(4)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let prev_c: Option<String> = row
                .get(5)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let next_c: Option<String> = row
                .get(6)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let key_c: Option<String> = row
                .get(7)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let origin_s: String = row
                .get(8)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let domain: Option<String> = row
                .get(9)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let usage: i64 = row
                .get(10)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let src_rich_json: Option<String> = row
                .get(11)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let trg_rich_json: Option<String> = row
                .get(12)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let project: Option<String> = row
                .get(13)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let created_by: Option<String> = row
                .get(14)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let created_at: Option<String> = row
                .get(15)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let updated_by: Option<String> = row
                .get(16)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let updated_at: Option<String> = row
                .get(17)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;
            let metadata_json: Option<String> = row
                .get(18)
                .map_err(|e| BifolioError::Storage(e.to_string()))?;

            let source = src_rich_json
                .as_deref()
                .and_then(|s| serde_json::from_str::<RichText>(s).ok())
                .unwrap_or_else(|| RichText::plain(src_t));
            let target = trg_rich_json
                .as_deref()
                .and_then(|s| serde_json::from_str::<RichText>(s).ok())
                .unwrap_or_else(|| RichText::plain(trg_t));
            let metadata: BTreeMap<String, String> = metadata_json
                .as_deref()
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_default();

            out.push(TmUnit {
                id,
                source_locale: sl,
                target_locale: tl,
                source,
                target,
                prev_context: prev_c,
                next_context: next_c,
                key_context: key_c,
                origin: parse_origin_fast(&origin_s),
                domain,
                project,
                created_by,
                created_at,
                updated_by,
                updated_at,
                usage_count: usage.max(0) as u64,
                metadata,
            });
        }
        Ok(out)
    }

    /// Stream-export stored units to a DTD-valid TMX 1.4b file at `path`.
    pub fn export_tmx_file(
        &self,
        path: impl AsRef<Path>,
        source_locale: Option<&LocaleId>,
        target_locale: Option<&LocaleId>,
    ) -> Result<usize> {
        let units = self.export_units(source_locale, target_locale)?;
        let srclang = source_locale
            .cloned()
            .or_else(|| units.first().map(|u| u.source_locale.clone()))
            .unwrap_or(LocaleId::parse("en")?);
        let file = File::create(path)?;
        let writer = BufWriter::with_capacity(64 * 1024, file);
        tmx::write_tmx_stream(writer, &units, &srclang)
    }

    /// Execute a batch of `TmQuery` requests in parallel across available CPU cores.
    pub fn query_batch(&self, queries: &[TmQuery]) -> Result<Vec<Vec<TmMatch>>> {
        self.ensure_index()?;
        let guard = self
            .cache
            .read()
            .map_err(|e| BifolioError::Storage(e.to_string()))?;
        let index = &guard.index;
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .min(queries.len().max(1));
        if threads <= 1 || queries.len() < 16 {
            return Ok(queries.iter().map(|q| index.query(q)).collect());
        }
        let chunk_size = queries.len().div_ceil(threads);
        let results: Vec<Vec<TmMatch>> = std::thread::scope(|s| {
            let handles: Vec<_> = queries
                .chunks(chunk_size)
                .map(|chunk| {
                    s.spawn(move || {
                        chunk
                            .iter()
                            .map(|q| index.query(q))
                            .collect::<Vec<Vec<TmMatch>>>()
                    })
                })
                .collect();
            let mut out = Vec::with_capacity(queries.len());
            for h in handles {
                if let Ok(part) = h.join() {
                    out.extend(part);
                }
            }
            out
        });
        Ok(results)
    }
}

impl TmStore for SqliteTmStore {
    fn upsert(&mut self, unit: TmUnit) -> Result<String> {
        let id = unit.id.clone();
        self.insert_batch(&[unit])?;
        Ok(id)
    }

    fn query(&self, query: &TmQuery) -> Result<Vec<TmMatch>> {
        self.ensure_index()?;
        let guard = self
            .cache
            .read()
            .map_err(|e| BifolioError::Storage(e.to_string()))?;
        Ok(guard.index.query(query))
    }

    fn concordance(&self, term: &str, locale: &LocaleId, limit: usize) -> Result<Vec<TmUnit>> {
        self.ensure_index()?;
        let guard = self
            .cache
            .read()
            .map_err(|e| BifolioError::Storage(e.to_string()))?;
        Ok(guard.index.concordance(term, locale, limit))
    }

    fn leverage(&self, doc: &Document, min_score: u8) -> Result<LeverageReport> {
        self.ensure_index()?;
        let target_locale = doc
            .target_locale
            .clone()
            .unwrap_or_else(|| doc.source_locale.clone());

        struct SegInfo {
            source: RichText,
            plain: String,
            words: usize,
            chars: usize,
            key_context: Option<String>,
            prev_context: Option<String>,
            next_context: Option<String>,
            is_repetition: bool,
        }

        let mut total = WordCountStats::default();
        let mut repetitions = WordCountStats::default();
        let mut seen_sources: HashSet<String> = HashSet::new();

        // Collect all segments with surrounding prev/next context for 101% ICE detection.
        let flat_segs: Vec<(
            &bifolio_core::TranslationUnit,
            &bifolio_core::Segment,
            String,
        )> = doc
            .all_segments()
            .map(|(_, u, s)| (u, s, s.source.plain_text()))
            .collect();

        let mut infos: Vec<SegInfo> = Vec::with_capacity(flat_segs.len());
        for (i, (unit, seg, src_txt)) in flat_segs.iter().enumerate() {
            let words = count_words(src_txt);
            let chars = src_txt.chars().count();
            total.segments += 1;
            total.source_words += words;
            total.source_chars += chars;
            if let Some(ref trg) = seg.target {
                let tt = trg.plain_text();
                total.target_words += count_words(&tt);
                total.target_chars += tt.chars().count();
            }

            let norm_key = normalize_text(src_txt);
            let is_rep = !norm_key.is_empty() && !seen_sources.insert(norm_key);
            if is_rep {
                repetitions.segments += 1;
                repetitions.source_words += words;
                repetitions.source_chars += chars;
            }

            let prev_context = if i > 0 {
                Some(flat_segs[i - 1].2.clone())
            } else {
                None
            };
            let next_context = if i + 1 < flat_segs.len() {
                Some(flat_segs[i + 1].2.clone())
            } else {
                None
            };

            infos.push(SegInfo {
                source: seg.source.clone(),
                plain: src_txt.clone(),
                words,
                chars,
                key_context: unit.key.clone(),
                prev_context,
                next_context,
                is_repetition: is_rep,
            });
        }

        // Parallel TM lookup across all unique segments.
        let guard = self
            .cache
            .read()
            .map_err(|e| BifolioError::Storage(e.to_string()))?;
        let index = &guard.index;
        let src_locale = &doc.source_locale;
        let trg_locale = &target_locale;

        let eval_band = |info: &SegInfo| -> MatchBand {
            if info.is_repetition {
                return MatchBand::Repetition;
            }
            if info.plain.trim().is_empty() {
                return MatchBand::NoMatch;
            }
            let q = TmQuery {
                source: info.source.clone(),
                source_locale: src_locale.clone(),
                target_locale: trg_locale.clone(),
                prev_context: info.prev_context.clone(),
                next_context: info.next_context.clone(),
                key_context: info.key_context.clone(),
                min_score,
                max_results: 1,
                domain: None,
            };
            index
                .query(&q)
                .first()
                .map(|m| m.band)
                .unwrap_or(MatchBand::NoMatch)
        };

        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .min(infos.len().max(1));
        let bands: Vec<MatchBand> = if threads <= 1 || infos.len() < 32 {
            infos.iter().map(&eval_band).collect()
        } else {
            let chunk_size = infos.len().div_ceil(threads);
            std::thread::scope(|s| {
                let handles: Vec<_> = infos
                    .chunks(chunk_size)
                    .map(|chunk| {
                        let f = &eval_band;
                        s.spawn(move || chunk.iter().map(f).collect::<Vec<MatchBand>>())
                    })
                    .collect();
                let mut out = Vec::with_capacity(infos.len());
                for h in handles {
                    if let Ok(part) = h.join() {
                        out.extend(part);
                    }
                }
                out
            })
        };

        let mut band_counts: BTreeMap<MatchBand, (usize, usize, usize)> = BTreeMap::new();
        for (info, band) in infos.iter().zip(bands) {
            let entry = band_counts.entry(band).or_insert((0, 0, 0));
            entry.0 += 1;
            entry.1 += info.words;
            entry.2 += info.chars;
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

fn intern_locale(
    raw: &str,
    map: &mut HashMap<String, u16>,
    locales: &mut Vec<LocaleId>,
) -> Result<u16> {
    if let Some(&idx) = map.get(raw) {
        return Ok(idx);
    }
    let parsed = LocaleId::parse(raw)?;
    let idx = u16::try_from(locales.len())
        .map_err(|_| BifolioError::Storage("too many distinct locales in TM".to_string()))?;
    locales.push(parsed);
    map.insert(raw.to_string(), idx);
    Ok(idx)
}

fn parse_locale_cached(raw: &str, cache: &mut HashMap<String, LocaleId>) -> Result<LocaleId> {
    if let Some(loc) = cache.get(raw) {
        return Ok(loc.clone());
    }
    let parsed = LocaleId::parse(raw)?;
    cache.insert(raw.to_string(), parsed.clone());
    Ok(parsed)
}

#[inline]
fn encode_origin_fast(origin: MatchOrigin) -> &'static str {
    match origin {
        MatchOrigin::Tm => "\"tm\"",
        MatchOrigin::ContextTm => "\"context_tm\"",
        MatchOrigin::Glossary => "\"glossary\"",
        MatchOrigin::MachineTranslation => "\"machine_translation\"",
        MatchOrigin::Human => "\"human\"",
        MatchOrigin::Seeded => "\"seeded\"",
        MatchOrigin::Migrated => "\"migrated\"",
    }
}

#[inline]
fn parse_origin_fast(s: &str) -> MatchOrigin {
    match s {
        "\"tm\"" => MatchOrigin::Tm,
        "\"context_tm\"" => MatchOrigin::ContextTm,
        "\"glossary\"" => MatchOrigin::Glossary,
        "\"machine_translation\"" => MatchOrigin::MachineTranslation,
        "\"human\"" => MatchOrigin::Human,
        "\"seeded\"" => MatchOrigin::Seeded,
        "\"migrated\"" => MatchOrigin::Migrated,
        other => serde_json::from_str(other).unwrap_or(MatchOrigin::Tm),
    }
}
