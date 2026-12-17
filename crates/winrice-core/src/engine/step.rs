//! Running one step on the system (spec 003 §4): compare-and-swap check,
//! act, then verify.
//!
//! Every step is safe to run again: when the resource already holds the
//! step's `after`, it counts as done without acting. That is what lets a
//! transaction be rolled back, or a crashed one recovered, by reading the
//! system instead of trusting what the journal last recorded.

use super::hash::Hash;
use super::observe::{Sys, read_state};
use super::plan::{Step, StepKind};
use super::resource::{KeyKind, ResourceKey, ResourceState};
use super::store::BlobStore;
use super::{EngineError, EngineResult};
use crate::sys::retry::{RetryPolicy, with_retry};
use crate::sys::{HkcuKey, Node, SysError};
use std::path::{Path, PathBuf};

/// Which run of a step a temp name belongs to: the step itself or its
/// inverse during a rollback. Both can leave files behind in a crash, so
/// both names are known in advance and cleaned up by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    Forward,
    Undo,
}

/// The temp and backup file names of a file step (spec 003 §4):
/// `.<name>.wr-<txn>-<idx>.tmp` and `.old`, in the target's folder. The undo
/// pass adds `u` after the index.
pub fn temp_names(target: &Path, txn: i64, idx: usize, pass: Pass) -> (PathBuf, PathBuf) {
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tag = match pass {
        Pass::Forward => format!("{txn}-{idx}"),
        Pass::Undo => format!("{txn}-{idx}u"),
    };
    let dir = target.parent().unwrap_or(Path::new(""));
    (
        dir.join(format!(".{name}.wr-{tag}.tmp")),
        dir.join(format!(".{name}.wr-{tag}.old")),
    )
}

/// What the resource held when a step refused to run.
fn conflict(key: &ResourceKey, expected: &ResourceState, found: String) -> EngineError {
    EngineError::Conflict {
        key: key.to_string(),
        expected: expected.to_db(),
        found,
    }
}

/// The current state, with something foreign reported as a conflict.
fn current(
    sys: Sys<'_>,
    key: &ResourceKey,
    expected: &ResourceState,
) -> EngineResult<ResourceState> {
    match read_state(sys, key) {
        Err(EngineError::Foreign { found, .. }) => Err(conflict(key, expected, found)),
        other => other,
    }
}

/// Runs `step` as part of transaction `txn`, step number `idx`.
///
/// - The resource holds `after`: nothing to do (a replay).
/// - It holds `before`: act, then read it again and check it holds `after`.
/// - Anything else: [`EngineError::Conflict`]; nothing is changed.
///
/// File content comes from the store, so every `File` state of a step must
/// be stored before the step runs (spec 003 §5.2).
pub fn run(
    sys: Sys<'_>,
    store: &BlobStore<'_>,
    step: &Step,
    txn: i64,
    idx: usize,
    pass: Pass,
) -> EngineResult<()> {
    let now = current(sys, &step.key, &step.before)?;
    if now == step.after {
        return Ok(());
    }
    if now != step.before {
        return Err(conflict(&step.key, &step.before, now.to_db()));
    }
    act(sys, store, step, txn, idx, pass)?;
    let now = current(sys, &step.key, &step.after)?;
    if now != step.after {
        return Err(EngineError::VerifyFailed {
            key: step.key.to_string(),
            expected: step.after.to_db(),
            found: now.to_db(),
        });
    }
    if step.kind == StepKind::WriteFile {
        // Verified: the old content is in the store, the backup isn't needed.
        // One still held open (a virus scanner) doesn't undo a good write:
        // it is deleted with the transaction's other temp files, or from
        // the app ledger at a later start (spec 003 §7, review finding 7).
        let (_, backup) = temp_names(&path_of(sys, &step.key)?, txn, idx, pass);
        if let Err(e @ EngineError::Sys(SysError::Crashed)) = remove_if_present(sys, &backup) {
            return Err(e);
        }
    }
    Ok(())
}

