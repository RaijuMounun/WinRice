//! Recovery and "keep things as they are" on the fake system
//! (ADR 0009 level 2, spec 003 §12).

use super::*;
use crate::engine::db;
use crate::engine::observe::read_state;
use crate::engine::txn::tests::{World, active, journal_status, k, req};
use crate::engine::txn::{Outcome, apply};
use crate::sys::fake::{CrashPoint, FaultOn};
use crate::sys::{Fs, SysError};
use std::path::Path;

/// The number of system calls an undisturbed apply makes, and the 1-based
/// call number of the first log line containing `needle`.
fn calls_of_apply(needle: &str) -> (u64, u64) {
    let w = World::new();
    let store = w.store();
    let (plan, target) = w.plan(&store);
    let mut conn = db::open_in_memory().expect("db");
    let start = w.fake.calls();
    apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target)).expect("apply");
    let log = w.fake.log();
    let at = log[start as usize..]
        .iter()
        .position(|l| l.contains(needle))
        .expect("needle in log") as u64
        + 1;
    (w.fake.calls() - start, at)
}

/// Crashes an apply at call `n` and restarts the fake.
fn crashed_world(n: u64, point: CrashPoint) -> (World, Connection) {
    let w = World::new();
    let mut conn = db::open_in_memory().expect("db");
    {
        let store = w.store();
        let (plan, target) = w.plan(&store);
        w.fake.crash_at(n, point);
        let r = apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target));
        assert!(r.is_err() && w.fake.has_crashed(), "crashed at {n}");
    }
    w.fake.restart();
    (w, conn)
}

#[test]
fn nothing_to_do_on_a_clean_start() {
    let w = World::new();
    let store = w.store();
    let mut conn = db::open_in_memory().expect("db");
    assert_eq!(
        recover(&mut conn, w.sys(), &store).expect("recover"),
        Recovery::Clean
    );
    assert_eq!(keep_as_is(&mut conn, w.sys(), &store).expect("keep"), None);
    assert_eq!(needs_repair(&conn).expect("query"), None);
}

/// A crash during recovery itself, at every call, for a few apply crash
/// points: running recovery again always ends at exactly the start.
#[test]
fn a_crash_during_recovery_is_recoverable_too() {
    let (calls, _) = calls_of_apply("set_value");
    // The start, with the store as `plan` leaves it.
    let start_state = {
        let w = World::new();
        let store = w.store();
        w.plan(&store);
        w.fake.snapshot()
    };
    for n in [calls / 3, calls / 2, calls - 20] {
        // Count recovery's calls after this apply crash.
        let rec_calls = {
            let (w, mut conn) = crashed_world(n, CrashPoint::AfterEffect);
            let store = w.store();
            let start = w.fake.calls();
            recover(&mut conn, w.sys(), &store).expect("recover");
            w.fake.calls() - start
        };
        for m in 1..=rec_calls {
            for point in [CrashPoint::BeforeEffect, CrashPoint::AfterEffect] {
                let (w, mut conn) = crashed_world(n, CrashPoint::AfterEffect);
                let store = w.store();
                w.fake.crash_at(m, point);
                assert!(recover(&mut conn, w.sys(), &store).is_err());
                w.fake.restart();
                let r = recover(&mut conn, w.sys(), &store).expect("second recovery");
                assert!(
                    matches!(
                        r,
                        Recovery::RolledBack {
                            drift_seq: None,
                            ..
                        }
                    ),
                    "apply {n}, recovery {m} {point:?}: {r:?}"
                );
                assert_eq!(
                    w.fake.snapshot(),
                    start_state,
                    "apply {n}, recovery {m} {point:?}"
                );
                assert_eq!(
                    recover(&mut conn, w.sys(), &store).expect("third"),
                    Recovery::Clean
                );
            }
        }
    }
}

