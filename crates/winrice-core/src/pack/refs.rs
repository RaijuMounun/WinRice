//! L3-002, L3-003 and L3-004 (spec 004 §5.5): references between bars and
//! widgets, and at least one enabled bar. They read the tree after the
//! schema walk and look only at the parts that have the expected shape;
//! anything else is L3-001's to report.

use super::report::Severity;
use super::schema::Hit;
use super::yaml::{Node, Value};

/// The widget type whose `options.widgets` names other widgets.
const GROUPER: &str = "yasb.grouper.GrouperWidget";

fn get<'a>(pairs: &'a [(String, Node)], key: &str) -> Option<&'a Node> {
    pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn map(node: Option<&Node>) -> &[(String, Node)] {
    match node {
        Some(Node {
            value: Value::Map(m),
            ..
        }) => m,
        _ => &[],
    }
}

/// The string items of a list, with their index.
fn names(node: Option<&Node>) -> impl Iterator<Item = (usize, &Node, &str)> {
    let items: &[Node] = match node {
        Some(Node {
            value: Value::Seq(s),
            ..
        }) => s,
        _ => &[],
    };
    items
        .iter()
        .enumerate()
        .filter_map(|(i, n)| match &n.value {
            Value::Str(s) => Some((i, n, s.as_str())),
            _ => None,
        })
}

fn hit(rule: &'static str, node: &Node, path: String, args: Vec<(&'static str, String)>) -> Hit {
    Hit {
        rule,
        severity: Severity::Error,
        line: node.line,
        column: node.column,
        path,
        args,
    }
}

/// Runs the three rules on a checked `config.yaml` tree.
#[must_use]
pub fn check(root: &Node) -> Vec<Hit> {
    let Value::Map(top) = &root.value else {
        return Vec::new();
    };
    let widgets = map(get(top, "widgets"));
    let defined = |name: &str| widgets.iter().any(|(k, _)| k == name);
    let mut hits = Vec::new();

    // L3-002: what bars name exists.
    let bars = get(top, "bars");
    for (bar, node) in map(bars) {
        let Value::Map(b) = &node.value else { continue };
        let mut lists: Vec<(String, Option<&Node>)> = ["left", "center", "right"]
            .iter()
            .map(|side| {
                (
                    format!("bars.{bar}.widgets.{side}"),
                    get(map(get(b, "widgets")), side),
                )
            })
            .collect();
        lists.push((
            format!("bars.{bar}.style_adaptive_exclude"),
            get(b, "style_adaptive_exclude"),
        ));
        for (path, list) in lists {
            for (i, n, name) in names(list) {
                if !defined(name) {
                    hits.push(hit(
                        "L3-002",
                        n,
                        format!("{path}[{i}]"),
                        vec![("name", name.into())],
                    ));
                }
            }
        }
    }

    // L3-003: grouper members exist, and no grouper contains itself.
    for (name, w) in widgets {
        let path = format!("widgets.{name}.options.widgets");
        for (i, n, member) in names(members(w)) {
            if !defined(member) {
                hits.push(hit(
                    "L3-003",
                    n,
                    format!("{path}[{i}]"),
                    vec![("name", member.into())],
                ));
            }
        }
        if members(w).is_some() && reaches(widgets, name, name, &mut Vec::new()) {
            hits.push(hit(
                "L3-003",
                w,
                format!("widgets.{name}"),
                vec![("cycle", name.clone())],
            ));
        }
    }

    // L3-004: at least one enabled bar. With no `bars` key YASB adds its own
    // enabled default bar.
    if let Some(
        b @ Node {
            value: Value::Map(_),
            ..
        },
    ) = bars
    {
        let enabled = map(Some(b)).iter().any(|(_, bar)| {
            !matches!(&bar.value, Value::Map(m)
                if matches!(get(m, "enabled"), Some(Node { value: Value::Bool(false), .. })))
        });
        if !enabled {
            hits.push(hit("L3-004", b, "bars".into(), Vec::new()));
        }
    }
    hits
}

