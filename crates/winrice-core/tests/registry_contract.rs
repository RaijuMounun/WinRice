//! One contract for every `Registry`: the same checks run against the fake
//! system and, on Windows, the real HKCU under `Software\WinRice-Test`
//! (review finding 6). See `fs_contract.rs` for why.

use winrice_core::sys::fake::FakeSystem;
use winrice_core::sys::{HkcuKey, RegKind, RegValue, Registry, SysError};

/// A registry plus an empty key the check may use.
trait Backend {
    fn reg(&self) -> &dyn Registry;
    fn root(&self) -> &HkcuKey;
}

struct Fake {
    sys: FakeSystem,
    root: HkcuKey,
}

impl Fake {
    fn new() -> Self {
        let sys = FakeSystem::new();
        let root = HkcuKey::new(r"Software\WinRice-Test\contract").expect("key");
        sys.add_key_all(&root);
        Self { sys, root }
    }
}

impl Backend for Fake {
    fn reg(&self) -> &dyn Registry {
        &self.sys
    }
    fn root(&self) -> &HkcuKey {
        &self.root
    }
}

#[cfg(windows)]
struct Real {
    root: HkcuKey,
}

#[cfg(windows)]
impl Real {
    fn new(name: &str) -> Self {
        use winrice_core::sys::win32::WinRegistry;
        let base = HkcuKey::new(r"Software\WinRice-Test").expect("key");
        let root = base
            .join(&format!("contract-{name}-{}", std::process::id()))
            .expect("key");
        Self::cleanup(&root);
        // Tests run in parallel and each deletes the shared parent when it is
        // empty, so the parent can vanish between the two creates: retry.
        for _ in 0..20 {
            let _ = WinRegistry.create_key(&base);
            match WinRegistry.create_key(&root) {
                Ok(()) => return Self { root },
                Err(SysError::NotFound) => continue,
                Err(e) => panic!("create test key: {e}"),
            }
        }
        panic!("could not create the test key")
    }

    fn cleanup(key: &HkcuKey) {
        let _ = std::process::Command::new("reg")
            .args(["delete", &key.to_string(), "/f"])
            .output();
    }
}

#[cfg(windows)]
impl Drop for Real {
    fn drop(&mut self) {
        use winrice_core::sys::win32::WinRegistry;
        Self::cleanup(&self.root);
        if let Some(base) = self.root.parent() {
            let _ = WinRegistry.delete_key(&base);
        }
    }
}

#[cfg(windows)]
impl Backend for Real {
    fn reg(&self) -> &dyn Registry {
        &winrice_core::sys::win32::WinRegistry
    }
    fn root(&self) -> &HkcuKey {
        &self.root
    }
}

