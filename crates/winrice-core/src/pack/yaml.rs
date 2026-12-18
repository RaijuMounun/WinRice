//! L2: reading a component's `config.yaml` into a typed tree (spec 004 §5.3,
//! spec 001 §6, ADR 0010 §2).
//!
//! The event parser is `libyaml-safer` with WinRice's surrogate-pair patch
//! (`vendor/libyaml-safer/PATCHES.md`). This module does the rest: it refuses
//! anchors, aliases, merge keys, tags, non-string and duplicate keys, caps
//! depth, node count and scalar size, and types plain scalars the way
//! PyYAML 6.0.3 does (YASB's parser), so a value means here what it means
//! to YASB.

use super::files::MAX_CONFIG;
use super::manifest::Manifest;
use super::report::{Builder, Finding, Severity};
use super::tree::{EntryKind, PackTree};
use libyaml_safer::{EventData, Mark, Parser, ScalarStyle};
use std::collections::BTreeSet;

pub const MAX_DEPTH: usize = 64;
pub const MAX_NODES: usize = 50_000;
pub const MAX_SCALAR: usize = 64 * 1024;

/// A typed YAML value. Everything here fits in JSON (L3 converts it).
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Seq(Vec<Node>),
    /// Keys in file order; unique (L2-009).
    Map(Vec<(String, Node)>),
}

/// A value and where it starts (1-based).
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub value: Value,
    pub line: u32,
    pub column: u32,
}

/// One L2 rule hit, positioned in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub rule: &'static str,
    pub line: u32,
    pub column: u32,
    /// YAML key path (`bars.main.widgets.left[0]`); empty at the root.
    pub path: String,
    pub detail: Option<String>,
}

/// Runs L2 on the `config.yaml` of each YASB component. A file L1 refused
/// as too large (L1-007) is not read. Returns the trees of the configs that
/// passed, by component id, for L3.
pub fn check(tree: &PackTree, manifest: &Manifest, out: &mut Builder) -> Vec<(String, Node)> {
    let mut trees = Vec::new();
    for c in manifest.components.iter().filter(|c| c.slot == "yasb") {
        let path = format!("{}/config.yaml", c.path);
        let Some(e) = tree
            .entries
            .iter()
            .find(|e| e.path == path && e.kind == EntryKind::File)
        else {
            continue; // L1-005
        };
        if e.bytes.len() > MAX_CONFIG {
            continue;
        }
        match read(&e.bytes) {
            Ok(root) => trees.push((c.id.clone(), root)),
            Err(problems) => {
                for p in problems {
                    let mut f = Finding::new(p.rule, Severity::Error)
                        .component(&c.id)
                        .file("config.yaml")
                        .at(p.line, p.column);
                    if !p.path.is_empty() {
                        f = f.path(&p.path);
                    }
                    if let Some(d) = p.detail {
                        f = f.arg("detail", d);
                    }
                    out.push(f);
                }
            }
        }
    }
    trees
}

/// Parses and checks `bytes`. Returns the tree when no rule fired.
pub fn read(bytes: &[u8]) -> Result<Node, Vec<Problem>> {
    let text = match decode(bytes) {
        Ok(t) => t,
        Err(p) => return Err(vec![p]),
    };
    let mut b = Build {
        parser: Parser::new(),
        problems: Vec::new(),
        nodes: 0,
    };
    b.parser.set_input(text.as_bytes());
    match b.stream() {
        Ok(root) if b.problems.is_empty() => Ok(root),
        Ok(_) => Err(b.problems),
        Err(Stop) => {
            // Every stop records why; this keeps a parser surprise from
            // passing as a config with no findings.
            if b.problems.is_empty() {
                b.problems.push(problem(
                    "L2-002",
                    1,
                    1,
                    "",
                    Some("unexpected event".to_owned()),
                ));
            }
            Err(b.problems)
        }
    }
}

// --- L2-001: the text -------------------------------------------------------

