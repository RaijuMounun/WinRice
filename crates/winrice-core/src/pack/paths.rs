//! L4-025…027 (spec 004 §5.6, spec 001 §3): `${COMPONENT}` placeholders
//! and the pack paths they name.
//!
//! A placeholder may start a `wallpapers.image_path` entry (a folder) or an
//! `applications.app_list[].icon` (a file), inside `assets/` of a YASB
//! component or inside a wallpaper component (L4-025), or a token of a
//! command string that names a file in this component's `scripts/`
//! (L4-026). Anywhere else it is refused. Scripts nothing names are noted
//! (L4-027).
//!
//! Values are told apart by key path. A path is capped at 256 bytes, so two
//! very long paths can share one; then both are checked the stricter way
//! or still have to name an existing script, so the cap opens nothing.

use super::manifest::{Component, Manifest};
use super::policy::{get, map, widget_type};
use super::report::Severity;
use super::schema::{Hit, join};
use super::tree::PackTree;
use super::yaml::{Node, Value};
use std::collections::{BTreeMap, BTreeSet};

/// What every placeholder starts with.
pub const PLACEHOLDER: &str = "${COMPONENT";

const WALLPAPERS: &str = "yasb.wallpapers.WallpapersWidget";
const APPLICATIONS: &str = "yasb.applications.ApplicationsWidget";

/// What a placeholder value must name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Want {
    /// A folder of images (`image_path`).
    Folder,
    /// An image file (`icon`).
    File,
    /// A file in this component's `scripts/`.
    Script,
}

/// A use of another component of the pack, which must not be rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ref {
    pub id: String,
    pub line: u32,
    pub column: u32,
    pub path: String,
}

#[derive(Debug, Default)]
pub struct Found {
    pub hits: Vec<Hit>,
    pub refs: Vec<Ref>,
    /// Files in `scripts/` no command names, relative to the component.
    pub unused: Vec<String>,
}

/// The pack around the component being checked.
pub struct Pack<'a> {
    pub tree: &'a PackTree,
    pub manifest: &'a Manifest,
    pub me: &'a Component,
}

/// Runs L4-025…027 on a checked config. `commands` holds the key paths of
/// the strings that are commands (command-list entries of kind `command`).
pub fn check(root: &Node, pack: &Pack<'_>, commands: &BTreeSet<String>) -> Found {
    let mut found = Found::default();
    let targets = targets(root);
    let mut scripts = BTreeSet::new();
    walk(root, "", pack, &targets, commands, &mut scripts, &mut found);
    let prefix = format!("{}/scripts/", pack.me.path);
    for e in &pack.tree.entries {
        if e.kind == super::tree::EntryKind::File
            && e.path
                .strip_prefix(&prefix)
                .is_some_and(|name| !name.contains('/') && script(name))
            && !scripts.contains(&e.path)
        {
            found
                .unused
                .push(e.path[pack.me.path.len() + 1..].to_owned());
        }
    }
    found.unused.sort();
    found
}