fn utf16z(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

// ---- the contract ----

fn keys(b: &dyn Backend) {
    let (reg, root) = (b.reg(), b.root());
    let k = root.join("Theme").expect("key");
    reg.create_key(&k).expect("create");
    assert_eq!(reg.create_key(&k), Err(SysError::AlreadyExists));
    assert_eq!(reg.key_exists(&root.join("THEME").expect("key")), Ok(true));
    assert_eq!(
        reg.create_key(&root.join(r"missing\child").expect("key")),
        Err(SysError::NotFound),
        "parent must exist"
    );

    let child = k.join("Child").expect("key");
    reg.create_key(&child).expect("create child");
    assert_eq!(reg.delete_key(&k), Err(SysError::NotEmpty), "has a subkey");
    reg.delete_key(&child).expect("delete child");

    let v = RegValue {
        kind: RegKind::Dword,
        data: 1u32.to_le_bytes().to_vec(),
    };
    reg.set_value(&k, "x", &v).expect("set");
    assert_eq!(reg.delete_key(&k), Err(SysError::NotEmpty), "has a value");
    reg.delete_value(&k, "x").expect("delete value");
    reg.delete_key(&k).expect("delete");
    assert_eq!(reg.key_exists(&k), Ok(false));
    assert_eq!(reg.delete_key(&k), Err(SysError::NotFound));
}

fn values_are_stored_exactly(b: &dyn Backend) {
    let (reg, root) = (b.reg(), b.root());
    let cases = [
        ("sz", RegKind::Sz, utf16z("yasb.exe")),
        ("expand", RegKind::ExpandSz, utf16z(r"%LOCALAPPDATA%\x")),
        ("unterminated", RegKind::Sz, vec![b'x', 0]),
        ("empty", RegKind::Binary, vec![]),
        ("qword", RegKind::Qword, 9u64.to_le_bytes().to_vec()),
        ("", RegKind::Sz, utf16z("default value")),
    ];
    // Several rounds: the old RegSetValueExW path failed about one in four.
    for _ in 0..8 {
        for (name, kind, data) in &cases {
            let v = RegValue {
                kind: *kind,
                data: data.clone(),
            };
            reg.set_value(root, name, &v).expect("set");
            assert_eq!(reg.get_value(root, name), Ok(Some(v)), "{name:?}");
        }
    }
}

fn value_names_ignore_case(b: &dyn Backend) {
    let (reg, root) = (b.reg(), b.root());
    let v = RegValue {
        kind: RegKind::Binary,
        data: vec![1],
    };
    reg.set_value(root, "Accent", &v).expect("set");
    assert_eq!(reg.get_value(root, "ACCENT"), Ok(Some(v)));
    assert_eq!(reg.get_value(root, "Accent2"), Ok(None));
    reg.delete_value(root, "accent").expect("delete");
    assert_eq!(reg.delete_value(root, "accent"), Err(SysError::NotFound));
}

fn missing_keys(b: &dyn Backend) {
    let (reg, root) = (b.reg(), b.root());
    let gone = root.join("gone").expect("key");
    assert_eq!(reg.key_exists(&gone), Ok(false));
    assert_eq!(reg.get_value(&gone, "x"), Err(SysError::NotFound));
    assert_eq!(reg.delete_value(&gone, "x"), Err(SysError::NotFound));
}

/// `list_key` names subkeys and values as written, the default value as ""
/// (review finding 6).
fn list_key_names_subkeys_and_values(b: &dyn Backend) {
    let (reg, root) = (b.reg(), b.root());
    assert_eq!(reg.list_key(root), Ok(Default::default()));
    let v = RegValue {
        kind: RegKind::Dword,
        data: vec![1, 0, 0, 0],
    };
    reg.create_key(&root.join("Sub").expect("key"))
        .expect("create");
    reg.create_key(&root.join("Sub").expect("key").join("deep").expect("key"))
        .expect("create");
    reg.set_value(root, "Accent", &v).expect("set");
    reg.set_value(root, "", &v).expect("set default");
    let mut names = reg.list_key(root).expect("list");
    names.values.sort();
    assert_eq!(names.subkeys, vec!["Sub".to_owned()], "direct subkeys only");
    assert_eq!(names.values, vec![String::new(), "Accent".to_owned()]);
    assert_eq!(
        reg.list_key(&root.join("gone").expect("key")),
        Err(SysError::NotFound)
    );
    // Leave the key empty for the backend's cleanup.
    reg.delete_key(&root.join("Sub").expect("key").join("deep").expect("key"))
        .expect("delete");
    reg.delete_key(&root.join("Sub").expect("key"))
        .expect("delete");
}

/// HKCU can be flushed (review finding 11).
fn flush_works(b: &dyn Backend) {
    assert_eq!(b.reg().flush(), Ok(()));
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
                    super::$check(&super::Real::new(stringify!($check)));
                }
            )*
        }
    };
}

contract!(
    keys,
    values_are_stored_exactly,
    value_names_ignore_case,
    missing_keys,
    list_key_names_subkeys_and_values,
    flush_works,
);
