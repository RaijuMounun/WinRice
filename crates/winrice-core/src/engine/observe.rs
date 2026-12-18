//! Reading what a resource holds now (spec 003 §4, §7, §8).
//!
//! Every compare-and-swap check, every verify after a step, recovery and the
//! drift check start here: read the resource from the system and express it
//! as a [`ResourceState`]. [`capture`] also saves file contents into the
//! store, so the state it returns can always be written back later.

use super::hash::Hash;
use super::plan::Snapshot;
use super::resource::{KeyKind, ResourceKey, ResourceState, Roots};
use super::store::{BlobStore, MAX_BLOB};
use super::{EngineError, EngineResult};
use crate::sys::retry::{RetryPolicy, with_retry};
use crate::sys::{Clock, Fs, Node, Registry, SysError};

/// The system the engine reads and changes.
#[derive(Debug, Clone, Copy)]
pub struct Sys<'a> {
    pub fs: &'a dyn Fs,
    pub reg: &'a dyn Registry,
    pub clock: &'a dyn Clock,
    pub roots: &'a Roots,
}

/// What a resource holds, with a file's content when it is a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observed {
    pub state: ResourceState,
    /// The bytes behind `ResourceState::File`; `None` for every other state.
    pub content: Option<Vec<u8>>,
}

impl Observed {
    fn of(state: ResourceState) -> Self {
        Self {
            state,
            content: None,
        }
    }
}

/// Reads one resource. Something WinRice can't manage under that key (a
/// folder where a file belongs, a link, an unsupported registry type) is
/// [`EngineError::Foreign`], which callers treat as a conflict: it is never
/// equal to a step's `before` or `after`.
///
/// A file held by another program is retried for the usual budget (spec 003
/// §4); a file over the size cap is refused before it is read.
pub fn observe(sys: Sys<'_>, key: &ResourceKey) -> EngineResult<Observed> {
    match key.kind() {
        KeyKind::File | KeyKind::Dir => observe_path(sys, key),
        KeyKind::RegKey => {
            let k = registry_key(key)?;
            let exists = sys.reg.key_exists(k)?;
            Ok(Observed::of(if exists {
                ResourceState::RegKey
            } else {
                ResourceState::Absent
            }))
        }
        KeyKind::RegValue => {
            let k = registry_key(key)?;
            let name = key.value_name().unwrap_or_default();
            match sys.reg.get_value(k, name) {
                Ok(Some(v)) => Ok(Observed::of(ResourceState::RegValue(v))),
                // A missing key holds no values.
                Ok(None) | Err(SysError::NotFound) => Ok(Observed::of(ResourceState::Absent)),
                Err(SysError::Unsupported(why)) => Err(EngineError::Foreign {
                    key: key.to_string(),
                    found: why,
                }),
                Err(e) => Err(e.into()),
            }
        }
    }
}

/// The state of one resource, without keeping a file's content.
pub fn read_state(sys: Sys<'_>, key: &ResourceKey) -> EngineResult<ResourceState> {
    observe(sys, key).map(|o| o.state)
}

/// Reads every key and saves each file's content into the store before
/// returning, so the snapshot can be recorded and later restored
/// (spec 003 §5.2: the blob exists before any row refers to it).
pub fn capture<'k>(
    sys: Sys<'_>,
    store: &BlobStore<'_>,
    keys: impl IntoIterator<Item = &'k ResourceKey>,
) -> EngineResult<Snapshot> {
    let mut snapshot = Snapshot::new();
    for key in keys {
        let observed = observe(sys, key)?;
        if let Some(content) = &observed.content {
            store.put(content)?;
        }
        snapshot.insert(key.clone(), observed.state);
    }
    Ok(snapshot)
}

fn registry_key(key: &ResourceKey) -> EngineResult<&crate::sys::HkcuKey> {
    key.hkcu_key()
        .ok_or_else(|| EngineError::BadState(format!("{key} has no registry key")))
}