/// UTF-8 with an optional BOM, and only characters PyYAML's reader accepts
/// (`reader.py`, `NON_PRINTABLE`): tab, LF, CR, printable ASCII, NEL,
/// U+00A0 to U+D7FF, U+E000 to U+FFFD and U+10000 up. That refuses NUL.
fn decode(bytes: &[u8]) -> Result<&str, Problem> {
    let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = std::str::from_utf8(body).map_err(|e| {
        let (line, column) = position(&body[..e.valid_up_to()]);
        problem("L2-001", line, column, "", Some("not UTF-8".to_owned()))
    })?;
    if let Some((i, c)) = text.char_indices().find(|&(_, c)| !printable(c)) {
        let (line, column) = position(&body[..i]);
        return Err(problem(
            "L2-001",
            line,
            column,
            "",
            Some(format!("U+{:04X}", u32::from(c))),
        ));
    }
    Ok(text)
}

fn printable(c: char) -> bool {
    matches!(c,
        '\t' | '\n' | '\r' | ' '..='~' | '\u{85}' | '\u{A0}'..='\u{D7FF}'
        | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..)
}

/// 1-based line and column of the end of `before`.
fn position(before: &[u8]) -> (u32, u32) {
    let text = String::from_utf8_lossy(before);
    let line = text.matches('\n').count() + 1;
    let column = text.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    (to_u32(line), to_u32(column))
}

fn to_u32(n: impl TryInto<u32>) -> u32 {
    n.try_into().unwrap_or(u32::MAX)
}

fn problem(
    rule: &'static str,
    line: u32,
    column: u32,
    path: &str,
    detail: Option<String>,
) -> Problem {
    Problem {
        rule,
        line,
        column,
        path: path.to_owned(),
        detail,
    }
}

// --- L2-002 to L2-013: the tree ---------------------------------------------

/// Reading stopped; the reason is already in `problems`.
struct Stop;

struct Build<'a> {
    parser: Parser<&'a [u8]>,
    problems: Vec<Problem>,
    nodes: usize,
}

struct Ev {
    data: EventData,
    line: u32,
    column: u32,
}

fn at(mark: Mark) -> (u32, u32) {
    (
        to_u32(mark.line.saturating_add(1)),
        to_u32(mark.column.saturating_add(1)),
    )
}

