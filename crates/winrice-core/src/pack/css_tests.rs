use super::*;
use crate::pack::tree::{Entry, EntryKind, PackTree};

fn tree() -> PackTree {
    PackTree {
        entries: [
            "components/bar/assets/icon.png",
            "components/bar/assets/Big.PNG",
            "components/bar/assets/sub/a.gif",
            "components/bar/other/x.png",
        ]
        .into_iter()
        .map(|p| Entry {
            path: p.to_owned(),
            kind: EntryKind::File,
            bytes: Vec::new(),
        })
        .collect(),
    }
}

fn with<T>(f: impl FnOnce(&Pack<'_>) -> T) -> T {
    let m = crate::pack::tests::manifest();
    let t = tree();
    let pack = Pack {
        tree: &t,
        manifest: &m,
        me: &m.components[0],
    };
    f(&pack)
}

/// `rule@line:column args` for each hit.
fn hits_of(bytes: &[u8], colors: bool) -> Vec<String> {
    with(|p| {
        check(bytes, colors, p)
            .hits
            .into_iter()
            .map(|h| {
                let args: Vec<String> = h.args.iter().map(|(k, v)| format!("{k}={v}")).collect();
                format!("{}@{}:{} {}", h.rule, h.line, h.column, args.join(" "))
                    .trim_end()
                    .to_owned()
            })
            .collect()
    })
}

fn run(css: &str) -> Vec<String> {
    hits_of(css.as_bytes(), false)
}

fn run_colors(css: &str) -> Vec<String> {
    hits_of(css.as_bytes(), true)
}

fn stripped(s: &str) -> String {
    strip_comments(&Text::source(s)).s
}

// --- YASB's preprocessing ----------------------------------------------

#[test]
fn comments_are_stripped_like_yasb() {
    assert_eq!(stripped("a/*x*/b"), "ab");
    assert_eq!(stripped("a/*x\ny*/b"), "ab");
    assert_eq!(stripped("a/*/b*/c"), "ac");
    assert_eq!(stripped("a/*/b"), "a/*/b");
    assert_eq!(stripped("a/* open"), "a/* open");
    assert_eq!(stripped("a/*1*/b/* open"), "ab/* open");
    assert_eq!(stripped("a//x\nb"), "a\nb");
    assert_eq!(stripped("a// x"), "a");
    assert_eq!(stripped("a//x\r\nb"), "a\nb");
    assert_eq!(stripped("a/* // */b"), "ab");
    // The block regex runs first, over the whole text.
    assert_eq!(stripped("a// /*\n*/b"), "a");
    assert_eq!(stripped("x//*y*/z\nw"), "x/z\nw");
    assert_eq!(stripped("a//1\nb//2\nc"), "a\nb\nc");
    assert_eq!(stripped("a////b\nc"), "a\nc");
    assert_eq!(stripped("/*1*/a/*2*/b"), "ab");
    // Removing a block can join two slashes; the line regex sees them.
    assert_eq!(stripped("a//*x*/b\nc"), "a/b\nc");
    assert_eq!(stripped("a//**//b\nc"), "a\nc");
}

#[test]
fn stripping_keeps_each_byte_s_place() {
    let t = strip_comments(&Text::source("ab/*c*/d//e\nf"));
    assert_eq!(t.s, "abd\nf");
    assert_eq!(t.at, [0, 1, 7, 11, 12]);
    assert!(t.from.iter().all(|&o| o == Origin::Source));
    assert_eq!(t.offset(5), 13);
    assert_eq!(Text::empty(9).offset(0), 9);
}

#[test]
fn whitespace_is_python_s() {
    for c in [
        '\t', '\n', '\u{B}', '\u{C}', '\r', '\u{1C}', '\u{1F}', ' ', '\u{85}', '\u{A0}',
        '\u{1680}', '\u{2000}', '\u{200A}', '\u{2028}', '\u{2029}', '\u{202F}', '\u{205F}',
        '\u{3000}',
    ] {
        assert!(py_space(c), "{:?}", c);
    }
    for c in [
        '\u{8}', '\u{E}', '\u{1B}', '!', '\u{84}', '\u{86}', '\u{9F}', '\u{A1}', '\u{167F}',
        '\u{1681}', '\u{1FFF}', '\u{200B}', '\u{2027}', '\u{202A}', '\u{202E}', '\u{2030}',
        '\u{205E}', '\u{2060}', '\u{2FFF}', '\u{3001}', 'a',
    ] {
        assert!(!py_space(c), "{:?}", c);
    }
    assert_eq!(spaces("  \u{3000}x "), 5);
    assert_eq!(spaces("x "), 0);
}

fn paths(s: &str) -> Vec<(usize, usize, String)> {
    import_matches(s)
        .into_iter()
        .map(|m| (m.start, m.end, m.path))
        .collect()
}

fn one(s: &str) -> Option<String> {
    let mut v = paths(s);
    assert!(v.len() <= 1, "{v:?}");
    v.pop().map(|(_, _, p)| p)
}

#[test]
fn imports_are_found_like_yasb() {
    assert_eq!(paths("@import \"a.css\";"), [(0, 16, "a.css".to_owned())]);
    assert_eq!(one("@IMPORT 'a.css' ;").as_deref(), Some("a.css"));
    assert_eq!(one("@ımport \"a\";").as_deref(), Some("a"));
    assert_eq!(one("@İmport \"a\";").as_deref(), Some("a"));
    assert_eq!(one("@jmport \"a\";"), None);
    assert_eq!(one("@impor \"a\";"), None);
    assert_eq!(one("@import\"a\";"), None);
    assert_eq!(one("@import\u{3000}\"a\";").as_deref(), Some("a"));
    assert_eq!(one("@import"), None);
    assert_eq!(one("@import url(a.css);").as_deref(), Some("a.css"));
    assert_eq!(one("@import URL(\"a.css\");").as_deref(), Some("a.css"));
    assert_eq!(one("@import url('a.css') ;").as_deref(), Some("a.css"));
    assert_eq!(one("@import url(\"a.css);").as_deref(), Some("a.css"));
    assert_eq!(one("@import url(\"\");").as_deref(), Some(""));
    assert_eq!(one("@import url(\"x\");").as_deref(), Some("x"));
    assert_eq!(one("@import url(\"x');").as_deref(), Some("x"));
    assert_eq!(one("@import url();"), None);
    assert_eq!(one("@import url(a"), None);
    assert_eq!(one("@import ur(a);"), None);
    assert_eq!(one("@import url(a.css) x;"), None);
    assert_eq!(one("@import \"a\" \"b\";").as_deref(), Some("a\" \"b"));
    assert_eq!(one("@import \"a\n\";"), None);
    assert_eq!(one("@import \"a\"\n;").as_deref(), Some("a"));
    assert_eq!(one("@import 'a\";"), None);
    assert_eq!(one("@import \"\";"), None);
    assert_eq!(one("@import \"a\""), None);
    assert_eq!(one("@import a;"), None);
    assert_eq!(
        paths("x @import \"a\"; @import \"b\";"),
        [(2, 14, "a".to_owned()), (15, 27, "b".to_owned())]
    );
    assert_eq!(paths("@@import \"a\";"), [(1, 13, "a".to_owned())]);
    // An `@` inside a match doesn't start another.
    assert_eq!(
        paths("@import \"@import 'b';\";"),
        [(0, 23, "@import 'b';".to_owned())]
    );
}

#[test]
fn top_level_at_keywords_only() {
    assert_eq!(
        top_at_keywords("@a{@b} @c").into_iter().collect::<Vec<_>>(),
        [0, 7]
    );
}

#[test]
fn the_colours_stand_in_has_yasb_s_shape() {
    let f = colors_file();
    assert!(f.starts_with(
        "/* This file is automatically generated by YASB */\n\
         /* Please import this file in your styles.css */\n:root {\n"
    ));
    assert!(f.contains(
        "    --yasb-accent: var(--yasb-accent);\n    --yasb-accent-rgb: var(--yasb-accent-rgb);\n"
    ));
    assert!(f.ends_with("    --yasb-foreground-rgb: var(--yasb-foreground-rgb);\n}\n"));
    assert_eq!(f.lines().count(), 22);
    assert!(is_color("--yasb-accent"));
    assert!(is_color("--yasb-foreground-rgb"));
    assert!(is_color("--yasb-accent-dark3"));
    assert!(!is_color("--yasb-accent-rgb-rgb"));
    assert!(!is_color("--yasb-x"));
    assert!(!is_color("--yasb-accent-dark4"));
}

/// The text after the import step, its hits, and whether the stand-in
/// went in.
fn imported(css: &str, colors: bool) -> (Text, Vec<String>) {
    let (t, hits, _) = imported_with(css, colors);
    (t, hits)
}

fn imported_with(css: &str, colors: bool) -> (Text, Vec<String>, bool) {
    let t = strip_comments(&Text::source(css));
    let mut found = Found::default();
    let (out, inlined) = imports(&t, colors, &mut found);
    let hits = positions(css, found.raw)
        .into_iter()
        .map(|h| format!("{}@{}:{} {}", h.rule, h.line, h.column, h.args[0].1))
        .collect();
    (out, hits, inlined)
}

#[test]
fn the_colours_import_is_inlined_once() {
    let (t, hits, inlined) = imported_with(
        "a{}\n@import \"yasb_colors.css\";\n@import url(yasb_colors.css);b{}",
        true,
    );
    assert!(hits.is_empty(), "{hits:?}");
    assert!(inlined);
    let f = colors_file();
    assert_eq!(t.s, format!("a{{}}\n{f}\nb{{}}"));
    let i = t.s.find(":root").unwrap_or(0);
    assert_eq!(t.from[i], Origin::Import);
    assert_eq!(t.at[i], 4);
    assert_eq!(t.from[0], Origin::Source);
}

#[test]
fn other_imports_are_refused_and_dropped() {
    let (t, hits) = imported("@import \"x.css\";a{}", true);
    assert_eq!(hits, ["L5-002@1:1 file"]);
    assert_eq!(t.s, "a{}");
    let (t, hits) = imported("a{ @import \"yasb_colors.css\"; }", true);
    assert_eq!(hits, ["L5-002@1:4 hidden"]);
    assert_eq!(t.s, "a{  }");
    let (_, hits) = imported("a{content:\"@import 'yasb_colors.css';\"}", true);
    assert_eq!(hits, ["L5-002@1:12 hidden"]);
    let (_, hits) = imported("a{ @import \"x.css\"; }", true);
    assert_eq!(hits, ["L5-002@1:4 file"]);
    let (t, hits, inlined) = imported_with("@import \"yasb_colors.css\";a{}", false);
    assert_eq!(hits, ["L5-003@1:1 no_system_colors"]);
    assert!(!inlined);
    assert_eq!(t.s, "a{}");
}

fn defs_of(css: &str) -> Vec<(String, String)> {
    let (_, defs) = roots(&Text::source(css)).expect("roots");
    defs.into_iter().map(|d| (d.name, d.value)).collect()
}

fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter()
        .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
        .collect()
}