#[test]
fn a_change_made_meanwhile_is_kept_and_recorded() {
    // Crash right after the new config was moved into place.
    let (calls, replace_at) = calls_of_apply("replace C:\\U\\ROAMING\\YASB\\CONFIG.YAML");
    assert!(replace_at < calls);
    let (w, mut conn) = crashed_world(replace_at, CrashPoint::AfterEffect);
    let store = w.store();
    // The user edits the file before WinRice starts again.
    w.fake
        .remove_file(Path::new(r"C:\u\roaming\yasb\config.yaml"))
        .expect("remove");
    w.fake
        .put_file(r"C:\u\roaming\yasb\config.yaml", b"my own edit");

    let r = recover(&mut conn, w.sys(), &store).expect("recover");
    let Recovery::RolledBack {
        txn,
        drift_seq: Some(seq),
    } = r
    else {
        panic!("{r:?}");
    };
    assert_eq!(journal_status(&conn, txn), "rolled_back");
    assert_eq!(
        w.fake.file(r"C:\u\roaming\yasb\config.yaml").as_deref(),
        Some(&b"my own edit"[..]),
        "never overwritten"
    );
    assert_eq!(active(&conn), Some(seq));
    let entries = txn::active_entries(&conn).expect("entries");
    let (state, tracked) = &entries[&k(r"file:{RoamingAppData}\yasb\config.yaml")];
    assert!(tracked);
    let ResourceState::File { hash, .. } = state else {
        panic!("{state:?}");
    };
    assert_eq!(store.get(hash).expect("stored"), b"my own edit");
    // Everything else went back.
    assert_eq!(
        read_state(w.sys(), &k(r"file:{RoamingAppData}\yasb\gone.css")).expect("read"),
        read_state(
            World::new().sys(),
            &k(r"file:{RoamingAppData}\yasb\gone.css")
        )
        .expect("read")
    );
}

/// The `needs_repair` path: retries are counted, the reasons are shown, and
/// "keep things as they are" lifts the block without touching anything.
#[test]
fn needs_repair_then_keep_as_is() {
    let w = World::new();
    let store = w.store();
    let (plan, target) = w.plan(&store);
    let mut conn = db::open_in_memory().expect("db");
    w.fake.inject(
        r"HKCU\Software\WinRice-Test\Run|YASB",
        FaultOn::Write,
        SysError::AccessDenied,
        None,
    );
    w.fake.inject_after(
        r"C:\u\roaming\yasb\themes\a.css",
        FaultOn::Write,
        SysError::AccessDenied,
        1,
        None,
    );
    let outcome =
        apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target)).expect("apply");
    let Outcome::NeedsRepair { txn, .. } = outcome else {
        panic!("{outcome:?}");
    };

    for retries in 1..=2 {
        let r = recover(&mut conn, w.sys(), &store).expect("recover");
        let Recovery::NeedsRepair(info) = r else {
            panic!("{r:?}");
        };
        assert_eq!(info.txn, txn);
        assert_eq!(info.retries, retries);
        assert_eq!(info.pending.len(), 1);
        assert!(info.pending[0].0.ends_with("a.css"), "{info:?}");
        assert_eq!(needs_repair(&conn).expect("query"), Some(info));
    }

    let on_disk = w.fake.snapshot();
    let seq = keep_as_is(&mut conn, w.sys(), &store)
        .expect("keep")
        .expect("a transaction was open");
    assert_eq!(w.fake.snapshot(), on_disk, "nothing on the system changed");
    assert_eq!(journal_status(&conn, txn), "rolled_back");
    let resolution: Option<String> = conn
        .query_row(
            "SELECT resolution FROM journal WHERE txn = ?1",
            [txn],
            |r| r.get(0),
        )
        .expect("row");
    assert_eq!(resolution.as_deref(), Some("keep_as_is"));
    assert_eq!(active(&conn), Some(seq));
    assert_eq!(needs_repair(&conn).expect("query"), None);

    // The new generation is exactly what is on disk.
    let entries = txn::active_entries(&conn).expect("entries");
    for (key, (state, tracked)) in &entries {
        assert!(tracked, "{key}");
        assert_eq!(&read_state(w.sys(), key).expect("read"), state, "{key}");
    }
    assert!(entries.contains_key(&k(r"file:{RoamingAppData}\yasb\themes\a.css")));

    // The block is lifted: new work may start.
    w.fake.clear_faults();
    assert_eq!(
        recover(&mut conn, w.sys(), &store).expect("recover"),
        Recovery::Clean
    );
}

