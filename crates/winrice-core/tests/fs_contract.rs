//! One contract for every `Fs`: the same checks run against the fake system
//! and, on Windows, the real file system (review finding 6).
//!
//! Crash and fault tests run on the fake only, so they are worth exactly as
//! much as the fake's resemblance to Windows. Every behaviour the engine
//! relies on is written down here once; when Windows surprises us, the
//! surprise becomes a check here and the fake is fixed to pass it.

use std::path::{Path, PathBuf};
use winrice_core::sys::fake::FakeSystem;
use winrice_core::sys::{Fs, Node, SysError};

/// What a contract check needs beyond the `Fs` trait: set-up that the
/// engine itself never does.
trait Backend {
    fn fs(&self) -> &dyn Fs;
    /// An empty directory the check may use.
    fn root(&self) -> PathBuf;
    /// Makes `link` a junction to the existing directory `target`.
    fn make_link(&self, link: &Path, target: &Path);
    fn set_read_only(&self, path: &Path, read_only: bool);
}

struct Fake {
    sys: FakeSystem,
}

impl Fake {
    fn new() -> Self {
        let sys = FakeSystem::new();
        sys.add_dir_all(r"C:\contract");
        Self { sys }
    }
}

impl Backend for Fake {
    fn fs(&self) -> &dyn Fs {
        &self.sys
    }
    fn root(&self) -> PathBuf {
        PathBuf::from(r"C:\contract")
    }
    fn make_link(&self, link: &Path, _target: &Path) {
        self.sys.put_link(link);
    }
    fn set_read_only(&self, path: &Path, read_only: bool) {
        self.sys.set_read_only(path, read_only);
    }
}

#[cfg(windows)]
struct Real {
    dir: tempfile::TempDir,
}

#[cfg(windows)]
impl Real {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().expect("temp dir"),
        }
    }
}

#[cfg(windows)]
impl Backend for Real {
    fn fs(&self) -> &dyn Fs {
        &winrice_core::sys::win32::WinFs
    }
    fn root(&self) -> PathBuf {
        self.dir.path().to_path_buf()
    }
    fn make_link(&self, link: &Path, target: &Path) {
        let ok = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .expect("cmd runs")
            .status
            .success();
        assert!(ok, "mklink /J failed");
    }
    fn set_read_only(&self, path: &Path, read_only: bool) {
        let mut perms = std::fs::metadata(path).expect("meta").permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(read_only);
        std::fs::set_permissions(path, perms).expect("set attribute");
    }
}

#[cfg(windows)]
impl Drop for Real {
    fn drop(&mut self) {
        // Junctions are removed as directories, never by following them.
        for entry in std::fs::read_dir(self.dir.path())
            .into_iter()
            .flatten()
            .flatten()
        {
            if entry.file_type().is_ok_and(|t| t.is_symlink()) {
                let _ = std::fs::remove_dir(entry.path());
            }
        }
    }
}

// ---- the contract ----

fn write_new_and_replace(b: &dyn Backend) {
    let (fs, root) = (b.fs(), b.root());
    let (target, tmp, backup) = (root.join("t"), root.join("t.tmp"), root.join("t.old"));

    fs.write_new(&tmp, b"one").expect("write");
    assert_eq!(fs.write_new(&tmp, b"x"), Err(SysError::AlreadyExists));
    assert_eq!(fs.node(&tmp), Ok(Node::File { size: 3 }));
    assert_eq!(
        fs.write_new(&root.join(r"missing\f"), b""),
        Err(SysError::NotFound),
        "parent must exist"
    );

    fs.replace(&tmp, &target, &backup).expect("onto absent");
    assert_eq!(fs.node(&tmp), Ok(Node::Absent));
    assert_eq!(
        fs.node(&backup),
        Ok(Node::Absent),
        "no backup for a new file"
    );
    assert_eq!(fs.read(&target), Ok(b"one".to_vec()));

    fs.write_new(&tmp, b"two").expect("write");
    fs.replace(&tmp, &target, &backup).expect("onto existing");
    assert_eq!(fs.read(&target), Ok(b"two".to_vec()));
    assert_eq!(fs.read(&backup), Ok(b"one".to_vec()));

    fs.write_new(&tmp, b"three").expect("write");
    assert_eq!(
        fs.replace(&tmp, &target, &backup),
        Err(SysError::AlreadyExists),
        "a taken backup name is refused"
    );
    assert_eq!(fs.read(&target), Ok(b"two".to_vec()), "nothing changed");
    assert_eq!(fs.read(&tmp), Ok(b"three".to_vec()));

    assert_eq!(
        fs.replace(&root.join("nope"), &target, &root.join("x.old")),
        Err(SysError::NotFound)
    );
}

