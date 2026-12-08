//! The desired-state file of `winrice plan` (spec 003 §11).
//!
//! ```json
//! { "resources": [
//!   { "key": "dir:{RoamingAppData}\\yasb" },
//!   { "key": "file:{RoamingAppData}\\yasb\\config.yaml", "from": "files/config.yaml" },
//!   { "key": "file:{RoamingAppData}\\yasb\\old.css", "absent": true },
//!   { "key": "regkey:HKCU\\Software\\WinRice-Test\\Run" },
//!   { "key": "regval:HKCU\\Software\\WinRice-Test\\Run|YASB", "type": "sz", "value": "yasb.exe" }
//! ] }
//! ```
//!
//! `from` is relative to the desired-state file. Value data by type: `sz`,
//! `expand_sz`: a string (stored as UTF-16 with its terminating NUL);
//! `multi_sz`: an array of strings; `dword`, `qword`: a number; `binary`: a
//! hex string.

use serde::Deserialize;
use std::path::Path;
use winrice_core::engine::plan::Snapshot;
use winrice_core::engine::resource::{KeyKind, ResourceKey, ResourceState};
use winrice_core::engine::store::BlobStore;
use winrice_core::sys::{RegKind, RegValue};

/// Only this registry subtree may be touched in M1 (spec 003 §9).
pub const TEST_REG_ROOT: &str = r"Software\WinRice-Test";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    resources: Vec<Resource>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Resource {
    key: String,
    #[serde(default)]
    absent: bool,
    from: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    value: Option<serde_json::Value>,
}

/// Reads the file and returns the target snapshot. File contents are put
/// into the store, so the snapshot can be applied later.
pub fn load(path: &Path, store: &BlobStore<'_>) -> Result<Snapshot, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let file: File = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let base = path.parent().unwrap_or(Path::new("."));
    let mut target = Snapshot::new();
    for r in file.resources {
        let key = ResourceKey::parse(&r.key).map_err(|e| e.to_string())?;
        if let Some(k) = key.hkcu_key() {
            let under = k.as_str() == TEST_REG_ROOT
                || k.as_str()
                    .to_ascii_lowercase()
                    .starts_with(&format!("{}\\", TEST_REG_ROOT.to_ascii_lowercase()));
            if !under {
                return Err(format!(
                    "{key}: only HKCU\\{TEST_REG_ROOT} may be used in M1"
                ));
            }
        }
        let state = if r.absent {
            ResourceState::Absent
        } else {
            match key.kind() {
                KeyKind::Dir => ResourceState::Dir,
                KeyKind::RegKey => ResourceState::RegKey,
                KeyKind::File => {
                    let from = r.from.as_deref().ok_or(format!("{key}: needs \"from\""))?;
                    let data = std::fs::read(base.join(from))
                        .map_err(|e| format!("{key}: {from}: {e}"))?;
                    let hash = store.put(&data).map_err(|e| e.to_string())?;
                    ResourceState::File {
                        hash,
                        size: data.len() as u64,
                    }
                }
                KeyKind::RegValue => ResourceState::RegValue(reg_value(&key, &r)?),
            }
        };
        if target.insert(key.clone(), state).is_some() {
            return Err(format!("{key} is listed twice"));
        }
    }
    Ok(target)
}

fn utf16z(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn reg_value(key: &ResourceKey, r: &Resource) -> Result<RegValue, String> {
    let bad = |what: &str| format!("{key}: {what}");
    let value = r.value.as_ref().ok_or_else(|| bad("needs \"value\""))?;
    let kind = r.kind.as_deref().ok_or_else(|| bad("needs \"type\""))?;
    let (kind, data) = match kind {
        "sz" | "expand_sz" => {
            let s = value
                .as_str()
                .ok_or_else(|| bad("value must be a string"))?;
            let k = if kind == "sz" {
                RegKind::Sz
            } else {
                RegKind::ExpandSz
            };
            (k, utf16z(s))
        }
        "multi_sz" => {
            let items = value
                .as_array()
                .ok_or_else(|| bad("value must be an array of strings"))?;
            let mut data = Vec::new();
            for item in items {
                let s = item.as_str().ok_or_else(|| bad("value must be strings"))?;
                if s.is_empty() {
                    return Err(bad("empty strings can't be stored in multi_sz"));
                }
                data.extend(utf16z(s));
            }
            data.extend([0, 0]);
            (RegKind::MultiSz, data)
        }
        "dword" => {
            let n = value
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .ok_or_else(|| bad("value must be a number up to 4294967295"))?;
            (RegKind::Dword, n.to_le_bytes().to_vec())
        }
        "qword" => {
            let n = value
                .as_u64()
                .ok_or_else(|| bad("value must be a number"))?;
            (RegKind::Qword, n.to_le_bytes().to_vec())
        }
        "binary" => {
            let hex = value
                .as_str()
                .ok_or_else(|| bad("value must be a hex string"))?;
            if !hex.is_ascii() || hex.len() % 2 != 0 {
                return Err(bad("hex string of odd length"));
            }
            let data = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
                .collect::<Result<Vec<u8>, _>>()
                .map_err(|_| bad("not a hex string"))?;
            (RegKind::Binary, data)
        }
        other => return Err(bad(&format!("unknown type {other:?}"))),
    };
    Ok(RegValue { kind, data })
}