#[test]
fn keep_as_is_records_an_unreadable_file_untracked() {
    let w = World::new();
    let store = w.store();
    let (plan, target) = w.plan(&store);
    let mut conn = db::open_in_memory().expect("db");
    w.fake.inject(
        r"HKCU\Software\WinRice-Test\Run|YASB",
        FaultOn::Write,
        SysError::AccessDenied,
        None,
    );
    w.fake.inject_after(
        r"C:\u\roaming\yasb\themes\a.css",
        FaultOn::Write,
        SysError::AccessDenied,
        1,
        None,
    );
    apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target)).expect("apply");
    // Now someone holds the file open for good.
    w.fake.clear_faults();
    let _held = w
        .fake
        .hold(Path::new(r"C:\u\roaming\yasb\themes\a.css"))
        .expect("hold");
    keep_as_is(&mut conn, w.sys(), &store)
        .expect("keep")
        .expect("open transaction");
    let entries = txn::active_entries(&conn).expect("entries");
    let (state, tracked) = &entries[&k(r"file:{RoamingAppData}\yasb\themes\a.css")];
    assert!(!tracked, "not drift-checked until it can be read");
    assert_eq!(*state, ResourceState::Absent, "its last known state");
}

#[test]
fn temp_files_held_open_are_removed_at_a_later_start() {
    let (_, temp_at) = calls_of_apply("write_new C:\\U\\ROAMING\\YASB\\.CONFIG.YAML.WR-");
    let (w, mut conn) = crashed_world(temp_at, CrashPoint::AfterEffect);
    let store = w.store();
    let temp = r"C:\u\roaming\yasb\.config.yaml.wr-1-2.tmp";
    assert!(w.fake.file(temp).is_some(), "the crash left a temp file");
    w.fake
        .inject(temp, FaultOn::Write, SysError::AccessDenied, None);

    let r = recover(&mut conn, w.sys(), &store).expect("recover");
    assert!(matches!(r, Recovery::RolledBack { .. }), "{r:?}");
    assert!(w.fake.file(temp).is_some(), "still held");
    let ledger: i64 = conn
        .query_row("SELECT count(*) FROM app_ledger", [], |r| r.get(0))
        .expect("count");
    assert_eq!(ledger, 1);

    w.fake.clear_faults();
    assert_eq!(
        recover(&mut conn, w.sys(), &store).expect("recover"),
        Recovery::Clean
    );
    assert!(w.fake.file(temp).is_none(), "removed at the next start");
    let ledger: i64 = conn
        .query_row("SELECT count(*) FROM app_ledger", [], |r| r.get(0))
        .expect("count");
    assert_eq!(ledger, 0);
}

/// Review finding 9 (2026-12-08): a changed resource that can't be read
/// (here a folder now sits where the file was) is recorded in the
/// kept-changes point with its last known state, not WinRice's content.
#[test]
fn an_unreadable_kept_change_records_the_last_known_state() {
    let (_, at) = calls_of_apply(r"replace C:\U\ROAMING\YASB\CONFIG.YAML");
    let (w, mut conn) = crashed_world(at, CrashPoint::AfterEffect);
    let store = w.store();
    let config = r"C:\u\roaming\yasb\config.yaml";
    w.fake.remove_file(Path::new(config)).expect("remove");
    w.fake.add_dir_all(config);

    let r = recover(&mut conn, w.sys(), &store).expect("recover");
    assert!(
        matches!(
            r,
            Recovery::RolledBack {
                drift_seq: Some(_),
                ..
            }
        ),
        "{r:?}"
    );
    let entries = txn::active_entries(&conn).expect("entries");
    let (state, tracked) = &entries[&k(r"file:{RoamingAppData}\yasb\config.yaml")];
    assert!(!tracked, "not drift-checked until it can be read");
    assert_eq!(
        *state,
        ResourceState::File {
            hash: crate::engine::hash::Hash::of(b"old config"),
            size: 10,
        },
        "the state before WinRice, its last known one"
    );
}

