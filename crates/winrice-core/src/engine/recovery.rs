//! Recovery on every start, and the way out of "needs repair"
//! (spec 003 §7, ADR 0003 §3: never silently half-applied).
//!
//! The caller holds the state lock and runs [`recover`] before anything
//! else. [`keep_as_is`] is the last-resort way out the UI offers after a
//! retry has failed (spec 002 F9) and the CLI offers as
//! `resolve --keep-as-is`.

use super::observe::{Sys, observe};
use super::resource::{ResourceKey, ResourceState};
use super::store::BlobStore;
use super::txn::{
    self, Entries, GenKind, GenLabel, LEDGER_TEMP_KIND, Rollback, crashed, load_steps,
    open_transaction,
};
use super::{EngineResult, step};
use rusqlite::{Connection, OptionalExtension, params};

/// What the start found and did.
#[derive(Debug, PartialEq, Eq)]
pub enum Recovery {
    /// No unfinished transaction.
    Clean,
    /// An unfinished transaction was rolled back. `drift_seq` records the
    /// resources someone else changed meanwhile, kept as they are.
    RolledBack { txn: i64, drift_seq: Option<i64> },
    /// Something could not be undone; new changes stay blocked.
    NeedsRepair(RepairInfo),
}

/// What "needs repair" shows: which steps are pending and why, and how
/// many recovery runs have failed (the UI uses it for the restart hint).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepairInfo {
    pub txn: i64,
    pub retries: i64,
    /// Resource key and reason, in step order.
    pub pending: Vec<(String, String)>,
}

/// Runs recovery: deletes temp files earlier runs couldn't, then rolls back
/// an unfinished transaction (a crash, or a `needs_repair` being retried).
/// Running it again changes nothing once it has succeeded.
pub fn recover(
    conn: &mut Connection,
    sys: Sys<'_>,
    store: &BlobStore<'_>,
) -> EngineResult<Recovery> {
    retry_ledger_temps(conn, sys)?;
    let Some(txn) = open_transaction(conn)? else {
        return Ok(Recovery::Clean);
    };
    let rolled = match txn::roll_back(conn, sys, store, txn) {
        Ok(r) => r,
        Err(e) if crashed(&e) => return Err(e),
        // An error the rollback couldn't put on a step (a full disk while
        // saving content, a database error) needs repair too: the block
        // holds, the attempt is counted, and "keep things as they are"
        // stays reachable (review finding 10).
        Err(e) => txn::stop_rollback(conn, txn, e)?,
    };
    match rolled {
        Rollback::Done { drift_seq } => Ok(Recovery::RolledBack { txn, drift_seq }),
        Rollback::NeedsRepair(_) => {
            conn.execute(
                "UPDATE journal SET retries = retries + 1 WHERE txn = ?1",
                [txn],
            )?;
            Ok(Recovery::NeedsRepair(repair_info(conn, txn)?))
        }
    }
}

