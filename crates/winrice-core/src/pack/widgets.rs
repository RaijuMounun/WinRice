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
const APPLICATIONS: &str = "yasb.applications.ApplicationsWidget";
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
    (APPLICATIONS, Kind::Command, "widget-ui"),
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
    /// The whole item, for the digest, where more than the string counts.
    extra: Option<String>,
    /// Indexes of the item's `args`, which run with the command.
    args: usize,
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
        extra: None,
        args: 0,
    })
}

/// A `home.menu_list` entry with a `command` (and its `args`), a `uri` or a
/// `path`.
fn menu_item(n: &Node) -> Option<Item> {
    let m = map(n);
    if let Some(c) = text(get(m, "command")) {
        let mut raw = c.to_owned();
        let mut count = 0;
        if let Some(Node {
            value: Value::Seq(args),
            ..
        }) = get(m, "args")
        {
            count = args.len();
            for a in args {
                if let Value::Str(a) = &a.value {
                    raw.push(' ');
                    // Quoted where needed, so argument boundaries show.
                    if a.is_empty() || a.contains(char::is_whitespace) {
                        raw.push('"');
                        raw.push_str(a);
                        raw.push('"');
                    } else {
                        raw.push_str(a);
                    }
                }
            }
        }
        // `shell`, `show_window` and the exact `args` change what runs
        // (PR 15 review finding 4).
        return Some(Item {
            key: Some("command"),
            raw,
            kind: Kind::Command,
            extra: Some(canonical(n)),
            args: count,
        });
    }
    ["uri", "path"].into_iter().find_map(|k| {
        text(get(m, k)).map(|s| Item {
            key: Some(k),
            raw: s.to_owned(),
            kind: Kind::Open,
            extra: Some(canonical(n)),
            args: 0,
        })
    })
}

