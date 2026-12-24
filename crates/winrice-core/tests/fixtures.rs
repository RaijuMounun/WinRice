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

fn check(expected: &Value, report: &Report) -> Vec<String> {
    let mut problems = Vec::new();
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
        let problems = check(&expected, &report);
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
        let problems = check(&g.expected, &report);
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