#[test]
fn root_blocks_are_read_and_removed_like_yasb() {
    let (t, defs) = roots(&Text::source("x:root { --a: 1; --b : 2 ;}y")).expect("roots");
    assert_eq!(t.s, "xy");
    assert_eq!(t.at, [0, 27]);
    assert_eq!(
        defs,
        [
            Def {
                name: "--a".into(),
                value: "1".into(),
                from: Origin::Source,
                at: 9
            },
            Def {
                name: "--b".into(),
                value: "2".into(),
                from: Origin::Source,
                at: 17
            },
        ]
    );
    assert_eq!(defs_of(":root{--a:;}"), []);
    assert_eq!(defs_of(":root{--a: ;}"), pairs(&[("--a", "")]));
    assert_eq!(defs_of(":root{--a:x}"), []);
    assert_eq!(defs_of(":root{---a: 1;}"), pairs(&[("---a", "1")]));
    assert_eq!(defs_of(":root{--a-b_C9: 1;}"), pairs(&[("--a-b_C9", "1")]));
    assert_eq!(defs_of(":root{--: 1;}"), []);
    assert_eq!(defs_of(":root{--a 1;}"), []);
    assert_eq!(defs_of(":root{--a\u{A0}: 1;}"), pairs(&[("--a", "1")]));
    assert_eq!(
        defs_of(":root{--a:\u{3000}x y\u{3000};}"),
        pairs(&[("--a", "x y")])
    );
    assert_eq!(
        defs_of(":root{ x --a: 1; --b: var(--a);}"),
        pairs(&[("--a", "1"), ("--b", "var(--a)")])
    );
    // A value runs to the first `;`, past what looks like another name.
    assert_eq!(
        defs_of(":root{--a: b --c: d;}"),
        pairs(&[("--a", "b --c: d")])
    );
    assert_eq!(defs_of(":root\n  {--a: 1;}"), pairs(&[("--a", "1")]));
    assert_eq!(
        defs_of(".x:root{--a: 1;} :root{--b: 2;}"),
        pairs(&[("--a", "1"), ("--b", "2")])
    );
    for unchanged in [
        ":root --x {}",
        ":rootx{--a:1;}",
        "a :root {--a: 1;",
        ":root",
    ] {
        let (t, defs) = roots(&Text::source(unchanged)).expect("roots");
        assert_eq!((t.s.as_str(), defs.len()), (unchanged, 0));
    }
}

#[test]
fn a_name_python_might_read_differently_is_refused() {
    let e = roots(&Text::source("a{} :root{--é: 1;}")).expect_err("non-ASCII");
    assert_eq!((e.rule, e.at), ("L5-009", 10));
    assert_eq!(e.args, problem("non_ascii_name"));
    assert!(roots(&Text::source(":root{--aé: 1;}")).is_err());
}

