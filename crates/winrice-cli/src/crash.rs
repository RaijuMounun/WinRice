//! `--crash-after <n>` (test builds only, feature `crash-test`): the process
//! aborts right after its n-th file or registry call, so crash recovery can
//! be exercised on the real system from the command line (spec 003 §11).
//!
//! It aborts only *after* a call returns, so it can't stop a call halfway
//! (such as a `ReplaceFileW` between its two renames); the fake system's
//! `ReplaceIncomplete` fault covers that case (review finding 17h).

use std::cell::Cell;
use std::path::Path;
use winrice_core::sys::{Fs, Held, HkcuKey, KeyNames, Node, RegValue, Registry, SysResult};

#[derive(Debug)]
pub struct Crashing<'a> {
    pub fs: &'a dyn Fs,
    pub reg: &'a dyn Registry,
    /// Calls left before the abort; `None` never aborts.
    pub left: Cell<Option<u64>>,
}

impl Crashing<'_> {
    fn after<T>(&self, result: T) -> T {
        if let Some(n) = self.left.get() {
            if n <= 1 {
                eprintln!("crash-test: aborting after the planned call");
                std::process::abort();
            }
            self.left.set(Some(n - 1));
        }
        result
    }
}

impl Fs for Crashing<'_> {
    fn node(&self, path: &Path) -> SysResult<Node> {
        self.after(self.fs.node(path))
    }
    fn read(&self, path: &Path) -> SysResult<Vec<u8>> {
        self.after(self.fs.read(path))
    }
    fn write_new(&self, path: &Path, data: &[u8]) -> SysResult<()> {
        self.after(self.fs.write_new(path, data))
    }
    fn replace(&self, from: &Path, to: &Path, backup: &Path) -> SysResult<()> {
        self.after(self.fs.replace(from, to, backup))
    }
    fn remove_file(&self, path: &Path) -> SysResult<()> {
        self.after(self.fs.remove_file(path))
    }
    fn create_dir(&self, path: &Path) -> SysResult<()> {
        self.after(self.fs.create_dir(path))
    }
    fn remove_dir(&self, path: &Path) -> SysResult<()> {
        self.after(self.fs.remove_dir(path))
    }
    fn list_dir(&self, path: &Path) -> SysResult<Vec<String>> {
        self.after(self.fs.list_dir(path))
    }
    fn flush_dir(&self, path: &Path) -> SysResult<()> {
        self.after(self.fs.flush_dir(path))
    }
    fn hold(&self, path: &Path) -> SysResult<Held<'_>> {
        // Taking the state lock is not counted: a crash before it proves nothing.
        self.fs.hold(path)
    }
}

impl Registry for Crashing<'_> {
    fn key_exists(&self, key: &HkcuKey) -> SysResult<bool> {
        self.after(self.reg.key_exists(key))
    }
    fn create_key(&self, key: &HkcuKey) -> SysResult<()> {
        self.after(self.reg.create_key(key))
    }
    fn delete_key(&self, key: &HkcuKey) -> SysResult<()> {
        self.after(self.reg.delete_key(key))
    }
    fn get_value(&self, key: &HkcuKey, name: &str) -> SysResult<Option<RegValue>> {
        self.after(self.reg.get_value(key, name))
    }
    fn set_value(&self, key: &HkcuKey, name: &str, value: &RegValue) -> SysResult<()> {
        self.after(self.reg.set_value(key, name, value))
    }
    fn delete_value(&self, key: &HkcuKey, name: &str) -> SysResult<()> {
        self.after(self.reg.delete_value(key, name))
    }
    fn flush(&self) -> SysResult<()> {
        self.after(self.reg.flush())
    }
    fn list_key(&self, key: &HkcuKey) -> SysResult<KeyNames> {
        self.after(self.reg.list_key(key))
    }
}
