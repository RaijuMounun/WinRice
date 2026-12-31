//! L5: a `yasb` component's `styles.css` (spec 004 §5.7).
//!
//! YASB 2.0.9 does not hand `styles.css` to Qt as written. Its
//! `CSSProcessor` (`src/core/utils/css_processor.py`) removes comments with
//! two regexes, inlines `@import`ed files, removes comments again, takes
//! every `:root { … }` block out and substitutes `var(--name)` with up to
//! 10 resolve passes. WinRice repeats those steps exactly, on text, so it
//! sees what Qt would see; only then does it tokenize with `cssparser` and
//! check the tokens. Every byte of the processed text remembers where it
//! came from in the file, so findings point at the file's own lines.
//!
//! The one `@import` a pack may write is YASB's generated
//! `yasb_colors.css` (L5-002, L5-003). WinRice can't read that file (YASB
//! writes it at run time), so it inlines a stand-in with the same shape
//! whose variables stand for themselves (`--yasb-accent:
//! var(--yasb-accent);`): a pack's own variables then resolve to
//! `var(--yasb-…)`, which YASB resolves later.
//!
//! Python details matter where the regexes use them: `\s` is Python's
//! Unicode whitespace (`py_space`), `re.IGNORECASE` lets `i` match `ı` and
//! `İ`, and `\w` is Unicode, so a variable name that runs into a
//! non-ASCII character is refused (L5-009) rather than guessed.

use super::paths::Pack;
use super::report::Severity;
use cssparser::{ParseError, Parser, Token};
use std::collections::{BTreeSet, HashMap};
use std::ops::Range;

/// Tokens in the processed text (spec 004 §3, L5-012).
const MAX_TOKENS: usize = 500_000;
/// Block nesting (spec 004 §3, L5-012).
const MAX_DEPTH: usize = 32;
/// `var()` substitution may grow the text; past this many bytes (all
/// variable values together, or the processed text) it stops (L5-012).
/// Real themes stay far below; a few chained variables could otherwise
/// grow it exponentially.
const MAX_EXPANDED: usize = 4 * 1024 * 1024;
/// YASB's own bound on resolve passes (research §6).
const VAR_PASSES: usize = 10;
/// Findings listed per file (one bad file can otherwise produce a finding
/// per byte); past this they are counted, and the checks still run to the
/// end of the file (spec 004 §5.7).
const MAX_HITS: usize = 100;
const COLORS_FILE: &str = "yasb_colors.css";
/// The colours YASB writes to `yasb_colors.css` (`system_colors.py`); each
/// also gets an `-rgb` twin.
const COLORS: [&str; 9] = [
    "--yasb-accent",
    "--yasb-accent-dark1",
    "--yasb-accent-dark2",
    "--yasb-accent-dark3",
    "--yasb-accent-light1",
    "--yasb-accent-light2",
    "--yasb-accent-light3",
    "--yasb-background",
    "--yasb-foreground",
];
/// L5-007, compared ignoring ASCII case.
const FUNCTIONS: [&str; 22] = [
    "var",
    "rgb",
    "rgba",
    "hsl",
    "hsla",
    "qlineargradient",
    "qradialgradient",
    "qconicalgradient",
    "linear-gradient",
    "radial-gradient",
    "conic-gradient",
    "palette",
    "url",
    "cubic-bezier",
    "steps",
    "blur",
    "scale",
    "saturate",
    "brightness",
    "translate",
    "translatex",
    "translatey",
];
/// L5-008: the adaptive bar's properties and the ones the gallery uses,
/// compared ignoring ASCII case. `text` is allowed only with a glyph value
/// (`glyph_text`).
const QPROPERTIES: [&str; 10] = [
    "railheight",
    "islandradius",
    "grouppadding",
    "islands",
    "edgeradius",
    "borderwidth",
    "bordercolor",
    "fillbrush",
    "alignment",
    "focuspolicy",
];
/// L6-004: the longest CSS transition, in milliseconds (spec 004 §4).
const MAX_TRANSITION_MS: f64 = 1_000.0;
/// L5-008: at most this many characters in a `qproperty-text` value.
const MAX_GLYPHS: usize = 4;
/// L5-006.
const IMAGES: [&str; 6] = ["png", "jpg", "jpeg", "webp", "gif", "ico"];
/// Rules reported as L5-010 when the token came out of a `var()`.
const SPLICEABLE: [&str; 6] = ["L5-002", "L5-004", "L5-005", "L5-006", "L5-007", "L5-008"];

/// One L5 rule hit, positioned in the file (1-based).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Hit {
    pub rule: &'static str,
    pub severity: Severity,
    pub line: u32,
    pub column: u32,
    pub args: Vec<(&'static str, String)>,
}

/// What L5 found in one file.
#[derive(Debug, Default)]
pub(super) struct Checked {
    /// At most `MAX_HITS` findings, plus the cap's own one.
    pub hits: Vec<Hit>,
    /// An `error` past the cap: not listed, but it still rejects.
    pub unlisted_error: bool,
    /// The canonical `styles.css` template (spec 004 §7.2, §7.4), when
    /// no error was found.
    pub output: Option<String>,
    /// What YASB's preprocessing should give for the file, for the
    /// `CSSProcessor` harness (spec 004 §5.7.1, §10.4); with the model.
    pub processed: Option<super::report::CssProcessed>,
}

/// The text YASB hands Qt, without the declarations L5-013 removes: what
/// the canonical output is written from.
#[derive(Debug)]
struct Model {
    text: String,
    /// The text before the removals, and the removed ranges in it.
    processed: super::report::CssProcessed,
    /// The `yasb_colors.css` import is kept.
    imported: bool,
}

/// Checks a component's `styles.css`. `colors` is its config's
/// `system_colors: true`.
pub(super) fn check(bytes: &[u8], colors: bool, pack: &Pack<'_>) -> Checked {
    let (text, mut raw, unlisted_error, model) = read(bytes, colors, pack);
    let processed = model.as_ref().map(|m| m.processed.clone());
    let output = model.map(|m| canonical(&m, colors, pack));
    let output = match output {
        Some(Err(cause)) => {
            let mut args = problem("output");
            args.push(("cause", cause.to_owned()));
            raw.push(Raw::new("L5-011", 0, args));
            None
        }
        // Variables can make the output far larger than the file; it is
        // held to the file's own limit (PR 21 review finding 3).
        Some(Ok(o)) if o.len() > super::files::MAX_STYLES => {
            let args = vec![
                ("bytes", o.len().to_string()),
                ("max", super::files::MAX_STYLES.to_string()),
            ];
            raw.push(Raw::new("L1-007", 0, args));
            None
        }
        o => o.and_then(Result::ok),
    };
    Checked {
        hits: positions(&text, raw),
        unlisted_error,
        output,
        processed,
    }
}