#[test]
fn var_references_are_found_like_yasb() {
    assert_eq!(var_matches("var(--a)"), Ok(vec![(0..8, 4..7)]));
    assert_eq!(var_matches("xvar(--a-b)"), Ok(vec![(1..11, 5..10)]));
    assert_eq!(var_matches("var(--a)var(--b)").map(|v| v.len()), Ok(2));
    for none in [
        "var(--a )",
        "var(--)",
        "var(-a)",
        "var(--a",
        "VAR(--a)",
        "var(--a\u{A0})",
    ] {
        assert_eq!(var_matches(none), Ok(vec![]), "{none}");
    }
    assert_eq!(var_matches("x var(--é)"), Err(2));
    assert_eq!(var_matches("var(--aé)"), Err(0));
}

fn def(name: &str, value: &str) -> Def {
    Def {
        name: name.to_owned(),
        value: value.to_owned(),
        from: Origin::Source,
        at: 7,
    }
}

#[test]
fn variables_resolve_with_yasb_s_passes() {
    let v = resolve(vec![
        def("--a", "1"),
        def("--b", "var(--a) var(--a)"),
        def("--c", "x var(--b) var(--d)"),
    ])
    .expect("resolve");
    assert_eq!(v["--c"], "x 1 1 var(--d)");
    // Reverse order needs more passes; a later definition keeps its place.
    let v = resolve(vec![
        def("--c", "var(--b)"),
        def("--b", "var(--a)"),
        def("--a", "0"),
        def("--b", "var(--a)!"),
    ])
    .expect("resolve");
    assert_eq!((v["--b"].as_str(), v["--c"].as_str()), ("0!", "0!"));
    let v = resolve(vec![def("--a", "var(--a)"), def("--b", "var(--a)")]).expect("resolve");
    assert_eq!(v["--b"], "var(--a)");
}

/// A chain in reverse order resolves twice as deep each pass, so after 10
/// passes `--v1023` is resolved and `--v1024` still names `--v0`.
#[test]
fn the_tenth_pass_is_the_last() {
    let mut defs: Vec<Def> = (1..=1024)
        .rev()
        .map(|i| def(&format!("--v{i}"), &format!("var(--v{})", i - 1)))
        .collect();
    defs.push(def("--v0", "x"));
    let v = resolve(defs).expect("resolve");
    assert_eq!(v["--v1023"], "x");
    assert_eq!(v["--v1024"], "var(--v0)");
}

#[test]
fn growth_stops_at_the_limit() {
    let half = MAX_EXPANDED / 2;
    let v =
        resolve(vec![def("--a", &"x".repeat(half)), def("--b", "var(--a)")]).expect("at the limit");
    assert_eq!(v["--b"].len(), half);
    let e = resolve(vec![
        def("--a", &"x".repeat(half + 1)),
        def("--b", "var(--a)"),
    ])
    .expect_err("past it");
    assert_eq!((e.rule, e.at, e.args), ("L5-012", 7, problem("expansion")));
    let e = resolve(vec![def("--a", "v var(--é)")]).expect_err("non-ASCII");
    assert_eq!((e.rule, e.at), ("L5-009", 7));
}

fn vars(v: &[(&str, &str)]) -> HashMap<String, String> {
    v.iter()
        .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
        .collect()
}

#[test]
fn substitution_marks_what_it_inserts() {
    let t = substitute(
        &Text::source("a var(--x) var(--y) b"),
        &vars(&[("--x", "12")]),
    )
    .expect("sub");
    assert_eq!(t.s, "a 12 var(--y) b");
    assert_eq!(&t.at[..5], [0, 1, 2, 2, 10]);
    assert_eq!(
        &t.from[..5],
        [
            Origin::Source,
            Origin::Source,
            Origin::Var,
            Origin::Var,
            Origin::Source
        ]
    );
    let quarter = "x".repeat(MAX_EXPANDED / 4);
    let four = "var(--q)".repeat(4);
    let ok = substitute(&Text::source(&four), &vars(&[("--q", &quarter)])).expect("at the limit");
    assert_eq!(ok.s.len(), MAX_EXPANDED);
    let e = substitute(
        &Text::source(&"var(--q)".repeat(5)),
        &vars(&[("--q", &quarter)]),
    )
    .expect_err("past it");
    assert_eq!((e.rule, e.at), ("L5-012", 4 * 8));
    let last = "x".repeat(MAX_EXPANDED - 1);
    let e = substitute(&Text::source("var(--l)xx"), &vars(&[("--l", &last)])).expect_err("tail");
    assert_eq!((e.rule, e.at), ("L5-012", 10));
    let e = substitute(&Text::source("a\nvar(--é)"), &vars(&[])).expect_err("non-ASCII");
    assert_eq!((e.rule, e.at), ("L5-009", 2));
}

// --- The file as a whole -----------------------------------------------

#[test]
fn encoding_problems_stop_the_layer() {
    assert_eq!(hits_of(b"a{}\n\xFF{}", false), ["L5-001@2:1 reason=utf8"]);
    assert_eq!(
        hits_of("é{}\nab\0".as_bytes(), false),
        ["L5-001@2:3 reason=nul"]
    );
    assert!(hits_of(b"\xEF\xBB\xBF.a{}", false).is_empty());
    // The BOM isn't counted as a column.
    assert_eq!(
        hits_of(b"\xEF\xBB\xBFa{b:calc(1)}", false),
        ["L5-007@1:5 function=calc"]
    );
}

#[test]
fn positions_follow_the_file_through_the_steps() {
    assert_eq!(
        run("/* one\ntwo */ a{b:calc(1)}"),
        ["L5-007@2:12 function=calc"]
    );
    assert_eq!(
        run(":root{--x: 1;}\nab{c:var(--x) calc(1)}"),
        ["L5-007@2:15 function=calc"]
    );
    let at = |s: &str, off: usize| {
        let h = &positions(s, vec![Raw::new("R", off, Vec::new())])[0];
        (h.line, h.column)
    };
    assert_eq!(at("ab\néx", 5), (2, 2));
    assert_eq!(at("é", 1), (1, 1));
    assert_eq!(at("ab", 9), (1, 3));
    // Many hits are placed in one pass, each in its own order.
    let raw = [4, 0, 2].map(|o| Raw::new("R", o, Vec::new())).into();
    let got: Vec<(u32, u32)> = positions("a\nbc", raw)
        .iter()
        .map(|h| (h.line, h.column))
        .collect();
    assert_eq!(got, [(2, 3), (1, 1), (2, 1)]);
}

#[test]
fn a_gallery_like_sheet_passes() {
    let css = "@import \"yasb_colors.css\";\n\
        :root { --bg: #1e1e2e; --accent: var(--yasb-accent); }\n\
        .yasb-bar { background: qlineargradient(x1:0, y1:0, stop:0 var(--bg), stop:1 rgba(var(--yasb-accent-rgb), 0.5)); }\n\
        .yasb-bar { border-color: var(--accent); -qproperty-railheight: 4; qproperty-Islands: 1; }\n\
        .a { image: url(\"assets/icon.png\"); border-image: url( assets/Big.PNG ); b: url(assets/sub/a.gif); }\n\
        .label:hover { transition: color 200ms CUBIC-BEZIER(0, 0, 1, 1); font-size: 1/2; c: 1/ /2; }\n\
        [x] { a: (1) }";
    assert_eq!(run_colors(css), Vec::<String>::new());
}