fn observe_path(sys: Sys<'_>, key: &ResourceKey) -> EngineResult<Observed> {
    let vpath = key
        .path()
        .ok_or_else(|| EngineError::BadState(format!("{key} has no path")))?;
    let path = sys.roots.resolve(sys.fs, vpath)?;
    let foreign = |found: &str| EngineError::Foreign {
        key: key.to_string(),
        found: found.to_owned(),
    };
    let node = sys.fs.node(&path)?;
    match (key.kind(), node) {
        (_, Node::Absent) => Ok(Observed::of(ResourceState::Absent)),
        (_, Node::Link) => Err(foreign("a symbolic link or junction")),
        (KeyKind::Dir, Node::Dir) => Ok(Observed::of(ResourceState::Dir)),
        (KeyKind::Dir, Node::File { .. }) => Err(foreign("a file")),
        (_, Node::Dir) => Err(foreign("a folder")),
        (_, Node::File { size }) => {
            if size > MAX_BLOB {
                return Err(EngineError::TooLarge {
                    size,
                    limit: MAX_BLOB,
                });
            }
            let read = with_retry(sys.clock, &RetryPolicy::default(), || sys.fs.read(&path));
            let data = match read {
                Ok(data) => data,
                // Deleted between the two calls.
                Err(SysError::NotFound) => return Ok(Observed::of(ResourceState::Absent)),
                Err(e) => return Err(e.into()),
            };
            // The size from `node` may be stale; the bytes read are the truth.
            let size = data.len() as u64;
            if size > MAX_BLOB {
                return Err(EngineError::TooLarge {
                    size,
                    limit: MAX_BLOB,
                });
            }
            Ok(Observed {
                state: ResourceState::File {
                    hash: Hash::of(&data),
                    size,
                },
                content: Some(data),
            })
        }
    }
}

/// A folder or registry key the target would remove, kept because it holds
/// things the target doesn't remove (decision 2026-12-08, review finding 6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub key: ResourceKey,
    /// What is in it that WinRice doesn't manage: file and folder names, or
    /// subkey names and value names (`|name`), as written.
    pub foreign: Vec<String>,
}

/// Changes `target` so that no folder or registry key is removed while it
/// holds anything the target doesn't remove too: such a folder or key keeps
/// its current state (so the new generation matches the disk) and is
/// reported with what is in it. WinRice never deletes the user's files, or
/// YASB's own, to make a folder empty; the plan shows what stays behind.
///
/// `current` is what [`capture`] read for the target's keys.
pub fn keep_occupied(
    sys: Sys<'_>,
    current: &Snapshot,
    target: &mut Snapshot,
) -> EngineResult<Vec<Kept>> {
    let mut kept = Vec::new();
    // Keeping a folder keeps its parent too; repeat until nothing changes.
    loop {
        let removals: Vec<ResourceKey> = target
            .iter()
            .filter(|(key, state)| {
                **state == ResourceState::Absent
                    && matches!(
                        current.get(*key),
                        Some(ResourceState::Dir | ResourceState::RegKey)
                    )
            })
            .map(|(key, _)| key.clone())
            .collect();
        let mut changed = false;
        for key in removals {
            let foreign = foreign_entries(sys, current, target, &key)?;
            if foreign.is_empty() {
                continue;
            }
            let now = current.get(&key).cloned().unwrap_or(ResourceState::Absent);
            target.insert(key.clone(), now);
            kept.push(Kept { key, foreign });
            changed = true;
        }
        if !changed {
            return Ok(kept);
        }
    }
}

