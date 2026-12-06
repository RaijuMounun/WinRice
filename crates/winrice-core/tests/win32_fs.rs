//! ADR 0009 level 5: the real file system, in a temp directory only.
#![cfg(windows)]

use std::fs::OpenOptions;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};
use winrice_core::sys::retry::{RetryPolicy, with_retry};
use winrice_core::sys::win32::WinFs;
use winrice_core::sys::{Fs, Node, SysError, SystemClock};

fn temp() -> tempfile::TempDir {
    tempfile::tempdir().expect("temp dir")
}

#[test]
fn node_kinds() {
    let dir = temp();
    let f = dir.path().join("f.txt");
    std::fs::write(&f, b"hello").expect("write");
    assert_eq!(WinFs.node(dir.path()), Ok(Node::Dir));
    assert_eq!(WinFs.node(&f), Ok(Node::File { size: 5 }));
    assert_eq!(WinFs.node(&dir.path().join("none")), Ok(Node::Absent));
    assert_eq!(
        WinFs.node(&dir.path().join(r"none\deeper")),
        Ok(Node::Absent)
    );
}

#[test]
fn write_new_then_replace_existing_and_absent() {
    let dir = temp();
    let target = dir.path().join("config.yaml");
    let tmp = dir.path().join(".config.yaml.wr-1-0.tmp");

    WinFs.write_new(&tmp, b"first").expect("write temp");
    assert_eq!(
        WinFs.write_new(&tmp, b"again"),
        Err(SysError::AlreadyExists)
    );
    WinFs
        .replace(&tmp, &target, &target.with_extension("old"))
        .expect("replace onto absent");
    assert_eq!(WinFs.read(&target), Ok(b"first".to_vec()));
    assert_eq!(WinFs.node(&tmp), Ok(Node::Absent));

    WinFs.write_new(&tmp, b"second").expect("write temp");
    let backup = target.with_extension("old");
    WinFs
        .replace(&tmp, &target, &backup)
        .expect("replace existing");
    assert_eq!(WinFs.read(&target), Ok(b"second".to_vec()));
    assert_eq!(
        WinFs.read(&backup),
        Ok(b"first".to_vec()),
        "old content kept"
    );

    // A backup name that is taken is refused before anything changes.
    WinFs.write_new(&tmp, b"third").expect("write temp");
    assert_eq!(
        WinFs.replace(&tmp, &target, &backup),
        Err(SysError::AlreadyExists)
    );
    assert_eq!(WinFs.read(&target), Ok(b"second".to_vec()));
    assert_eq!(WinFs.read(&tmp), Ok(b"third".to_vec()));
}

/// Paths over 260 characters work for every call, not only the ones the
/// standard library makes (it adds the verbatim prefix itself; we must too).
#[test]
fn long_paths_work_for_every_call() {
    let dir = temp();
    let mut deep = dir.path().to_path_buf();
    for i in 0..6 {
        deep.push(format!("{i}-{}", "d".repeat(50)));
        WinFs.create_dir(&deep).expect("create deep dir");
    }
    assert!(deep.as_os_str().len() > 300);
    let target = deep.join("config.yaml");
    let tmp = deep.join("config.yaml.tmp");
    let backup = deep.join("config.yaml.old");

    WinFs.write_new(&tmp, b"one").expect("write");
    WinFs
        .replace(&tmp, &target, &backup)
        .expect("move into place");
    WinFs.write_new(&tmp, b"two").expect("write");
    WinFs.replace(&tmp, &target, &backup).expect("replace");
    assert_eq!(WinFs.read(&target), Ok(b"two".to_vec()));
    WinFs.remove_file(&backup).expect("remove backup");
    WinFs.remove_file(&target).expect("remove");
    assert_eq!(WinFs.node(&target), Ok(Node::Absent));
    WinFs.remove_dir(&deep).expect("remove deep dir");
}

#[test]
fn dirs_and_listing() {
    let dir = temp();
    let d = dir.path().join("d");
    WinFs.create_dir(&d).expect("create");
    assert_eq!(WinFs.create_dir(&d), Err(SysError::AlreadyExists));
    assert_eq!(
        WinFs.create_dir(&dir.path().join(r"x\y")),
        Err(SysError::NotFound),
        "parent must exist"
    );
    WinFs.write_new(&d.join("Ä.txt"), b"").expect("write");
    assert_eq!(WinFs.list_dir(&d), Ok(vec!["Ä.txt".to_owned()]));
    assert_eq!(WinFs.remove_dir(&d), Err(SysError::NotEmpty));
    WinFs.remove_file(&d.join("Ä.txt")).expect("remove");
    WinFs.remove_dir(&d).expect("remove dir");
    assert_eq!(WinFs.remove_file(&d.join("Ä.txt")), Err(SysError::NotFound));
}