impl Build<'_> {
    fn hit(&mut self, rule: &'static str, line: u32, column: u32, path: &str) {
        self.problems.push(problem(rule, line, column, path, None));
    }

    fn next(&mut self) -> Result<Ev, Stop> {
        match self.parser.parse() {
            Ok(e) => {
                let (line, column) = at(e.start_mark);
                Ok(Ev {
                    data: e.data,
                    line,
                    column,
                })
            }
            Err(e) => {
                let (line, column) = e.problem_mark().map_or((1, 1), at);
                let rule = if e.problem().contains("lone UTF-16 surrogate") {
                    "L2-012"
                } else {
                    "L2-002"
                };
                self.problems.push(problem(
                    rule,
                    line,
                    column,
                    "",
                    Some(e.problem().to_owned()),
                ));
                Err(Stop)
            }
        }
    }

    /// The stream: exactly one document whose root is a mapping (L2-003).
    fn stream(&mut self) -> Result<Node, Stop> {
        let mut root = None;
        loop {
            let ev = self.next()?;
            match ev.data {
                EventData::StreamStart { .. } | EventData::DocumentEnd { .. } => {}
                EventData::StreamEnd => break,
                EventData::DocumentStart { tag_directives, .. } => {
                    if root.is_some() {
                        self.hit("L2-003", ev.line, ev.column, "");
                        return Err(Stop);
                    }
                    if !tag_directives.is_empty() {
                        self.hit("L2-007", ev.line, ev.column, "");
                    }
                    let first = self.next()?;
                    root = Some(self.node(first, 1, "")?);
                }
                _ => return Err(Stop), // the parser never sends these here
            }
        }
        match root {
            Some(n) if matches!(n.value, Value::Map(_)) => Ok(n),
            Some(n) => {
                self.hit("L2-003", n.line, n.column, "");
                Err(Stop)
            }
            None => {
                self.hit("L2-003", 1, 1, "");
                Err(Stop)
            }
        }
    }

    fn count(&mut self, line: u32, column: u32, path: &str) -> Result<(), Stop> {
        self.nodes += 1;
        if self.nodes > MAX_NODES {
            self.hit("L2-011", line, column, path);
            return Err(Stop);
        }
        Ok(())
    }

    /// Anchors (L2-004) and tags (L2-007) are refused on any node.
    fn props(&mut self, anchor: Option<&String>, tag: Option<&String>, ev: &Ev, path: &str) {
        if anchor.is_some() {
            self.hit("L2-004", ev.line, ev.column, path);
        }
        if tag.is_some() {
            self.hit("L2-007", ev.line, ev.column, path);
        }
    }

    fn node(&mut self, ev: Ev, depth: usize, path: &str) -> Result<Node, Stop> {
        self.count(ev.line, ev.column, path)?;
        let (line, column) = (ev.line, ev.column);
        let value = match &ev.data {
            EventData::Alias { .. } => {
                self.hit("L2-005", line, column, path);
                Value::Null
            }
            EventData::Scalar {
                anchor,
                tag,
                value,
                style,
                ..
            } => {
                self.props(anchor.as_ref(), tag.as_ref(), &ev, path);
                if value.len() > MAX_SCALAR {
                    self.hit("L2-011", line, column, path);
                    return Err(Stop);
                }
                let typed = if *style == ScalarStyle::Plain {
                    match resolve(value) {
                        Some(v) => v,
                        None => {
                            self.problems.push(problem(
                                "L2-014",
                                line,
                                column,
                                path,
                                Some(value.clone()),
                            ));
                            Value::Null
                        }
                    }
                } else {
                    Value::Str(value.clone())
                };
                if let Value::Str(s) = &typed {
                    self.env(s, line, column, path);
                }
                typed
            }
            EventData::SequenceStart { anchor, tag, .. } => {
                self.props(anchor.as_ref(), tag.as_ref(), &ev, path);
                self.deeper(depth, line, column, path)?;
                let mut items = Vec::new();
                loop {
                    let item = self.next()?;
                    if matches!(item.data, EventData::SequenceEnd) {
                        break;
                    }
                    let p = format!("{path}[{}]", items.len());
                    items.push(self.node(item, depth + 1, &p)?);
                }
                Value::Seq(items)
            }
            EventData::MappingStart { anchor, tag, .. } => {
                self.props(anchor.as_ref(), tag.as_ref(), &ev, path);
                self.deeper(depth, line, column, path)?;
                self.mapping(depth, path)?
            }
            _ => return Err(Stop),
        };
        Ok(Node {
            value,
            line,
            column,
        })
    }

    fn deeper(&mut self, depth: usize, line: u32, column: u32, path: &str) -> Result<(), Stop> {
        if depth > MAX_DEPTH {
            self.hit("L2-010", line, column, path);
            return Err(Stop);
        }
        Ok(())
    }

    fn mapping(&mut self, depth: usize, path: &str) -> Result<Value, Stop> {
        let mut pairs: Vec<(String, Node)> = Vec::new();
        let mut seen = BTreeSet::new();
        loop {
            let key_ev = self.next()?;
            if matches!(key_ev.data, EventData::MappingEnd) {
                break;
            }
            let merge = matches!(&key_ev.data,
                EventData::Scalar { value, style: ScalarStyle::Plain, tag: None, .. } if value == "<<");
            let (kl, kc) = (key_ev.line, key_ev.column);
            let name = if merge {
                // Counted, but not typed: a `<<` value is refused (L2-014).
                self.count(kl, kc, path)?;
                self.hit("L2-006", kl, kc, path);
                None
            } else {
                match self.node(key_ev, depth + 1, path)?.value {
                    Value::Str(s) => Some(s),
                    _ => {
                        self.hit("L2-008", kl, kc, path);
                        None
                    }
                }
            };
            let child = match &name {
                Some(n) if path.is_empty() => n.clone(),
                Some(n) => format!("{path}.{n}"),
                None => path.to_owned(),
            };
            if let Some(n) = &name
                && !seen.insert(n.clone())
            {
                self.hit("L2-009", kl, kc, &child);
            }
            let value_ev = self.next()?;
            let value = self.node(value_ev, depth + 1, &child)?;
            if let Some(n) = name {
                pairs.push((n, value));
            }
        }
        Ok(Value::Map(pairs))
    }

    /// YASB expands `$env:` in every string before validation (L2-013).
    fn env(&mut self, s: &str, line: u32, column: u32, path: &str) {
        if s.to_ascii_lowercase().contains("$env:") {
            self.hit("L2-013", line, column, path);
        }
    }
}

// --- L2-014: typing plain scalars like PyYAML 6.0.3 -------------------------
//
// PyYAML's `Resolver` (resolver.py) picks the implicit resolvers by the first
// character and tries them in this order: bool, float, int, merge, null,
// timestamp, value. Each function below is one of its patterns, written out.

