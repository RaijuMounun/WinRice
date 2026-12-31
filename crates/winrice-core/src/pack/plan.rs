//! Install plan data (spec 004 §9): what spec 005 needs to build a desired
//! state for a component that isn't rejected, and what spec 002 F3/F4 shows.
//! The validator doesn't know the user's current state; spec 005 combines
//! the two.

use super::manifest::Component;
use super::report::{Finding, Outputs};
use super::tree::{EntryKind, PackTree};
use serde::Serialize;
use sha2::{Digest, Sha256};

/// Plan data of one component.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Plan {
    /// The tool the component needs; `None` for slots without one
    /// (wallpaper).
    pub tool: Option<PlanTool>,
    /// Fonts from the manifest (MF-010 checked them).
    pub fonts: Vec<String>,
    /// SHA-256 of the canonical outputs (templates, before spec 005 fills
    /// the placeholders); `None` when the component has none.
    pub outputs: Option<OutputHashes>,
    /// Files to materialize, sorted by path.
    pub files: Vec<PlanFile>,
    /// Components it uses through `${COMPONENT:<id>}`: installing only this
    /// one materializes their files without filling their slot.
    pub references: Vec<String>,
    /// `wallpapers` with `change_automatically: true` (L4-031): the
    /// wallpaper slot is "Changed by YASB".
    pub wallpaper_by_yasb: bool,
    /// Widget instances with system reach (L4-030), sorted. From the
    /// findings' key paths, so a name over 256 bytes is cut with `…` as
    /// there; read from the with-commands tree, so a widget the
    /// without-commands install removes is still listed.
    pub system_reach: Vec<String>,
    /// `system_colors: true`: the residue row for `yasb_colors.css` applies
    /// (spec 001 §8).
    pub system_colors: bool,
}

/// The tool requirement and the version this WinRice release installs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanTool {
    pub name: String,
    /// As the manifest wrote it, for example `>=2.0.0, <3.0.0`.
    pub requirement: String,
    /// The pinned version (ADR 0004), for example `2.0.9`.
    pub pinned: String,
}

/// SHA-256 (lowercase hex) of each canonical output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutputHashes {
    pub config_with: String,
    pub config_without: String,
    pub styles: Option<String>,
}

/// One file spec 005 copies into the component's materialized folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanFile {
    /// Relative to the component folder, `/`-separated.
    pub path: String,
    pub size: u64,
    /// Lowercase hex.
    pub sha256: String,
    /// `scripts/` files: only the with-commands install has them.
    pub with_commands_only: bool,
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// What the tree and the manifest give: tool, fonts and files.
pub(super) fn base(tree: &PackTree, c: &Component, pin: &semver::Version) -> Plan {
    let prefix = format!("{}/", c.path);
    let mut files: Vec<PlanFile> = tree
        .entries
        .iter()
        .filter(|e| e.kind == EntryKind::File)
        .filter_map(|e| {
            let rel = e.path.strip_prefix(&prefix)?;
            let with_commands_only = match (c.slot.as_str(), rel.split_once('/')) {
                ("yasb", Some(("assets", _))) => false,
                ("yasb", Some(("scripts", _))) => true,
                ("wallpaper", None) => false,
                _ => return None,
            };
            Some(PlanFile {
                path: rel.to_owned(),
                size: e.bytes.len() as u64,
                sha256: hex(&e.bytes),
                with_commands_only,
            })
        })
        .collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Plan {
        tool: c.tool.as_ref().map(|t| PlanTool {
            name: t.name.clone(),
            requirement: t.version.clone(),
            pinned: pin.to_string(),
        }),
        fonts: c.fonts.clone(),
        files,
        ..Plan::default()
    }
}

