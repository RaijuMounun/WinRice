//! In-memory system for tests (ADR 0009 levels 1–3).
//!
//! One [`FakeSystem`] implements [`Fs`], [`Registry`] and [`Clock`]. Every
//! `Fs` and `Registry` call is counted, so a test can:
//! - crash at call k, before or after its effect ([`FakeSystem::crash_at`]),
//!   then [`FakeSystem::restart`] and run recovery against what is left;
//! - inject an error for one path or key, a number of times or for good
//!   ([`FakeSystem::inject`]);
//! - compare the whole state with [`FakeSystem::snapshot`].
//!
//! Paths and names compare case-insensitively, like Windows. Clock calls are
//! not counted: sleeping only advances the fake time.

use super::{Clock, Fs, Held, HkcuKey, KeyNames, Node, RegValue, Registry, SysError, SysResult};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

/// Whether a crash at call k happens before or after the call's effect.
/// "After" models a call that reached the disk while the process died before
/// it could record that (for example renamed but not marked done).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrashPoint {
    BeforeEffect,
    AfterEffect,
}

/// Which calls an injected fault applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaultOn {
    /// Every call on the target.
    Any,
    /// Only calls that change something.
    Write,
}

#[derive(Debug, Clone)]
struct Fault {
    target: String,
    on: FaultOn,
    error: SysError,
    /// `None`: for good.
    remaining: Option<u32>,
    /// Matching calls that pass before the fault starts.
    skip: u32,
}

/// A file system entry in the fake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FakeNode {
    File(Vec<u8>),
    Dir,
    Link,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct FakeKey {
    /// Folded value name → (name as written, value).
    values: BTreeMap<String, (String, RegValue)>,
}

/// The whole persistent state, for equality checks in crash tests.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
    /// Folded path → entry.
    pub files: BTreeMap<String, FakeNode>,
    /// Folded key path → values (folded name → value).
    pub keys: BTreeMap<String, BTreeMap<String, RegValue>>,
}

#[derive(Debug)]
struct State {
    /// Folded path → (path as written, entry).
    files: BTreeMap<String, (String, FakeNode)>,
    /// Folded key path → (path as written, key).
    keys: BTreeMap<String, (String, FakeKey)>,
    calls: u64,
    log: Vec<String>,
    crash: Option<(u64, CrashPoint)>,
    crashed: bool,
    faults: Vec<Fault>,
    now: SystemTime,
    slept: Duration,
    /// Set while a call runs whose injected fault is
    /// [`SysError::ReplaceIncomplete`]: `replace` then does half its work.
    incomplete: bool,
    /// Folded paths of files with the read-only attribute.
    read_only: BTreeSet<String>,
    /// Folded paths held by [`Fs::hold`] → the hold's id.
    held: BTreeMap<String, u64>,
    next_hold: u64,
}

/// See the module documentation.
#[derive(Debug)]
pub struct FakeSystem {
    state: Mutex<State>,
}

impl Default for FakeSystem {
    fn default() -> Self {
        Self::new()
    }
}

fn fold(s: &str) -> String {
    super::fold_case(s)
}

fn fold_path(path: &Path) -> String {
    let s = path.to_string_lossy().replace('/', "\\");
    fold(s.trim_end_matches('\\'))
}

fn parent_of(folded: &str) -> Option<&str> {
    folded.rsplit_once('\\').map(|(p, _)| p)
}

fn key_target(key: &HkcuKey) -> String {
    fold(&key.to_string())
}

fn value_target(key: &HkcuKey, name: &str) -> String {
    format!("{}|{}", key_target(key), fold(name))
}