/// The output template, when WinRice's own front door reads the output
/// back with no finding and writes it again to the same bytes (guarantees
/// 1 and 2, spec 004 §7.3). It is checked with the `url()` targets as the
/// pack wrote them; the template differs only in those.
fn canonical(m: &Model, colors: bool, pack: &Pack<'_>) -> Result<String, &'static str> {
    use super::canon::{Urls, css};
    // `url(` or `${` outside a `url()` target: refused by design (L5-011).
    let plain = css(&m.text, m.imported, Urls::Relative).ok_or("unsafe_text")?;
    let (_, raw, unlisted, again) = read(plain.as_bytes(), colors, pack);
    // An error leaves no model; anything else L5 finds (a removal, a
    // note) can't come out of a canonical text.
    let again = again.ok_or_else(|| failed(m))?;
    debug_assert!(
        raw.is_empty() && !unlisted,
        "{:?}",
        raw.iter().map(|r| r.rule).collect::<Vec<_>>()
    );
    let twice = css(&again.text, again.imported, Urls::Relative).ok_or_else(|| failed(m))?;
    let same = super::canon::css_tokens(&m.text) == super::canon::css_tokens(&again.text);
    if twice != plain || !same {
        return Err(failed(m));
    }
    css(&m.text, m.imported, Urls::Template).ok_or("unsafe_text")
}

/// Why an output didn't read back: a `\` delimiter (a backslash before a
/// line break), which the one-line-per-rule form can't keep and is refused
/// by design (PR 21), or anything else, a writer bug (`round_trip`; the
/// fuzz targets count it as a crash, PR 32 review finding 1).
fn failed(m: &Model) -> &'static str {
    let delim = super::canon::css_tokens(&m.text)
        .iter()
        .any(|i| matches!(i, super::canon::Item::Token(t) if t == "Delim('\\\\')"));
    if delim {
        "line_break_escape"
    } else {
        "round_trip"
    }
}

/// The text the hits' offsets count in, the hits, whether an error went
/// unlisted, and the model when no error was found.
fn read(bytes: &[u8], colors: bool, pack: &Pack<'_>) -> (String, Vec<Raw>, bool, Option<Model>) {
    let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let raw = match std::str::from_utf8(body) {
        Ok(s) => s,
        Err(e) => {
            let before = String::from_utf8_lossy(&body[..e.valid_up_to()]).into_owned();
            let at = before.len();
            return (
                before,
                vec![Raw::new("L5-001", at, reason("utf8"))],
                false,
                None,
            );
        }
    };
    // YASB reads the file in text mode, where `\r\n` and a lone `\r` are
    // `\n` (PR 16 review finding 2). Positions count lines the same way.
    let orig = raw.replace("\r\n", "\n").replace('\r', "\n");
    if let Some(i) = orig.find('\0') {
        let raw = vec![Raw::new("L5-001", i, reason("nul"))];
        return (orig, raw, false, None);
    }
    let mut found = Found::default();
    let model = match run(&orig, colors, pack, &mut found) {
        Ok(m) => Some(m),
        Err(stop) => {
            found.push(stop.rule, stop.at, stop.args);
            None
        }
    };
    let unlisted_error = found.unlisted_errors > 0;
    let errors = unlisted_error || found.raw.iter().any(|r| r.severity == Severity::Error);
    (
        orig,
        found.finish(),
        unlisted_error,
        model.filter(|_| !errors),
    )
}

fn reason(r: &str) -> Vec<(&'static str, String)> {
    vec![("reason", r.to_owned())]
}

fn problem(p: &str) -> Vec<(&'static str, String)> {
    vec![("problem", p.to_owned())]
}

