//! Generations over time: drift (spec 003 §8), retention and pruning
//! (spec 003 §10, ADR 0003 §5).
//!
//! The caller holds the state lock, and recovery has run, so no transaction
//! is open while these run.

use super::hash::Hash;
use super::observe::{Kept, Sys, capture, keep_occupied, observe};
use super::plan::{Plan, Snapshot, build};
use super::resource::{ResourceKey, ResourceState};
use super::store::BlobStore;
use super::txn::{self, Entries, GenKind, GenLabel, crashed, open_transaction};
use super::{EngineError, EngineResult};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeSet;

/// Restore points kept by default (spec 003 §10).
pub const DEFAULT_RETENTION: usize = 30;

/// The label of a drift generation recorded by [`check_drift`]. Only these
/// are merged: "kept as is" and "kept changes" points say something the
/// user should still see.
pub const DRIFT_LABEL: &str = "history.manualChanges";

/// One generation, for history lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenInfo {
    pub seq: i64,
    pub kind: String,
    pub label_key: String,
    pub label_args: String,
    pub created_at: i64,
    pub pinned: bool,
}

/// The active generation, if any.
pub fn active(conn: &Connection) -> EngineResult<Option<i64>> {
    Ok(conn
        .query_row("SELECT seq FROM active", [], |r| r.get(0))
        .optional()?)
}