impl FakeSystem {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(State {
                files: BTreeMap::new(),
                keys: BTreeMap::new(),
                calls: 0,
                log: Vec::new(),
                crash: None,
                crashed: false,
                faults: Vec::new(),
                now: SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000),
                slept: Duration::ZERO,
                incomplete: false,
                read_only: BTreeSet::new(),
                held: BTreeMap::new(),
                next_hold: 0,
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // A panicking test must not hide its own failure behind a poison error.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    // ---- set-up helpers (not counted, never fail) ----

    /// Creates a directory and all its parents.
    pub fn add_dir_all(&self, path: impl AsRef<Path>) {
        let written = path.as_ref().to_string_lossy().replace('/', "\\");
        let written = written.trim_end_matches('\\');
        let mut s = self.lock();
        let mut acc = String::new();
        for part in written.split('\\') {
            if !acc.is_empty() {
                acc.push('\\');
            }
            acc.push_str(part);
            s.files
                .entry(fold(&acc))
                .or_insert_with(|| (acc.clone(), FakeNode::Dir));
        }
    }

    /// Puts a file (its parent must have been added).
    pub fn put_file(&self, path: impl AsRef<Path>, data: &[u8]) {
        self.put(path.as_ref(), FakeNode::File(data.to_vec()));
    }

    /// Sets or clears the read-only attribute of a file. Like Windows, a
    /// read-only file can't be replaced or deleted (AccessDenied).
    pub fn set_read_only(&self, path: impl AsRef<Path>, read_only: bool) {
        let p = fold_path(path.as_ref());
        let mut s = self.lock();
        if read_only {
            s.read_only.insert(p);
        } else {
            s.read_only.remove(&p);
        }
    }

    /// Puts a symbolic link or junction.
    pub fn put_link(&self, path: impl AsRef<Path>) {
        self.put(path.as_ref(), FakeNode::Link);
    }

    fn put(&self, path: &Path, node: FakeNode) {
        let written = path.to_string_lossy().replace('/', "\\");
        self.lock().files.insert(fold_path(path), (written, node));
    }

    /// Creates a key and all its parents.
    pub fn add_key_all(&self, key: &HkcuKey) {
        let mut s = self.lock();
        let mut acc = String::new();
        for part in key.as_str().split('\\') {
            if !acc.is_empty() {
                acc.push('\\');
            }
            acc.push_str(part);
            s.keys
                .entry(fold(&acc))
                .or_insert_with(|| (acc.clone(), FakeKey::default()));
        }
    }

    // ---- inspection (not counted) ----

    /// The content of a file, if there is one.
    pub fn file(&self, path: impl AsRef<Path>) -> Option<Vec<u8>> {
        match self.lock().files.get(&fold_path(path.as_ref())) {
            Some((_, FakeNode::File(d))) => Some(d.clone()),
            _ => None,
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        let s = self.lock();
        Snapshot {
            files: s
                .files
                .iter()
                .map(|(k, (_, n))| (k.clone(), n.clone()))
                .collect(),
            keys: s
                .keys
                .iter()
                .map(|(k, (_, key))| {
                    let vals = key
                        .values
                        .iter()
                        .map(|(n, (_, v))| (n.clone(), v.clone()))
                        .collect();
                    (k.clone(), vals)
                })
                .collect(),
        }
    }

    /// Number of `Fs` and `Registry` calls so far.
    pub fn calls(&self) -> u64 {
        self.lock().calls
    }

    /// One line per call: `<n> <operation> <target>`.
    pub fn log(&self) -> Vec<String> {
        self.lock().log.clone()
    }

    /// Total fake time slept.
    pub fn slept(&self) -> Duration {
        self.lock().slept
    }

    // ---- fault injection ----

    /// Crash at call number `call` (1-based, counted from now on). After the
    /// crash every call fails with [`SysError::Crashed`] until [`Self::restart`].
    pub fn crash_at(&self, call: u64, point: CrashPoint) {
        let mut s = self.lock();
        let at = s.calls + call;
        s.crash = Some((at, point));
    }

    /// Fail calls on `target` (a path, `HKCU\<key>`, or `HKCU\<key>|<value>`)
    /// with `error`, `times` times or for good (`None`).
    pub fn inject(&self, target: &str, on: FaultOn, error: SysError, times: Option<u32>) {
        let target = fold(target.replace('/', "\\").trim_end_matches('\\'));
        self.lock().faults.push(Fault {
            target,
            on,
            error,
            remaining: times,
            skip: 0,
        });
    }

    /// Like [`Self::inject`], but the first `skip` matching calls succeed:
    /// for example a file that can be written once and then not deleted.
    pub fn inject_after(
        &self,
        target: &str,
        on: FaultOn,
        error: SysError,
        skip: u32,
        times: Option<u32>,
    ) {
        let target = fold(target.replace('/', "\\").trim_end_matches('\\'));
        self.lock().faults.push(Fault {
            target,
            on,
            error,
            remaining: times,
            skip,
        });
    }

    /// Removes all injected faults.
    pub fn clear_faults(&self) {
        self.lock().faults.clear();
    }

    /// The process starts again: the crash is over, the disk is as it was left.
    /// Injected faults stay (a locked file is still locked after a restart).
    pub fn restart(&self) {
        let mut s = self.lock();
        s.crashed = false;
        s.crash = None;
        // The process that held files is gone, and Windows let go of them.
        s.held.clear();
    }

    pub fn has_crashed(&self) -> bool {
        self.lock().crashed
    }

    /// Runs one counted call: crash and fault checks, then the effect.
    fn call<T>(
        &self,
        op: &'static str,
        target: &str,
        write: bool,
        effect: impl FnOnce(&mut State) -> SysResult<T>,
    ) -> SysResult<T> {
        let mut s = self.lock();
        if s.crashed {
            return Err(SysError::Crashed);
        }
        s.calls += 1;
        let n = s.calls;
        s.log.push(format!("{n} {op} {target}"));
        if s.crash == Some((n, CrashPoint::BeforeEffect)) {
            s.crashed = true;
            return Err(SysError::Crashed);
        }
        // A held file can't be opened for anything but its attributes.
        if op != "node" && s.held.contains_key(target) {
            return Err(SysError::SharingViolation);
        }
        let fault = s.faults.iter_mut().find(|f| {
            f.target == target
                && (f.on == FaultOn::Any || write)
                && f.remaining.is_none_or(|r| r > 0)
                // `node` only opens for attributes, which another program's
                // open handle never blocks (see the `win32_fs` tests).
                && !(op == "node" && f.error == SysError::SharingViolation)
        });
        let fault = match fault {
            Some(f) if f.skip > 0 => {
                f.skip -= 1;
                None
            }
            other => other,
        };
        if let Some(f) = fault {
            if let Some(r) = f.remaining.as_mut() {
                *r -= 1;
            }
            // A half-done replace has an effect; every other fault has none.
            if f.error != SysError::ReplaceIncomplete || op != "replace" {
                return Err(f.error.clone());
            }
            s.incomplete = true;
        }
        let result = effect(&mut s);
        s.incomplete = false;
        if s.crash == Some((n, CrashPoint::AfterEffect)) {
            s.crashed = true;
            return Err(SysError::Crashed);
        }
        result
    }
}

impl State {
    fn node(&self, folded: &str) -> Option<&FakeNode> {
        self.files.get(folded).map(|(_, n)| n)
    }

    fn require_parent_dir(&self, folded: &str) -> SysResult<()> {
        match parent_of(folded).and_then(|p| self.node(p)) {
            Some(FakeNode::Dir) => Ok(()),
            _ => Err(SysError::NotFound),
        }
    }

    fn has_children(&self, folded: &str) -> bool {
        let prefix = format!("{folded}\\");
        self.files
            .range(prefix.clone()..)
            .next()
            .is_some_and(|(k, _)| k.starts_with(&prefix))
    }

    fn key_has_children(&self, folded: &str) -> bool {
        let prefix = format!("{folded}\\");
        self.keys
            .range(prefix.clone()..)
            .next()
            .is_some_and(|(k, _)| k.starts_with(&prefix))
    }
}

impl Fs for FakeSystem {
    fn node(&self, path: &Path) -> SysResult<Node> {
        let p = fold_path(path);
        self.call("node", &p, false, |s| {
            Ok(match s.node(&p) {
                None => Node::Absent,
                Some(FakeNode::File(d)) => Node::File {
                    size: d.len() as u64,
                },
                Some(FakeNode::Dir) => Node::Dir,
                Some(FakeNode::Link) => Node::Link,
            })
        })
    }

    fn read(&self, path: &Path) -> SysResult<Vec<u8>> {
        let p = fold_path(path);
        self.call("read", &p, false, |s| match s.node(&p) {
            None => Err(SysError::NotFound),
            Some(FakeNode::File(d)) => Ok(d.clone()),
            Some(FakeNode::Dir) => Err(SysError::AccessDenied),
            Some(FakeNode::Link) => Err(SysError::LinkRefused),
        })
    }

    fn write_new(&self, path: &Path, data: &[u8]) -> SysResult<()> {
        let p = fold_path(path);
        let written = path.to_string_lossy().replace('/', "\\");
        self.call("write_new", &p, true, |s| {
            s.require_parent_dir(&p)?;
            if s.node(&p).is_some() {
                return Err(SysError::AlreadyExists);
            }
            s.files
                .insert(p.clone(), (written, FakeNode::File(data.to_vec())));
            Ok(())
        })
    }

    fn replace(&self, from: &Path, to: &Path, backup: &Path) -> SysResult<()> {
        let f = fold_path(from);
        let t = fold_path(to);
        let b = fold_path(backup);
        let written = to.to_string_lossy().replace('/', "\\");
        let written_backup = backup.to_string_lossy().replace('/', "\\");
        // Faults and the log name the target: that is the file other programs hold.
        self.call("replace", &t, true, |s| {
            match s.node(&f) {
                Some(FakeNode::File(_)) => {}
                None => return Err(SysError::NotFound),
                Some(FakeNode::Dir) => return Err(SysError::AccessDenied),
                Some(FakeNode::Link) => return Err(SysError::LinkRefused),
            }
            s.require_parent_dir(&t)?;
            match s.node(&t) {
                None => {
                    let (_, node) = s.files.remove(&f).ok_or(SysError::NotFound)?;
                    s.files.insert(t.clone(), (written, node));
                    return Ok(());
                }
                Some(FakeNode::File(_)) if s.read_only.contains(&t) => {
                    return Err(SysError::AccessDenied);
                }
                Some(FakeNode::File(_)) => {}
                Some(FakeNode::Dir) => return Err(SysError::AccessDenied),
                Some(FakeNode::Link) => return Err(SysError::LinkRefused),
            }
            if s.node(&b).is_some() {
                return Err(SysError::AlreadyExists);
            }
            // The old file keeps its identity under the backup name.
            let (_, old) = s.files.remove(&t).ok_or(SysError::NotFound)?;
            s.files.insert(b.clone(), (written_backup, old));
            if s.incomplete {
                return Err(SysError::ReplaceIncomplete);
            }
            let (_, node) = s.files.remove(&f).ok_or(SysError::NotFound)?;
            s.files.insert(t.clone(), (written, node));
            Ok(())
        })
    }

    fn remove_file(&self, path: &Path) -> SysResult<()> {
        let p = fold_path(path);
        self.call("remove_file", &p, true, |s| match s.node(&p) {
            None => Err(SysError::NotFound),
            Some(FakeNode::File(_)) if s.read_only.contains(&p) => Err(SysError::AccessDenied),
            Some(FakeNode::File(_)) => {
                s.files.remove(&p);
                Ok(())
            }
            Some(FakeNode::Dir) => Err(SysError::AccessDenied),
            Some(FakeNode::Link) => Err(SysError::LinkRefused),
        })
    }

    fn create_dir(&self, path: &Path) -> SysResult<()> {
        let p = fold_path(path);
        let written = path.to_string_lossy().replace('/', "\\");
        self.call("create_dir", &p, true, |s| {
            s.require_parent_dir(&p)?;
            if s.node(&p).is_some() {
                return Err(SysError::AlreadyExists);
            }
            s.files.insert(p.clone(), (written, FakeNode::Dir));
            Ok(())
        })
    }

    fn remove_dir(&self, path: &Path) -> SysResult<()> {
        let p = fold_path(path);
        self.call("remove_dir", &p, true, |s| match s.node(&p) {
            None => Err(SysError::NotFound),
            Some(FakeNode::Dir) if s.has_children(&p) => Err(SysError::NotEmpty),
            Some(FakeNode::Dir) => {
                s.files.remove(&p);
                Ok(())
            }
            Some(FakeNode::File(_)) => Err(SysError::AccessDenied),
            Some(FakeNode::Link) => Err(SysError::LinkRefused),
        })
    }

    fn list_dir(&self, path: &Path) -> SysResult<Vec<String>> {
        let p = fold_path(path);
        self.call("list_dir", &p, false, |s| {
            match s.node(&p) {
                Some(FakeNode::Dir) => {}
                None => return Err(SysError::NotFound),
                Some(_) => return Err(SysError::InvalidPath(p.clone())),
            }
            let prefix = format!("{p}\\");
            Ok(s.files
                .range(prefix.clone()..)
                .take_while(|(k, _)| k.starts_with(&prefix))
                .filter(|(k, _)| !k[prefix.len()..].contains('\\'))
                .filter_map(|(_, (written, _))| {
                    written.rsplit_once('\\').map(|(_, name)| name.to_owned())
                })
                .collect())
        })
    }

    fn flush_dir(&self, path: &Path) -> SysResult<()> {
        let p = fold_path(path);
        self.call("flush_dir", &p, false, |s| match s.node(&p) {
            Some(FakeNode::Dir) => Ok(()),
            None => Err(SysError::NotFound),
            Some(_) => Err(SysError::InvalidPath(p.clone())),
        })
    }

    fn hold(&self, path: &Path) -> SysResult<Held<'_>> {
        let p = fold_path(path);
        let written = path.to_string_lossy().replace('/', "\\");
        let id = self.call("hold", &p, true, |s| {
            match s.node(&p) {
                Some(FakeNode::File(_)) => {}
                None => {
                    s.require_parent_dir(&p)?;
                    s.files
                        .insert(p.clone(), (written, FakeNode::File(Vec::new())));
                }
                Some(FakeNode::Dir) => return Err(SysError::AccessDenied),
                Some(FakeNode::Link) => return Err(SysError::LinkRefused),
            }
            s.next_hold += 1;
            let id = s.next_hold;
            s.held.insert(p.clone(), id);
            Ok(id)
        })?;
        Ok(Held::new(FakeHold {
            sys: self,
            path: p,
            id,
        }))
    }
}

/// Lets go of a fake hold when dropped, unless a restart already did.
#[derive(Debug)]
struct FakeHold<'a> {
    sys: &'a FakeSystem,
    path: String,
    id: u64,
}