#[test]
fn import_rules() {
    assert_eq!(
        run_colors("@import \"x.css\";"),
        ["L5-002@1:1 problem=file path=x.css"]
    );
    assert_eq!(run_colors("@import x;"), ["L5-002@1:1 problem=shape"]);
    assert_eq!(
        run_colors("@im\\70ort \"yasb_colors.css\";"),
        ["L5-002@1:1 problem=shape"]
    );
    assert_eq!(
        run("@import \"yasb_colors.css\";"),
        ["L5-003@1:1 problem=no_system_colors path=yasb_colors.css"]
    );
    assert_eq!(
        run_colors("a{ @import \"yasb_colors.css\"; }"),
        ["L5-002@1:4 problem=hidden path=yasb_colors.css"]
    );
}

#[test]
fn at_rules_and_broken_tokens() {
    assert_eq!(run("@media x { a{} }"), ["L5-004@1:1 at_rule=media"]);
    assert_eq!(run("a{ @x; }"), ["L5-004@1:4 at_rule=x"]);
    assert_eq!(run("a{b:\"x\n}"), ["L5-005@1:5 problem=bad_token"]);
    assert_eq!(run("a{b:url(x y)}"), ["L5-005@1:5 problem=bad_token"]);
    assert_eq!(run("a{} )"), ["L5-005@1:5 problem=unbalanced"]);
    assert_eq!(run("a{ ] }"), ["L5-005@1:4 problem=unbalanced"]);
    assert_eq!(run("a{ (}) }"), ["L5-005@1:5 problem=unbalanced"]);
    assert_eq!(run("} a{}"), ["L5-005@1:1 problem=unbalanced"]);
    assert_eq!(run("a {"), ["L5-005@1:3 problem=unclosed"]);
    assert_eq!(
        run("a{b:rgb(1"),
        ["L5-005@1:5 problem=unclosed", "L5-005@1:2 problem=unclosed"]
    );
    assert_eq!(
        run("a{b:[1}"),
        [
            "L5-005@1:7 problem=unbalanced",
            "L5-005@1:5 problem=unclosed",
            "L5-005@1:2 problem=unclosed"
        ]
    );
    assert_eq!(run("a{} /* open"), ["L5-011@1:5 problem=comment"]);
}

#[test]
fn urls() {
    assert_eq!(run("a{b:url(assets/icon.png)}"), Vec::<String>::new());
    assert_eq!(
        run("a{b:url(other/x.png)}"),
        ["L5-006@1:5 problem=outside url=other/x.png"]
    );
    assert_eq!(
        run("a{b:url(\"assets/none.png\")}"),
        ["L5-006@1:5 problem=missing url=assets/none.png"]
    );
    assert_eq!(run("a{b:url(\"a\" \"b\")}"), ["L5-006@1:5 problem=shape"]);
    assert_eq!(run("a{b:url()}"), ["L5-006@1:5 problem=bad_path url="]);
    assert_eq!(
        run("a{b:u\\72l(file:a.png)}"),
        ["L5-006@1:5 problem=not_relative url=file:a.png"]
    );
}

fn url_says(v: &str) -> Option<&'static str> {
    with(|p| url_problem(v, p))
}

#[test]
fn url_paths() {
    for v in [
        "http:x",
        "C:/x.png",
        "/x.png",
        "\\\\srv\\x.png",
        "\\x.png",
        "data:image/png",
    ] {
        assert_eq!(url_says(v), Some("not_relative"), "{v}");
    }
    for v in [
        "assets/../x.png",
        "assets//x.png",
        "./assets/x.png",
        "assets/./x.png",
        "assets/",
        "assets/x%20.png",
        "assets/$x.png",
        "assets/a#b.png",
        "assets/a~.png",
        "assets/a\\b.png",
        "assets/a*.png",
        "assets/a?.png",
        "assets/a\".png",
        "assets/a<.png",
        "assets/a>.png",
        "assets/a|.png",
        "assets/a\u{1}.png",
        "assets/a\u{85}.png",
    ] {
        assert_eq!(url_says(v), Some("bad_path"), "{v}");
    }
    for v in ["x.png", "other/x.png", "assets", "Assets/icon.png"] {
        assert_eq!(url_says(v), Some("outside"), "{v}");
    }
    for v in ["assets/x.svg", "assets/x", "assets/x.png.txt"] {
        assert_eq!(url_says(v), Some("not_image"), "{v}");
    }
    assert_eq!(url_says("assets/none.jpg"), Some("missing"));
    assert_eq!(url_says("assets/ICON.png"), Some("missing"));
    for v in ["assets/icon.png", "assets/Big.PNG", "assets/sub/a.gif"] {
        assert_eq!(url_says(v), None, "{v}");
    }
    for ext in ["png", "jpg", "jpeg", "webp", "gif", "ico"] {
        assert_eq!(
            url_says(&format!("assets/n.{ext}")),
            Some("missing"),
            "{ext}"
        );
    }
}

#[test]
fn functions_and_properties() {
    assert_eq!(run("a{b:calc(1)}"), ["L5-007@1:5 function=calc"]);
    assert_eq!(
        run("a{b:expression(1)}"),
        ["L5-007@1:5 function=expression"]
    );
    assert_eq!(
        run("a{b:RGB(1,2,3); c: Rgba(1,2,3,4); d: Translatex(1)}"),
        Vec::<String>::new()
    );
    let all = FUNCTIONS
        .iter()
        .filter(|f| !matches!(**f, "var" | "url"))
        .map(|f| format!("{f}(1)"))
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(run(&format!("a{{b:{all}}}")), Vec::<String>::new());
    assert_eq!(
        run(
            "a{qproperty-railheight:1; -QPROPERTY-Islands:1; qproperty-text:1; -qproperty-icon:x; qpropertyx:1}"
        ),
        [
            "L5-008@1:49 property=qproperty-text",
            "L5-008@1:67 property=-qproperty-icon"
        ]
    );
    let all = QPROPERTIES
        .iter()
        .map(|p| format!("qproperty-{p}:1;"))
        .collect::<String>();
    assert_eq!(run(&format!("a{{{all}}}")), Vec::<String>::new());
}

#[test]
fn variables() {
    assert_eq!(run(":root{--a:1;} a{b:var(--a)}"), Vec::<String>::new());
    let with_import = "@import \"yasb_colors.css\";\n";
    assert_eq!(
        run_colors(&format!("{with_import}a{{b:var(--yasb-accent)}}")),
        Vec::<String>::new()
    );
    assert_eq!(
        run_colors(":root{--yasb-accent: red; --yasb-own: 1; --yasb-accent-rgb: 1;}"),
        [
            "L5-009@1:7 problem=defines_yasb name=--yasb-accent",
            "L5-009@1:42 problem=defines_yasb name=--yasb-accent-rgb"
        ]
    );
    // A pack's own `--yasb-*` name is an ordinary variable.
    assert_eq!(
        run(":root{--yasb-bar-bg: red;} a{b:var(--yasb-bar-bg)}"),
        Vec::<String>::new()
    );
    // The stand-in's own definitions are not the pack's.
    assert_eq!(
        run_colors(&format!("{with_import}a{{b:var(--yasb-background)}}")),
        Vec::<String>::new()
    );
    assert_eq!(run("a{b:var(--é)}"), ["L5-009@1:5 problem=non_ascii_name"]);
    assert_eq!(
        run(":root{--a: var(--é);}"),
        ["L5-009@1:7 problem=non_ascii_name"]
    );
}

