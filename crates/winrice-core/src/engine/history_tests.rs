//! Drift, retention and pruning (spec 003 §8, §10; ADR 0009 level 3).

use super::*;
use crate::engine::db;
use crate::engine::observe::capture;
use crate::engine::plan::{Snapshot, build};
use crate::engine::txn::tests::{World, active, k};
use crate::engine::txn::{Outcome, Request, apply};
use crate::sys::{Fs, RegKind, RegValue, Registry};
use std::path::Path;

fn file(store: &BlobStore<'_>, data: &[u8]) -> ResourceState {
    ResourceState::File {
        hash: store.put(data).expect("put"),
        size: data.len() as u64,
    }
}

/// Applies `target` the way the app will: capture, plan, apply.
fn apply_target(
    conn: &mut Connection,
    w: &World,
    store: &BlobStore<'_>,
    target: &Snapshot,
    kind: GenKind,
) -> i64 {
    let current = capture(w.sys(), store, target.keys()).expect("capture");
    let plan = build(&current, target).expect("plan");
    let outcome = apply(
        conn,
        w.sys(),
        store,
        &Request {
            plan: &plan,
            shown_hash: &plan.hash,
            target,
            label: GenLabel {
                kind,
                label_key: "history.test".into(),
                label_args: "{}".into(),
            },
            target_seq: None,
        },
    )
    .expect("apply");
    let Outcome::Committed { seq, .. } = outcome else {
        panic!("{outcome:?}");
    };
    seq
}

fn config_target(store: &BlobStore<'_>, config: &[u8], theme: Option<&[u8]>, on: u8) -> Snapshot {
    let mut t = Snapshot::new();
    t.insert(k(r"dir:{RoamingAppData}\yasb"), ResourceState::Dir);
    t.insert(
        k(r"file:{RoamingAppData}\yasb\config.yaml"),
        file(store, config),
    );
    t.insert(k(r"dir:{RoamingAppData}\yasb\themes"), ResourceState::Dir);
    t.insert(
        k(r"file:{RoamingAppData}\yasb\themes\a.css"),
        theme.map_or(ResourceState::Absent, |d| file(store, d)),
    );
    t.insert(
        k(r"regkey:HKCU\Software\WinRice-Test\Run"),
        ResourceState::RegKey,
    );
    t.insert(
        k(r"regval:HKCU\Software\WinRice-Test\Run|On"),
        ResourceState::RegValue(RegValue {
            kind: RegKind::Dword,
            data: vec![on, 0, 0, 0],
        }),
    );
    t
}

fn edit(w: &World, data: &[u8]) {
    let p = Path::new(r"C:\u\roaming\yasb\config.yaml");
    w.fake.remove_file(p).expect("remove");
    w.fake.put_file(p, data);
}

fn label_of(conn: &Connection, seq: i64) -> String {
    conn.query_row(
        "SELECT label_key FROM generations WHERE seq = ?1",
        [seq],
        |r| r.get(0),
    )
    .expect("generation")
}

#[test]
fn drift_is_recorded_and_merged() {
    let w = World::new();
    let store = w.store();
    let mut conn = db::open_in_memory().expect("db");
    assert_eq!(
        check_drift(&mut conn, w.sys(), &store).expect("check"),
        None,
        "nothing managed yet"
    );
    let applied = apply_target(
        &mut conn,
        &w,
        &store,
        &config_target(&store, b"v1", Some(b"t"), 1),
        GenKind::Apply,
    );
    assert_eq!(
        check_drift(&mut conn, w.sys(), &store).expect("check"),
        None
    );

    edit(&w, b"edited by hand");
    let d1 = check_drift(&mut conn, w.sys(), &store)
        .expect("check")
        .expect("drift");
    assert_eq!(active(&conn), Some(d1));
    assert_eq!(label_of(&conn, d1), DRIFT_LABEL);
    let entries = txn::active_entries(&conn).expect("entries");
    let (ResourceState::File { hash, .. }, true) =
        &entries[&k(r"file:{RoamingAppData}\yasb\config.yaml")]
    else {
        panic!("a tracked file");
    };
    assert_eq!(store.get(hash).expect("stored"), b"edited by hand");

    // A second manual change merges into one drift point.
    edit(&w, b"edited again");
    let d2 = check_drift(&mut conn, w.sys(), &store)
        .expect("check")
        .expect("drift");
    assert!(d2 > d1, "seq only grows");
    let seqs: Vec<i64> = generations(&conn)
        .expect("list")
        .iter()
        .map(|g| g.seq)
        .collect();
    assert_eq!(seqs, vec![d2, applied], "the first drift point was merged");

    // A pinned drift point is never merged away.
    set_pinned(&conn, d2, true).expect("pin");
    edit(&w, b"third");
    let d3 = check_drift(&mut conn, w.sys(), &store)
        .expect("check")
        .expect("drift");
    assert_eq!(generations(&conn).expect("list").len(), 3);
    assert_eq!(active(&conn), Some(d3));
}