/// Deletes the temp and backup files a step and its undo may have left.
/// Their content is never needed: new content and old content are both in
/// the store. A missing folder means there is nothing to delete.
/// Only `file:` keys have any.
pub fn clean_temps(sys: Sys<'_>, key: &ResourceKey, txn: i64, idx: usize) -> EngineResult<()> {
    if key.kind() != KeyKind::File {
        return Ok(());
    }
    let path = match path_of(sys, key) {
        Ok(p) => p,
        // A link on the way: no step could have written there either.
        Err(EngineError::Sys(SysError::LinkRefused)) => return Ok(()),
        Err(e) => return Err(e),
    };
    for pass in [Pass::Forward, Pass::Undo] {
        let (temp, backup) = temp_names(&path, txn, idx, pass);
        remove_if_present(sys, &temp)?;
        remove_if_present(sys, &backup)?;
    }
    Ok(())
}

fn path_of(sys: Sys<'_>, key: &ResourceKey) -> EngineResult<PathBuf> {
    let vpath = key
        .path()
        .ok_or_else(|| EngineError::BadState(format!("{key} has no path")))?;
    Ok(sys.roots.resolve(sys.fs, vpath)?)
}

fn reg_key(key: &ResourceKey) -> EngineResult<&HkcuKey> {
    key.hkcu_key()
        .ok_or_else(|| EngineError::BadState(format!("{key} has no registry key")))
}

fn retry<T>(sys: Sys<'_>, op: impl FnMut() -> crate::sys::SysResult<T>) -> EngineResult<T> {
    Ok(with_retry(sys.clock, &RetryPolicy::default(), op)?)
}

fn remove_if_present(sys: Sys<'_>, path: &Path) -> EngineResult<()> {
    match retry(sys, || sys.fs.remove_file(path)) {
        Ok(()) | Err(EngineError::Sys(SysError::NotFound)) => Ok(()),
        Err(e) => Err(e),
    }
}

fn act(
    sys: Sys<'_>,
    store: &BlobStore<'_>,
    step: &Step,
    txn: i64,
    idx: usize,
    pass: Pass,
) -> EngineResult<()> {
    match step.kind {
        StepKind::CreateDir => Ok(sys.fs.create_dir(&path_of(sys, &step.key)?)?),
        StepKind::RemoveDir => {
            let path = path_of(sys, &step.key)?;
            retry(sys, || sys.fs.remove_dir(&path))
        }
        StepKind::WriteFile => write_file(sys, store, step, txn, idx, pass),
        StepKind::DeleteFile => {
            let path = path_of(sys, &step.key)?;
            retry(sys, || sys.fs.remove_file(&path))
        }
        StepKind::CreateRegKey => Ok(sys.reg.create_key(reg_key(&step.key)?)?),
        StepKind::DeleteRegKey => Ok(sys.reg.delete_key(reg_key(&step.key)?)?),
        StepKind::SetRegValue => {
            let ResourceState::RegValue(v) = &step.after else {
                return Err(EngineError::BadState(format!("{step}: not a value")));
            };
            let name = step.key.value_name().unwrap_or_default();
            Ok(sys.reg.set_value(reg_key(&step.key)?, name, v)?)
        }
        StepKind::DeleteRegValue => {
            let name = step.key.value_name().unwrap_or_default();
            Ok(sys.reg.delete_value(reg_key(&step.key)?, name)?)
        }
    }
}

