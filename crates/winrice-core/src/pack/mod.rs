//! The validator: reads a pack offline and says exactly what would be
//! installed (spec 004). Pure: no system access, builds on Linux for fuzzing
//! (ADR 0009). The caller reads the pack folder and hands over a [`PackTree`].
//!
//! Built step by step in M2; [`RULES`] lists the rules implemented so far, and
//! the fixture tests fail if one of them has no fixture (spec 004 §10.4).

mod canon;
mod cost;
mod css;
mod deprecation;
mod files;
#[doc(hidden)]
pub mod fuzz;
mod json;
mod manifest;
mod paths;
mod plan;
mod policy;
mod refs;
mod render;
mod report;
mod schema;
mod tree;
mod widgets;
mod yaml;

pub use files::MAX_FILE_BYTES;
pub use manifest::{Component, Manifest, Tool};
pub use plan::{OutputHashes, Plan, PlanFile, PlanTool};
pub use render::{RenderError, render, stand_in};
pub use report::{
    Command, ComponentReport, Effect, Finding, Kind, Losing, PackVerdict, Report, Risk, Severity,
    Verdict,
};
use std::collections::BTreeSet;
pub use tree::{Entry, EntryKind, PackTree};

/// What ships with WinRice and changes only with a WinRice release
/// (spec 004 §2.1).
#[derive(Debug, Clone)]
pub struct Context {
    /// The one YASB version this WinRice release supports (ADR 0004).
    pub yasb_pin: semver::Version,
    /// Fonts a component may ask for (spec 001 §4).
    pub fonts: Vec<String>,
}

