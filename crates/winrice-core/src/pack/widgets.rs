//! L4 on widgets (spec 004 §5.6): default-deny types (L4-020), command
//! items (L4-021), `data_path` (L4-022), secrets (L4-023), server URLs
//! (L4-024), system reach (L4-030), wallpaper rotation (L4-031) and label
//! markup (L4-032).
//!
//! [`check`] reads the tree L3 accepted and adds hits and command-list
//! entries; [`strip`] applies their effects to the without-commands copy
//! (§6.2). Both decide with the same predicates.

use super::policy::{Draft, Found, get, get_mut, hit, map, map_mut, widget_type};
use super::report::{Effect, Kind, Severity};
use super::schema::join;
use super::yaml::{Node, Value};

const CUSTOM: &str = "yasb.custom.CustomWidget";
const WALLPAPERS: &str = "yasb.wallpapers.WallpapersWidget";
const HOME: &str = "yasb.home.HomeWidget";
const CONTROL_CENTER: &str = "yasb.control_center.ControlCenterWidget";
const GROUPER: &str = "yasb.grouper.GrouperWidget";
const GLUCOSE: &str = "yasb.glucose_monitor.GlucoseMonitor";
const OBS: &str = "yasb.obs.ObsWidget";

/// Default-deny widget types (research §11.3), each with its entry's kind
/// and trigger. Launchers start what their menus list (`widget-ui`); the
/// others reach the network, credentials or private data when they load.
/// `CustomWidget`'s trigger comes from its `exec_options`.
const DENY: [(&str, Kind, &str); 16] = [
    (CUSTOM, Kind::Command, "startup"),
    (
        "yasb.applications.ApplicationsWidget",
        Kind::Command,
        "widget-ui",
    ),
    ("yasb.launchpad.LaunchpadWidget", Kind::Command, "widget-ui"),
    (
        "yasb.quick_launch.QuickLaunchWidget",
        Kind::Command,
        "widget-ui",
    ),
    ("yasb.vscode.VSCodeWidget", Kind::Command, "widget-ui"),
    (
        "komorebi.control.KomorebiControlWidget",
        Kind::Command,
        "widget-ui",
    ),
    ("yasb.cava.CavaWidget", Kind::Command, "startup"),
    ("yasb.codex_usage.CodexUsageWidget", Kind::Widget, "startup"),
    (
        "yasb.claude_usage.ClaudeUsageWidget",
        Kind::Widget,
        "startup",
    ),
    ("yasb.copilot.CopilotWidget", Kind::Widget, "startup"),
    ("yasb.github.GithubWidget", Kind::Widget, "startup"),
    ("yasb.server_monitor.ServerMonitor", Kind::Widget, "startup"),
    (GLUCOSE, Kind::Widget, "startup"),
    (
        "yasb.libre_monitor.LibreHardwareMonitorWidget",
        Kind::Widget,
        "startup",
    ),
    (OBS, Kind::Widget, "startup"),
    (
        "yasb.update_check.UpdateCheckWidget",
        Kind::Widget,
        "startup",
    ),
];

/// Widgets with system reach that run only YASB's code (L4-030); `home`
/// counts while its built-in power items are on.
const SYSTEM_REACH: [&str; 3] = [
    "yasb.systray.SystrayWidget",
    "yasb.notifications.NotificationsWidget",
    "yasb.power_menu.PowerMenuWidget",
];

/// Widget types with a `data_path` (L4-022).
const DATA_PATH: [&str; 2] = ["yasb.notes.NotesWidget", "yasb.todo.TodoWidget"];

/// The entry of a default-deny type, if `ty` is one.
fn deny(ty: &str) -> Option<(Kind, &'static str)> {
    DENY.iter().find(|d| d.0 == ty).map(|d| (d.1, d.2))
}

/// One command item of a list (L4-021).
struct Item {
    /// The key of the command string inside the item, if it is a map.
    key: Option<&'static str>,
    raw: String,
    kind: Kind,
}

type Pick = fn(&Node) -> Option<Item>;

/// Where a widget type keeps its command items, which entries are ones,
/// and their trigger.
fn command_list(ty: &str) -> Option<(&'static [&'static str], Pick, &'static str)> {
    match ty {
        WALLPAPERS => Some((&["run_after"], run_after_item, "wallpaper-change")),
        HOME => Some((&["menu_list"], menu_item, "widget-ui")),
        CONTROL_CENTER => Some((
            &["sections", "quick_actions", "actions"],
            action_item,
            "widget-ui",
        )),
        _ => None,
    }
}

fn text(n: Option<&Node>) -> Option<&str> {
    match n {
        Some(Node {
            value: Value::Str(s),
            ..
        }) if !s.is_empty() => Some(s),
        _ => None,
    }
}