fn mklink_junction(link: &Path, target: &Path) -> bool {
    // Junctions need no admin rights or developer mode, unlike symbolic links.
    Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .is_ok_and(|o| o.status.success())
}

#[test]
fn junctions_are_links_and_never_read_through() {
    let dir = temp();
    let real = dir.path().join("real");
    std::fs::create_dir(&real).expect("dir");
    std::fs::write(real.join("f"), b"secret").expect("write");
    let link = dir.path().join("link");
    assert!(mklink_junction(&link, &real), "mklink /J failed");

    assert_eq!(WinFs.node(&link), Ok(Node::Link));
    assert_eq!(WinFs.read(&link), Err(SysError::LinkRefused));
    // Removing the junction itself must not touch its target.
    std::fs::remove_dir(&link).expect("remove junction");
    assert_eq!(WinFs.read(&real.join("f")), Ok(b"secret".to_vec()));
}

/// Opens `path` the way an aggressive scanner might: no sharing at all.
fn hold_exclusively(path: &Path) -> std::fs::File {
    OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path)
        .expect("open exclusively")
}

#[test]
fn replace_over_a_held_file_is_a_sharing_violation() {
    let dir = temp();
    let target = dir.path().join("t");
    let tmp = dir.path().join("t.tmp");
    std::fs::write(&target, b"old").expect("write");
    WinFs.write_new(&tmp, b"new").expect("write temp");

    let held = hold_exclusively(&target);
    let err = WinFs
        .replace(&tmp, &target, &target.with_extension("old"))
        .expect_err("target is held");
    drop(held);
    assert_eq!(err, SysError::SharingViolation, "got {err:?}");
    assert_eq!(WinFs.read(&target), Ok(b"old".to_vec()), "nothing changed");
    assert_eq!(WinFs.node(&target.with_extension("old")), Ok(Node::Absent));
}

#[test]
fn retry_waits_out_a_short_hold() {
    let dir = temp();
    let target = dir.path().join("t");
    let tmp = dir.path().join("t.tmp");
    std::fs::write(&target, b"old").expect("write");
    WinFs.write_new(&tmp, b"new").expect("write temp");

    let held = hold_exclusively(&target);
    let releaser = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        drop(held);
    });
    let start = Instant::now();
    with_retry(&SystemClock, &RetryPolicy::default(), || {
        WinFs.replace(&tmp, &target, &target.with_extension("old"))
    })
    .expect("succeeds once released");
    releaser.join().expect("thread");
    assert!(start.elapsed() >= Duration::from_millis(250));
    assert_eq!(WinFs.read(&target), Ok(b"new".to_vec()));
}

#[test]
fn retry_gives_up_on_a_lasting_hold() {
    let dir = temp();
    let target = dir.path().join("t");
    let tmp = dir.path().join("t.tmp");
    std::fs::write(&target, b"old").expect("write");
    WinFs.write_new(&tmp, b"new").expect("write temp");

    let _held = hold_exclusively(&target);
    let policy = RetryPolicy {
        budget: Duration::from_millis(300),
        ..RetryPolicy::default()
    };
    let r = with_retry(&SystemClock, &policy, || {
        WinFs.replace(&tmp, &target, &target.with_extension("old"))
    });
    assert_eq!(r, Err(SysError::SharingViolation));
}

#[test]
fn read_only_target_stays_access_denied() {
    let dir = temp();
    let target = dir.path().join("t");
    let tmp = dir.path().join("t.tmp");
    std::fs::write(&target, b"old").expect("write");
    let mut perms = std::fs::metadata(&target).expect("meta").permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&target, perms.clone()).expect("set read-only");
    WinFs.write_new(&tmp, b"new").expect("write temp");

    let r = WinFs.replace(&tmp, &target, &target.with_extension("old"));
    let removed = WinFs.remove_file(&target);
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(false);
    std::fs::set_permissions(&target, perms).expect("clear read-only");
    assert_eq!(r, Err(SysError::AccessDenied), "not retried as a lock");
    assert_eq!(removed, Err(SysError::AccessDenied));
}