/// Review finding 10 (2026-12-08): recovery that fails with an error (here a
/// full disk while saving the user's changed content) sets "needs repair"
/// instead of failing every start, so "keep things as they are" works.
#[test]
fn a_recovery_error_needs_repair_and_keep_as_is_still_works() {
    let (_, at) = calls_of_apply(r"replace C:\U\ROAMING\YASB\CONFIG.YAML");
    let (w, mut conn) = crashed_world(at, CrashPoint::AfterEffect);
    let store = w.store();
    let edit = b"edited by the user";
    let config = Path::new(r"C:\u\roaming\yasb\config.yaml");
    w.fake.remove_file(config).expect("remove");
    w.fake.put_file(config, edit);
    let hex = crate::engine::hash::Hash::of(edit).to_hex();
    let temp = format!(r"C:\u\local\state\store\{}\{hex}.tmp", &hex[..2]);
    w.fake
        .inject(&temp, FaultOn::Write, SysError::DiskFull, None);

    let r = recover(&mut conn, w.sys(), &store).expect("no error");
    let Recovery::NeedsRepair(info) = r else {
        panic!("{r:?}");
    };
    assert_eq!(info.retries, 1);
    assert!(
        info.pending
            .iter()
            .any(|(_, why)| why.contains("disk is full")),
        "{info:?}"
    );

    w.fake.clear_faults();
    let seq = keep_as_is(&mut conn, w.sys(), &store).expect("keep");
    assert!(seq.is_some());
    assert_eq!(w.fake.read(config), Ok(edit.to_vec()), "nothing changed");
}

/// A ledger row WinRice can't parse doesn't stop the start.
#[test]
fn a_bad_ledger_row_is_skipped() {
    let w = World::new();
    let store = w.store();
    let mut conn = db::open_in_memory().expect("db");
    conn.execute(
        "INSERT INTO app_ledger (item, kind, data) VALUES ('temp:x', ?1, 'nonsense')",
        [crate::engine::txn::LEDGER_TEMP_KIND],
    )
    .expect("insert");
    assert_eq!(
        recover(&mut conn, w.sys(), &store).expect("recover"),
        Recovery::Clean
    );
}

/// Review finding 16 (2026-12-08): "needs repair" lists only what needs
/// repair, not the conflicts whose content was kept.
#[test]
fn needs_repair_lists_only_what_needs_repair() {
    let (_, at) = calls_of_apply(r"remove_file C:\U\ROAMING\YASB\GONE.CSS");
    let (w, mut conn) = crashed_world(at, CrashPoint::BeforeEffect);
    let store = w.store();
    // The user changes the theme WinRice wrote: kept as theirs.
    let theme = Path::new(r"C:\u\roaming\yasb\themes\a.css");
    w.fake.remove_file(theme).expect("remove");
    w.fake.put_file(theme, b"the user's theme");
    // Another program holds config.yaml open: its undo can't run.
    let held = w
        .fake
        .hold(Path::new(r"C:\u\roaming\yasb\config.yaml"))
        .expect("hold");

    let r = recover(&mut conn, w.sys(), &store).expect("recover");
    let Recovery::NeedsRepair(info) = r else {
        panic!("{r:?}");
    };
    let keys: Vec<&str> = info.pending.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(
        keys,
        [r"file:{RoamingAppData}\yasb\config.yaml"],
        "{info:?}"
    );

    // Once it is free, the retry finishes and leaves no stale reason.
    drop(held);
    let r = recover(&mut conn, w.sys(), &store).expect("retry");
    assert!(
        matches!(
            r,
            Recovery::RolledBack {
                drift_seq: Some(_),
                ..
            }
        ),
        "{r:?}"
    );
    // The folder WinRice made stays, since the user's theme is in it.
    assert_eq!(w.fake.read(theme), Ok(b"the user's theme".to_vec()));
    let config_reason: Option<String> = conn
        .query_row(
            "SELECT reason FROM journal_steps WHERE resource_key = ?1",
            [r"file:{RoamingAppData}\yasb\config.yaml"],
            |r| r.get(0),
        )
        .expect("step");
    assert_eq!(config_reason, None);
}