fn replace_refuses_folders_and_links(b: &dyn Backend) {
    let (fs, root) = (b.fs(), b.root());
    let (dir, link, tmp) = (root.join("d"), root.join("l"), root.join("t.tmp"));
    fs.create_dir(&dir).expect("dir");
    b.make_link(&link, &dir);
    fs.write_new(&tmp, b"x").expect("write");
    assert_eq!(
        fs.replace(&tmp, &dir, &root.join("d.old")),
        Err(SysError::AccessDenied)
    );
    assert_eq!(
        fs.replace(&tmp, &link, &root.join("l.old")),
        Err(SysError::LinkRefused)
    );
    assert_eq!(fs.node(&link), Ok(Node::Link));
    assert_eq!(fs.read(&link), Err(SysError::LinkRefused));
    assert_eq!(fs.read(&dir), Err(SysError::AccessDenied));
    assert_eq!(fs.read(&tmp), Ok(b"x".to_vec()), "temp file untouched");
}

fn read_only_files_are_kept(b: &dyn Backend) {
    let (fs, root) = (b.fs(), b.root());
    let (target, tmp) = (root.join("ro"), root.join("ro.tmp"));
    fs.write_new(&target, b"mine").expect("write");
    b.set_read_only(&target, true);
    fs.write_new(&tmp, b"theirs").expect("write");
    let replaced = fs.replace(&tmp, &target, &root.join("ro.old"));
    let removed = fs.remove_file(&target);
    let content = fs.read(&target);
    b.set_read_only(&target, false);
    assert_eq!(replaced, Err(SysError::AccessDenied));
    assert_eq!(removed, Err(SysError::AccessDenied));
    assert_eq!(content, Ok(b"mine".to_vec()));
    assert_eq!(fs.node(&root.join("ro.old")), Ok(Node::Absent));
}

/// A folder can be flushed; a missing one is not found (review finding 11).
fn flush_dir_works_on_folders(b: &dyn Backend) {
    let (fs, root) = (b.fs(), b.root());
    fs.write_new(&root.join("a"), b"x").expect("write");
    assert_eq!(fs.flush_dir(&root), Ok(()));
    assert_eq!(fs.flush_dir(&root.join("gone")), Err(SysError::NotFound));
}

fn hold_is_exclusive(b: &dyn Backend) {
    let (fs, root) = (b.fs(), b.root());
    let lock = root.join("lock");
    let held = fs.hold(&lock).expect("hold creates the file");
    assert_eq!(
        fs.node(&lock),
        Ok(Node::File { size: 0 }),
        "attributes still readable"
    );
    assert_eq!(fs.read(&lock), Err(SysError::SharingViolation));
    assert_eq!(fs.hold(&lock).map(|_| ()), Err(SysError::SharingViolation));
    assert_eq!(fs.remove_file(&lock), Err(SysError::SharingViolation));
    drop(held);
    assert_eq!(fs.read(&lock), Ok(Vec::new()), "free again, file kept");
    let again = fs.hold(&lock).expect("an existing file can be held");
    drop(again);

    let (dir, link) = (root.join("d"), root.join("l"));
    fs.create_dir(&dir).expect("dir");
    b.make_link(&link, &dir);
    assert_eq!(fs.hold(&link).map(|_| ()), Err(SysError::LinkRefused));
    assert_eq!(fs.hold(&dir).map(|_| ()), Err(SysError::AccessDenied));
    assert_eq!(
        fs.hold(&root.join("missing").join("lock")).map(|_| ()),
        Err(SysError::NotFound)
    );
}

