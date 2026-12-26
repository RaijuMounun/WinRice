use super::*;
use crate::pack::{schema, yaml};

/// `rule@line:column path args` for each hit, with the severity's first
/// letter.
fn run(src: &str) -> Vec<String> {
    let root = yaml::read(src.as_bytes()).expect("yaml");
    check(&root)
        .into_iter()
        .map(|h| {
            let args: Vec<String> = h.args.iter().map(|(k, v)| format!("{k}={v}")).collect();
            let sev = format!("{:?}", h.severity);
            format!(
                "{}{}@{}:{} {} {}",
                h.rule,
                &sev[..1],
                h.line,
                h.column,
                h.path,
                args.join(" ")
            )
            .trim_end()
            .to_owned()
        })
        .collect()
}

fn bars(n: usize) -> String {
    let mut s = String::from("bars:\n");
    for i in 0..n {
        s.push_str(&format!("  b{i}:\n    enabled: true\n"));
    }
    s
}

#[test]
fn at_most_eight_bars() {
    assert_eq!(run(&bars(MAX_BARS)), Vec::<String>::new());
    assert_eq!(run(&bars(MAX_BARS + 1)), ["L6-001E@2:3 bars count=9"]);
}

fn widgets(n: usize) -> String {
    let mut s = String::from("widgets:\n");
    for i in 0..n {
        s.push_str(&format!("  w{i}:\n    type: \"yasb.clock.ClockWidget\"\n"));
    }
    s
}

#[test]
fn at_most_128_widgets() {
    assert_eq!(run(&widgets(MAX_WIDGETS)), Vec::<String>::new());
    assert_eq!(
        run(&widgets(MAX_WIDGETS + 1)),
        ["L6-002E@2:3 widgets problem=widgets count=129"]
    );
}

/// A chain of `n` groupers, the first outermost, the last holding a clock.
fn chain(n: usize) -> String {
    let mut s = String::from("widgets:\n  c:\n    type: \"yasb.clock.ClockWidget\"\n");
    for i in 0..n {
        let inner = if i + 1 < n {
            format!("g{}", i + 1)
        } else {
            "c".to_owned()
        };
        s.push_str(&format!(
            "  g{i}:\n    type: \"{GROUPER}\"\n    options:\n      widgets: [\"{inner}\", \"c\"]\n"
        ));
    }
    s
}

#[test]
fn groupers_nest_at_most_four_deep() {
    assert_eq!(run(&chain(MAX_GROUPER_DEPTH)), Vec::<String>::new());
    let hits = run(&chain(MAX_GROUPER_DEPTH + 1));
    assert_eq!(
        hits,
        ["L6-002E@5:5 widgets.g0 problem=grouper_depth depth=5"]
    );
    // The deepest grouper is named, whatever the file order.
    let src = "widgets:\n  a:\n    type: \"yasb.grouper.GrouperWidget\"\n    options:\n      widgets: []\n  b:\n    type: \"yasb.grouper.GrouperWidget\"\n    options:\n      widgets: [\"a\"]\n";
    let root = yaml::read(src.as_bytes()).expect("yaml");
    let Value::Map(top) = &root.value else {
        panic!("map")
    };
    assert_eq!(deepest_grouper(map(get(top, "widgets"))), Some(("b", 2)));
    // A tie keeps the first.
    let src = "widgets:\n  a:\n    type: \"yasb.grouper.GrouperWidget\"\n  b:\n    type: \"yasb.grouper.GrouperWidget\"\n";
    let root = yaml::read(src.as_bytes()).expect("yaml");
    let Value::Map(top) = &root.value else {
        panic!("map")
    };
    assert_eq!(deepest_grouper(map(get(top, "widgets"))), Some(("a", 1)));
    // No grouper.
    assert_eq!(deepest_grouper(&[]), None);
}

/// A cycle can't reach here past L3-003, but it must still end.
#[test]
fn a_grouper_cycle_still_ends() {
    let src = "widgets:\n  a:\n    type: \"yasb.grouper.GrouperWidget\"\n    options:\n      widgets: [\"b\"]\n  b:\n    type: \"yasb.grouper.GrouperWidget\"\n    options:\n      widgets: [\"a\", \"missing\"]\n";
    let root = yaml::read(src.as_bytes()).expect("yaml");
    let Value::Map(top) = &root.value else {
        panic!("map")
    };
    assert_eq!(deepest_grouper(map(get(top, "widgets"))), Some(("a", 2)));
}

