//! L4 commands and policy (spec 004 §5.6): root keys (L4-001…003),
//! callbacks and keybindings (L4-010…015), named actions (§6.3) and
//! high-risk tagging (L4-033). Widgets, command items, secrets and labels
//! (L4-020…024, L4-030…032) are in `widgets`, placeholders and paths
//! (L4-025…027) in `paths`.
//!
//! [`check`] runs on the tree L3 accepted: it applies the `remove` and
//! `info` rewrites in place (both outputs get them) and returns the hits
//! and the command list. [`strip`] then turns a copy of that tree into the
//! without-commands output (§6.2). Both decide with the same functions, so
//! they can't disagree about what is a command.

use super::report::{Effect, Kind, Risk, Severity};
use super::schema::{Hit, join};
use super::yaml::{Node, Value};
use std::collections::BTreeMap;

/// The YASB 2.0.9 callback verbs of each widget type, read from its source
/// (`docs/research/2026-12-23-yasb-callback-verbs.md`).
const VERBS: &str = include_str!("../../data/yasb-2.0.9/callback-verbs.json");

/// Root keys a pack may set (L4-001); every other key YASB knows is
/// removed so YASB's default applies.
const ROOT_KEYS: [&str; 7] = [
    "system_colors",
    "tooltip",
    "bars",
    "widgets",
    "update_check",
    "komorebi",
    "glazewm",
];

/// Root sections whose `*_command` keys YASB runs from its tray menu (L4-003).
const TRAY: [&str; 2] = ["komorebi", "glazewm"];

/// YASB's `exec` targets that press keys instead of starting a process
/// (research §4); named actions kept as written.
const KEYSTROKES: [&str; 6] = [
    "start_menu",
    "quick_settings",
    "notification_center",
    "search",
    "widget",
    "launcher",
];

/// OBS control verbs (research §4).
const OBS: [&str; 11] = [
    "toggle_record",
    "start_record",
    "stop_record",
    "pause_record",
    "resume_record",
    "toggle_record_pause",
    "toggle_virtual_cam",
    "toggle_studio_mode",
    "toggle_stream",
    "start_stream",
    "stop_stream",
];

/// Shortcuts Windows or every app already uses (L4-015). Compared as sets
/// of `+`-separated names, case-insensitive. Data kept with the validator.
const RESERVED: &[&str] = &[
    "ctrl+a",
    "ctrl+c",
    "ctrl+v",
    "ctrl+x",
    "ctrl+y",
    "ctrl+z",
    "ctrl+s",
    "ctrl+alt+delete",
    "ctrl+alt+del",
    "ctrl+shift+esc",
    "alt+tab",
    "alt+shift+tab",
    "alt+f4",
    "alt+esc",
    "win+a",
    "win+d",
    "win+e",
    "win+i",
    "win+l",
    "win+m",
    "win+n",
    "win+r",
    "win+s",
    "win+v",
    "win+x",
    "win+tab",
    "win+shift+s",
];

/// A command-list entry before ids are given (they follow key-path order).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub kind: Kind,
    pub trigger: String,
    pub widget: Option<(String, String)>,
    pub path: String,
    pub line: u32,
    pub column: u32,
    /// The string as YASB would see it, unescaped.
    pub raw: String,
    pub effect: Effect,
    /// More of what the user consents to, for the digest only: a removed
    /// widget's whole entry (L4-020), so a change to it asks again.
    pub extra: Option<String>,
    /// For a removed widget, the lists it was named in (§6.1).
    pub removed_from: Vec<String>,
}

/// What [`check`] found.
#[derive(Debug, Default)]
pub struct Found {
    pub hits: Vec<Hit>,
    pub commands: Vec<Draft>,
    /// Key paths of other strings a command runs with (a home item's
    /// `args`): they may name a script too (L4-026).
    pub command_strings: Vec<String>,
}

