//! Transaction tests on the fake system (ADR 0009 levels 1 and 2).

use super::*;
use crate::engine::db;
use crate::engine::observe::capture;
use crate::engine::plan::build;
use crate::engine::resource::Roots;
use crate::sys::fake::{CrashPoint, FakeSystem, FaultOn, Snapshot as FakeSnapshot};
use crate::sys::{Fs, HkcuKey, RegKind, RegValue, SysError};
use std::path::{Path, PathBuf};

pub(crate) fn roots() -> Roots {
    Roots {
        profile: PathBuf::from(r"C:\u"),
        roaming_app_data: PathBuf::from(r"C:\u\roaming"),
        local_app_data: PathBuf::from(r"C:\u\local"),
        state: PathBuf::from(r"C:\u\local\state"),
    }
}

pub(crate) fn k(s: &str) -> ResourceKey {
    ResourceKey::parse(s).expect("valid key")
}

pub(crate) fn req<'r>(plan: &'r Plan, shown_hash: &'r Hash, target: &'r Snapshot) -> Request<'r> {
    Request {
        plan,
        shown_hash,
        target,
        label: label(),
        target_seq: None,
    }
}

pub(crate) fn label() -> GenLabel {
    GenLabel {
        kind: GenKind::Apply,
        label_key: "history.applied".into(),
        label_args: "{}".into(),
    }
}

/// A system with an existing file to change and one to delete, and a target
/// that creates a folder with a file, a registry key and a value. Every
/// content involved is already in the store, so a run of `apply` changes the
/// store only if something is wrong.
pub(crate) struct World {
    pub(crate) fake: FakeSystem,
    roots: Roots,
}

impl World {
    pub(crate) fn new() -> Self {
        let fake = FakeSystem::new();
        fake.add_dir_all(r"C:\u\roaming\yasb");
        fake.add_dir_all(r"C:\u\local\state");
        fake.add_key_all(&HkcuKey::new(r"Software\WinRice-Test").expect("valid"));
        fake.put_file(r"C:\u\roaming\yasb\config.yaml", b"old config");
        fake.put_file(r"C:\u\roaming\yasb\gone.css", b"to delete");
        Self {
            fake,
            roots: roots(),
        }
    }

    pub(crate) fn sys(&self) -> Sys<'_> {
        Sys {
            fs: &self.fake,
            reg: &self.fake,
            clock: &self.fake,
            roots: &self.roots,
        }
    }

    pub(crate) fn store(&self) -> BlobStore<'_> {
        BlobStore::open(&self.fake, &self.fake, Path::new(r"C:\u\local\state\store"))
            .expect("store")
    }

    pub(crate) fn target(&self, store: &BlobStore<'_>) -> Snapshot {
        let file = |data: &[u8]| ResourceState::File {
            hash: store.put(data).expect("put"),
            size: data.len() as u64,
        };
        let mut t = Snapshot::new();
        t.insert(k(r"dir:{RoamingAppData}\yasb"), ResourceState::Dir);
        t.insert(
            k(r"file:{RoamingAppData}\yasb\config.yaml"),
            file(b"new config"),
        );
        t.insert(
            k(r"file:{RoamingAppData}\yasb\gone.css"),
            ResourceState::Absent,
        );
        t.insert(k(r"dir:{RoamingAppData}\yasb\themes"), ResourceState::Dir);
        t.insert(
            k(r"file:{RoamingAppData}\yasb\themes\a.css"),
            file(b"a theme"),
        );
        t.insert(
            k(r"regkey:HKCU\Software\WinRice-Test\Run"),
            ResourceState::RegKey,
        );
        t.insert(
            k(r"regval:HKCU\Software\WinRice-Test\Run|YASB"),
            ResourceState::RegValue(RegValue {
                kind: RegKind::Sz,
                data: "y\0".encode_utf16().flat_map(u16::to_le_bytes).collect(),
            }),
        );
        t
    }

    /// The plan, built from what is on the system now. Capturing stores the
    /// current contents, as the caller of `apply` would have done.
    pub(crate) fn plan(&self, store: &BlobStore<'_>) -> (Plan, Snapshot) {
        let target = self.target(store);
        let current = capture(self.sys(), store, target.keys()).expect("capture");
        (build(&current, &target).expect("plan"), target)
    }
}

