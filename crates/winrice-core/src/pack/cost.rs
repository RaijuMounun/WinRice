//! L6 on `config.yaml` (spec 004 §5.8, ADR 0006): limits that keep a pack
//! from costing too much at run time. Over-limit values are rejected, never
//! clamped; short update intervals only get a warning. Runs on a tree that
//! passed L3, so every value has its schema type. L6-004 (CSS transitions)
//! is checked with the stylesheet, in `css`.

use super::report::Severity;
use super::schema::{Hit, short};
use super::yaml::{Node, Value};
use std::collections::HashMap;

/// L6-001.
const MAX_BARS: usize = 8;
/// L6-002.
const MAX_WIDGETS: usize = 128;
/// L6-002: groupers inside groupers, the outermost counted.
const MAX_GROUPER_DEPTH: usize = 4;
/// L6-003, in milliseconds.
const MAX_BAR_ANIMATION: i64 = 1_000;
/// L6-005: under this many milliseconds an `update_interval` is short.
const SHORT_UPDATE: i64 = 1_000;
/// L6-005: under this many milliseconds a `CustomWidget` `run_interval` is
/// short.
const SHORT_RUN: i64 = 10_000;
const GROUPER: &str = "yasb.grouper.GrouperWidget";
const CUSTOM: &str = "yasb.custom.CustomWidget";
/// L6-005: widget types whose `update_interval` is in milliseconds. The
/// schema doesn't say; YASB 2.0.9's source does: these hand the value to a
/// `QTimer` as it is (`super().__init__(config.update_interval)`,
/// `timer.setInterval`) or to a worker with millisecond bounds in the
/// schema (CPU, memory, GPU: minimum 1,000 or 2,000, maximum 60,000).
const MILLISECONDS: [&str; 8] = [
    "yasb.battery.BatteryWidget",
    "yasb.clock.ClockWidget",
    "yasb.cpu.CpuWidget",
    "yasb.gpu.GpuWidget",
    "yasb.libre_monitor.LibreHardwareMonitorWidget",
    "yasb.memory.MemoryWidget",
    "yasb.traffic.TrafficWidget",
    "yasb.wifi.WifiWidget",
];
/// Widget types whose `update_interval` is in seconds (YASB multiplies it
/// by 1,000 or uses it as seconds). Listed so a test can see that every
/// type the schema gives an `update_interval` is in one table.
#[cfg_attr(not(test), allow(dead_code))]
const SECONDS: [&str; 10] = [
    "yasb.claude_usage.ClaudeUsageWidget",
    "yasb.codex_usage.CodexUsageWidget",
    "yasb.copilot.CopilotWidget",
    "yasb.disk.DiskWidget",
    "yasb.github.GithubWidget",
    "yasb.language.LanguageWidget",
    "yasb.open_meteo.OpenMeteoWidget",
    "yasb.server_monitor.ServerMonitor",
    "yasb.wallpapers.WallpapersWidget",
    "yasb.weather.WeatherWidget",
];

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

fn int(node: Option<&Node>) -> Option<i64> {
    match node {
        Some(Node {
            value: Value::Int(i),
            ..
        }) => Some(*i),
        _ => None,
    }
}

fn text(node: Option<&Node>) -> Option<&str> {
    match node {
        Some(Node {
            value: Value::Str(s),
            ..
        }) => Some(s),
        _ => None,
    }
}