impl Drop for FakeHold<'_> {
    fn drop(&mut self) {
        let mut s = self.sys.lock();
        if s.held.get(&self.path) == Some(&self.id) {
            s.held.remove(&self.path);
        }
    }
}

impl Registry for FakeSystem {
    fn key_exists(&self, key: &HkcuKey) -> SysResult<bool> {
        let k = fold(key.as_str());
        self.call("key_exists", &key_target(key), false, |s| {
            Ok(s.keys.contains_key(&k))
        })
    }

    fn create_key(&self, key: &HkcuKey) -> SysResult<()> {
        let k = fold(key.as_str());
        let parent = key.parent().map(|p| fold(p.as_str()));
        let written = key.as_str().to_owned();
        self.call("create_key", &key_target(key), true, |s| {
            if let Some(p) = parent
                && !s.keys.contains_key(&p)
            {
                return Err(SysError::NotFound);
            }
            if s.keys.contains_key(&k) {
                return Err(SysError::AlreadyExists);
            }
            s.keys.insert(k.clone(), (written, FakeKey::default()));
            Ok(())
        })
    }

    fn delete_key(&self, key: &HkcuKey) -> SysResult<()> {
        let k = fold(key.as_str());
        self.call("delete_key", &key_target(key), true, |s| {
            let has_values = match s.keys.get(&k) {
                None => return Err(SysError::NotFound),
                Some((_, key)) => !key.values.is_empty(),
            };
            if has_values || s.key_has_children(&k) {
                return Err(SysError::NotEmpty);
            }
            s.keys.remove(&k);
            Ok(())
        })
    }