/// Review finding 1 (2026-12-18): with the forward backup held open, the
/// rollback lists it in the app ledger. If the undo's replace is then cut in
/// half by a crash, start-up must not delete that backup before the rollback
/// uses it: `config.yaml` comes back, nothing is recorded as the user's change.
#[test]
fn recover_keeps_the_backup_a_half_done_replace_needs() {
    const CONFIG: &str = r"C:\u\roaming\yasb\config.yaml";
    let faults = |w: &World| {
        // The undo's replace stops between its two renames.
        w.fake.inject_after(
            CONFIG,
            FaultOn::Write,
            SysError::ReplaceIncomplete,
            1,
            Some(1),
        );
        w.fake.inject_after(
            r"C:\u\roaming\yasb\.config.yaml.wr-1-2.old",
            FaultOn::Write,
            SysError::SharingViolation,
            1,
            None,
        );
        w.fake.inject(
            &crate::sys::fold_case(r"HKCU\Software\WinRice-Test\Run|YASB"),
            FaultOn::Write,
            SysError::AccessDenied,
            Some(1),
        );
    };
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
    let mut crashed_in_undo = 0;
    for n in 1..=calls {
        for point in [CrashPoint::BeforeEffect, CrashPoint::AfterEffect] {
            let at = format!("call {n} {point:?}");
            let w = World::new();
            let store = w.store();
            let (plan, target) = w.plan(&store);
            let mut conn = db::open_in_memory().expect("db");
            faults(&w);
            w.fake.crash_at(n, point);
            let _ = apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target));
            if !w.fake.has_crashed() {
                continue;
            }
            w.fake.restart();
            w.fake.clear_faults();
            let ledger: i64 = conn
                .query_row("SELECT count(*) FROM app_ledger", [], |r| r.get(0))
                .expect("count");
            if ledger > 0 {
                crashed_in_undo += 1;
            }
            let result = recover(&mut conn, w.sys(), &store).expect("recover");
            if matches!(result, Recovery::Clean) {
                continue; // crashed before the transaction opened or after it closed
            }
            assert!(
                matches!(
                    result,
                    Recovery::RolledBack {
                        drift_seq: None,
                        ..
                    }
                ),
                "{at}: {result:?}"
            );
            assert_eq!(
                w.fake.read(Path::new(CONFIG)),
                Ok(b"old config".to_vec()),
                "{at}: config.yaml is back"
            );
            assert_eq!(active(&conn), None, "{at}: no kept changes");
        }
    }
    assert!(crashed_in_undo > 0, "some crash fell after the ledger row");
}

/// Review finding 2 (2026-12-18): a resource the user changed into something
/// the engine can't read (a file over the size limit, a junction on the way)
/// is a conflict like any other: kept and recorded, never "needs repair".
#[test]
fn an_unreadable_change_made_meanwhile_is_kept() {
    let (calls, replace_at) = calls_of_apply("replace C:\\U\\ROAMING\\YASB\\CONFIG.YAML");
    assert!(replace_at < calls);
    let too_large = |w: &World| {
        w.fake.put_file(
            r"C:\u\roaming\yasb\config.yaml",
            &vec![b'x'; 17 * 1024 * 1024],
        );
    };
    let linked = |w: &World| w.fake.put_link(r"C:\u\roaming\yasb");
    for (name, change) in [
        ("too large", &too_large as &dyn Fn(&World)),
        ("link", &linked),
    ] {
        let (w, mut conn) = crashed_world(replace_at, CrashPoint::AfterEffect);
        let store = w.store();
        change(&w);
        let r = recover(&mut conn, w.sys(), &store).expect("recover");
        let Recovery::RolledBack {
            drift_seq: Some(seq),
            ..
        } = r
        else {
            panic!("{name}: {r:?}");
        };
        assert_eq!(active(&conn), Some(seq), "{name}: recorded as kept");
    }
}

