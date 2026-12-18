//! The content-addressed store (ADR 0003 §4, spec 003 §5).
//!
//! Every file version WinRice writes or replaces is kept once, named by its
//! SHA-256: `<state>\store\<first two hex digits>\<64 hex digits>`. A blob is
//! written to a temp file, flushed and renamed into place before any database
//! row may refer to it (spec 003 §5.2), so a crash can leave an unreferenced
//! blob (pruning removes it) but never a row without its blob.

use super::hash::Hash;
use super::{EngineError, EngineResult};
use crate::sys::retry::{RetryPolicy, with_retry};
use crate::sys::{Clock, Fs, Node, SysError};
use std::path::{Path, PathBuf};

/// The largest single blob in M1 (spec 003 §9).
pub const MAX_BLOB: u64 = 16 * 1024 * 1024;

const TEMP_SUFFIX: &str = ".tmp";
/// Where `replace` leaves a damaged blob it overwrites.
const OLD_SUFFIX: &str = ".old";

/// What `scan` found in the store folder.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Scan {
    pub blobs: Vec<Hash>,
    /// Leftover temp files and anything else that isn't a blob: safe to delete.
    pub stray: Vec<PathBuf>,
}

#[derive(Debug)]
pub struct BlobStore<'a> {
    fs: &'a dyn Fs,
    clock: &'a dyn Clock,
    root: PathBuf,
    retry: RetryPolicy,
}

impl<'a> BlobStore<'a> {
    /// `root` is `<state>\store`; it is created when missing (its parent must exist).
    pub fn open(fs: &'a dyn Fs, clock: &'a dyn Clock, root: &Path) -> EngineResult<Self> {
        ensure_dir(fs, root)?;
        Ok(Self {
            fs,
            clock,
            root: root.to_path_buf(),
            retry: RetryPolicy::default(),
        })
    }

    fn folder(&self, hash: &Hash) -> PathBuf {
        self.root.join(&hash.to_hex()[..2])
    }

    pub fn path_of(&self, hash: &Hash) -> PathBuf {
        self.folder(hash).join(hash.to_hex())
    }

    /// Stores `data` and returns its hash. Storing content that is already
    /// there is a no-op.
    pub fn put(&self, data: &[u8]) -> EngineResult<Hash> {
        let size = data.len() as u64;
        if size > MAX_BLOB {
            return Err(EngineError::TooLarge {
                size,
                limit: MAX_BLOB,
            });
        }
        let hash = Hash::of(data);
        let path = self.path_of(&hash);
        // An existing blob is trusted only after its content is checked: a
        // damaged one of the same size must be repaired here, not found later
        // when a restore needs it. Content of another size can't match.
        if let Node::File { size: s } = self.fs.node(&path)?
            && s == size
            && self.fs.read(&path).is_ok_and(|d| Hash::of(&d) == hash)
        {
            return Ok(hash);
        }
        ensure_dir(self.fs, &self.folder(&hash))?;
        let folder = self.folder(&hash);
        let temp = folder.join(format!("{}{TEMP_SUFFIX}", hash.to_hex()));
        let old = folder.join(format!("{}{OLD_SUFFIX}", hash.to_hex()));
        // Files left by a crash hold unknown or unwanted bytes: start over.
        remove_if_present(self.fs, &temp)?;
        remove_if_present(self.fs, &old)?;
        self.fs.write_new(&temp, data)?;
        with_retry(self.clock, &self.retry, || {
            self.fs.replace(&temp, &path, &old)
        })?;
        remove_if_present(self.fs, &old)?;
        Ok(hash)
    }

    /// Reads a blob and checks it still matches its name.
    pub fn get(&self, hash: &Hash) -> EngineResult<Vec<u8>> {
        let data = self.fs.read(&self.path_of(hash))?;
        if Hash::of(&data) != *hash {
            return Err(EngineError::Corrupt(*hash));
        }
        Ok(data)
    }

    pub fn contains(&self, hash: &Hash) -> EngineResult<bool> {
        Ok(matches!(
            self.fs.node(&self.path_of(hash))?,
            Node::File { .. }
        ))
    }

    /// Deletes a blob (pruning). Deleting one that is already gone is fine.
    pub fn remove(&self, hash: &Hash) -> EngineResult<()> {
        let path = self.path_of(hash);
        match with_retry(self.clock, &self.retry, || self.fs.remove_file(&path)) {
            Ok(()) | Err(SysError::NotFound) => {}
            Err(e) => return Err(e.into()),
        }
        // Empty folders are left: at most 256 of them, and removing one could
        // race with a `put` into it.
        Ok(())
    }

