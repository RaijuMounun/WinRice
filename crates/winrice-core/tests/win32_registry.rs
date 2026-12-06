//! ADR 0009 level 5: the real registry, only under HKCU\Software\WinRice-Test
//! (spec 003 §9). Each test uses its own subkey and deletes it afterwards.
#![cfg(windows)]

use std::process::Command;
use winrice_core::sys::win32::WinRegistry;
use winrice_core::sys::{HkcuKey, RegKind, RegValue, Registry, SysError};

/// A fresh test key, removed with everything under it when dropped.
struct TestKey(HkcuKey);

impl TestKey {
    fn new(name: &str) -> Self {
        let base = HkcuKey::new(r"Software\WinRice-Test").expect("key");
        let key = base
            .join(&format!("{name}-{}", std::process::id()))
            .expect("key");
        Self::cleanup(&key);
        // Tests run in parallel and each one deletes the shared parent when it
        // is empty, so the parent can vanish between the two creates: retry.
        for _ in 0..20 {
            let _ = WinRegistry.create_key(&base);
            match WinRegistry.create_key(&key) {
                Ok(()) => return Self(key),
                Err(SysError::NotFound) => continue,
                Err(e) => panic!("create test key: {e}"),
            }
        }
        panic!("could not create the test key")
    }

    fn cleanup(key: &HkcuKey) {
        let _ = Command::new("reg")
            .args(["delete", &key.to_string(), "/f"])
            .output();
    }
}

impl Drop for TestKey {
    fn drop(&mut self) {
        Self::cleanup(&self.0);
        // Remove the shared parent too once the last test is done with it.
        if let Some(base) = self.0.parent() {
            let _ = WinRegistry.delete_key(&base);
        }
    }
}

fn utf16z(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

#[test]
fn values_round_trip_raw() {
    let t = TestKey::new("values");
    let cases = [
        ("sz", RegKind::Sz, utf16z("yasb.exe")),
        ("expand", RegKind::ExpandSz, utf16z(r"%LOCALAPPDATA%\x")),
        (
            "multi",
            RegKind::MultiSz,
            [utf16z("a"), utf16z("b"), vec![0, 0]].concat(),
        ),
        ("dword", RegKind::Dword, 7u32.to_le_bytes().to_vec()),
        ("qword", RegKind::Qword, 9u64.to_le_bytes().to_vec()),
        ("bin", RegKind::Binary, vec![1, 2, 3]),
        ("empty", RegKind::Binary, vec![]),
        // Not NUL-terminated: stored and read back exactly as given.
        ("raw", RegKind::Sz, vec![b'x', 0]),
        ("", RegKind::Sz, utf16z("default value")),
    ];
    for (name, kind, data) in &cases {
        let v = RegValue {
            kind: *kind,
            data: data.clone(),
        };
        WinRegistry.set_value(&t.0, name, &v).expect("set");
        assert_eq!(WinRegistry.get_value(&t.0, name), Ok(Some(v)), "{name}");
    }
    let expand = WinRegistry
        .get_value(&t.0, "expand")
        .expect("get")
        .expect("present");
    assert_eq!(expand.data, utf16z(r"%LOCALAPPDATA%\x"), "never expanded");
}

#[test]
fn missing_value_and_key() {
    let t = TestKey::new("missing");
    assert_eq!(WinRegistry.get_value(&t.0, "nope"), Ok(None));
    assert_eq!(
        WinRegistry.delete_value(&t.0, "nope"),
        Err(SysError::NotFound)
    );
    let gone = t.0.join("gone").expect("key");
    assert_eq!(WinRegistry.key_exists(&gone), Ok(false));
    assert_eq!(WinRegistry.get_value(&gone, "x"), Err(SysError::NotFound));
}

#[test]
fn keys_one_level_and_only_empty_deletes() {
    let t = TestKey::new("keys");
    let a = t.0.join("A").expect("key");
    let ab = a.join("B").expect("key");
    assert_eq!(
        WinRegistry.create_key(&ab),
        Err(SysError::NotFound),
        "parent first"
    );
    WinRegistry.create_key(&a).expect("create A");
    assert_eq!(WinRegistry.create_key(&a), Err(SysError::AlreadyExists));
    WinRegistry.create_key(&ab).expect("create B");

    assert_eq!(
        WinRegistry.delete_key(&a),
        Err(SysError::NotEmpty),
        "has a subkey"
    );
    WinRegistry.delete_key(&ab).expect("delete B");
    let v = RegValue {
        kind: RegKind::Dword,
        data: 1u32.to_le_bytes().to_vec(),
    };
    WinRegistry.set_value(&a, "v", &v).expect("set");
    assert_eq!(
        WinRegistry.delete_key(&a),
        Err(SysError::NotEmpty),
        "has a value"
    );
    WinRegistry.delete_value(&a, "v").expect("delete value");
    WinRegistry.delete_key(&a).expect("delete A");
    assert_eq!(WinRegistry.key_exists(&a), Ok(false));
}
