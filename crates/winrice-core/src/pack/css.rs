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
/// L5-008: the adaptive bar's properties, compared ignoring ASCII case.
const QPROPERTIES: [&str; 7] = [
    "railheight",
    "islandradius",
    "grouppadding",
    "islands",
    "edgeradius",
    "borderwidth",
    "bordercolor",
];
/// L5-006.
const IMAGES: [&str; 6] = ["png", "jpg", "jpeg", "webp", "gif", "ico"];
/// Rules reported as L5-010 when the token came out of a `var()`.
const SPLICEABLE: [&str; 6] = ["L5-002", "L5-004", "L5-005", "L5-006", "L5-007", "L5-008"];

/// One L5 rule hit, positioned in the file (1-based).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Hit {
    pub rule: &'static str,
    pub line: u32,
    pub column: u32,
    pub args: Vec<(&'static str, String)>,
}

/// Checks a component's `styles.css`. `colors` is its config's
/// `system_colors: true`.
pub(super) fn check(bytes: &[u8], colors: bool, pack: &Pack<'_>) -> Vec<Hit> {
    let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let orig = match std::str::from_utf8(body) {
        Ok(s) => s,
        Err(e) => {
            let before = String::from_utf8_lossy(&body[..e.valid_up_to()]);
            return vec![hit_at(&before, before.len(), "L5-001", reason("utf8"))];
        }
    };
    if let Some(i) = orig.find('\0') {
        return vec![hit_at(orig, i, "L5-001", reason("nul"))];
    }
    let mut hits = Vec::new();
    if let Err(stop) = run(orig, colors, pack, &mut hits) {
        hits.push(hit_at(orig, stop.at, stop.rule, stop.args));
    }
    hits
}

fn reason(r: &str) -> Vec<(&'static str, String)> {
    vec![("reason", r.to_owned())]
}

fn problem(p: &str) -> Vec<(&'static str, String)> {
    vec![("problem", p.to_owned())]
}