/// Review finding 3 (2026-12-18): a forward backup left behind because it was
/// held open is no proof of a half-done replace once the step is done. If
/// the user deletes the file before recovery, the deletion is kept.
#[test]
fn a_held_backup_does_not_undo_the_users_deletion() {
    const CONFIG: &str = r"C:\u\roaming\yasb\config.yaml";
    let (_, yasb_at) = calls_of_apply("set_value");
    let w = World::new();
    let mut conn = db::open_in_memory().expect("db");
    {
        let store = w.store();
        let (plan, target) = w.plan(&store);
        w.fake.inject_after(
            r"C:\u\roaming\yasb\.config.yaml.wr-1-2.old",
            FaultOn::Write,
            SysError::SharingViolation,
            1,
            None,
        );
        w.fake.crash_at(yasb_at, CrashPoint::BeforeEffect);
        let r = apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target));
        assert!(r.is_err() && w.fake.has_crashed());
    }
    w.fake.restart();
    w.fake.clear_faults();
    assert!(
        w.fake
            .file(r"C:\u\roaming\yasb\.config.yaml.wr-1-2.old")
            .is_some(),
        "the held backup is still there"
    );
    w.fake
        .remove_file(Path::new(CONFIG))
        .expect("the user deletes it");
    let store = w.store();
    let r = recover(&mut conn, w.sys(), &store).expect("recover");
    assert!(
        matches!(
            r,
            Recovery::RolledBack {
                drift_seq: Some(_),
                ..
            }
        ),
        "{r:?}"
    );
    assert!(w.fake.file(CONFIG).is_none(), "the deletion is kept");
}

/// Review of the fix for finding 3: once a step is undone, its replace and
/// its undo both finished, so no leftover backup is evidence of anything. A
/// crash later in the rollback, then the user deleting the file: kept.
#[test]
fn leftover_backups_of_an_undone_step_prove_nothing() {
    const CONFIG: &str = r"C:\u\roaming\yasb\config.yaml";
    let faults = |w: &World| {
        for backup in [".config.yaml.wr-1-2.old", ".config.yaml.wr-1-2u.old"] {
            w.fake.inject_after(
                &format!(r"C:\u\roaming\yasb\{backup}"),
                FaultOn::Write,
                SysError::SharingViolation,
                1,
                None,
            );
        }
        w.fake.inject(
            &crate::sys::fold_case(r"HKCU\Software\WinRice-Test\Run|YASB"),
            FaultOn::Write,
            SysError::AccessDenied,
            Some(1),
        );
    };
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
    let mut checked = 0;
    for n in 1..=calls {
        let w = World::new();
        let store = w.store();
        let (plan, target) = w.plan(&store);
        let mut conn = db::open_in_memory().expect("db");
        faults(&w);
        w.fake.crash_at(n, CrashPoint::AfterEffect);
        let _ = apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target));
        if !w.fake.has_crashed() {
            continue;
        }
        w.fake.restart();
        w.fake.clear_faults();
        let undone: bool = conn
            .query_row(
                "SELECT count(*) FROM journal_steps s JOIN journal j USING (txn)
                 WHERE j.status = 'pending' AND s.status = 'undone' AND s.resource_key LIKE '%config.yaml'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .expect("query")
            > 0;
        if !undone || w.fake.file(CONFIG).is_none() {
            continue;
        }
        checked += 1;
        w.fake
            .remove_file(Path::new(CONFIG))
            .expect("the user deletes it");
        let r = recover(&mut conn, w.sys(), &store).expect("recover");
        assert!(
            w.fake.file(CONFIG).is_none(),
            "call {n}: kept deleted ({r:?})"
        );
    }
    assert!(checked > 0, "some crash fell after the undo of config.yaml");
}