/// How a callback or hotkey action string is handled.
#[derive(Debug, PartialEq, Eq)]
enum Class {
    /// A verb the widget has that starts nothing (L4-010).
    Allowed,
    /// A named action (§6.3), written as this canonical string (L4-011).
    Named(String),
    /// Goes to the command list (L4-012, L4-013).
    Strip(Kind),
}

/// L4 on a tree L3 accepted; see the module comment.
pub fn check(root: &mut Node) -> Found {
    let mut found = Found::default();
    let Value::Map(pairs) = &mut root.value else {
        return found;
    };
    root_keys(pairs, &mut found);
    if let Some(widgets) = map_mut(pairs, "widgets") {
        for (name, w) in widgets {
            widget(name, w, &mut found);
        }
    }
    super::widgets::check(root, &mut found);
    found
}

/// Turns the checked tree into the without-commands output (§6.2).
pub fn strip(root: &mut Node) {
    super::widgets::strip(root);
    let Value::Map(pairs) = &mut root.value else {
        return;
    };
    for section in TRAY {
        if let Some(m) = map_mut(pairs, section) {
            m.retain(|(k, v)| !tray_command(k, v));
        }
    }
    let Some(widgets) = map_mut(pairs, "widgets") else {
        return;
    };
    for (_, w) in widgets {
        let Some(ty) = widget_type(w) else { continue };
        let Some(options) = options_mut(w) else {
            continue;
        };
        if let Some(cbs) = map_mut(options, "callbacks") {
            for (key, cb) in cbs.iter_mut() {
                if key.starts_with("on_")
                    && let Value::Str(s) = &cb.value
                    && matches!(classify(&ty, s), Class::Strip(_))
                {
                    cb.value = Value::Str("do_nothing".to_owned());
                }
            }
        }
        if let Some(Node {
            value: Value::Seq(bindings),
            ..
        }) = get_mut(options, "keybindings")
        {
            bindings
                .retain(|b| !matches!(action(b).map(|a| classify(&ty, a)), Some(Class::Strip(_))));
        }
    }
}

/// L4-001, L4-002, L4-003.
fn root_keys(pairs: &mut Vec<(String, Node)>, found: &mut Found) {
    let mut kept = Vec::with_capacity(pairs.len() + 1);
    for (key, node) in std::mem::take(pairs) {
        if ROOT_KEYS.contains(&key.as_str()) {
            kept.push((key, node));
        } else {
            found.hits.push(hit(
                "L4-001",
                Severity::Remove,
                &node,
                join("", &key),
                vec![("key", key.clone())],
            ));
        }
    }
    *pairs = kept;
    match pairs.iter_mut().find(|(k, _)| k == "update_check") {
        Some((_, node)) => {
            if node.value == Value::Bool(true) {
                found.hits.push(hit(
                    "L4-002",
                    Severity::Info,
                    node,
                    "update_check".to_owned(),
                    Vec::new(),
                ));
            }
            node.value = Value::Bool(false);
        }
        None => pairs.push((
            "update_check".to_owned(),
            Node {
                value: Value::Bool(false),
                line: 1,
                column: 1,
            },
        )),
    }
    for section in TRAY {
        let Some(m) = map_mut(pairs, section) else {
            continue;
        };
        for (key, node) in m.iter() {
            if !tray_command(key, node) {
                continue;
            }
            let Value::Str(raw) = &node.value else {
                continue;
            };
            let path = join(&join("", section), key);
            found.hits.push(hit(
                "L4-003",
                Severity::Strip,
                node,
                path.clone(),
                Vec::new(),
            ));
            found.commands.push(Draft {
                kind: Kind::Command,
                trigger: "tray-menu".to_owned(),
                widget: None,
                path,
                line: node.line,
                column: node.column,
                raw: raw.clone(),
                effect: Effect::KeyRemoved,
                extra: None,
                removed_from: Vec::new(),
            });
        }
    }
}

/// A root `komorebi`/`glazewm` `*_command` key with a value (L4-003).
fn tray_command(key: &str, node: &Node) -> bool {
    key.ends_with("_command") && matches!(&node.value, Value::Str(s) if !s.is_empty())
}