pub(crate) fn journal_status(conn: &Connection, txn: i64) -> String {
    conn.query_row("SELECT status FROM journal WHERE txn = ?1", [txn], |r| {
        r.get(0)
    })
    .expect("journal row")
}

pub(crate) fn active(conn: &Connection) -> Option<i64> {
    conn.query_row("SELECT seq FROM active", [], |r| r.get(0))
        .optional()
        .expect("query")
}

#[test]
fn apply_commits_the_target() {
    let w = World::new();
    let store = w.store();
    let (plan, target) = w.plan(&store);
    assert_eq!(plan.steps.len(), 6);
    let mut conn = db::open_in_memory().expect("db");

    let outcome =
        apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target)).expect("apply");
    let Outcome::Committed { txn, seq } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(journal_status(&conn, txn), "committed");
    assert_eq!(active(&conn), Some(seq));
    let entries: i64 = conn
        .query_row(
            "SELECT count(*) FROM generation_entries WHERE seq = ?1",
            [seq],
            |r| r.get(0),
        )
        .expect("count");
    assert_eq!(entries, target.len() as i64);

    let now = capture(w.sys(), &store, target.keys()).expect("read back");
    assert_eq!(now, target);
    let names = w
        .fake
        .list_dir(Path::new(r"C:\u\roaming\yasb"))
        .expect("list");
    assert!(
        names.iter().all(|n| !n.contains(".wr-")),
        "no temp files left: {names:?}"
    );

    // Applying the same target again is an empty plan.
    let (again, _) = w.plan(&store);
    assert!(again.is_empty());
}

#[test]
fn nothing_runs_without_the_shown_hash_or_after_a_change() {
    let w = World::new();
    let store = w.store();
    let (plan, target) = w.plan(&store);
    let mut conn = db::open_in_memory().expect("db");
    let before = w.fake.snapshot();

    let wrong = Hash::of(b"another plan");
    assert!(matches!(
        apply(&mut conn, w.sys(), &store, &req(&plan, &wrong, &target)),
        Err(EngineError::PlanChanged)
    ));

    // The user edits the file between plan and apply.
    w.fake
        .put_file(r"C:\u\roaming\yasb\config.yaml", b"edited meanwhile");
    let edited = w.fake.snapshot();
    assert!(matches!(
        apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target)),
        Err(EngineError::Conflict { .. })
    ));
    assert_eq!(w.fake.snapshot(), edited);
    assert_ne!(edited, before);
    let journals: i64 = conn
        .query_row("SELECT count(*) FROM journal", [], |r| r.get(0))
        .expect("count");
    assert_eq!(journals, 0, "refused before the journal");
}

#[test]
fn a_failed_step_rolls_everything_back() {
    let w = World::new();
    let store = w.store();
    let (plan, target) = w.plan(&store);
    let mut conn = db::open_in_memory().expect("db");
    let before = w.fake.snapshot();
    // The registry value is written after the files and folders.
    w.fake.inject(
        &crate::sys::fold_case(r"HKCU\Software\WinRice-Test\Run|YASB"),
        FaultOn::Write,
        SysError::AccessDenied,
        None,
    );

    let outcome =
        apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target)).expect("apply");
    let Outcome::RolledBack { txn, error } = outcome else {
        panic!("{outcome:?}");
    };
    assert!(matches!(error, EngineError::Sys(SysError::AccessDenied)));
    assert_eq!(journal_status(&conn, txn), "rolled_back");
    assert_eq!(active(&conn), None);
    assert_eq!(w.fake.snapshot(), before, "exactly as it was");
    assert_eq!(open_transaction(&conn).expect("query"), None);
}