/// Every `run_after` entry is a shell command.
fn run_after_item(n: &Node) -> Option<Item> {
    text(Some(n)).map(|s| Item {
        key: None,
        raw: s.to_owned(),
        kind: Kind::Command,
    })
}

/// A `home.menu_list` entry with a `command` (and its `args`), a `uri` or a
/// `path`.
fn menu_item(n: &Node) -> Option<Item> {
    let m = map(n);
    if let Some(c) = text(get(m, "command")) {
        let mut raw = c.to_owned();
        if let Some(Node {
            value: Value::Seq(args),
            ..
        }) = get(m, "args")
        {
            for a in args {
                if let Value::Str(a) = &a.value {
                    raw.push(' ');
                    raw.push_str(a);
                }
            }
        }
        return Some(Item {
            key: Some("command"),
            raw,
            kind: Kind::Command,
        });
    }
    ["uri", "path"].into_iter().find_map(|k| {
        text(get(m, k)).map(|s| Item {
            key: Some(k),
            raw: s.to_owned(),
            kind: Kind::Open,
        })
    })
}

/// A control-center quick action with a `command`.
fn action_item(n: &Node) -> Option<Item> {
    text(get(map(n), "command")).map(|s| Item {
        key: Some("command"),
        raw: s.to_owned(),
        kind: Kind::Command,
    })
}

/// The node at a key path below `pairs`.
fn at<'a>(pairs: &'a [(String, Node)], keys: &[&str]) -> Option<&'a Node> {
    let (first, rest) = keys.split_first()?;
    let n = get(pairs, first)?;
    if rest.is_empty() {
        Some(n)
    } else {
        at(map(n), rest)
    }
}

fn at_mut<'a>(pairs: &'a mut [(String, Node)], keys: &[&str]) -> Option<&'a mut Node> {
    let (first, rest) = keys.split_first()?;
    let n = get_mut(pairs, first)?;
    if rest.is_empty() {
        return Some(n);
    }
    match &mut n.value {
        Value::Map(m) => at_mut(m, rest),
        _ => None,
    }
}

/// A `notes`/`todo` `data_path` that is set (L4-022).
fn data_path<'a>(ty: &str, options: &'a [(String, Node)]) -> Option<&'a Node> {
    let n = get(options, "data_path")?;
    (DATA_PATH.contains(&ty) && text(Some(n)).is_some()).then_some(n)
}

/// L4-020…024 and L4-030…032 on every widget instance.
pub fn check(root: &Node, found: &mut Found) {
    let Some(widgets) = get(map(root), "widgets") else {
        return;
    };
    for (name, w) in map(widgets) {
        let Some(ty) = widget_type(w) else { continue };
        let at_w = join("widgets", name);
        let base = join(&at_w, "options");
        let owner = Some((name.clone(), ty.clone()));
        let options = get(map(w), "options").map_or(&[][..], map);
        if let Some((kind, trigger)) = deny(&ty) {
            removed_widget(w, &ty, kind, trigger, &at_w, options, owner.clone(), found);
        }
        let power_items = ty == HOME
            && !matches!(
                get(options, "power_menu"),
                Some(Node {
                    value: Value::Bool(false),
                    ..
                })
            );
        if SYSTEM_REACH.contains(&ty.as_str()) || power_items {
            found.hits.push(hit(
                "L4-030",
                Severity::Info,
                w,
                at_w.clone(),
                vec![("type", ty.clone())],
            ));
        }
        if ty == WALLPAPERS
            && let Some(
                n @ Node {
                    value: Value::Bool(true),
                    ..
                },
            ) = get(options, "change_automatically")
        {
            found.hits.push(hit(
                "L4-031",
                Severity::Info,
                n,
                join(&base, "change_automatically"),
                Vec::new(),
            ));
        }
        if let Some((keys, pick, trigger)) = command_list(&ty)
            && let Some(Node {
                value: Value::Seq(items),
                ..
            }) = at(options, keys)
        {
            let list = keys.iter().fold(base.clone(), |p, k| join(&p, k));
            for (i, n) in items.iter().enumerate() {
                let Some(item) = pick(n) else { continue };
                let mut path = format!("{list}[{i}]");
                let mut node = n;
                if let Some(k) = item.key {
                    path = join(&path, k);
                    node = get(map(n), k).unwrap_or(n);
                }
                found.hits.push(hit(
                    "L4-021",
                    Severity::Strip,
                    node,
                    path.clone(),
                    Vec::new(),
                ));
                found.commands.push(Draft {
                    kind: item.kind,
                    trigger: trigger.to_owned(),
                    widget: owner.clone(),
                    path,
                    line: node.line,
                    column: node.column,
                    raw: item.raw,
                    effect: Effect::ItemRemoved,
                    extra: None,
                });
            }
        }
        if let Some(n) = data_path(&ty, options)
            && let Value::Str(raw) = &n.value
        {
            let path = join(&base, "data_path");
            found
                .hits
                .push(hit("L4-022", Severity::Strip, n, path.clone(), Vec::new()));
            found.commands.push(Draft {
                kind: Kind::File,
                trigger: "startup".to_owned(),
                widget: owner.clone(),
                path,
                line: n.line,
                column: n.column,
                raw: raw.clone(),
                effect: Effect::KeyRemoved,
                extra: None,
            });
        }
        if let Some(o) = get(map(w), "options") {
            scan(o, &base, "options", "", &ty, false, found);
        }
    }
}

