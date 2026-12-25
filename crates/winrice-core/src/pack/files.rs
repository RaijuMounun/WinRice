//! L1: the files of a pack (spec 004 §5.2, spec 001 §3).
//!
//! Every entry gets the name checks (L1-001 to L1-003), because extraction
//! writes it whether or not it is installed. Then each entry is placed in the
//! layout: the root, `preview/`, a component folder, or ignored (L1-011,
//! L1-012). Only placed files get the type, size and content checks.

use super::manifest::{Component, Manifest};
use super::report::{Builder, Finding, Severity};
use super::tree::{EntryKind, PackTree};
use std::collections::{BTreeMap, BTreeSet};

const KIB: usize = 1024;
const MIB: usize = 1024 * KIB;
pub(super) const MAX_CONFIG: usize = 512 * KIB;
pub(super) const MAX_STYLES: usize = MIB;
const MAX_ASSET: usize = 4 * MIB;
const MAX_PREVIEW: usize = 4 * MIB;
const MAX_WALLPAPER: usize = 16 * MIB;
const MAX_SCRIPT: usize = 256 * KIB;
const MAX_PACK_BYTES: usize = 128 * MIB;
const MAX_PACK_FILES: usize = 1_000;
const MAX_PATH_CHARS: usize = 200;
const MAX_DEPTH: usize = 6;

/// The largest per-file limit (L1-007). A caller may stop reading a file one
/// byte past it: L1-007 fires the same way.
pub const MAX_FILE_BYTES: usize = MAX_WALLPAPER;

const ROOT_FILES: &[&str] = &[
    "winrice.json",
    "README.md",
    "LICENSE",
    "LICENSE.md",
    "LICENSE.txt",
];
const IMAGES: &[&str] = &["png", "jpg", "jpeg", "webp"];
const ASSETS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "ico"];
const SCRIPTS: &[&str] = &["ps1", "bat", "cmd", "vbs"];

/// Where a finding goes: the pack, or a component with a path relative to
/// its folder (spec 001 §3).
#[derive(Clone, Copy)]
enum Owner<'a> {
    Pack,
    Component(&'a Component, &'a str),
}

fn finding(rule: &'static str, severity: Severity, owner: Owner<'_>, path: &str) -> Finding {
    match owner {
        Owner::Pack => Finding::new(rule, severity).file(path),
        Owner::Component(c, rel) => Finding::new(rule, severity).component(&c.id).file(rel),
    }
}