#[test]
fn an_undo_that_fails_needs_repair_and_blocks_new_work() {
    let w = World::new();
    let store = w.store();
    let (plan, target) = w.plan(&store);
    let mut conn = db::open_in_memory().expect("db");
    let before = w.fake.snapshot();
    // The last write fails, so everything is undone...
    w.fake.inject(
        r"HKCU\Software\WinRice-Test\Run|YASB",
        FaultOn::Write,
        SysError::AccessDenied,
        None,
    );
    // ...but the new theme file can be written once and then not deleted.
    w.fake.inject_after(
        r"C:\u\roaming\yasb\themes\a.css",
        FaultOn::Write,
        SysError::AccessDenied,
        1,
        None,
    );

    let outcome =
        apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target)).expect("apply");
    let Outcome::NeedsRepair { txn, error } = outcome else {
        panic!("{outcome:?}");
    };
    assert!(matches!(error, EngineError::Sys(SysError::AccessDenied)));
    assert_eq!(journal_status(&conn, txn), "needs_repair");
    let reason: Option<String> = conn
        .query_row(
            "SELECT reason FROM journal_steps WHERE txn = ?1 AND resource_key LIKE '%a.css'",
            [txn],
            |r| r.get(0),
        )
        .expect("step");
    assert!(reason.is_some(), "the blocked step says why");

    // Nothing new may start while it is open.
    assert_eq!(open_transaction(&conn).expect("query"), Some(txn));
    assert!(matches!(
        apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target)),
        Err(EngineError::OpenTransaction { .. })
    ));

    // "Try again" once the file is free: back to exactly the start.
    w.fake.clear_faults();
    let again = roll_back(&mut conn, w.sys(), &store, txn).expect("retry");
    assert!(matches!(again, Rollback::Done { drift_seq: None }));
    assert_eq!(journal_status(&conn, txn), "rolled_back");
    assert_eq!(w.fake.snapshot(), before);
}

/// ADR 0009 level 2: crash at every system call of an apply, before and
/// after its effect. After a restart, rolling back the open transaction (as
/// recovery will) must give back exactly the starting state; a crash after
/// the commit must leave exactly the target.
#[test]
fn a_crash_at_any_call_is_recoverable() {
    // Count the calls of an undisturbed run.
    let calls = {
        let w = World::new();
        let store = w.store();
        let (plan, target) = w.plan(&store);
        let mut conn = db::open_in_memory().expect("db");
        let start = w.fake.calls();
        apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target)).expect("apply");
        w.fake.calls() - start
    };
    assert!(calls > 20, "a real workload: {calls} calls");

    let mut after_state: Option<FakeSnapshot> = None;
    for n in 1..=calls {
        for point in [CrashPoint::BeforeEffect, CrashPoint::AfterEffect] {
            let w = World::new();
            let store = w.store();
            let (plan, target) = w.plan(&store);
            let mut conn = db::open_in_memory().expect("db");
            let before = w.fake.snapshot();
            w.fake.crash_at(n, point);

            let result = apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target));
            assert!(w.fake.has_crashed(), "call {n} {point:?} was reached");
            assert!(result.is_err(), "a dead process reports nothing");
            w.fake.restart();

            match open_transaction(&conn).expect("query") {
                Some(txn) => {
                    let r = roll_back(&mut conn, w.sys(), &store, txn).expect("recover");
                    assert!(
                        matches!(r, Rollback::Done { drift_seq: None }),
                        "call {n} {point:?}: {r:?}"
                    );
                    assert_eq!(w.fake.snapshot(), before, "call {n} {point:?}");
                }
                None if active(&conn).is_some() => {
                    // Crashed while deleting temp files after the commit.
                    let now = capture(w.sys(), &store, target.keys()).expect("read");
                    assert_eq!(now, target, "call {n} {point:?}");
                    let snap = w.fake.snapshot();
                    if let Some(a) = &after_state {
                        assert_eq!(&snap, a, "call {n} {point:?}: leftovers");
                    }
                    after_state = Some(snap);
                }
                // Crashed in the pre-check: nothing was written.
                None => assert_eq!(w.fake.snapshot(), before, "call {n} {point:?}"),
            }
        }
    }
}