/// L5-013: a declaration whose value keeps a `var(` is removed, one finding
/// per declaration (spec 004 §5.7.1).
#[test]
fn a_leftover_var_removes_its_declaration() {
    assert_eq!(
        run("a{b:var(--nope)}"),
        ["L5-013@1:5 name=var(--nope) property=b"]
    );
    // Forms YASB's regex doesn't read, and any case.
    assert_eq!(
        run("a{b:var(--x, red); c: VAR(--x); d: var( --x )}"),
        [
            "L5-013@1:5 name=var(--x, red) property=b",
            "L5-013@1:23 name=VAR(--x) property=c",
            "L5-013@1:36 name=var( --x ) property=d"
        ]
    );
    // One finding for the whole declaration, at its first leftover.
    assert_eq!(
        run("a{border: 1px solid var(--x) var(--y)}"),
        ["L5-013@1:21 name=var(--x) property=border"]
    );
    // Inside another function of the value.
    assert_eq!(
        run("a{b: rgba(var(--x), 1)}"),
        ["L5-013@1:11 name=var(--x) property=b"]
    );
    // Each declaration on its own.
    assert_eq!(
        run("a{b:1; c:var(--x); d:2}\ne{f:var(--y)}"),
        [
            "L5-013@1:10 name=var(--x) property=c",
            "L5-013@2:5 name=var(--y) property=f"
        ]
    );
    // A system colour is kept only with `system_colors: true` and the
    // import; the exact form only.
    assert_eq!(
        run_colors("a{b:var(--yasb-accent)}"),
        ["L5-013@1:5 name=var(--yasb-accent) property=b"]
    );
    assert_eq!(
        run("@import \"yasb_colors.css\";\na{b:var(--yasb-accent)}"),
        [
            "L5-003@1:1 problem=no_system_colors path=yasb_colors.css",
            "L5-013@2:5 name=var(--yasb-accent) property=b"
        ]
    );
    let with_import = "@import \"yasb_colors.css\";\n";
    for v in [
        "VAR(--yasb-accent)",
        "var(--yasb-accent )",
        "var(--yasb-nope)",
    ] {
        assert_eq!(
            run_colors(&format!("{with_import}a{{b:{v}}}")),
            [format!("L5-013@2:5 name={v} property=b")]
        );
    }
    // Left over after substitution: named as YASB leaves it.
    assert_eq!(
        run(":root{--v: var(--nope);}\na{b:var(--v)}"),
        ["L5-013@2:5 name=var(--nope) property=b"]
    );
    // A value with no property name still goes.
    assert_eq!(run("a{:var(--x)}"), ["L5-013@1:4 name=var(--x)"]);
}

/// L5-009: a `var(` outside a value can't go with a declaration.
#[test]
fn a_var_outside_a_value_is_refused() {
    assert_eq!(
        run(".a var(--x) {}"),
        ["L5-009@1:4 problem=outside_value name=var(--x)"]
    );
    assert_eq!(
        run("a{var(--x): 1}"),
        ["L5-009@1:3 problem=outside_value name=var(--x)"]
    );
    assert_eq!(
        run("a{b c(var(--x)): 1}"),
        [
            "L5-009@1:7 problem=outside_value name=var(--x)",
            "L5-007@1:5 function=c"
        ]
    );
    // Even a system colour.
    assert_eq!(
        run_colors("@import \"yasb_colors.css\";\n.a:var(--yasb-accent){}"),
        ["L5-009@2:4 problem=outside_value name=var(--yasb-accent)"]
    );
}

/// L5-008: `qproperty-text` only with a glyph.
#[test]
fn qproperty_text_takes_only_a_glyph() {
    for ok in [
        "\"\"",
        "\"\u{E000}\"",
        "\"\u{F8FF}\u{F0000}\u{FFFFD}\u{10FFFD}\"",
        "'\\e000'",
        " \"\u{E001}\" ",
    ] {
        assert_eq!(
            run(&format!("a{{qproperty-text:{ok}}}")),
            Vec::<String>::new(),
            "{ok}"
        );
    }
    for bad in [
        "\"x\"",
        "\"\u{E000}\u{E000}\u{E000}\u{E000}\u{E000}\"",
        "\"\u{F900}\"",
        "\"\u{FFFFE}\"",
        "\"\u{EFFFF}\"",
        "\"\u{10FFFE}\"",
        "\"\u{E000}\" \"\u{E000}\"",
        "1",
        "",
        "\"\u{E000}\" !important",
    ] {
        assert_eq!(
            run(&format!("a{{-QProperty-Text:{bad}}}")),
            ["L5-008@1:3 property=-QProperty-Text"],
            "{bad}"
        );
    }
    // No colon at all.
    assert_eq!(
        run("a{qproperty-text}"),
        ["L5-008@1:3 property=qproperty-text"]
    );
    // Not as a property name.
    assert_eq!(
        run("a{b: qproperty-text}"),
        ["L5-008@1:6 property=qproperty-text"]
    );
    assert_eq!(
        run("a{b:1; qproperty-text: \"\u{E000}\"; c: \"x\"}"),
        Vec::<String>::new()
    );
    // A glyph from a variable is read after substitution.
    assert_eq!(
        run(":root{--i: \"\\f000\";} a{qproperty-text: var(--i)}"),
        Vec::<String>::new()
    );
}

#[test]
fn a_value_spliced_into_a_token_is_l5_010() {
    assert_eq!(
        run(":root { --a: ur; }\n.b { image: var(--a)l(assets/none.png); }"),
        ["L5-010@2:13 check=L5-006 problem=missing url=assets/none.png"]
    );
    assert_eq!(
        run(":root{--f:expression;} a{b:var(--f)(1)}"),
        ["L5-010@1:28 check=L5-007 function=expression"]
    );
    // Only the `(` came out of the variable: still spliced.
    assert_eq!(
        run(":root{--p:(;} a{b:expressionvar(--p)1)}"),
        ["L5-010@1:19 check=L5-007 function=expression"]
    );
    // A variable inside the call's arguments doesn't make the call spliced.
    assert_eq!(
        run(":root{--x:1;} a{b:calc(var(--x))}"),
        ["L5-007@1:19 function=calc"]
    );
    assert_eq!(
        run(":root{--k:@font-face;} var(--k){}"),
        ["L5-010@1:24 check=L5-004 at_rule=font-face"]
    );
    assert_eq!(
        run(":root{--q:qproperty-text;} a{var(--q):1}"),
        ["L5-010@1:30 check=L5-008 property=qproperty-text"]
    );
    assert_eq!(
        run(":root{--c:);} a{b:var(--c)}"),
        ["L5-010@1:19 check=L5-005 problem=unbalanced"]
    );
}