/// Temp file in the target's folder, flushed, then moved into place
/// (ADR 0003 §6). An existing target is replaced with a backup name.
fn write_file(
    sys: Sys<'_>,
    store: &BlobStore<'_>,
    step: &Step,
    txn: i64,
    idx: usize,
    pass: Pass,
) -> EngineResult<()> {
    let ResourceState::File { hash, .. } = &step.after else {
        return Err(EngineError::BadState(format!("{step}: not a file")));
    };
    let data = store.get(hash)?;
    let path = path_of(sys, &step.key)?;
    let (temp, backup) = temp_names(&path, txn, idx, pass);
    // Left by a crash in an earlier run of this same step: start over.
    remove_if_present(sys, &temp)?;
    remove_if_present(sys, &backup)?;
    sys.fs.write_new(&temp, &data)?;
    match retry(sys, || sys.fs.replace(&temp, &path, &backup)) {
        Ok(()) => Ok(()),
        Err(EngineError::Sys(SysError::ReplaceIncomplete)) => {
            // The target is gone and its old content sits at the backup
            // name. Put `before` back from the store, so the step fails
            // cleanly instead of leaving the file missing.
            let restored = restore_before(sys, store, step, &path, txn, idx, pass);
            remove_if_present(sys, &temp)?;
            restored?;
            Err(SysError::ReplaceIncomplete.into())
        }
        Err(e) => {
            remove_if_present(sys, &temp)?;
            Err(e)
        }
    }
}

/// Finishes a replace a crash cut in half, before temp files are cleaned
/// (spec 003 §4: rollback restores the target from the store).
///
/// `ReplaceFileW` is two renames: target to backup, then temp to target. A
/// crash between them leaves the target missing and its old content at the
/// backup name: `before` for the forward pass, `after` for the undo pass.
/// Such a backup is the evidence; a file the user deleted leaves none and
/// stays deleted. Puts `before` back from the store and returns `true`.
///
/// `status` is the step's journal status, and says which replace may have
/// been cut off: `todo`, its forward replace (or an earlier attempt's undo);
/// `done`, only its undo; `undone`, none, both finished. A backup a finished
/// replace left (held open then) proves nothing (review finding 3,
/// 2026-12-18).
pub fn repair_half_replace(
    sys: Sys<'_>,
    store: &BlobStore<'_>,
    step: &Step,
    txn: i64,
    idx: usize,
    status: &str,
) -> EngineResult<bool> {
    let (forward_possible, undo_possible) = match status {
        "todo" => (true, true),
        "done" => (false, true),
        _ => return Ok(false),
    };
    let (ResourceState::File { hash: before, .. }, ResourceState::File { hash: after, .. }) =
        (&step.before, &step.after)
    else {
        return Ok(false);
    };
    let path = match path_of(sys, &step.key) {
        Ok(p) => p,
        Err(EngineError::Sys(SysError::LinkRefused)) => return Ok(false),
        Err(e) => return Err(e),
    };
    match sys.fs.node(&path) {
        Ok(Node::Absent) => {}
        Ok(_) | Err(SysError::NotFound) => return Ok(false),
        Err(e) => return Err(e.into()),
    }
    let holds = |pass: Pass, hash: &Hash| -> EngineResult<bool> {
        let (_, backup) = temp_names(&path, txn, idx, pass);
        match sys.fs.read(&backup) {
            Ok(data) => Ok(Hash::of(&data) == *hash),
            Err(SysError::NotFound) => Ok(false),
            Err(e) => Err(e.into()),
        }
    };
    let pass = if forward_possible && holds(Pass::Forward, before)? {
        Pass::Forward
    } else if undo_possible && holds(Pass::Undo, after)? {
        Pass::Undo
    } else {
        return Ok(false);
    };
    restore_before(sys, store, step, &path, txn, idx, pass)?;
    Ok(true)
}