    /// Deletes a stray file that [`Self::scan`] found. Folders that don't
    /// belong are left alone: the store never deletes what it can't name.
    /// Returns whether something was deleted.
    pub fn remove_stray(&self, path: &Path) -> EngineResult<bool> {
        if !path.starts_with(&self.root) {
            return Err(EngineError::BadState(format!(
                "{} is outside the store",
                path.display()
            )));
        }
        match self.fs.node(path)? {
            Node::File { .. } => {
                match with_retry(self.clock, &self.retry, || self.fs.remove_file(path)) {
                    Ok(()) => Ok(true),
                    Err(SysError::NotFound) => Ok(false),
                    Err(e) => Err(e.into()),
                }
            }
            _ => Ok(false),
        }
    }

    /// Lists every blob and everything that doesn't belong in the store.
    pub fn scan(&self) -> EngineResult<Scan> {
        let mut scan = Scan::default();
        for dir in self.fs.list_dir(&self.root)? {
            let dir_path = self.root.join(&dir);
            let is_prefix = dir.len() == 2 && dir.bytes().all(|b| b.is_ascii_hexdigit());
            if !is_prefix || self.fs.node(&dir_path)? != Node::Dir {
                scan.stray.push(dir_path);
                continue;
            }
            for name in self.fs.list_dir(&dir_path)? {
                match Hash::parse(&name) {
                    Some(h) if name.starts_with(dir.as_str()) => scan.blobs.push(h),
                    _ => scan.stray.push(dir_path.join(name)),
                }
            }
        }
        scan.blobs.sort();
        Ok(scan)
    }
}

