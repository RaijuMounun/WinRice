//! Tests of the schema checker: the loader's refusals, each keyword at its
//! boundaries on small schemas, and the pinned file's widget entries and
//! deprecated keys.

use super::*;
use crate::pack::yaml;

fn tree(src: &str) -> Node {
    yaml::read(src.as_bytes()).expect("valid YAML")
}

/// The problems (or rule ids for other rules) of checking `src`.
fn problems(schema: &Schema, src: &str) -> Vec<String> {
    let mut root = tree(src);
    schema
        .check(&mut root)
        .into_iter()
        .map(|h| {
            let detail = h
                .args
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(" ");
            format!("{} {} {}", h.rule, h.path, detail)
        })
        .collect()
}

fn small(root: &str) -> Schema {
    Schema::load(root).expect("loads")
}

#[test]
fn the_pinned_file_loads_and_is_the_recorded_one() {
    use sha2::{Digest, Sha256};
    let hex: String = Sha256::digest(PINNED.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        hex,
        "d090e344c67ba3253d418cbdf09a7d12377b3564f9c81f516db5a83cb83357e4"
    );
    let s = pinned().expect("the pinned schema loads");
    let tagged = s.nodes.iter().filter(|n| n.tagged).count();
    assert_eq!(
        tagged, 1,
        "only the widgets map tells branches apart by type"
    );
}

/// YASB validates its defaults, so each one passes its own schema.
#[test]
fn every_default_in_the_pinned_file_passes_its_own_schema() {
    let s = Schema::load(PINNED).expect("loads");
    assert!(s.defaults.len() > 1000, "{}", s.defaults.len());
    for (at, d) in &s.defaults {
        let mut node = from_json(d);
        let mut hits = Vec::new();
        s.walk(*at, &mut node, "default", &mut hits);
        let errors: Vec<_> = hits
            .iter()
            .filter(|h| h.severity == Severity::Error)
            .collect();
        assert!(errors.is_empty(), "{d} -> {errors:?}");
    }
}

fn from_json(j: &J) -> Node {
    let value = match j {
        J::Null => Value::Null,
        J::Bool(b) => Value::Bool(*b),
        J::Number(n) => n
            .as_i64()
            .map_or_else(|| Value::Float(n.as_f64().expect("f64")), Value::Int),
        J::String(s) => Value::Str(s.clone()),
        J::Array(a) => Value::Seq(a.iter().map(from_json).collect()),
        J::Object(o) => Value::Map(o.iter().map(|(k, v)| (k.clone(), from_json(v))).collect()),
    };
    Node {
        value,
        line: 1,
        column: 1,
    }
}