type Args = Vec<(&'static str, String)>;

/// A hit at a byte offset of the file; its line and column come last.
#[derive(Debug)]
struct Raw {
    rule: &'static str,
    severity: Severity,
    at: usize,
    args: Args,
}

impl Raw {
    /// Every L5 rule is an `error` but L5-013 and L5-014 (spec 004 §5.7).
    fn new(rule: &'static str, at: usize, args: Args) -> Self {
        let severity = match rule {
            "L5-013" => Severity::Remove,
            "L5-014" => Severity::Info,
            _ => Severity::Error,
        };
        Self {
            rule,
            severity,
            at,
            args,
        }
    }
}

/// A hit that ends the layer for this file.
type Stop = Raw;

/// The hits so far: the first `MAX_HITS` listed, the rest counted.
#[derive(Debug, Default)]
struct Found {
    raw: Vec<Raw>,
    /// Hits past the cap.
    unlisted: usize,
    unlisted_errors: usize,
    /// Where the first hit past the cap is.
    first_unlisted: Option<usize>,
}

impl Found {
    fn push(&mut self, rule: &'static str, at: usize, args: Args) {
        let hit = Raw::new(rule, at, args);
        if self.raw.len() < MAX_HITS {
            self.raw.push(hit);
            return;
        }
        self.unlisted += 1;
        if hit.severity == Severity::Error {
            self.unlisted_errors += 1;
        }
        self.first_unlisted.get_or_insert(at);
    }

    /// The listed hits, and one L5-012 `problem=cap` (`info`) when some
    /// weren't.
    fn finish(mut self) -> Vec<Raw> {
        if let Some(at) = self.first_unlisted {
            self.raw.push(Raw {
                rule: "L5-012",
                severity: Severity::Info,
                at,
                args: vec![
                    ("problem", "cap".to_owned()),
                    ("left_out", self.unlisted.to_string()),
                ],
            });
        }
        self.raw
    }
}

fn run(orig: &str, colors: bool, pack: &Pack<'_>, found: &mut Found) -> Result<Model, Stop> {
    let first = strip_comments(&Text::source(orig));
    let (inlined, imported) = imports(&first, colors, found);
    let text = strip_comments(&inlined);
    not_variables(&text, found);
    let (text, defs) = roots(&text)?;
    for d in &defs {
        // Only the names YASB's file defines are reserved; other
        // `--yasb-*` names are the pack's own (spec 004 §5.7.1).
        if d.from == Origin::Source && is_color(&d.name) {
            found.push(
                "L5-009",
                d.at,
                vec![
                    ("problem", "defines_yasb".to_owned()),
                    ("name", d.name.clone()),
                ],
            );
        }
    }
    let vars = resolve(defs)?;
    let text = substitute(&text, &vars)?;
    // YASB will read WinRice's output again: an import or a `:root` block
    // that only formed now (in a string, through a removed block or a
    // variable) must not be there for it to find (PR 16 review finding 3).
    for m in import_matches(&text.s) {
        found.push("L5-011", text.offset(m.start), problem("import"));
    }
    for (k, _, _) in root_blocks(&text.s) {
        found.push("L5-011", text.offset(k), problem("root"));
    }
    let mut walk = Walk {
        text: &text,
        pack,
        system: colors && imported,
        found,
        tokens: 0,
        stop: false,
        decls: Vec::new(),
        removed: Vec::new(),
    };
    let mut parser = Parser::new(&text.s);
    walk.block(&mut parser, 0, Level::Top);
    let mut removed = walk.removed;
    removed.sort_by_key(|r| r.start);
    let mut model = String::new();
    let mut from = 0;
    let mut cut = Vec::new();
    for r in removed {
        // Declarations don't overlap; one inside another is gone already.
        if r.start >= from {
            model.push_str(&text.s[from..r.start]);
            from = r.end;
            cut.push((r.start, r.end));
        }
    }
    model.push_str(&text.s[from..]);
    Ok(Model {
        text: model,
        processed: super::report::CssProcessed {
            text: text.s.clone(),
            removed: cut,
        },
        imported,
    })
}

/// Lines and columns (1-based, columns in characters) of hits at byte
/// offsets of `s`, found in one pass over it.
fn positions(s: &str, raw: Vec<Raw>) -> Vec<Hit> {
    let mut order: Vec<usize> = (0..raw.len()).collect();
    order.sort_by_key(|&i| raw[i].at);
    let mut place = vec![(1, 1); raw.len()];
    let (mut line, mut column) = (1usize, 1usize);
    let mut chars = s.char_indices().peekable();
    for i in order {
        while let Some(&(p, c)) = chars.peek() {
            if p + c.len_utf8() > raw[i].at {
                break;
            }
            if c == '\n' {
                line += 1;
                column = 1;
            } else {
                column += 1;
            }
            chars.next();
        }
        place[i] = (line, column);
    }
    raw.into_iter()
        .zip(place)
        .map(|(r, (line, column))| Hit {
            rule: r.rule,
            severity: r.severity,
            line: u32::try_from(line).unwrap_or(u32::MAX),
            column: u32::try_from(column).unwrap_or(u32::MAX),
            args: r.args,
        })
        .collect()
}

/// Where a byte of the processed text came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    Source,
    /// The `yasb_colors.css` stand-in.
    Import,
    /// A `var()` substitution.
    Var,
}

/// Text with, for each byte, its offset in the file and its origin.
#[derive(Debug, Clone)]
struct Text {
    s: String,
    at: Vec<usize>,
    from: Vec<Origin>,
    /// The file's length, for offsets at the end of the text.
    end: usize,
}

impl Text {
    fn source(s: &str) -> Self {
        Self {
            s: s.to_owned(),
            at: (0..s.len()).collect(),
            from: vec![Origin::Source; s.len()],
            end: s.len(),
        }
    }

    fn empty(end: usize) -> Self {
        Self {
            s: String::new(),
            at: Vec::new(),
            from: Vec::new(),
            end,
        }
    }

    fn copy(&mut self, t: &Self, r: Range<usize>) {
        self.s.push_str(&t.s[r.clone()]);
        self.at.extend_from_slice(&t.at[r.clone()]);
        self.from.extend_from_slice(&t.from[r]);
    }

    fn insert(&mut self, s: &str, at: usize, from: Origin) {
        self.s.push_str(s);
        self.at.extend(std::iter::repeat_n(at, s.len()));
        self.from.extend(std::iter::repeat_n(from, s.len()));
    }

    fn offset(&self, i: usize) -> usize {
        self.at.get(i).copied().unwrap_or(self.end)
    }
}

fn find(hay: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    hay.get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

/// YASB's `_remove_comments`: `re.sub(r"/\*.*?\*/", "", css,
/// flags=re.DOTALL)`, then `re.sub(r"//.*", "", css)` (`.` stops at `\n`
/// only).
fn strip_comments(t: &Text) -> Text {
    let b = t.s.as_bytes();
    let mut once = Text::empty(t.end);
    let mut from = 0;
    // Scans go over match positions, so no step can stall the loop.
    for (k, _) in t.s.match_indices("/*") {
        if k < from {
            continue;
        }
        let Some(e) = find(b, k + 2, b"*/") else {
            break;
        };
        once.copy(t, from..k);
        from = e + 2;
    }
    once.copy(t, from..b.len());
    let b = once.s.as_bytes();
    let mut out = Text::empty(t.end);
    let mut from = 0;
    for (k, _) in once.s.match_indices("//") {
        if k < from {
            continue;
        }
        out.copy(&once, from..k);
        from = b[k..]
            .iter()
            .position(|&c| c == b'\n')
            .map_or(b.len(), |p| k + p);
    }
    out.copy(&once, from..b.len());
    out
}

/// Python's `str.isspace()`, which `\s` and `str.strip()` follow.
fn py_space(c: char) -> bool {
    matches!(c,
        '\t'..='\r' | '\u{1C}'..=' ' | '\u{85}' | '\u{A0}' | '\u{1680}'
        | '\u{2000}'..='\u{200A}' | '\u{2028}' | '\u{2029}' | '\u{202F}'
        | '\u{205F}' | '\u{3000}')
}

/// Bytes of leading `\s*`.
fn spaces(s: &str) -> usize {
    s.len() - s.trim_start_matches(py_space).len()
}

/// One match of YASB's import regex.
#[derive(Debug, PartialEq, Eq)]
struct Import {
    start: usize,
    end: usize,
    path: String,
}

/// The first index in `from..end` where `hit` holds. It keeps its last
/// answer, and callers ask with a growing `from`, so repeated scans of a
/// long run stay linear (PR 16 review finding 4).
#[derive(Debug, Default)]
struct Next {
    last: Option<(usize, Option<usize>)>,
}

impl Next {
    fn find(&mut self, from: usize, end: usize, hit: impl Fn(usize) -> bool) -> Option<usize> {
        if let Some((f, found)) = self.last
            && from >= f
            && found.is_none_or(|x| x >= from)
        {
            return found;
        }
        let found = (from..end).find(|&i| hit(i));
        self.last = Some((from, found));
        found
    }
}

/// YASB's import regex, `@import\s+(?:url\((["\']?)([^)]+?)\1\)|
/// (["\'])(.+?)\3)\s*;` with `re.IGNORECASE`, matched left to right
/// without overlap like `re.sub`.
fn import_matches(s: &str) -> Vec<Import> {
    let mut scan = Scan {
        s,
        paren: Next::default(),
        solid: Next::default(),
        newline: Next::default(),
        quotes: [Next::default(), Next::default()],
    };
    let mut out: Vec<Import> = Vec::new();
    for (k, _) in s.match_indices('@') {
        if out.last().is_some_and(|m| k < m.end) {
            continue;
        }
        if let Some(m) = scan.import_at(k) {
            out.push(m);
        }
    }
    out
}

/// What the import scan remembers between `@`s.
struct Scan<'a> {
    s: &'a str,
    paren: Next,
    /// The first character after a `)` that isn't `\s`.
    solid: Next,
    newline: Next,
    /// Quotes (`"`, `'`) followed by `\s*;`.
    quotes: [Next; 2],
}