#[test]
fn a_long_chain_is_cheap() {
    let n = 4_000; // inside L2-011's node limit
    let started = std::time::Instant::now();
    let hits = run(&chain(n));
    assert_eq!(hits.len(), 2, "{hits:?}"); // widget count and depth
    assert!(hits[1].contains(&format!("depth={n}")), "{hits:?}");
    assert!(started.elapsed().as_secs_f64() < 2.0);
}

#[test]
fn bar_animation_is_at_most_a_second() {
    let src = |ms: i64| format!("bars:\n  main:\n    animation:\n      duration: {ms}\n");
    assert_eq!(run(&src(1000)), Vec::<String>::new());
    assert_eq!(
        run(&src(1001)),
        ["L6-003E@4:17 bars.main.animation.duration ms=1001"]
    );
}

fn widget(ty: &str, options: &str) -> String {
    format!("widgets:\n  w:\n    type: \"{ty}\"\n    options:\n{options}")
}

#[test]
fn short_intervals_get_a_warning() {
    let clock = |ms: i64| {
        widget(
            "yasb.clock.ClockWidget",
            &format!("      update_interval: {ms}\n"),
        )
    };
    assert_eq!(
        run(&clock(999)),
        ["L6-005W@5:24 widgets.w.options.update_interval ms=999 limit=1000"]
    );
    assert_eq!(run(&clock(1000)), Vec::<String>::new());
    // 0 starts no timer.
    assert_eq!(run(&clock(0)), Vec::<String>::new());
    assert_eq!(
        run(&clock(1)),
        ["L6-005W@5:24 widgets.w.options.update_interval ms=1 limit=1000"]
    );
    // A seconds widget isn't measured in milliseconds.
    assert_eq!(
        run(&widget(
            "yasb.weather.WeatherWidget",
            "      update_interval: 60\n"
        )),
        Vec::<String>::new()
    );
    let custom = |ms: i64| {
        widget(
            "yasb.custom.CustomWidget",
            &format!("      exec_options:\n        run_interval: {ms}\n"),
        )
    };
    assert_eq!(
        run(&custom(9999)),
        ["L6-005W@6:23 widgets.w.options.exec_options.run_interval ms=9999 limit=10000"]
    );
    assert_eq!(run(&custom(10_000)), Vec::<String>::new());
    assert_eq!(run(&custom(0)), Vec::<String>::new());
    // No value, or not an integer: nothing to say.
    assert_eq!(
        run(&widget("yasb.clock.ClockWidget", "      label: \"x\"\n")),
        Vec::<String>::new()
    );
    assert_eq!(
        run("widgets:\n  w:\n    options: {}\n"),
        Vec::<String>::new()
    );
    let not_a_map = Node {
        value: Value::Int(1),
        line: 1,
        column: 1,
    };
    assert!(check(&not_a_map).is_empty());
}

/// Every widget type the pinned schema gives an `update_interval` is in
/// exactly one unit table, so a YASB update can't add one unnoticed.
#[test]
fn every_update_interval_has_a_unit() {
    let raw: serde_json::Value = serde_json::from_str(schema::PINNED).expect("schema json");
    let defs = &raw["$defs"];
    let mut found = Vec::new();
    for r in raw["properties"]["widgets"]["additionalProperties"]["anyOf"]
        .as_array()
        .expect("anyOf")
    {
        let name = r["$ref"]
            .as_str()
            .expect("ref")
            .rsplit('/')
            .next()
            .expect("name");
        let entry = &defs[name];
        let ty = entry["properties"]["type"]["const"].as_str();
        let options = &entry["properties"]["options"];
        let refs: Vec<&str> = options["$ref"]
            .as_str()
            .into_iter()
            .chain(
                options["anyOf"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|x| x["$ref"].as_str()),
            )
            .collect();
        for o in refs {
            let cfg = &defs[o.rsplit('/').next().expect("name")];
            if !cfg["properties"]["update_interval"].is_null() {
                found.push(ty.expect("type const").to_owned());
            }
        }
    }
    found.sort();
    found.dedup();
    let mut tables: Vec<String> = MILLISECONDS
        .iter()
        .chain(SECONDS.iter())
        .map(|s| (*s).to_owned())
        .collect();
    tables.sort();
    assert_eq!(found, tables);
}