#[test]
fn an_unreadable_entry_is_tracked_again_once_readable() {
    let w = World::new();
    let store = w.store();
    let mut conn = db::open_in_memory().expect("db");
    apply_target(
        &mut conn,
        &w,
        &store,
        &config_target(&store, b"v1", None, 1),
        GenKind::Apply,
    );
    // Make the config entry untracked, as "keep things as they are" does
    // for a file it couldn't read.
    conn.execute(
        "UPDATE generation_entries SET tracked = 0 WHERE resource_key LIKE '%config.yaml'",
        [],
    )
    .expect("update");
    {
        let _held = w
            .fake
            .hold(Path::new(r"C:\u\roaming\yasb\config.yaml"))
            .expect("hold");
        assert_eq!(
            check_drift(&mut conn, w.sys(), &store).expect("check"),
            None,
            "still unreadable: nothing new to record"
        );
    }
    let seq = check_drift(&mut conn, w.sys(), &store)
        .expect("check")
        .expect("recorded once readable");
    let entries = txn::active_entries(&conn).expect("entries");
    assert!(entries[&k(r"file:{RoamingAppData}\yasb\config.yaml")].1);
    assert_eq!(active(&conn), Some(seq));
}

/// Inserts a bare generation for retention tests.
fn new_gen(conn: &Connection, kind: &str) -> i64 {
    conn.execute(
        "INSERT INTO generations (kind, label_key, created_at) VALUES (?1, 'x', 0)",
        [kind],
    )
    .expect("insert");
    conn.last_insert_rowid()
}

#[test]
fn retention_keeps_what_the_spec_says() {
    let conn = db::open_in_memory().expect("db");
    let base = new_gen(&conn, "baseline");
    let mut applies = Vec::new();
    let mut drifts = Vec::new();
    for i in 0..8 {
        applies.push(new_gen(&conn, if i % 2 == 0 { "apply" } else { "restore" }));
        drifts.push(new_gen(&conn, "drift"));
    }
    let pinned = applies[1];
    conn.execute("UPDATE generations SET pinned = 1 WHERE seq = ?1", [pinned])
        .expect("pin");
    // Active is an old point (after a rollback the user may sit on one).
    let act = applies[2];
    conn.execute("INSERT INTO active (id, seq) VALUES (1, ?1)", [act])
        .expect("active");

    let kept = kept(&conn, 3).expect("kept");
    let mut want = BTreeSet::from([base, pinned, act, drifts[1]]);
    want.insert(act - 1); // the one before active: drifts[1]
    want.insert(drifts[2]); // drift on the kept active point
    for i in 5..8 {
        want.insert(applies[i]);
        want.insert(drifts[i]);
    }
    assert_eq!(kept, want);
    assert!(!kept.contains(&applies[0]) && !kept.contains(&drifts[0]));
}