/// L4-020: the entry of a default-deny widget instance. A `CustomWidget`
/// shows its `run_cmd`, at that key; the others their type. The digest
/// covers the whole entry.
#[allow(clippy::too_many_arguments)]
fn removed_widget(
    w: &Node,
    ty: &str,
    kind: Kind,
    trigger: &str,
    at_w: &str,
    options: &[(String, Node)],
    owner: Option<(String, String)>,
    found: &mut Found,
) {
    found.hits.push(hit(
        "L4-020",
        Severity::Strip,
        w,
        at_w.to_owned(),
        vec![("type", ty.to_owned())],
    ));
    let mut d = Draft {
        kind,
        trigger: trigger.to_owned(),
        widget: owner,
        path: at_w.to_owned(),
        line: w.line,
        column: w.column,
        raw: ty.to_owned(),
        effect: Effect::WidgetRemoved,
        extra: Some(canonical(w)),
    };
    if ty == CUSTOM {
        let exec = get(options, "exec_options").map_or(&[][..], map);
        if let Some(n) = get(exec, "run_cmd")
            && let Value::Str(cmd) = &n.value
        {
            d.path = join(&join(&join(at_w, "options"), "exec_options"), "run_cmd");
            d.line = n.line;
            d.column = n.column;
            d.raw = cmd.clone();
            let once = matches!(
                get(exec, "run_once"),
                Some(Node {
                    value: Value::Bool(true),
                    ..
                })
            );
            if !once {
                // YASB's default interval when the key is absent.
                let ms = match get(exec, "run_interval") {
                    Some(Node {
                        value: Value::Int(ms),
                        ..
                    }) => *ms,
                    _ => 120_000,
                };
                d.trigger = format!("timer {ms}");
            }
        }
    }
    found.commands.push(d);
}

/// A node as canonical JSON (keys sorted), for the digest.
fn canonical(n: &Node) -> String {
    fn json(n: &Node) -> serde_json::Value {
        use serde_json::Value as J;
        match &n.value {
            Value::Null => J::Null,
            Value::Bool(b) => J::Bool(*b),
            Value::Int(i) => J::from(*i),
            Value::Float(f) => serde_json::Number::from_f64(*f).map_or(J::Null, J::Number),
            Value::Str(s) => J::String(s.clone()),
            Value::Seq(items) => J::Array(items.iter().map(json).collect()),
            Value::Map(pairs) => {
                J::Object(pairs.iter().map(|(k, v)| (k.clone(), json(v))).collect())
            }
        }
    }
    json(n).to_string()
}

/// L4-023, L4-024 and L4-032 on every string below a widget's `options`.
/// `key` holds `node` (a list's key for its items), `parent` holds the map
/// `node` is in.
fn scan(
    node: &Node,
    path: &str,
    key: &str,
    parent: &str,
    ty: &str,
    in_label: bool,
    found: &mut Found,
) {
    match &node.value {
        Value::Map(pairs) => {
            for (k, v) in pairs {
                let label = in_label || k.contains("label");
                scan(v, &join(path, k), k, key, ty, label, found);
            }
        }
        Value::Seq(items) => {
            for (i, v) in items.iter().enumerate() {
                scan(v, &format!("{path}[{i}]"), key, parent, ty, in_label, found);
            }
        }
        Value::Str(s) => {
            if secret(key) && s != "env" {
                found.hits.push(hit(
                    "L4-023",
                    Severity::Error,
                    node,
                    path.to_owned(),
                    vec![("key", key.to_owned())],
                ));
            }
            if let Some(default) = server(ty, key, parent)
                && default != Some(s.as_str())
            {
                found.hits.push(hit(
                    "L4-024",
                    Severity::Error,
                    node,
                    path.to_owned(),
                    vec![("key", key.to_owned())],
                ));
            }
            if in_label && let Some(problem) = markup(s) {
                found.hits.push(hit(
                    "L4-032",
                    Severity::Error,
                    node,
                    path.to_owned(),
                    vec![("problem", problem.to_owned())],
                ));
            }
        }
        _ => {}
    }
}