/// The end of `\s*;` at `p`.
fn semicolon_end(s: &str, p: usize) -> Option<usize> {
    let semi = p + spaces(&s[p..]);
    s[semi..].starts_with(';').then_some(semi + 1)
}

impl Scan<'_> {
    fn import_at(&mut self, k: usize) -> Option<Import> {
        let s = self.s;
        let mut rest = &s[k + 1..];
        for want in "import".chars() {
            let c = rest.chars().next()?;
            let same = c.to_ascii_lowercase() == want || (want == 'i' && matches!(c, 'ı' | 'İ'));
            if !same {
                return None;
            }
            rest = &rest[c.len_utf8()..];
        }
        let gap = spaces(rest);
        if gap == 0 {
            return None;
        }
        let p = s.len() - rest.len() + gap;
        let (path, close) = match self.url_form(p) {
            Some(found) => found,
            None => self.string_form(p)?,
        };
        Some(Import {
            start: k,
            end: close,
            path: path.trim_matches(['\'', '"']).to_owned(),
        })
    }

    /// `url\((["\']?)([^)]+?)\1\)\s*;` at `p`; the path and the end of the
    /// match.
    fn url_form(&mut self, p: usize) -> Option<(&str, usize)> {
        let s = self.s;
        let head = s.get(p..p + 4)?;
        if !head.eq_ignore_ascii_case("url(") {
            return None;
        }
        let c0 = p + 4;
        let b = s.as_bytes();
        let k = self.paren.find(c0, b.len(), |i| b[i] == b')')?;
        // YASB's `(["\']?)…\1` reads `"x"` as `x` or as `"x"`; the
        // quotes are trimmed off either way, so one reading is enough.
        if k == c0 {
            return None;
        }
        let after = &s[k..];
        let rest = after.strip_prefix(')')?;
        let at = s.len() - rest.len();
        let semi = self.solid.find(at, b.len(), |i| {
            s.is_char_boundary(i) && !s[i..].starts_with(py_space)
        })?;
        s[semi..].starts_with(';').then(|| (&s[c0..k], semi + 1))
    }

    /// `(["\'])(.+?)\3\s*;` at `p`: the first matching quote followed by
    /// `\s*;`, before the line ends.
    fn string_form(&mut self, p: usize) -> Option<(&str, usize)> {
        let s = self.s;
        let b = s.as_bytes();
        let q = *b.get(p)?;
        let which = match q {
            b'"' => 0,
            b'\'' => 1,
            _ => return None,
        };
        let c0 = p + 1;
        let line_end = self
            .newline
            .find(c0, b.len(), |i| b[i] == b'\n')
            .unwrap_or(b.len());
        let j = self.quotes[which].find(c0 + 1, b.len(), |j| {
            b[j] == q && semicolon_end(s, j + 1).is_some()
        })?;
        if j >= line_end {
            return None;
        }
        Some((&s[c0..j], semicolon_end(s, j + 1)?))
    }
}

