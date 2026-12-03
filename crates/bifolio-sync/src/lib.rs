//! Git/PR bilingual diff and external TMS migration engine (Walking Skeleton).

use std::collections::BTreeMap;

use bifolio_core::{BilingualDiff, DiffChangeKind, DiffEntry, Document, Result, SyncDiffer};

/// Walking-skeleton bilingual diff engine implementing `bifolio_core::SyncDiffer`.
#[derive(Debug, Default, Clone)]
pub struct DefaultSyncDiffer;

impl SyncDiffer for DefaultSyncDiffer {
    fn diff(
        &self,
        base: &Document,
        head: &Document,
        base_ref: &str,
        head_ref: &str,
    ) -> Result<BilingualDiff> {
        let mut base_map = BTreeMap::new();
        for (_, unit, seg) in base.all_segments() {
            base_map.insert((unit.id.clone(), seg.id.clone()), (unit.key.clone(), seg));
        }

        let mut head_map = BTreeMap::new();
        for (_, unit, seg) in head.all_segments() {
            head_map.insert((unit.id.clone(), seg.id.clone()), (unit.key.clone(), seg));
        }

        let mut entries = Vec::new();
        let mut added_count = 0usize;
        let mut removed_count = 0usize;
        let mut modified_source_count = 0usize;
        let mut modified_target_count = 0usize;
        let mut words_changed = 0usize;

        for ((uid, sid), (key, h_seg)) in &head_map {
            match base_map.get(&(uid.clone(), sid.clone())) {
                None => {
                    added_count += 1;
                    words_changed += h_seg.source.plain_text().split_whitespace().count();
                    entries.push(DiffEntry {
                        unit_id: uid.clone(),
                        segment_id: sid.clone(),
                        key: key.clone(),
                        change: DiffChangeKind::Added,
                        old_source: None,
                        new_source: Some(h_seg.source.clone()),
                        old_target: None,
                        new_target: h_seg.target.clone(),
                        old_state: None,
                        new_state: Some(h_seg.state),
                    });
                }
                Some((_, b_seg)) => {
                    let src_changed = b_seg.source != h_seg.source;
                    let trg_changed = b_seg.target != h_seg.target;
                    let state_changed = b_seg.state != h_seg.state;
                    let change = match (src_changed, trg_changed, state_changed) {
                        (true, true, _) => {
                            modified_source_count += 1;
                            modified_target_count += 1;
                            words_changed += h_seg.source.plain_text().split_whitespace().count();
                            DiffChangeKind::ModifiedBoth
                        }
                        (true, false, _) => {
                            modified_source_count += 1;
                            words_changed += h_seg.source.plain_text().split_whitespace().count();
                            DiffChangeKind::ModifiedSource
                        }
                        (false, true, _) => {
                            modified_target_count += 1;
                            words_changed += h_seg
                                .target
                                .as_ref()
                                .map(|t| t.plain_text().split_whitespace().count())
                                .unwrap_or(0);
                            DiffChangeKind::ModifiedTarget
                        }
                        (false, false, true) => DiffChangeKind::ModifiedState,
                        (false, false, false) => continue,
                    };
                    entries.push(DiffEntry {
                        unit_id: uid.clone(),
                        segment_id: sid.clone(),
                        key: key.clone(),
                        change,
                        old_source: Some(b_seg.source.clone()),
                        new_source: Some(h_seg.source.clone()),
                        old_target: b_seg.target.clone(),
                        new_target: h_seg.target.clone(),
                        old_state: Some(b_seg.state),
                        new_state: Some(h_seg.state),
                    });
                }
            }
        }

        for ((uid, sid), (key, b_seg)) in &base_map {
            if !head_map.contains_key(&(uid.clone(), sid.clone())) {
                removed_count += 1;
                words_changed += b_seg.source.plain_text().split_whitespace().count();
                entries.push(DiffEntry {
                    unit_id: uid.clone(),
                    segment_id: sid.clone(),
                    key: key.clone(),
                    change: DiffChangeKind::Removed,
                    old_source: Some(b_seg.source.clone()),
                    new_source: None,
                    old_target: b_seg.target.clone(),
                    new_target: None,
                    old_state: Some(b_seg.state),
                    new_state: None,
                });
            }
        }

        let file_path = head
            .files
            .first()
            .map(|f| f.original_path.clone())
            .unwrap_or_default();

        Ok(BilingualDiff {
            base_ref: base_ref.to_string(),
            head_ref: head_ref.to_string(),
            file_path,
            source_locale: head.source_locale.clone(),
            target_locale: head.target_locale.clone(),
            entries,
            added_count,
            removed_count,
            modified_source_count,
            modified_target_count,
            words_changed,
        })
    }
}