/// Runs L1-001 to L1-012 (L1-010 is unused).
pub fn check(tree: &PackTree, manifest: &Manifest, out: &mut Builder) {
    let bad = names(tree, out);

    // Component folders named by the manifest (MF-009 reports bad paths).
    let mut folders: BTreeMap<&str, &Component> = BTreeMap::new();
    for c in &manifest.components {
        if let Some(folder) = c
            .path
            .strip_prefix("components/")
            .filter(|f| !f.is_empty() && !f.contains('/'))
        {
            folders.entry(folder).or_insert(c);
        }
    }

    let mut ignored_dirs = BTreeSet::new();
    let mut orphans = BTreeSet::new();
    let mut total_bytes = 0usize;
    let mut total_files = 0usize;

    for e in &tree.entries {
        if e.kind == EntryKind::Link || bad.contains(e.path.as_str()) {
            continue; // L1-001 to L1-003 already; never placed.
        }
        let segs: Vec<&str> = e.path.split('/').collect();
        let is_file = e.kind == EntryKind::File;
        match segs.as_slice() {
            [name] if is_file => {
                if ROOT_FILES.contains(name) {
                    total_files += 1;
                    total_bytes += e.bytes.len();
                } else {
                    out.push(Finding::new("L1-012", Severity::Info).file(&e.path));
                }
            }
            [top, ..] if *top != "preview" && *top != "components" => {
                if ignored_dirs.insert(*top) {
                    out.push(Finding::new("L1-012", Severity::Info).path(&format!("{top}/")));
                }
            }
            ["preview", rest @ ..] => {
                if !is_file {
                    continue;
                }
                total_files += 1;
                total_bytes += e.bytes.len();
                let owner = Owner::Pack;
                if rest.len() != 1 || !IMAGES.contains(&ext(&e.path).as_str()) {
                    out.push(finding("L1-004", Severity::Error, owner, &e.path));
                    continue;
                }
                size(&e.bytes, MAX_PREVIEW, owner, &e.path, out);
                content(&e.bytes, &e.path, owner, &e.path, out);
            }
            ["components", _] if is_file => {
                out.push(Finding::new("L1-012", Severity::Info).file(&e.path));
            }
            ["components", folder, rest @ ..] => {
                let Some(c) = folders.get(folder).copied() else {
                    if orphans.insert(*folder) {
                        out.push(
                            Finding::new("L1-011", Severity::Warning)
                                .path(&format!("components/{folder}/")),
                        );
                    }
                    continue;
                };
                if is_file {
                    total_files += 1;
                    total_bytes += e.bytes.len();
                }
                let rel = rest.join("/");
                component_entry(c, rest, &rel, is_file, &e.bytes, out);
            }
            _ => {}
        }
    }

    if total_files > MAX_PACK_FILES || total_bytes > MAX_PACK_BYTES {
        out.push(
            Finding::new("L1-008", Severity::Error)
                .arg("files", total_files)
                .arg("bytes", total_bytes),
        );
    }

    // L1-005: required files.
    for (folder, c) in &folders {
        let prefix = format!("components/{folder}/");
        match c.slot.as_str() {
            "yasb" => {
                for name in ["config.yaml", "styles.css"] {
                    let full = format!("{prefix}{name}");
                    let empty = tree.file(&full).is_none_or(|f| blank(&f.bytes));
                    if empty {
                        out.push(
                            Finding::new("L1-005", Severity::Error)
                                .component(&c.id)
                                .file(name),
                        );
                    }
                }
            }
            "wallpaper" => {
                let any = tree.entries.iter().any(|e| {
                    e.kind == EntryKind::File
                        && e.path
                            .strip_prefix(&prefix)
                            .is_some_and(|r| !r.contains('/'))
                        && IMAGES.contains(&ext(&e.path).as_str())
                });
                if !any {
                    out.push(Finding::new("L1-005", Severity::Error).component(&c.id));
                }
            }
            _ => {}
        }
    }
}

/// One entry inside a named component folder. `rest` are the segments below
/// the component folder, `rel` the same as a path.
fn component_entry(
    c: &Component,
    rest: &[&str],
    rel: &str,
    is_file: bool,
    bytes: &[u8],
    out: &mut Builder,
) {
    let owner = Owner::Component(c, rel);
    let e = ext(rel);
    match c.slot.as_str() {
        "yasb" => match rest {
            ["config.yaml"] if is_file => {
                size(bytes, MAX_CONFIG, owner, rel, out);
                text(bytes, owner, rel, out);
            }
            ["styles.css"] if is_file => {
                size(bytes, MAX_STYLES, owner, rel, out);
                text(bytes, owner, rel, out);
            }
            ["assets"] | ["assets", ..] if !is_file => {}
            ["assets", ..] => {
                if ASSETS.contains(&e.as_str()) {
                    size(bytes, MAX_ASSET, owner, rel, out);
                    content(bytes, rel, owner, rel, out);
                } else {
                    out.push(finding("L1-004", Severity::Error, owner, rel));
                }
            }
            ["scripts", _] if is_file => {
                if SCRIPTS.contains(&e.as_str()) {
                    size(bytes, MAX_SCRIPT, owner, rel, out);
                    text(bytes, owner, rel, out);
                } else {
                    out.push(finding("L1-004", Severity::Error, owner, rel));
                }
            }
            ["scripts", ..] if !is_file && rest.len() == 2 => {
                out.push(finding("L1-006", Severity::Error, owner, rel));
            }
            ["scripts"] if !is_file => {}
            [_] if is_file => out.push(finding("L1-004", Severity::Error, owner, rel)),
            [_] => out.push(finding("L1-006", Severity::Error, owner, rel)),
            // Below a subfolder (of `scripts` too): that folder is reported.
            _ => {} // inside a folder already reported
        },
        "wallpaper" => match rest {
            [_] if is_file => {
                if IMAGES.contains(&e.as_str()) {
                    size(bytes, MAX_WALLPAPER, owner, rel, out);
                    content(bytes, rel, owner, rel, out);
                } else {
                    out.push(finding("L1-004", Severity::Error, owner, rel));
                }
            }
            [_] => out.push(finding("L1-006", Severity::Error, owner, rel)),
            _ => {}
        },
        _ => {} // unknown slot: MF-007
    }
}