/// PR 19 review findings.
#[test]
fn review_of_step_7b() {
    // 1: YASB builds a widget for every reference, so a grouper used many
    // times counts many times.
    let mut src = String::from(
        "bars:\n  main:\n    widgets:\n      left: [\"g\", \"g\", \"g\"]\nwidgets:\n  c:\n    type: \"yasb.clock.ClockWidget\"\n  g:\n    type: \"yasb.grouper.GrouperWidget\"\n    options:\n      widgets: [",
    );
    src.push_str(&vec!["\"c\""; 42].join(", "));
    src.push_str("]\n");
    // 3 × (1 grouper + 42 clocks) = 129.
    assert_eq!(run(&src), ["L6-002E@2:3 bars problem=instances count=129"]);
    let src = src.replacen("\"g\", \"g\", \"g\"", "\"g\", \"g\"", 1);
    assert_eq!(run(&src), Vec::<String>::new());
    // Huge expansions saturate instead of overflowing.
    let mut src = String::from(
        "bars:\n  main:\n    widgets:\n      left: [\"g0\"]\n      right: [\"c\"]\nwidgets:\n  c:\n    type: \"yasb.clock.ClockWidget\"\n",
    );
    for i in 0..4 {
        let inner = if i < 3 {
            format!("g{}", i + 1)
        } else {
            "c".to_owned()
        };
        let list = vec![format!("\"{inner}\""); 200].join(", ");
        src.push_str(&format!(
            "  g{i}:\n    type: \"yasb.grouper.GrouperWidget\"\n    options:\n      widgets: [{list}]\n"
        ));
    }
    let hits = run(&src);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert!(hits[0].starts_with("L6-002E@2:3 bars problem=instances count="));
    // 3: a command that runs once repeats nothing.
    let once = widget(
        "yasb.custom.CustomWidget",
        "      exec_options:\n        run_once: true\n        run_interval: 5000\n",
    );
    assert_eq!(run(&once), Vec::<String>::new());
    let again = once.replace("run_once: true", "run_once: false");
    assert_eq!(run(&again).len(), 1);
}

/// Each type's unit, one case per type (review note on PR 19).
#[test]
fn each_type_has_its_unit() {
    for ty in MILLISECONDS {
        let src = widget(ty, "      update_interval: 500\n");
        assert_eq!(run(&src).len(), 1, "{ty}");
    }
    for ty in SECONDS {
        let src = widget(ty, "      update_interval: 500\n");
        assert_eq!(run(&src), Vec::<String>::new(), "{ty}");
    }
}

/// The instance count's boundary, and the walk's order and bound.
#[test]
fn built_instances_stop_at_128() {
    let src = |n: usize| {
        format!(
            "bars:\n  main:\n    widgets:\n      left: [{}]\nwidgets:\n  c:\n    type: \"yasb.clock.ClockWidget\"\n",
            vec!["\"c\""; n].join(", ")
        )
    };
    assert_eq!(run(&src(MAX_WIDGETS)), Vec::<String>::new());
    assert_eq!(
        run(&src(MAX_WIDGETS + 1)),
        ["L6-002E@2:3 bars problem=instances count=129"]
    );
    // An unknown name counts one; a non-list is skipped.
    let unknown = src(MAX_WIDGETS).replacen("\"c\"", "\"nope\", \"c\"", 1);
    assert_eq!(run(&unknown).len(), 1);
    // Members come before their grouper; groupers only.
    let g = |m: Vec<usize>| Some(m);
    assert_eq!(
        post_order(&[g(vec![1, 2]), g(vec![2]), None, g(vec![])]),
        [1, 0, 3]
    );
    assert_eq!(post_order(&[None, g(vec![0])]), [1]);
    // A cycle ends, every grouper once.
    assert_eq!(post_order(&[g(vec![1]), g(vec![0])]), [1, 0]);
}