#[test]
fn prune_removes_unreachable_points_and_blobs_only() {
    let w = World::new();
    let store = w.store();
    let mut conn = db::open_in_memory().expect("db");
    let g1 = apply_target(
        &mut conn,
        &w,
        &store,
        &config_target(&store, b"only in g1", Some(b"t1"), 1),
        GenKind::Apply,
    );
    let g2 = apply_target(
        &mut conn,
        &w,
        &store,
        &config_target(&store, b"in g2", Some(b"t1"), 2),
        GenKind::Apply,
    );
    let g3 = apply_target(
        &mut conn,
        &w,
        &store,
        &config_target(&store, b"in g3", None, 3),
        GenKind::Apply,
    );
    // A stray temp file of an interrupted put.
    w.fake.add_dir_all(r"C:\u\local\state\store\ab");
    w.fake.put_file(r"C:\u\local\state\store\ab\junk.tmp", b"x");

    let pruned = prune(&mut conn, &store, 1).expect("prune");
    assert_eq!(pruned.generations, vec![g1]);
    assert_eq!(pruned.strays, 1);
    let left: Vec<i64> = generations(&conn)
        .expect("list")
        .iter()
        .map(|g| g.seq)
        .collect();
    assert_eq!(left, vec![g3, g2]);
    assert!(!store.contains(&Hash::of(b"only in g1")).expect("query"));
    assert!(
        store.contains(&Hash::of(b"t1")).expect("query"),
        "g2 needs it"
    );
    // The original config is its first-seen state: restoring the baseline needs it.
    assert!(store.contains(&Hash::of(b"old config")).expect("query"));
    assert_every_kept_generation_is_rebuildable(&conn, &store);
    assert_eq!(pruned.blobs, 1);
}

fn assert_every_kept_generation_is_rebuildable(conn: &Connection, store: &BlobStore<'_>) {
    let mut q = conn
        .prepare("SELECT state FROM generation_entries")
        .expect("query");
    let states: Vec<String> = q
        .query_map([], |r| r.get(0))
        .expect("rows")
        .collect::<Result<_, _>>()
        .expect("states");
    for s in states {
        if let Some(ResourceState::File { hash, .. }) = ResourceState::from_db(&s) {
            store.get(&hash).expect("content of a kept point is stored");
        }
    }
}

/// A tiny deterministic generator, so a failure reproduces exactly.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
}

/// ADR 0009 level 3: random applies, restores, manual edits, drift checks
/// and pruning keep the invariants of spec 003 §12.
#[test]
fn random_histories_keep_the_invariants() {
    for seed in 1..=8 {
        let mut rng = Lcg(seed);
        let w = World::new();
        let store = w.store();
        let mut conn = db::open_in_memory().expect("db");
        let configs: [&[u8]; 4] = [b"a", b"b", b"c", b"d"];
        let mut last_seq = 0;
        let mut baseline = None;
        for _ in 0..60 {
            match rng.next(6) {
                0 | 1 => {
                    let theme = [None, Some(&b"t1"[..]), Some(&b"t2"[..])][rng.next(3) as usize];
                    let kind = if rng.next(4) == 0 {
                        GenKind::Restore
                    } else {
                        GenKind::Apply
                    };
                    let target = config_target(
                        &store,
                        configs[rng.next(4) as usize],
                        theme,
                        rng.next(3) as u8,
                    );
                    let kind = if baseline.is_none() {
                        GenKind::Baseline
                    } else {
                        kind
                    };
                    let seq = apply_target(&mut conn, &w, &store, &target, kind);
                    baseline.get_or_insert(seq);
                }
                2 => edit(&w, configs[rng.next(4) as usize]),
                3 => {
                    let before = active(&conn);
                    let mergeable = before.is_some_and(|a| {
                        generations(&conn)
                            .expect("list")
                            .iter()
                            .any(|g| g.seq == a && g.kind == "drift" && g.label_key == DRIFT_LABEL)
                    });
                    if let Some(new) = check_drift(&mut conn, w.sys(), &store).expect("drift") {
                        // Consecutive drift is merged: the old drift point is gone.
                        let gone = generations(&conn)
                            .expect("list")
                            .iter()
                            .all(|g| Some(g.seq) != before);
                        assert!(!mergeable || gone, "seed {seed}: drift {new} not merged");
                    }
                }
                4 => {
                    prune(&mut conn, &store, 1 + rng.next(3) as usize).expect("prune");
                }
                _ => {
                    // Back to a random point still kept, or to "as before WinRice".
                    // Manual changes are recorded first (spec 003 §8); that
                    // may merge a drift point away, so pick after it.
                    check_drift(&mut conn, w.sys(), &store).expect("drift first");
                    let gens = generations(&conn).expect("list");
                    if gens.is_empty() {
                        continue;
                    }
                    let pick = rng.next(gens.len() as u64 + 1) as usize;
                    let seq = gens.get(pick).map(|g| g.seq);
                    restore(&mut conn, &w, &store, seq);
                    let want = restore_target(&conn, seq).expect("target");
                    let now = capture(w.sys(), &store, want.keys()).expect("read");
                    assert_eq!(now, want, "seed {seed}: restored exactly");
                }
            }
            let gens = generations(&conn).expect("list");
            if let Some(newest) = gens.first() {
                assert!(newest.seq >= last_seq, "seq never goes back");
                last_seq = newest.seq;
            }
            let seqs: BTreeSet<i64> = gens.iter().map(|g| g.seq).collect();
            if let Some(a) = active(&conn) {
                assert!(seqs.contains(&a), "the active point is never pruned");
            }
            if let Some(b) = baseline {
                assert!(seqs.contains(&b), "the baseline is never pruned");
            }
            assert_every_kept_generation_is_rebuildable(&conn, &store);
        }
    }
}

