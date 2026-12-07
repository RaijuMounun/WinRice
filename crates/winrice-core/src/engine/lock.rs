//! The state lock: one WinRice at a time (spec 003 §5, §6 step 1).
//!
//! The app and the CLI take `<state>\lock` before they open the database or
//! run recovery, and keep it for the whole run. The file is held open with no
//! sharing, so the operating system releases it when the process ends,
//! crashes included: a stale lock can't block the next start, and nothing has
//! to guess whether its owner is still alive.

use super::{EngineError, EngineResult};
use crate::sys::{Fs, Held, SysError};
use std::path::Path;

/// The lock file's name in the state folder.
pub const LOCK_FILE: &str = "lock";

/// Held while it lives; dropping it lets the next WinRice in.
#[derive(Debug)]
pub struct StateLock<'a> {
    _held: Held<'a>,
}

impl<'a> StateLock<'a> {
    /// Takes the lock in `state_dir`, which must exist. Fails at once with
    /// [`EngineError::Busy`] when another WinRice holds it: waiting would
    /// only hide a second window the user should close.
    pub fn acquire(fs: &'a dyn Fs, state_dir: &Path) -> EngineResult<Self> {
        match fs.hold(&state_dir.join(LOCK_FILE)) {
            Ok(held) => Ok(Self { _held: held }),
            Err(SysError::SharingViolation) => Err(EngineError::Busy),
            Err(e) => Err(e.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::fake::{CrashPoint, FakeSystem};
    use std::path::PathBuf;

    #[test]
    fn one_holder_at_a_time() {
        let fake = FakeSystem::new();
        fake.add_dir_all(r"C:\state");
        let dir = PathBuf::from(r"C:\state");

        let first = StateLock::acquire(&fake, &dir).expect("free");
        assert!(matches!(
            StateLock::acquire(&fake, &dir),
            Err(EngineError::Busy)
        ));
        drop(first);
        let _again = StateLock::acquire(&fake, &dir).expect("free after drop");
    }

    #[test]
    fn a_crash_releases_it() {
        let fake = FakeSystem::new();
        fake.add_dir_all(r"C:\state");
        let dir = PathBuf::from(r"C:\state");

        let stale = StateLock::acquire(&fake, &dir).expect("free");
        // The process dies; its open handle dies with it.
        fake.crash_at(1, CrashPoint::BeforeEffect);
        assert!(matches!(
            StateLock::acquire(&fake, &dir),
            Err(EngineError::Sys(SysError::Crashed))
        ));
        fake.restart();
        let next = StateLock::acquire(&fake, &dir).expect("the dead process let go");
        // The dead process's guard going away must not free the new holder.
        drop(stale);
        assert!(matches!(
            StateLock::acquire(&fake, &dir),
            Err(EngineError::Busy)
        ));
        drop(next);
    }

    #[test]
    fn missing_folder_and_links_are_errors() {
        let fake = FakeSystem::new();
        fake.add_dir_all(r"C:\state");
        assert!(matches!(
            StateLock::acquire(&fake, &PathBuf::from(r"C:\nope")),
            Err(EngineError::Sys(SysError::NotFound))
        ));
        fake.put_link(r"C:\state\lock");
        assert!(matches!(
            StateLock::acquire(&fake, &PathBuf::from(r"C:\state")),
            Err(EngineError::Sys(SysError::LinkRefused))
        ));
    }
}
