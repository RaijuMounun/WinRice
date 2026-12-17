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
const MAX_CONFIG: usize = 512 * KIB;
const MAX_STYLES: usize = MIB;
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
            ["preview" | "components", ..] if segs.len() == 1 => {}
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
            ["scripts"] if !is_file => {}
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
            ["scripts", ..] => {} // below a subfolder already reported
            [_] if is_file => out.push(finding("L1-004", Severity::Error, owner, rel)),
            [_] => out.push(finding("L1-006", Severity::Error, owner, rel)),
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
    for s in segs {
        if s.contains(':') {
            return Some("stream");
        }
        if s.chars()
            .any(|c| c.is_control() || matches!(c, '<' | '>' | '"' | '|' | '?' | '*'))
        {
            return Some("character");
        }
        if s.ends_with('.') || s.ends_with(' ') {
            return Some("trailing");
        }
        if reserved(s) {
            return Some("reserved");
        }
    }
    None
}

/// Windows device names, with or without an extension (`NUL.txt` too).
fn reserved(segment: &str) -> bool {
    let stem = segment.split('.').next().unwrap_or("").trim_end();
    let upper = stem.to_uppercase();
    if matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    let mut chars = upper.chars();
    let head: String = chars.by_ref().take(3).collect();
    let tail: Vec<char> = chars.collect();
    (head == "COM" || head == "LPT")
        && tail.len() == 1
        && matches!(tail[0], '0'..='9' | '¹' | '²' | '³')
}

/// Folds a path the way NTFS compares names: each character upper-cased on
/// its own (simple mapping), so `σ` and `ς` collide as they do on disk.
fn fold(path: &str) -> String {
    path.chars()
        .map(|c| {
            let mut up = c.to_uppercase();
            match (up.next(), up.next()) {
                (Some(u), None) => u,
                _ => c,
            }
        })
        .collect()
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
    fn device_names() {
        for n in ["CON", "nul.txt", "COM1", "lpt9.png", "COM¹", "aux .css"] {
            assert!(reserved(n), "{n}");
        }
        for n in ["CONSOLE", "COM10", "nulls.txt", "config.yaml"] {
            assert!(!reserved(n), "{n}");
        }
    }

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
        assert_eq!(fold("a/σ.png"), fold("A/ς.PNG"));
        assert_eq!(fold("Styles.css"), fold("styles.css"));
        assert_ne!(fold("ß"), fold("ss"));
    }

    #[test]
    fn extensions() {
        assert_eq!(ext("a/B.PNG"), "png");
        assert_eq!(ext("a/.env"), "");
        assert_eq!(ext("LICENSE"), "");
    }
}