fn remove_if_present(fs: &dyn Fs, path: &Path) -> EngineResult<()> {
    match fs.remove_file(path) {
        Ok(()) | Err(SysError::NotFound) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Creates `dir` if it is missing.
fn ensure_dir(fs: &dyn Fs, dir: &Path) -> EngineResult<()> {
    match fs.node(dir)? {
        Node::Dir => Ok(()),
        Node::Absent => match fs.create_dir(dir) {
            Ok(()) | Err(SysError::AlreadyExists) => Ok(()),
            Err(e) => Err(e.into()),
        },
        Node::Link => Err(SysError::LinkRefused.into()),
        Node::File { .. } => Err(EngineError::BadState(format!(
            "{} should be a folder",
            dir.display()
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::fake::{CrashPoint, FakeSystem};

    fn setup() -> (FakeSystem, PathBuf) {
        let sys = FakeSystem::new();
        let state = PathBuf::from(r"C:\state");
        sys.add_dir_all(&state);
        (sys, state.join("store"))
    }

    #[test]
    fn put_get_dedupe() {
        let (sys, root) = setup();
        let store = BlobStore::open(&sys, &sys, &root).expect("open");
        let h = store.put(b"hello").expect("put");
        assert_eq!(h, Hash::of(b"hello"));
        assert_eq!(store.get(&h).expect("get"), b"hello");
        let calls = sys.calls();
        assert_eq!(store.put(b"hello").expect("again"), h);
        assert_eq!(
            sys.calls() - calls,
            2,
            "second put only checks it is there and whole"
        );
        assert_eq!(
            store.path_of(&h),
            root.join(&h.to_hex()[..2]).join(h.to_hex())
        );
    }

    #[test]
    fn get_detects_damage() {
        let (sys, root) = setup();
        let store = BlobStore::open(&sys, &sys, &root).expect("open");
        let h = store.put(b"good").expect("put");
        sys.put_file(store.path_of(&h), b"evil");
        assert!(matches!(store.get(&h), Err(EngineError::Corrupt(x)) if x == h));
    }

    /// Review finding 7: a damaged blob of the right size is repaired by the
    /// next put of that content, not trusted by its size.
    #[test]
    fn put_repairs_a_damaged_blob() {
        let (sys, root) = setup();
        let store = BlobStore::open(&sys, &sys, &root).expect("open");
        let h = store.put(b"good").expect("put");
        sys.put_file(store.path_of(&h), b"evil");
        assert_eq!(store.put(b"good").expect("put again"), h);
        assert_eq!(store.get(&h).expect("repaired"), b"good");
        assert!(
            store.scan().expect("scan").stray.is_empty(),
            "no backup left"
        );
    }

    #[test]
    fn refuses_oversize() {
        let (sys, root) = setup();
        let store = BlobStore::open(&sys, &sys, &root).expect("open");
        let big = vec![0u8; (MAX_BLOB + 1) as usize];
        assert!(matches!(store.put(&big), Err(EngineError::TooLarge { .. })));
    }

    /// Crash at every call of a put, before and after its effect, both for a
    /// new blob and for one that repairs a damaged blob: afterwards the blob
    /// is either complete under its name or absent or still the damaged one
    /// (leftover temp and backup files are allowed; the next put or pruning
    /// cleans them).
    #[test]
    fn put_is_crash_safe_at_every_call() {
        let h = Hash::of(b"payload");
        let fresh = |damaged: bool| {
            let (sys, root) = setup();
            let store_root = root.clone();
            if damaged {
                let path = BlobStore::open(&sys, &sys, &store_root)
                    .expect("open")
                    .path_of(&h);
                sys.add_dir_all(path.parent().expect("folder"));
                sys.put_file(&path, b"PAYLOAD");
            }
            (sys, root)
        };
        for damaged in [false, true] {
            let probe = {
                let (sys, root) = fresh(damaged);
                let store = BlobStore::open(&sys, &sys, &root).expect("open");
                let before = sys.calls();
                store.put(b"payload").expect("put");
                sys.calls() - before
            };
            assert!(probe >= 4);
            for k in 1..=probe {
                for point in [CrashPoint::BeforeEffect, CrashPoint::AfterEffect] {
                    let (sys, root) = fresh(damaged);
                    let store = BlobStore::open(&sys, &sys, &root).expect("open");
                    sys.crash_at(k, point);
                    let r = store.put(b"payload");
                    sys.restart();
                    let at = format!("damaged={damaged} k={k} {point:?}");
                    if r.is_ok() {
                        assert_eq!(store.get(&h).expect("stored"), b"payload", "{at}");
                    } else if store.contains(&h).expect("node") {
                        let data = sys.read(&store.path_of(&h)).expect("read");
                        assert!(data == b"payload" || data == b"PAYLOAD", "{at}");
                    }
                    // Retrying after the restart always ends with the blob stored.
                    assert_eq!(store.put(b"payload").expect("retry"), h, "{at}");
                    assert_eq!(store.get(&h).expect("get"), b"payload", "{at}");
                    // Only this blob's own temp or backup file may be left,
                    // and scan reports it for pruning.
                    for stray in store.scan().expect("scan").stray {
                        let name = stray.file_name().expect("name").to_string_lossy();
                        let own = [TEMP_SUFFIX, OLD_SUFFIX]
                            .map(|suffix| format!("{}{suffix}", h.to_hex()));
                        assert!(own.contains(&name.into_owned()), "{at}: {stray:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn scan_finds_blobs_and_strays() {
        let (sys, root) = setup();
        let store = BlobStore::open(&sys, &sys, &root).expect("open");
        let a = store.put(b"a").expect("put");
        let b = store.put(b"b").expect("put");
        let folder = root.join(&a.to_hex()[..2]);
        sys.put_file(folder.join(format!("{a}.tmp")), b"half");
        sys.put_file(root.join("notes.txt"), b"");
        let scan = store.scan().expect("scan");
        let mut want = vec![a, b];
        want.sort();
        assert_eq!(scan.blobs, want);
        assert_eq!(scan.stray.len(), 2);
        store.remove(&a).expect("remove");
        store.remove(&a).expect("removing twice is fine");
        assert!(!store.contains(&a).expect("node"));
    }

    #[test]
    fn blob_size_limit_holds_at_its_exact_value() {
        assert_eq!(MAX_BLOB, 16 << 20);
        let (sys, root) = setup();
        let store = BlobStore::open(&sys, &sys, &root).expect("open");
        assert!(store.put(&vec![7; MAX_BLOB as usize]).is_ok());
        assert!(matches!(
            store.put(&vec![7; MAX_BLOB as usize + 1]),
            Err(EngineError::TooLarge { .. })
        ));
    }

    #[test]
    fn scan_finds_everything_that_is_not_a_blob() {
        let (sys, root) = setup();
        let store = BlobStore::open(&sys, &sys, &root).expect("open");
        let h = store.put(b"hello").expect("put");
        let hex = h.to_hex();
        let other = Hash::of(b"other").to_hex();
        sys.add_dir_all(root.join("zz"));
        sys.add_dir_all(root.join("abc"));
        sys.put_file(root.join("ab"), b"x");
        // A real blob name filed under the wrong prefix folder.
        let wrong = if other.starts_with("00") { "01" } else { "00" };
        sys.add_dir_all(root.join(wrong));
        sys.put_file(root.join(wrong).join(&other), b"other");
        let scan = store.scan().expect("scan");
        assert_eq!(scan.blobs, vec![h]);
        let mut stray: Vec<String> = scan
            .stray
            .iter()
            .map(|p| {
                p.strip_prefix(&root)
                    .expect("under root")
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        stray.sort();
        let mut want = vec![
            "ab".to_owned(),
            "abc".into(),
            "zz".into(),
            Path::new(wrong).join(&other).to_string_lossy().into_owned(),
        ];
        want.sort();
        assert_eq!(stray, want, "blob {hex}");
    }
}
