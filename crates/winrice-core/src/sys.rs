//! Every system access goes through the traits in this module (ADR 0009).
//!
//! The engine only sees [`Fs`], [`Registry`] and [`Clock`]. Real implementations
//! live in [`win32`] (the only code that calls Windows); [`fake`] holds in-memory
//! implementations that tests use to inject faults and crashes at any call.
//!
//! These traits are deliberately low level: paths are absolute and already
//! resolved, and every method is one system operation. Known-folder tokens,
//! allowed roots and compare-and-swap checks belong to the engine (spec 003).

mod error;
pub mod fake;
pub mod retry;
#[cfg(windows)]
pub mod win32;

pub use error::{SysError, SysResult};

use std::path::Path;
use std::time::{Duration, SystemTime};

/// Case folding as NTFS and the registry do it; lives in [`crate::winname`].
pub use crate::winname::fold_case;

/// What is at a path, read without following reparse points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Absent,
    /// A regular file. Reparse points that are not name surrogates (for example
    /// OneDrive placeholders) are files too: reading them downloads them.
    File {
        size: u64,
    },
    Dir,
    /// A symbolic link, junction or mount point (a name-surrogate reparse
    /// point). WinRice never reads through or writes over these (ADR 0003 §6).
    Link,
}

/// File system operations, one system call each (from the engine's view).
pub trait Fs: std::fmt::Debug {
    /// What is at `path`.
    fn node(&self, path: &Path) -> SysResult<Node>;
    /// The whole content of a file. Refuses links and directories.
    fn read(&self, path: &Path) -> SysResult<Vec<u8>>;
    /// Creates `path` (it must not exist), writes `data` and flushes it to disk.
    fn write_new(&self, path: &Path, data: &[u8]) -> SysResult<()>;
    /// Moves the file `from` to `to` in one step. All three paths are in the
    /// same directory.
    ///
    /// - `to` absent: `from` is renamed to `to`; `backup` is not touched.
    /// - `to` a file: the new content takes `to`'s place and keeps its
    ///   permissions and attributes; the old content is left at `backup`,
    ///   which must not exist. The caller deletes `backup` when it no longer
    ///   needs it, as a separate call.
    ///
    /// On error nothing changed, except [`SysError::ReplaceIncomplete`]: then
    /// `to` is absent, its old content is at `backup` and `from` is unchanged.
    /// A named backup is what makes every outcome recoverable: without one,
    /// Windows can leave the old file deleted or under a name nobody knows.
    fn replace(&self, from: &Path, to: &Path, backup: &Path) -> SysResult<()>;
    /// Deletes a file.
    fn remove_file(&self, path: &Path) -> SysResult<()>;
    /// Creates one directory; its parent must exist.
    fn create_dir(&self, path: &Path) -> SysResult<()>;
    /// Removes an empty directory.
    fn remove_dir(&self, path: &Path) -> SysResult<()>;
    /// The names of the entries in a directory, in no particular order.
    fn list_dir(&self, path: &Path) -> SysResult<Vec<String>>;
    /// Opens the file `path` (created empty when missing; its parent must
    /// exist) and holds it so that no other handle can read, write or delete
    /// it until the returned [`Held`] is dropped. The operating system lets go
    /// when the process ends, crashes included, so a lock never outlives its
    /// owner. A file someone else holds gives [`SysError::SharingViolation`];
    /// a link is refused.
    fn hold(&self, path: &Path) -> SysResult<Held<'_>>;
    /// Writes the folder's entries (renames, deletes in it) to disk now, so
    /// they survive a power loss the database commit after them survives
    /// (review finding 11).
    fn flush_dir(&self, path: &Path) -> SysResult<()>;
}

/// A file held by [`Fs::hold`]; dropping it lets go.
#[derive(Debug)]
pub struct Held<'a> {
    /// Only kept for its `Drop`.
    _inner: Box<dyn std::fmt::Debug + 'a>,
}