/// Faults that make an apply roll back and leave its transaction open
/// ("needs repair"): the registry write fails, then undoing `a.css` fails.
fn rollback_faults(w: &World) {
    w.fake.inject(
        r"HKCU\Software\WinRice-Test\Run|YASB",
        FaultOn::Write,
        SysError::AccessDenied,
        None,
    );
    w.fake.inject_after(
        r"C:\u\roaming\yasb\themes\a.css",
        FaultOn::Write,
        SysError::AccessDenied,
        1,
        None,
    );
}

/// Arms a crash `n` calls after this point, if any; returns the call count
/// now, to measure the operation's own calls.
fn arm(w: &World, crash: Option<(u64, CrashPoint)>) -> u64 {
    let base = w.fake.calls();
    if let Some((n, point)) = crash {
        w.fake.crash_at(base + n, point);
    }
    base
}

type CrashCase =
    fn(&World, &mut Connection, Option<(u64, CrashPoint)>) -> (EngineResult<String>, u64);

/// After a crash nothing else can happen in a real process, so every
/// operation must stop with the crash itself: never record it as "this
/// resource is unreadable" or carry on. Guards every crash path
/// against regressions. The `crashed()` guards turned off survive it only
/// because a later call always follows (see `.cargo/mutants.toml`).
#[test]
fn a_crash_always_stops_the_operation() {
    let cases: [(&str, CrashCase); 4] = [
        ("apply with rollback", |w, conn, crash| {
            let store = w.store();
            let (plan, target) = w.plan(&store);
            rollback_faults(w);
            let base = arm(w, crash);
            let r = apply(conn, w.sys(), &store, &req(&plan, &plan.hash, &target));
            (r.map(|o| format!("{o:?}")), w.fake.calls() - base)
        }),
        ("keep as is", |w, conn, crash| {
            let store = w.store();
            let (plan, target) = w.plan(&store);
            rollback_faults(w);
            apply(conn, w.sys(), &store, &req(&plan, &plan.hash, &target)).expect("apply");
            w.fake.clear_faults();
            // Held for good: the unreadable-file path runs too.
            std::mem::forget(w.fake.hold(Path::new(r"C:\u\roaming\yasb\themes\a.css")));
            let base = arm(w, crash);
            let r = keep_as_is(conn, w.sys(), &store);
            (r.map(|o| format!("{o:?}")), w.fake.calls() - base)
        }),
        ("drift check", |w, conn, crash| {
            let store = w.store();
            let (plan, target) = w.plan(&store);
            apply(conn, w.sys(), &store, &req(&plan, &plan.hash, &target)).expect("apply");
            w.fake
                .put_file(r"C:\u\roaming\yasb\themes\a.css", b"changed by the user");
            std::mem::forget(w.fake.hold(Path::new(r"C:\u\roaming\yasb\config.yaml")));
            let base = arm(w, crash);
            let r = crate::engine::history::check_drift(conn, w.sys(), &store);
            (r.map(|o| format!("{o:?}")), w.fake.calls() - base)
        }),
        (
            "recovery after a crash in the rollback",
            |w, conn, crash| {
                let store = w.store();
                let (plan, target) = w.plan(&store);
                rollback_faults(w);
                // A crash late in the apply, during its undo, leaves ledger rows.
                arm(w, Some((40, CrashPoint::AfterEffect)));
                let _ = apply(conn, w.sys(), &store, &req(&plan, &plan.hash, &target));
                w.fake.restart();
                w.fake.clear_faults();
                let base = arm(w, crash);
                let r = recover(conn, w.sys(), &store);
                (r.map(|o| format!("{o:?}")), w.fake.calls() - base)
            },
        ),
    ];
    for (what, case) in cases {
        let calls = {
            let w = World::new();
            let mut conn = db::open_in_memory().expect("db");
            case(&w, &mut conn, None).1
        };
        assert!(calls > 0, "{what} makes system calls");
        for n in 1..=calls {
            for point in [CrashPoint::BeforeEffect, CrashPoint::AfterEffect] {
                let w = World::new();
                let mut conn = db::open_in_memory().expect("db");
                let (r, _) = case(&w, &mut conn, Some((n, point)));
                if w.fake.has_crashed() {
                    assert!(
                        matches!(&r, Err(e) if txn::crashed(e)),
                        "{what}: crash at call {n} {point:?} gave {r:?}"
                    );
                }
            }
        }
    }
}