#[test]
fn the_loader_refuses_what_it_does_not_support() {
    for (what, src) in [
        ("unknown keyword", r#"{"type": "string", "pattern": "a"}"#),
        ("type list", r#"{"type": ["string", "null"]}"#),
        (
            "additionalProperties true",
            r#"{"type": "object", "additionalProperties": true}"#,
        ),
        ("non-string const", r#"{"const": 5}"#),
        ("non-string enum", r#"{"enum": ["a", 1]}"#),
        ("remote ref", r#"{"$ref": "other.json#/x"}"#),
        ("missing def", r##"{"$ref": "#/$defs/Nope"}"##),
        (
            "keyword beside ref",
            r##"{"$defs": {"A": {"type": "string"}}, "properties": {"a": {"$ref": "#/$defs/A", "minimum": 1}}}"##,
        ),
        (
            "ref cycle",
            r##"{"$defs": {"A": {"$ref": "#/$defs/B"}, "B": {"$ref": "#/$defs/A"}}}"##,
        ),
        (
            "anyOf cycle",
            r##"{"$defs": {"A": {"anyOf": [{"$ref": "#/$defs/A"}]}}}"##,
        ),
        ("untyped branch", r#"{"anyOf": [{"minimum": 1}]}"#),
        ("empty anyOf", r#"{"anyOf": []}"#),
        (
            "one branch untagged",
            r#"{"anyOf": [{"type": "object", "properties": {"type": {"const": "a"}}}, {"type": "object"}]}"#,
        ),
        (
            "two untagged objects",
            r#"{"anyOf": [{"type": "object"}, {"type": "object"}]}"#,
        ),
        (
            "two branches, one tag",
            r#"{"anyOf": [
            {"type": "object", "properties": {"type": {"const": "a"}}},
            {"type": "object", "properties": {"type": {"const": "a"}}}]}"#,
        ),
        ("negative count", r#"{"type": "array", "minItems": -1}"#),
        ("not a schema", r#"{"properties": {"a": 5}}"#),
        ("root not an object", "[]"),
        ("not JSON", "{"),
        ("defs not an object", r#"{"$defs": []}"#),
        ("required not strings", r#"{"required": [1]}"#),
        ("string minimum", r#"{"minimum": "1"}"#),
    ] {
        assert!(Schema::load(src).is_err(), "{what} should be refused");
    }
}

#[test]
fn names_and_data_are_not_keywords() {
    // A property called `pattern`, `default` or `type` is a name; a default
    // holding a keyword-looking object is data.
    let s = small(
        r#"{"type": "object", "additionalProperties": false, "properties": {
            "pattern": {"type": "string"},
            "default": {"type": "integer", "maximum": 3},
            "type": {"type": "string", "default": {"pattern": 1}}}}"#,
    );
    assert!(problems(&s, "pattern: \"x\"\ntype: \"y\"\n").is_empty());
    assert_eq!(
        problems(&s, "default: 5\n"),
        ["L3-001 default problem=above_maximum limit=3"]
    );
}

#[test]
fn types_fit_as_draft_2020_12_says() {
    let s = small(
        r#"{"type": "object", "properties": {
            "i": {"type": "integer"}, "n": {"type": "number"}, "s": {"type": "string"},
            "b": {"type": "boolean"}, "z": {"type": "null"}, "a": {"type": "array"},
            "o": {"type": "object"}}}"#,
    );
    assert!(
        problems(
            &s,
            "i: 2.0\nn: 2\ns: \"x\"\nb: true\nz: null\na: []\no: {}\n"
        )
        .is_empty()
    );
    assert_eq!(
        problems(&s, "i: 2.5\n"),
        ["L3-001 i problem=wrong_type expected=integer found=number"]
    );
    for (src, found) in [
        ("n: \"2\"\n", "string"),
        ("s: 1\n", "integer"),
        ("b: null\n", "null"),
        ("z: false\n", "boolean"),
        ("a: {}\n", "object"),
        ("o: []\n", "array"),
    ] {
        let p = problems(&s, src);
        assert_eq!(p.len(), 1, "{src}");
        assert!(p[0].ends_with(&format!("found={found}")), "{p:?}");
    }
}

#[test]
fn numeric_bounds_hold_at_their_exact_value() {
    let s = small(
        r#"{"type": "object", "properties": {
            "min": {"type": "number", "minimum": 0.01},
            "max": {"type": "integer", "maximum": 10},
            "ex": {"type": "integer", "exclusiveMinimum": 0}}}"#,
    );
    assert!(problems(&s, "min: 0.01\nmax: 10\nex: 1\n").is_empty());
    assert_eq!(
        problems(&s, "min: 0.009\nmax: 11\nex: 0\n"),
        [
            "L3-001 min problem=below_minimum limit=0.01",
            "L3-001 max problem=above_maximum limit=10",
            "L3-001 ex problem=not_above limit=0",
        ]
    );
}

#[test]
fn item_counts_and_items_are_checked() {
    let s = small(
        r#"{"type": "object", "properties": {"l": {"type": "array", "minItems": 1, "maxItems": 2,
            "items": {"type": "string"}}}}"#,
    );
    assert!(problems(&s, "l: [\"a\"]\n").is_empty());
    assert!(problems(&s, "l: [\"a\", \"b\"]\n").is_empty());
    assert_eq!(
        problems(&s, "l: []\n"),
        ["L3-001 l problem=too_few_items limit=1"]
    );
    assert_eq!(
        problems(&s, "l: [\"a\", \"b\", 3]\n"),
        [
            "L3-001 l problem=too_many_items limit=2",
            "L3-001 l[2] problem=wrong_type expected=string found=integer",
        ]
    );
}

#[test]
fn keys_required_forbidden_and_extra() {
    let s = small(
        r#"{"type": "object", "required": ["need"], "additionalProperties": false,
            "properties": {"need": {"type": "null"}, "m": {"type": "object",
                "additionalProperties": {"type": "integer"}}, "free": {"type": "object"}}}"#,
    );
    // Present but null still counts as present.
    assert!(problems(&s, "need: null\nm: {a: 1}\nfree: {x: \"anything\"}\n").is_empty());
    assert_eq!(
        problems(&s, "m: {a: \"no\"}\nother: 1\n"),
        [
            "L3-001 m.a problem=wrong_type expected=integer found=string",
            "L3-001 other problem=unknown_key key=other",
            "L3-001  problem=missing_key key=need",
        ]
    );
}

#[test]
fn const_and_enum_take_strings() {
    let s = small(
        r#"{"type": "object", "properties": {"c": {"const": "a"}, "e": {"type": "string", "enum": ["x", "y"]}}}"#,
    );
    assert!(problems(&s, "c: \"a\"\ne: \"y\"\n").is_empty());
    assert_eq!(
        problems(&s, "c: \"b\"\ne: \"z\"\n"),
        [
            "L3-001 c problem=not_allowed allowed=a",
            "L3-001 e problem=not_allowed allowed=x, y",
        ]
    );
    assert_eq!(
        problems(&s, "c: 1\n"),
        ["L3-001 c problem=not_allowed allowed=a"]
    );
}

/// The branch whose type fits the node is checked, not the first one
/// (review finding 2 of the spec review).
#[test]
fn any_of_checks_the_branch_of_the_node_kind() {
    let s = small(
        r#"{"type": "object", "properties": {"icons": {"anyOf": [
            {"type": "array", "items": {"type": "string"}},
            {"type": "object", "additionalProperties": {"type": "string"}}]},
            "n": {"anyOf": [{"type": "integer", "maximum": 1}, {"type": "number", "maximum": 5}]}}}"#,
    );
    assert_eq!(
        problems(&s, "icons: {muted: 5}\n"),
        ["L3-001 icons.muted problem=wrong_type expected=string found=integer"]
    );
    assert_eq!(
        problems(&s, "icons: true\n"),
        ["L3-001 icons problem=no_branch expected=array, object found=boolean"]
    );
    // 3 fits the number branch, though the integer branch comes first.
    assert!(problems(&s, "n: 3\n").is_empty());
    assert_eq!(
        problems(&s, "n: 9\n"),
        ["L3-001 n problem=above_maximum limit=1"],
        "neither passes: the first with the fewest hits"
    );
}

