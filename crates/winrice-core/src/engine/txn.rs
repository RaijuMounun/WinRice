//! Transactions: the journal, applying a plan, rolling it back, and
//! committing the new generation (spec 003 §6, ADR 0003).
//!
//! The journal is written before the first step runs and records every step
//! with its expected `before` and `after`. Rolling back reads the system
//! rather than trusting each step's recorded status, so the same
//! [`roll_back`] serves a failed apply now and a crashed one at the next
//! start (recovery, spec 003 §7).

use super::hash::Hash;
use super::observe::{Sys, observe};
use super::plan::{Plan, Snapshot, Step, StepKind};
use super::resource::{ResourceKey, ResourceState};
use super::step::{self, Pass};
use super::store::BlobStore;
use super::{EngineError, EngineResult};
use crate::sys::SysError;
use rusqlite::{Connection, OptionalExtension, params};
use std::time::UNIX_EPOCH;

/// What kind of restore point a commit creates (spec 003 §5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenKind {
    Baseline,
    Apply,
    Restore,
    Drift,
    Remove,
}

impl GenKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Baseline => "baseline",
            Self::Apply => "apply",
            Self::Restore => "restore",
            Self::Drift => "drift",
            Self::Remove => "remove",
        }
    }
}

/// The generation a transaction creates when it commits. The label is an
/// i18n key and its arguments, never a sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenLabel {
    pub kind: GenKind,
    pub label_key: String,
    /// JSON object.
    pub label_args: String,
}

/// How a transaction ended.
#[derive(Debug)]
pub enum Outcome {
    /// Every step ran and was verified; `seq` is the new active generation.
    Committed { txn: i64, seq: i64 },
    /// A step failed and every completed step was undone: the system is as
    /// it was before. `error` is why the step failed.
    RolledBack { txn: i64, error: EngineError },
    /// A step failed and something could not be undone; new changes are
    /// refused until recovery or "keep things as they are" resolves it.
    NeedsRepair { txn: i64, error: EngineError },
}

/// How a rollback ended.
#[derive(Debug)]
pub enum Rollback {
    /// Everything is undone. `drift_seq` is the drift generation recording
    /// resources someone else changed meanwhile, which were kept as they are.
    Done {
        drift_seq: Option<i64>,
    },
    NeedsRepair(EngineError),
}

/// Applies `plan`, whose steps take the system to `target`, and records
/// `target` as a new generation (spec 003 §6 steps 3–7; the lock and the
/// drift check are the caller's).
///
/// Errors before the journal is written mean nothing changed: the hash
/// differs from the one shown, another transaction is open, or a resource
/// changed since the plan was built. After that every result is an
/// [`Outcome`].
/// What to apply: the plan as shown to the user, the snapshot its steps
/// lead to, and the generation the commit creates.
#[derive(Debug, Clone)]
pub struct Request<'r> {
    pub plan: &'r Plan,
    /// The hash the user (or the CLI's `--hash`) saw; it must match the plan.
    pub shown_hash: &'r Hash,
    pub target: &'r Snapshot,
    pub label: GenLabel,
    /// The generation being restored; `None` for an apply.
    pub target_seq: Option<i64>,
}

pub fn apply(
    conn: &mut Connection,
    sys: Sys<'_>,
    store: &BlobStore<'_>,
    req: &Request<'_>,
) -> EngineResult<Outcome> {
    let Request {
        plan,
        shown_hash,
        target,
        label,
        target_seq,
    } = req;
    let (plan, label, target_seq) = (*plan, label, *target_seq);
    if plan.hash != **shown_hash {
        return Err(EngineError::PlanChanged);
    }
    if let Some(txn) = open_transaction(conn)? {
        return Err(EngineError::OpenTransaction { txn });
    }
    precheck(sys, store, plan)?;
    let txn = write_journal(conn, sys, plan, label, target_seq)?;

    for (idx, s) in plan.steps.iter().enumerate() {
        if let Err(error) = step::run(sys, store, s, txn, idx, Pass::Forward) {
            if crashed(&error) {
                return Err(error);
            }
            return Ok(match roll_back(conn, sys, store, txn)? {
                Rollback::Done { .. } => Outcome::RolledBack { txn, error },
                Rollback::NeedsRepair(e) => Outcome::NeedsRepair { txn, error: e },
            });
        }
        conn.execute(
            "UPDATE journal_steps SET status = 'done' WHERE txn = ?1 AND idx = ?2",
            params![txn, idx as i64],
        )?;
    }
    let seq = commit(conn, sys, txn, label, target, plan)?;
    Ok(Outcome::Committed { txn, seq })
}