impl Context {
    /// The context of this WinRice release.
    ///
    /// The font list is a stand-in until M3's tool catalogue pins each font's
    /// download (ADR 0004 §1); the names are the ones the gallery uses most.
    #[must_use]
    pub fn current() -> Self {
        Self {
            yasb_pin: semver::Version::new(2, 0, 9),
            fonts: [
                "JetBrainsMono Nerd Font",
                "JetBrainsMono Nerd Font Propo",
                "JetBrainsMono Nerd Font Mono",
                "CaskaydiaCove Nerd Font",
                "CaskaydiaCove Nerd Font Propo",
                "CaskaydiaCove Nerd Font Mono",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
        }
    }
}

/// Rule ids implemented so far, in spec order (spec 004 §5).
pub const RULES: &[&str] = &[
    "MF-001", "MF-002", "MF-003", "MF-004", "MF-005", "MF-006", "MF-007", "MF-008", "MF-009",
    "MF-010", "MF-011", "MF-012", "L1-001", "L1-002", "L1-003", "L1-004", "L1-005", "L1-006",
    "L1-007", "L1-008", "L1-009", "L1-011", "L1-012", "L2-001", "L2-002", "L2-003", "L2-004",
    "L2-005", "L2-006", "L2-007", "L2-008", "L2-009", "L2-010", "L2-011", "L2-012", "L2-013",
    "L2-014", "DP-001", "DP-002", "L3-001", "L3-002", "L3-003", "L3-004", "L3-006", "L3-007",
    "L4-001", "L4-002", "L4-003", "L4-011", "L4-012", "L4-013", "L4-014", "L4-015", "L4-020",
    "L4-021", "L4-022", "L4-023", "L4-024", "L4-025", "L4-026", "L4-027", "L4-030", "L4-031",
    "L4-032", "L4-033", "L5-001", "L5-002", "L5-003", "L5-004", "L5-005", "L5-006", "L5-007",
    "L5-008", "L5-009", "L5-010", "L5-011", "L5-012", "L5-013", "L5-014", "L6-001", "L6-002",
    "L6-003", "L6-004", "L6-005",
];
// Not listed, so the coverage test doesn't ask for a fixture: L3-005 is
// implemented and unit-tested with a small schema, but no stripping effect
// can make a config fail YASB 2.0.9's schema (fixture
// `strip-customwidget-only-widget` shows the stripped bar stays valid).
// L4-010 has no finding: an allowed verb is simply kept (fixture
// `accept-appearance-only`).

/// Validates a pack tree (spec 004 §2.3: manifest first, then the layers).
#[must_use]
pub fn validate(tree: &PackTree, ctx: &Context) -> Report {
    let mut out = report::Builder::default();
    let manifest = manifest::check(tree, ctx, &mut out);
    if let Some(m) = &manifest {
        files::check(tree, m, &mut out);
        let configs = yaml::check(tree, m, &mut out);
        let checked = schema_layer(configs, &mut out);
        let mut refs = Vec::new();
        let mut colors = BTreeSet::new();
        if let Ok(schema) = schema::pinned() {
            for (id, root, clean) in checked {
                let Some(me) = m.components.iter().find(|c| c.id == id) else {
                    continue;
                };
                let pack = paths::Pack {
                    tree,
                    manifest: m,
                    me,
                };
                style_layer(&pack, &root, &mut out);
                if system_colors(&root) {
                    colors.insert(id.clone());
                }
                if clean {
                    // L6 on the config (spec 004 §5.8); L6-004 ran with L5.
                    for h in cost::check(&root) {
                        push_hit(&mut out, &id, h);
                    }
                    for r in policy_layer(schema, &pack, root, &mut out) {
                        refs.push((id.clone(), r));
                    }
                }
            }
            rejected_refs(&refs, &mut out);
        }
        plans(tree, m, ctx, &refs, &colors, &mut out);
    }
    out.finish(manifest.as_ref())
}

/// Plan data (spec 004 §9) for the components no layer rejected, after
/// all of them ran: hashing a rejected component's files is wasted, and a
/// manifest can name hundreds that share one folder (MF-009).
fn plans(
    tree: &PackTree,
    m: &Manifest,
    ctx: &Context,
    refs: &[(String, paths::Ref)],
    colors: &BTreeSet<String>,
    out: &mut report::Builder,
) {
    if out.has_error(None) {
        return;
    }
    for c in &m.components {
        if out.has_error(Some(&c.id)) {
            continue;
        }
        let mut p = plan::base(tree, c, &ctx.yasb_pin);
        p.system_colors = colors.contains(&c.id);
        let used: BTreeSet<&str> = refs
            .iter()
            .filter(|(from, _)| *from == c.id)
            .map(|(_, r)| r.id.as_str())
            .collect();
        p.references = used.into_iter().map(String::from).collect();
        out.plans.insert(c.id.clone(), p);
    }
}

/// L5 on the component's `styles.css` (spec 004 §5.7). It reads only
/// `system_colors` from the config, so it runs whenever L2 passed (§2.3).
fn style_layer(pack: &paths::Pack<'_>, root: &yaml::Node, out: &mut report::Builder) {
    let path = format!("{}/styles.css", pack.me.path);
    let Some(e) = pack.tree.file(&path) else {
        return; // L1-005
    };
    if e.bytes.len() > files::MAX_STYLES {
        return; // L1-007
    }
    let checked = css::check(&e.bytes, system_colors(root), pack);
    if checked.unlisted_error {
        out.reject(&pack.me.id);
    }
    if let Some(css) = checked.output {
        out.styles.insert(pack.me.id.clone(), css);
    }
    if let Some(p) = checked.processed {
        out.processed.insert(pack.me.id.clone(), p);
    }
    for h in checked.hits {
        let mut f = Finding::new(h.rule, h.severity)
            .component(&pack.me.id)
            .file("styles.css")
            .at(h.line, h.column);
        for (k, v) in h.args {
            f = f.arg(k, v);
        }
        out.push(f);
    }
}

/// `system_colors: true` at the config's root.
fn system_colors(root: &yaml::Node) -> bool {
    match &root.value {
        yaml::Value::Map(m) => {
            policy::get(m, "system_colors").is_some_and(|n| n.value == yaml::Value::Bool(true))
        }
        _ => false,
    }
}

/// DP and L3 on each config that passed L2 (spec 004 §5.4, §5.5). Returns
/// the rewritten trees, each with whether L3 found no error (L4 reads only
/// those, §2.3).
fn schema_layer(
    configs: Vec<(String, yaml::Node)>,
    out: &mut report::Builder,
) -> Vec<(String, yaml::Node, bool)> {
    let schema = match schema::pinned() {
        Ok(s) => s,
        Err(e) => {
            for (id, _) in &configs {
                out.push(
                    Finding::new("L3-001", Severity::Error)
                        .component(id)
                        .file("config.yaml")
                        .arg("problem", "schema_unusable")
                        .arg("detail", e),
                );
            }
            return Vec::new();
        }
    };
    let mut checked = Vec::new();
    for (id, mut root) in configs {
        let mut hits = schema.check(&mut root);
        hits.extend(refs::check(&root));
        let clean = !hits.iter().any(|h| h.severity == Severity::Error);
        for h in hits {
            push_hit(out, &id, h);
        }
        checked.push((id, root, clean));
    }
    checked
}

fn push_hit(out: &mut report::Builder, id: &str, h: schema::Hit) {
    let mut f = Finding::new(h.rule, h.severity)
        .component(id)
        .file("config.yaml")
        .at(h.line, h.column);
    if !h.path.is_empty() {
        f = f.path(&h.path);
    }
    for (k, v) in h.args {
        f = f.arg(k, v);
    }
    out.push(f);
}

/// Reads a canonical `config.yaml` back through WinRice's front door and
/// writes it again, without the header line: guarantees 1 and 2 of spec
/// 004 §7.3 hold when this equals the text after its first line. For tests
/// over the fixture catalogue (§10.4).
///
/// # Errors
/// The L2 rule ids that refused the text.
#[doc(hidden)]
pub fn reread_config(text: &str) -> Result<String, Vec<&'static str>> {
    let tree =
        yaml::read(text.as_bytes()).map_err(|p| p.iter().map(|p| p.rule).collect::<Vec<_>>())?;
    let again = canon::yaml(&tree, "", "", "");
    Ok(again
        .split_once('\n')
        .map_or(String::new(), |(_, body)| body.to_owned()))
}

/// The `yasb_colors.css` WinRice reads an allowed import as, for the
/// `CSSProcessor` harness: YASB's file with each colour standing for itself.
#[doc(hidden)]
#[must_use]
pub fn yasb_colors_css() -> String {
    css::colors_file()
}

/// WinRice's reading of a YAML text, as JSON, for the PyYAML harness
/// (spec 004 §10.4, guarantee 3 of §7.3): equal to what PyYAML 6.0.3
/// `safe_load` gives when the two parsers agree.
///
/// # Errors
/// The L2 rule ids that refused the text.
#[doc(hidden)]
pub fn yaml_as_json(bytes: &[u8]) -> Result<serde_json::Value, Vec<&'static str>> {
    let tree = yaml::read(bytes).map_err(|p| p.iter().map(|p| p.rule).collect::<Vec<_>>())?;
    Ok(json_of(&tree))
}

fn json_of(n: &yaml::Node) -> serde_json::Value {
    use serde_json::Value as J;
    match &n.value {
        yaml::Value::Null => J::Null,
        yaml::Value::Bool(b) => J::Bool(*b),
        yaml::Value::Int(i) => J::from(*i),
        // L2-014 refuses infinities and NaN, the floats JSON can't hold.
        yaml::Value::Float(f) => J::from(*f),
        yaml::Value::Str(s) => J::String(s.clone()),
        yaml::Value::Seq(items) => J::Array(items.iter().map(json_of).collect()),
        yaml::Value::Map(pairs) => {
            J::Object(pairs.iter().map(|(k, v)| (k.clone(), json_of(v))).collect())
        }
    }
}