const BASE: &str = "bars:\n  main:\n    widgets:\n      left: [\"clock\"]\nwidgets:\n";

fn pinned_problems(widgets: &str) -> Vec<String> {
    problems(pinned().expect("pinned"), &format!("{BASE}{widgets}"))
}

#[test]
fn a_good_config_passes() {
    assert_eq!(
        pinned_problems(
            "  clock:\n    type: \"yasb.clock.ClockWidget\"\n    options:\n      label: \"{%H:%M}\"\n"
        ),
        Vec::<String>::new()
    );
}

#[test]
fn widget_entries_are_read_as_yasb_reads_them() {
    assert_eq!(
        pinned_problems("  clock: null\n"),
        ["L3-001 widgets.clock problem=widget_not_a_mapping found=null"]
    );
    assert_eq!(
        pinned_problems("  clock:\n    options: {}\n"),
        ["L3-001 widgets.clock problem=widget_without_type"]
    );
    assert_eq!(
        pinned_problems("  clock:\n    type: 5\n"),
        ["L3-001 widgets.clock.type problem=widget_type_not_a_string found=integer"]
    );
    assert_eq!(
        pinned_problems("  clock:\n    type: \"yasb.nope.Widget\"\n"),
        ["L3-001 widgets.clock.type problem=unknown_widget_type type=yasb.nope.Widget"]
    );
    assert_eq!(
        pinned_problems("  clock:\n    type: \"yasb.clock.ClockWidget\"\n    note: \"mine\"\n"),
        [
            "L3-006 widgets.clock.note key=note",
            "L3-007 widgets.clock type=yasb.clock.ClockWidget",
        ]
    );
    assert_eq!(
        pinned_problems(
            "  clock:\n    type: \"yasb.clock.ClockWidget\"\n    options:\n      nope: 1\n"
        ),
        ["L3-001 widgets.clock.options.nope problem=unknown_key key=nope"]
    );
}

#[test]
fn the_rewrites_are_in_the_tree() {
    let s = pinned().expect("pinned");
    let mut root = tree(&format!(
        "{BASE}  vol:\n    type: \"yasb.volume.VolumeWidget\"\n    extra: 1\n    options:\n      volume_icons: [\"a\"]\n      label_shadow: {{}}\n"
    ));
    let hits = s.check(&mut root);
    assert!(
        hits.iter().all(|h| h.severity != Severity::Error),
        "{hits:?}"
    );
    let Value::Map(top) = &root.value else {
        panic!()
    };
    let Value::Map(widgets) = &top[1].1.value else {
        panic!()
    };
    let Value::Map(entry) = &widgets[0].1.value else {
        panic!()
    };
    let keys: Vec<&str> = entry.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["type", "options"]);
    let Value::Map(options) = &entry[1].1.value else {
        panic!()
    };
    let keys: Vec<&str> = options.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, ["icons"], "renamed in place, the shadow gone");
}