impl<'a> Held<'a> {
    /// `inner` lets go of the file when it is dropped.
    pub fn new(inner: impl std::fmt::Debug + 'a) -> Self {
        Self {
            _inner: Box::new(inner),
        }
    }
}

/// A key under `HKEY_CURRENT_USER`. Other hives can't be expressed, so the
/// engine can't touch them by mistake (spec 003 §9).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HkcuKey(String);

impl HkcuKey {
    /// `path` is relative to HKCU, for example `Software\WinRice-Test`.
    pub fn new(path: &str) -> SysResult<Self> {
        let ok = !path.is_empty()
            && path.split('\\').all(|part| !part.is_empty())
            && path.len() <= 255 * 4;
        if ok {
            Ok(Self(path.to_owned()))
        } else {
            Err(SysError::InvalidPath(path.to_owned()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The parent key, or `None` for a key directly under HKCU.
    pub fn parent(&self) -> Option<Self> {
        self.0.rsplit_once('\\').map(|(p, _)| Self(p.to_owned()))
    }

    /// A child key.
    pub fn join(&self, name: &str) -> SysResult<Self> {
        Self::new(&format!("{}\\{}", self.0, name))
    }
}

impl std::fmt::Display for HkcuKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HKCU\\{}", self.0)
    }
}

/// The registry value types WinRice manages (spec 003 §3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RegKind {
    Sz,
    ExpandSz,
    MultiSz,
    Dword,
    Qword,
    Binary,
}

/// A registry value as stored: the raw bytes, never expanded or converted.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RegValue {
    pub kind: RegKind,
    pub data: Vec<u8>,
}

/// Registry operations on HKCU, one system call each. `name` is the value
/// name; the empty string is the key's default value.
pub trait Registry: std::fmt::Debug {
    fn key_exists(&self, key: &HkcuKey) -> SysResult<bool>;
    /// Creates one key; its parent must exist and the key must not.
    fn create_key(&self, key: &HkcuKey) -> SysResult<()>;
    /// Deletes a key that has no subkeys and no values.
    fn delete_key(&self, key: &HkcuKey) -> SysResult<()>;
    fn get_value(&self, key: &HkcuKey, name: &str) -> SysResult<Option<RegValue>>;
    fn set_value(&self, key: &HkcuKey, name: &str, value: &RegValue) -> SysResult<()>;
    fn delete_value(&self, key: &HkcuKey, name: &str) -> SysResult<()>;
    /// The names of a key's subkeys and values, as written; the default
    /// value is named "".
    fn list_key(&self, key: &HkcuKey) -> SysResult<KeyNames>;
    /// Writes HKCU's pending changes to disk now (review finding 11).
    fn flush(&self) -> SysResult<()>;
}

/// What [`Registry::list_key`] returns.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyNames {
    pub subkeys: Vec<String>,
    pub values: Vec<String>,
}

/// Time, for retries and log rotation only. Ordering never depends on it
/// (sequence numbers do that, ADR 0003 §5).
pub trait Clock: std::fmt::Debug {
    fn now(&self) -> SystemTime;
    fn sleep(&self, duration: Duration);
}

/// The real clock.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }

    fn sleep(&self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hkcu_key_rejects_empty_parts() {
        assert!(HkcuKey::new("").is_err());
        assert!(HkcuKey::new("Software\\").is_err());
        assert!(HkcuKey::new("\\Software").is_err());
        assert!(HkcuKey::new("Software\\\\X").is_err());
    }

    #[test]
    fn hkcu_key_parent_and_join() {
        let k = HkcuKey::new("Software\\WinRice-Test").expect("valid");
        assert_eq!(k.parent(), Some(HkcuKey::new("Software").expect("valid")));
        assert_eq!(HkcuKey::new("Software").expect("valid").parent(), None);
        assert_eq!(
            k.join("A").expect("valid").as_str(),
            "Software\\WinRice-Test\\A"
        );
        assert_eq!(k.to_string(), "HKCU\\Software\\WinRice-Test");
    }
}