/// A secret field (L4-023, research §3).
fn secret(key: &str) -> bool {
    ["api_key", "token", "secret", "secret_env_name", "password"].contains(&key)
        || key.ends_with("_password")
}

/// For a server URL or host field (L4-024), the one value allowed: YASB's
/// default for it, or `None` where it has none.
fn server(ty: &str, key: &str, parent: &str) -> Option<Option<&'static str>> {
    match key {
        "glazewm_server_uri" => Some(Some("ws://localhost:6123")),
        "server_host" => Some(Some("localhost")),
        "host" if ty == GLUCOSE => Some(Some("")),
        "host" if ty == OBS => Some(Some("localhost")),
        "host" => Some(None),
        "url" if parent == "servers" || parent == "custom_engines" => Some(None),
        "domain" if parent == "binance" => Some(Some("api-gcp.binance.com")),
        _ => None,
    }
}

/// Why a label-like string is refused (L4-032): a tag other than `<span>`,
/// or a format field with `__` (Python attribute walks, research §4).
fn markup(s: &str) -> Option<&'static str> {
    let b = s.as_bytes();
    for (i, _) in s.match_indices('<') {
        let mut j = i + 1;
        if b.get(j) == Some(&b'/') {
            j += 1;
        }
        match b.get(j) {
            Some(c) if c.is_ascii_alphabetic() => {
                let name: String = s[j..]
                    .chars()
                    .take_while(char::is_ascii_alphanumeric)
                    .collect();
                if !name.eq_ignore_ascii_case("span") {
                    return Some("tag");
                }
            }
            Some(b'!' | b'?') => return Some("tag"),
            _ => {}
        }
    }
    let dunder = s.match_indices('{').any(|(i, _)| {
        let field = s[i..].split('}').next().unwrap_or("");
        field.contains("__")
    });
    dunder.then_some("format_attribute")
}

/// Applies L4-020…022 to the without-commands copy: default-deny widgets
/// go, with every reference to them in bars, groupers and
/// `style_adaptive_exclude`; command items and `data_path` go.
pub fn strip(root: &mut Node) {
    let Value::Map(top) = &mut root.value else {
        return;
    };
    let mut removed: Vec<String> = Vec::new();
    if let Some(widgets) = map_mut(top, "widgets") {
        for (name, w) in widgets.iter_mut() {
            let Some(ty) = widget_type(w) else { continue };
            if deny(&ty).is_some() {
                removed.push(name.clone());
                continue;
            }
            let Value::Map(entry) = &mut w.value else {
                continue;
            };
            let Some(options) = map_mut(entry, "options") else {
                continue;
            };
            if let Some((keys, pick, _)) = command_list(&ty)
                && let Some(Node {
                    value: Value::Seq(items),
                    ..
                }) = at_mut(options, keys)
            {
                items.retain(|n| pick(n).is_none());
            }
            if data_path(&ty, options).is_some() {
                options.retain(|(k, _)| k != "data_path");
            }
        }
        widgets.retain(|(k, _)| !removed.contains(k));
    }
    if removed.is_empty() {
        return;
    }
    let keep = |items: &mut Vec<Node>| {
        items.retain(|n| !matches!(&n.value, Value::Str(s) if removed.contains(s)));
    };
    if let Some(bars) = map_mut(top, "bars") {
        for (_, bar) in bars.iter_mut() {
            let Value::Map(b) = &mut bar.value else {
                continue;
            };
            for keys in [
                &["widgets", "left"][..],
                &["widgets", "center"],
                &["widgets", "right"],
                &["style_adaptive_exclude"],
            ] {
                if let Some(Node {
                    value: Value::Seq(items),
                    ..
                }) = at_mut(b, keys)
                {
                    keep(items);
                }
            }
        }
    }
    if let Some(widgets) = map_mut(top, "widgets") {
        for (_, w) in widgets.iter_mut() {
            if widget_type(w).as_deref() != Some(GROUPER) {
                continue;
            }
            let Value::Map(entry) = &mut w.value else {
                continue;
            };
            for keys in [
                &["options", "widgets"][..],
                &["options", "collapse_options", "exclude_widgets"],
            ] {
                if let Some(Node {
                    value: Value::Seq(items),
                    ..
                }) = at_mut(entry, keys)
                {
                    keep(items);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "widgets_tests.rs"]
mod tests;