/// Every generation, newest first.
pub fn generations(conn: &Connection) -> EngineResult<Vec<GenInfo>> {
    let mut q = conn.prepare(
        "SELECT seq, kind, label_key, label_args, created_at, pinned FROM generations ORDER BY seq DESC",
    )?;
    let rows = q.query_map([], |r| {
        Ok(GenInfo {
            seq: r.get(0)?,
            kind: r.get(1)?,
            label_key: r.get(2)?,
            label_args: r.get(3)?,
            created_at: r.get(4)?,
            pinned: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Compares every resource of the active generation with the system. When
/// something differs, records what is there now as a drift generation that
/// becomes active, and returns it. File contents are stored first.
///
/// A resource recorded as unreadable (`tracked = false`) is read again; once
/// it can be read it is recorded and tracked again. One that still can't be
/// read keeps its entry. A drift generation right after a drift generation
/// replaces it (spec 003 §8: consecutive drift is merged), unless the older
/// one is pinned.
pub fn check_drift(
    conn: &mut Connection,
    sys: Sys<'_>,
    store: &BlobStore<'_>,
) -> EngineResult<Option<i64>> {
    if let Some(txn) = open_transaction(conn)? {
        return Err(EngineError::OpenTransaction { txn });
    }
    let active = txn::active_entries(conn)?;
    let mut now = Entries::new();
    let mut changed = false;
    for (key, (state, tracked)) in &active {
        let entry = match observe(sys, key) {
            Ok(o) => {
                if o.state != *state || !tracked {
                    if let Some(content) = &o.content {
                        store.put(content)?;
                    }
                    changed = true;
                }
                (o.state, true)
            }
            Err(e) if crashed(&e) => return Err(e),
            // Unreadable now (held open, something foreign): keep the entry.
            Err(_) => (state.clone(), *tracked),
        };
        now.insert(key.clone(), entry);
    }
    if !changed {
        return Ok(None);
    }

    let previous: Option<(i64, String, String, bool)> = conn
        .query_row(
            "SELECT g.seq, g.kind, g.label_key, g.pinned FROM generations g
             JOIN active a ON a.seq = g.seq",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let label = GenLabel {
        kind: GenKind::Drift,
        label_key: DRIFT_LABEL.into(),
        label_args: "{}".into(),
    };
    let tx = conn.transaction()?;
    let seq = txn::insert_generation(&tx, sys, &label, &now)?;
    if let Some((old, kind, label_key, pinned)) = previous
        && kind == GenKind::Drift.name()
        && label_key == DRIFT_LABEL
        && !pinned
    {
        tx.execute("DELETE FROM generations WHERE seq = ?1", [old])?;
    }
    tx.commit()?;
    Ok(Some(seq))
}

/// The number of restore points to keep (Settings; spec 003 §10).
pub fn retention(conn: &Connection) -> EngineResult<usize> {
    let v: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'retention'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    match v {
        None => Ok(DEFAULT_RETENTION),
        Some(v) => v
            .parse::<usize>()
            .ok()
            .filter(|n| *n >= 1)
            .ok_or_else(|| EngineError::BadState(format!("retention setting {v:?}"))),
    }
}

/// What pruning removed.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Pruned {
    pub generations: Vec<i64>,
    pub blobs: usize,
    /// Leftover temp files and other strays in the store folder.
    pub strays: usize,
}

/// The generations retention keeps (spec 003 §10):
/// - every baseline and every pinned generation;
/// - the active generation and the one before it;
/// - the newest `keep` apply, restore and remove generations;
/// - a drift generation when the nearest older non-drift generation is kept
///   (or there is none): it records manual changes on top of a kept point.
///
/// Drift generations don't count toward `keep`.
pub fn kept(conn: &Connection, keep: usize) -> EngineResult<BTreeSet<i64>> {
    let all: Vec<(i64, String, bool)> = {
        let mut q = conn.prepare("SELECT seq, kind, pinned FROM generations ORDER BY seq")?;
        q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<_, _>>()?
    };
    let active: Option<i64> = conn
        .query_row("SELECT seq FROM active", [], |r| r.get(0))
        .optional()?;
    let mut kept = BTreeSet::new();
    if let Some(a) = active {
        kept.insert(a);
        if let Some((prev, _, _)) = all.iter().rev().find(|(s, _, _)| *s < a) {
            kept.insert(*prev);
        }
    }
    let mut counted = 0;
    for (seq, kind, pinned) in all.iter().rev() {
        let point = matches!(kind.as_str(), "apply" | "restore" | "remove");
        if kind == "baseline" || *pinned || (point && counted < keep) {
            kept.insert(*seq);
        }
        if point {
            counted += 1;
        }
    }
    // Drift follows the point it sits on, oldest first.
    let mut base_kept = true;
    for (seq, kind, _) in &all {
        if kind == "drift" {
            if base_kept {
                kept.insert(*seq);
            }
        } else {
            base_kept = kept.contains(seq);
        }
    }
    Ok(kept)
}

/// Deletes the generations retention doesn't keep, then every stored blob
/// nothing kept refers to: kept generations, first-seen states, an unfinished
/// transaction's steps (spec 003 §10). Store strays (temp files of interrupted puts) go
/// too: nothing else writes the store while the state lock is held.
pub fn prune(conn: &mut Connection, store: &BlobStore<'_>, keep: usize) -> EngineResult<Pruned> {
    let kept = kept(conn, keep)?;
    let mut pruned = Pruned::default();
    {
        let tx = conn.transaction()?;
        let all: Vec<i64> = {
            let mut q = tx.prepare("SELECT seq FROM generations ORDER BY seq")?;
            q.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?
        };
        for seq in all.into_iter().filter(|s| !kept.contains(s)) {
            tx.execute("DELETE FROM generations WHERE seq = ?1", [seq])?;
            pruned.generations.push(seq);
        }
        tx.commit()?;
    }

    let needed = referenced_blobs(conn)?;
    let scan = store.scan()?;
    for hash in scan.blobs.iter().filter(|h| !needed.contains(h)) {
        store.remove(hash)?;
        pruned.blobs += 1;
    }
    for stray in &scan.stray {
        if store.remove_stray(stray)? {
            pruned.strays += 1;
        }
    }
    Ok(pruned)
}

/// Every blob a remaining generation, a first-seen state or an unfinished
/// transaction refers to.
pub fn referenced_blobs(conn: &Connection) -> EngineResult<BTreeSet<Hash>> {
    let mut states: Vec<String> = {
        let mut q = conn
            .prepare("SELECT state FROM generation_entries UNION SELECT state FROM first_seen")?;
        q.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?
    };
    {
        let mut q = conn.prepare(
            "SELECT s.before, s.after FROM journal_steps s JOIN journal j ON j.txn = s.txn
             WHERE j.status IN ('pending', 'needs_repair')",
        )?;
        let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (b, a) = row?;
            states.push(b);
            states.push(a);
        }
    }
    let mut hashes = BTreeSet::new();
    for s in states {
        match ResourceState::from_db(&s) {
            Some(ResourceState::File { hash, .. }) => {
                hashes.insert(hash);
            }
            Some(_) => {}
            None => return Err(EngineError::BadState(format!("stored state {s:?}"))),
        }
    }
    Ok(hashes)
}

/// The entries of generation `seq`.
pub fn generation_entries(conn: &Connection, seq: i64) -> EngineResult<Entries> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM generations WHERE seq = ?1)",
        [seq],
        |r| r.get(0),
    )?;
    if !exists {
        return Err(EngineError::NoGeneration(seq));
    }
    let mut q =
        conn.prepare("SELECT resource_key, state, tracked FROM generation_entries WHERE seq = ?1")?;
    let rows = q.query_map([seq], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, bool>(2)?,
        ))
    })?;
    let mut entries = Entries::new();
    for row in rows {
        let (key, state, tracked) = row?;
        let bad = || EngineError::BadState(format!("generation {seq} entry {key}"));
        entries.insert(
            ResourceKey::parse(&key).map_err(|_| bad())?,
            (ResourceState::from_db(&state).ok_or_else(bad)?, tracked),
        );
    }
    Ok(entries)
}