/// Review finding 1 (2026-12-08): a crash between the two renames of a
/// replace leaves the target missing and its old content only in the backup
/// file. Recovery must put the old content back, not record the missing file
/// as the user's change. Crashes at every call, with `config.yaml`'s replace
/// half-done in the forward pass, or in the undo pass after a later step
/// fails.
#[test]
fn a_crash_in_a_half_done_replace_is_recoverable() {
    const CONFIG: &str = r"C:\u\roaming\yasb\config.yaml";
    let forward = |w: &World| {
        w.fake
            .inject(CONFIG, FaultOn::Write, SysError::ReplaceIncomplete, Some(1));
    };
    let undo = |w: &World| {
        w.fake.inject_after(
            CONFIG,
            FaultOn::Write,
            SysError::ReplaceIncomplete,
            1,
            Some(1),
        );
        w.fake.inject(
            &crate::sys::fold_case(r"HKCU\Software\WinRice-Test\Run|YASB"),
            FaultOn::Write,
            SysError::AccessDenied,
            Some(1),
        );
    };
    for (name, faults) in [("forward", &forward as &dyn Fn(&World)), ("undo", &undo)] {
        let calls = {
            let w = World::new();
            let store = w.store();
            let (plan, target) = w.plan(&store);
            let mut conn = db::open_in_memory().expect("db");
            faults(&w);
            let start = w.fake.calls();
            let _ = apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target));
            w.fake.calls() - start
        };
        for n in 1..=calls {
            for point in [CrashPoint::BeforeEffect, CrashPoint::AfterEffect] {
                let at = format!("{name}: call {n} {point:?}");
                let w = World::new();
                let store = w.store();
                let (plan, target) = w.plan(&store);
                let mut conn = db::open_in_memory().expect("db");
                let before = w.fake.snapshot();
                faults(&w);
                w.fake.crash_at(n, point);
                let _ = apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target));
                if !w.fake.has_crashed() {
                    continue; // the run ended sooner than call n
                }
                w.fake.restart();
                // A fault not reached before the crash fires now; the next
                // start (or "retry") gets past it.
                let Some(txn) = open_transaction(&conn).expect("query") else {
                    // Crashed in the pre-check or after the commit.
                    assert!(
                        active(&conn).is_some() || w.fake.snapshot() == before,
                        "{at}"
                    );
                    continue;
                };
                let mut result = roll_back(&mut conn, w.sys(), &store, txn).expect("recover");
                for _ in 0..2 {
                    if matches!(result, Rollback::NeedsRepair(_)) {
                        result = roll_back(&mut conn, w.sys(), &store, txn).expect("retry");
                    }
                }
                assert!(
                    matches!(result, Rollback::Done { drift_seq: None }),
                    "{at}: {result:?}"
                );
                assert_eq!(journal_status(&conn, txn), "rolled_back", "{at}");
                assert_eq!(active(&conn), None, "{at}: no kept changes");
                assert_eq!(w.fake.snapshot(), before, "{at}");
            }
        }
    }
}

/// Review finding 2 (2026-12-08): a step after the one that was cut off
/// never touched its resource, so whatever is there now is the user's own.
/// It must not become a "kept change", and a file held open there must not
/// block the rollback.
#[test]
fn rollback_ignores_steps_that_never_ran() {
    const GONE: &str = r"C:\u\roaming\yasb\gone.css";
    let gone = k(r"file:{RoamingAppData}\yasb\gone.css");
    for held in [false, true] {
        let mut checked = false;
        for n in 1.. {
            let w = World::new();
            let store = w.store();
            let (plan, target) = w.plan(&store);
            let mut conn = db::open_in_memory().expect("db");
            w.fake.crash_at(n, CrashPoint::AfterEffect);
            let _ = apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target));
            assert!(w.fake.has_crashed(), "crashed before the gone.css step ran");
            w.fake.restart();
            let Some(txn) = open_transaction(&conn).expect("query") else {
                continue;
            };
            let steps = load_steps(&conn, txn).expect("steps");
            let first_todo = steps.iter().position(|s| s.status == "todo");
            let gone_idx = steps.iter().position(|s| s.step.key == gone);
            let (Some(first_todo), Some(gone_idx)) = (first_todo, gone_idx) else {
                continue;
            };
            if gone_idx <= first_todo {
                break; // reached the gone.css step: every case was seen
            }
            // The user edits a file this transaction would only have touched
            // later; or another program holds it open.
            w.fake.put_file(GONE, b"the user's edit");
            let hold = held.then(|| w.fake.hold(Path::new(GONE)).expect("hold"));

            let r = roll_back(&mut conn, w.sys(), &store, txn).expect("recover");
            drop(hold);
            assert!(
                matches!(r, Rollback::Done { drift_seq: None }),
                "call {n}, held {held}: {r:?}"
            );
            assert_eq!(active(&conn), None, "call {n}: no kept-changes point");
            assert_eq!(
                w.fake.read(Path::new(GONE)).expect("read"),
                b"the user's edit"
            );
            assert_eq!(
                w.fake
                    .read(Path::new(r"C:\u\roaming\yasb\config.yaml"))
                    .expect("read"),
                b"old config"
            );
            checked = true;
        }
        assert!(checked, "some crash point fell before the gone.css step");
    }
}