#[test]
fn double_slashes_and_comment_starts() {
    assert_eq!(run("a{b:\"a\\/\\/b\"}"), ["L5-011@1:5 problem=in_value"]);
    assert_eq!(run("a{b:\"a\\/\\*\"}"), ["L5-011@1:5 problem=in_value"]);
    assert_eq!(
        run(":root{--s:/;} a{b:var(--s)var(--s)}"),
        ["L5-011@1:27 problem=slashes"]
    );
    assert_eq!(
        run(":root{--s:/;--t:*;} a{b:var(--s)var(--t)}"),
        [
            "L5-011@1:25 problem=comment",
            "L5-005@1:22 problem=unclosed"
        ]
    );
    assert_eq!(run("a{b:1/2/3; c:1/ /2}"), Vec::<String>::new());
    assert_eq!(
        run("a{b:u\\72l(a\\/\\/b)}"),
        [
            "L5-011@1:5 problem=in_value",
            "L5-006@1:5 problem=bad_path url=a//b"
        ]
    );
}

#[test]
fn nesting_and_token_limits() {
    let nest = |n: usize| format!("{}{}", "(".repeat(n), ")".repeat(n));
    assert_eq!(run(&nest(32)), Vec::<String>::new());
    assert_eq!(run(&nest(33)), ["L5-012@1:33 problem=depth"]);
    // Stopping leaves no other finding behind, even in functions.
    let vars = format!("{}{}", "var(".repeat(40), ")".repeat(40));
    assert_eq!(run(&vars), ["L5-012@1:129 problem=depth"]);
    assert_eq!(run(&"x ".repeat(MAX_TOKENS / 2)), Vec::<String>::new());
    let over = format!("{}x", "x ".repeat(MAX_TOKENS / 2));
    assert_eq!(
        run(&over),
        [format!("L5-012@1:{} problem=tokens", MAX_TOKENS + 1)]
    );
}

// --- PR 16 review findings ---------------------------------------------

/// Review finding 1: growth is stopped while a value is built, not after.
#[test]
fn growth_stops_before_the_value_is_built() {
    let started = std::time::Instant::now();
    let e = resolve(vec![
        def("--b", &"x".repeat(100_000)),
        def("--a", &"var(--b)".repeat(20_000)),
    ])
    .expect_err("past the limit");
    assert_eq!(e.rule, "L5-012");
    // Unbounded, the value would reach 2 GB first.
    assert!(
        started.elapsed().as_secs_f64() < 0.5,
        "{:?}",
        started.elapsed()
    );
}

/// Review finding 2: YASB reads the file with universal newlines, so a lone
/// CR ends a `//` comment.
#[test]
fn a_lone_cr_ends_a_line() {
    assert_eq!(
        run("//x\r@import \"evil.css\";\r.a { b: expression(1); }"),
        [
            "L5-002@2:1 problem=file path=evil.css",
            "L5-007@3:9 function=expression"
        ]
    );
    assert_eq!(run("a{}\r\n.b{c:calc(1)}"), ["L5-007@2:6 function=calc"]);
}

/// Review finding 3: an `@import` YASB would see in the output, made by
/// substitution, a removed `:root` block or an escape, is refused.
#[test]
fn an_import_formed_inside_a_string_is_refused() {
    for css in [
        ":root{--a:'evil.css';} .a{font-family:\"@import var(--a);\";}",
        ".a{font-family:\"@imp:root{}ort 'evil.css';\";}",
        ".a{font-family:\"\\40 import 'evil.css';\";}",
    ] {
        let got = run(css);
        assert!(
            got.iter()
                .any(|h| h.starts_with("L5-011@") && h.contains("problem=import")),
            "{css}: {got:?}"
        );
    }
    let got = run(".a{font-family:\"\\3a root {\";}");
    assert!(got.iter().any(|h| h.contains("problem=root")), "{got:?}");
}

/// Review finding 4: findings are capped, and no input within the limits
/// takes long (spec 004 §4: under 2 s). Past the cap the checks still run
/// to the end of the file (spec 004 §5.7).
#[test]
fn findings_are_capped() {
    let hits = run(&")".repeat(1000));
    assert_eq!(hits.len(), MAX_HITS + 1);
    assert_eq!(hits[MAX_HITS], "L5-012@1:101 problem=cap left_out=900");
    let checked = with(|p| check(")".repeat(1000).as_bytes(), false, p));
    assert!(checked.unlisted_error);
    assert_eq!(checked.hits[MAX_HITS].severity, Severity::Info);
    assert_eq!(checked.hits[0].severity, Severity::Error);
    // Removals fill the list; an error after them still rejects.
    let removes = "a{b:var(--x)}\n".repeat(MAX_HITS + 5);
    let checked = with(|p| check(removes.as_bytes(), false, p));
    assert!(!checked.unlisted_error);
    assert_eq!(checked.hits.len(), MAX_HITS + 1);
    assert_eq!(checked.hits[0].severity, Severity::Remove);
    assert_eq!(
        hits_of(removes.as_bytes(), false)[MAX_HITS],
        "L5-012@101:5 problem=cap left_out=5"
    );
    let then_error = format!("{removes}a{{b:expression(1)}}");
    let checked = with(|p| check(then_error.as_bytes(), false, p));
    assert!(checked.unlisted_error);
    // Exactly at the cap nothing is left out.
    let exact = "a{b:var(--x)}\n".repeat(MAX_HITS);
    assert_eq!(run(&exact).len(), MAX_HITS);
}

/// Sized so a linear scan takes milliseconds and a quadratic one seconds,
/// which fails here instead of timing out a mutant run.
#[test]
fn large_inputs_stay_fast() {
    let n = 64 * 1024;
    for (name, css) in [
        ("parens", ")".repeat(n)),
        ("dashes", format!(":root{{{}}}", "-".repeat(n))),
        (
            "open definitions",
            format!(":root{{{}}}", "--a:".repeat(n / 4)),
        ),
        ("open roots", ":root{".repeat(n / 6)),
        ("open strings", "@import \"".repeat(n / 9)),
        ("open urls", "@import url(".repeat(n / 12)),
        (
            "one paren",
            format!("{}){}", "@import url(".repeat(n / 24), " ".repeat(n / 2)),
        ),
    ] {
        let started = std::time::Instant::now();
        let _ = run(&css);
        let took = started.elapsed().as_secs_f64();
        assert!(took < 1.0, "{name}: {took:.2} s");
    }
}

/// Each scan asks with a growing start; a remembered answer saves the scan.
#[test]
fn a_remembered_answer_is_reused_only_while_it_holds() {
    let calls = std::cell::Cell::new(0);
    let hit = |i: usize| {
        calls.set(calls.get() + 1);
        i % 10 == 9
    };
    let mut next = Next::default();
    assert_eq!(next.find(0, 100, hit), Some(9));
    assert_eq!(calls.get(), 10);
    assert_eq!(next.find(5, 100, hit), Some(9));
    assert_eq!(next.find(9, 100, hit), Some(9));
    assert_eq!(calls.get(), 10);
    assert_eq!(next.find(10, 100, hit), Some(19));
    assert_eq!(calls.get(), 20);
    // Asking further back scans again.
    assert_eq!(next.find(3, 100, hit), Some(9));
    assert_eq!(calls.get(), 27);
    let mut none = Next::default();
    assert_eq!(none.find(2, 50, |_| false), None);
    assert_eq!(none.find(4, 50, |_| panic!("scanned again")), None);
    assert_eq!(none.find(1, 3, |i| i == 2), Some(2));
}