    fn flush(&self) -> SysResult<()> {
        self.call("flush", "HKCU", false, |_| Ok(()))
    }

    fn list_key(&self, key: &HkcuKey) -> SysResult<KeyNames> {
        let k = fold(key.as_str());
        self.call("list_key", &key_target(key), false, |s| {
            let Some((_, fk)) = s.keys.get(&k) else {
                return Err(SysError::NotFound);
            };
            let values = fk.values.values().map(|(n, _)| n.clone()).collect();
            let prefix = format!("{k}\\");
            let subkeys = s
                .keys
                .range(prefix.clone()..)
                .take_while(|(f, _)| f.starts_with(&prefix))
                .filter(|(f, _)| !f[prefix.len()..].contains('\\'))
                .filter_map(|(_, (written, _))| {
                    written.rsplit_once('\\').map(|(_, n)| n.to_owned())
                })
                .collect();
            Ok(KeyNames { subkeys, values })
        })
    }

    fn get_value(&self, key: &HkcuKey, name: &str) -> SysResult<Option<RegValue>> {
        let k = fold(key.as_str());
        let n = fold(name);
        self.call("get_value", &value_target(key, name), false, |s| {
            match s.keys.get(&k) {
                None => Err(SysError::NotFound),
                Some((_, key)) => Ok(key.values.get(&n).map(|(_, v)| v.clone())),
            }
        })
    }

