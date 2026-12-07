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
    Done,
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
                Rollback::Done => Outcome::RolledBack { txn, error },
                Rollback::NeedsRepair(e) => Outcome::NeedsRepair { txn, error: e },
            });
        }
        conn.execute(
            "UPDATE journal_steps SET status = 'done' WHERE txn = ?1 AND idx = ?2",
            params![txn, idx as i64],
        )?;
    }
    let seq = commit(conn, sys, txn, label, target)?;
    Ok(Outcome::Committed { txn, seq })
}

/// The fake system's simulated process death: a dead process records
/// nothing more, so the journal is left exactly as the crash found it.
fn crashed(e: &EngineError) -> bool {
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
struct JournalStep {
    idx: usize,
    step: Step,
    status: String,
}

fn load_steps(conn: &Connection, txn: i64) -> EngineResult<Vec<JournalStep>> {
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

/// Undoes transaction `txn`, newest step first, by reading each resource:
/// at `after` it is undone with the step's inverse, at `before` there is
/// nothing to undo, anything else is a conflict. The first step that can't
/// be undone stops the rollback and sets `needs_repair`, with the reason on
/// that step; the steps before it stay as they are for the next attempt.
pub fn roll_back(
    conn: &mut Connection,
    sys: Sys<'_>,
    store: &BlobStore<'_>,
    txn: i64,
) -> EngineResult<Rollback> {
    let steps = load_steps(conn, txn)?;
    // Temp files first: a leftover one would keep a folder from being removed.
    clean_all(conn, sys, txn, &steps)?;
    for js in steps.iter().rev() {
        let undone = undo(sys, store, &js.step, txn, js.idx);
        match undone {
            Ok(changed) => {
                if changed || js.status == "done" {
                    conn.execute(
                        "UPDATE journal_steps SET status = 'undone', reason = NULL
                         WHERE txn = ?1 AND idx = ?2",
                        params![txn, js.idx as i64],
                    )?;
                }
            }
            Err(error) if crashed(&error) => return Err(error),
            Err(error) => {
                let tx = conn.transaction()?;
                tx.execute(
                    "UPDATE journal_steps SET reason = ?3 WHERE txn = ?1 AND idx = ?2",
                    params![txn, js.idx as i64, error.to_string()],
                )?;
                tx.execute(
                    "UPDATE journal SET status = 'needs_repair' WHERE txn = ?1",
                    [txn],
                )?;
                tx.commit()?;
                return Ok(Rollback::NeedsRepair(error));
            }
        }
    }
    clean_all(conn, sys, txn, &steps)?;
    conn.execute(
        "UPDATE journal SET status = 'rolled_back' WHERE txn = ?1",
        [txn],
    )?;
    Ok(Rollback::Done)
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
    step::run(sys, store, &s.inverse(), txn, idx, Pass::Undo)?;
    Ok(true)
}

/// Deletes every temp and backup file the transaction may have left. One
/// that can't be deleted now (still held open) goes into the app ledger and
/// is removed on a later start (spec 003 §7).
fn clean_all(conn: &Connection, sys: Sys<'_>, txn: i64, steps: &[JournalStep]) -> EngineResult<()> {
    for js in steps {
        if let Err(e) = step::clean_temps(sys, &js.step, txn, js.idx) {
            if crashed(&e) {
                return Err(e);
            }
            conn.execute(
                "INSERT OR IGNORE INTO app_ledger (item, kind, data) VALUES (?1, 'temp_files', ?2)",
                params![
                    format!("temp:{txn}:{}", js.idx),
                    format!("{} ({e})", js.step.key)
                ],
            )?;
        }
    }
    Ok(())
}

/// Records `target` as the new active generation and closes the journal, in
/// one SQLite transaction, then deletes the transaction's temp files.
fn commit(
    conn: &mut Connection,
    sys: Sys<'_>,
    txn: i64,
    label: &GenLabel,
    target: &Snapshot,
) -> EngineResult<i64> {
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO generations (kind, label_key, label_args, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![
            label.kind.name(),
            label.label_key,
            label.label_args,
            now_secs(sys)
        ],
    )?;
    let seq = tx.last_insert_rowid();
    {
        let mut insert = tx.prepare(
            "INSERT INTO generation_entries (seq, resource_key, state) VALUES (?1, ?2, ?3)",
        )?;
        for (key, state) in target {
            insert.execute(params![seq, key.as_str(), state.to_db()])?;
        }
    }
    tx.execute(
        "INSERT INTO active (id, seq) VALUES (1, ?1) ON CONFLICT (id) DO UPDATE SET seq = excluded.seq",
        [seq],
    )?;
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
mod tests;