#[test]
fn deprecated_keys_go_as_yasb_drops_them() {
    // A scoped key in its class, a global key, and `animation` kept where
    // the model defines it (BarConfig), dropped where it doesn't.
    let src = "env_file: \".env\"\nbars:\n  main:\n    animation: {enabled: true}\n    label_shadow: {}\n    widgets:\n      left: [\"w\"]\nwidgets:\n  w:\n    type: \"yasb.wallpapers.WallpapersWidget\"\n    options:\n      image_path: \"C:/w\"\n      animation: {}\n      gallery:\n        blur: true\n        image_width: 100\n";
    assert_eq!(
        problems(pinned().expect("pinned"), src),
        [
            "DP-001 env_file key=env_file",
            "DP-001 bars.main.label_shadow key=label_shadow",
            "DP-001 widgets.w.options.animation key=animation",
            "DP-001 widgets.w.options.gallery.blur key=blur",
        ]
    );
}

#[test]
fn a_rename_keeps_the_new_key_when_both_are_there() {
    let s = pinned().expect("pinned");
    let vol = |opts: &str| {
        problems(
            s,
            &format!("{BASE}  v:\n    type: \"yasb.volume.VolumeWidget\"\n    options:\n{opts}"),
        )
    };
    assert_eq!(
        vol("      volume_icons: [\"a\"]\n"),
        ["DP-002 widgets.v.options.volume_icons key=volume_icons new=icons kept=old"]
    );
    assert_eq!(
        vol("      volume_icons: [\"a\"]\n      icons: [\"b\"]\n"),
        ["DP-002 widgets.v.options.volume_icons key=volume_icons new=icons kept=new"]
    );
    // The renamed value is then checked under its new name.
    assert_eq!(
        vol("      volume_icons: 5\n"),
        [
            "DP-002 widgets.v.options.volume_icons key=volume_icons new=icons kept=old",
            "L3-001 widgets.v.options.icons problem=no_branch expected=array, object found=integer",
        ]
    );
}

#[test]
fn entries_are_not_models_and_the_root_is_yasb_config() {
    let s = pinned().expect("pinned");
    let root = &s.nodes[s.root];
    assert_eq!(root.class.as_deref(), Some("YasbConfig"));
    let clock_entry = s
        .nodes
        .iter()
        .find(|n| {
            n.prop("type")
                .is_some_and(|t| s.nodes[t].konst.as_deref() == Some("yasb.clock.ClockWidget"))
        })
        .expect("ClockEntry");
    assert_eq!(clock_entry.class, None);
}

#[test]
fn hits_carry_the_node_position() {
    let s = pinned().expect("pinned");
    let mut root = tree(&format!(
        "{BASE}  clock:\n    type: \"yasb.clock.ClockWidget\"\n    options:\n      nope: 1\n"
    ));
    let hits = s.check(&mut root);
    assert_eq!((hits[0].line, hits[0].column), (9, 13));
}

/// PR 13 review finding 3: a finding's path is capped, so a long key
/// repeated in many findings can't multiply memory.
#[test]
fn finding_paths_are_capped() {
    let key = "k".repeat(60_000);
    let items = vec!["1"; 200].join(", ");
    let src = format!("widgets: {{}}\nbars:\n  ? {key}\n  : widgets:\n      left: [{items}]\n");
    let mut root = tree(&src);
    let hits = pinned().expect("pinned").check(&mut root);
    assert_eq!(hits.len(), 200);
    assert!(
        hits.iter().all(|h| h.path.len() <= MAX_PATH + 3),
        "{}",
        hits[0].path.len()
    );
    assert!(hits[0].path.starts_with("bars.kkk"));
    assert!(hits[0].path.ends_with('…'));
    let mut refs = tree(&format!(
        "widgets: {{}}\nbars:\n  ? {key}\n  : widgets:\n      left: [\"a\", \"b\"]\n"
    ));
    let more = crate::pack::refs::check(&refs);
    let _ = pinned().expect("pinned").check(&mut refs);
    assert_eq!(more.len(), 2);
    assert!(more.iter().all(|h| h.path.len() <= MAX_PATH + 3));
    assert_eq!(short("abc"), "abc");
    assert_eq!(short(&"é".repeat(200)).len(), MAX_PATH + 3);
    assert_eq!(
        short(&format!("a{}", "é".repeat(200))).len(),
        MAX_PATH - 1 + 3,
        "cut on a char boundary"
    );
    assert_eq!(
        short(&"k".repeat(MAX_PATH)).len(),
        MAX_PATH,
        "at the limit: kept"
    );
}