/// The entries of folder or key `key` that the target leaves in place.
fn foreign_entries(
    sys: Sys<'_>,
    current: &Snapshot,
    target: &Snapshot,
    key: &ResourceKey,
) -> EngineResult<Vec<String>> {
    // Removed by this target: listed as absent and present now.
    let goes = |child: &str| {
        ResourceKey::parse(child).is_ok_and(|k| {
            target.get(&k) == Some(&ResourceState::Absent)
                && current.get(&k).is_some_and(|s| *s != ResourceState::Absent)
        })
    };
    let mut foreign = Vec::new();
    match key.kind() {
        KeyKind::Dir => {
            let vpath = key
                .path()
                .ok_or_else(|| EngineError::BadState(format!("{key} has no path")))?;
            let path = sys.roots.resolve(sys.fs, vpath)?;
            let names = match sys.fs.list_dir(&path) {
                Ok(names) => names,
                Err(SysError::NotFound) => return Ok(foreign),
                Err(e) => return Err(e.into()),
            };
            let base = &key.as_str()["dir:".len()..];
            for name in names {
                let (file, dir) = (
                    format!("file:{base}\\{name}"),
                    format!("dir:{base}\\{name}"),
                );
                if !goes(&file) && !goes(&dir) {
                    foreign.push(name);
                }
            }
        }
        KeyKind::RegKey => {
            let reg_key = key
                .hkcu_key()
                .ok_or_else(|| EngineError::BadState(format!("{key} has no registry key")))?;
            let names = match sys.reg.list_key(reg_key) {
                Ok(names) => names,
                Err(SysError::NotFound) => return Ok(foreign),
                Err(e) => return Err(e.into()),
            };
            let base = &key.as_str()["regkey:".len()..];
            for sub in names.subkeys {
                if !goes(&format!("regkey:{base}\\{sub}")) {
                    foreign.push(sub);
                }
            }
            for value in names.values {
                if !goes(&format!("regval:{base}|{value}")) {
                    foreign.push(format!("|{value}"));
                }
            }
        }
        KeyKind::File | KeyKind::RegValue => {}
    }
    Ok(foreign)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::fake::{FakeSystem, FaultOn};
    use crate::sys::{HkcuKey, RegKind, RegValue};
    use std::path::PathBuf;

    fn roots() -> Roots {
        Roots {
            profile: PathBuf::from(r"C:\u"),
            roaming_app_data: PathBuf::from(r"C:\u\roaming"),
            local_app_data: PathBuf::from(r"C:\u\local"),
            state: PathBuf::from(r"C:\u\local\state"),
        }
    }

    fn setup() -> FakeSystem {
        let sys = FakeSystem::new();
        sys.add_dir_all(r"C:\u\roaming\yasb");
        sys.add_dir_all(r"C:\u\local\state");
        sys
    }

    fn k(s: &str) -> ResourceKey {
        ResourceKey::parse(s).expect("valid key")
    }

    #[test]
    fn reads_files_and_folders() {
        let fake = setup();
        let roots = roots();
        let sys = Sys {
            fs: &fake,
            reg: &fake,
            clock: &fake,
            roots: &roots,
        };
        fake.put_file(r"C:\u\roaming\yasb\config.yaml", b"bar: 1");

        let o = observe(sys, &k(r"file:{RoamingAppData}\yasb\config.yaml")).expect("read");
        assert_eq!(
            o.state,
            ResourceState::File {
                hash: Hash::of(b"bar: 1"),
                size: 6
            }
        );
        assert_eq!(o.content.as_deref(), Some(&b"bar: 1"[..]));

        let missing = k(r"file:{RoamingAppData}\yasb\styles.css");
        assert_eq!(
            read_state(sys, &missing).expect("read"),
            ResourceState::Absent
        );
        let under_missing = k(r"file:{RoamingAppData}\nope\x\y.css");
        assert_eq!(
            read_state(sys, &under_missing).expect("read"),
            ResourceState::Absent
        );

        assert_eq!(
            read_state(sys, &k(r"dir:{RoamingAppData}\yasb")).expect("read"),
            ResourceState::Dir
        );
        assert_eq!(
            read_state(sys, &k(r"dir:{RoamingAppData}\other")).expect("read"),
            ResourceState::Absent
        );
    }

    #[test]
    fn foreign_things_are_reported_not_guessed() {
        let fake = setup();
        let roots = roots();
        let sys = Sys {
            fs: &fake,
            reg: &fake,
            clock: &fake,
            roots: &roots,
        };
        fake.put_file(r"C:\u\roaming\yasb\f", b"x");
        fake.put_link(r"C:\u\roaming\yasb\link");

        for key in [
            r"dir:{RoamingAppData}\yasb\f",
            r"file:{RoamingAppData}\yasb",
            r"file:{RoamingAppData}\yasb\link",
            r"dir:{RoamingAppData}\yasb\link",
        ] {
            assert!(
                matches!(observe(sys, &k(key)), Err(EngineError::Foreign { .. })),
                "{key}"
            );
        }
        // A link on the way is refused before anything is read.
        assert!(matches!(
            observe(sys, &k(r"file:{RoamingAppData}\yasb\link\x")),
            Err(EngineError::Sys(SysError::LinkRefused))
        ));
    }

    #[test]
    fn reads_registry() {
        let fake = setup();
        let roots = roots();
        let sys = Sys {
            fs: &fake,
            reg: &fake,
            clock: &fake,
            roots: &roots,
        };
        let key = HkcuKey::new(r"Software\WinRice-Test").expect("valid");
        fake.add_key_all(&key);
        let v = RegValue {
            kind: RegKind::Dword,
            data: vec![1, 0, 0, 0],
        };
        fake.set_value(&key, "On", &v).expect("set");

        assert_eq!(
            read_state(sys, &k(r"regkey:HKCU\Software\WinRice-Test")).expect("read"),
            ResourceState::RegKey
        );
        assert_eq!(
            read_state(sys, &k(r"regkey:HKCU\Software\WinRice-Test\Sub")).expect("read"),
            ResourceState::Absent
        );
        assert_eq!(
            read_state(sys, &k(r"regval:HKCU\Software\WinRice-Test|on")).expect("read"),
            ResourceState::RegValue(v)
        );
        assert_eq!(
            read_state(sys, &k(r"regval:HKCU\Software\WinRice-Test|Off")).expect("read"),
            ResourceState::Absent
        );
        assert_eq!(
            read_state(sys, &k(r"regval:HKCU\Software\Missing|X")).expect("read"),
            ResourceState::Absent,
            "a missing key holds no values"
        );
    }

    #[test]
    fn a_held_file_is_retried_then_read() {
        let fake = setup();
        let roots = roots();
        let sys = Sys {
            fs: &fake,
            reg: &fake,
            clock: &fake,
            roots: &roots,
        };
        fake.put_file(r"C:\u\roaming\yasb\config.yaml", b"a");
        fake.inject(
            r"C:\U\ROAMING\YASB\CONFIG.YAML",
            FaultOn::Any,
            SysError::SharingViolation,
            Some(2),
        );
        let key = k(r"file:{RoamingAppData}\yasb\config.yaml");
        // The read fails twice, waits, then succeeds.
        let o = observe(sys, &key).expect("read after retrying");
        assert_eq!(o.content.as_deref(), Some(&b"a"[..]));
        assert!(fake.slept() > std::time::Duration::ZERO, "it waited");

        // Held for good: the budget runs out and the error says why.
        let _held = fake
            .hold(std::path::Path::new(r"C:\u\roaming\yasb\config.yaml"))
            .expect("hold");
        assert!(matches!(
            observe(sys, &key),
            Err(EngineError::Sys(SysError::SharingViolation))
        ));
    }

    #[test]
    fn capture_saves_content_first() {
        let fake = setup();
        let roots = roots();
        let sys = Sys {
            fs: &fake,
            reg: &fake,
            clock: &fake,
            roots: &roots,
        };
        fake.put_file(r"C:\u\roaming\yasb\config.yaml", b"bar: 1");
        let store = BlobStore::open(&fake, &fake, &PathBuf::from(r"C:\u\local\state\store"))
            .expect("store");
        let keys = [
            k(r"file:{RoamingAppData}\yasb\config.yaml"),
            k(r"dir:{RoamingAppData}\yasb"),
            k(r"file:{RoamingAppData}\yasb\styles.css"),
        ];
        let snap = capture(sys, &store, &keys).expect("capture");
        assert_eq!(snap.len(), 3);
        let ResourceState::File { hash, .. } = snap[&keys[0]] else {
            panic!("a file");
        };
        assert_eq!(store.get(&hash).expect("stored"), b"bar: 1");
        assert_eq!(snap[&keys[2]], ResourceState::Absent);
    }

    /// A key is removed only when every subkey in it goes too; a subkey the
    /// target doesn't remove keeps it (kills the baseline's missed mutants
    /// in `foreign_entries`).
    #[test]
    fn a_key_with_a_subkey_that_stays_is_kept() {
        let fake = setup();
        let roots = roots();
        let sys = Sys {
            fs: &fake,
            reg: &fake,
            clock: &fake,
            roots: &roots,
        };
        let base = r"Software\WinRice-Test\K";
        fake.add_key_all(&HkcuKey::new(&format!(r"{base}\Goes")).expect("key"));
        fake.add_key_all(&HkcuKey::new(&format!(r"{base}\Stays")).expect("key"));
        let key = k(&format!(r"regkey:HKCU\{base}"));
        let goes = k(&format!(r"regkey:HKCU\{base}\Goes"));
        let stays = k(&format!(r"regkey:HKCU\{base}\Stays"));
        let current: Snapshot = [
            (key.clone(), ResourceState::RegKey),
            (goes.clone(), ResourceState::RegKey),
            (stays.clone(), ResourceState::RegKey),
        ]
        .into();
        // Only `Goes` and the key itself are removed.
        let mut target: Snapshot = [
            (key.clone(), ResourceState::Absent),
            (goes.clone(), ResourceState::Absent),
        ]
        .into();
        let kept = keep_occupied(sys, &current, &mut target).expect("keep");
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].key, key);
        assert_eq!(kept[0].foreign, ["Stays"]);
        assert_eq!(target[&key], ResourceState::RegKey);
        // Both subkeys removed: nothing is kept.
        let mut target: Snapshot = [
            (key.clone(), ResourceState::Absent),
            (goes, ResourceState::Absent),
            (stays, ResourceState::Absent),
        ]
        .into();
        assert!(
            keep_occupied(sys, &current, &mut target)
                .expect("keep")
                .is_empty()
        );
    }

    #[test]
    fn file_size_limit_holds_at_its_exact_value() {
        let fake = setup();
        let roots = roots();
        let sys = Sys {
            fs: &fake,
            reg: &fake,
            clock: &fake,
            roots: &roots,
        };
        let key = k(r"file:{RoamingAppData}\yasb\big.png");
        fake.put_file(r"C:\u\roaming\yasb\big.png", &vec![1; MAX_BLOB as usize]);
        assert!(observe(sys, &key).is_ok());
        fake.put_file(
            r"C:\u\roaming\yasb\big.png",
            &vec![1; MAX_BLOB as usize + 1],
        );
        assert!(matches!(
            observe(sys, &key),
            Err(EngineError::TooLarge { .. })
        ));
    }
}