/// A control-center quick action with a `command`.
fn action_item(n: &Node) -> Option<Item> {
    text(get(map(n), "command")).map(|s| Item {
        key: Some("command"),
        raw: s.to_owned(),
        kind: Kind::Command,
        extra: None,
        args: 0,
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
    let lists = name_lists(root);
    for (name, w) in map(widgets) {
        let Some(ty) = widget_type(w) else { continue };
        let at_w = join("widgets", name);
        let base = join(&at_w, "options");
        let owner = Some((name.clone(), ty.clone()));
        let options = get(map(w), "options").map_or(&[][..], map);
        if let Some((kind, trigger)) = deny(&ty) {
            let from = lists
                .iter()
                .filter(|(_, names)| names.contains(name))
                .map(|(p, _)| p.clone())
                .collect();
            removed_widget(
                w,
                &ty,
                kind,
                trigger,
                &at_w,
                options,
                owner.clone(),
                from,
                found,
            );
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
                let item_at = format!("{list}[{i}]");
                for a in 0..item.args {
                    found
                        .command_strings
                        .push(format!("{}[{a}]", join(&item_at, "args")));
                }
                let mut path = item_at;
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
                    extra: item.extra,
                    removed_from: Vec::new(),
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
                removed_from: Vec::new(),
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
    removed_from: Vec<String>,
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
        removed_from,
    };
    // Each launch command is its own entry, shown and risk-tagged (PR 15
    // review finding 5).
    if ty == APPLICATIONS
        && let Some(Node {
            value: Value::Seq(apps),
            ..
        }) = get(options, "app_list")
    {
        let list = join(&join(at_w, "options"), "app_list");
        for (i, app) in apps.iter().enumerate() {
            let Some(n) = get(map(app), "launch") else {
                continue;
            };
            let Some(cmd) = text(Some(n)) else { continue };
            found.commands.push(Draft {
                kind: Kind::Command,
                trigger: d.trigger.clone(),
                widget: d.widget.clone(),
                path: join(&format!("{list}[{i}]"), "launch"),
                line: n.line,
                column: n.column,
                raw: cmd.to_owned(),
                effect: Effect::WidgetRemoved,
                extra: None,
                removed_from: Vec::new(),
            });
        }
    }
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

/// Every list of widget names with its key path: bar sides,
/// `style_adaptive_exclude`, grouper members and collapse exclusions.
fn name_lists(root: &Node) -> Vec<(String, Vec<String>)> {
    let strings = |n: Option<&Node>| -> Vec<String> {
        match n {
            Some(Node {
                value: Value::Seq(items),
                ..
            }) => items
                .iter()
                .filter_map(|i| match &i.value {
                    Value::Str(s) => Some(s.clone()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    };
    let mut out = Vec::new();
    let top = map(root);
    for (bar, b) in get(top, "bars").map_or(&[][..], map) {
        let at_b = join("bars", bar);
        let b = map(b);
        for keys in [
            &["widgets", "left"][..],
            &["widgets", "center"],
            &["widgets", "right"],
            &["style_adaptive_exclude"],
        ] {
            let path = keys.iter().fold(at_b.clone(), |p, k| join(&p, k));
            out.push((path, strings(at(b, keys))));
        }
    }
    for (name, w) in get(top, "widgets").map_or(&[][..], map) {
        if widget_type(w).as_deref() != Some(GROUPER) {
            continue;
        }
        let at_w = join("widgets", name);
        for keys in [
            &["options", "widgets"][..],
            &["options", "collapse_options", "exclude_widgets"],
        ] {
            let path = keys.iter().fold(at_w.clone(), |p, k| join(&p, k));
            out.push((path, strings(at(map(w), keys))));
        }
    }
    out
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
                let label = in_label || label_like(k);
                scan(v, &join(path, k), k, key, ty, label, found);
            }
        }
        Value::Seq(items) => {
            for (i, v) in items.iter().enumerate() {
                scan(v, &format!("{path}[{i}]"), key, parent, ty, in_label, found);
            }
        }
        Value::Str(s) => {
            if secret(key) && !no_secret(ty, key, s) {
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

/// A secret field's value that holds no secret (user, 2026-12-25): `"env"`
/// (YASB reads the user's own `.env`), empty, or YASB's default, which is
/// `"0"` for weather's `api_key`.
fn no_secret(ty: &str, key: &str, value: &str) -> bool {
    value == "env"
        || value.is_empty()
        || (ty == "yasb.weather.WeatherWidget" && key == "api_key" && value == "0")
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

/// Keys whose strings YASB shows in rich-text labels (L4-032): `label*`,
/// and titles, icons and tooltips, which reach the same labels (PR 15
/// review finding 7).
fn label_like(key: &str) -> bool {
    ["label", "title", "icon", "tooltip"]
        .iter()
        .any(|w| key.contains(w))
}

/// Why a label-like string is refused (L4-032). Every `<` must open a
/// `<span` or `</span` tag, with `>` or a space right after the name. That
/// also stops YASB's span removal in icon parts
/// (`re.sub(r'<span.*?>|</span>', '')`) from joining the pieces of another
/// tag (PR 15 review findings 1 and 2): a removal starts at a `<`, so it
/// never takes the name after a `<` that stays, and every `<` left still
/// opens a span. A string with a format field and `__` is refused whole:
/// Python allows `}` inside an index, so the field can't be cut out
/// reliably (finding 3).
fn markup(s: &str) -> Option<&'static str> {
    if !spans_only(s) {
        return Some("tag");
    }
    (s.contains('{') && s.contains("__")).then_some("format_attribute")
}

/// Whether every `<` opens a `<span` or `</span` tag (any case).
fn spans_only(s: &str) -> bool {
    let b = s.as_bytes();
    s.match_indices('<').all(|(at, _)| {
        let j = if b.get(at + 1) == Some(&b'/') {
            at + 2
        } else {
            at + 1
        };
        b.get(j..j + 4)
            .is_some_and(|n| n.eq_ignore_ascii_case(b"span"))
            && b.get(j + 4)
                .is_some_and(|c| *c == b'>' || c.is_ascii_whitespace())
    })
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
