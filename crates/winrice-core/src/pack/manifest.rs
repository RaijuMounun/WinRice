//! `winrice.json` (spec 001 §4, spec 004 §5.1, rules MF-001 to MF-012).

use super::Context;
use super::json::parse_strict;
use super::report::{Builder, Finding, Severity};
use super::tree::{EntryKind, PackTree};
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};

const FILE: &str = "winrice.json";
const MAX_BYTES: usize = 64 * 1024;
const MAX_PREVIEWS: usize = 8;
const MAX_NAME: usize = 80;
const MAX_DESCRIPTION: usize = 500;

/// The manifest, as typed by WinRice's pack-v1 schema (MF-003): unknown keys
/// are refused, `$schema` aside.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    #[serde(rename = "$schema")]
    pub schema: Option<String>,
    pub schema_version: u32,
    pub version: String,
    pub name: BTreeMap<String, String>,
    pub description: Option<BTreeMap<String, String>>,
    pub author: Option<String>,
    pub license: Option<String>,
    #[serde(default)]
    pub preview: Vec<String>,
    pub components: Vec<Component>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Component {
    pub id: String,
    pub slot: String,
    pub name: BTreeMap<String, String>,
    pub tool: Option<Tool>,
    pub path: String,
    #[serde(default)]
    pub fonts: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    pub name: String,
    pub version: String,
}

fn pack(rule: &'static str) -> Finding {
    Finding::new(rule, Severity::Error).file(FILE)
}