/// L1-001 to L1-003 on every entry. Returns the paths that failed L1-002 or
/// L1-003; they are not placed in the layout.
fn names<'a>(tree: &'a PackTree, out: &mut Builder) -> BTreeSet<&'a str> {
    let mut seen: BTreeMap<String, &str> = BTreeMap::new();
    let mut bad = BTreeSet::new();
    for e in &tree.entries {
        if e.kind == EntryKind::Link {
            out.push(Finding::new("L1-001", Severity::Error).path(&e.path));
        }
        if let Some(reason) = traversal(&e.path) {
            out.push(
                Finding::new("L1-002", Severity::Error)
                    .path(&e.path)
                    .arg("reason", reason),
            );
            bad.insert(e.path.as_str());
            continue;
        }
        if let Some(reason) = bad_name(&e.path) {
            out.push(
                Finding::new("L1-003", Severity::Error)
                    .path(&e.path)
                    .arg("reason", reason),
            );
            bad.insert(e.path.as_str());
        }
        let folded = fold(&e.path);
        if let Some(first) = seen.get(&folded) {
            if *first != e.path {
                out.push(
                    Finding::new("L1-003", Severity::Error)
                        .path(&e.path)
                        .arg("reason", "case")
                        .arg("other", first),
                );
                bad.insert(e.path.as_str());
            }
        } else {
            seen.insert(folded, &e.path);
        }
    }
    bad
}

fn traversal(path: &str) -> Option<&'static str> {
    if path.contains('\\') {
        return Some("backslash");
    }
    if path.starts_with('/') {
        return Some("absolute");
    }
    let first = path.split('/').next().unwrap_or("");
    let b = first.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        return Some("drive");
    }
    if path
        .split('/')
        .any(|s| s.is_empty() || s == "." || s == "..")
    {
        return Some("dots");
    }
    None
}

fn bad_name(path: &str) -> Option<&'static str> {
    if path.chars().count() > MAX_PATH_CHARS {
        return Some("length");
    }
    let segs: Vec<&str> = path.split('/').collect();
    if segs.len() > MAX_DEPTH + 1 {
        return Some("depth");
    }
    // Windows' own name rules, shared with the engine ([`crate::winname`]).
    segs.into_iter()
        .find_map(|s| crate::winname::check_segment(s).err())
        .map(crate::winname::NameError::reason)
}

/// Folds a path the way NTFS compares names ([`crate::winname::fold_case`]).
fn fold(path: &str) -> String {
    crate::winname::fold_case(path)
}

/// Lower-case extension, or empty.
fn ext(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rsplit_once('.') {
        Some((stem, e)) if !stem.is_empty() => e.to_ascii_lowercase(),
        _ => String::new(),
    }
}

fn blank(bytes: &[u8]) -> bool {
    let b = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    b.iter().all(u8::is_ascii_whitespace)
}

/// L1-007.
fn size(bytes: &[u8], max: usize, owner: Owner<'_>, path: &str, out: &mut Builder) {
    if bytes.len() > max {
        out.push(
            finding("L1-007", Severity::Error, owner, path)
                .arg("bytes", bytes.len())
                .arg("max", max),
        );
    }
}

/// L1-009 for text files: UTF-8 (BOM allowed), no NUL.
fn text(bytes: &[u8], owner: Owner<'_>, path: &str, out: &mut Builder) {
    let b = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let reason = if std::str::from_utf8(b).is_err() {
        Some("utf8")
    } else if b.contains(&0) {
        Some("nul")
    } else {
        None
    };
    if let Some(r) = reason {
        out.push(finding("L1-009", Severity::Error, owner, path).arg("reason", r));
    }
}