/// Callbacks and keybindings of one widget instance.
fn widget(name: &str, w: &mut Node, found: &mut Found) {
    let Some(ty) = widget_type(w) else { return };
    let Some(options) = options_mut(w) else {
        return;
    };
    let base = join(&join("widgets", name), "options");
    let owner = Some((name.to_owned(), ty.clone()));
    if let Some(cbs) = map_mut(options, "callbacks") {
        let at = join(&base, "callbacks");
        for (key, cb) in cbs.iter_mut() {
            let Some(side) = key.strip_prefix("on_") else {
                continue;
            };
            let Value::Str(s) = &cb.value else { continue };
            let path = join(&at, key);
            match classify(&ty, s) {
                Class::Allowed => {}
                Class::Named(canonical) => {
                    found.hits.push(hit(
                        "L4-011",
                        Severity::Info,
                        cb,
                        path,
                        vec![("action", canonical.clone())],
                    ));
                    cb.value = Value::Str(canonical);
                }
                Class::Strip(kind) => {
                    found.hits.push(hit(
                        "L4-012",
                        Severity::Strip,
                        cb,
                        path.clone(),
                        vec![("verb", verb(s).to_owned())],
                    ));
                    found.commands.push(Draft {
                        kind,
                        trigger: format!("click-{side}"),
                        widget: owner.clone(),
                        path,
                        line: cb.line,
                        column: cb.column,
                        raw: s.clone(),
                        effect: Effect::CallbackNeutralized,
                        extra: None,
                        removed_from: Vec::new(),
                    });
                }
            }
        }
    }
    let at = join(&base, "keybindings");
    if let Some(Node {
        value: Value::Seq(bindings),
        ..
    }) = get_mut(options, "keybindings")
    {
        let mut kept = Vec::with_capacity(bindings.len());
        for (i, mut b) in std::mem::take(bindings).into_iter().enumerate() {
            let path = format!("{at}[{i}]");
            if !binding(&ty, &mut b, &path, owner.as_ref(), found) {
                kept.push(b);
            }
        }
        *bindings = kept;
    }
}

/// L4-013, L4-014, L4-015 on one keybinding; whether it is removed from
/// both outputs.
fn binding(
    ty: &str,
    b: &mut Node,
    path: &str,
    owner: Option<&(String, String)>,
    found: &mut Found,
) -> bool {
    let keys = match get(map(b), "keys") {
        Some(Node {
            value: Value::Str(k),
            ..
        }) => k.clone(),
        _ => String::new(),
    };
    let set = key_set(&keys);
    // A reserved shortcut is named as such even when it is also weak.
    if RESERVED.iter().any(|r| key_set(r) == set) {
        found.hits.push(hit(
            "L4-015",
            Severity::Remove,
            b,
            path.to_owned(),
            vec![("keys", keys)],
        ));
        return true;
    }
    // A non-ASCII name could turn into another key when YASB upper-cases it
    // (`ſ` → `S`), so it counts as weak.
    if !keys.is_ascii() || !strong(&set) {
        found.hits.push(hit(
            "L4-014",
            Severity::Remove,
            b,
            path.to_owned(),
            vec![("keys", keys)],
        ));
        return true;
    }
    let Value::Map(pairs) = &mut b.value else {
        return false;
    };
    let Some(a) = get_mut(pairs, "action") else {
        return false;
    };
    let Value::Str(s) = &a.value else {
        return false;
    };
    let at = join(path, "action");
    match classify(ty, s) {
        Class::Allowed => {}
        Class::Named(canonical) => {
            found.hits.push(hit(
                "L4-011",
                Severity::Info,
                a,
                at,
                vec![("action", canonical.clone())],
            ));
            a.value = Value::Str(canonical);
        }
        Class::Strip(kind) => {
            found.hits.push(hit(
                "L4-013",
                Severity::Strip,
                a,
                at.clone(),
                vec![("verb", verb(s).to_owned())],
            ));
            found.commands.push(Draft {
                kind,
                trigger: format!("hotkey {}", display(&keys)),
                widget: owner.cloned(),
                path: at,
                line: a.line,
                column: a.column,
                raw: s.clone(),
                effect: Effect::BindingRemoved,
                extra: None,
                removed_from: Vec::new(),
            });
        }
    }
    false
}