/// Runs MF-001 to MF-012. Returns the manifest when it could be read and
/// typed (later layers need its component list); pack-level rule failures
/// are in `out` and reject the pack even when a manifest is returned.
pub fn check(tree: &PackTree, ctx: &Context, out: &mut Builder) -> Option<Manifest> {
    // A linked manifest is a link (L1-001), not a missing file.
    if tree
        .entries
        .iter()
        .any(|e| e.kind == EntryKind::Link && e.path == FILE)
    {
        out.push(Finding::new("L1-001", Severity::Error).path(FILE));
        return None;
    }

    // MF-001: the manifest exists; otherwise maybe a collection.
    let Some(entry) = tree.file(FILE) else {
        out.collection = collection(tree);
        let f = Finding::new("MF-001", Severity::Error).path(FILE);
        out.push(if out.collection.is_empty() {
            f
        } else {
            f.arg("collection", out.collection.len())
        });
        return None;
    };

    // MF-002: valid UTF-8 JSON, size, no duplicate keys.
    if entry.bytes.len() > MAX_BYTES {
        out.push(pack("MF-002").arg("reason", "size").arg("limit", MAX_BYTES));
        return None;
    }
    let value = match parse_strict(&entry.bytes) {
        Ok(v) => v,
        Err(e) => {
            out.push(
                pack("MF-002")
                    .at(
                        u32::try_from(e.line()).unwrap_or(u32::MAX),
                        u32::try_from(e.column()).unwrap_or(u32::MAX),
                    )
                    .arg("detail", e),
            );
            return None;
        }
    };

    // MF-004 before MF-003: a newer format says "update WinRice", not
    // "unknown key".
    match value
        .get("schema_version")
        .and_then(serde_json::Value::as_u64)
    {
        Some(1) => {}
        Some(v @ 2..) => {
            out.push(pack("MF-004").arg("schema_version", v).arg("supported", 1));
            return None;
        }
        _ => {
            out.push(
                pack("MF-003")
                    .path("schema_version")
                    .arg("detail", "schema_version must be 1"),
            );
            return None;
        }
    }

    // MF-003: the pack-v1 schema.
    let m: Manifest = match serde_json::from_value(value) {
        Ok(m) => m,
        Err(e) => {
            out.push(pack("MF-003").arg("detail", e));
            return None;
        }
    };
    if m.components.is_empty() {
        out.push(
            pack("MF-003")
                .path("components")
                .arg("detail", "at least one component"),
        );
    }

    // MF-005: names and descriptions.
    check_text(&m.name, "name", MAX_NAME, out);
    if let Some(d) = &m.description {
        check_text(d, "description", MAX_DESCRIPTION, out);
    }

    // MF-006: component ids.
    let mut ids = HashSet::new();
    for c in &m.components {
        if !valid_id(&c.id) {
            out.push(
                pack("MF-006")
                    .path("components.id")
                    .arg("id", &c.id)
                    .arg("reason", "format"),
            );
        } else if !ids.insert(c.id.as_str()) {
            out.push(
                pack("MF-006")
                    .path("components.id")
                    .arg("id", &c.id)
                    .arg("reason", "duplicate"),
            );
        }
    }

    // MF-007 to MF-010: per component.
    let mut paths = HashSet::new();
    for c in &m.components {
        let comp = |rule| {
            Finding::new(rule, Severity::Error)
                .file(FILE)
                .component(&c.id)
        };
        check_text(&c.name, "components.name", MAX_NAME, out);
        match c.slot.as_str() {
            "yasb" => check_tool(c, ctx, out),
            "wallpaper" => {
                if c.tool.is_some() {
                    out.push(comp("MF-008").path("tool").arg("reason", "not_allowed"));
                }
            }
            other => out.push(comp("MF-007").path("slot").arg("slot", other)),
        }
        // MF-009: `components/<folder>`, a folder, not shared.
        let folder = c.path.strip_prefix("components/");
        let ok_shape = folder
            .is_some_and(|f| !f.is_empty() && !f.contains(['/', '\\']) && f != "." && f != "..");
        if !ok_shape {
            out.push(
                comp("MF-009")
                    .path("path")
                    .arg("path", &c.path)
                    .arg("reason", "shape"),
            );
        } else if !tree.is_dir(&c.path) {
            out.push(
                comp("MF-009")
                    .path("path")
                    .arg("path", &c.path)
                    .arg("reason", "missing"),
            );
        } else if !paths.insert(c.path.as_str()) {
            out.push(
                comp("MF-009")
                    .path("path")
                    .arg("path", &c.path)
                    .arg("reason", "shared"),
            );
        }
        // MF-010: fonts on the allowlist.
        for font in &c.fonts {
            if !ctx.fonts.iter().any(|f| f == font) {
                out.push(comp("MF-010").path("fonts").arg("font", font));
            }
        }
    }

    // MF-011: previews exist under preview/, at most 8.
    if m.preview.len() > MAX_PREVIEWS {
        out.push(
            pack("MF-011")
                .path("preview")
                .arg("reason", "count")
                .arg("limit", MAX_PREVIEWS),
        );
    }
    for p in &m.preview {
        let ok = p.starts_with("preview/") && tree.file(p).is_some();
        if !ok {
            out.push(pack("MF-011").path("preview").arg("preview", p));
        }
    }

    // MF-012: semver version (error), SPDX licence (warning).
    if semver::Version::parse(&m.version).is_err() {
        out.push(pack("MF-012").path("version").arg("version", &m.version));
    }
    if let Some(l) = m.license.as_deref().filter(|l| !known_license(l)) {
        out.push(
            Finding::new("MF-012", Severity::Warning)
                .file(FILE)
                .path("license")
                .arg("license", l),
        );
    }

    Some(m)
}

/// Subfolders (one level down) that hold a `winrice.json` (spec 001 §4.2).
fn collection(tree: &PackTree) -> Vec<String> {
    let mut subs: Vec<String> = tree
        .entries
        .iter()
        .filter(|e| e.kind == EntryKind::File)
        .filter_map(|e| e.path.strip_suffix("/winrice.json"))
        .filter(|sub| !sub.contains('/'))
        .map(String::from)
        .collect();
    subs.sort();
    subs
}

/// MF-005 for one localized text: `en` present, language keys well formed,
/// length within the limit (in characters).
fn check_text(text: &BTreeMap<String, String>, path: &str, max: usize, out: &mut Builder) {
    // Pack-level (spec 004 §5.1): names are shown before anything is chosen.
    let f = |reason: &str| {
        Finding::new("MF-005", Severity::Error)
            .file(FILE)
            .path(path)
            .arg("reason", reason)
    };
    if !text.contains_key("en") {
        out.push(f("no_en"));
    }
    for (lang, s) in text {
        if !valid_lang(lang) {
            out.push(f("language").arg("language", lang));
        }
        if s.chars().count() > max {
            out.push(f("length").arg("language", lang).arg("limit", max));
        }
    }
}