/// The fake system's simulated process death: a dead process records
/// nothing more, so the journal is left exactly as the crash found it.
pub(crate) fn crashed(e: &EngineError) -> bool {
    matches!(e, EngineError::Sys(crate::sys::SysError::Crashed))
}

/// The open transaction (`pending` or `needs_repair`), if there is one.
pub fn open_transaction(conn: &Connection) -> EngineResult<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT txn FROM journal WHERE status IN ('pending', 'needs_repair') ORDER BY txn LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?)
}

/// Re-reads every resource (nothing may have changed since the plan was
/// built, spec 003 §6 step 4) and makes sure every content a step or its
/// inverse writes is in the store before the journal refers to it.
fn precheck(sys: Sys<'_>, store: &BlobStore<'_>, plan: &Plan) -> EngineResult<()> {
    for s in &plan.steps {
        let now = match observe(sys, &s.key) {
            Ok(o) => o,
            Err(EngineError::Foreign { key, found }) => {
                return Err(EngineError::Conflict {
                    key,
                    expected: s.before.to_db(),
                    found,
                });
            }
            Err(e) => return Err(e),
        };
        if now.state != s.before {
            return Err(EngineError::Conflict {
                key: s.key.to_string(),
                expected: s.before.to_db(),
                found: now.state.to_db(),
            });
        }
        if let Some(content) = &now.content {
            store.put(content)?;
        }
        if let ResourceState::File { hash, .. } = &s.after
            && !store.contains(hash)?
        {
            return Err(EngineError::BadState(format!(
                "content {hash} for {} is not in the store",
                s.key
            )));
        }
    }
    Ok(())
}

fn now_secs(sys: Sys<'_>) -> i64 {
    sys.clock
        .now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Inserts the journal row and all its steps in one SQLite transaction.
fn write_journal(
    conn: &mut Connection,
    sys: Sys<'_>,
    plan: &Plan,
    label: &GenLabel,
    target_seq: Option<i64>,
) -> EngineResult<i64> {
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO journal (target_seq, gen_kind, gen_label_key, gen_label_args, plan_hash, status, started_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'pending', ?6)",
        params![
            target_seq,
            label.kind.name(),
            label.label_key,
            label.label_args,
            plan.hash.to_hex(),
            now_secs(sys)
        ],
    )?;
    let txn = tx.last_insert_rowid();
    {
        let mut insert = tx.prepare(
            "INSERT INTO journal_steps (txn, idx, kind, resource_key, before, after, temp_name, status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'todo')",
        )?;
        for (idx, s) in plan.steps.iter().enumerate() {
            let temp_name = match s.kind {
                StepKind::WriteFile => {
                    let path =
                        sys.roots.join(s.key.path().ok_or_else(|| {
                            EngineError::BadState(format!("{} has no path", s.key))
                        })?);
                    let (temp, _) = step::temp_names(&path, txn, idx, Pass::Forward);
                    temp.file_name().map(|n| n.to_string_lossy().into_owned())
                }
                _ => None,
            };
            insert.execute(params![
                txn,
                idx as i64,
                s.kind.name(),
                s.key.as_str(),
                s.before.to_db(),
                s.after.to_db(),
                temp_name
            ])?;
        }
    }
    tx.commit()?;
    Ok(txn)
}

