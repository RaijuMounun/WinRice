//! ADR 0009 level 5: a whole transaction on the real disk and registry, in a
//! temp folder and under `HKCU\Software\WinRice-Test` only (spec 003 §9).
//! Applies a target, then applies the captured start as the next target and
//! checks everything is back byte for byte.
#![cfg(windows)]

use std::process::Command;
use winrice_core::engine::db;
use winrice_core::engine::observe::{Sys, capture};
use winrice_core::engine::plan::{Snapshot, build};
use winrice_core::engine::resource::{ResourceKey, ResourceState, Roots};
use winrice_core::engine::store::BlobStore;
use winrice_core::engine::txn::{GenKind, GenLabel, Outcome, Request, apply};
use winrice_core::sys::win32::{WinFs, WinRegistry};
use winrice_core::sys::{HkcuKey, RegKind, RegValue, Registry, SystemClock};

struct TestKey(HkcuKey);

impl Drop for TestKey {
    fn drop(&mut self) {
        let _ = Command::new("reg")
            .args(["delete", &self.0.to_string(), "/f"])
            .output();
        if let Some(base) = self.0.parent() {
            let _ = WinRegistry.delete_key(&base);
        }
    }
}

fn label(kind: GenKind) -> GenLabel {
    GenLabel {
        kind,
        label_key: "history.test".into(),
        label_args: "{}".into(),
    }
}

#[test]
fn apply_then_restore_on_the_real_system() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = dir.path();
    for sub in ["roaming\\yasb", "local", "state"] {
        std::fs::create_dir_all(root.join(sub)).expect("dirs");
    }
    std::fs::write(root.join("roaming\\yasb\\config.yaml"), b"old config").expect("seed");
    let roots = Roots {
        profile: root.to_path_buf(),
        roaming_app_data: root.join("roaming"),
        local_app_data: root.join("local"),
        state: root.join("state"),
    };
    let base = HkcuKey::new(r"Software\WinRice-Test").expect("key");
    let _ = WinRegistry.create_key(&base);
    let reg_name = format!("Apply-{}", std::process::id());
    let _cleanup = TestKey(base.join(&reg_name).expect("key"));

    let (fs, reg, clock) = (WinFs, WinRegistry, SystemClock);
    let sys = Sys {
        fs: &fs,
        reg: &reg,
        clock: &clock,
        roots: &roots,
    };
    let store = BlobStore::open(&fs, &clock, &root.join("state\\store")).expect("store");
    let mut conn = db::open(&root.join("state\\winrice.db")).expect("db");

    let file = |data: &[u8]| ResourceState::File {
        hash: store.put(data).expect("put"),
        size: data.len() as u64,
    };
    let k = |s: &str| ResourceKey::parse(s).expect("key");
    let mut target = Snapshot::new();
    target.insert(
        k(r"file:{RoamingAppData}\yasb\config.yaml"),
        file(b"new config"),
    );
    target.insert(k(r"dir:{RoamingAppData}\yasb\themes"), ResourceState::Dir);
    target.insert(
        k(r"file:{RoamingAppData}\yasb\themes\a.css"),
        file(b"a theme"),
    );
    target.insert(
        k(&format!(r"regkey:HKCU\Software\WinRice-Test\{reg_name}")),
        ResourceState::RegKey,
    );
    target.insert(
        k(&format!(r"regval:HKCU\Software\WinRice-Test\{reg_name}|On")),
        ResourceState::RegValue(RegValue {
            kind: RegKind::Dword,
            data: vec![1, 0, 0, 0],
        }),
    );

    let start = capture(sys, &store, target.keys()).expect("capture");
    let plan = build(&start, &target).expect("plan");
    let outcome = apply(
        &mut conn,
        sys,
        &store,
        &Request {
            plan: &plan,
            shown_hash: &plan.hash,
            target: &target,
            label: label(GenKind::Apply),
            target_seq: None,
        },
    )
    .expect("apply");
    assert!(matches!(outcome, Outcome::Committed { .. }), "{outcome:?}");
    assert_eq!(capture(sys, &store, target.keys()).expect("read"), target);
    assert_eq!(
        std::fs::read(root.join("roaming\\yasb\\config.yaml")).expect("read"),
        b"new config"
    );

    // Back to the start: the same machinery with the old snapshot as target.
    let now = capture(sys, &store, start.keys()).expect("capture");
    let back = build(&now, &start).expect("plan");
    let outcome = apply(
        &mut conn,
        sys,
        &store,
        &Request {
            plan: &back,
            shown_hash: &back.hash,
            target: &start,
            label: label(GenKind::Restore),
            target_seq: None,
        },
    )
    .expect("restore");
    assert!(matches!(outcome, Outcome::Committed { .. }), "{outcome:?}");
    assert_eq!(capture(sys, &store, start.keys()).expect("read"), start);
    assert_eq!(
        std::fs::read(root.join("roaming\\yasb\\config.yaml")).expect("read"),
        b"old config"
    );
    let left: Vec<_> = std::fs::read_dir(root.join("roaming\\yasb"))
        .expect("list")
        .map(|e| e.expect("entry").file_name())
        .collect();
    assert_eq!(left, ["config.yaml"], "no themes folder, no temp files");
}