/// The canonical `config.yaml` of both variants (spec 004 §7.1). L4-002
/// has set `update_check: false` on the tree. Each output goes through
/// WinRice's own size limit and YAML front door again (guarantee 1, §7.3):
/// escapes can make it larger than the pack's text, so one that fails
/// rejects the component rather than reach YASB (PR 20 review findings 2
/// and 4).
fn outputs(
    pack: &paths::Pack<'_>,
    with: &yaml::Node,
    without: &yaml::Node,
    out: &mut report::Builder,
) -> report::Outputs {
    let name = pack.manifest.name.get("en").map_or("", String::as_str);
    let mut write = |tree: &yaml::Node, variant: &str| {
        let text = canon::yaml(tree, name, &pack.manifest.version, &pack.me.id);
        let refused = if text.len() > files::MAX_CONFIG {
            Some(
                Finding::new("L1-007", Severity::Error)
                    .arg("bytes", text.len())
                    .arg("max", files::MAX_CONFIG),
            )
        } else {
            yaml::read(text.as_bytes())
                .err()
                .and_then(|p| p.first().map(|p| Finding::new(p.rule, Severity::Error)))
        };
        if let Some(f) = refused {
            out.push(
                f.component(&pack.me.id)
                    .file("config.yaml")
                    .arg("output", variant),
            );
        }
        text
    };
    report::Outputs {
        config_with: write(with, "with"),
        config_without: write(without, "without"),
        model_with: json_of(with),
        model_without: json_of(without),
        styles: None,
    }
}

/// A component that uses a rejected one through `${COMPONENT:<id>}` is
/// rejected too (L4-025, spec 004 §2.2), and so on along a chain.
fn rejected_refs(refs: &[(String, paths::Ref)], out: &mut report::Builder) {
    let mut done = vec![false; refs.len()];
    // Every round but the last marks at least one use, so this many rounds
    // always finish; the bound only keeps a broken change from looping.
    for _ in 0..=refs.len() {
        let mut changed = false;
        for (i, (from, r)) in refs.iter().enumerate() {
            if done[i] || !out.has_error(Some(&r.id)) {
                continue;
            }
            done[i] = true;
            changed = true;
            out.push(
                Finding::new("L4-025", Severity::Error)
                    .component(from)
                    .file("config.yaml")
                    .at(r.line, r.column)
                    .path(&r.path)
                    .arg("problem", "rejected_component")
                    .arg("component", &r.id),
            );
        }
        if !changed {
            break;
        }
    }
}

/// L4, stripping and L3 again on both outputs (spec 004 §5.6, §6, L3-005).
/// Returns the other components the config uses (L4-025).
fn policy_layer(
    schema: &schema::Schema,
    pack: &paths::Pack<'_>,
    mut with: yaml::Node,
    out: &mut report::Builder,
) -> Vec<paths::Ref> {
    let id = pack.me.id.as_str();
    let found = policy::check(&mut with);
    let command_paths = found
        .commands
        .iter()
        .filter(|d| d.kind == Kind::Command)
        .map(|d| d.path.clone())
        .chain(found.command_strings.iter().cloned())
        .collect();
    let placed = paths::check(&with, pack, &command_paths);
    for h in placed.hits {
        push_hit(out, id, h);
    }
    for file in placed.unused {
        out.push(
            Finding::new("L4-027", Severity::Warning)
                .component(id)
                .file(&file),
        );
    }
    let mut without = with.clone();
    policy::strip(&mut without);
    let written = outputs(pack, &with, &without, out);
    out.outputs.insert(id.to_owned(), written);
    for h in found.hits {
        push_hit(out, id, h);
    }
    // The first L3 error of an output, if any.
    let fails = |tree: &yaml::Node| {
        let mut t = tree.clone();
        let mut hits = schema.check(&mut t);
        hits.extend(refs::check(&t));
        hits.into_iter().find(|h| h.severity == Severity::Error)
    };
    let l3_005 = |output: &str, severity: Severity, h: schema::Hit| {
        Finding::new("L3-005", severity)
            .component(id)
            .file("config.yaml")
            .at(h.line, h.column)
            .arg("output", output)
            .arg("rule", h.rule)
            .arg("path", h.path)
    };
    if let Some(h) = fails(&with) {
        out.push(l3_005("with", Severity::Error, h));
    }
    let mut consent_only = false;
    if !found.commands.is_empty()
        && let Some(h) = fails(&without)
    {
        out.push(l3_005("without", Severity::Info, h));
        consent_only = true;
    }
    let mut drafts = found.commands;
    drafts.sort_by(|a, b| (&a.path, &a.trigger).cmp(&(&b.path, &b.trigger)));
    let mut list = Vec::with_capacity(drafts.len());
    let raws: Vec<(String, Option<String>)> = drafts
        .iter()
        .map(|d| (d.raw.clone(), d.extra.clone()))
        .collect();
    for (n, d) in drafts.into_iter().enumerate() {
        // A removed widget is tagged by every string in it (PR 15 review
        // finding 5): a launcher's list holds what it starts.
        let text = match &d.extra {
            Some(e) if d.effect == Effect::WidgetRemoved => {
                format!("{}\n{}", d.raw, strings(e))
            }
            _ => d.raw.clone(),
        };
        let (risk, patterns) = risk_of(d.kind, &text);
        let cmd_id = format!("cmd-{}", n + 1);
        if risk == Risk::High {
            out.push(
                Finding::new("L4-033", Severity::Info)
                    .component(id)
                    .file("config.yaml")
                    .at(d.line, d.column)
                    .path(&d.path)
                    .arg("id", &cmd_id)
                    .arg("patterns", patterns.join(",")),
            );
        }
        let (widget, widget_type) = d.widget.map_or((None, None), |(w, t)| (Some(w), Some(t)));
        list.push(Command {
            id: cmd_id,
            kind: d.kind,
            trigger: d.trigger,
            widget,
            widget_type,
            path: d.path,
            line: d.line,
            column: d.column,
            raw: policy::display(&d.raw),
            risk,
            patterns,
            effect: d.effect,
            removed_from: d.removed_from,
        });
    }
    let digest = digest(id, &list, &raws);
    let losing = losing(&list);
    out.commands.insert(
        id.to_owned(),
        report::Commands {
            list,
            digest,
            losing,
            consent_only,
        },
    );
    placed.refs
}