/// Starts of the at-keywords outside any block.
fn top_at_keywords(s: &str) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    let mut p = Parser::new(s);
    loop {
        let start = p.position().byte_index();
        match p.next_including_whitespace_and_comments() {
            Ok(Token::AtKeyword(_)) => {
                out.insert(start);
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    out
}

/// The stand-in for YASB's generated file: the same header, block and
/// lines, each variable standing for itself.
pub(super) fn colors_file() -> String {
    let mut s = String::from(
        "/* This file is automatically generated by YASB */\n\
         /* Please import this file in your styles.css */\n:root {\n",
    );
    for name in COLORS {
        s.push_str(&format!("    {name}: var({name});\n"));
        s.push_str(&format!("    {name}-rgb: var({name}-rgb);\n"));
    }
    s.push_str("}\n");
    s
}

fn is_color(name: &str) -> bool {
    COLORS
        .iter()
        .any(|c| name == *c || name.strip_suffix("-rgb") == Some(c))
}

/// YASB's import step: every match becomes the colours stand-in (the first
/// allowed one) or nothing (YASB inlines nothing for a missing file and
/// skips a second import of the same file). L5-002 and L5-003 here. Also
/// says whether the stand-in went in.
fn imports(t: &Text, colors: bool, found: &mut Found) -> (Text, bool) {
    let tops = top_at_keywords(&t.s);
    let mut out = Text::empty(t.end);
    let mut from = 0;
    let mut inlined = false;
    for m in import_matches(&t.s) {
        out.copy(t, from..m.start);
        from = m.end;
        let at = t.offset(m.start);
        let refused = if m.path != COLORS_FILE {
            Some(("L5-002", "file"))
        } else if !tops.contains(&m.start) {
            Some(("L5-002", "hidden"))
        } else if !colors {
            Some(("L5-003", "no_system_colors"))
        } else {
            None
        };
        match refused {
            Some((rule, p)) => found.push(
                rule,
                at,
                vec![("problem", p.to_owned()), ("path", clip(&m.path))],
            ),
            None if !inlined => {
                out.insert(&colors_file(), at, Origin::Import);
                inlined = true;
            }
            None => {}
        }
    }
    out.copy(t, from..t.s.len());
    (out, inlined)
}

/// A `:root` variable as YASB reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Def {
    name: String,
    value: String,
    from: Origin,
    /// Byte offset in the file.
    at: usize,
}

/// `re.sub(r":root\s*{([^}]*)}", …, flags=re.DOTALL)`: removes each block
/// and reads `--([\w-]+)\s*:\s*([^;]+);` in it.
fn roots(t: &Text) -> Result<(Text, Vec<Def>), Stop> {
    let s = t.s.as_str();
    let mut out = Text::empty(t.end);
    let mut defs = Vec::new();
    let mut from = 0;
    for (k, body, close) in root_blocks(s) {
        definitions(t, body..close, &mut defs)?;
        out.copy(t, from..k);
        from = close + 1;
    }
    out.copy(t, from..s.len());
    Ok((out, defs))
}

/// L5-014: YASB removes each `:root` block whole, so a declaration in it
/// that isn't a variable never reaches Qt; WinRice drops it the same way
/// and says so (spec 004 §7.2). The body is split at `;` as YASB's
/// `[^;]+` splits it; a part is a variable when YASB's definition regex
/// reads one at its start (PR 18 review finding 2).
fn not_variables(t: &Text, found: &mut Found) {
    for (_, body, close) in root_blocks(&t.s) {
        let mut p = body;
        for part in t.s[body..close].split(';') {
            let lead = spaces(part);
            let decl = part.trim_matches(py_space);
            let ended = p + part.len() < close;
            // The colours stand-in holds only variables, so every part
            // found here is the pack's own.
            if !decl.is_empty() && !is_definition(&part[lead..], ended) {
                found.push(
                    "L5-014",
                    t.offset(p + lead),
                    vec![("declaration", clip(decl))],
                );
            }
            p += part.len() + 1;
        }
    }
}

/// Whether YASB's definition regex reads a variable at the start of a part
/// of a `:root` body (`ended`: a `;` follows it). A name that can't be
/// judged counts as one: `roots` refuses it.
fn is_definition(part: &str, ended: bool) -> bool {
    if !part.starts_with("--") {
        return false;
    }
    let c = if ended {
        format!("{part};")
    } else {
        part.to_owned()
    };
    !matches!(definition(&c, 0, &mut Next::default()), Ok(Err(_)))
}

/// YASB's `:root\s*{([^}]*)}` matches, left to right without overlap: where
/// each starts, where its body starts and its `}`.
fn root_blocks(s: &str) -> Vec<(usize, usize, usize)> {
    let b = s.as_bytes();
    let mut brace = Next::default();
    let mut out: Vec<(usize, usize, usize)> = Vec::new();
    for (k, _) in s.match_indices(":root") {
        if out.last().is_some_and(|m| k <= m.2) {
            continue;
        }
        let Some(body) = root_body(s, k) else {
            continue;
        };
        if let Some(close) = brace.find(body, b.len(), |i| b[i] == b'}') {
            out.push((k, body, close));
        }
    }
    out
}

/// Where the body of `:root\s*{` at `k` starts.
fn root_body(s: &str, k: usize) -> Option<usize> {
    let rest = s[k..]
        .strip_prefix(":root")?
        .trim_start_matches(py_space)
        .strip_prefix('{')?;
    Some(s.len() - rest.len())
}

/// ASCII `[\w-]`; a non-ASCII character is `None` (Python's `\w` might take
/// it, so the name can't be read for sure).
fn name_char(c: char) -> Option<bool> {
    c.is_ascii()
        .then(|| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// `[\w-]+` at the start of `s`: its length in bytes, or a Stop at a
/// character that can't be judged.
fn name_len(s: &str) -> Result<usize, ()> {
    for (i, c) in s.char_indices() {
        match name_char(c) {
            Some(true) => {}
            Some(false) => return Ok(i),
            None if py_space(c) => return Ok(i),
            None => return Err(()),
        }
    }
    Ok(s.len())
}

fn non_ascii(at: usize) -> Stop {
    Stop::new("L5-009", at, problem("non_ascii_name"))
}

/// `re.finditer(r"--([\w-]+)\s*:\s*([^;]+);", content)`.
fn definitions(t: &Text, r: Range<usize>, defs: &mut Vec<Def>) -> Result<(), Stop> {
    let c = &t.s[r.clone()];
    let mut semis = Next::default();
    let mut next = 0;
    for (i, _) in c.match_indices("--") {
        if i < next {
            continue;
        }
        let read = definition(c, i, &mut semis).map_err(|()| non_ascii(t.offset(r.start + i)))?;
        match read {
            Ok((name, value, end)) => {
                defs.push(Def {
                    name: name.to_owned(),
                    value,
                    from: t.from[r.start + i],
                    at: t.offset(r.start + i),
                });
                next = end;
            }
            // A `--` inside the same name fails the same way.
            Err(name_end) => next = name_end,
        }
    }
    Ok(())
}

/// The definition at `i` (name, value, its `;`), or where its name ends
/// when there is none.
type Read<'c> = Result<(&'c str, String, usize), usize>;

fn definition<'c>(c: &'c str, i: usize, semis: &mut Next) -> Result<Read<'c>, ()> {
    let n = name_len(&c[i + 2..])?;
    let name_end = i + 2 + n;
    if n == 0 {
        return Ok(Err(name_end));
    }
    let colon = name_end + spaces(&c[name_end..]);
    if !c[colon..].starts_with(':') {
        return Ok(Err(name_end));
    }
    // `\s*([^;]+);`: `[^;]+` needs a character (`\s*` gives one back),
    // and the value is what lies between, stripped.
    let v0 = colon + 1;
    let b = c.as_bytes();
    let Some(semi) = semis.find(v0, b.len(), |p| b[p] == b';') else {
        return Ok(Err(name_end));
    };
    if semi == v0 {
        return Ok(Err(name_end));
    }
    let value = c[v0..semi].trim_matches(py_space).to_owned();
    Ok(Ok((&c[i..name_end], value, semi)))
}

