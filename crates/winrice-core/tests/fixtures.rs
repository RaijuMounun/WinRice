//! Runs every fixture pack under `tests/fixtures/packs` and compares the
//! report with its `expected.json` (spec 004 §10). Also checks that every
//! implemented rule has a fixture (spec 004 §10.4, coverage).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
mod generated;

use winrice_core::pack::{self, Context, Entry, EntryKind, PackTree, Report};

fn fixtures_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/packs")
}

/// Every folder that holds an `expected.json`.
fn fixtures() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![fixtures_root()];
    while let Some(dir) = stack.pop() {
        if dir.join("expected.json").is_file() {
            out.push(dir);
            continue;
        }
        for e in std::fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            }
        }
    }
    out.sort();
    out
}

/// Reads a fixture folder into a tree, leaving out the test's own files.
fn read_tree(root: &Path) -> PackTree {
    let mut entries = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            let rel = p
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if rel == "expected.json" || rel == "expected" || rel.starts_with("expected/") {
                continue;
            }
            if p.is_dir() {
                entries.push(Entry {
                    path: rel,
                    kind: EntryKind::Dir,
                    bytes: Vec::new(),
                });
                stack.push(p);
            } else {
                // Fixtures are stored with LF; git may check them out with
                // CRLF on Windows, and the expected line numbers don't change.
                entries.push(Entry {
                    path: rel,
                    kind: EntryKind::File,
                    bytes: std::fs::read(&p).unwrap(),
                });
            }
        }
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    PackTree { entries }
}

/// `RULE@file:line`, `RULE@file` or `RULE`, as `expected.json` writes them.
fn key(f: &pack::Finding) -> String {
    let mut s = f.rule.to_owned();
    if let Some(file) = &f.file {
        s.push('@');
        s.push_str(file);
        if let Some(line) = f.line {
            s.push_str(&format!(":{line}"));
        }
    }
    s
}

fn sorted(v: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut v: Vec<String> = v.into_iter().collect();
    v.sort();
    v
}