fn remove_file_cases(b: &dyn Backend) {
    let (fs, root) = (b.fs(), b.root());
    let f = root.join("f");
    assert_eq!(fs.remove_file(&f), Err(SysError::NotFound));
    fs.write_new(&f, b"").expect("write");
    fs.remove_file(&f).expect("remove");
    assert_eq!(fs.node(&f), Ok(Node::Absent));
    let d = root.join("d");
    fs.create_dir(&d).expect("dir");
    assert_eq!(fs.remove_file(&d), Err(SysError::AccessDenied));
}

fn directories(b: &dyn Backend) {
    let (fs, root) = (b.fs(), b.root());
    let d = root.join("d");
    fs.create_dir(&d).expect("create");
    assert_eq!(fs.create_dir(&d), Err(SysError::AlreadyExists));
    assert_eq!(fs.create_dir(&root.join(r"x\y")), Err(SysError::NotFound));
    assert_eq!(fs.node(&d), Ok(Node::Dir));
    fs.write_new(&d.join("Config.YAML"), b"").expect("write");
    assert_eq!(fs.remove_dir(&d), Err(SysError::NotEmpty));
    assert_eq!(fs.list_dir(&d), Ok(vec!["Config.YAML".to_owned()]));
    fs.remove_file(&d.join("Config.YAML")).expect("remove");
    fs.remove_dir(&d).expect("remove dir");
    assert_eq!(fs.remove_dir(&d), Err(SysError::NotFound));
}

fn names_ignore_case_like_windows(b: &dyn Backend) {
    let (fs, root) = (b.fs(), b.root());
    fs.write_new(&root.join("Straße.txt"), b"1").expect("write");
    assert_eq!(fs.node(&root.join("STRASSE.TXT")), Ok(Node::Absent));
    assert_eq!(
        fs.node(&root.join("STRAßE.TXT")),
        Ok(Node::File { size: 1 })
    );
    fs.write_new(&root.join("ı"), b"").expect("write");
    assert_eq!(
        fs.write_new(&root.join("I"), b""),
        Ok(()),
        "dotless i and I are different names"
    );
    assert_eq!(
        fs.write_new(&root.join("i"), b""),
        Err(SysError::AlreadyExists),
        "i and I are the same name"
    );
}

fn long_paths(b: &dyn Backend) {
    let (fs, root) = (b.fs(), b.root());
    let mut deep = root.clone();
    for i in 0..6 {
        deep.push(format!("{i}-{}", "d".repeat(50)));
        fs.create_dir(&deep).expect("create deep dir");
    }
    let (target, tmp, backup) = (deep.join("f"), deep.join("f.tmp"), deep.join("f.old"));
    fs.write_new(&tmp, b"1").expect("write");
    fs.replace(&tmp, &target, &backup).expect("move");
    fs.write_new(&tmp, b"2").expect("write");
    fs.replace(&tmp, &target, &backup).expect("replace");
    fs.remove_file(&backup).expect("remove backup");
    fs.remove_file(&target).expect("remove");
    fs.remove_dir(&deep).expect("remove dir");
}

macro_rules! contract {
    ($($check:ident),* $(,)?) => {
        mod fake {
            $(
                #[test]
                fn $check() {
                    super::$check(&super::Fake::new());
                }
            )*
        }
        #[cfg(windows)]
        mod real {
            $(
                #[test]
                fn $check() {
                    super::$check(&super::Real::new());
                }
            )*
        }
    };
}

contract!(
    flush_dir_works_on_folders,
    write_new_and_replace,
    replace_refuses_folders_and_links,
    read_only_files_are_kept,
    remove_file_cases,
    hold_is_exclusive,
    directories,
    names_ignore_case_like_windows,
    long_paths,
);