/// A journal step as stored.
pub(crate) struct JournalStep {
    pub(crate) idx: usize,
    pub(crate) step: Step,
    pub(crate) status: String,
}

pub(crate) fn load_steps(conn: &Connection, txn: i64) -> EngineResult<Vec<JournalStep>> {
    let mut q = conn.prepare(
        "SELECT idx, kind, resource_key, before, after, status FROM journal_steps
         WHERE txn = ?1 ORDER BY idx",
    )?;
    let rows = q.query_map([txn], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
        ))
    })?;
    let mut steps = Vec::new();
    for row in rows {
        let (idx, kind, key, before, after, status) = row?;
        let bad = |what: &str| EngineError::BadState(format!("journal {txn} step {idx}: {what}"));
        steps.push(JournalStep {
            idx: usize::try_from(idx).map_err(|_| bad("index"))?,
            step: Step {
                kind: StepKind::from_name(&kind).ok_or_else(|| bad("kind"))?,
                key: ResourceKey::parse(&key).map_err(|_| bad("resource key"))?,
                before: ResourceState::from_db(&before).ok_or_else(|| bad("before"))?,
                after: ResourceState::from_db(&after).ok_or_else(|| bad("after"))?,
            },
            status,
        });
    }
    Ok(steps)
}

/// Undoes transaction `txn`, newest step first, by reading the resource of
/// each step that may have run (the done ones and the first todo one):
/// - at `after`: undone with the step's inverse;
/// - at `before`: nothing to undo;
/// - anything else: someone changed it. Their content is kept, never
///   overwritten (spec 003 §7): it is saved into the store, the step's
///   undo is skipped with the reason on the step, and the rollback goes on.
///   The kept resources are recorded as a drift generation when the
///   rollback finishes.
///
/// The first undo that fails (a file held open for good, a folder that is not
/// empty) stops the rollback and sets `needs_repair`, with the reason on that
/// step; the steps before it are left for the next attempt.
pub fn roll_back(
    conn: &mut Connection,
    sys: Sys<'_>,
    store: &BlobStore<'_>,
    txn: i64,
) -> EngineResult<Rollback> {
    let steps = load_steps(conn, txn)?;
    // Steps run in order and each is marked done when it finishes, so only
    // the done ones and the first todo one (perhaps cut off) can have had an
    // effect. Later ones never touched their resource: a change there is the
    // user's own and none of this transaction's business (spec 003 §7).
    let reached = steps
        .iter()
        .position(|js| js.status == "todo")
        .map_or(steps.len(), |i| i + 1);
    let ran = &steps[..reached];
    // A replace cut in half by a crash keeps the old content only in its
    // backup file, so finish it before any backup is deleted.
    for js in ran.iter().rev() {
        match step::repair_half_replace(sys, store, &js.step, txn, js.idx, js.status != "done") {
            Ok(_) => {}
            Err(error) if crashed(&error) => return Err(error),
            Err(error) => return needs_repair(conn, txn, js.idx, error),
        }
    }
    // Temp files next: a leftover one would keep a folder from being removed.
    clean_all(conn, sys, txn, &steps)?;
    // Key, current state, tracked, and the state before the transaction.
    let active = active_entries(conn)?;
    let mut kept: Vec<(ResourceKey, ResourceState, bool, ResourceState)> = Vec::new();
    for js in ran.iter().rev() {
        match undo(sys, store, &js.step, txn, js.idx) {
            Ok(_) => {
                // At `before` now. A done step becomes undone; the step that
                // was cut off stays todo, so the steps after it still count
                // as never run on a retry. Either way an old reason no
                // longer applies (review finding 16).
                let status = if js.status == "done" {
                    "undone"
                } else {
                    js.status.as_str()
                };
                conn.execute(
                    "UPDATE journal_steps SET status = ?3, reason = NULL
                     WHERE txn = ?1 AND idx = ?2",
                    params![txn, js.idx as i64, status],
                )?;
            }
            Err(error) if crashed(&error) => return Err(error),
            Err(error @ EngineError::Conflict { .. }) => {
                let (state, tracked) = match observe(sys, &js.step.key) {
                    Ok(o) => {
                        if let Some(content) = &o.content {
                            store.put(content)?;
                        }
                        (o.state, true)
                    }
                    Err(e) if crashed(&e) => return Err(e),
                    // Foreign or unreadable: recorded with its last known
                    // state, as "keep things as they are" does, and not
                    // drift-checked until it can be read (spec 003 §7,
                    // review finding 9).
                    Err(_) => (
                        active
                            .get(&js.step.key)
                            .map_or_else(|| js.step.before.clone(), |(s, _)| s.clone()),
                        false,
                    ),
                };
                conn.execute(
                    "UPDATE journal_steps SET reason = ?3 WHERE txn = ?1 AND idx = ?2",
                    params![txn, js.idx as i64, format!("{KEPT_REASON}{error}")],
                )?;
                kept.push((js.step.key.clone(), state, tracked, js.step.before.clone()));
            }
            Err(error) => return needs_repair(conn, txn, js.idx, error),
        }
    }
    clean_all(conn, sys, txn, &steps)?;
    flush_touched(sys, ran.iter().map(|js| &js.step))?;
    let tx = conn.transaction()?;
    let drift_seq = if kept.is_empty() {
        None
    } else {
        let mut entries = active_entries(&tx)?;
        for (key, state, tracked, before) in kept {
            record_first_seen(&tx, &key, &before)?;
            entries.insert(key, (state, tracked));
        }
        let label = GenLabel {
            kind: GenKind::Drift,
            label_key: "history.keptChanges".into(),
            label_args: "{}".into(),
        };
        Some(insert_generation(&tx, sys, &label, &entries)?)
    };
    tx.execute(
        "UPDATE journal SET status = 'rolled_back' WHERE txn = ?1",
        [txn],
    )?;
    tx.commit()?;
    Ok(Rollback::Done { drift_seq })
}