/// Types a plain scalar. `None`: it types as something JSON can't hold
/// (timestamp, `.inf`, `.nan`, an int outside i64, `=`).
fn resolve(s: &str) -> Option<Value> {
    if is_bool(s) {
        return Some(Value::Bool(matches!(
            s.to_ascii_lowercase().as_str(),
            "yes" | "true" | "on"
        )));
    }
    if is_float(s) {
        return float(s).map(Value::Float);
    }
    if is_int(s) {
        return int(s).map(Value::Int);
    }
    if is_null(s) {
        return Some(Value::Null);
    }
    // `<<` (merge) and `=` (value) have no constructor in `safe_load`.
    if is_timestamp(s) || s == "=" || s == "<<" {
        return None;
    }
    Some(Value::Str(s.to_owned()))
}

/// `yes|Yes|YES|no|No|NO|true|True|TRUE|false|False|FALSE|on|On|ON|off|Off|OFF`
fn is_bool(s: &str) -> bool {
    ["yes", "no", "true", "false", "on", "off"]
        .iter()
        .any(|w| s == *w || s == w.to_ascii_uppercase() || s == capitalized(w))
}

fn capitalized(w: &str) -> String {
    let mut c = w.chars();
    c.next()
        .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
        .unwrap_or_default()
}

/// `~|null|Null|NULL|` (empty)
fn is_null(s: &str) -> bool {
    matches!(s, "" | "~" | "null" | "Null" | "NULL")
}

/// A small cursor for the hand-written patterns.
struct Cur<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Cur<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            b: s.as_bytes(),
            i: 0,
        }
    }
    fn done(&self) -> bool {
        self.i == self.b.len()
    }
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }
    fn eat(&mut self, c: u8) -> bool {
        if self.peek() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn sign(&mut self) {
        let _ = self.eat(b'-') || self.eat(b'+');
    }
    /// Zero or more of `ok`; returns how many.
    fn many(&mut self, ok: impl Fn(u8) -> bool) -> usize {
        let start = self.i;
        while self.peek().is_some_and(&ok) {
            self.i += 1;
        }
        self.i - start
    }
    fn digit(&mut self) -> bool {
        if self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    /// `(?::[0-5]?[0-9])+`
    fn sexagesimal(&mut self) -> bool {
        let mut any = false;
        loop {
            let save = self.i;
            if !self.eat(b':') {
                break;
            }
            let rest = &self.b[self.i..];
            let n = match rest {
                [b'0'..=b'5', b, ..] if b.is_ascii_digit() => 2,
                [a, ..] if a.is_ascii_digit() => 1,
                _ => {
                    self.i = save;
                    break;
                }
            };
            self.i += n;
            any = true;
        }
        any
    }
}

fn dec_us(c: u8) -> bool {
    c.is_ascii_digit() || c == b'_'
}

/// PyYAML's float pattern:
/// `[-+]?([0-9][0-9_]*)\.[0-9_]*([eE][-+][0-9]+)?`
/// `| \.[0-9][0-9_]*([eE][-+][0-9]+)?`
/// `| [-+]?[0-9][0-9_]*(:[0-5]?[0-9])+\.[0-9_]*`
/// `| [-+]?\.(inf|Inf|INF) | \.(nan|NaN|NAN)`
fn is_float(s: &str) -> bool {
    let exp = |c: &mut Cur<'_>| {
        let save = c.i;
        if c.eat(b'e') || c.eat(b'E') {
            if (c.eat(b'-') || c.eat(b'+')) && c.many(|x| x.is_ascii_digit()) > 0 {
                return;
            }
            c.i = save;
        }
    };
    // 1: [-+]?[0-9][0-9_]*\.[0-9_]*(exp)?
    let mut c = Cur::new(s);
    c.sign();
    if c.digit() {
        c.many(dec_us);
        if c.eat(b'.') {
            c.many(dec_us);
            exp(&mut c);
            if c.done() {
                return true;
            }
        }
    }
    // 2: \.[0-9][0-9_]*(exp)?
    let mut c = Cur::new(s);
    if c.eat(b'.') && c.digit() {
        c.many(dec_us);
        exp(&mut c);
        if c.done() {
            return true;
        }
    }
    // 3: sexagesimal float
    let mut c = Cur::new(s);
    c.sign();
    if c.digit() {
        c.many(dec_us);
        if c.sexagesimal() && c.eat(b'.') {
            c.many(dec_us);
            if c.done() {
                return true;
            }
        }
    }
    // 4 and 5: infinity and nan
    let unsigned = s.strip_prefix(['-', '+']).unwrap_or(s);
    matches!(unsigned, ".inf" | ".Inf" | ".INF") || matches!(s, ".nan" | ".NaN" | ".NAN")
}