/// A crash right after a replace stopped halfway leaves the old content only
/// in the backup. If recovery can't read that backup, the transaction needs
/// repair; recovery doesn't stop with the error, and doesn't guess.
#[test]
fn an_unreadable_backup_after_a_crash_needs_repair() {
    const CONFIG: &str = r"C:\u\roaming\yasb\config.yaml";
    let forward = |w: &World| {
        w.fake
            .inject(CONFIG, FaultOn::Write, SysError::ReplaceIncomplete, Some(1));
    };
    let backup = r"C:\u\roaming\yasb\.config.yaml.wr-1-2.old";
    let mut checked = 0;
    for n in 1..200 {
        let w = World::new();
        let store = w.store();
        let (plan, target) = w.plan(&store);
        let mut conn = db::open_in_memory().expect("db");
        forward(&w);
        w.fake.crash_at(n, CrashPoint::AfterEffect);
        let _ = apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target));
        if !w.fake.has_crashed() {
            break;
        }
        w.fake.restart();
        w.fake.clear_faults();
        // Only the crash that leaves the replace half done.
        if w.fake.file(backup).is_none() || w.fake.file(CONFIG).is_some() {
            continue;
        }
        checked += 1;
        w.fake
            .inject(backup, FaultOn::Any, SysError::AccessDenied, None);
        let result = recover(&mut conn, w.sys(), &store).expect("recover");
        let Recovery::NeedsRepair(info) = &result else {
            panic!("{result:?}");
        };
        // Put on the step it belongs to, so the user sees which file.
        assert!(
            info.pending
                .iter()
                .any(|(key, _)| key.ends_with("config.yaml")),
            "{info:?}"
        );
        w.fake.clear_faults();
        assert!(w.fake.file(backup).is_some(), "the backup is kept");
    }
    assert!(checked > 0, "a crash left the replace half done");
}

/// A temp file still held at the next start stays in the ledger for the
/// start after that; recovery doesn't fail because of it.
#[test]
fn a_still_held_temp_waits_for_a_later_start() {
    let w = World::new();
    let store = w.store();
    let (plan, target) = w.plan(&store);
    let mut conn = db::open_in_memory().expect("db");
    let backup = r"C:\u\roaming\yasb\.config.yaml.wr-1-2.old";
    w.fake
        .inject_after(backup, FaultOn::Write, SysError::SharingViolation, 1, None);
    apply(&mut conn, w.sys(), &store, &req(&plan, &plan.hash, &target)).expect("apply");
    let ledger = |conn: &Connection| -> i64 {
        conn.query_row("SELECT count(*) FROM app_ledger", [], |r| r.get(0))
            .expect("count")
    };
    assert_eq!(ledger(&conn), 1);
    assert_eq!(
        recover(&mut conn, w.sys(), &store).expect("recover"),
        Recovery::Clean
    );
    assert_eq!(ledger(&conn), 1, "still held: kept for later");
    w.fake.clear_faults();
    assert_eq!(
        recover(&mut conn, w.sys(), &store).expect("recover"),
        Recovery::Clean
    );
    assert_eq!(ledger(&conn), 0, "deleted once free");
    assert!(w.fake.file(backup).is_none());
}