/// Fills in what the layers found: output hashes, the L4-030 and L4-031
/// flags from the component's findings (before the report cuts them).
pub(super) fn finish(plan: &mut Plan, outputs: Option<&Outputs>, findings: &[&Finding]) {
    plan.outputs = outputs.map(|o| OutputHashes {
        config_with: hex(o.config_with.as_bytes()),
        config_without: hex(o.config_without.as_bytes()),
        styles: o.styles.as_deref().map(|s| hex(s.as_bytes())),
    });
    plan.wallpaper_by_yasb = findings.iter().any(|f| f.rule == "L4-031");
    let mut reach: Vec<String> = findings
        .iter()
        .filter(|f| f.rule == "L4-030")
        .filter_map(|f| f.path.as_deref())
        .map(|p| p.strip_prefix("widgets.").unwrap_or(p).to_owned())
        .collect();
    reach.sort();
    reach.dedup();
    plan.system_reach = reach;
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::pack) fn hex_of(s: &str) -> String {
        hex(s.as_bytes())
    }
    use crate::pack::Tool;
    use crate::pack::tree::Entry;

    fn f(path: &str, bytes: &[u8]) -> Entry {
        Entry {
            path: path.to_owned(),
            kind: EntryKind::File,
            bytes: bytes.to_vec(),
        }
    }

    fn comp(slot: &str, path: &str) -> Component {
        Component {
            id: "c".into(),
            slot: slot.into(),
            name: Default::default(),
            tool: None,
            path: path.into(),
            fonts: vec!["JetBrainsMono Nerd Font".into()],
        }
    }

    #[test]
    fn hashes_are_lowercase_sha256() {
        assert_eq!(
            hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn yasb_files_are_assets_and_scripts_only() {
        let tree = PackTree {
            entries: vec![
                f("components/bar/assets/a.png", b"12345"),
                f("components/bar/assets/sub/b.png", b"1"),
                f("components/bar/config.yaml", b"x"),
                f("components/bar/scripts/s.ps1", b"#"),
                f("components/bar/styles.css", b"x"),
                f("components/barx/assets/no.png", b"x"),
                f("winrice.json", b"{}"),
                Entry {
                    path: "components/bar/assets/link".into(),
                    kind: EntryKind::Link,
                    bytes: Vec::new(),
                },
            ],
        };
        let mut c = comp("yasb", "components/bar");
        c.tool = Some(Tool {
            name: "yasb".into(),
            version: ">=2.0.0, <3.0.0".into(),
        });
        let p = base(&tree, &c, &semver::Version::new(2, 0, 9));
        let got: Vec<(&str, u64, bool)> = p
            .files
            .iter()
            .map(|f| (f.path.as_str(), f.size, f.with_commands_only))
            .collect();
        assert_eq!(
            got,
            [
                ("assets/a.png", 5, false),
                ("assets/sub/b.png", 1, false),
                ("scripts/s.ps1", 1, true)
            ]
        );
        assert_eq!(p.files[0].sha256, hex(b"12345"));
        let t = p.tool.expect("tool");
        assert_eq!(
            (t.name.as_str(), t.requirement.as_str(), t.pinned.as_str()),
            ("yasb", ">=2.0.0, <3.0.0", "2.0.9")
        );
        assert_eq!(p.fonts, ["JetBrainsMono Nerd Font"]);
    }

    #[test]
    fn wallpaper_files_are_its_top_level_files() {
        let tree = PackTree {
            entries: vec![
                f("components/walls/b.png", b"2"),
                f("components/walls/a.png", b"1"),
                f("components/walls/sub/c.png", b"3"),
            ],
        };
        let p = base(
            &tree,
            &comp("wallpaper", "components/walls"),
            &semver::Version::new(2, 0, 9),
        );
        let got: Vec<&str> = p.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(got, ["a.png", "b.png"]);
        assert!(p.tool.is_none());
    }

    #[test]
    fn flags_come_from_the_findings() {
        use crate::pack::report::Severity;
        let reach = Finding::new("L4-030", Severity::Info).path("widgets.tray");
        let reach2 = Finding::new("L4-030", Severity::Info).path("widgets.notes");
        let dup = Finding::new("L4-030", Severity::Info).path("widgets.tray");
        let rotate =
            Finding::new("L4-031", Severity::Info).path("widgets.w.options.change_automatically");
        let other = Finding::new("L4-001", Severity::Warning).path("widgets.x");
        let mut p = Plan::default();
        finish(&mut p, None, &[&reach, &other, &reach2, &dup]);
        assert_eq!(p.system_reach, ["notes", "tray"]);
        assert!(!p.wallpaper_by_yasb);
        assert!(p.outputs.is_none());
        finish(&mut p, None, &[&rotate]);
        assert!(p.wallpaper_by_yasb);
        assert!(p.system_reach.is_empty());
        let o = Outputs {
            config_with: "a".into(),
            config_without: "b".into(),
            styles: Some("c".into()),
            ..Outputs::default()
        };
        finish(&mut p, Some(&o), &[]);
        let h = p.outputs.clone().expect("hashes");
        assert_eq!(
            (h.config_with, h.config_without, h.styles),
            (hex(b"a"), hex(b"b"), Some(hex(b"c")))
        );
        let o = Outputs { styles: None, ..o };
        finish(&mut p, Some(&o), &[]);
        assert!(p.outputs.expect("hashes").styles.is_none());
    }
}