/// Writes `before` back after a half-done replace, through the undo pass's
/// temp name (cleaned up by name like the others), then drops the backup
/// the replace of `pass` left (review finding 8).
fn restore_before(
    sys: Sys<'_>,
    store: &BlobStore<'_>,
    step: &Step,
    path: &Path,
    txn: i64,
    idx: usize,
    pass: Pass,
) -> EngineResult<()> {
    let ResourceState::File { hash, .. } = &step.before else {
        return Ok(());
    };
    let data = store.get(hash)?;
    let (rescue, unused_backup) = temp_names(path, txn, idx, Pass::Undo);
    // The half-done replace of `pass` left the old content here.
    let (_, backup) = temp_names(path, txn, idx, pass);
    remove_if_present(sys, &rescue)?;
    sys.fs.write_new(&rescue, &data)?;
    // The target is absent, so this is a plain rename.
    retry(sys, || sys.fs.replace(&rescue, path, &unused_backup))?;
    remove_if_present(sys, &backup)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::observe::observe;
    use crate::engine::resource::Roots;
    use crate::sys::fake::{FakeSystem, FaultOn};
    use crate::sys::{Fs, RegKind, RegValue};

    pub(crate) fn roots() -> Roots {
        Roots {
            profile: PathBuf::from(r"C:\u"),
            roaming_app_data: PathBuf::from(r"C:\u\roaming"),
            local_app_data: PathBuf::from(r"C:\u\local"),
            state: PathBuf::from(r"C:\u\local\state"),
        }
    }

    fn setup() -> FakeSystem {
        let fake = FakeSystem::new();
        fake.add_dir_all(r"C:\u\roaming");
        fake.add_dir_all(r"C:\u\local\state");
        fake.add_key_all(&HkcuKey::new(r"Software\WinRice-Test").expect("valid"));
        fake
    }

    fn k(s: &str) -> ResourceKey {
        ResourceKey::parse(s).expect("valid key")
    }

    fn file(store: &BlobStore<'_>, data: &[u8]) -> ResourceState {
        ResourceState::File {
            hash: store.put(data).expect("put"),
            size: data.len() as u64,
        }
    }

    fn dword(n: u32) -> ResourceState {
        ResourceState::RegValue(RegValue {
            kind: RegKind::Dword,
            data: n.to_le_bytes().to_vec(),
        })
    }

    /// Every kind: run, replay, inverse, inverse replay, and a refused CAS.
    #[test]
    fn every_kind_runs_undoes_replays_and_refuses() {
        let fake = setup();
        let roots = roots();
        let sys = Sys {
            fs: &fake,
            reg: &fake,
            clock: &fake,
            roots: &roots,
        };
        let store =
            BlobStore::open(&fake, &fake, Path::new(r"C:\u\local\state\store")).expect("store");
        fake.put_file(r"C:\u\roaming\old.txt", b"old");
        let cases: Vec<(ResourceKey, ResourceState, ResourceState)> = vec![
            (
                k(r"dir:{RoamingAppData}\d"),
                ResourceState::Absent,
                ResourceState::Dir,
            ),
            (
                k(r"file:{RoamingAppData}\new.txt"),
                ResourceState::Absent,
                file(&store, b"new"),
            ),
            (
                k(r"file:{RoamingAppData}\old.txt"),
                file(&store, b"old"),
                file(&store, b"changed"),
            ),
            (
                k(r"regkey:HKCU\Software\WinRice-Test\K"),
                ResourceState::Absent,
                ResourceState::RegKey,
            ),
            (
                k(r"regval:HKCU\Software\WinRice-Test|V"),
                ResourceState::Absent,
                dword(1),
            ),
        ];
        for (i, (key, before, after)) in cases.into_iter().enumerate() {
            let step = Step::between(&key, &before, &after)
                .expect("valid")
                .expect("a change");
            let start = fake.snapshot();
            run(sys, &store, &step, 1, i, Pass::Forward).expect("run");
            assert_eq!(read_state(sys, &key).expect("read"), after, "{step}");
            let done = fake.snapshot();
            run(sys, &store, &step, 1, i, Pass::Forward).expect("replay");
            assert_eq!(fake.snapshot(), done, "replay changes nothing: {step}");

            let inverse = step.inverse();
            run(sys, &store, &inverse, 1, i, Pass::Undo).expect("undo");
            run(sys, &store, &inverse, 1, i, Pass::Undo).expect("undo replay");
            assert_eq!(fake.snapshot(), start, "undone exactly: {step}");
        }
    }

    #[test]
    fn a_changed_resource_is_a_conflict() {
        let fake = setup();
        let roots = roots();
        let sys = Sys {
            fs: &fake,
            reg: &fake,
            clock: &fake,
            roots: &roots,
        };
        let store =
            BlobStore::open(&fake, &fake, Path::new(r"C:\u\local\state\store")).expect("store");
        let key = k(r"file:{RoamingAppData}\c.txt");
        let step = Step::between(&key, &file(&store, b"a"), &file(&store, b"b"))
            .expect("valid")
            .expect("a change");
        fake.put_file(r"C:\u\roaming\c.txt", b"someone else");
        let before = fake.snapshot();
        assert!(matches!(
            run(sys, &store, &step, 1, 0, Pass::Forward),
            Err(EngineError::Conflict { .. })
        ));
        assert_eq!(fake.snapshot(), before, "nothing changed");

        // Something foreign under the key is a conflict too.
        fake.remove_file(Path::new(r"C:\u\roaming\c.txt"))
            .expect("remove");
        fake.add_dir_all(r"C:\u\roaming\c.txt");
        assert!(matches!(
            run(sys, &store, &step, 1, 0, Pass::Forward),
            Err(EngineError::Conflict { .. })
        ));
    }

    #[test]
    fn a_failed_write_leaves_no_temp_file() {
        let fake = setup();
        let roots = roots();
        let sys = Sys {
            fs: &fake,
            reg: &fake,
            clock: &fake,
            roots: &roots,
        };
        let store =
            BlobStore::open(&fake, &fake, Path::new(r"C:\u\local\state\store")).expect("store");
        fake.put_file(r"C:\u\roaming\f.txt", b"a");
        let step = Step::between(
            &k(r"file:{RoamingAppData}\f.txt"),
            &file(&store, b"a"),
            &file(&store, b"b"),
        )
        .expect("valid")
        .expect("a change");
        let before = fake.snapshot();
        fake.inject(
            r"C:\U\ROAMING\F.TXT",
            FaultOn::Write,
            SysError::AccessDenied,
            None,
        );
        assert!(run(sys, &store, &step, 7, 0, Pass::Forward).is_err());
        assert_eq!(fake.snapshot(), before);
    }

    #[test]
    fn a_half_done_replace_puts_the_old_file_back() {
        let fake = setup();
        let roots = roots();
        let sys = Sys {
            fs: &fake,
            reg: &fake,
            clock: &fake,
            roots: &roots,
        };
        let store =
            BlobStore::open(&fake, &fake, Path::new(r"C:\u\local\state\store")).expect("store");
        fake.put_file(r"C:\u\roaming\f.txt", b"a");
        let key = k(r"file:{RoamingAppData}\f.txt");
        let step = Step::between(&key, &file(&store, b"a"), &file(&store, b"b"))
            .expect("valid")
            .expect("a change");
        let before = fake.snapshot();
        fake.inject(
            r"C:\U\ROAMING\F.TXT",
            FaultOn::Write,
            SysError::ReplaceIncomplete,
            Some(1),
        );
        assert!(matches!(
            run(sys, &store, &step, 7, 0, Pass::Forward),
            Err(EngineError::Sys(SysError::ReplaceIncomplete))
        ));
        assert_eq!(fake.snapshot(), before, "old content back, no leftovers");
        assert_eq!(
            observe(sys, &key).expect("read").content.as_deref(),
            Some(&b"a"[..])
        );
    }

    #[test]
    fn temp_names_follow_the_spec() {
        // Joined, so the test means the same with Linux separators (CI).
        let dir = Path::new("x");
        let target = dir.join("config.yaml");
        let (t, b) = temp_names(&target, 12, 3, Pass::Forward);
        assert_eq!(t, dir.join(".config.yaml.wr-12-3.tmp"));
        assert_eq!(b, dir.join(".config.yaml.wr-12-3.old"));
        let (t, _) = temp_names(&target, 12, 3, Pass::Undo);
        assert_eq!(t, dir.join(".config.yaml.wr-12-3u.tmp"));
    }
}