/// Mutants the first run kept alive.
#[test]
fn details_the_first_mutant_run_found() {
    assert_eq!(MAX_EXPANDED, 4_194_304);
    // An import right after another one.
    assert_eq!(
        paths("@import \"a\";@import \"b\";"),
        [(0, 12, "a".to_owned()), (12, 24, "b".to_owned())]
    );
    // A `)` without `;` doesn't stop the next one.
    assert_eq!(
        paths("@import url(a) x; @import url(b);"),
        [(18, 33, "b".to_owned())]
    );
    // A non-ASCII name after other text in the block.
    let e = roots(&Text::source(":root{ x --é: 1;}")).expect_err("non-ASCII");
    assert_eq!(e.at, 9);
    // A block opened by a variable is spliced.
    assert_eq!(
        run(":root{--o:{;} a var(--o)"),
        ["L5-010@1:17 check=L5-005 problem=unclosed"]
    );
}

/// Review finding 5: a string or URL cut off by the end of the file.
#[test]
fn an_unterminated_string_or_url_is_refused() {
    assert_eq!(run("\"abc"), ["L5-005@1:1 problem=unterminated"]);
    assert_eq!(
        run("a{b:\"abc\\\"}"),
        [
            "L5-005@1:5 problem=unterminated",
            "L5-005@1:2 problem=unclosed"
        ]
    );
    assert_eq!(
        run("url(assets/icon.png"),
        ["L5-005@1:1 problem=unterminated"]
    );
    assert_eq!(
        run("url(assets/icon.png\\)"),
        [
            "L5-005@1:1 problem=unterminated",
            "L5-006@1:1 problem=bad_path url=assets/icon.png)"
        ]
    );
    assert_eq!(
        run("a{b:\"a\\\\\"; c:'x'; d:url(assets/icon.png)}"),
        Vec::<String>::new()
    );
}

/// L5-014: YASB drops a `:root` block whole, so its other declarations
/// never reach Qt (spec 004 §7.2, amended 2026-12-26).
#[test]
fn other_declarations_in_root_are_dropped_with_a_note() {
    assert_eq!(
        run(":root { color: red; --a: 1; }"),
        ["L5-014@1:9 declaration=color: red"]
    );
    assert_eq!(run(":root{--a:1; ;\n }"), Vec::<String>::new());
    assert_eq!(
        run(":root{ --a: 1;\n  b }\nx :root {c:1}"),
        ["L5-014@2:3 declaration=b", "L5-014@3:10 declaration=c:1"]
    );
    let checked = with(|p| check(b":root{a:1}", false, p));
    assert_eq!(checked.hits[0].severity, Severity::Info);
    assert!(!checked.unlisted_error);
    // The colours stand-in holds only variables.
    assert_eq!(
        run_colors("@import \"yasb_colors.css\";\n:root{--a:1;}"),
        Vec::<String>::new()
    );
}

/// PR 18 review findings.
#[test]
fn review_of_step_7a() {
    // 1: a block inside a value is part of the value.
    assert_eq!(
        run("a{b: {var(--x)}}"),
        ["L5-013@1:7 name=var(--x) property=b"]
    );
    // 2: a part of a `:root` body YASB reads no variable from is noted.
    assert_eq!(
        run(":root{--a: red}\na{color:var(--a)}"),
        [
            "L5-014@1:7 declaration=--a: red",
            "L5-013@2:9 name=var(--a) property=color"
        ]
    );
    assert_eq!(
        run(":root{--a b; --: 1; --c; --d: 1;}"),
        [
            "L5-014@1:7 declaration=--a b",
            "L5-014@1:14 declaration=--: 1",
            "L5-014@1:21 declaration=--c"
        ]
    );
    // 3: the outer `var(` is the first leftover.
    assert_eq!(
        run("a{b:var(--x, var(--y))}"),
        ["L5-013@1:5 name=var(--x, var(--y)) property=b"]
    );
}

/// L6-004: a CSS transition lasts at most a second (spec 004 §5.8).
#[test]
fn transitions_last_at_most_a_second() {
    assert_eq!(
        run("a{transition: color 1000ms ease, b 1s}"),
        Vec::<String>::new()
    );
    assert_eq!(run("a{transition: color 1001ms}"), ["L6-004@1:21 ms=1001"]);
    assert_eq!(run("a{Transition: color 1.5S}"), ["L6-004@1:21 ms=1500"]);
    // The second time of an item is the delay; each item has its own.
    assert_eq!(
        run("a{transition: color 200ms 5s, b 2s 100ms}"),
        ["L6-004@1:33 ms=2000"]
    );
    // Every time of `transition-duration` is a duration.
    assert_eq!(
        run("a{transition-duration: 100ms, 1000.5ms}"),
        ["L6-004@1:31 ms=1000.5"]
    );
    // Other properties and units are not transitions.
    assert_eq!(
        run("a{animation-duration: 5s; transition: 5px; b: 5s}"),
        Vec::<String>::new()
    );
    // Times out of a variable count.
    assert_eq!(
        run(":root{--t: 3s;} a{transition: all var(--t)}"),
        ["L6-004@1:35 ms=3000"]
    );
}

/// PR 19 review finding 2: times are shown without float noise.
#[test]
fn a_transition_time_is_shown_as_written() {
    assert_eq!(run("a{transition: color 1.1s}"), ["L6-004@1:21 ms=1100"]);
}

fn output(css: &str, colors: bool) -> Option<String> {
    with(|p| check(css.as_bytes(), colors, p).output)
}

/// The output is written from what YASB hands Qt (spec 004 §7.2).
#[test]
fn the_output_is_the_processed_text() {
    assert_eq!(
        output(
            "@import \"yasb_colors.css\";\n:root { --a: #111; --b: var(--yasb-accent); }\n/* c */ a  {\n  color: var(--a) ;  border: var(--b);\n}\nb{x:var(--gone);y:1;z:var(--no)}\n",
            true
        )
        .as_deref(),
        Some(
            "@import \"yasb_colors.css\";\na { color: #111 ; border: var(--yasb-accent); }\nb { y:1; }\n"
        )
    );
    // Without the import a system name is the pack's own, and undefined.
    assert_eq!(
        output("a { color: var(--yasb-accent); }", true).as_deref(),
        Some("a {}\n")
    );
    assert_eq!(output("", false).as_deref(), Some(""));
    assert_eq!(output("a{}", false).as_deref(), Some("a {}\n"));
    assert_eq!(
        output("a{b:\"\\e000\"}", false).as_deref(),
        Some("a { b:\"\u{E000}\" }\n")
    );
    assert_eq!(
        output(
            "a{image:url( assets/icon.png )} b{image:url('assets/sub/a.gif')}",
            false
        )
        .as_deref(),
        Some(
            "a { image:url(\"${COMPONENT}/assets/icon.png\") }\nb { image:url(\"${COMPONENT}/assets/sub/a.gif\") }\n"
        )
    );
    // An error leaves no output.
    assert_eq!(output("a{b:url(other/x.png)}", false), None);
}

