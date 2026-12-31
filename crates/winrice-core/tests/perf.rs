//! The typical pack of spec 004 §12, built in memory (its 42 MB of images
//! don't belong in git), and the 200 ms budget.
//!
//! The budget is checked by the ignored test, in a release build:
//! `cargo test --release -p winrice-core --test perf -- --ignored --nocapture`

use std::time::{Duration, Instant};
use winrice_core::pack::{self, Context, Entry, EntryKind, PackTree, Verdict};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const WIDGETS: usize = 40;
const EXECS: usize = 5;

fn file(path: &str, bytes: Vec<u8>) -> Entry {
    Entry {
        path: path.to_owned(),
        kind: EntryKind::File,
        bytes,
    }
}

fn dir(path: &str) -> Entry {
    Entry {
        path: path.to_owned(),
        kind: EntryKind::Dir,
        bytes: Vec::new(),
    }
}

fn image(len: usize, seed: u8) -> Vec<u8> {
    let mut v = PNG.to_vec();
    v.extend((0..len - PNG.len()).map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed)));
    v
}

/// 600 lines: one bar with 40 clock instances, 5 of them with an `exec`.
fn config() -> String {
    let names: Vec<String> = (0..WIDGETS).map(|i| format!("\"clock{i}\"")).collect();
    let third = WIDGETS / 3;
    let mut s = String::from(
        "# Typical pack (spec 004 §12).\nwatch_stylesheet: true\nbars:\n  main:\n    enabled: true\n    screens: ['*']\n    class_name: yasb-bar\n    alignment:\n      position: top\n      center: false\n    dimensions:\n      width: \"100%\"\n      height: 32\n    padding: {top: 4, left: 0, bottom: 4, right: 0}\n    widgets:\n",
    );
    s += &format!("      left: [{}]\n", names[..third].join(", "));
    s += &format!("      center: [{}]\n", names[third..2 * third].join(", "));
    s += &format!("      right: [{}]\n", names[2 * third..].join(", "));
    s += "widgets:\n";
    for i in 0..WIDGETS {
        let right = if i < EXECS {
            format!("\"exec cmd /c echo widget {i}\"")
        } else {
            "\"do_nothing\"".to_owned()
        };
        s += &format!(
            "  # Clock {i}.\n  clock{i}:\n    type: \"yasb.clock.ClockWidget\"\n    options:\n      label: \"<span>\\uf017</span> {{%H:%M}}\"\n      label_alt: \"{{%d.%m.%Y}}\"\n      update_interval: 1000\n      callbacks:\n        on_left: \"toggle_label\"\n        on_middle: \"do_nothing\"\n        on_right: {right}\n"
        );
    }
    let lines = s.lines().count();
    assert!(lines <= 600, "{lines}");
    for i in lines..600 {
        s += &format!("# padding {i}\n");
    }
    s
}

/// 2,000 lines of rules, with `:root` variables.
fn styles() -> String {
    let mut s = String::from(
        ":root {\n  --fg: #cdd6f4;\n  --bg: #1e1e2e;\n}\n.yasb-bar {\n  background: var(--bg);\n}\n",
    );
    let mut i = 0;
    while s.lines().count() + 6 <= 2_000 {
        s += &format!(
            ".clock{n} .label {{\n  color: var(--fg);\n  padding: 0 4px;\n  font-size: 13px;\n}}\n\n",
            n = i % WIDGETS
        );
        i += 1;
    }
    while s.lines().count() < 2_000 {
        s += "/* end */\n";
    }
    s
}

fn typical() -> PackTree {
    let manifest = r#"{"schema_version":1,"version":"1.0.0","name":{"en":"Typical"},"license":"MIT","components":[
        {"id":"bar","slot":"yasb","name":{"en":"Bar"},"tool":{"name":"yasb","version":">=2.0.0, <3.0.0"},"path":"components/bar","fonts":["JetBrainsMono Nerd Font Propo"]},
        {"id":"walls","slot":"wallpaper","name":{"en":"Walls"},"path":"components/walls"}]}"#;
    let mut entries = vec![
        file("winrice.json", manifest.as_bytes().to_vec()),
        dir("components"),
        dir("components/bar"),
        dir("components/bar/assets"),
        dir("components/walls"),
        file("components/bar/config.yaml", config().into_bytes()),
        file("components/bar/styles.css", styles().into_bytes()),
    ];
    for i in 0..20u8 {
        entries.push(file(
            &format!("components/bar/assets/a{i}.png"),
            image(100_000, i),
        ));
    }
    for i in 0..5u8 {
        entries.push(file(
            &format!("components/walls/w{i}.png"),
            image(8_000_000, i),
        ));
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    PackTree { entries }
}

/// The typical pack is what it says: valid, its bar needs consent for the
/// five `exec` callbacks, and every file gets into the plan.
#[test]
fn the_typical_pack_is_typical() {
    let tree = typical();
    let text = |p: &str| String::from_utf8(tree.file(p).expect(p).bytes.clone()).expect("utf-8");
    assert_eq!(text("components/bar/config.yaml").lines().count(), 600);
    assert_eq!(text("components/bar/styles.css").lines().count(), 2_000);
    let r = pack::validate(&tree, &Context::current());
    let bar = &r.components[0];
    assert_eq!(bar.verdict, Verdict::Consent, "{:?}", r.findings);
    assert_eq!(bar.commands.len(), EXECS, "{:?}", bar.commands);
    let files = |i: usize| r.components[i].plan.as_ref().expect("plan").files.clone();
    let bytes = |i: usize| files(i).iter().map(|f| f.size).sum::<u64>();
    assert_eq!((files(0).len(), files(1).len()), (20, 5));
    // Literal numbers from spec 004 §12, not the constants above.
    assert_eq!((bytes(0), bytes(1)), (2_000_000, 40_000_000));
    let config = text("components/bar/config.yaml");
    assert_eq!(
        config.matches("type: \"yasb.clock.ClockWidget\"").count(),
        40
    );
    assert_eq!(config.matches("exec cmd").count(), 5);
    assert_eq!(r.components[1].verdict, Verdict::Ok);
}

/// Spec 004 §12: under 200 ms, median of 20 runs, release build.
#[test]
#[ignore = "timing: run in a release build, see the module header"]
fn the_typical_pack_validates_within_200_ms() {
    let tree = typical();
    let ctx = Context::current();
    let mut times: Vec<Duration> = (0..20)
        .map(|_| {
            let start = Instant::now();
            let r = pack::validate(&tree, &ctx);
            let took = start.elapsed();
            assert_eq!(r.components.len(), 2);
            took
        })
        .collect();
    times.sort();
    let median = (times[9] + times[10]) / 2;
    println!(
        "typical pack: median {median:?}, min {:?}, max {:?}",
        times[0], times[19]
    );
    assert!(median < Duration::from_millis(200), "median {median:?}");
}