/// What restoring generation `seq` leads to: its entries, plus the first-seen
/// state of every other resource WinRice manages or has managed (decision
/// 2026-12-08). A resource installed after `seq` goes back to how it was
/// before WinRice touched it, usually absent; `None` restores everything to
/// that state ("as before WinRice").
pub fn restore_target(conn: &Connection, seq: Option<i64>) -> EngineResult<Snapshot> {
    let mut target = txn::first_seen(conn)?;
    for key in txn::active_entries(conn)?.into_keys() {
        if !target.contains_key(&key) {
            // Managed before first-seen states existed: nothing to go back to.
            return Err(EngineError::BadState(format!(
                "{key} has no first-seen state"
            )));
        }
    }
    if let Some(seq) = seq {
        for (key, (state, _)) in generation_entries(conn, seq)? {
            target.insert(key, state);
        }
    }
    Ok(target)
}

/// What applying a desired state leads to: the desired entries, plus the
/// first-seen state of every other resource WinRice manages or has managed.
/// So an apply removes what the new desired state no longer lists, as a
/// restore does, and the new generation is a complete snapshot that matches
/// the disk (spec 003 §2; decision 2026-12-08, review finding 5).
pub fn apply_target(conn: &Connection, desired: &Snapshot) -> EngineResult<Snapshot> {
    let mut target = restore_target(conn, None)?;
    for (key, state) in desired {
        target.insert(key.clone(), state.clone());
    }
    Ok(target)
}

/// The plan from what is on the system now to `target`, with every folder
/// or key that still holds other things kept (see [`keep_occupied`]).
/// Returns the plan, the target as changed, and what was kept.
pub fn plan_to(
    sys: Sys<'_>,
    store: &BlobStore<'_>,
    mut target: Snapshot,
) -> EngineResult<(Plan, Snapshot, Vec<Kept>)> {
    let current = capture(sys, store, target.keys())?;
    let kept = keep_occupied(sys, &current, &mut target)?;
    let plan = build(&current, &target)?;
    Ok((plan, target, kept))
}

/// The plan from what is on the system now to [`restore_target`]. Apply it
/// with `GenKind::Restore` and `target_seq = seq`. The caller checks drift
/// first (spec 003 §8), so manual changes are recorded before they are undone.
pub fn plan_restore(
    conn: &Connection,
    sys: Sys<'_>,
    store: &BlobStore<'_>,
    seq: Option<i64>,
) -> EngineResult<(Plan, Snapshot, Vec<Kept>)> {
    plan_to(sys, store, restore_target(conn, seq)?)
}

/// Pins or unpins a generation: a pinned one is never pruned.
pub fn set_pinned(conn: &Connection, seq: i64, pinned: bool) -> EngineResult<()> {
    let n = conn.execute(
        "UPDATE generations SET pinned = ?2 WHERE seq = ?1",
        params![seq, pinned],
    )?;
    if n == 0 {
        return Err(EngineError::BadState(format!("no generation {seq}")));
    }
    Ok(())
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;