/// PyYAML's int pattern:
/// `[-+]?0b[0-1_]+ | [-+]?0[0-7_]+ | [-+]?(0|[1-9][0-9_]*)`
/// `| [-+]?0x[0-9a-fA-F_]+ | [-+]?[1-9][0-9_]*(:[0-5]?[0-9])+`
fn is_int(s: &str) -> bool {
    let body = s.strip_prefix(['-', '+']).unwrap_or(s);
    let all = |t: &str, ok: fn(u8) -> bool| !t.is_empty() && t.bytes().all(ok);
    if let Some(t) = body.strip_prefix("0b") {
        return all(t, |c| matches!(c, b'0' | b'1' | b'_'));
    }
    if let Some(t) = body.strip_prefix("0x") {
        return all(t, |c| c.is_ascii_hexdigit() || c == b'_');
    }
    if body == "0" {
        return true;
    }
    if let Some(t) = body.strip_prefix('0') {
        return all(t, |c| matches!(c, b'0'..=b'7' | b'_'));
    }
    let mut c = Cur::new(body);
    if !c.peek().is_some_and(|x| matches!(x, b'1'..=b'9')) {
        return false;
    }
    c.many(dec_us);
    if c.done() {
        return true;
    }
    c.sexagesimal() && c.done()
}

/// PyYAML's timestamp pattern: `YYYY-MM-DD`, or a date and time
/// (`YYYY-M-D[Tt or blanks]h:mm:ss[.frac][blanks][Z or ±h[:mm]]`).
fn is_timestamp(s: &str) -> bool {
    let mut c = Cur::new(s);
    let n = |c: &mut Cur<'_>, min: usize, max: usize| {
        let start = c.i;
        while c.i - start < max && c.digit() {}
        c.i - start >= min
    };
    if !(n(&mut c, 4, 4) && c.eat(b'-')) {
        return false;
    }
    // Date only: exactly two digits each.
    let save = c.i;
    if n(&mut c, 2, 2) && c.eat(b'-') && n(&mut c, 2, 2) && c.done() {
        return true;
    }
    c.i = save;
    if !(n(&mut c, 1, 2) && c.eat(b'-') && n(&mut c, 1, 2)) {
        return false;
    }
    if !(c.eat(b'T') || c.eat(b't') || c.many(|x| x == b' ' || x == b'\t') > 0) {
        return false;
    }
    if !(n(&mut c, 1, 2) && c.eat(b':') && n(&mut c, 2, 2) && c.eat(b':') && n(&mut c, 2, 2)) {
        return false;
    }
    if c.eat(b'.') {
        c.many(|x| x.is_ascii_digit());
    }
    c.many(|x| x == b' ' || x == b'\t');
    if c.eat(b'Z') {
        return c.done();
    }
    if c.eat(b'-') || c.eat(b'+') {
        if !n(&mut c, 1, 2) {
            return false;
        }
        if c.eat(b':') && !n(&mut c, 2, 2) {
            return false;
        }
    }
    c.done()
}

/// PyYAML's `construct_yaml_int`: drop `_`, then sign, `0b`, `0x`, octal
/// `0…`, base 60 with `:`, else decimal. `None` outside i64.
fn int(s: &str) -> Option<i64> {
    let t: String = s.chars().filter(|&c| c != '_').collect();
    let (neg, body) = match t.strip_prefix('-') {
        Some(b) => (true, b),
        None => (false, t.strip_prefix('+').unwrap_or(&t)),
    };
    let magnitude: i128 = if body == "0" {
        0
    } else if let Some(b) = body.strip_prefix("0b") {
        i128::from_str_radix(b, 2).ok()?
    } else if let Some(h) = body.strip_prefix("0x") {
        i128::from_str_radix(h, 16).ok()?
    } else if let Some(o) = body.strip_prefix('0') {
        i128::from_str_radix(o, 8).ok()?
    } else if body.contains(':') {
        let mut v: i128 = 0;
        for part in body.split(':') {
            v = v.checked_mul(60)?.checked_add(part.parse::<i128>().ok()?)?;
        }
        v
    } else {
        body.parse::<i128>().ok()?
    };
    i64::try_from(if neg { -magnitude } else { magnitude }).ok()
}