/// The names of a `keys` string as YASB's `parse_hotkey` reads them:
/// lower-cased and trimmed, empty parts dropped, `windows`/`super`/`meta`
/// as `win` and `control` as `ctrl` (PR 14 review).
fn key_set(keys: &str) -> std::collections::BTreeSet<String> {
    keys.split('+')
        .map(|k| k.trim().to_ascii_lowercase())
        .filter(|k| !k.is_empty())
        .map(|k| match k.as_str() {
            "windows" | "super" | "meta" => "win".to_owned(),
            "control" => "ctrl".to_owned(),
            _ => k,
        })
        .collect()
}

/// `win`, or `ctrl` with `alt`, or `alt` with `shift` (L4-014).
fn strong(set: &std::collections::BTreeSet<String>) -> bool {
    let has = |k: &str| set.contains(k);
    has("win") || (has("ctrl") && has("alt")) || (has("alt") && has("shift"))
}

/// A keybinding's action string.
fn action(b: &Node) -> Option<&str> {
    match get(map(b), "action") {
        Some(Node {
            value: Value::Str(s),
            ..
        }) => Some(s),
        _ => None,
    }
}

/// YASB's tokenizer (`BaseWidget._run_callback`, research §4): with a space,
/// the matches of `".+?"|[^ ]+` with the quotes stripped; without one, the
/// whole string.
fn tokens(s: &str) -> Vec<String> {
    if !s.contains(' ') {
        return vec![s.to_owned()];
    }
    let c: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut rest: &[char] = &c;
    while let Some((&first, tail)) = rest.split_first() {
        if first == ' ' {
            rest = tail;
            continue;
        }
        // `".+?"`: a quote, at least one character that isn't a newline,
        // and the nearest quote after it; otherwise `[^ ]+`.
        let quoted = if first == '"' {
            tail.iter()
                .take_while(|ch| **ch != '\n')
                .skip(1)
                .position(|ch| *ch == '"')
                .map(|p| p + 3)
        } else {
            None
        };
        let len =
            quoted.unwrap_or_else(|| rest.iter().position(|ch| *ch == ' ').unwrap_or(rest.len()));
        // Never zero, so the loop always moves on.
        let (token, after) = rest.split_at(len.max(1));
        out.push(token.iter().collect::<String>());
        rest = after;
    }
    out.into_iter()
        .map(|t| t.trim_matches('"').to_owned())
        .collect()
}

/// The `callback_parser` fuzz target (`pack::fuzz`): the tokenizer, the
/// classification for widget types with argument rules, and the risk
/// patterns, on any string.
pub(super) fn fuzz_callback(s: &str) {
    let t = tokens(s);
    if !s.contains(' ') {
        assert_eq!(t, [s], "a string without a space is one token");
    }
    assert_eq!(verb(s), t.first().cloned().unwrap_or_default());
    for ty in [
        "yasb.clock.ClockWidget",
        "yasb.windows_desktops.WorkspaceWidget",
        "yasb.weather.WeatherWidget",
        "yasb.wallpapers.WallpapersWidget",
    ] {
        let _ = classify(ty, s);
    }
    let _ = risk(s);
    let _ = display(s);
}

/// The verb of a callback string (its first token).
fn verb(s: &str) -> String {
    tokens(s).into_iter().next().unwrap_or_default()
}