/// A grouper's `options.widgets`; `None` for any other widget.
fn members(w: &Node) -> Option<&Node> {
    let Value::Map(e) = &w.value else {
        return None;
    };
    match get(e, "type") {
        Some(Node {
            value: Value::Str(t),
            ..
        }) if t == GROUPER => get(map(get(e, "options")), "widgets"),
        _ => None,
    }
}

/// Whether grouper `from` contains `target`, directly or through other
/// groupers. `seen` stops at groupers already visited.
fn reaches(widgets: &[(String, Node)], from: &str, target: &str, seen: &mut Vec<String>) -> bool {
    if seen.iter().any(|s| s == from) {
        return false;
    }
    seen.push(from.to_owned());
    let Some(w) = get(widgets, from) else {
        return false;
    };
    names(members(w)).any(|(_, _, m)| m == target || reaches(widgets, m, target, seen))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::yaml;

    fn run(src: &str) -> Vec<String> {
        let root = yaml::read(src.as_bytes()).expect("yaml");
        check(&root)
            .into_iter()
            .map(|h| {
                let args: Vec<String> = h.args.iter().map(|(k, v)| format!("{k}={v}")).collect();
                format!("{} {} {}", h.rule, h.path, args.join(" "))
            })
            .collect()
    }

    const G: &str = "yasb.grouper.GrouperWidget";

    #[test]
    fn bar_names_must_be_defined() {
        let src = "bars:\n  main:\n    style_adaptive_exclude: [\"gone\", \"a\"]\n    widgets:\n      left: [\"a\", \"b\"]\n      center: [\"c\"]\n      right: [5, \"a\"]\nwidgets:\n  a: {}\n";
        assert_eq!(
            run(src),
            [
                "L3-002 bars.main.widgets.left[1] name=b",
                "L3-002 bars.main.widgets.center[0] name=c",
                "L3-002 bars.main.style_adaptive_exclude[0] name=gone",
            ]
        );
    }

    #[test]
    fn grouper_members_exist_and_do_not_loop() {
        let src = format!(
            "widgets:\n  g1:\n    type: \"{G}\"\n    options:\n      widgets: [\"g2\", \"x\", \"missing\"]\n  g2:\n    type: \"{G}\"\n    options:\n      widgets: [\"g1\"]\n  g3:\n    type: \"{G}\"\n    options:\n      widgets: [\"x\", \"g2\"]\n  x:\n    type: \"yasb.clock.ClockWidget\"\n    options:\n      widgets: [\"x\"]\n"
        );
        assert_eq!(
            run(&src),
            [
                "L3-003 widgets.g1.options.widgets[2] name=missing",
                "L3-003 widgets.g1 cycle=g1",
                "L3-003 widgets.g2 cycle=g2",
            ],
            "g3 only points into the loop; a clock's `widgets` isn't a grouper's"
        );
        let own =
            format!("widgets:\n  g:\n    type: \"{G}\"\n    options:\n      widgets: [\"g\"]\n");
        assert_eq!(run(&own), ["L3-003 widgets.g cycle=g"]);
    }

    #[test]
    fn one_enabled_bar_is_needed() {
        assert_eq!(run("bars: {}\nwidgets: {}\n"), ["L3-004 bars "]);
        assert_eq!(
            run("bars:\n  a: {enabled: false}\n  b: {enabled: false}\nwidgets: {}\n"),
            ["L3-004 bars "]
        );
        assert!(run("bars:\n  a: {enabled: false}\n  b: {}\nwidgets: {}\n").is_empty());
        assert!(run("bars:\n  a: {enabled: true}\nwidgets: {}\n").is_empty());
        assert!(run("widgets: {}\n").is_empty(), "YASB's default bar");
    }

    #[test]
    fn odd_shapes_are_left_to_l3_001() {
        assert!(run("bars: 5\nwidgets: []\n").is_empty());
        assert!(
            run("bars:\n  a: 5\nwidgets: {}\n").is_empty(),
            "a bar that isn't a mapping counts as enabled"
        );
    }
}