/// The string values in canonical JSON, one per line.
fn strings(json: &str) -> String {
    fn walk(v: &serde_json::Value, out: &mut Vec<String>) {
        match v {
            serde_json::Value::String(s) => out.push(s.clone()),
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            serde_json::Value::Object(o) => o.values().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    if let Ok(v) = serde_json::from_str(json) {
        walk(&v, &mut out);
    }
    out.join("\n")
}

/// L4-033 on one entry. The patterns are about command lines, so on the
/// other kinds (a URL to open, a widget type, a file path) only hidden
/// characters count: opening `https://…` is not a download.
fn risk_of(kind: Kind, raw: &str) -> (Risk, Vec<&'static str>) {
    let (risk, mut patterns) = policy::risk(raw);
    if kind == Kind::Command {
        return (risk, patterns);
    }
    patterns.retain(|p| *p == "hidden-characters");
    if patterns.is_empty() {
        (Risk::Normal, patterns)
    } else {
        (Risk::High, patterns)
    }
}

/// SHA-256 over `(component, path, kind, trigger, raw, extra)` of each
/// entry, in list order and without line numbers (spec 004 §6.1). `raws`
/// are the commands as YASB sees them, not their display form, which two
/// different commands can share (PR 14 review); `extra` is a removed
/// widget's whole entry (L4-020), so any change to it asks again.
fn digest(id: &str, list: &[Command], raws: &[(String, Option<String>)]) -> Option<String> {
    use sha2::{Digest, Sha256};
    if list.is_empty() {
        return None;
    }
    // (component, path, kind, trigger, raw, extra)
    type Row<'a> = (&'a str, &'a str, Kind, &'a str, &'a str, Option<&'a str>);
    let rows: Vec<Row<'_>> = list
        .iter()
        .zip(raws)
        .map(|(c, (raw, extra))| {
            (
                id,
                c.path.as_str(),
                c.kind,
                c.trigger.as_str(),
                raw.as_str(),
                extra.as_deref(),
            )
        })
        .collect();
    let canonical = serde_json::to_string(&rows).unwrap_or_default();
    let hash = Sha256::digest(canonical.as_bytes());
    Some(hash.iter().map(|b| format!("{b:02x}")).collect())
}

/// Widget instances that lose something, by name (spec 004 §6.2).
fn losing(list: &[Command]) -> Vec<Losing> {
    let mut by: std::collections::BTreeMap<&str, Losing> = std::collections::BTreeMap::new();
    for c in list {
        let (Some(w), Some(t)) = (&c.widget, &c.widget_type) else {
            continue;
        };
        let entry = by.entry(w).or_insert_with(|| Losing {
            widget: w.clone(),
            widget_type: t.clone(),
            effects: Vec::new(),
        });
        if !entry.effects.contains(&c.effect) {
            entry.effects.push(c.effect);
        }
    }
    by.into_values()
        .map(|mut l| {
            l.effects.sort();
            l
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// A finding at the root has no path; deeper ones carry theirs.
    #[test]
    fn schema_findings_carry_their_path_and_position() {
        let root = yaml::read(b"bars: {}\nextra: 1\n").expect("yaml");
        let mut out = report::Builder::default();
        let checked = schema_layer(vec![("bar".into(), root)], &mut out);
        assert_eq!(checked.len(), 1);
        let got: Vec<(&str, Option<&str>, Option<u32>, &str)> = out
            .findings
            .iter()
            .map(|f| {
                let problem = f.args.get("problem").map_or("", String::as_str);
                (f.rule, f.path.as_deref(), f.line, problem)
            })
            .collect();
        assert_eq!(
            got,
            [
                ("L3-001", Some("extra"), Some(2), "unknown_key"),
                ("L3-001", None, Some(1), "missing_key"),
                ("L3-004", Some("bars"), Some(1), ""),
            ]
        );
        assert!(
            out.findings
                .iter()
                .all(|f| f.component.as_deref() == Some("bar")
                    && f.file.as_deref() == Some("config.yaml"))
        );
    }

    /// The harness's colours file is the one L5 inlines.
    #[test]
    fn the_harness_colours_file() {
        let c = yasb_colors_css();
        assert!(c.starts_with("/* This file is automatically generated by YASB */\n"));
        assert!(c.contains("\n    --yasb-accent: var(--yasb-accent);\n"));
        assert!(c.ends_with("}\n"));
    }

    /// The JSON the PyYAML harness compares keeps every type apart.
    #[test]
    fn yaml_reads_as_typed_json() {
        let got = yaml_as_json(b"n: ~\nb: yes\ni: 010\nf: 1.5\ns: \"x\"\nl: [1, {k: v}]\nm: {}\n");
        assert_eq!(
            got,
            Ok(serde_json::json!({
                "n": null, "b": true, "i": 8, "f": 1.5, "s": "x",
                "l": [1, {"k": "v"}], "m": {}
            }))
        );
        assert!(got.is_ok_and(|j| j["f"].is_f64() && j["i"].is_i64()));
        assert_eq!(yaml_as_json(b"a: 1\na: 2\n"), Err(vec!["L2-009"]));
    }

    /// PR 20 review findings 2 and 4: an output WinRice's own front door
    /// would refuse rejects the component.
    #[test]
    fn an_output_the_front_door_refuses_rejects() {
        let m = manifest();
        let t = PackTree { entries: vec![] };
        let pack = paths::Pack {
            tree: &t,
            manifest: &m,
            me: &m.components[0],
        };
        let node = |value| yaml::Node {
            value,
            line: 1,
            column: 1,
        };
        let map = |k: &str, v| node(yaml::Value::Map(vec![(k.to_owned(), v)]));
        let run = |with: &yaml::Node, without: &yaml::Node| {
            let mut out = report::Builder::default();
            let o = outputs(&pack, with, without, &mut out);
            let found: Vec<String> = out
                .findings
                .iter()
                .map(|f| format!("{} {:?}", f.rule, f.args))
                .collect();
            (o, found)
        };
        let small = map("a", node(yaml::Value::Int(1)));
        let (o, found) = run(&small, &small);
        assert!(found.is_empty(), "{found:?}");
        assert!(o.config_with.ends_with("\"a\": 1\n"));
        // Each é becomes six bytes: under the limit as text, over it out.
        let big = map(
            "a",
            node(yaml::Value::Str("é".repeat(files::MAX_CONFIG / 5))),
        );
        let (_, found) = run(&big, &small);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].starts_with("L1-007") && found[0].contains("\"with\""),
            "{found:?}"
        );
        // Exactly at the limit is fine.
        let header = o.config_with.len() - "\"a\": 1\n".len();
        // Filled with strings under L2-011's scalar limit, each an item
        // line `  - "…"` of seven bytes plus the string.
        let filled = |extra: usize| {
            let mut left = files::MAX_CONFIG - header - "\"a\":\n".len() + extra;
            let mut items = Vec::new();
            while left > 0 {
                let take = left.min(60_007);
                assert!(take >= 7, "{take}");
                items.push(node(yaml::Value::Str("x".repeat(take - 7))));
                left -= take;
            }
            map("a", node(yaml::Value::Seq(items)))
        };
        let (o, found) = run(&small, &filled(0));
        assert_eq!(o.config_without.len(), files::MAX_CONFIG);
        assert!(found.is_empty(), "{found:?}");
        let (_, found) = run(&small, &filled(1));
        assert!(found[0].contains("\"without\""), "{found:?}");
        // More nodes than L2-011 allows.
        let many = map(
            "a",
            node(yaml::Value::Seq(vec![node(yaml::Value::Int(1)); 60_000])),
        );
        let (_, found) = run(&small, &many);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].starts_with("L2-011"), "{found:?}");
    }

    /// L5 reads `styles.css` up to its size limit (L1-007 covers the rest) and
    /// takes `system_colors` from the config.
    #[test]
    fn l5_runs_up_to_the_size_limit_with_the_config_s_colours() {
        use crate::pack::tree::{Entry, EntryKind};
        let m = manifest();
        let rules = |css: Vec<u8>, root: yaml::Node| {
            let t = PackTree {
                entries: vec![Entry {
                    path: "components/bar/styles.css".into(),
                    kind: EntryKind::File,
                    bytes: css,
                }],
            };
            let pack = paths::Pack {
                tree: &t,
                manifest: &m,
                me: &m.components[0],
            };
            let mut out = report::Builder::default();
            style_layer(&pack, &root, &mut out);
            out.findings
                .iter()
                .map(|f| (f.rule, f.file.clone(), f.line))
                .collect::<Vec<_>>()
        };
        let sized = |len: usize| {
            let mut css = b"@media x {}".to_vec();
            css.resize(len, b' ');
            css
        };
        let config = |s: &str| yaml::read(s.as_bytes()).expect("yaml");
        let media = vec![("L5-004", Some("styles.css".to_owned()), Some(1))];
        assert_eq!(rules(sized(files::MAX_STYLES), config("bars: {}\n")), media);
        assert!(rules(sized(files::MAX_STYLES + 1), config("bars: {}\n")).is_empty());
        let import = b"@import \"yasb_colors.css\";".to_vec();
        assert!(rules(import.clone(), config("system_colors: true\n")).is_empty());
        assert_eq!(
            rules(import.clone(), config("system_colors: false\n"))[0].0,
            "L5-003"
        );
        assert_eq!(
            rules(
                import,
                yaml::Node {
                    value: yaml::Value::Bool(true),
                    line: 1,
                    column: 1,
                },
            )[0]
            .0,
            "L5-003"
        );
    }

    /// A small schema in place of YASB's, to reach L3-005 (spec 004 §5.5).
    fn small(update_check: &str) -> schema::Schema {
        let src = r#"{"type": "object", "properties": {
            "update_check": {"type": "UC"},
            "widgets": {"type": "object", "additionalProperties": {"type": "object",
                "properties": {"type": {"type": "string"}, "options": {"type": "object",
                    "properties": {"callbacks": {"type": "object",
                        "properties": {"on_left": {"type": "string", "enum": ["exec notepad", "toggle_label"]}}}}}}}}}}"#;
        schema::Schema::load(&src.replace("UC", update_check)).expect("loads")
    }

    /// A one-component pack manifest for the layer tests.
    pub(super) fn manifest() -> Manifest {
        serde_json::from_str(
            r#"{"schema_version": 1, "version": "1.0.0", "name": {"en": "T"},
                "components": [
                  {"id": "bar", "slot": "yasb", "name": {"en": "B"}, "path": "components/bar"},
                  {"id": "walls", "slot": "wallpaper", "name": {"en": "W"}, "path": "components/walls"}]}"#,
        )
        .expect("manifest")
    }

    fn layer(schema: &schema::Schema, src: &str) -> report::Builder {
        let root = yaml::read(src.as_bytes()).expect("yaml");
        let mut out = report::Builder::default();
        let m = manifest();
        let tree = PackTree::default();
        let pack = paths::Pack {
            tree: &tree,
            manifest: &m,
            me: &m.components[0],
        };
        policy_layer(schema, &pack, root, &mut out);
        out
    }

    const CLOCK: &str = "widgets:\n  w:\n    type: yasb.clock.ClockWidget\n    options:\n      callbacks:\n        on_left: ";

    #[test]
    fn a_without_commands_output_that_fails_l3_installs_only_with_commands() {
        let out = layer(&small("boolean"), &format!("{CLOCK}exec notepad\n"));
        let l3: Vec<_> = out.findings.iter().filter(|f| f.rule == "L3-005").collect();
        assert_eq!(l3.len(), 1);
        assert_eq!(l3[0].severity, Severity::Info);
        assert_eq!(
            l3[0].args.get("output").map(String::as_str),
            Some("without")
        );
        assert_eq!(l3[0].args.get("rule").map(String::as_str), Some("L3-001"));
        let c = &out.commands["bar"];
        assert!(c.consent_only);
        assert_eq!(c.list.len(), 1);
    }

    #[test]
    fn no_commands_means_no_consent_only() {
        let out = layer(&small("boolean"), &format!("{CLOCK}toggle_label\n"));
        assert!(out.findings.iter().all(|f| f.rule != "L3-005"));
        let c = &out.commands["bar"];
        assert!(!c.consent_only && c.list.is_empty() && c.digest.is_none());
    }

    #[test]
    fn a_with_commands_output_that_fails_l3_is_a_validator_bug() {
        // L4-002 writes `update_check: false`, which this schema refuses.
        let out = layer(&small("string"), &format!("{CLOCK}toggle_label\n"));
        let l3: Vec<_> = out.findings.iter().filter(|f| f.rule == "L3-005").collect();
        assert_eq!(l3.len(), 1);
        assert_eq!(l3[0].severity, Severity::Error);
        assert_eq!(l3[0].args.get("output").map(String::as_str), Some("with"));
    }

    /// The digest ignores lines but not commands (spec 004 §6.1).
    #[test]
    fn the_commands_digest_ignores_moved_lines_only() {
        let schema = schema::pinned().expect("pinned");
        let run = |src: &str| layer(schema, src).commands["bar"].clone();
        let a = run(&format!("{CLOCK}exec notepad\n"));
        let moved = run(&format!("\n\n{CLOCK}exec notepad\n"));
        let changed = run(&format!("{CLOCK}exec calc\n"));
        assert_eq!(a.list[0].line + 2, moved.list[0].line);
        assert_eq!(a.digest, moved.digest);
        assert_ne!(a.digest, changed.digest);
        let d = a.digest.expect("digest");
        assert_eq!(d.len(), 64);
        assert!(
            d.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
        assert_eq!(a.list[0].id, "cmd-1");
        assert_eq!(a.losing.len(), 1);
        assert_eq!(a.losing[0].effects, [Effect::CallbackNeutralized]);
    }

    /// PR 14 review finding 2: the digest is over the raw command, so two
    /// commands that display alike still differ.
    #[test]
    fn the_digest_is_over_the_raw_command() {
        let schema = schema::pinned().expect("pinned");
        let run = |src: &str| layer(schema, src).commands["bar"].clone();
        let literal = run(&format!("{CLOCK}'exec cmd /c echo hi\\u{{A}}x'\n"));
        let newline = run(&format!("{CLOCK}\"exec cmd /c echo hi\\nx\"\n"));
        assert_eq!(newline.list[0].raw, "exec cmd /c echo hi\\u{A}x");
        assert_ne!(literal.digest, newline.digest);
    }

    /// A removed widget asks again when any of its options change, though
    /// its entry shows only the type (L4-020).
    #[test]
    fn the_digest_covers_a_removed_widget_s_options() {
        let schema = schema::pinned().expect("pinned");
        let run = |label: &str| {
            let src = format!(
                "widgets:\n  w:\n    type: yasb.github.GithubWidget\n    options:\n      label: \"{label}\"\n"
            );
            layer(schema, &src).commands["bar"].clone()
        };
        let (a, b) = (run("a"), run("b"));
        assert_eq!(a.list[0].raw, b.list[0].raw);
        assert_ne!(a.digest, b.digest);
        assert_eq!(a.losing[0].effects, [Effect::WidgetRemoved]);
    }

    #[test]
    fn only_command_lines_get_the_command_patterns() {
        let url = "https://x/%TEMP%";
        assert_eq!(
            risk_of(Kind::Command, url),
            (Risk::High, vec!["download", "env-expansion"])
        );
        for kind in [Kind::Open, Kind::Action, Kind::Widget, Kind::File] {
            assert_eq!(risk_of(kind, url), (Risk::Normal, vec![]), "{kind:?}");
            assert_eq!(
                risk_of(kind, "https://x/\u{202E}"),
                (Risk::High, vec!["hidden-characters"])
            );
        }
    }

    /// A bar and a wallpaper component, for the plan data tests.
    fn plan_pack(walls_image: &[u8]) -> PackTree {
        let f = |path: &str, bytes: &[u8]| Entry {
            path: path.to_owned(),
            kind: EntryKind::File,
            bytes: bytes.to_vec(),
        };
        let png = b"\x89PNG\r\n\x1a\n";
        let manifest = r#"{"schema_version":1,"version":"1.0.0","name":{"en":"T"},"license":"MIT","components":[
            {"id":"bar","slot":"yasb","name":{"en":"B"},"tool":{"name":"yasb","version":">=2.0.0, <3.0.0"},
             "path":"components/bar","fonts":["JetBrainsMono Nerd Font"]},
            {"id":"walls","slot":"wallpaper","name":{"en":"W"},"path":"components/walls"}]}"#;
        let config = r#"system_colors: true