fn strings(v: &Value) -> Vec<String> {
    sorted(
        v.as_array()
            .map(|a| {
                a.iter()
                    .map(|s| s.as_str().unwrap().to_owned())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default(),
    )
}

fn check(expected: &Value, report: &Report, dir: Option<&Path>) -> Vec<String> {
    let mut problems = Vec::new();
    // Output fixtures (spec 004 §10.2): expected files compared byte for byte.
    if let (Some(dir), Some(out)) = (dir, expected.get("outputs").and_then(Value::as_str)) {
        for c in &report.components {
            let Some(o) = &c.outputs else {
                problems.push(format!("{}: no outputs", c.id));
                continue;
            };
            for (variant, text) in [("with", &o.config_with), ("without", &o.config_without)] {
                let file = dir
                    .join(out)
                    .join(format!("{}.{variant}.config.yaml", c.id));
                match std::fs::read_to_string(&file) {
                    Ok(want) if want == *text => {}
                    Ok(_) => problems.push(format!("{}: {variant} config differs:\n{text}", c.id)),
                    Err(_) => problems.push(format!("{}: missing {}", c.id, file.display())),
                }
            }
            let file = dir.join(out).join(format!("{}.styles.css", c.id));
            match (&o.styles, std::fs::read_to_string(&file).ok()) {
                (None, None) => {}
                (Some(got), Some(want)) if *got == want => {}
                (got, want) => {
                    problems.push(format!("{}: styles {got:?}, expected {want:?}", c.id))
                }
            }
        }
    }
    let pack_verdict = serde_json::to_value(report.pack).unwrap();
    if expected["pack"] != pack_verdict {
        problems.push(format!(
            "pack verdict {pack_verdict}, expected {}",
            expected["pack"]
        ));
    }
    let got = sorted(report.findings_of(None).map(key));
    let want = strings(&expected["findings"]);
    if got != want {
        problems.push(format!("pack findings {got:?}, expected {want:?}"));
    }
    if let Some(c) = expected.get("collection") {
        let want = strings(c);
        if sorted(report.collection.clone()) != want {
            problems.push(format!(
                "collection {:?}, expected {want:?}",
                report.collection
            ));
        }
    }
    let want_components: BTreeMap<String, Value> =
        serde_json::from_value(expected["components"].clone()).unwrap();
    // Listed components (the pack is ok) carry a verdict; a rejected pack lists
    // none, and its expected components give findings only.
    let got_ids: BTreeSet<&str> = report.components.iter().map(|c| c.id.as_str()).collect();
    let want_ids: BTreeSet<&str> = want_components
        .iter()
        .filter(|(_, w)| w.get("verdict").is_some())
        .map(|(id, _)| id.as_str())
        .collect();
    if got_ids != want_ids {
        problems.push(format!("components {got_ids:?}, expected {want_ids:?}"));
    }
    for c in &report.components {
        let Some(want) = want_components.get(&c.id) else {
            continue;
        };
        let verdict = serde_json::to_value(c.verdict).unwrap();
        if want["verdict"] != verdict {
            problems.push(format!(
                "{}: verdict {verdict}, expected {}",
                c.id, want["verdict"]
            ));
        }
        // The command list (spec 004 §10.2): its length and the widgets
        // that lose something; a fixture without them expects none.
        let commands = want.get("commands").and_then(Value::as_u64).unwrap_or(0);
        if c.commands.len() as u64 != commands {
            problems.push(format!(
                "{}: {} commands, expected {commands}",
                c.id,
                c.commands.len()
            ));
        }
        let losing: Vec<String> = c.widgets_losing.iter().map(|l| l.widget.clone()).collect();
        let want_losing = want.get("widgets_losing").map(strings).unwrap_or_default();
        if losing != want_losing {
            problems.push(format!(
                "{}: widgets losing {losing:?}, expected {want_losing:?}",
                c.id
            ));
        }
    }
    // Component findings are compared whether or not the component is listed.
    let mut got: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for f in &report.findings {
        if let Some(id) = &f.component {
            got.entry(id.clone()).or_default().push(key(f));
        }
    }
    let ids: BTreeSet<String> = got.keys().chain(want_components.keys()).cloned().collect();
    for id in ids {
        let g = sorted(got.remove(&id).unwrap_or_default());
        let w = want_components
            .get(&id)
            .map(|w| strings(&w["findings"]))
            .unwrap_or_default();
        if g != w {
            problems.push(format!("{id}: findings {g:?}, expected {w:?}"));
        }
    }
    problems
}

#[test]
fn every_fixture_gets_its_expected_report() {
    let ctx = Context::current();
    let mut failures = Vec::new();
    let all = fixtures();
    assert!(!all.is_empty(), "no fixtures found");
    for dir in &all {
        let report = pack::validate(&read_tree(dir), &ctx);
        let expected: Value =
            serde_json::from_slice(&std::fs::read(dir.join("expected.json")).unwrap()).unwrap();
        let problems = check(&expected, &report, Some(dir));
        if !problems.is_empty() {
            let name = dir.strip_prefix(fixtures_root()).unwrap().display();
            failures.push(format!(
                "{name}:\n  {}\n  report: {}",
                problems.join("\n  "),
                serde_json::to_string(&report.findings).unwrap()
            ));
        }
    }
    for g in generated::all() {
        let report = pack::validate(&g.tree, &ctx);
        let problems = check(&g.expected, &report, None);
        if !problems.is_empty() {
            failures.push(format!(
                "generated {}:\n  {}\n  report: {}",
                g.name,
                problems.join("\n  "),
                serde_json::to_string(&report.findings).unwrap()
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} fixtures differ:\n{}",
        failures.len(),
        all.len(),
        failures.join("\n")
    );
}

/// Guarantees 1, 2 and 4 of spec 004 §7.3 on every output the catalogue
/// produces (§10.4): ASCII, one header comment and no other, and reading
/// the text back and writing it again gives the same bytes.
#[test]
fn every_output_round_trips() {
    let ctx = Context::current();
    let mut failures = Vec::new();
    let mut checked = 0;
    let reports = fixtures()
        .iter()
        .map(|d| (d.display().to_string(), pack::validate(&read_tree(d), &ctx)))
        .chain(
            generated::all()
                .into_iter()
                .map(|g| (g.name.to_string(), pack::validate(&g.tree, &ctx))),
        )
        .collect::<Vec<_>>();
    for (name, report) in &reports {
        for c in &report.components {
            // A rejected component has no outputs, any other has both.
            let rejected = serde_json::to_value(c.verdict).unwrap() == "rejected";
            if c.outputs.is_some() == rejected && c.slot == "yasb" {
                failures.push(format!("{name} {}: outputs and verdict disagree", c.id));
            }
            let Some(o) = &c.outputs else { continue };
            for (variant, text) in [("with", &o.config_with), ("without", &o.config_without)] {
                checked += 1;
                let (header, body) = text.split_once('\n').unwrap_or((text, ""));
                let ok_form = text.is_ascii()
                    && header.starts_with("# Generated by WinRice from pack ")
                    && !body.lines().any(|l| l.trim_start().starts_with('#'))
                    && text.ends_with('\n')
                    && body.contains("\"update_check\": false");
                match pack::reread_config(text) {
                    Ok(again) if ok_form && again == body => {}
                    other => failures.push(format!("{name} {} {variant}: {other:?}\n{text}", c.id)),
                }
            }
        }
    }
    assert!(checked >= 50, "only {checked} outputs");
    // Rendering (spec 004 §7.4) leaves no placeholder in either output.
    let folder = |id: &str| Some(pack::stand_in(id));
    for (name, report) in &reports {
        for c in &report.components {
            let Some(o) = &c.outputs else { continue };
            match pack::render(o, &c.id, &folder) {
                Ok(r) => {
                    let texts = [&r.config_with, &r.config_without];
                    let left = texts.iter().any(|t| t.contains("${COMPONENT"))
                        || r.styles
                            .as_deref()
                            .is_some_and(|s| s.contains("${COMPONENT"));
                    if left || pack::reread_config(&r.config_with).is_err() {
                        failures.push(format!("{name} {}: rendered {r:?}", c.id));
                    }
                }
                Err(e) => failures.push(format!("{name} {}: {e}", c.id)),
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn every_rule_has_a_fixture() {
    let mut covered = BTreeSet::new();
    let on_disk = fixtures().into_iter().map(|dir| {
        serde_json::from_slice::<Value>(&std::fs::read(dir.join("expected.json")).unwrap()).unwrap()
    });
    let made = generated::all().into_iter().map(|g| g.expected);
    for expected in on_disk.chain(made) {
        let mut all = strings(&expected["findings"]);
        if let Some(cs) = expected["components"].as_object() {
            for c in cs.values() {
                all.extend(strings(&c["findings"]));
            }
        }
        for f in all {
            covered.insert(f.split('@').next().unwrap().to_owned());
        }
    }
    let missing: Vec<&str> = pack::RULES
        .iter()
        .copied()
        .filter(|r| !covered.contains(*r))
        .collect();
    assert!(missing.is_empty(), "rules without a fixture: {missing:?}");
}

fn differential_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/differential")
}

/// The YAML parser differentials of spec 004 §8: a `same` case reads with
/// no problem (the PyYAML harness then compares it); any other names the
/// L2 rule that refuses it.
#[test]
fn yaml_differentials_get_their_expected_result() {
    let dir = differential_root().join("yaml");
    let expected: BTreeMap<String, String> =
        serde_json::from_slice(&std::fs::read(dir.join("expected.json")).unwrap()).unwrap();
    let mut failures = Vec::new();
    for (case, want) in &expected {
        let got = pack::yaml_as_json(&std::fs::read(dir.join(case)).unwrap());
        let ok = match (&got, want.as_str()) {
            (Ok(_), "same") => true,
            // Exactly that rule (PR 24 review finding 8).
            (Err(rules), rule) => rules.as_slice() == [rule],
            _ => false,
        };
        if !ok {
            failures.push(format!("{case}: {got:?}, expected {want}"));
        }
    }
    let on_disk = std::fs::read_dir(&dir).unwrap().count() - 1;
    assert_eq!(on_disk, expected.len(), "every case is listed");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Every YAML text WinRice reads or writes in the catalogue, each with
/// what PyYAML must read it as, named by kind:
/// - `in__`: a fixture `config.yaml` L2 accepts, or a `same` YAML
///   differential, with WinRice's reading of it;
/// - `out__`: an output, with the model it was written from (PR 24
///   review finding 4);
/// - `rendered__`: an output rendered with the stand-in root, what YASB
///   loads, with WinRice's reading of it (PR 24 review finding 2).
fn yaml_pairs() -> Vec<(String, Vec<u8>, Value)> {
    let ctx = Context::current();
    let trees = catalogue();
    let folder = |id: &str| Some(pack::stand_in(id));
    let mut pairs = Vec::new();
    for (name, tree) in trees {
        for e in &tree.entries {
            if e.kind == EntryKind::File
                && e.path.ends_with("config.yaml")
                && let Ok(json) = pack::yaml_as_json(&e.bytes)
            {
                let file = e.path.replace('/', "__");
                pairs.push((format!("in__{name}__{file}"), e.bytes.clone(), json));
            }
        }
        for c in pack::validate(&tree, &ctx).components {
            let Some(o) = c.outputs else { continue };
            let rendered = pack::render(&o, &c.id, &folder).expect("renders");
            let variants = [
                ("with", &o.config_with, &o.model_with, &rendered.config_with),
                (
                    "without",
                    &o.config_without,
                    &o.model_without,
                    &rendered.config_without,
                ),
            ];
            for (variant, text, model, shown) in variants {
                // Guarantee 1 in model terms: the output reads back as the
                // tree it was written from.
                assert_eq!(
                    pack::yaml_as_json(text.as_bytes()).as_ref(),
                    Ok(model),
                    "{name} {}",
                    c.id
                );
                let stem = format!("{name}__{}.{variant}", c.id);
                pairs.push((
                    format!("out__{stem}"),
                    text.clone().into_bytes(),
                    model.clone(),
                ));
                let json = pack::yaml_as_json(shown.as_bytes()).expect("rendered reads back");
                pairs.push((
                    format!("rendered__{stem}"),
                    shown.clone().into_bytes(),
                    json,
                ));
            }
        }
    }
    for case in same_differentials() {
        let bytes = std::fs::read(differential_root().join("yaml").join(&case)).unwrap();
        let json = pack::yaml_as_json(&bytes).expect("same case");
        pairs.push((format!("in__differential__{case}"), bytes, json));
    }
    pairs
}

/// The YAML differentials PyYAML must read as WinRice does.
fn same_differentials() -> Vec<String> {
    let dir = differential_root().join("yaml");
    let expected: BTreeMap<String, String> =
        serde_json::from_slice(&std::fs::read(dir.join("expected.json")).unwrap()).unwrap();
    expected
        .into_iter()
        .filter(|(_, w)| w == "same")
        .map(|(c, _)| c)
        .collect()
}

/// Writes `<name>.yaml` / `<name>.json` pairs for the PyYAML harness
/// (`tests/differential/pyyaml_harness.py`, spec 004 §10.4) when
/// `WINRICE_PYYAML_OUT` names a folder; CI then runs the harness on it.
#[test]
fn pairs_for_the_pyyaml_harness() {
    let pairs = yaml_pairs();
    assert!(pairs.len() >= 300, "only {} pairs", pairs.len());
    // Each `same` differential is compared (PR 24 review test gap).
    for case in same_differentials() {
        let name = format!("in__differential__{case}");
        assert!(pairs.iter().any(|(n, _, _)| *n == name), "{name} missing");
    }
    let Some(out) = std::env::var_os("WINRICE_PYYAML_OUT") else {
        return;
    };
    let out = PathBuf::from(out);
    std::fs::create_dir_all(&out).unwrap();
    for (name, bytes, json) in pairs {
        std::fs::write(out.join(format!("{name}.yaml")), bytes).unwrap();
        std::fs::write(
            out.join(format!("{name}.json")),
            serde_json::to_vec(&json).unwrap(),
        )
        .unwrap();
    }
}

/// A case folder's files, by name.
type Files = Vec<(&'static str, Vec<u8>)>;

/// Writes the cases of the `CSSProcessor` harness
/// (`tests/differential/css_harness.py`, spec 004 §5.7.1 and guarantee 3
/// of §7.3) when `WINRICE_CSS_OUT` names a folder, one folder per case:
/// - `input__…`: a fixture or generated `styles.css` L5 found no error in,
///   as written, with `yasb_colors.css` beside it, and `processed.txt` /
///   `removed.json`, WinRice's reading of it and its L5-013 removals;
/// - `output__…`: a component's rendered `styles.css`, what YASB loads,
///   with the same `yasb_colors.css`.
#[test]
fn cases_for_the_css_harness() {
    let ctx = Context::current();
    let trees = catalogue();
    let folder = |id: &str| Some(pack::stand_in(id));
    let mut cases: Vec<(String, Files)> = Vec::new();
    let mut removals = 0;
    for (name, tree) in trees {
        let report = pack::validate(&tree, &ctx);
        let manifest = tree.file("winrice.json").map(|e| e.bytes.clone());
        for c in report.components {
            if let Some(p) = &c.css_processed {
                let path = component_path(manifest.as_deref(), &c.id);
                let input = tree
                    .file(&format!("{path}/styles.css"))
                    .expect("styles.css")
                    .bytes
                    .clone();
                removals += p.removed.len();
                let removed = serde_json::to_vec(&p.removed).unwrap();
                let files = vec![
                    ("styles.css", input),
                    ("processed.txt", p.text.clone().into_bytes()),
                    ("removed.json", removed),
                ];
                cases.push((format!("input__{name}__{}", c.id), files));
            }
            if let Some(o) = c.outputs.as_ref().filter(|o| o.styles.is_some()) {
                let shown = pack::render(o, &c.id, &folder)
                    .expect("renders")
                    .styles
                    .unwrap();
                cases.push((
                    format!("output__{name}__{}", c.id),
                    vec![("styles.css", shown.into_bytes())],
                ));
            }
        }
    }
    let inputs = cases
        .iter()
        .filter(|(n, _)| n.starts_with("input__"))
        .count();
    assert!(
        inputs >= 40 && cases.len() - inputs >= 10,
        "{inputs} inputs, {} cases",
        cases.len()
    );
    assert!(removals >= 5, "only {removals} L5-013 removals");
    // Each step of YASB's the harness patches or expects is exercised
    // (PR 25 review finding 3).
    let has = |kind: &str, what: &dyn Fn(&[u8]) -> bool| {
        cases.iter().any(|(n, files)| {
            n.starts_with(kind) && files.iter().any(|(f, b)| *f == "styles.css" && what(b))
        })
    };
    let hex_alpha = |b: &[u8]| {
        b.windows(9)
            .any(|w| w[0] == b'#' && w[1..].iter().all(u8::is_ascii_hexdigit))
    };
    let has_text = |t: &'static str| move |b: &[u8]| b.windows(t.len()).any(|w| w == t.as_bytes());
    for kind in ["input__", "output__"] {
        assert!(has(kind, &hex_alpha), "{kind} #RRGGBBAA");
        assert!(has(kind, &has_text("-qproperty-")), "{kind} -qproperty-");
        assert!(has(kind, &has_text("@import")), "{kind} @import");
        assert!(has(kind, &has_text("url(")), "{kind} url(");
    }
    assert!(
        has("input__", &|b: &[u8]| b.starts_with(b"\xEF\xBB\xBF")),
        "a BOM"
    );
    assert!(has("input__", &has_text("\r\n")), "CRLF");
    let Some(out) = std::env::var_os("WINRICE_CSS_OUT") else {
        return;
    };
    let colors = pack::yasb_colors_css();
    for (name, files) in cases {
        let dir = PathBuf::from(&out).join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("yasb_colors.css"), &colors).unwrap();
        for (file, bytes) in files {
            std::fs::write(dir.join(file), bytes).unwrap();
        }
    }
}

/// A component's folder, from the manifest.
fn component_path(manifest: Option<&[u8]>, id: &str) -> String {
    let bytes = manifest.expect("manifest");
    let m: Value =
        serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes)).unwrap();
    let c = m["components"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap();
    c["path"].as_str().unwrap().to_owned()
}

/// The amnweb/yasb-themes commit the gallery regression set is pinned to
/// (spec 004 §5.7.1 guard 2); CI checks it out there.
const GALLERY_COMMIT: &str = "408a6681e31445546acd497ce91a40f15dd743ad";

fn gallery_record() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/gallery/expected.json")
}

/// Every pack the catalogue checks: the fixtures, the generated packs and,
/// when `WINRICE_GALLERY` names a checkout of the gallery, each gallery
/// theme as a one-component pack (`gallery__<id>`).
fn catalogue() -> Vec<(String, PackTree)> {
    let mut all: Vec<(String, PackTree)> = fixtures()
        .into_iter()
        .map(|d| {
            let name = d
                .strip_prefix(fixtures_root())
                .unwrap()
                .display()
                .to_string();
            (name.replace(['\\', '/'], "__"), read_tree(&d))
        })
        .chain(
            generated::all()
                .into_iter()
                .map(|g| (format!("generated__{}", g.name), g.tree)),
        )
        .collect();
    all.extend(
        gallery()
            .into_iter()
            .map(|(id, t)| (format!("gallery__{id}"), t)),
    );
    all
}

/// The gallery's themes with a `config.yaml` and a `styles.css`, each with
/// those two files as component `bar` of a pack; empty without
/// `WINRICE_GALLERY`, and then at least the 73 themes of the pinned
/// commit (PR 26 review finding 1). The rest of a theme folder (`theme.json`,
/// `readme.md`, `image.png`, `assets/preview-*.jpg`) is the gallery's
/// own listing, which YASB never reads.
fn gallery() -> Vec<(String, PackTree)> {
    let Some(root) = std::env::var_os("WINRICE_GALLERY") else {
        return Vec::new();
    };
    let manifest = br#"{"schema_version":1,"version":"1.0.0","name":{"en":"Gallery"},"license":"MIT","components":[{"id":"bar","slot":"yasb","name":{"en":"Bar"},"tool":{"name":"yasb","version":">=2.0.0, <3.0.0"},"path":"components/bar"}]}"#;
    let mut out = Vec::new();
    for e in std::fs::read_dir(PathBuf::from(root).join("themes")).unwrap() {
        let dir = e.unwrap().path();
        if !dir.join("config.yaml").is_file() || !dir.join("styles.css").is_file() {
            continue;
        }
        let id = dir.file_name().unwrap().to_string_lossy().into_owned();
        let dirs = ["components", "components/bar"].map(|p| Entry {
            path: p.into(),
            kind: EntryKind::Dir,
            bytes: Vec::new(),
        });
        let mut entries = Vec::from(dirs);
        entries.push(Entry {
            path: "winrice.json".into(),
            kind: EntryKind::File,
            bytes: manifest.to_vec(),
        });
        entries.extend(["config.yaml", "styles.css"].map(|name| Entry {
            path: format!("components/bar/{name}"),
            kind: EntryKind::File,
            bytes: std::fs::read(dir.join(name)).unwrap(),
        }));
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        out.push((id, PackTree { entries }));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    assert!(
        out.len() >= 73,
        "WINRICE_GALLERY holds {} themes",
        out.len()
    );
    out
}

/// One gallery report as the regression set records it: the verdicts and
/// every finding with its severity, place and arguments.
fn gallery_summary(r: &Report) -> Value {
    let findings = sorted(r.findings.iter().map(|f| {
        let sev = serde_json::to_value(f.severity).unwrap();
        format!(
            "{} {} {}:{}:{} {} {}",
            f.rule,
            sev.as_str().unwrap(),
            f.file.as_deref().unwrap_or("-"),
            f.line.unwrap_or(0),
            f.column.unwrap_or(0),
            f.path.as_deref().unwrap_or("-"),
            serde_json::to_string(&f.args).unwrap()
        )
    }));
    // Each component's verdict, commands, widgets that lose something and
    // a digest of each output (PR 26 review finding 2).
    let digest = |s: &str| {
        use sha2::Digest as _;
        let d = sha2::Sha256::digest(s.as_bytes());
        d.iter().map(|b| format!("{b:02x}")).collect::<String>()
    };
    let components: BTreeMap<&str, Value> = r
        .components
        .iter()
        .map(|c| {
            let outputs = c.outputs.as_ref().map(|o| {
                serde_json::json!({
                    "with": digest(&o.config_with),
                    "without": digest(&o.config_without),
                    "styles": o.styles.as_deref().map(digest),
                })
            });
            let v = serde_json::json!({
                "verdict": c.verdict,
                "commands": c.commands,
                "commands_digest": c.commands_digest,
                "widgets_losing": c.widgets_losing,
                "outputs": outputs,
            });
            (c.id.as_str(), v)
        })
        .collect();
    serde_json::json!({ "pack": r.pack, "components": components, "findings": findings })
}

/// The gallery regression set (spec 004 §5.7.1 guard 2): every theme of
/// the pinned gallery gets the report recorded in
/// `tests/fixtures/gallery/expected.json`. Runs when `WINRICE_GALLERY`
/// names the checkout; `WINRICE_BLESS=1` rewrites the record instead.
#[test]
fn the_gallery_gets_its_recorded_reports() {
    let themes = gallery();
    if themes.is_empty() {
        return;
    }
    let ctx = Context::current();
    let got: BTreeMap<String, Value> = themes
        .iter()
        .map(|(id, t)| (id.clone(), gallery_summary(&pack::validate(t, &ctx))))
        .collect();
    let file = gallery_record();
    // Only an explicit `1`, and never in CI (PR 26 review finding 3).
    if std::env::var("WINRICE_BLESS").as_deref() == Ok("1") {
        assert!(
            std::env::var_os("CI").is_none(),
            "CI never records the gallery"
        );
        let record = serde_json::json!({ "commit": GALLERY_COMMIT, "themes": got });
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, serde_json::to_string_pretty(&record).unwrap() + "\n").unwrap();
        return;
    }
    let want: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(
        want["commit"], GALLERY_COMMIT,
        "the record is for another commit"
    );
    let empty = serde_json::Map::new();
    let recorded = want["themes"].as_object().unwrap_or(&empty);
    let ids: BTreeSet<&String> = recorded.keys().chain(got.keys()).collect();
    let problems: Vec<String> = ids
        .into_iter()
        .filter(|id| recorded.get(*id) != got.get(*id))
        .map(|id| {
            let show = |v: Option<&Value>| v.map_or("none".to_owned(), Value::to_string);
            format!(
                "{id}:\n  recorded {}\n  now      {}",
                show(recorded.get(id)),
                show(got.get(id))
            )
        })
        .collect();
    assert!(
        problems.is_empty(),
        "{} themes differ (WINRICE_BLESS=1 records the new reports):\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// CI checks the gallery out at the commit the record is for, and the
/// record holds the whole gallery.
#[test]
fn ci_fetches_the_recorded_gallery_commit() {
    let ci = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/ci.yml");
    let ci = std::fs::read_to_string(ci).unwrap();
    assert!(
        ci.contains(&format!("ref: {GALLERY_COMMIT}")),
        "ci.yml pins another commit"
    );
    // The job runs the gallery: the checkout lands where the variable
    // points (PR 26 review finding 1).
    for line in [
        "      WINRICE_GALLERY: ${{ github.workspace }}/yasb-themes\n",
        "          repository: amnweb/yasb-themes\n",
        "          path: yasb-themes\n",
    ] {
        assert!(ci.contains(line), "ci.yml lacks {line:?}");
    }
    let want: Value = serde_json::from_slice(&std::fs::read(gallery_record()).unwrap()).unwrap();
    assert_eq!(want["commit"], GALLERY_COMMIT);
    let themes = want["themes"].as_object().map_or(0, serde_json::Map::len);
    assert!(themes >= 70, "the record holds {themes} themes");
}

/// The fuzz targets' seed corpus (spec 004 §12: all fixtures and the 73
/// gallery files): every file of the catalogue goes to the targets that
/// read its kind, and none may panic, so the corpus is checked on every
/// run. With `WINRICE_FUZZ_SEEDS` (an absolute path), the inputs are also
/// written there as `<target>/<pack>__<file>`, for `cargo fuzz run`.
#[test]
fn seeds_for_the_fuzz_targets() {
    let out = std::env::var_os("WINRICE_FUZZ_SEEDS").map(PathBuf::from);
    if let Some(o) = &out {
        assert!(o.is_absolute(), "WINRICE_FUZZ_SEEDS must be absolute");
    }
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut seed = |target: &'static str, name: &str, bytes: &[u8]| {
        match target {
            "manifest" => pack::fuzz::manifest(bytes),
            "yaml_front_door" => pack::fuzz::yaml_front_door(bytes),
            "callback_parser" => pack::fuzz::callback_parser(bytes),
            "css" => pack::fuzz::css(bytes),
            _ => pack::fuzz::validate_pack(bytes),
        }
        *counts.entry(target).or_default() += 1;
        if let Some(o) = &out {
            let dir = o.join(target);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(name), bytes).unwrap();
        }
    };
    for (pack_name, tree) in catalogue() {
        let mut manifest: &[u8] = &[];
        let mut config: &[u8] = &[];
        let mut styles: &[u8] = &[];
        for e in tree.entries.iter().filter(|e| e.kind == EntryKind::File) {
            let name = format!("{pack_name}__{}", e.path.replace('/', "__"));
            if e.path == "winrice.json" {
                seed("manifest", &name, &e.bytes);
                manifest = &e.bytes;
            } else if e.path.ends_with(".yaml") {
                seed("yaml_front_door", &name, &e.bytes);
                config = &e.bytes;
                // Callback strings: one line each, the value after the key.
                for (i, line) in String::from_utf8_lossy(&e.bytes).lines().enumerate() {
                    if let Some((_, v)) = line.split_once("on_")
                        && let Some((_, v)) = v.split_once(':')
                    {
                        let v = v.trim().trim_matches(['"', '\'']);
                        seed("callback_parser", &format!("{name}__{i}"), v.as_bytes());
                    }
                }
            } else if e.path.ends_with(".css") {
                seed("css", &name, &e.bytes);
                styles = &e.bytes;
            }
        }
        let joined = [manifest, config, styles].join(&0u8);
        seed("validate_pack", &pack_name, &joined);
    }
    // Inputs fuzzing found earlier (spec 004 §10.1), each replayed by its
    // target: `regressions/fuzz-<target>-<short hash>`.
    let regressions = fixtures_root().join("regressions");
    if regressions.is_dir() {
        for e in std::fs::read_dir(&regressions).unwrap() {
            let p = e.unwrap().path();
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            let target = [
                "manifest",
                "yaml_front_door",
                "callback_parser",
                "css",
                "validate_pack",
            ]
            .into_iter()
            .find(|t| name.starts_with(&format!("fuzz-{t}-")))
            .unwrap_or_else(|| panic!("{name}: not fuzz-<target>-<hash>"));
            seed(target, &name, &std::fs::read(&p).unwrap());
        }
    }
    // The widget type strings as a libFuzzer dictionary (spec 004 §5.5),
    // so random input reaches the option checks.
    if let Some(o) = &out {
        let types = widget_types();
        assert!(types.len() >= 55, "{} widget types", types.len());
        let dict: String = types.iter().map(|t| format!("\"{t}\"\n")).collect();
        std::fs::write(o.join("widget-types.dict"), dict).unwrap();
    }
    // Without the gallery the fixtures hold 18 callback strings.
    for (target, floor) in [
        ("manifest", 100),
        ("yaml_front_door", 100),
        ("callback_parser", 15),
        ("css", 100),
        ("validate_pack", 100),
    ] {
        let n = counts.get(target).copied().unwrap_or(0);
        assert!(n >= floor, "{target}: {counts:?}");
    }
}

/// Every `<module>.<file>.<Class>` string in the pinned schema: the widget
/// types.
fn widget_types() -> BTreeSet<String> {
    let schema = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("data/yasb-2.0.9/schema.json"),
    )
    .unwrap();
    schema
        .split('"')
        .skip(1)
        .step_by(2)
        .filter(|s| {
            let parts: Vec<&str> = s.split('.').collect();
            parts.len() == 3
                && parts[..2].iter().all(|p| {
                    !p.is_empty() && p.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
                })
                && parts[2].starts_with(|c: char| c.is_ascii_uppercase())
                && parts[2].bytes().all(|b| b.is_ascii_alphanumeric())
        })
        .map(String::from)
        .collect()
}