/// A `var\((--[\w-]+)\)` match: its range and the name's range.
type VarMatch = (Range<usize>, Range<usize>);

/// YASB's `var\((--[\w-]+)\)` matches, or the start of one whose name
/// runs into a non-ASCII character.
fn var_matches(s: &str) -> Result<Vec<VarMatch>, usize> {
    let mut out: Vec<VarMatch> = Vec::new();
    for (k, _) in s.match_indices("var(--") {
        if out.last().is_some_and(|(whole, _)| k < whole.end) {
            continue;
        }
        let n0 = k + 4;
        let n = name_len(&s[n0 + 2..]).map_err(|()| k)?;
        let n1 = n0 + 2 + n;
        if n > 0 && s[n1..].starts_with(')') {
            out.push((k..n1 + 1, n0..n1));
        }
    }
    Ok(out)
}

/// YASB's resolve loop over the `:root` variables, in definition order (a
/// later definition of a name keeps the first one's place, as a Python
/// dict does).
fn resolve(defs: Vec<Def>) -> Result<HashMap<String, String>, Stop> {
    let mut names: Vec<String> = Vec::new();
    let mut at: Vec<usize> = Vec::new();
    let mut vars: HashMap<String, String> = HashMap::new();
    for d in defs {
        if !vars.contains_key(&d.name) {
            names.push(d.name.clone());
            at.push(d.at);
        }
        vars.insert(d.name, d.value);
    }
    let mut total: usize = vars.values().map(String::len).sum();
    for _ in 0..VAR_PASSES {
        let mut changed = false;
        // YASB also counts a pass as changed when a lookup returns the same
        // text (`--a: var(--a)`); such a pass changes nothing, so stopping
        // after it gives the same values.
        for (idx, name) in names.iter().enumerate() {
            let value = &vars[name];
            let found = var_matches(value).map_err(|_| non_ascii(at[idx]))?;
            // Checked while the value grows, so it never gets far past the
            // limit (PR 16 review finding 1).
            let others = total - value.len();
            let mut new = String::new();
            let mut from = 0;
            for (whole, n) in found {
                if let Some(v) = vars.get(&value[n]) {
                    new.push_str(&value[from..whole.start]);
                    new.push_str(v);
                    from = whole.end;
                    if others + new.len() > MAX_EXPANDED {
                        return Err(expansion(at[idx]));
                    }
                }
            }
            new.push_str(&value[from..]);
            if others + new.len() > MAX_EXPANDED {
                return Err(expansion(at[idx]));
            }
            if new != *value {
                total = others + new.len();
                vars.insert(name.clone(), new);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    Ok(vars)
}

fn expansion(at: usize) -> Stop {
    Stop::new("L5-012", at, problem("expansion"))
}

/// YASB's final `re.sub(r"var\((--[\w-]+)\)", …, css)`.
fn substitute(t: &Text, vars: &HashMap<String, String>) -> Result<Text, Stop> {
    let found = var_matches(&t.s).map_err(|k| non_ascii(t.offset(k)))?;
    let mut out = Text::empty(t.end);
    let mut from = 0;
    for (whole, n) in found {
        let Some(v) = vars.get(&t.s[n]) else {
            continue;
        };
        out.copy(t, from..whole.start);
        out.insert(v, t.offset(whole.start), Origin::Var);
        from = whole.end;
        if out.s.len() > MAX_EXPANDED {
            return Err(expansion(t.offset(whole.start)));
        }
    }
    out.copy(t, from..t.s.len());
    if out.s.len() > MAX_EXPANDED {
        return Err(expansion(t.end));
    }
    Ok(out)
}

/// A value shown in a finding, cut short.
fn clip(s: &str) -> String {
    s.chars().take(100).collect()
}

/// What a block's tokens are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    /// The stylesheet: selectors and at-rule preludes.
    Top,
    /// Inside `{ … }`: declarations.
    Declarations,
    /// Inside a function or parentheses of a declaration's value.
    Value,
    /// Inside a function or parentheses anywhere else.
    Other,
}

/// The declaration being read in a `{ … }` block.
#[derive(Debug, Default)]
struct Decl {
    /// A token other than whitespace was seen.
    started: bool,
    /// Where the first such token starts.
    start: usize,
    /// The property name, as written, and its range.
    name: Option<(String, Range<usize>)>,
    /// The `:` was seen: what follows is the value.
    colon: bool,
    /// Tokens of the value at the declaration's own level, whitespace aside.
    value_tokens: usize,
    /// The value's first token, when it is a quoted string (decoded).
    string: Option<String>,
    /// The first `var(` left in the value.
    var: Option<Range<usize>>,
    /// L6-004: a time was seen in this comma-separated item of the value.
    timed: bool,
}

/// The token checks on the processed text.
struct Walk<'a, 'p> {
    text: &'a Text,
    pack: &'a Pack<'p>,
    /// `var(--yasb-…)` of a system colour is kept: `system_colors: true`
    /// and the import is there.
    system: bool,
    found: &'a mut Found,
    tokens: usize,
    stop: bool,
    /// One per open `{ … }` block, innermost last.
    decls: Vec<Decl>,
    /// The declarations L5-013 removes, as ranges of the processed text.
    removed: Vec<Range<usize>>,
}

impl Walk<'_, '_> {
    /// `rule` at the token in `start..end`; `own` is the part of the token
    /// that decides whether it came out of a `var()` (L5-010).
    fn hit(
        &mut self,
        rule: &'static str,
        start: usize,
        own: usize,
        args: Vec<(&'static str, String)>,
    ) {
        let spliced = self
            .text
            .from
            .get(start..own)
            .is_some_and(|f| f.contains(&Origin::Var));
        let (rule, args) = if spliced && SPLICEABLE.contains(&rule) {
            let mut a = vec![("check", rule.to_owned())];
            a.extend(args);
            ("L5-010", a)
        } else {
            (rule, args)
        };
        self.found.push(rule, self.text.offset(start), args);
    }

    /// Whether a token at this level is part of a declaration's value.
    fn in_value(&self, level: Level) -> bool {
        match level {
            Level::Value => true,
            Level::Declarations => self.decls.last().is_some_and(|d| d.colon),
            Level::Top | Level::Other => false,
        }
    }

    /// Checks the tokens of one block level and returns them.
    fn block<'i>(&mut self, p: &mut Parser<'i>, depth: usize, level: Level) -> Vec<Token<'i>> {
        if level == Level::Declarations {
            self.decls.push(Decl::default());
        }
        let mut kids = Vec::new();
        let mut slash: Option<usize> = None;
        while !self.stop {
            let start = p.position().byte_index();
            let Ok(token) = p.next_including_whitespace_and_comments() else {
                break;
            };
            let token = token.clone();
            let end = p.position().byte_index();
            self.tokens += 1;
            if self.tokens > MAX_TOKENS {
                self.hit("L5-012", start, end, problem("tokens"));
                self.stop = true;
                break;
            }
            if token == Token::Delim('/') {
                if slash == Some(start) {
                    self.hit("L5-011", start, end, problem("slashes"));
                }
                slash = Some(end);
            } else {
                slash = None;
            }
            let inner = match token {
                Token::CurlyBracketBlock if !self.in_value(level) => Level::Declarations,
                _ if self.in_value(level) => Level::Value,
                _ => Level::Other,
            };
            let named = level == Level::Declarations && self.declare(&token, start, end);
            self.token(&token, start, end, named);
            if matches!(
                token,
                Token::Function(_)
                    | Token::ParenthesisBlock
                    | Token::SquareBracketBlock
                    | Token::CurlyBracketBlock
            ) {
                self.nested(p, &token, start, depth, (level, inner));
            }
            kids.push(token);
        }
        if level == Level::Declarations {
            self.end_declaration(p.position().byte_index());
            self.decls.pop();
        }
        kids
    }

    /// Follows a token of a declaration list; true when it is the
    /// property name.
    fn declare(&mut self, token: &Token<'_>, start: usize, end: usize) -> bool {
        if matches!(token, Token::WhiteSpace(_) | Token::Comment(_)) {
            return false;
        }
        if *token == Token::Semicolon {
            self.end_declaration(end);
            if let Some(d) = self.decls.last_mut() {
                *d = Decl::default();
            }
            return false;
        }
        let Some(d) = self.decls.last_mut() else {
            return false;
        };
        let first = !d.started;
        if first {
            d.start = start;
        }
        d.started = true;
        if d.colon {
            d.value_tokens += 1;
            if let (1, Token::QuotedString(s)) = (d.value_tokens, token) {
                d.string = Some(s.to_string());
            }
            if *token == Token::Comma {
                d.timed = false;
            }
            // L6-004: every `transition-duration` time, and in `transition`
            // the first time of each item (the second is the delay).
            let over = time_ms(token).filter(|_| {
                let first = !std::mem::replace(&mut d.timed, true);
                let prop = d.name.as_ref().map(|(n, _)| n.to_ascii_lowercase());
                match prop.as_deref() {
                    Some("transition-duration") => true,
                    Some("transition") => first,
                    _ => false,
                }
            });
            if let Some(ms) = over.filter(|&ms| ms > MAX_TRANSITION_MS) {
                self.hit("L6-004", start, end, vec![("ms", ms.to_string())]);
            }
            false
        } else if *token == Token::Colon {
            d.colon = true;
            false
        } else if let (true, Token::Ident(name)) = (first, token) {
            d.name = Some((name.to_string(), start..end));
            true
        } else {
            false
        }
    }

    /// The checks that need the whole declaration: L5-008's `text` value
    /// and L5-013, which leaves the declaration (up to `end`) out of the
    /// output.
    fn end_declaration(&mut self, end: usize) {
        let Some(d) = self.decls.last_mut() else {
            return;
        };
        let d = std::mem::take(d);
        if let Some((name, r)) = &d.name
            && qproperty(name).as_deref() == Some("text")
        {
            let ok = d.colon && d.value_tokens == 1 && d.string.as_deref().is_some_and(glyph_text);
            if !ok {
                self.hit("L5-008", r.start, r.end, vec![("property", clip(name))]);
            }
        }
        if let Some(r) = &d.var {
            let mut args = vec![("name", clip(&self.text.s[r.clone()]))];
            if let Some((name, _)) = &d.name {
                args.push(("property", clip(name)));
            }
            self.hit("L5-013", r.start, r.start, args);
            self.removed.push(d.start..end);
        }
    }

    fn nested<'i>(
        &mut self,
        p: &mut Parser<'i>,
        token: &Token<'i>,
        start: usize,
        depth: usize,
        (level, inner_level): (Level, Level),
    ) {
        if depth + 1 > MAX_DEPTH {
            self.hit("L5-012", start, start, problem("depth"));
            self.stop = true;
            return;
        }
        let mut inner = Vec::new();
        let mut inner_end = 0;
        let _ = p.parse_nested_block(|q| {
            inner = self.block(q, depth + 1, inner_level);
            inner_end = q.position().byte_index();
            Ok::<(), ParseError<()>>(())
        });
        let end = p.position().byte_index();
        if self.stop {
            return;
        }
        if end == inner_end {
            self.hit("L5-005", start, start + 1, problem("unclosed"));
        }
        if let Token::Function(name) = token {
            self.function(name, &inner, start, end, level);
        }
    }

    /// `named`: the token is a declaration's property name.
    fn token(&mut self, token: &Token<'_>, start: usize, end: usize, named: bool) {
        match token {
            Token::Comment(_) => self.hit("L5-011", start, end, problem("comment")),
            Token::BadUrl(_) | Token::BadString(_) => {
                self.hit("L5-005", start, end, problem("bad_token"));
            }
            Token::CloseParenthesis | Token::CloseSquareBracket | Token::CloseCurlyBracket => {
                self.hit("L5-005", start, end, problem("unbalanced"));
            }
            Token::AtKeyword(name) if name.eq_ignore_ascii_case("import") => {
                self.hit("L5-002", start, end, problem("shape"));
            }
            Token::AtKeyword(name) => {
                self.hit("L5-004", start, end, vec![("at_rule", clip(name))]);
            }
            Token::QuotedString(s) => {
                self.closed(start, end);
                self.slashes(s, start, end);
                self.decoded(s, start, end);
            }
            Token::UnquotedUrl(u) => {
                self.closed(start, end);
                self.slashes(u, start, end);
                self.decoded(u, start, end);
                self.url(u, start, end);
            }
            Token::Ident(name) => {
                // A property name `qproperty-text` is judged with its value
                // when the declaration ends.
                let allowed = match qproperty(name).as_deref() {
                    None => true,
                    Some("text") => named,
                    Some(p) => QPROPERTIES.contains(&p),
                };
                if !allowed {
                    self.hit("L5-008", start, end, vec![("property", clip(name))]);
                }
            }
            _ => {}
        }
    }

    /// L5-005: a string or URL that the end of the file cut off; `cssparser`
    /// returns it as a whole token (PR 16 review finding 5).
    fn closed(&mut self, start: usize, end: usize) {
        let src = &self.text.s[start..end];
        let close = if src.starts_with(['"', '\'']) {
            &src[..1]
        } else {
            ")"
        };
        let ok = src.len() >= 2
            && src.strip_suffix(close).is_some_and(|body| {
                body.bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 0
            });
        if !ok {
            self.hit("L5-005", start, end, problem("unterminated"));
        }
    }

    /// L5-011: an escape that decodes to an import or a `:root` block YASB
    /// would act on in the output (the text check covers the rest).
    fn decoded(&mut self, value: &str, start: usize, end: usize) {
        if !self.text.s[start..end].contains('\\') {
            return;
        }
        if !import_matches(value).is_empty() {
            self.hit("L5-011", start, end, problem("import"));
        }
        if value
            .match_indices(":root")
            .any(|(k, _)| root_body(value, k).is_some())
        {
            self.hit("L5-011", start, end, problem("root"));
        }
    }

    /// L5-011 in a string or URL.
    fn slashes(&mut self, s: &str, start: usize, end: usize) {
        if s.contains("//") || s.contains("/*") {
            self.hit("L5-011", start, end, problem("in_value"));
        }
    }

    fn function(
        &mut self,
        name: &str,
        inner: &[Token<'_>],
        start: usize,
        end: usize,
        level: Level,
    ) {
        let lower = name.to_ascii_lowercase();
        if !FUNCTIONS.contains(&lower.as_str()) {
            let own = start + name.len() + 1;
            self.hit("L5-007", start, own, vec![("function", clip(name))]);
            return;
        }
        if lower == "url" {
            let real: Vec<&Token<'_>> = inner
                .iter()
                .filter(|t| !matches!(t, Token::WhiteSpace(_)))
                .collect();
            match real[..] {
                [Token::QuotedString(s)] => self.url(s, start, end),
                _ => self.hit("L5-006", start, end, problem("shape")),
            }
        } else if lower == "var" {
            if !self.in_value(level) {
                // Outside a value it can't be removed with a declaration.
                self.hit(
                    "L5-009",
                    start,
                    end,
                    vec![
                        ("problem", "outside_value".to_owned()),
                        ("name", clip(&self.text.s[start..end])),
                    ],
                );
                return;
            }
            let kept =
                name == "var" && self.system && matches!(inner, [Token::Ident(n)] if is_color(n));
            // An inner `var(` is seen first; the outer one encloses it and
            // takes its place (PR 18 review finding 3).
            if !kept
                && let Some(d) = self.decls.last_mut()
                && d.var
                    .as_ref()
                    .is_none_or(|r| (start..end).contains(&r.start))
            {
                d.var = Some(start..end);
            }
        }
    }

    /// L5-006: a relative path to an image in the component's `assets/`.
    fn url(&mut self, value: &str, start: usize, end: usize) {
        if let Some(p) = url_problem(value, self.pack) {
            self.hit(
                "L5-006",
                start,
                end,
                vec![("problem", p.to_owned()), ("url", clip(value))],
            );
        }
    }
}

/// A time token in milliseconds (`200ms`, `0.2s`, any case of the unit).
fn time_ms(token: &Token<'_>) -> Option<f64> {
    let Token::Dimension { value, unit, .. } = token else {
        return None;
    };
    // Scaled in f32, the token's own precision, so `1.1s` is 1100 and not
    // 1100.000023841858 (PR 19 review finding 2).
    if unit.eq_ignore_ascii_case("ms") {
        Some(f64::from(*value))
    } else if unit.eq_ignore_ascii_case("s") {
        Some(f64::from(*value * 1000.0))
    } else {
        None
    }
}

/// The property a `qproperty-` / `-qproperty-` name sets, in lower case.
fn qproperty(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    lower
        .strip_prefix("-qproperty-")
        .or_else(|| lower.strip_prefix("qproperty-"))
        .map(str::to_owned)
}

/// L5-008: a `qproperty-text` value an icon font draws: empty, or at most
/// `MAX_GLYPHS` characters, each in a Private Use Area.
fn glyph_text(s: &str) -> bool {
    let pua = |c: char| matches!(c, '\u{E000}'..='\u{F8FF}' | '\u{F0000}'..='\u{FFFFD}' | '\u{100000}'..='\u{10FFFD}');
    s.chars().count() <= MAX_GLYPHS && s.chars().all(pua)
}

fn url_problem(value: &str, pack: &Pack<'_>) -> Option<&'static str> {
    if value.contains(':') || value.starts_with(['/', '\\']) {
        return Some("not_relative");
    }
    let segments: Vec<&str> = value.split('/').collect();
    let bad = |s: &&str| {
        s.is_empty()
            || *s == "."
            || *s == ".."
            // `( ) '` and spaces: YASB's `url\(([\"']?)([^)]+?)\1\)` would
            // cut the path short or misread its quotes.
            || s.chars().any(|c| {
                c.is_control() || c.is_whitespace() || "\\%~$*?\"<>|#()'".contains(c)
            })
    };
    if segments.iter().any(bad) {
        return Some("bad_path");
    }
    if segments.len() < 2 || segments[0] != "assets" {
        return Some("outside");
    }
    let ext = value.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    if !ext.is_some_and(|e| IMAGES.contains(&e.as_str())) {
        return Some("not_image");
    }
    let full = format!("{}/{value}", pack.me.path);
    if pack.tree.file(&full).is_none() {
        return Some("missing");
    }
    None
}

#[cfg(test)]
#[path = "css_tests.rs"]
mod tests;