/// The details of the transaction that needs repair, if there is one.
pub fn needs_repair(conn: &Connection) -> EngineResult<Option<RepairInfo>> {
    let txn: Option<i64> = conn
        .query_row(
            "SELECT txn FROM journal WHERE status = 'needs_repair' ORDER BY txn LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?;
    txn.map(|t| repair_info(conn, t)).transpose()
}

fn repair_info(conn: &Connection, txn: i64) -> EngineResult<RepairInfo> {
    let retries = conn.query_row("SELECT retries FROM journal WHERE txn = ?1", [txn], |r| {
        r.get(0)
    })?;
    // Kept conflicts need no repair (review finding 16).
    let mut q = conn.prepare(
        "SELECT resource_key, reason FROM journal_steps
         WHERE txn = ?1 AND reason IS NOT NULL AND substr(reason, 1, ?2) <> ?3
         ORDER BY idx",
    )?;
    let pending = q
        .query_map(
            params![txn, txn::KEPT_REASON.len() as i64, txn::KEPT_REASON],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?
        .collect::<Result<Vec<(String, String)>, _>>()?;
    Ok(RepairInfo {
        txn,
        retries,
        pending,
    })
}

/// "Keep things as they are" (spec 003 §7): accepts what is on the system
/// now instead of waiting for the rollback to succeed. Nothing on the
/// system is changed or deleted, except the transaction's temp files.
///
/// Reads every resource the open transaction touches and every resource of
/// the active generation, saving file contents into the store; records them
/// as a drift generation (`history.keptAsIs`) that becomes active; closes the
/// journal as `rolled_back` with the `keep_as_is` resolution. A resource that
/// can't be read is recorded with its last known state and not drift-checked
/// until it can be read. Every earlier generation stays restorable.
///
/// Returns the new generation, or `None` when no transaction was open.
pub fn keep_as_is(
    conn: &mut Connection,
    sys: Sys<'_>,
    store: &BlobStore<'_>,
) -> EngineResult<Option<i64>> {
    let Some(txn) = open_transaction(conn)? else {
        return Ok(None);
    };
    let steps = load_steps(conn, txn)?;
    let active = txn::active_entries(conn)?;

    // Last known state: the active generation's, else the step's `before`.
    let mut known: Vec<(ResourceKey, ResourceState)> = active
        .iter()
        .map(|(k, (s, _))| (k.clone(), s.clone()))
        .collect();
    for js in &steps {
        if !active.contains_key(&js.step.key) {
            known.push((js.step.key.clone(), js.step.before.clone()));
        }
    }

    let mut entries = Entries::new();
    for (key, last_known) in known {
        let entry = match observe(sys, &key) {
            Ok(o) => {
                if let Some(content) = &o.content {
                    store.put(content)?;
                }
                (o.state, true)
            }
            Err(e) if crashed(&e) => return Err(e),
            Err(_) => (last_known, false),
        };
        entries.insert(key, entry);
    }

    let label = GenLabel {
        kind: GenKind::Drift,
        label_key: "history.keptAsIs".into(),
        label_args: "{}".into(),
    };
    let tx = conn.transaction()?;
    for js in &steps {
        txn::record_first_seen(&tx, &js.step.key, &js.step.before)?;
    }
    let seq = txn::insert_generation(&tx, sys, &label, &entries)?;
    tx.execute(
        "UPDATE journal SET status = 'rolled_back', resolution = 'keep_as_is' WHERE txn = ?1",
        [txn],
    )?;
    tx.commit()?;
    txn::clean_all(conn, sys, txn, &steps)?;
    Ok(Some(seq))
}

/// Deletes temp files that an earlier run had to leave (held open then).
/// Part of [`recover`]; on its own before [`keep_as_is`].
pub fn retry_ledger_temps(conn: &Connection, sys: Sys<'_>) -> EngineResult<()> {
    let open = open_transaction(conn)?;
    let items: Vec<(String, String)> = {
        let mut q = conn.prepare("SELECT item, data FROM app_ledger WHERE kind = ?1")?;
        q.query_map([LEDGER_TEMP_KIND], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?
    };
    for (item, data) in items {
        let parsed = item
            .strip_prefix("temp:")
            .and_then(|rest| rest.split_once(':'))
            .and_then(|(t, i)| Some((t.parse::<i64>().ok()?, i.parse::<usize>().ok()?)));
        let (Some((txn, idx)), Ok(key)) = (parsed, ResourceKey::parse(&data)) else {
            // Not ours to understand; it must not block every start
            // (review finding 10). The row stays for a later look.
            continue;
        };
        // The open transaction's own temp files may be the only copy of a
        // half-done replace's old content; its rollback repairs first and
        // deletes them itself (review finding 1, 2026-12-18).
        if open == Some(txn) {
            continue;
        }
        match step::clean_temps(sys, &key, txn, idx) {
            Ok(()) => {
                conn.execute("DELETE FROM app_ledger WHERE item = ?1", params![item])?;
            }
            Err(e) if crashed(&e) => return Err(e),
            // Still held: try again at the next start.
            Err(_) => {}
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "recovery_tests.rs"]
mod tests;