/// The key paths of the values L4-025 checks, with what each must name.
fn targets(root: &Node) -> BTreeMap<String, Want> {
    let mut out = BTreeMap::new();
    let Some(widgets) = get(map(root), "widgets") else {
        return out;
    };
    for (name, w) in map(widgets) {
        let base = join(&join("widgets", name), "options");
        let options = get(map(w), "options").map_or(&[][..], map);
        match widget_type(w).as_deref() {
            Some(WALLPAPERS) => {
                let path = join(&base, "image_path");
                match get(options, "image_path").map(|n| &n.value) {
                    Some(Value::Seq(items)) => {
                        for i in 0..items.len() {
                            out.insert(format!("{path}[{i}]"), Want::Folder);
                        }
                    }
                    Some(_) => {
                        out.insert(path, Want::Folder);
                    }
                    None => {}
                }
            }
            Some(APPLICATIONS) => {
                if let Some(Node {
                    value: Value::Seq(apps),
                    ..
                }) = get(options, "app_list")
                {
                    let list = join(&base, "app_list");
                    for i in 0..apps.len() {
                        out.insert(join(&format!("{list}[{i}]"), "icon"), Want::File);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn walk(
    node: &Node,
    path: &str,
    pack: &Pack<'_>,
    targets: &BTreeMap<String, Want>,
    commands: &BTreeSet<String>,
    scripts: &mut BTreeSet<String>,
    found: &mut Found,
) {
    match &node.value {
        Value::Map(pairs) => {
            for (k, v) in pairs {
                let p = join(path, k);
                // A key is never a place a path goes (PR 22 review finding 1).
                if k.contains(PLACEHOLDER) {
                    found.hits.push(err("L4-026", v, &p, "not_allowed_here"));
                }
                walk(v, &p, pack, targets, commands, scripts, found);
            }
        }
        Value::Seq(items) => {
            for (i, v) in items.iter().enumerate() {
                let p = format!("{path}[{i}]");
                walk(v, &p, pack, targets, commands, scripts, found);
            }
        }
        Value::Str(s) => {
            if let Some(&want) = targets.get(path) {
                match resolve(s, want, pack) {
                    Ok((_, Some(id))) => found.refs.push(Ref {
                        id,
                        line: node.line,
                        column: node.column,
                        path: path.to_owned(),
                    }),
                    Ok(_) => {}
                    Err(problem) => found.hits.push(err("L4-025", node, path, problem)),
                }
            } else if s.contains(PLACEHOLDER) {
                if commands.contains(path) {
                    command(s, node, path, pack, scripts, found);
                } else {
                    found
                        .hits
                        .push(err("L4-026", node, path, "not_allowed_here"));
                }
            }
        }
        _ => {}
    }
}

/// L4-026 on a command string: each placeholder starts a token and names
/// an existing file in this component's `scripts/`.
fn command(
    s: &str,
    node: &Node,
    path: &str,
    pack: &Pack<'_>,
    scripts: &mut BTreeSet<String>,
    found: &mut Found,
) {
    let edge = |c: char| c.is_whitespace() || c == '"' || c == '\'';
    for (i, _) in s.match_indices(PLACEHOLDER) {
        let starts = s[..i].chars().next_back().is_none_or(edge);
        let token = s[i..].split(edge).next().unwrap_or("");
        let problem = if starts {
            match resolve(token, Want::Script, pack) {
                Ok((full, _)) => {
                    scripts.insert(full);
                    continue;
                }
                Err(p) => p,
            }
        } else {
            "inside_a_token"
        };
        found.hits.push(err("L4-026", node, path, problem));
    }
}

/// A script type L1 allows (spec 001 §3); other files there are L1's.
fn script(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    [".ps1", ".bat", ".cmd", ".vbs"]
        .iter()
        .any(|e| low.ends_with(e))
}

fn err(rule: &'static str, node: &Node, path: &str, problem: &str) -> Hit {
    Hit {
        rule,
        severity: Severity::Error,
        line: node.line,
        column: node.column,
        path: path.to_owned(),
        args: vec![("problem", problem.to_owned())],
    }
}

/// The pack path a placeholder value names, and the other component it
/// uses, if it is a valid one for `want`; else why not.
fn resolve(
    value: &str,
    want: Want,
    pack: &Pack<'_>,
) -> Result<(String, Option<String>), &'static str> {
    let rest = value.strip_prefix(PLACEHOLDER).ok_or("not_a_placeholder")?;
    let (comp, rest) = if let Some(r) = rest.strip_prefix('}') {
        (pack.me, r)
    } else {
        let r = rest.strip_prefix(':').ok_or("not_a_placeholder")?;
        let (id, r) = r.split_once('}').ok_or("not_a_placeholder")?;
        let c = pack
            .manifest
            .components
            .iter()
            .find(|c| c.id == id)
            .ok_or("unknown_component")?;
        (c, r)
    };
    let segments: Vec<&str> = match rest {
        "" => Vec::new(),
        r => r.strip_prefix('/').ok_or("bad_path")?.split('/').collect(),
    };
    let bad = |s: &&str| {
        s.is_empty()
            || *s == "."
            || *s == ".."
            || s.chars()
                .any(|c| c.is_control() || "\\:%~$*?\"<>|".contains(c))
    };
    if segments.iter().any(bad) {
        return Err("bad_path");
    }
    let inside = match want {
        Want::Script => {
            // `scripts/` is flat (L1-006).
            comp.id == pack.me.id && segments.len() == 2 && segments[0] == "scripts"
        }
        Want::Folder | Want::File => {
            comp.slot == "wallpaper" || segments.first() == Some(&"assets")
        }
    };
    if !inside {
        return Err("outside");
    }
    let full = std::iter::once(comp.path.as_str())
        .chain(segments)
        .collect::<Vec<_>>()
        .join("/");
    let exists = match want {
        Want::Folder => pack.tree.is_dir(&full),
        Want::File | Want::Script => pack.tree.file(&full).is_some(),
    };
    if !exists {
        return Err("missing");
    }
    let other = (comp.id != pack.me.id).then(|| comp.id.clone());
    Ok((full, other))
}

#[cfg(test)]
#[path = "paths_tests.rs"]
mod tests;