    fn set_value(&self, key: &HkcuKey, name: &str, value: &RegValue) -> SysResult<()> {
        let k = fold(key.as_str());
        let n = fold(name);
        self.call("set_value", &value_target(key, name), true, |s| {
            match s.keys.get_mut(&k) {
                None => Err(SysError::NotFound),
                Some((_, key)) => {
                    key.values.insert(n, (name.to_owned(), value.clone()));
                    Ok(())
                }
            }
        })
    }

    fn delete_value(&self, key: &HkcuKey, name: &str) -> SysResult<()> {
        let k = fold(key.as_str());
        let n = fold(name);
        self.call(
            "delete_value",
            &value_target(key, name),
            true,
            |s| match s.keys.get_mut(&k) {
                None => Err(SysError::NotFound),
                Some((_, key)) => key.values.remove(&n).map(|_| ()).ok_or(SysError::NotFound),
            },
        )
    }
}

impl Clock for FakeSystem {
    fn now(&self) -> SystemTime {
        self.lock().now
    }

    fn sleep(&self, duration: Duration) {
        let mut s = self.lock();
        s.now += duration;
        s.slept += duration;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::RegKind;
    use std::path::PathBuf;

    fn root() -> (FakeSystem, PathBuf) {
        let sys = FakeSystem::new();
        let root = PathBuf::from(r"C:\T");
        sys.add_dir_all(&root);
        (sys, root)
    }

    #[test]
    fn write_replace_read() {
        let (sys, root) = root();
        let tmp = root.join(".a.tmp");
        let a = root.join("a.txt");
        sys.write_new(&tmp, b"one").expect("write");
        assert_eq!(sys.write_new(&tmp, b"x"), Err(SysError::AlreadyExists));
        sys.replace(&tmp, &a, &root.join("a.old")).expect("replace");
        assert_eq!(sys.node(&tmp), Ok(Node::Absent));
        assert_eq!(sys.read(&a), Ok(b"one".to_vec()));
        assert_eq!(sys.node(&a), Ok(Node::File { size: 3 }));
    }

    #[test]
    fn replace_keeps_the_old_file_at_the_backup_name() {
        let (sys, root) = root();
        let (tmp, a, bak) = (root.join("a.tmp"), root.join("a"), root.join("a.old"));
        sys.put_file(&a, b"old");
        sys.put_file(&tmp, b"new");
        sys.put_file(&bak, b"taken");
        assert_eq!(sys.replace(&tmp, &a, &bak), Err(SysError::AlreadyExists));
        sys.remove_file(&bak).expect("free the name");

        sys.replace(&tmp, &a, &bak).expect("replace");
        assert_eq!(sys.read(&a), Ok(b"new".to_vec()));
        assert_eq!(sys.read(&bak), Ok(b"old".to_vec()));
        assert_eq!(sys.node(&tmp), Ok(Node::Absent));
    }

    /// The documented half-done outcome of ReplaceFileW
    /// (ERROR_UNABLE_TO_MOVE_REPLACEMENT_2 when moving back also fails).
    #[test]
    fn replace_can_stop_halfway() {
        let (sys, root) = root();
        let (tmp, a, bak) = (root.join("a.tmp"), root.join("a"), root.join("a.old"));
        sys.put_file(&a, b"old");
        sys.put_file(&tmp, b"new");
        sys.inject(
            &a.to_string_lossy(),
            FaultOn::Write,
            SysError::ReplaceIncomplete,
            Some(1),
        );
        assert_eq!(
            sys.replace(&tmp, &a, &bak),
            Err(SysError::ReplaceIncomplete)
        );
        assert_eq!(sys.node(&a), Ok(Node::Absent));
        assert_eq!(sys.read(&bak), Ok(b"old".to_vec()));
        assert_eq!(sys.read(&tmp), Ok(b"new".to_vec()));
    }

    #[test]
    fn paths_are_case_insensitive() {
        let (sys, root) = root();
        sys.put_file(root.join("Config.YAML"), b"x");
        assert_eq!(sys.read(Path::new(r"c:\t\config.yaml")), Ok(b"x".to_vec()));
        assert_eq!(sys.list_dir(&root), Ok(vec!["Config.YAML".to_owned()]));
    }

    #[test]
    fn parent_must_exist() {
        let (sys, root) = root();
        assert_eq!(
            sys.write_new(&root.join(r"missing\a"), b""),
            Err(SysError::NotFound)
        );
        assert_eq!(
            sys.create_dir(&root.join(r"missing\a")),
            Err(SysError::NotFound)
        );
    }

    #[test]
    fn remove_dir_only_when_empty() {
        let (sys, root) = root();
        let d = root.join("d");
        sys.create_dir(&d).expect("create");
        sys.put_file(d.join("f"), b"");
        assert_eq!(sys.remove_dir(&d), Err(SysError::NotEmpty));
        sys.remove_file(&d.join("f")).expect("remove file");
        sys.remove_dir(&d).expect("remove dir");
        assert_eq!(sys.node(&d), Ok(Node::Absent));
    }

    #[test]
    fn sibling_with_common_prefix_is_not_a_child() {
        let (sys, root) = root();
        sys.create_dir(&root.join("d")).expect("create");
        sys.put_file(root.join("d2"), b"");
        sys.remove_dir(&root.join("d")).expect("d has no children");
    }

    #[test]
    fn links_are_refused() {
        let (sys, root) = root();
        let l = root.join("link");
        sys.put_link(&l);
        assert_eq!(sys.node(&l), Ok(Node::Link));
        assert_eq!(sys.read(&l), Err(SysError::LinkRefused));
        sys.put_file(root.join("t"), b"");
        assert_eq!(
            sys.replace(&root.join("t"), &l, &root.join("l.old")),
            Err(SysError::LinkRefused)
        );
    }

    #[test]
    fn crash_before_effect_changes_nothing() {
        let (sys, root) = root();
        let before = sys.snapshot();
        sys.crash_at(1, CrashPoint::BeforeEffect);
        assert_eq!(sys.create_dir(&root.join("d")), Err(SysError::Crashed));
        assert_eq!(sys.snapshot(), before);
        assert_eq!(
            sys.node(&root),
            Err(SysError::Crashed),
            "dead until restart"
        );
        sys.restart();
        assert_eq!(sys.node(&root.join("d")), Ok(Node::Absent));
    }

    #[test]
    fn crash_after_effect_keeps_the_effect() {
        let (sys, root) = root();
        sys.node(&root).expect("call 1");
        sys.crash_at(2, CrashPoint::AfterEffect);
        sys.create_dir(&root.join("a"))
            .expect("call 2 of the window is #1");
        assert_eq!(sys.create_dir(&root.join("d")), Err(SysError::Crashed));
        assert!(sys.has_crashed());
        sys.restart();
        assert_eq!(sys.node(&root.join("d")), Ok(Node::Dir));
    }

    #[test]
    fn faults_count_down_and_can_be_permanent() {
        let (sys, root) = root();
        let a = root.join("a");
        sys.put_file(&a, b"x");
        let target = a.to_string_lossy().into_owned();
        sys.inject(&target, FaultOn::Write, SysError::SharingViolation, Some(2));
        assert_eq!(sys.read(&a), Ok(b"x".to_vec()), "reads are not writes");
        assert_eq!(sys.remove_file(&a), Err(SysError::SharingViolation));
        assert_eq!(sys.remove_file(&a), Err(SysError::SharingViolation));
        sys.remove_file(&a).expect("third try");

        sys.put_file(&a, b"x");
        sys.inject(&target, FaultOn::Any, SysError::AccessDenied, None);
        for _ in 0..5 {
            assert_eq!(sys.read(&a), Err(SysError::AccessDenied));
        }
        sys.restart();
        assert_eq!(
            sys.read(&a),
            Err(SysError::AccessDenied),
            "survives restart"
        );
        sys.clear_faults();
        assert_eq!(sys.read(&a), Ok(b"x".to_vec()));
    }

    #[test]
    fn registry_keys_and_values() {
        let sys = FakeSystem::new();
        let base = HkcuKey::new(r"Software\WinRice-Test").expect("key");
        sys.add_key_all(&base);
        let k = base.join("A").expect("key");
        let v = RegValue {
            kind: RegKind::Sz,
            data: vec![b'x', 0, 0, 0],
        };
        assert_eq!(sys.set_value(&k, "n", &v), Err(SysError::NotFound));
        assert_eq!(
            sys.create_key(&k.join("B").expect("key")),
            Err(SysError::NotFound),
            "parent first"
        );
        sys.create_key(&k).expect("create");
        assert_eq!(sys.create_key(&k), Err(SysError::AlreadyExists));
        sys.set_value(&k, "Name", &v).expect("set");
        assert_eq!(sys.get_value(&k, "NAME"), Ok(Some(v.clone())));
        assert_eq!(sys.delete_key(&k), Err(SysError::NotEmpty));
        sys.delete_value(&k, "name").expect("delete value");
        assert_eq!(sys.delete_value(&k, "name"), Err(SysError::NotFound));
        assert_eq!(sys.get_value(&k, "name"), Ok(None));
        sys.delete_key(&k).expect("delete key");
        assert_eq!(sys.key_exists(&k), Ok(false));
        assert_eq!(
            sys.delete_key(&base.parent().expect("parent")),
            Err(SysError::NotEmpty)
        );
    }

    #[test]
    fn log_counts_every_call() {
        let (sys, root) = root();
        sys.node(&root).expect("node");
        sys.list_dir(&root).expect("list");
        assert_eq!(sys.calls(), 2);
        assert_eq!(sys.log(), vec![r"1 node C:\T", r"2 list_dir C:\T"]);
    }
}