/// PyYAML's `construct_yaml_float`, for finite values only.
fn float(s: &str) -> Option<f64> {
    let t: String = s.chars().filter(|&c| c != '_').collect();
    let t = t.to_ascii_lowercase();
    let (neg, body) = match t.strip_prefix('-') {
        Some(b) => (true, b.to_owned()),
        None => (false, t.strip_prefix('+').unwrap_or(&t).to_owned()),
    };
    let v = if body.contains(':') {
        let mut v = 0.0f64;
        for part in body.split(':') {
            v = v * 60.0 + rust_float(part)?;
        }
        v
    } else {
        rust_float(&body)?
    };
    let v = if neg { -v } else { v };
    v.is_finite().then_some(v)
}

/// Python's `float()` accepts `1.` and `.5`; give Rust a digit on each side.
fn rust_float(s: &str) -> Option<f64> {
    let (mant, exp) = match s.find('e') {
        Some(i) => (&s[..i], &s[i..]),
        None => (s, ""),
    };
    let mut m = mant.to_owned();
    if m.starts_with('.') {
        m.insert(0, '0');
    }
    if m.ends_with('.') {
        m.push('0');
    }
    format!("{m}{exp}").parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(src: &str) -> Vec<&'static str> {
        match read(src.as_bytes()) {
            Ok(_) => Vec::new(),
            Err(p) => p.iter().map(|p| p.rule).collect(),
        }
    }

    #[test]
    fn plain_scalars_type_like_pyyaml() {
        use Value::{Bool, Float, Int, Null, Str};
        let cases: &[(&str, Option<Value>)] = &[
            ("on", Some(Bool(true))),
            ("Off", Some(Bool(false))),
            ("YES", Some(Bool(true))),
            ("yEs", Some(Str("yEs".into()))),
            ("y", Some(Str("y".into()))),
            ("~", Some(Null)),
            ("", Some(Null)),
            ("Null", Some(Null)),
            ("nULL", Some(Str("nULL".into()))),
            ("0", Some(Int(0))),
            ("010", Some(Int(8))),
            ("-0x1F", Some(Int(-31))),
            ("0b101", Some(Int(5))),
            ("1_000", Some(Int(1000))),
            ("1:30", Some(Int(90))),
            ("190:20:30", Some(Int(685_230))),
            ("08", Some(Str("08".into()))),
            ("1.5", Some(Float(1.5))),
            ("1.", Some(Float(1.0))),
            (".5", Some(Float(0.5))),
            ("-1.5e+3", Some(Float(-1500.0))),
            ("1e5", Some(Str("1e5".into()))),
            ("1.0e5", Some(Str("1.0e5".into()))),
            ("1:30.5", Some(Float(90.5))),
            ("<<", None),
            ("#1e1e2e", Some(Str("#1e1e2e".into()))),
            ("12px", Some(Str("12px".into()))),
            (".inf", None),
            ("-.Inf", None),
            (".NaN", None),
            ("2026-12-18", None),
            ("2026-1-2 3:04:05.5 +03:00", None),
            ("2026-12-18T10:00:00Z", None),
            ("2026-1-2", Some(Str("2026-1-2".into()))),
            ("9223372036854775808", None),
            ("-9223372036854775808", Some(Int(i64::MIN))),
            ("=", None),
        ];
        for (src, want) in cases {
            assert_eq!(&resolve(src), want, "{src:?}");
        }
    }

    #[test]
    fn a_valid_config_reads() {
        let src = "\u{FEFF}bars:\n  main:\n    widgets:\n      left: [\"clock\",\n      ]\n    enabled: on\nwidgets:\n  clock:\n    type: \"yasb.clock.ClockWidget\"\n    icon: \"\\uDB81\\uDF17\"\n";
        let root = read(src.as_bytes()).expect("valid");
        let Value::Map(top) = &root.value else {
            panic!("map")
        };
        assert_eq!(top[0].0, "bars");
        let Value::Map(w) = &top[1].1.value else {
            panic!("map")
        };
        let Value::Map(clock) = &w[0].1.value else {
            panic!("map")
        };
        assert_eq!(clock[1].1.value, Value::Str("\u{F0717}".into()));
    }

    #[test]
    fn each_rule_fires() {
        assert_eq!(rules("a: 1\0"), ["L2-001"]);
        assert_eq!(rules("a: \"\u{1}\""), ["L2-001"]);
        assert_eq!(rules("a: \"x"), ["L2-002"]);
        assert_eq!(rules("a: 1\n---\nb: 2\n"), ["L2-003"]);
        assert_eq!(rules("- a\n"), ["L2-003"]);
        assert_eq!(rules(""), ["L2-003"]);
        assert_eq!(rules("a: &x 1\n"), ["L2-004"]);
        assert_eq!(rules("a: &x [1]\nb: *x\n"), ["L2-004", "L2-005"]);
        assert_eq!(rules("<<: {a: 1}\n"), ["L2-006"]);
        assert_eq!(rules("a: !!str 1\n"), ["L2-007"]);
        assert_eq!(rules("a: ! x\n"), ["L2-007"]);
        assert_eq!(rules("%TAG !e! tag:e.com,2000:\n---\na: 1\n"), ["L2-007"]);
        assert_eq!(rules("on: 1\n"), ["L2-008"]);
        assert_eq!(rules("1: a\n"), ["L2-008"]);
        assert_eq!(rules("? [a]\n: b\n"), ["L2-008"]);
        assert_eq!(rules("\"on\": 1\n"), Vec::<&str>::new());
        assert_eq!(rules("a: 1\n\"a\": 2\n"), ["L2-009"]);
        assert_eq!(
            rules(&format!("a: {}{}\n", "[".repeat(70), "]".repeat(70))),
            ["L2-010"]
        );
        assert_eq!(
            rules(&format!("a: \"{}\"\n", "x".repeat(MAX_SCALAR + 1))),
            ["L2-011"]
        );
        assert_eq!(rules("a: \"\\uDB81\"\n"), ["L2-012"]);
        assert_eq!(rules("a: \"\\uDF17\"\n"), ["L2-012"]);
        assert_eq!(rules("a: \"\\uDB81x\"\n"), ["L2-012"]);
        assert_eq!(rules("a: \"\\u0024ENV:HOME\"\n"), ["L2-013"]);
        assert_eq!(rules("$Env:x: 1\n"), ["L2-013"]);
        assert_eq!(rules("a: 2026-12-18\n"), ["L2-014"]);
        // PyYAML tags a plain `<<` value as a merge, which `safe_load` can't
        // build: YASB would not start (review of PR 4).
        assert_eq!(rules("a: <<\n"), ["L2-014"]);
        assert_eq!(rules("<<: 1\n"), ["L2-006"]);
    }

    /// Kills the mutants the 2026-12-18 baseline missed: limits at their
    /// exact value, positions and paths, and resolver edge cases.
    #[test]
    fn limits_hold_at_their_exact_value() {
        let ok = Vec::<&str>::new();
        let nest = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
        // The root mapping is depth 1, so 63 nested lists reach 64.
        assert_eq!(rules(&format!("a: {}\n", nest(63))), ok);
        assert_eq!(rules(&format!("a: {}\n", nest(64))), ["L2-010"]);
        // A key starts one level below its mapping, like a value.
        assert!(!rules(&format!("? {}\n: x\n", nest(63))).contains(&"L2-010"));
        assert!(rules(&format!("? {}\n: x\n", nest(64))).contains(&"L2-010"));
        assert_eq!(rules(&format!("a: \"{}\"\n", "x".repeat(MAX_SCALAR))), ok);
        // Kills `64 * 1024` mutated to `64 + 1024`.
        assert_eq!(rules(&format!("a: \"{}\"\n", "x".repeat(2_000))), ok);
        // Root, key and list are three nodes.
        let list = |n: usize| format!("a: [{}]\n", vec!["1"; n].join(","));
        assert_eq!(rules(&list(MAX_NODES - 3)), ok);
        assert_eq!(rules(&list(MAX_NODES - 2)), ["L2-011"]);
        // Block mappings count keys and values too: root + 2 per pair.
        let pairs = |n: usize| (0..n).map(|i| format!("k{i}: 1\n")).collect::<String>();
        assert_eq!(rules(&pairs((MAX_NODES - 1) / 2)), ok);
        assert_eq!(rules(&pairs((MAX_NODES - 1) / 2 + 1)), ["L2-011"]);
    }

    #[test]
    fn findings_carry_position_and_path() {
        let p = read(b"a: 1\nbc\0").expect_err("NUL");
        assert_eq!((p[0].line, p[0].column), (2, 3));
        let p = read(b"a:\n  b: &x 1\n").expect_err("anchor");
        assert_eq!(p[0].path, "a.b");
        let p = read(b"a:\n  - &x 1\n").expect_err("anchor");
        assert_eq!(p[0].path, "a[0]");
    }

    #[test]
    fn resolver_edge_cases() {
        use Value::{Float, Int, Str};
        let s = |v: &str| Some(Str(v.into()));
        let cases: &[(&str, Option<Value>)] = &[
            ("+1.5", Some(Float(1.5))),
            ("1.5e+", s("1.5e+")),
            ("1:5:30", Some(Int(3_930))),
            ("1:5", Some(Int(65))),
            ("1:x", s("1:x")),
            ("1:30x", s("1:30x")),
            ("0x1g", s("0x1g")),
            ("2026-123-18", s("2026-123-18")),
            ("2026-12", s("2026-12")),
            ("2026-", s("2026-")),
            ("2026-1218", s("2026-1218")),
            ("2026-01-0110:00:00", s("2026-01-0110:00:00")),
            ("2026-1-2 3:04:05 Z", None),
            ("2026-1-2 3:04:05\tZ", None),
            ("2026-1-2 3:04:05x", s("2026-1-2 3:04:05x")),
        ];
        for (src, want) in cases {
            assert_eq!(&resolve(src), want, "{src:?}");
        }
    }

    /// Through the validator: the finding's path, and the size limit L1
    /// enforces (a config one byte over is L1-007 only, not read).
    #[test]
    fn check_reads_configs_up_to_the_limit() {
        use crate::pack::{Context, Entry, EntryKind, PackTree, validate};
        let manifest = r#"{ "schema_version": 1, "version": "1.0.0", "name": { "en": "F" }, "license": "MIT",
  "components": [ { "id": "bar", "slot": "yasb", "name": { "en": "Bar" }, "tool": { "name": "yasb", "version": ">=2.0.0, <3.0.0" }, "path": "components/bar" } ] }"#;
        let run = |config: Vec<u8>| {
            let e = |p: &str, k, b: Vec<u8>| Entry {
                path: p.to_owned(),
                kind: k,
                bytes: b,
            };
            let tree = PackTree {
                entries: vec![
                    e("components", EntryKind::Dir, Vec::new()),
                    e("components/bar", EntryKind::Dir, Vec::new()),
                    e("components/bar/config.yaml", EntryKind::File, config),
                    e(
                        "components/bar/styles.css",
                        EntryKind::File,
                        b".a { }\n".to_vec(),
                    ),
                    e(
                        "winrice.json",
                        EntryKind::File,
                        manifest.as_bytes().to_vec(),
                    ),
                ],
            };
            validate(&tree, &Context::current()).findings
        };
        let padded = |len: usize| {
            let mut b = b"a: &x 1\n#".to_vec();
            b.resize(len - 1, b'x');
            b.push(b'\n');
            b
        };
        let f = run(padded(MAX_CONFIG));
        let l2: Vec<_> = f.iter().filter(|f| f.rule == "L2-004").collect();
        assert_eq!(l2.len(), 1, "{f:?}");
        assert_eq!(l2[0].path.as_deref(), Some("a"));
        let f = run(padded(MAX_CONFIG + 1));
        assert!(f.iter().all(|f| !f.rule.starts_with("L2")), "{f:?}");
        let f = run(b"&x a: 1\n".to_vec());
        assert_eq!(
            f.iter()
                .find(|f| f.rule == "L2-004")
                .and_then(|f| f.path.clone()),
            None
        );
    }

    #[test]
    fn node_count_is_capped() {
        let src = format!("a: [{}]\n", vec!["1"; MAX_NODES].join(","));
        assert_eq!(rules(&src), ["L2-011"]);
    }

    #[test]
    fn positions_are_one_based() {
        let p = read(b"a: 1\nb: &x 2\n").expect_err("anchor");
        assert_eq!((p[0].line, p[0].column, p[0].path.as_str()), (2, 4, "b"));
    }
}