/// MF-008: `tool.name: yasb` and a range that includes the pinned version.
fn check_tool(c: &Component, ctx: &Context, out: &mut Builder) {
    let f = || {
        Finding::new("MF-008", Severity::Error)
            .file(FILE)
            .component(&c.id)
            .path("tool")
    };
    let Some(tool) = &c.tool else {
        out.push(f().arg("reason", "missing"));
        return;
    };
    if tool.name != "yasb" {
        out.push(f().arg("reason", "name").arg("name", &tool.name));
        return;
    }
    let Ok(req) = semver::VersionReq::parse(&tool.version) else {
        out.push(f().arg("reason", "range").arg("range", &tool.version));
        return;
    };
    if !req.matches(&ctx.yasb_pin) {
        // A range only for YASB 3 and later: "not supported yet". A range that
        // still allows some 2.x (`>=2.1.0`) just excludes the pin.
        let newer = !req.matches(&semver::Version::new(2, u64::MAX, u64::MAX))
            && req
                .comparators
                .iter()
                .any(|c| c.major >= 3 && !matches!(c.op, semver::Op::Less | semver::Op::LessEq));
        out.push(
            f().arg("reason", if newer { "not_yet" } else { "excludes_pin" })
                .arg("range", &tool.version)
                .arg("pin", &ctx.yasb_pin),
        );
    }
}

