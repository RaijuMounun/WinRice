//! Fixtures git can't store on Windows (spec 004 §10.3): links, device
//! names, case-only collisions, very large or very many files. Built in
//! memory, with the same expected format as `expected.json`.

use serde_json::{Value, json};
use winrice_core::pack::{Entry, EntryKind, PackTree};

pub struct Generated {
    pub name: &'static str,
    pub tree: PackTree,
    pub expected: Value,
}

const MANIFEST: &str = r#"{ "schema_version": 1, "version": "1.0.0", "name": { "en": "Fixture" }, "license": "MIT",
  "components": [ { "id": "bar", "slot": "yasb", "name": { "en": "Bar" }, "tool": { "name": "yasb", "version": ">=2.0.0, <3.0.0" }, "path": "components/bar" } ] }"#;
const CONFIG: &str = "bars:\n  main:\n    widgets:\n      left: [\"clock\"]\nwidgets:\n  clock:\n    type: \"yasb.clock.ClockWidget\"\n    options:\n      label: \"{%H:%M}\"\n";
const STYLES: &str = ".yasb-bar { background: #1e1e2e; }\n";

fn file(path: &str, bytes: impl Into<Vec<u8>>) -> Entry {
    Entry {
        path: path.to_owned(),
        kind: EntryKind::File,
        bytes: bytes.into(),
    }
}

fn entry(path: &str, kind: EntryKind) -> Entry {
    Entry {
        path: path.to_owned(),
        kind,
        bytes: Vec::new(),
    }
}

/// A valid one-bar pack plus `extra` entries.
fn pack(extra: Vec<Entry>) -> PackTree {
    let mut entries = vec![
        file("winrice.json", MANIFEST),
        entry("components", EntryKind::Dir),
        entry("components/bar", EntryKind::Dir),
        file("components/bar/config.yaml", CONFIG),
        file("components/bar/styles.css", STYLES),
    ];
    entries.extend(extra);
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    PackTree { entries }
}

fn rejected_pack(findings: &[&str]) -> Value {
    json!({ "pack": "rejected", "findings": findings, "components": {} })
}

pub fn all() -> Vec<Generated> {
    let mut many = vec![entry("components/bar/assets", EntryKind::Dir)];
    for i in 0..1_000 {
        many.push(file(
            &format!("components/bar/assets/{i}.png"),
            b"\x89PNG\r\n\x1a\n".to_vec(),
        ));
    }
    vec![
        Generated {
            name: "l1-001-symlink",
            tree: pack(vec![entry("components/bar/assets", EntryKind::Link)]),
            expected: rejected_pack(&["L1-001"]),
        },
        Generated {
            name: "l1-001-linked-manifest",
            tree: {
                let mut t = pack(Vec::new());
                t.entries.retain(|e| e.path != "winrice.json");
                t.entries.push(entry("winrice.json", EntryKind::Link));
                t
            },
            expected: rejected_pack(&["L1-001"]),
        },
        Generated {
            name: "mf-002-bom-is-fine",
            tree: {
                let mut t = pack(Vec::new());
                if let Some(e) = t.entries.iter_mut().find(|e| e.path == "winrice.json") {
                    e.bytes = [b"\xEF\xBB\xBF".as_slice(), MANIFEST.as_bytes()].concat();
                }
                t
            },
            expected: json!({ "pack": "ok", "findings": [], "components": {
                "bar": { "verdict": "ok", "findings": [] } } }),
        },
        Generated {
            name: "l1-001-junction-in-ignored-folder",
            tree: pack(vec![entry("docs", EntryKind::Link)]),
            expected: rejected_pack(&["L1-001"]),
        },
        Generated {
            name: "l1-002-traversal",
            tree: pack(vec![
                file("components/bar/../../evil.ps1", "x"),
                file("C:/Windows/evil.ps1", "x"),
                file("/etc/evil", "x"),
            ]),
            expected: rejected_pack(&["L1-002", "L1-002", "L1-002"]),
        },
        Generated {
            name: "l1-003-reserved-name",
            tree: pack(vec![
                entry("components/bar/assets", EntryKind::Dir),
                file(
                    "components/bar/assets/CON.png",
                    b"\x89PNG\r\n\x1a\n".to_vec(),
                ),
                file("components/bar/assets/a.png:hidden", "x"),
                file("components/bar/assets/b.png.", "x"),
            ]),
            expected: rejected_pack(&["L1-003", "L1-003", "L1-003"]),
        },
        Generated {
            name: "l1-003-case-collision",
            tree: pack(vec![file("components/bar/Styles.css", STYLES)]),
            // `Styles.css` sorts first and stays placed, where the yasb root
            // doesn't allow it; `styles.css` is the colliding name.
            expected: json!({ "pack": "rejected", "findings": ["L1-003"],
                "components": { "bar": { "findings": ["L1-004@Styles.css"] } } }),
        },
        Generated {
            name: "l1-003-too-deep",
            tree: pack(vec![file("components/bar/assets/a/b/c/d/e.png", "x")]),
            expected: rejected_pack(&["L1-003"]),
        },
        Generated {
            name: "l1-007-oversize-config",
            tree: {
                let mut t = pack(Vec::new());
                if let Some(e) = t
                    .entries
                    .iter_mut()
                    .find(|e| e.path == "components/bar/config.yaml")
                {
                    let mut big = CONFIG.to_owned();
                    big.push_str(&"# padding\n".repeat(52_500));
                    e.bytes = big.into_bytes();
                }
                t
            },
            expected: json!({ "pack": "ok", "findings": [], "components": {
                "bar": { "verdict": "rejected", "findings": ["L1-007@config.yaml"] } } }),
        },
        Generated {
            name: "l1-008-too-many-files",
            tree: pack(many),
            expected: rejected_pack(&["L1-008"]),
        },
    ]
}