/// L4-010…013: how a callback or hotkey action of a widget type is handled.
/// Arguments are allowed only in the shapes L4-010 names (user, 2026-12-23).
fn classify(ty: &str, s: &str) -> Class {
    let t = tokens(s);
    let v = t.first().map_or("", String::as_str);
    if v == "exec" {
        return named(&t).map_or(Class::Strip(Kind::Command), Class::Named);
    }
    if v == "exec_custom" {
        return Class::Strip(Kind::Command);
    }
    if v == "open_media_source" || v == "open_cgm" {
        return Class::Strip(Kind::Open);
    }
    let window = ["empty_bin", "close_app"].contains(&v)
        || v.starts_with("delete_")
        || v.starts_with("move_window_")
        || OBS.contains(&v);
    if window || !has_verb(ty, v) {
        return Class::Strip(Kind::Action);
    }
    match (ty, v, &t[1..]) {
        (_, _, []) => Class::Allowed,
        ("yasb.windows_desktops.WorkspaceWidget", "switch_desktop", [n])
            if (1..=2).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()) =>
        {
            Class::Allowed
        }
        ("yasb.weather.WeatherWidget" | "yasb.open_meteo.OpenMeteoWidget", "update_label", [n])
            if !n.is_empty()
                && n.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') =>
        {
            Class::Allowed
        }
        // YASB pastes this path into the `run_after` shell commands.
        (_, "change_wallpaper", _) => Class::Strip(Kind::Command),
        _ => Class::Strip(Kind::Action),
    }
}

/// The named-action table (§6.3): the canonical string for an `exec`
/// call's tokens, if they match an entry exactly.
fn named(t: &[String]) -> Option<String> {
    let low: Vec<String> = t.iter().map(|s| s.to_ascii_lowercase()).collect();
    let low: Vec<&str> = low.iter().map(String::as_str).collect();
    let cmd = |s: &str| s == "cmd" || s == "cmd.exe";
    let taskmgr = |s: &str| s == "taskmgr" || s == "taskmgr.exe";
    match (t, low.as_slice()) {
        ([_, k], _) if KEYSTROKES.contains(&k.as_str()) => Some(format!("exec {k}")),
        (_, [_, p]) if taskmgr(p) => Some("exec taskmgr".to_owned()),
        (_, [_, c, "/c", p]) if cmd(c) && taskmgr(p) => Some("exec taskmgr".to_owned()),
        ([_, _, _, _, page], [_, c, "/c", "start", _]) if cmd(c) => {
            let page = page.strip_prefix("ms-settings:")?;
            let ok = !page.is_empty()
                && page
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
            ok.then(|| format!("exec cmd /c start ms-settings:{page}"))
        }
        _ => None,
    }
}

/// Whether YASB 2.0.9's widget type registers this verb (the table holds
/// the base verbs `default`, `do_nothing` and `exec` of every type).
fn has_verb(ty: &str, verb: &str) -> bool {
    static TABLE: std::sync::OnceLock<BTreeMap<String, Vec<String>>> = std::sync::OnceLock::new();
    TABLE
        .get_or_init(|| serde_json::from_str(VERBS).unwrap_or_default())
        .get(ty)
        .is_some_and(|v| v.iter().any(|x| x == verb))
}