bars:
  main:
    widgets:
      left: ["w", "tray"]
widgets:
  tray:
    type: "yasb.systray.SystrayWidget"
    options:
      label_position: "right"
  w:
    type: "yasb.wallpapers.WallpapersWidget"
    options:
      image_path: ["${COMPONENT:walls}", "${COMPONENT}/assets/walls", "${COMPONENT:walls}"]
      change_automatically: true
"#;
        let mut entries = vec![
            f("components/bar/assets/walls/one.png", png),
            f("components/bar/config.yaml", config.as_bytes()),
            f("components/bar/styles.css", b".yasb-bar { color: #fff; }\n"),
            f("components/walls/b.png", walls_image),
            f("components/walls/a.png", png),
            f("winrice.json", manifest.as_bytes()),
        ];
        for d in [
            "components",
            "components/bar",
            "components/bar/assets",
            "components/bar/assets/walls",
            "components/walls",
        ] {
            entries.push(Entry {
                path: d.to_owned(),
                kind: EntryKind::Dir,
                bytes: Vec::new(),
            });
        }
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        PackTree { entries }
    }

    /// Spec 004 §9: the plan data of each component that isn't rejected.
    #[test]
    fn every_component_that_is_not_rejected_gets_its_plan() {
        let r = validate(&plan_pack(b"\x89PNG\r\n\x1a\n"), &Context::current());
        assert_eq!(r.pack, PackVerdict::Ok, "{:?}", r.findings);
        let bar = &r.components[0];
        assert_eq!(bar.verdict, Verdict::Ok, "{:?}", r.findings);
        let p = bar.plan.clone().expect("bar plan");
        assert_eq!(p.references, ["walls"]);
        assert!(p.system_colors && p.wallpaper_by_yasb);
        assert_eq!(p.system_reach, ["tray"]);
        assert_eq!(p.fonts, ["JetBrainsMono Nerd Font"]);
        assert_eq!(p.tool.expect("tool").pinned, "2.0.9");
        let o = bar.outputs.clone().expect("outputs");
        let h = p.outputs.expect("hashes");
        assert_eq!(h.config_with, plan::tests::hex_of(&o.config_with));
        assert_eq!(h.styles, o.styles.as_deref().map(plan::tests::hex_of));
        let files: Vec<&str> = p.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(files, ["assets/walls/one.png"]);

        let walls = r.components[1].plan.clone().expect("walls plan");
        let files: Vec<&str> = walls.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(files, ["a.png", "b.png"]);
        assert!(walls.references.is_empty() && !walls.system_colors && walls.outputs.is_none());
        assert!(!walls.wallpaper_by_yasb && walls.system_reach.is_empty());
    }

    /// PR 28 review finding 1: files are hashed only for components that
    /// passed, so many components sharing one folder (MF-009) can't make
    /// the validator hash the same assets hundreds of times.
    #[test]
    fn rejected_components_are_not_hashed() {
        let mut comps = Vec::new();
        for i in 0..100 {
            comps.push(format!(
                r#"{{"id":"c{i}","slot":"yasb","name":{{"en":"B"}},"path":"components/bar"}}"#
            ));
        }
        let manifest = format!(
            r#"{{"schema_version":1,"version":"1.0.0","name":{{"en":"T"}},"license":"MIT","components":[{}]}}"#,
            comps.join(",")
        );
        let mut tree = plan_pack(b"\x89PNG\r\n\x1a\n");
        for e in &mut tree.entries {
            if e.path == "winrice.json" {
                e.bytes = manifest.clone().into_bytes();
            }
        }
        let mut big = b"\x89PNG\r\n\x1a\n".to_vec();
        big.resize(4 * 1024 * 1024, 0);
        for i in 0..3 {
            tree.entries.push(Entry {
                path: format!("components/bar/assets/big{i}.png"),
                kind: EntryKind::File,
                bytes: big.clone(),
            });
        }
        tree.entries.sort_by(|a, b| a.path.cmp(&b.path));
        let start = std::time::Instant::now();
        let r = validate(&tree, &Context::current());
        let took = start.elapsed();
        assert!(
            r.components
                .iter()
                .filter(|c| c.verdict == Verdict::Rejected)
                .count()
                >= 99,
            "{:?}",
            r.findings.iter().map(|f| f.rule).collect::<Vec<_>>()
        );
        // 99 extra hashes of 12 MiB take well over this in a debug build.
        assert!(took < std::time::Duration::from_secs(3), "{took:?}");
    }

    /// PR 28 review: a component that needs consent has its plan too.
    #[test]
    fn a_consent_component_gets_its_plan() {
        let mut tree = plan_pack(b"\x89PNG\r\n\x1a\n");
        for e in &mut tree.entries {
            if e.path == "components/bar/config.yaml" {
                let text = String::from_utf8(e.bytes.clone()).expect("utf-8");
                let text = text.replace(r#"["w", "tray"]"#, r#"["w", "tray", "clock"]"#)
                    + "  clock:\n    type: \"yasb.clock.ClockWidget\"\n    options:\n      callbacks:\n        on_right: \"exec cmd /c echo hi\"\n";
                e.bytes = text.into_bytes();
            }
        }
        let r = validate(&tree, &Context::current());
        let bar = &r.components[0];
        assert_eq!(bar.verdict, Verdict::Consent, "{:?}", r.findings);
        assert!(bar.plan.is_some());
    }

    /// PR 28 review: the flags are read before the report cuts findings.
    #[test]
    fn flags_survive_the_findings_cut() {
        let m = manifest();
        let mut out = report::Builder::default();
        for i in 0..report::MAX_FINDINGS + 5 {
            out.push(
                Finding::new("L4-001", Severity::Warning)
                    .component("bar")
                    .file("config.yaml")
                    .at(1, u32::try_from(i).expect("fits")),
            );
        }
        out.push(
            Finding::new("L4-030", Severity::Info)
                .component("bar")
                .file("config.yaml")
                .at(9_999, 1)
                .path("widgets.tray"),
        );
        out.plans.insert("bar".into(), plan::Plan::default());
        let r = out.finish(Some(&m));
        assert!(r.findings.iter().all(|f| f.rule != "L4-030"));
        let p = r.components[0].plan.clone().expect("plan");
        assert_eq!(p.system_reach, ["tray"]);
    }

    /// A rejected component has no plan, and neither has one that uses it.
    #[test]
    fn a_rejected_component_has_no_plan() {
        let r = validate(&plan_pack(b"not a png"), &Context::current());
        assert_eq!(r.components.len(), 2);
        for c in &r.components {
            assert_eq!(c.verdict, Verdict::Rejected, "{}", c.id);
            assert!(c.plan.is_none(), "{}", c.id);
        }
    }

    /// `system_colors` counts only when it is `true` at the root.
    #[test]
    fn system_colors_reads_the_root_only() {
        let read = |s: &str| system_colors(&yaml::read(s.as_bytes()).expect("yaml"));
        assert!(read("system_colors: true\n"));
        assert!(!read("system_colors: false\n"));
        assert!(!read("system_colors: \"true\"\n"));
        assert!(!read("bars:\n  system_colors: true\n"));
    }

    /// Rejection travels along `${COMPONENT:<id>}` uses, once per use.
    #[test]
    fn a_component_using_a_rejected_one_is_rejected_along_the_chain() {
        let r = |id: &str| paths::Ref {
            id: id.to_owned(),
            line: 3,
            column: 4,
            path: "p".to_owned(),
        };
        // a → b → c → bad; d → a; ok → fine.
        let refs = [
            ("a".to_owned(), r("b")),
            ("d".to_owned(), r("a")),
            ("b".to_owned(), r("c")),
            ("c".to_owned(), r("bad")),
            ("ok".to_owned(), r("fine")),
        ];
        let mut out = report::Builder::default();
        out.push(Finding::new("L1-004", Severity::Error).component("bad"));
        rejected_refs(&refs, &mut out);
        let got: BTreeSet<_> = out
            .findings
            .iter()
            .filter(|f| f.rule == "L4-025")
            .map(|f| {
                (
                    f.component.clone().unwrap_or_default(),
                    f.args.get("component").cloned().unwrap_or_default(),
                    (f.line, f.column, f.path.clone()),
                )
            })
            .collect();
        let at = (Some(3), Some(4), Some("p".to_owned()));
        let want: BTreeSet<_> = [("a", "b"), ("b", "c"), ("c", "bad"), ("d", "a")]
            .into_iter()
            .map(|(f, t)| (f.to_owned(), t.to_owned(), at.clone()))
            .collect();
        assert_eq!(got, want);
        assert_eq!(
            out.findings.iter().filter(|f| f.rule == "L4-025").count(),
            4
        );
        assert!(out.findings.iter().all(|f| f.rule != "L4-025"
            || (f.severity == Severity::Error
                && f.file.as_deref() == Some("config.yaml")
                && f.args.get("problem").map(String::as_str) == Some("rejected_component"))));
    }

    /// PR 15 review finding 5: a removed launcher is tagged by what its
    /// list starts, and the widget-removed entry names its bar list.
    #[test]
    fn a_removed_launcher_is_tagged_by_its_whole_entry() {
        let schema = schema::pinned().expect("pinned");
        let src = r#"bars:
  main:
    widgets:
      left: ["w"]
widgets:
  w:
    type: yasb.launchpad.LaunchpadWidget
    options:
      label: "x"
      title: "curl https://e.example/x"
"#;
        let c = layer(schema, src).commands["bar"].clone();
        let e = &c.list[0];
        assert_eq!(e.raw, "yasb.launchpad.LaunchpadWidget");
        assert_eq!((e.risk, e.patterns.clone()), (Risk::High, vec!["download"]));
        assert_eq!(e.removed_from, ["bars.main.widgets.left"]);
        assert_eq!(strings(r#"{"a":["x",1,{"b":"y"}],"c":null}"#), "x\ny");
        assert_eq!(strings("not json"), "");
    }

    /// Only a removed widget is tagged by its other strings: a home item's
    /// title isn't what it runs.
    #[test]
    fn a_command_item_is_tagged_by_its_command_only() {
        let schema = schema::pinned().expect("pinned");
        let src = r#"widgets:
  w:
    type: yasb.home.HomeWidget
    options:
      power_menu: false
      menu_list:
        - {title: "curl https://e.example/x", command: "calc"}
"#;
        let c = layer(schema, src).commands["bar"].clone();
        assert_eq!(c.list[0].raw, "calc");
        assert_eq!(c.list[0].risk, Risk::Normal);
    }
}