/// Writes the folders and the registry the steps touched to disk before the
/// database records the result, so a power loss can't keep the record and
/// lose the change (review finding 11). Best effort: a folder that can't be
/// flushed doesn't undo what was done.
fn flush_touched<'s>(sys: Sys<'_>, steps: impl Iterator<Item = &'s Step>) -> EngineResult<()> {
    let mut folders = std::collections::BTreeSet::new();
    let mut registry = false;
    for s in steps {
        match s.key.path() {
            Some(vpath) => {
                if let Some(parent) = sys.roots.join(vpath).parent() {
                    folders.insert(parent.to_path_buf());
                }
            }
            None => registry = true,
        }
    }
    for folder in &folders {
        if let Err(SysError::Crashed) = sys.fs.flush_dir(folder) {
            return Err(SysError::Crashed.into());
        }
    }
    if registry && let Err(SysError::Crashed) = sys.reg.flush() {
        return Err(SysError::Crashed.into());
    }
    Ok(())
}

/// How the reason of a step whose resource someone else changed starts:
/// their content was kept, so the step needs no repair.
pub(crate) const KEPT_REASON: &str = "kept the current content: ";

/// Stops a rollback that failed with an error no step reported: the reason
/// goes on the newest step still done (the rollback works newest first, so
/// it stopped there or before), else on the first step.
pub(crate) fn stop_rollback(
    conn: &mut Connection,
    txn: i64,
    error: EngineError,
) -> EngineResult<Rollback> {
    let idx: i64 = conn.query_row(
        "SELECT COALESCE(MAX(idx), 0) FROM journal_steps WHERE txn = ?1 AND status = 'done'",
        [txn],
        |r| r.get(0),
    )?;
    let error = EngineError::BadState(format!("rollback failed: {error}"));
    needs_repair(conn, txn, idx as usize, error)
}