fn valid_id(id: &str) -> bool {
    (1..=32).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// `en`, `tur`, `pt-BR`.
fn valid_lang(lang: &str) -> bool {
    let (base, region) = match lang.split_once('-') {
        Some((b, r)) => (b, Some(r)),
        None => (lang, None),
    };
    (2..=3).contains(&base.len())
        && base.bytes().all(|b| b.is_ascii_lowercase())
        && region.is_none_or(|r| r.len() == 2 && r.bytes().all(|b| b.is_ascii_uppercase()))
}

/// Common SPDX ids and `LicenseRef-…`; anything else is only a warning.
fn known_license(l: &str) -> bool {
    const IDS: &[&str] = &[
        "MIT",
        "MIT-0",
        "Apache-2.0",
        "BSD-2-Clause",
        "BSD-3-Clause",
        "ISC",
        "Unlicense",
        "CC0-1.0",
        "CC-BY-4.0",
        "CC-BY-SA-4.0",
        "CC-BY-NC-4.0",
        "CC-BY-NC-SA-4.0",
        "GPL-2.0-only",
        "GPL-2.0-or-later",
        "GPL-3.0-only",
        "GPL-3.0-or-later",
        "LGPL-2.1-only",
        "LGPL-2.1-or-later",
        "LGPL-3.0-only",
        "LGPL-3.0-or-later",
        "MPL-2.0",
        "AGPL-3.0-only",
        "AGPL-3.0-or-later",
        "Zlib",
        "WTFPL",
        "0BSD",
    ];
    IDS.contains(&l) || l.starts_with("LicenseRef-")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reason(range: &str) -> Option<String> {
        let c = Component {
            id: "bar".into(),
            slot: "yasb".into(),
            name: BTreeMap::new(),
            tool: Some(Tool {
                name: "yasb".into(),
                version: range.into(),
            }),
            path: "components/bar".into(),
            fonts: Vec::new(),
        };
        let mut out = Builder::default();
        check_tool(&c, &Context::current(), &mut out);
        out.findings.first().map(|f| f.args["reason"].clone())
    }

    #[test]
    fn mf_008_reasons() {
        assert_eq!(reason(">=2.0.0, <3.0.0"), None);
        assert_eq!(reason(">=3.0.0").as_deref(), Some("not_yet"));
        assert_eq!(reason("^3.1").as_deref(), Some("not_yet"));
        assert_eq!(reason(">=2.1.0").as_deref(), Some("excludes_pin"));
        assert_eq!(reason("<2.0.0").as_deref(), Some("excludes_pin"));
    }

    // --- Tests that kill the mutants the 2026-12-18 baseline missed --------

    use crate::pack::{Entry, validate};

    /// Validates a pack whose manifest has `components` and `extra` fields
    /// spliced in; returns `(rule, reason)` of the MF findings.
    fn mf(top: &str, component: &str) -> Vec<(String, String)> {
        let json = format!(
            r#"{{ "schema_version": 1, "version": "1.0.0", "name": {{ "en": "F" }}, "license": "MIT"{top},
  "components": [ {{ "id": "bar", "slot": "yasb", "name": {{ "en": "Bar" }}, "tool": {{ "name": "yasb", "version": ">=2.0.0, <3.0.0" }}, "path": "components/bar"{component} }} ] }}"#
        );
        manifest_findings(json.into_bytes())
    }

    fn manifest_findings(json: Vec<u8>) -> Vec<(String, String)> {
        let e = |p: &str, k: EntryKind, b: &[u8]| Entry {
            path: p.to_owned(),
            kind: k,
            bytes: b.to_vec(),
        };
        let mut entries = vec![
            e("winrice.json", EntryKind::File, &json),
            e("components", EntryKind::Dir, b""),
            e("components/bar", EntryKind::Dir, b""),
            e("components/bar/config.yaml", EntryKind::File, b"a: 1\n"),
            e("components/bar/styles.css", EntryKind::File, b".a { }\n"),
            e("preview", EntryKind::Dir, b""),
        ];
        for i in 0..9 {
            entries.push(e(
                &format!("preview/{i}.png"),
                EntryKind::File,
                b"\x89PNG\r\n\x1a\n",
            ));
        }
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        validate(&PackTree { entries }, &Context::current())
            .findings
            .iter()
            .filter(|f| f.rule.starts_with("MF"))
            .map(|f| {
                (
                    f.rule.to_owned(),
                    f.args.get("reason").cloned().unwrap_or_default(),
                )
            })
            .collect()
    }

    fn rules(v: &[(String, String)]) -> Vec<&str> {
        v.iter().map(|(r, _)| r.as_str()).collect()
    }

    #[test]
    fn the_base_manifest_is_clean() {
        assert_eq!(mf("", ""), Vec::new());
    }

    #[test]
    fn manifest_size_limit_holds_at_its_exact_value() {
        assert_eq!(MAX_BYTES, 64 << 10);
        let base = r#"{ "schema_version": 1, "version": "1.0.0", "name": { "en": "F" }, "license": "MIT",
  "components": [ { "id": "bar", "slot": "yasb", "name": { "en": "Bar" }, "tool": { "name": "yasb", "version": ">=2.0.0, <3.0.0" }, "path": "components/bar" } ] }"#;
        let padded = |n: usize| {
            let mut b = base.as_bytes().to_vec();
            b.resize(n, b' ');
            b
        };
        assert_eq!(manifest_findings(padded(MAX_BYTES)), Vec::new());
        assert_eq!(rules(&manifest_findings(padded(MAX_BYTES + 1))), ["MF-002"]);
    }

    #[test]
    fn schema_versions() {
        let v = |n: &str| {
            let json = format!(
                r#"{{ "schema_version": {n}, "version": "1.0.0", "name": {{ "en": "F" }}, "license": "MIT", "components": [] }}"#
            );
            rules(&manifest_findings(json.into_bytes()))
                .first()
                .map(|s| (*s).to_owned())
        };
        assert_eq!(v("0").as_deref(), Some("MF-003"));
        assert_eq!(v("2").as_deref(), Some("MF-004"));
    }

    #[test]
    fn component_paths_have_one_folder_under_components() {
        for path in [
            "components/",
            "components/bar/x",
            "components/.",
            "components/..",
            "components\\\\bar",
        ] {
            let json_path = format!(r#", "path": "{path}""#);
            // The later "path" key would be a duplicate; build the component by hand.
            let got = manifest_findings(
                format!(
                    r#"{{ "schema_version": 1, "version": "1.0.0", "name": {{ "en": "F" }}, "license": "MIT",
  "components": [ {{ "id": "bar", "slot": "yasb", "name": {{ "en": "Bar" }}, "tool": {{ "name": "yasb", "version": ">=2.0.0, <3.0.0" }}{json_path} }} ] }}"#
                )
                .into_bytes(),
            );
            assert!(
                got.contains(&("MF-009".to_owned(), "shape".to_owned())),
                "{path}: {got:?}"
            );
        }
    }

    #[test]
    fn fonts_on_the_allowlist_pass() {
        assert_eq!(
            mf("", r#", "fonts": ["JetBrainsMono Nerd Font"]"#),
            Vec::new()
        );
        assert_eq!(
            rules(&mf("", r#", "fonts": ["Comic Sans MS"]"#)),
            ["MF-010"]
        );
    }

    #[test]
    fn preview_count_holds_at_its_exact_value() {
        let list = |n: usize| {
            let items: Vec<String> = (0..n).map(|i| format!("\"preview/{i}.png\"")).collect();
            format!(r#", "preview": [{}]"#, items.join(", "))
        };
        assert_eq!(mf(&list(MAX_PREVIEWS), ""), Vec::new());
        assert_eq!(
            mf(&list(MAX_PREVIEWS + 1), ""),
            [("MF-011".to_owned(), "count".to_owned())]
        );
    }

    #[test]
    fn text_length_holds_at_its_exact_value() {
        let name = |n: usize| format!(r#", "description": {{ "en": "{}" }}"#, "é".repeat(n));
        assert_eq!(mf(&name(MAX_DESCRIPTION), ""), Vec::new());
        assert_eq!(
            mf(&name(MAX_DESCRIPTION + 1), ""),
            [("MF-005".to_owned(), "length".to_owned())]
        );
    }

    #[test]
    fn name_length_holds_at_its_exact_value() {
        let n = |k: usize| "é".repeat(k);
        let pack = |k: usize| {
            manifest_findings(format!(r#"{{ "schema_version": 1, "version": "1.0.0", "name": {{ "en": "{}" }}, "license": "MIT", "components": [] }}"#, n(k)).into_bytes())
        };
        assert!(
            !pack(MAX_NAME)
                .iter()
                .any(|(r, why)| r == "MF-005" && why == "length")
        );
        assert!(pack(MAX_NAME + 1).contains(&("MF-005".to_owned(), "length".to_owned())));
        let comp = |k: usize| {
            manifest_findings(format!(r#"{{ "schema_version": 1, "version": "1.0.0", "name": {{ "en": "F" }}, "license": "MIT",
  "components": [ {{ "id": "bar", "slot": "yasb", "name": {{ "en": "{}" }}, "tool": {{ "name": "yasb", "version": ">=2.0.0, <3.0.0" }}, "path": "components/bar" }} ] }}"#, n(k)).into_bytes())
        };
        assert_eq!(comp(MAX_NAME), Vec::new());
        assert!(comp(MAX_NAME + 1).contains(&("MF-005".to_owned(), "length".to_owned())));
    }

    #[test]
    fn ids_and_languages() {
        assert!(valid_id("a-b1"));
        assert!(valid_id(&"a".repeat(32)));
        for bad in ["", "Bar", "a_b", "a b"] {
            assert!(!valid_id(bad), "{bad}");
        }
        assert!(!valid_id(&"a".repeat(33)));
        for good in ["en", "tur", "pt-BR"] {
            assert!(valid_lang(good), "{good}");
        }
        for bad in ["e", "engl", "EN", "pt-br", "pt-BRA", "pt-B"] {
            assert!(!valid_lang(bad), "{bad}");
        }
    }

    #[test]
    fn a_range_below_the_pin_only_excludes_it() {
        assert_eq!(reason(">=1.0.0, <2.0.0").as_deref(), Some("excludes_pin"));
    }
}