/// Review finding 7 (2026-12-08): a backup that stays held open after a
/// verified write doesn't undo the apply; it is left for a later start.
#[test]
fn a_held_backup_does_not_undo_a_good_write() {
    let w = World::new();
    let store = w.store();
    let (plan, target) = w.plan(&store);
    let mut conn = db::open_in_memory().expect("db");
    let backup = r"C:\u\roaming\yasb\.config.yaml.wr-1-2.old";
    // Skips the step's own clean start, when there is no backup yet.
    w.fake
        .inject_after(backup, FaultOn::Write, SysError::SharingViolation, 1, None);
    let outcome =
        apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target)).expect("apply");
    assert!(matches!(outcome, Outcome::Committed { .. }), "{outcome:?}");
    assert!(w.fake.file(backup).is_some(), "still there");
    let ledger: i64 = conn
        .query_row("SELECT count(*) FROM app_ledger", [], |r| r.get(0))
        .expect("count");
    assert_eq!(ledger, 1, "deleted at a later start");
}

/// Review finding 8 (2026-12-08): a replace cut in half during an undo is
/// put right with the undo pass's names; its backup is not left behind.
#[test]
fn a_half_done_undo_replace_leaves_no_backup() {
    let w = World::new();
    let store = w.store();
    let (plan, target) = w.plan(&store);
    let mut conn = db::open_in_memory().expect("db");
    // The forward replace works; the undo's replace stops halfway once.
    w.fake.inject_after(
        r"C:\u\roaming\yasb\config.yaml",
        FaultOn::Write,
        SysError::ReplaceIncomplete,
        1,
        Some(1),
    );
    w.fake.inject(
        &crate::sys::fold_case(r"HKCU\Software\WinRice-Test\Run|YASB"),
        FaultOn::Write,
        SysError::AccessDenied,
        Some(1),
    );
    let _ = apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target));
    assert!(
        w.fake
            .file(r"C:\u\roaming\yasb\.config.yaml.wr-1-2u.old")
            .is_none(),
        "the undo's backup is dropped"
    );
    assert_eq!(
        w.fake.read(Path::new(r"C:\u\roaming\yasb\config.yaml")),
        Ok(b"new config".to_vec()),
        "the state before the undo is back"
    );
}

/// Review finding 11 (2026-12-08): the folders and the registry a commit
/// touched are flushed before the database records it.
#[test]
fn a_commit_flushes_what_it_touched_first() {
    let w = World::new();
    let store = w.store();
    let (plan, target) = w.plan(&store);
    let mut conn = db::open_in_memory().expect("db");
    let start = w.fake.log().len();
    apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target)).expect("apply");
    let log = w.fake.log()[start..].join("\n");
    for flushed in [
        r"flush_dir C:\U\ROAMING",
        r"flush_dir C:\U\ROAMING\YASB",
        r"flush_dir C:\U\ROAMING\YASB\THEMES",
        "flush HKCU",
    ] {
        assert!(log.contains(flushed), "{flushed} in\n{log}");
    }
}

/// Generations and journal rows carry the clock's time in seconds.
#[test]
fn rows_are_stamped_with_the_clock() {
    let w = World::new();
    let store = w.store();
    let (plan, target) = w.plan(&store);
    let mut conn = db::open_in_memory().expect("db");
    let Outcome::Committed { seq, .. } =
        apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target)).expect("apply")
    else {
        panic!("not committed");
    };
    let now = crate::sys::Clock::now(&w.fake)
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after 1970")
        .as_secs() as i64;
    assert!(now > 1, "the fake clock starts well after 1970");
    let generation: i64 = conn
        .query_row(
            "SELECT created_at FROM generations WHERE seq = ?1",
            [seq],
            |r| r.get(0),
        )
        .expect("generation");
    assert_eq!(generation, now);
    let journal: i64 = conn
        .query_row(
            "SELECT started_at FROM journal ORDER BY txn DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .expect("journal");
    assert_eq!(journal, now);
}