/// Applies a restore plan and returns the new generation.
fn restore(conn: &mut Connection, w: &World, store: &BlobStore<'_>, seq: Option<i64>) -> i64 {
    let (plan, target, _) = plan_restore(conn, w.sys(), store, seq).expect("plan");
    let outcome = apply(
        conn,
        w.sys(),
        store,
        &Request {
            plan: &plan,
            shown_hash: &plan.hash,
            target: &target,
            label: GenLabel {
                kind: GenKind::Restore,
                label_key: "history.restored".into(),
                label_args: "{}".into(),
            },
            target_seq: seq,
        },
    )
    .expect("apply");
    let Outcome::Committed { seq, .. } = outcome else {
        panic!("{outcome:?}");
    };
    seq
}

/// Everything except WinRice's own state folder.
fn user_side(w: &World) -> crate::sys::fake::Snapshot {
    let mut s = w.fake.snapshot();
    s.files.retain(|p, _| !p.starts_with(r"C:\U\LOCAL\STATE"));
    s
}

#[test]
fn restoring_a_point_undoes_what_came_later() {
    let w = World::new();
    let pristine = user_side(&w);
    let store = w.store();
    let mut conn = db::open_in_memory().expect("db");
    let g1 = apply_target(
        &mut conn,
        &w,
        &store,
        &config_target(&store, b"v1", Some(b"t1"), 1),
        GenKind::Apply,
    );
    let after_g1 = user_side(&w);
    // A later point adds a file g1 never listed.
    let mut later = config_target(&store, b"v2", None, 2);
    later.insert(
        k(r"file:{RoamingAppData}\yasb\extra.css"),
        file(&store, b"extra"),
    );
    apply_target(&mut conn, &w, &store, &later, GenKind::Apply);
    assert!(w.fake.file(r"C:\u\roaming\yasb\extra.css").is_some());

    let r = restore(&mut conn, &w, &store, Some(g1));
    assert_eq!(user_side(&w), after_g1, "exactly as at g1, extra.css gone");
    let target_seq: Option<i64> = conn
        .query_row(
            "SELECT target_seq FROM journal ORDER BY txn DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .expect("journal");
    assert_eq!(target_seq, Some(g1));
    assert_eq!(active(&conn), Some(r));

    // "As before WinRice": every managed resource back to its first-seen state.
    restore(&mut conn, &w, &store, None);
    assert_eq!(user_side(&w), pristine, "zero residue");
    let (plan, _, _) = plan_restore(&conn, w.sys(), &store, None).expect("plan");
    assert!(plan.is_empty(), "nothing left to do");

    assert!(matches!(
        plan_restore(&conn, w.sys(), &store, Some(999)),
        Err(EngineError::NoGeneration(999))
    ));
}

/// Review finding 5 (2026-12-08): applying a desired state that no longer
/// lists something an earlier apply installed removes it, and the new
/// generation matches the disk, so restoring the active point changes
/// nothing.
#[test]
fn an_apply_removes_what_the_new_desired_state_drops() {
    let w = World::new();
    let store = w.store();
    let mut conn = db::open_in_memory().expect("db");
    let extra = k(r"file:{RoamingAppData}\yasb\extra.css");
    let mut first = config_target(&store, b"v1", Some(b"t1"), 1);
    first.insert(extra.clone(), file(&store, b"extra"));
    apply_target(&mut conn, &w, &store, &first, GenKind::Apply);
    assert!(w.fake.file(r"C:\u\roaming\yasb\extra.css").is_some());

    // The second desired state doesn't mention extra.css at all.
    let wanted = config_target(&store, b"v2", Some(b"t2"), 2);
    let target = super::apply_target(&conn, &wanted).expect("target");
    assert_eq!(target.get(&extra), Some(&ResourceState::Absent));
    let g2 = apply_target(&mut conn, &w, &store, &target, GenKind::Apply);
    assert!(w.fake.file(r"C:\u\roaming\yasb\extra.css").is_none());
    assert!(
        generation_entries(&conn, g2)
            .expect("entries")
            .contains_key(&extra)
    );

    let (plan, _, _) = plan_restore(&conn, w.sys(), &store, Some(g2)).expect("plan");
    assert!(
        plan.is_empty(),
        "restoring the active point changes nothing"
    );
}

/// Review finding 6 (2026-12-08, user decision): a folder or key WinRice
/// created is kept, not emptied, when it holds things WinRice doesn't
/// manage. Everything else still goes back, and the plan says what stayed.
#[test]
fn a_folder_with_foreign_files_is_kept_and_reported() {
    let w = World::new();
    let pristine = user_side(&w);
    let store = w.store();
    let mut conn = db::open_in_memory().expect("db");
    apply_target(
        &mut conn,
        &w,
        &store,
        &config_target(&store, b"v1", Some(b"t1"), 1),
        GenKind::Apply,
    );
    // YASB (or the user) puts its own things into what WinRice created.
    w.fake
        .put_file(r"C:\u\roaming\yasb\themes\user.css", b"mine");
    let run = crate::sys::HkcuKey::new(r"Software\WinRice-Test\Run").expect("key");
    let theirs = RegValue {
        kind: RegKind::Dword,
        data: vec![7, 0, 0, 0],
    };
    w.fake.set_value(&run, "Theirs", &theirs).expect("set");

    let (plan, _, kept) = plan_restore(&conn, w.sys(), &store, None).expect("plan");
    let themes = k(r"dir:{RoamingAppData}\yasb\themes");
    let run_key = k(r"regkey:HKCU\Software\WinRice-Test\Run");
    assert_eq!(kept.len(), 2, "{kept:?}");
    assert!(
        kept.iter()
            .any(|x| x.key == themes && x.foreign == ["user.css"])
    );
    assert!(
        kept.iter()
            .any(|x| x.key == run_key && x.foreign == ["|Theirs"])
    );
    assert!(!plan.is_empty(), "the rest still goes back");
    restore(&mut conn, &w, &store, None);

    // Everything WinRice did is undone; only the two holders stay, with the
    // user's things in them.
    assert_eq!(
        w.fake.read(Path::new(r"C:\u\roaming\yasb\themes\user.css")),
        Ok(b"mine".to_vec())
    );
    assert_eq!(w.fake.get_value(&run, "Theirs"), Ok(Some(theirs)));
    assert!(w.fake.file(r"C:\u\roaming\yasb\themes\a.css").is_none());
    assert_eq!(
        w.fake.read(Path::new(r"C:\u\roaming\yasb\config.yaml")),
        Ok(b"old config".to_vec())
    );
    let (again, _, kept) = plan_restore(&conn, w.sys(), &store, None).expect("plan");
    assert!(again.is_empty(), "nothing left to do");
    assert_eq!(kept.len(), 2, "still reported");

    // Once the user's things are gone, the holders go too: zero residue.
    w.fake
        .remove_file(Path::new(r"C:\u\roaming\yasb\themes\user.css"))
        .expect("remove");
    w.fake.delete_value(&run, "Theirs").expect("delete");
    restore(&mut conn, &w, &store, None);
    assert_eq!(user_side(&w), pristine);
}

#[test]
fn retention_of_zero_is_refused_and_one_is_kept() {
    let conn = db::open_in_memory().expect("db");
    let set = |v: &str| {
        conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('retention', ?1)",
            [v],
        )
        .expect("set");
    };
    set("1");
    assert_eq!(retention(&conn).expect("one"), 1);
    set("0");
    assert!(retention(&conn).is_err());
}