/// Stops a rollback at step `idx`: the reason goes on the step and the
/// transaction is marked `needs_repair`.
fn needs_repair(
    conn: &mut Connection,
    txn: i64,
    idx: usize,
    error: EngineError,
) -> EngineResult<Rollback> {
    let tx = conn.transaction()?;
    tx.execute(
        "UPDATE journal_steps SET reason = ?3 WHERE txn = ?1 AND idx = ?2",
        params![txn, idx as i64, error.to_string()],
    )?;
    tx.execute(
        "UPDATE journal SET status = 'needs_repair' WHERE txn = ?1",
        [txn],
    )?;
    tx.commit()?;
    Ok(Rollback::NeedsRepair(error))
}

/// Undoes one step if it is done. `Ok(true)` when it acted.
fn undo(sys: Sys<'_>, store: &BlobStore<'_>, s: &Step, txn: i64, idx: usize) -> EngineResult<bool> {
    let now = match super::observe::read_state(sys, &s.key) {
        Ok(state) => state,
        Err(EngineError::Foreign { key, found }) => {
            return Err(EngineError::Conflict {
                key,
                expected: s.after.to_db(),
                found,
            });
        }
        // Changed into something unreadable meanwhile: still the user's
        // change, kept like any conflict (spec 003 §7, review finding 2,
        // 2026-12-18).
        Err(e @ (EngineError::TooLarge { .. } | EngineError::Sys(SysError::LinkRefused))) => {
            return Err(EngineError::Conflict {
                key: s.key.to_string(),
                expected: s.after.to_db(),
                found: e.to_string(),
            });
        }
        Err(e) => return Err(e),
    };
    if now == s.before {
        return Ok(false);
    }
    if now != s.after {
        return Err(EngineError::Conflict {
            key: s.key.to_string(),
            expected: s.after.to_db(),
            found: now.to_db(),
        });
    }
    let inverse = s.inverse();
    match step::run(sys, store, &inverse, txn, idx, Pass::Undo) {
        Ok(()) => Ok(true),
        // A folder or key WinRice created now holds someone else's things:
        // kept like any other change of theirs, never emptied (decision
        // 2026-12-08, review finding 6).
        Err(EngineError::Sys(SysError::NotEmpty))
            if matches!(inverse.kind, StepKind::RemoveDir | StepKind::DeleteRegKey) =>
        {
            Err(EngineError::Conflict {
                key: s.key.to_string(),
                expected: s.after.to_db(),
                found: "it holds things WinRice doesn't manage".into(),
            })
        }
        Err(e) => Err(e),
    }
}

/// The app ledger item for temp files of step `idx` of `txn` that couldn't
/// be deleted; its data is the resource key.
pub(crate) const LEDGER_TEMP_KIND: &str = "temp_files";

/// Deletes every temp and backup file the transaction may have left. One
/// that can't be deleted now (still held open) goes into the app ledger and
/// is removed on a later start (spec 003 §7).
pub(crate) fn clean_all(
    conn: &Connection,
    sys: Sys<'_>,
    txn: i64,
    steps: &[JournalStep],
) -> EngineResult<()> {
    for js in steps {
        if let Err(e) = step::clean_temps(sys, &js.step.key, txn, js.idx) {
            if crashed(&e) {
                return Err(e);
            }
            conn.execute(
                "INSERT OR IGNORE INTO app_ledger (item, kind, data) VALUES (?1, ?2, ?3)",
                params![
                    format!("temp:{txn}:{}", js.idx),
                    LEDGER_TEMP_KIND,
                    js.step.key.as_str()
                ],
            )?;
        }
    }
    Ok(())
}

/// A generation's entries: state and whether drift is checked for it.
pub type Entries = std::collections::BTreeMap<ResourceKey, (ResourceState, bool)>;