/// Text YASB or spec 005 would read again refuses the output (L5-011).
#[test]
fn an_output_that_would_be_read_again_is_refused() {
    for css in [
        "a{font-family:\"url(x)\"}",
        "a{font-family:\"${COMPONENT}\"}",
    ] {
        assert_eq!(
            run(css),
            ["L5-011@1:1 problem=output cause=unsafe_text"],
            "{css}"
        );
        assert_eq!(output(css, false), None, "{css}");
    }
}

/// YASB's `url\(([\"']?)([^)]+?)\1\)` cuts a target with a parenthesis or
/// misreads one with a quote; spaces are refused with them (step 7d).
#[test]
fn a_url_with_a_parenthesis_quote_or_space_is_refused() {
    for target in [
        "assets/a(1).png",
        "assets/a)b.png",
        "assets/it's.png",
        "assets/a b.png",
        "assets/a\u{A0}b.png",
    ] {
        assert_eq!(
            run(&format!("a{{image:url(\"{target}\")}}")),
            [format!("L5-006@1:9 problem=bad_path url={target}")],
            "{target}"
        );
    }
}

/// PR 21 review findings 1 and 2: whitespace after an escaped bracket is
/// a combinator, and `\` before a line break must not become `\ `.
#[test]
fn escapes_keep_their_whitespace() {
    assert_eq!(
        output(".a\\( .b { color: red; }", false).as_deref(),
        Some(".a\\( .b { color: red; }\n")
    );
    assert_eq!(
        output(".a\\{ .b {c:d}", false).as_deref(),
        Some(".a\\{ .b { c:d }\n")
    );
    assert_eq!(
        output(".a { font-family: a\\( b; }", false).as_deref(),
        Some(".a { font-family: a\\( b; }\n")
    );
    // The line break ends the escape; the space after it is a combinator.
    assert_eq!(
        output(".a\\31\n .b {c:d}", false).as_deref(),
        Some(".a\\31\n .b { c:d }\n")
    );
    for css in [".a\\\n.b { color: red; }", "a{b:rgb(1\\\n)}"] {
        assert_eq!(
            run(css),
            ["L5-011@1:1 problem=output cause=line_break_escape"],
            "{css:?}"
        );
    }
}

/// PR 21 review finding 3: the output stays within `styles.css`'s limit.
#[test]
fn an_output_over_the_size_limit_is_refused() {
    let css = |n: usize| {
        format!(
            ":root{{--a:{};}}{}",
            "x".repeat(1000),
            "b:var(--a);".repeat(n)
        )
    };
    let fits = css(900);
    assert!(output(&fits, false).is_some_and(|o| o.len() < crate::pack::files::MAX_STYLES));
    let big = css(1100);
    let hits = run(&big);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert!(hits[0].starts_with("L1-007@1:1"), "{hits:?}");
}

/// PR 21 review test gaps: back-to-back removals, and `URL(` in any case.
#[test]
fn removals_and_url_case() {
    assert_eq!(
        output(".a{x:var(--a);y:var(--b);z:1}", false).as_deref(),
        Some(".a { z:1 }\n")
    );
    assert_eq!(
        run("a{font-family:\"URL(x)\"}"),
        ["L5-011@1:1 problem=output cause=unsafe_text"]
    );
}

/// Mutants the first run of PR 21's fixes kept alive.
#[test]
fn output_layout_edges() {
    // A top-level `;` ends its line; a nested block stays on its line.
    assert_eq!(output("a{};b{}", false).as_deref(), Some("a {}\n;\nb {}\n"));
    assert_eq!(
        output("a{b{c:d} e:f}", false).as_deref(),
        Some("a { b { c:d } e:f }\n")
    );
    assert_eq!(
        output("a{image:url( \"assets/icon.png\" )}", false).as_deref(),
        Some("a { image:url(\"${COMPONENT}/assets/icon.png\") }\n")
    );
    // Only the token comparison sees this one: `\ 2` is an escape.
    assert_eq!(
        run("a{b:rgb(1\\\n 2)}"),
        ["L5-011@1:1 problem=output cause=line_break_escape"]
    );
    // Exactly at `styles.css`'s limit is fine, one byte over is not.
    let max = crate::pack::files::MAX_STYLES;
    let css = |len: usize| {
        format!(
            ":root{{--a:{};}}{}",
            "x".repeat(len),
            "b:var(--a);".repeat(1024)
        )
    };
    assert_eq!(output(&css(1020), false).map(|o| o.len()), Some(max));
    let over = css(1021);
    assert!(output(&over, false).is_none());
    assert!(run(&over)[0].starts_with("L1-007"));
}

#[test]
fn token_streams_keep_only_whitespace_that_says_something() {
    use crate::pack::canon::{Item, css_tokens};
    let t = |s: &str| Item::Token(s.to_owned());
    assert_eq!(
        css_tokens(" a b {  c : d } ; e(f g) "),
        [
            t("Ident(\"a\")"),
            Item::Space,
            t("Ident(\"b\")"),
            Item::Open("CurlyBracketBlock".to_owned(), true),
            t("Ident(\"c\")"),
            Item::Space,
            t("Colon"),
            Item::Space,
            t("Ident(\"d\")"),
            Item::Close,
            Item::Line,
            t(";"),
            Item::Line,
            Item::Open("Function(\"e\")".to_owned(), false),
            t("Ident(\"f\")"),
            Item::Space,
            t("Ident(\"g\")"),
            Item::Close,
        ]
    );
    // After a closed block, before a function: kept.
    let window = [
        Item::Close,
        Item::Space,
        Item::Open("Function(\"f\")".to_owned(), false),
    ];
    assert!(css_tokens("a{x:(1) f(2)}").windows(3).any(|w| w == window));
    // A `;` inside a block doesn't end a line: the space after it stays.
    let window = [t("Semicolon"), Item::Space, t("Ident(\"d\")")];
    assert!(css_tokens("a{b:c; d:e}").windows(3).any(|w| w == window));
    assert_eq!(
        css_tokens("url(a) url( \"a\" )")[0],
        css_tokens("url(\"a\")")[0]
    );
}

/// What the `CSSProcessor` harness compares: the text before the L5-013
/// removals and the removed ranges in it (spec 004 §5.7.1).
#[test]
fn the_processed_text_and_its_removals() {
    let css = "/* c */:root { --a: #111; }\na{color:var(--a);b:var(--z)}\nc{d:var(--y)}\n";
    let got = with(|p| check(css.as_bytes(), false, p).processed);
    let text = "\na{color:#111;b:var(--z)}\nc{d:var(--y)}\n";
    let at = |s: &str| text.find(s).expect("in the text");
    assert_eq!(
        got,
        Some(super::super::report::CssProcessed {
            text: text.to_owned(),
            removed: vec![
                (at("b:var(--z)"), at("b:var(--z)") + 10),
                (at("d:var(--y)"), at("d:var(--y)") + 10),
            ],
        })
    );
    // An error leaves nothing to compare.
    assert_eq!(with(|p| check(b"a{b:url(x y)}", false, p).processed), None);
}