/// A hit that ends the layer for this file.
#[derive(Debug)]
struct Stop {
    rule: &'static str,
    /// Byte offset in the file.
    at: usize,
    args: Vec<(&'static str, String)>,
}

fn run(orig: &str, colors: bool, pack: &Pack<'_>, hits: &mut Vec<Hit>) -> Result<(), Stop> {
    let first = strip_comments(&Text::source(orig));
    let inlined = imports(&first, colors, orig, hits);
    let text = strip_comments(&inlined);
    let (text, defs) = roots(&text)?;
    for d in &defs {
        if d.from == Origin::Source && d.name.starts_with("--yasb-") {
            hits.push(hit_at(
                orig,
                d.at,
                "L5-009",
                vec![
                    ("problem", "defines_yasb".to_owned()),
                    ("name", d.name.clone()),
                ],
            ));
        }
    }
    let vars = resolve(defs)?;
    let text = substitute(&text, &vars)?;
    let mut walk = Walk {
        text: &text,
        orig,
        pack,
        colors,
        hits: Vec::new(),
        tokens: 0,
        stop: false,
    };
    let mut parser = Parser::new(&text.s);
    walk.block(&mut parser, 0);
    hits.extend(walk.hits);
    Ok(())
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

/// YASB's import regex, `@import\s+(?:url\((["\']?)([^)]+?)\1\)|
/// (["\'])(.+?)\3)\s*;` with `re.IGNORECASE`, matched left to right
/// without overlap like `re.sub`.
fn import_matches(s: &str) -> Vec<Import> {
    let mut out: Vec<Import> = Vec::new();
    for (k, _) in s.match_indices('@') {
        if out.last().is_some_and(|m| k < m.end) {
            continue;
        }
        if let Some(m) = import_at(s, k) {
            out.push(m);
        }
    }
    out
}

fn import_at(s: &str, k: usize) -> Option<Import> {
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
    let (path, close) = url_form(s, p).or_else(|| string_form(s, p))?;
    Some(Import {
        start: k,
        end: close,
        path: path.trim_matches(['\'', '"']).to_owned(),
    })
}

/// `url\((["\']?)([^)]+?)\1\)\s*;` at `p`; the path and the end of the
/// match.
fn url_form(s: &str, p: usize) -> Option<(&str, usize)> {
    let head = s.get(p..p + 4)?;
    if !head.eq_ignore_ascii_case("url(") {
        return None;
    }
    let c0 = p + 4;
    let k = s[c0..].find(')')? + c0;
    let b = s.as_bytes();
    let quoted = matches!(b[c0], b'"' | b'\'') && k >= c0 + 3 && b[k - 1] == b[c0];
    let path = if quoted {
        &s[c0 + 1..k - 1]
    } else if k > c0 {
        &s[c0..k]
    } else {
        return None;
    };
    let after = k + 1;
    let semi = after + spaces(&s[after..]);
    (s[semi..].starts_with(';')).then_some((path, semi + 1))
}

/// `(["\'])(.+?)\3\s*;` at `p`.
fn string_form(s: &str, p: usize) -> Option<(&str, usize)> {
    let b = s.as_bytes();
    let q = *b.get(p)?;
    if q != b'"' && q != b'\'' {
        return None;
    }
    let c0 = p + 1;
    let line_end = s[c0..].find('\n').map_or(s.len(), |n| c0 + n);
    for j in c0 + 1..line_end {
        if b[j] != q {
            continue;
        }
        let semi = j + 1 + spaces(&s[j + 1..]);
        if s[semi..].starts_with(';') {
            return Some((&s[c0..j], semi + 1));
        }
    }
    None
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
fn colors_file() -> String {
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
/// skips a second import of the same file). L5-002 and L5-003 here.
fn imports(t: &Text, colors: bool, orig: &str, hits: &mut Vec<Hit>) -> Text {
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
            Some((rule, p)) => hits.push(hit_at(
                orig,
                at,
                rule,
                vec![("problem", p.to_owned()), ("path", clip(&m.path))],
            )),
            None if !inlined => {
                out.insert(&colors_file(), at, Origin::Import);
                inlined = true;
            }
            None => {}
        }
    }
    out.copy(t, from..t.s.len());
    out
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
    for (k, _) in s.match_indices(":root") {
        if k < from {
            continue;
        }
        let open = k + 5 + spaces(&s[k + 5..]);
        let close = s[open..]
            .starts_with('{')
            .then(|| s[open + 1..].find('}'))
            .flatten();
        let Some(close) = close.map(|c| open + 1 + c) else {
            continue;
        };
        definitions(t, open + 1..close, &mut defs)?;
        out.copy(t, from..k);
        from = close + 1;
    }
    out.copy(t, from..s.len());
    Ok((out, defs))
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
    Stop {
        rule: "L5-009",
        at,
        args: problem("non_ascii_name"),
    }
}

/// `re.finditer(r"--([\w-]+)\s*:\s*([^;]+);", content)`.
fn definitions(t: &Text, r: Range<usize>, defs: &mut Vec<Def>) -> Result<(), Stop> {
    let c = &t.s[r.clone()];
    let mut next = 0;
    for (i, _) in c.match_indices("--") {
        if i < next {
            continue;
        }
        let read = definition(c, i).map_err(|()| non_ascii(t.offset(r.start + i)))?;
        if let Some((name, value, end)) = read {
            defs.push(Def {
                name: name.to_owned(),
                value,
                from: t.from[r.start + i],
                at: t.offset(r.start + i),
            });
            next = end;
        }
    }
    Ok(())
}

fn definition(c: &str, i: usize) -> Result<Option<(&str, String, usize)>, ()> {
    let n = name_len(&c[i + 2..])?;
    if n == 0 {
        return Ok(None);
    }
    let name_end = i + 2 + n;
    let colon = name_end + spaces(&c[name_end..]);
    if !c[colon..].starts_with(':') {
        return Ok(None);
    }
    let gap = spaces(&c[colon + 1..]);
    let v0 = colon + 1 + gap;
    let Some(semi) = c[v0..].find(';').map(|p| v0 + p) else {
        return Ok(None);
    };
    // `[^;]+` needs a character: with none after the gap, `\s*` gives one
    // back.
    if semi == v0 && gap == 0 {
        return Ok(None);
    }
    let value = c[v0..semi].trim_matches(py_space).to_owned();
    Ok(Some((&c[i..name_end], value, semi + 1)))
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
            let mut new = String::new();
            let mut from = 0;
            for (whole, n) in found {
                if let Some(v) = vars.get(&value[n]) {
                    new.push_str(&value[from..whole.start]);
                    new.push_str(v);
                    from = whole.end;
                }
            }
            new.push_str(&value[from..]);
            if new != *value {
                total = total - value.len() + new.len();
                if total > MAX_EXPANDED {
                    return Err(expansion(at[idx]));
                }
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
    Stop {
        rule: "L5-012",
        at,
        args: problem("expansion"),
    }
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

/// 1-based line and column (in characters) of byte `off` of `s`.
fn hit_at(s: &str, off: usize, rule: &'static str, args: Vec<(&'static str, String)>) -> Hit {
    let o = (0..=off.min(s.len()))
        .rev()
        .find(|&i| s.is_char_boundary(i))
        .unwrap_or(0);
    let before = &s[..o];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    Hit {
        rule,
        line: u32::try_from(line).unwrap_or(u32::MAX),
        column: u32::try_from(column).unwrap_or(u32::MAX),
        args,
    }
}

/// The token checks on the processed text.
struct Walk<'a, 'p> {
    text: &'a Text,
    orig: &'a str,
    pack: &'a Pack<'p>,
    colors: bool,
    hits: Vec<Hit>,
    tokens: usize,
    stop: bool,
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
        let off = self.text.offset(start);
        self.hits.push(hit_at(self.orig, off, rule, args));
    }

    /// Checks the tokens of one block level and returns them.
    fn block<'i>(&mut self, p: &mut Parser<'i>, depth: usize) -> Vec<Token<'i>> {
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
            self.token(&token, start, end);
            if matches!(
                token,
                Token::Function(_)
                    | Token::ParenthesisBlock
                    | Token::SquareBracketBlock
                    | Token::CurlyBracketBlock
            ) {
                self.nested(p, &token, start, depth);
            }
            kids.push(token);
        }
        kids
    }

    fn nested<'i>(&mut self, p: &mut Parser<'i>, token: &Token<'i>, start: usize, depth: usize) {
        if depth + 1 > MAX_DEPTH {
            self.hit("L5-012", start, start, problem("depth"));
            self.stop = true;
            return;
        }
        let mut inner = Vec::new();
        let mut inner_end = 0;
        let _ = p.parse_nested_block(|q| {
            inner = self.block(q, depth + 1);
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
            self.function(name, &inner, start, end);
        }
    }

    fn token(&mut self, token: &Token<'_>, start: usize, end: usize) {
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
            Token::QuotedString(s) => self.slashes(s, start, end),
            Token::UnquotedUrl(u) => {
                self.slashes(u, start, end);
                self.url(u, start, end);
            }
            Token::Ident(name) => {
                let lower = name.to_ascii_lowercase();
                let prop = lower
                    .strip_prefix("-qproperty-")
                    .or_else(|| lower.strip_prefix("qproperty-"));
                if prop.is_some_and(|p| !QPROPERTIES.contains(&p)) {
                    self.hit("L5-008", start, end, vec![("property", clip(name))]);
                }
            }
            _ => {}
        }
    }

    /// L5-011 in a string or URL.
    fn slashes(&mut self, s: &str, start: usize, end: usize) {
        if s.contains("//") || s.contains("/*") {
            self.hit("L5-011", start, end, problem("in_value"));
        }
    }

    fn function(&mut self, name: &str, inner: &[Token<'_>], start: usize, end: usize) {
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
            let ok =
                name == "var" && self.colors && matches!(inner, [Token::Ident(n)] if is_color(n));
            if !ok {
                let text = clip(&self.text.s[start..end]);
                self.hit(
                    "L5-009",
                    start,
                    end,
                    vec![("problem", "undefined".to_owned()), ("name", text)],
                );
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

fn url_problem(value: &str, pack: &Pack<'_>) -> Option<&'static str> {
    if value.contains(':') || value.starts_with(['/', '\\']) {
        return Some("not_relative");
    }
    let segments: Vec<&str> = value.split('/').collect();
    let bad = |s: &&str| {
        s.is_empty()
            || *s == "."
            || *s == ".."
            || s.chars()
                .any(|c| c.is_control() || "\\%~$*?\"<>|#".contains(c))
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
