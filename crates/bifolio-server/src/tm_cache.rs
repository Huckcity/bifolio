//! Loaded translation memories, one per project.
//!
//! Building a search index takes about a second for 100,000 entries, so it is built once
//! per project and kept. Every TM write is queued here while the writer still holds the
//! database lock, so changes arrive in commit order, and the next lookup applies them.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bifolio_core::{TmStore, TmUnit};
use bifolio_tm::SqliteTmStore;

use crate::error::ApiResult;

/// Least recently used memories are dropped once the loaded total passes this many entries.
const MAX_CACHED_UNITS: usize = 500_000;
/// Counted against the limit for every memory, so that many small ones are bounded too.
const SLOT_OVERHEAD_UNITS: usize = 500;
/// Beyond this many queued changes, reloading is cheaper than applying them.
const MAX_PENDING_CHANGES: usize = 5_000;

#[derive(Debug)]
enum Change {
    Upsert(Box<TmUnit>),
    Delete(String),
}

#[derive(Debug, Default)]
struct Slot {
    /// `None` until the first lookup has loaded it.
    store: Mutex<Option<SqliteTmStore>>,
    /// Changes since the store was loaded. `None` means the store must be reloaded.
    pending: Mutex<Option<Vec<Change>>>,
    units: AtomicUsize,
    last_used: AtomicU64,
}

type SlotKey = (String, String);

/// Shared cache of loaded memories, keyed by tenant and project.
#[derive(Debug, Default, Clone)]
pub(crate) struct TmCache {
    slots: Arc<Mutex<HashMap<SlotKey, Arc<Slot>>>>,
    clock: Arc<AtomicU64>,
}

/// Lock, recovering from a panic in another holder. Safe for the slot map and the queues,
/// which are never left half-written.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl TmCache {
    /// Queue an inserted or updated entry. Call it with the database lock held.
    pub(crate) fn record_upsert(&self, tenant_id: &str, unit: TmUnit) {
        let slots = lock(&self.slots);
        for ((tenant, project), slot) in slots.iter() {
            if tenant == tenant_id && unit.project.as_ref().is_none_or(|p| p == project) {
                slot.queue(Change::Upsert(Box::new(unit.clone())));
            }
        }
    }

    /// Queue a deleted entry. Call it with the database lock held.
    pub(crate) fn record_delete(&self, tenant_id: &str, entry_id: &str) {
        let slots = lock(&self.slots);
        for ((tenant, _), slot) in slots.iter() {
            if tenant == tenant_id {
                slot.queue(Change::Delete(entry_id.to_string()));
            }
        }
    }

    pub(crate) fn forget_project(&self, tenant_id: &str, project_id: &str) {
        lock(&self.slots).remove(&(tenant_id.to_string(), project_id.to_string()));
    }

    /// Run `f` against an up-to-date memory, calling `load` only when none is held.
    pub(crate) fn with_store<T>(
        &self,
        tenant_id: &str,
        project_id: &str,
        load: impl FnOnce() -> ApiResult<Vec<TmUnit>>,
        f: impl FnOnce(&SqliteTmStore) -> ApiResult<T>,
    ) -> ApiResult<T> {
        let key = (tenant_id.to_string(), project_id.to_string());
        let slot = Arc::clone(lock(&self.slots).entry(key).or_default());
        slot.last_used.store(
            self.clock.fetch_add(1, Ordering::Relaxed),
            Ordering::Relaxed,
        );

        let mut store = slot.store.lock().unwrap_or_else(|poisoned| {
            // A panic while the store was in use may have left it half-updated.
            let mut guard = poisoned.into_inner();
            *guard = None;
            slot.store.clear_poison();
            guard
        });

        // Start a new queue before reading the database. A write that commits in between
        // is then both loaded and queued, which is harmless, but never missed.
        let queued = lock(&slot.pending).replace(Vec::new());
        let ready = match (store.take(), queued) {
            (Some(mut current), Some(changes)) => {
                for change in changes {
                    match change {
                        Change::Upsert(unit) => {
                            current.upsert(*unit)?;
                        }
                        Change::Delete(id) => {
                            current.remove(&id)?;
                        }
                    }
                }
                current
            }
            _ => {
                let mut fresh = SqliteTmStore::open_in_memory()?;
                fresh.insert_batch(&load()?)?;
                fresh
            }
        };
        slot.units.store(ready.count()?, Ordering::Relaxed);
        let ready = store.insert(ready);
        let result = f(ready);
        drop(store);
        self.evict(&slot);
        result
    }

    /// Drop the least recently used memories, other than `keep`, until under the limit.
    fn evict(&self, keep: &Arc<Slot>) {
        let mut slots = lock(&self.slots);
        let weight = |slot: &Slot| slot.units.load(Ordering::Relaxed) + SLOT_OVERHEAD_UNITS;
        let mut total: usize = slots.values().map(|slot| weight(slot)).sum();
        while total > MAX_CACHED_UNITS {
            let oldest = slots
                .iter()
                .filter(|(_, slot)| !Arc::ptr_eq(slot, keep))
                .min_by_key(|(_, slot)| slot.last_used.load(Ordering::Relaxed))
                .map(|(key, slot)| (key.clone(), weight(slot)));
            let Some((key, freed)) = oldest else { break };
            slots.remove(&key);
            total -= freed;
        }
    }
}