/// High-risk patterns in a command (L4-033, §6.1); the list is data.
#[must_use]
pub fn risk(raw: &str) -> (Risk, Vec<&'static str>) {
    let low = raw.to_lowercase();
    // Shell separators split words too: `echo&curl` runs `curl`.
    let toks: Vec<&str> = low
        .split(|c: char| c.is_whitespace() || "&|();^<>".contains(c))
        .filter(|t| !t.is_empty())
        .collect();
    let base = |t: &str| {
        let t = t.trim_matches(['"', '\'']);
        let t = t.rsplit(['\\', '/']).next().unwrap_or(t);
        t.strip_suffix(".exe").unwrap_or(t).to_owned()
    };
    let param = |t: &str| {
        t.strip_prefix('-')
            .or_else(|| t.strip_prefix('/'))
            .map(str::to_owned)
    };
    let prefix_of = |p: &str, full: &str, min: usize| p.len() >= min && full.starts_with(p);
    let mut found = Vec::new();
    let download = low.contains("http://")
        || low.contains("https://")
        || low.contains("invoke-webrequest")
        || low.contains("start-bitstransfer")
        || low.contains("bitsadmin")
        || (low.contains("certutil") && low.contains("urlcache"))
        || toks
            .iter()
            .any(|t| ["iwr", "curl", "wget"].contains(&base(t).as_str()));
    if download {
        found.push("download");
    }
    let encoded = low.contains("frombase64string")
        || toks
            .iter()
            .any(|t| param(t).is_some_and(|p| p == "ec" || prefix_of(&p, "encodedcommand", 1)));
    if encoded {
        found.push("encoded-powershell");
    }
    let bypass = toks.windows(2).any(|w| {
        param(w[0]).is_some_and(|p| p == "ep" || prefix_of(&p, "executionpolicy", 2))
            && matches!(w[1].trim_matches(['"', '\'']), "bypass" | "unrestricted")
    });
    if bypass {
        found.push("execution-policy-bypass");
    }
    if toks.iter().any(|t| {
        ["wscript", "cscript", "mshta", "rundll32", "regsvr32"].contains(&base(t).as_str())
    }) {
        found.push("script-host");
    }
    if env_var(raw) {
        found.push("env-expansion");
    }
    if raw.chars().any(hidden) {
        found.push("hidden-characters");
    }
    if found.is_empty() {
        (Risk::Normal, found)
    } else {
        (Risk::High, found)
    }
}

/// A `%NAME%` that `cmd.exe` expands.
fn env_var(s: &str) -> bool {
    let parts: Vec<&str> = s.split('%').collect();
    parts.len() >= 3
        && parts[1..parts.len() - 1].iter().any(|p| {
            p.chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

/// Bidirectional, zero-width and other invisible characters.
fn hidden(c: char) -> bool {
    matches!(
        c,
        '\u{AD}'
            | '\u{061C}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
            | '\u{E0000}'..='\u{E007F}'
    )
}

/// The raw command for display: non-printing and hidden characters as
/// `\u{…}` (§6.1), and a literal `\u{` with its backslash doubled so it
/// can't pass for one. For people only: the digest uses the raw string.
#[must_use]
pub fn display(raw: &str) -> String {
    raw.char_indices()
        .map(|(i, c)| {
            if c.is_control() || hidden(c) {
                format!("\\u{{{:X}}}", u32::from(c))
            } else if raw[i..].starts_with("\\u{") {
                "\\\\".to_owned()
            } else {
                c.to_string()
            }
        })
        .collect()
}

pub(super) fn hit(
    rule: &'static str,
    severity: Severity,
    node: &Node,
    path: String,
    args: Vec<(&'static str, String)>,
) -> Hit {
    Hit {
        rule,
        severity,
        line: node.line,
        column: node.column,
        path,
        args,
    }
}

pub(super) fn widget_type(w: &Node) -> Option<String> {
    match get(map(w), "type") {
        Some(Node {
            value: Value::Str(t),
            ..
        }) => Some(t.clone()),
        _ => None,
    }
}

pub(super) fn options_mut(w: &mut Node) -> Option<&mut Vec<(String, Node)>> {
    match &mut w.value {
        Value::Map(m) => map_mut(m, "options"),
        _ => None,
    }
}

pub(super) fn map(n: &Node) -> &[(String, Node)] {
    match &n.value {
        Value::Map(m) => m,
        _ => &[],
    }
}

pub(super) fn get<'a>(pairs: &'a [(String, Node)], key: &str) -> Option<&'a Node> {
    pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

pub(super) fn get_mut<'a>(pairs: &'a mut [(String, Node)], key: &str) -> Option<&'a mut Node> {
    pairs.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v)
}

pub(super) fn map_mut<'a>(
    pairs: &'a mut [(String, Node)],
    key: &str,
) -> Option<&'a mut Vec<(String, Node)>> {
    match get_mut(pairs, key) {
        Some(Node {
            value: Value::Map(m),
            ..
        }) => Some(m),
        _ => None,
    }
}

#[cfg(test)]
#[path = "policy_tests.rs"]
mod tests;