/// L1-009 for images: the magic bytes match the extension.
fn content(bytes: &[u8], name: &str, owner: Owner<'_>, path: &str, out: &mut Builder) {
    let ok = match ext(name).as_str() {
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" | "jpeg" => bytes.starts_with(b"\xFF\xD8\xFF"),
        "webp" => bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        "gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        "ico" => bytes.starts_with(b"\x00\x00\x01\x00"),
        _ => true,
    };
    if !ok {
        out.push(finding("L1-009", Severity::Error, owner, path).arg("reason", "magic"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traversal_forms() {
        assert_eq!(traversal("../x"), Some("dots"));
        assert_eq!(traversal("a/./b"), Some("dots"));
        assert_eq!(traversal("a//b"), Some("dots"));
        assert_eq!(traversal("/etc"), Some("absolute"));
        assert_eq!(traversal("C:/x"), Some("drive"));
        assert_eq!(traversal("a\\b"), Some("backslash"));
        assert_eq!(traversal("components/bar/config.yaml"), None);
    }

    #[test]
    fn case_folding_matches_ntfs() {
        // Windows' table leaves the final sigma alone: two files on NTFS.
        assert_ne!(fold("a/σ.png"), fold("A/ς.PNG"));
        assert_eq!(fold("a/σ.png"), fold("A/Σ.PNG"));
        assert_ne!(fold("ı.txt"), fold("I.txt"), "dotless i is not I on NTFS");
        assert_eq!(fold("Styles.css"), fold("styles.css"));
        assert_ne!(fold("ß"), fold("ss"));
    }

    #[test]
    fn extensions() {
        assert_eq!(ext("a/B.PNG"), "png");
        assert_eq!(ext("a/.env"), "");
        assert_eq!(ext("LICENSE"), "");
    }
    // --- Tests that kill the mutants the 2026-12-18 baseline missed --------

    use crate::pack::{Context, Entry, validate};

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
    const MANIFEST: &str = r#"{ "schema_version": 1, "version": "1.0.0", "name": { "en": "F" }, "license": "MIT", "preview": ["preview/desktop.png"],
  "components": [ { "id": "bar", "slot": "yasb", "name": { "en": "Bar" }, "tool": { "name": "yasb", "version": ">=2.0.0, <3.0.0" }, "path": "components/bar" },
                  { "id": "walls", "slot": "wallpaper", "name": { "en": "Walls" }, "path": "components/walls" } ] }"#;

    fn f(path: &str, bytes: &[u8]) -> Entry {
        Entry {
            path: path.to_owned(),
            kind: EntryKind::File,
            bytes: bytes.to_vec(),
        }
    }
    fn d(path: &str) -> Entry {
        Entry {
            path: path.to_owned(),
            kind: EntryKind::Dir,
            bytes: Vec::new(),
        }
    }
    /// `len` bytes that start with `head`.
    fn sized(head: &[u8], len: usize) -> Vec<u8> {
        let mut b = head.to_vec();
        b.resize(len, b' ');
        b
    }

    /// A valid two-component pack (the files below are 5 and count toward
    /// L1-008), minus `drop`, plus `extra`; findings as `RULE@where`.
    fn run_with(drop: &[&str], extra: Vec<Entry>) -> Vec<String> {
        let mut entries = vec![
            f("winrice.json", MANIFEST.as_bytes()),
            d("preview"),
            f("preview/desktop.png", PNG),
            d("components"),
            d("components/bar"),
            f("components/bar/config.yaml", b"widgets: {}\n"),
            f("components/bar/styles.css", b".a { }\n"),
            d("components/walls"),
            f("components/walls/one.png", PNG),
        ];
        entries.retain(|e| !drop.contains(&e.path.as_str()));
        for x in extra {
            entries.retain(|e| e.path != x.path);
            entries.push(x);
        }
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        let report = validate(&PackTree { entries }, &Context::current());
        let mut v: Vec<String> = report
            .findings
            .iter()
            .map(|f| {
                let at = f.file.as_deref().or(f.path.as_deref()).unwrap_or("");
                format!("{}@{at}", f.rule)
            })
            .collect();
        v.sort();
        v
    }
    fn run(extra: Vec<Entry>) -> Vec<String> {
        run_with(&[], extra)
    }

    #[test]
    fn the_base_pack_is_clean() {
        assert_eq!(run(Vec::new()), Vec::<String>::new());
    }

    #[test]
    fn size_limits_hold_at_their_exact_value() {
        let cases: &[(&str, &[u8], usize, &str)] = &[
            (
                "components/bar/config.yaml",
                b"a: 1\n#",
                MAX_CONFIG,
                "config.yaml",
            ),
            (
                "components/bar/styles.css",
                b".a { }\n",
                MAX_STYLES,
                "styles.css",
            ),
            (
                "components/bar/assets/i.png",
                PNG,
                MAX_ASSET,
                "assets/i.png",
            ),
            (
                "components/bar/scripts/s.ps1",
                b"#",
                MAX_SCRIPT,
                "scripts/s.ps1",
            ),
            (
                "preview/desktop.png",
                PNG,
                MAX_PREVIEW,
                "preview/desktop.png",
            ),
            ("components/walls/one.png", PNG, MAX_WALLPAPER, "one.png"),
        ];
        // The limits themselves, written out (spec 004 §5.2).
        assert_eq!(
            [
                MAX_CONFIG,
                MAX_STYLES,
                MAX_ASSET,
                MAX_PREVIEW,
                MAX_WALLPAPER,
                MAX_SCRIPT
            ],
            [512 << 10, 1 << 20, 4 << 20, 4 << 20, 16 << 20, 256 << 10]
        );
        assert_eq!((MAX_PACK_BYTES, MAX_PACK_FILES), (128 << 20, 1_000));
        for (path, head, max, rel) in cases {
            let at = run(vec![f(path, &sized(head, *max))]);
            assert!(
                at.iter().all(|x| !x.starts_with("L1-007")),
                "{path}: {at:?}"
            );
            let over = run(vec![f(path, &sized(head, max + 1))]);
            assert!(over.contains(&format!("L1-007@{rel}")), "{path}: {over:?}");
        }
    }

    #[test]
    fn pack_totals_count_every_placed_file() {
        // 5 base files; fill to exactly MAX_PACK_FILES with assets.
        let mut fill = vec![d("components/bar/assets")];
        for i in 0..MAX_PACK_FILES - 6 {
            fill.push(f(&format!("components/bar/assets/{i}.png"), PNG));
        }
        let at = |x: Entry| {
            let mut v = fill.clone();
            v.push(x);
            run(v)
        };
        let ok = at(f("README.md", b"x"));
        assert!(ok.iter().all(|x| !x.starts_with("L1-008")), "{ok:?}");
        for extra in [
            f("LICENSE", b"x"),
            f("preview/two.png", PNG),
            f("components/walls/two.png", PNG),
        ] {
            let mut v = fill.clone();
            v.push(f("README.md", b"x"));
            let name = extra.path.clone();
            v.push(extra);
            assert!(run(v).iter().any(|x| x.starts_with("L1-008")), "{name}");
        }
        // Bytes: the base pack plus a README that reaches the limit exactly.
        let base: usize =
            MANIFEST.len() + PNG.len() * 2 + b"widgets: {}\n".len() + b".a { }\n".len();
        let readme = |n: usize| f("README.md", &vec![b'x'; n]);
        let ok = run(vec![readme(MAX_PACK_BYTES - base)]);
        assert!(ok.iter().all(|x| !x.starts_with("L1-008")), "{ok:?}");
        let mut big_preview = PNG.to_vec();
        big_preview.push(0);
        let mut big_wall = PNG.to_vec();
        big_wall.push(0);
        for extra in [
            readme(MAX_PACK_BYTES - base + 1),
            f("preview/desktop.png", &big_preview),
            f("components/walls/one.png", &big_wall),
        ] {
            let mut v = vec![readme(MAX_PACK_BYTES - base)];
            let name = extra.path.clone();
            if name != "README.md" {
                v.push(extra);
            } else {
                v = vec![extra];
            }
            assert!(run(v).iter().any(|x| x.starts_with("L1-008")), "{name}");
        }
    }

    #[test]
    fn preview_files_are_checked() {
        assert_eq!(
            run(vec![f("preview/a.gif", b"GIF89a")]),
            ["L1-004@preview/a.gif"]
        );
        assert_eq!(
            run(vec![d("preview/sub"), f("preview/sub/a.png", PNG)]),
            ["L1-004@preview/sub/a.png"]
        );
        assert_eq!(
            run(vec![f("preview/b.png", b"nope")]),
            ["L1-009@preview/b.png"]
        );
    }

    #[test]
    fn loose_files_and_odd_folders_are_placed_right() {
        assert_eq!(
            run(vec![f("components/readme.txt", b"x")]),
            ["L1-012@components/readme.txt"]
        );
        assert_eq!(
            run_with(
                &["components/bar/config.yaml"],
                vec![d("components/bar/config.yaml")]
            ),
            ["L1-005@config.yaml", "L1-006@config.yaml"]
        );
        assert_eq!(
            run_with(
                &["components/bar/styles.css"],
                vec![d("components/bar/styles.css")]
            ),
            ["L1-005@styles.css", "L1-006@styles.css"]
        );
        assert_eq!(
            run(vec![f("components/bar/scripts", b"x")]),
            ["L1-004@scripts"]
        );
        assert_eq!(
            run(vec![
                d("components/bar/scripts"),
                f("components/bar/scripts/s.ps1", b"#")
            ]),
            // L1 accepts it; no command names it (L4-027).
            ["L4-027@scripts/s.ps1"]
        );
        assert_eq!(
            run(vec![
                d("components/bar/scripts"),
                d("components/bar/scripts/sub"),
                d("components/bar/scripts/sub/deeper"),
                f("components/bar/scripts/sub/a.ps1", b"#"),
            ]),
            ["L1-006@scripts/sub"]
        );
    }

    #[test]
    fn wallpaper_components_are_checked() {
        assert_eq!(
            run(vec![f("components/walls/a.txt", b"x")]),
            ["L1-004@a.txt"]
        );
        assert_eq!(
            run(vec![f("components/walls/b.png", b"nope")]),
            ["L1-009@b.png"]
        );
        assert_eq!(run(vec![d("components/walls/sub")]), ["L1-006@sub"]);
        let no_image = ["components/walls/one.png"];
        assert_eq!(run_with(&no_image, Vec::new()), ["L1-005@"]);
        assert_eq!(
            run_with(&no_image, vec![d("components/walls/x.png")]),
            ["L1-005@", "L1-006@x.png"]
        );
        assert_eq!(
            run_with(
                &no_image,
                vec![
                    d("components/walls/sub"),
                    f("components/walls/sub/a.png", PNG)
                ]
            ),
            ["L1-005@", "L1-006@sub"]
        );
    }

    #[test]
    fn name_limits_hold_at_their_exact_value() {
        let long = |n: usize| format!("components/bar/assets/{}.png", "a".repeat(n - 26));
        assert_eq!(long(MAX_PATH_CHARS).chars().count(), MAX_PATH_CHARS);
        let ok = run(vec![
            d("components/bar/assets"),
            f(&long(MAX_PATH_CHARS), PNG),
        ]);
        assert!(ok.iter().all(|x| !x.starts_with("L1-003")), "{ok:?}");
        let bad = run(vec![
            d("components/bar/assets"),
            f(&long(MAX_PATH_CHARS + 1), PNG),
        ]);
        assert!(bad.iter().any(|x| x.starts_with("L1-003")), "{bad:?}");
        let deep = |n: usize| {
            let mut p = "components/bar/assets".to_owned();
            while p.split('/').count() < n {
                p.push_str("/d");
            }
            p + "/i.png"
        };
        assert_eq!(deep(MAX_DEPTH).split('/').count(), MAX_DEPTH + 1);
        assert!(
            run(vec![f(&deep(MAX_DEPTH), PNG)])
                .iter()
                .all(|x| !x.starts_with("L1-003"))
        );
        assert!(
            run(vec![f(&deep(MAX_DEPTH + 1), PNG)])
                .iter()
                .any(|x| x.starts_with("L1-003"))
        );
    }

    #[test]
    fn image_magic_bytes() {
        let webp = |len: usize| sized(b"RIFF\0\0\0\0WEBP", len);
        let good: &[(&str, Vec<u8>)] = &[
            ("a.jpg", b"\xFF\xD8\xFF".to_vec()),
            ("a.jpeg", b"\xFF\xD8\xFF".to_vec()),
            ("a.webp", webp(12)),
            ("a.gif", b"GIF87a".to_vec()),
            ("b.gif", b"GIF89a".to_vec()),
            ("a.ico", b"\x00\x00\x01\x00".to_vec()),
        ];
        let bad: &[(&str, Vec<u8>)] = &[
            ("a.jpg", PNG.to_vec()),
            ("a.jpeg", PNG.to_vec()),
            ("a.webp", b"RIFF\0\0\0\0WEBX".to_vec()),
            ("b.webp", b"RIFX\0\0\0\0WEBP".to_vec()),
            ("c.webp", b"RIFF\0\0\0\0WEB".to_vec()),
            ("a.gif", b"GIF88a".to_vec()),
            ("a.ico", PNG.to_vec()),
        ];
        for (name, bytes) in good {
            let r = run(vec![
                d("components/bar/assets"),
                f(&format!("components/bar/assets/{name}"), bytes),
            ]);
            assert_eq!(r, Vec::<String>::new(), "{name}");
        }
        for (name, bytes) in bad {
            let r = run(vec![
                d("components/bar/assets"),
                f(&format!("components/bar/assets/{name}"), bytes),
            ]);
            assert_eq!(r, [format!("L1-009@assets/{name}")], "{name}");
        }
    }
}