/// The active generation's entries; empty when there is none yet.
pub fn active_entries(conn: &Connection) -> EngineResult<Entries> {
    let mut q = conn.prepare(
        "SELECT e.resource_key, e.state, e.tracked FROM generation_entries e
         JOIN active a ON a.seq = e.seq",
    )?;
    let rows = q.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, bool>(2)?,
        ))
    })?;
    let mut entries = Entries::new();
    for row in rows {
        let (key, state, tracked) = row?;
        let bad = || EngineError::BadState(format!("active generation entry {key}"));
        entries.insert(
            ResourceKey::parse(&key).map_err(|_| bad())?,
            (ResourceState::from_db(&state).ok_or_else(bad)?, tracked),
        );
    }
    Ok(entries)
}

/// Inserts a generation with its entries and makes it active. The caller
/// commits `conn`'s transaction.
pub(crate) fn insert_generation(
    conn: &Connection,
    sys: Sys<'_>,
    label: &GenLabel,
    entries: &Entries,
) -> EngineResult<i64> {
    conn.execute(
        "INSERT INTO generations (kind, label_key, label_args, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![
            label.kind.name(),
            label.label_key,
            label.label_args,
            now_secs(sys)
        ],
    )?;
    let seq = conn.last_insert_rowid();
    let mut insert = conn.prepare(
        "INSERT INTO generation_entries (seq, resource_key, state, tracked) VALUES (?1, ?2, ?3, ?4)",
    )?;
    for (key, (state, tracked)) in entries {
        insert.execute(params![seq, key.as_str(), state.to_db(), tracked])?;
    }
    conn.execute(
        "INSERT INTO active (id, seq) VALUES (1, ?1) ON CONFLICT (id) DO UPDATE SET seq = excluded.seq",
        [seq],
    )?;
    Ok(seq)
}

/// Records the state `key` had before WinRice first managed it. Only the
/// first call for a key counts.
pub(crate) fn record_first_seen(
    conn: &Connection,
    key: &ResourceKey,
    state: &ResourceState,
) -> EngineResult<()> {
    conn.execute(
        "INSERT OR IGNORE INTO first_seen (resource_key, state) VALUES (?1, ?2)",
        params![key.as_str(), state.to_db()],
    )?;
    Ok(())
}

/// Every first-seen state.
pub fn first_seen(conn: &Connection) -> EngineResult<Snapshot> {
    let mut q = conn.prepare("SELECT resource_key, state FROM first_seen")?;
    let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = Snapshot::new();
    for row in rows {
        let (key, state) = row?;
        let bad = || EngineError::BadState(format!("first-seen entry {key}"));
        out.insert(
            ResourceKey::parse(&key).map_err(|_| bad())?,
            ResourceState::from_db(&state).ok_or_else(bad)?,
        );
    }
    Ok(out)
}

/// Records `target` as the new active generation and closes the journal, in
/// one SQLite transaction, then deletes the transaction's temp files.
///
/// A resource managed for the first time gets its first-seen state: the
/// `before` of its step, or its target state when no step changed it.
fn commit(
    conn: &mut Connection,
    sys: Sys<'_>,
    txn: i64,
    label: &GenLabel,
    target: &Snapshot,
    plan: &Plan,
) -> EngineResult<i64> {
    let entries: Entries = target
        .iter()
        .map(|(k, s)| (k.clone(), (s.clone(), true)))
        .collect();
    flush_touched(sys, plan.steps.iter())?;
    let tx = conn.transaction()?;
    for (key, state) in target {
        let before = plan
            .steps
            .iter()
            .find(|s| s.key == *key)
            .map_or(state, |s| &s.before);
        record_first_seen(&tx, key, before)?;
    }
    let seq = insert_generation(&tx, sys, label, &entries)?;
    tx.execute(
        "UPDATE journal SET status = 'committed' WHERE txn = ?1",
        [txn],
    )?;
    tx.commit()?;
    let steps = load_steps(conn, txn)?;
    clean_all(conn, sys, txn, &steps)?;
    Ok(seq)
}

#[cfg(test)]
#[path = "txn_tests.rs"]
pub(crate) mod tests;