fn hit(
    rule: &'static str,
    severity: Severity,
    node: &Node,
    path: &str,
    args: Vec<(&'static str, String)>,
) -> Hit {
    Hit {
        rule,
        severity,
        line: node.line,
        column: node.column,
        path: short(path),
        args,
    }
}

/// Runs L6-001, 002, 003 and 005 on a checked `config.yaml` tree.
#[must_use]
pub fn check(root: &Node) -> Vec<Hit> {
    let Value::Map(top) = &root.value else {
        return Vec::new();
    };
    let mut hits = Vec::new();
    if let Some(bars) = get(top, "bars") {
        let bars_map = map(Some(bars));
        if bars_map.len() > MAX_BARS {
            hits.push(hit(
                "L6-001",
                Severity::Error,
                bars,
                "bars",
                vec![("count", bars_map.len().to_string())],
            ));
        }
        for (name, bar) in bars_map {
            let anim = get(map(Some(bar)), "animation");
            let duration = get(map(anim), "duration");
            if let (Some(node), Some(ms)) = (duration, int(duration))
                && ms > MAX_BAR_ANIMATION
            {
                hits.push(hit(
                    "L6-003",
                    Severity::Error,
                    node,
                    &format!("bars.{name}.animation.duration"),
                    vec![("ms", ms.to_string())],
                ));
            }
        }
    }
    if let Some(widgets) = get(top, "widgets") {
        let all = map(Some(widgets));
        if all.len() > MAX_WIDGETS {
            hits.push(hit(
                "L6-002",
                Severity::Error,
                widgets,
                "widgets",
                vec![
                    ("problem", "widgets".to_owned()),
                    ("count", all.len().to_string()),
                ],
            ));
        }
        if let Some((name, depth)) = deepest_grouper(all)
            && depth > MAX_GROUPER_DEPTH
        {
            let node = get(all, name).unwrap_or(widgets);
            hits.push(hit(
                "L6-002",
                Severity::Error,
                node,
                &format!("widgets.{name}"),
                vec![
                    ("problem", "grouper_depth".to_owned()),
                    ("depth", depth.to_string()),
                ],
            ));
        }
        for (name, w) in all {
            hits.extend(interval(name, w));
        }
    }
    hits
}

/// L6-005 on one widget.
fn interval(name: &str, w: &Node) -> Option<Hit> {
    let entry = map(Some(w));
    let ty = text(get(entry, "type"))?;
    let options = map(get(entry, "options"));
    let (key, node, limit) = if MILLISECONDS.contains(&ty) {
        (
            "update_interval",
            get(options, "update_interval")?,
            SHORT_UPDATE,
        )
    } else if ty == CUSTOM {
        let exec = map(get(options, "exec_options"));
        (
            "exec_options.run_interval",
            get(exec, "run_interval")?,
            SHORT_RUN,
        )
    } else {
        return None;
    };
    let ms = int(Some(node))?;
    // 0 starts no timer (YASB's `start_timer` needs a positive interval).
    (ms > 0 && ms < limit).then(|| {
        hit(
            "L6-005",
            Severity::Warning,
            node,
            &format!("widgets.{name}.options.{key}"),
            vec![("ms", ms.to_string()), ("limit", limit.to_string())],
        )
    })
}

/// A grouper's member names.
fn members(w: &Node) -> Vec<&str> {
    let entry = map(Some(w));
    if text(get(entry, "type")) != Some(GROUPER) {
        return Vec::new();
    }
    match get(map(get(entry, "options")), "widgets") {
        Some(Node {
            value: Value::Seq(s),
            ..
        }) => s.iter().filter_map(|n| text(Some(n))).collect(),
        _ => Vec::new(),
    }
}

/// The grouper with the most groupers nested in it (itself counted), first
/// in file order on a tie. L3-003 has refused cycles; one found anyway
/// counts as no nesting, so this always ends. Iterative, so a long chain
/// needs no stack.
fn deepest_grouper(all: &[(String, Node)]) -> Option<(&str, usize)> {
    let index: HashMap<&str, usize> = all
        .iter()
        .enumerate()
        .map(|(i, (k, _))| (k.as_str(), i))
        .collect();
    let groupers: Vec<Option<Vec<usize>>> = all
        .iter()
        .map(|(_, w)| {
            let entry = map(Some(w));
            (text(get(entry, "type")) == Some(GROUPER)).then(|| {
                members(w)
                    .into_iter()
                    .filter_map(|m| index.get(m).copied())
                    .collect()
            })
        })
        .collect();
    // 0: not yet seen; usize::MAX: being computed.
    let mut depth = vec![0usize; all.len()];
    for start in 0..all.len() {
        if groupers[start].is_none() || depth[start] != 0 {
            continue;
        }
        let mut stack = vec![(start, 0usize)];
        depth[start] = usize::MAX;
        while let Some(top) = stack.last_mut() {
            let (g, next) = *top;
            let kids = groupers[g].as_deref().unwrap_or(&[]);
            if let Some(&k) = kids.get(next) {
                top.1 += 1;
                if groupers[k].is_some() && depth[k] == 0 {
                    depth[k] = usize::MAX;
                    stack.push((k, 0));
                }
                continue;
            }
            let below = kids
                .iter()
                .filter(|&&k| groupers[k].is_some() && depth[k] != usize::MAX)
                .map(|&k| depth[k])
                .max()
                .unwrap_or(0);
            depth[g] = below + 1;
            stack.pop();
        }
    }
    let mut best: Option<(&str, usize)> = None;
    for (i, (k, _)) in all.iter().enumerate() {
        if groupers[i].is_some() && best.is_none_or(|(_, d)| depth[i] > d) {
            best = Some((k.as_str(), depth[i]));
        }
    }
    best
}

#[cfg(test)]
#[path = "cost_tests.rs"]
mod tests;