impl Slot {
    fn queue(&self, change: Change) {
        let mut pending = lock(&self.pending);
        if let Some(changes) = pending.as_mut() {
            if changes.len() < MAX_PENDING_CHANGES {
                changes.push(change);
            } else {
                *pending = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use bifolio_core::{LocaleId, MatchOrigin, RichText};

    use super::*;

    fn unit(id: &str, project: Option<&str>) -> TmUnit {
        TmUnit {
            id: id.to_string(),
            source_locale: LocaleId::parse("en").expect("locale"),
            target_locale: LocaleId::parse("de").expect("locale"),
            source: RichText::plain(format!("source {id}")),
            target: RichText::plain(format!("target {id}")),
            prev_context: None,
            next_context: None,
            key_context: None,
            origin: MatchOrigin::Human,
            domain: None,
            project: project.map(str::to_string),
            created_by: None,
            created_at: None,
            updated_by: None,
            updated_at: None,
            usage_count: 1,
            metadata: BTreeMap::new(),
        }
    }

    /// Entry count seen by a lookup, and whether it had to load.
    fn look(cache: &TmCache, tenant: &str, project: &str, stored: usize) -> (usize, bool) {
        let mut loaded = false;
        let count = cache
            .with_store(
                tenant,
                project,
                || {
                    loaded = true;
                    Ok((0..stored).map(|i| unit(&i.to_string(), None)).collect())
                },
                |store| Ok(store.count()?),
            )
            .expect("lookup");
        (count, loaded)
    }

    #[test]
    fn loads_once_then_applies_writes_in_scope() {
        let cache = TmCache::default();
        assert_eq!(look(&cache, "t", "p", 2), (2, true));
        assert_eq!(look(&cache, "t", "p", 2), (2, false));

        cache.record_upsert("t", unit("mine", Some("p")));
        cache.record_upsert("t", unit("shared", None));
        cache.record_upsert("t", unit("other-project", Some("q")));
        cache.record_upsert("other-tenant", unit("foreign", None));
        assert_eq!(look(&cache, "t", "p", 2), (4, false));

        cache.record_delete("other-tenant", "mine");
        assert_eq!(look(&cache, "t", "p", 2), (4, false));
        cache.record_delete("t", "mine");
        assert_eq!(look(&cache, "t", "p", 2), (3, false));
    }

    #[test]
    fn a_failed_load_or_a_long_queue_reloads() {
        let cache = TmCache::default();
        let failed = cache.with_store(
            "t",
            "p",
            || Err(crate::error::ApiError::Internal("no disk".to_string())),
            |_| Ok(()),
        );
        assert!(failed.is_err());
        assert_eq!(look(&cache, "t", "p", 1), (1, true));

        for i in 0..=MAX_PENDING_CHANGES {
            cache.record_upsert("t", unit(&format!("n{i}"), None));
        }
        assert_eq!(look(&cache, "t", "p", 7), (7, true));
        assert_eq!(look(&cache, "t", "p", 7), (7, false));
    }

    #[test]
    fn least_recently_used_memories_are_dropped() {
        let cache = TmCache::default();
        let fits = MAX_CACHED_UNITS / SLOT_OVERHEAD_UNITS;
        for i in 0..fits {
            look(&cache, "t", &i.to_string(), 0);
        }
        look(&cache, "t", "0", 0);
        look(&cache, "t", "one-more", 0);
        assert_eq!(look(&cache, "t", "0", 0), (0, false));
        assert_eq!(look(&cache, "t", "1", 0), (0, true));
    }
}