#[test]
fn remove_of_a_held_file_is_a_sharing_violation() {
    let dir = temp();
    let f = dir.path().join("f");
    std::fs::write(&f, b"x").expect("write");
    let held = hold_exclusively(&f);
    let r = WinFs.remove_file(&f);
    drop(held);
    assert_eq!(r, Err(SysError::SharingViolation));
}

fn icacls(path: &Path, args: &[&str]) -> String {
    let out = Command::new("icacls")
        .arg(path)
        .args(args)
        .output()
        .expect("icacls runs");
    assert!(out.status.success(), "icacls {args:?} failed");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn replace_keeps_explicit_acl_entries() {
    let dir = temp();
    let target = dir.path().join("t");
    let tmp = dir.path().join("t.tmp");
    std::fs::write(&target, b"old").expect("write");
    // An explicit (not inherited) entry, by SID so the test works in any language:
    // S-1-5-32-546 is the built-in Guests group.
    icacls(&target, &["/grant", "*S-1-5-32-546:(R)"]);
    let before = icacls(&target, &[]);
    assert!(before.contains("(R)"), "entry was added: {before}");

    WinFs.write_new(&tmp, b"new").expect("write temp");
    WinFs
        .replace(&tmp, &target, &target.with_extension("old"))
        .expect("replace");
    assert_eq!(WinFs.read(&target), Ok(b"new".to_vec()));
    assert_eq!(icacls(&target, &[]), before, "same ACL after replace");
}

#[test]
fn replace_keeps_the_hidden_attribute() {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    let dir = temp();
    let target = dir.path().join("t");
    let tmp = dir.path().join("t.tmp");
    std::fs::write(&target, b"old").expect("write");
    let ok = Command::new("attrib")
        .arg("+h")
        .arg(&target)
        .status()
        .expect("attrib runs");
    assert!(ok.success());

    WinFs.write_new(&tmp, b"new").expect("write temp");
    WinFs
        .replace(&tmp, &target, &target.with_extension("old"))
        .expect("replace");
    let attrs = std::fs::metadata(&target).expect("meta").file_attributes();
    assert_ne!(attrs & HIDDEN, 0, "still hidden");
}

/// A junction in a folder on the way to a managed file is refused on the
/// real file system too (review finding 5).
#[test]
fn resolve_refuses_a_junction_on_the_way() {
    use winrice_core::engine::resource::{ResourceKey, Roots};
    let dir = temp();
    let roaming = dir.path().join("Roaming");
    let elsewhere = dir.path().join("dotfiles");
    std::fs::create_dir(&roaming).expect("dir");
    std::fs::create_dir(&elsewhere).expect("dir");
    assert!(
        mklink_junction(&roaming.join("yasb"), &elsewhere),
        "mklink /J failed"
    );

    let roots = Roots {
        profile: dir.path().to_path_buf(),
        roaming_app_data: roaming,
        local_app_data: dir.path().to_path_buf(),
        state: dir.path().to_path_buf(),
    };
    let k = ResourceKey::parse(r"file:{RoamingAppData}\yasb\config.yaml").expect("key");
    assert_eq!(
        roots.resolve(&WinFs, k.path().expect("path")),
        Err(SysError::LinkRefused)
    );
    std::fs::remove_dir(dir.path().join(r"Roaming\yasb")).expect("remove junction");
}

/// The fake and resource keys fold names with `sys::fold_case`. Check it
/// agrees with NTFS on the cases that differ from Rust's `to_uppercase`
/// (review finding 8).
#[test]
fn fold_case_agrees_with_ntfs() {
    use winrice_core::sys::fold_case;
    let dir = temp();
    for (a, b) in [
        ("straße", "STRASSE"),
        ("ä", "Ä"),
        ("ı", "I"),
        ("i", "I"),
        ("ﬁ", "FI"),
        ("ς", "Σ"),
        ("\u{10D0}", "\u{1C90}"),
        ("µ", "Μ"),
        ("Config.yaml", "CONFIG.YAML"),
    ] {
        let pa = dir.path().join(a);
        std::fs::write(&pa, b"x").expect("write");
        let same_on_disk = WinFs.node(&dir.path().join(b)) != Ok(Node::Absent);
        std::fs::remove_file(&pa).expect("clean");
        assert_eq!(
            fold_case(a) == fold_case(b),
            same_on_disk,
            "{a} vs {b}: NTFS says same={same_on_disk}"
        );
    }
}
