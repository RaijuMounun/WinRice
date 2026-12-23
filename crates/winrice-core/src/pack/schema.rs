//! L3-001, L3-006, L3-007 and the deprecated keys (DP-001, DP-002): WinRice's
//! own checker for YASB's pinned `schema.json` (spec 004 §5.4, §5.5).
//!
//! It supports exactly the keywords the pinned file uses and refuses to load
//! a schema with any other, so a YASB bump that brings a new one fails the
//! tests instead of being skipped. The walk follows the typed tree from L2
//! (already capped in depth and size) and rewrites it: deprecated keys go,
//! renamed keys move, widget entries are read as YASB's widget builder reads
//! them. The rewritten tree is what WinRice writes out (spec 004 §7.1).

use super::deprecation::{self, Fate};
use super::report::Severity;
use super::yaml::{Node, Value};
use serde_json::Value as J;
use std::collections::HashMap;
use std::sync::OnceLock;

/// YASB v2.0.9's `schema.json` (commit b3202da, research
/// `2026-12-18-yasb-deprecation.md`).
const PINNED: &str = include_str!("../../data/yasb-2.0.9/schema.json");

/// The class the root mapping is validated as at runtime; the file's own
/// root title is `ExportYasbConfig`, with the same fields.
const ROOT_CLASS: &str = "YasbConfig";

/// The schema types a node can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ty {
    Null,
    Bool,
    Int,
    Num,
    Str,
    Arr,
    Obj,
}

impl Ty {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "null" => Self::Null,
            "boolean" => Self::Bool,
            "integer" => Self::Int,
            "number" => Self::Num,
            "string" => Self::Str,
            "array" => Self::Arr,
            "object" => Self::Obj,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Bool => "boolean",
            Self::Int => "integer",
            Self::Num => "number",
            Self::Str => "string",
            Self::Arr => "array",
            Self::Obj => "object",
        }
    }

    /// Whether `v` is of this type. Draft 2020-12: an `integer` is any number
    /// with no fraction, as pydantic's lax mode reads it.
    fn fits(self, v: &Value) -> bool {
        match (self, v) {
            (Self::Null, Value::Null)
            | (Self::Bool, Value::Bool(_))
            | (Self::Int | Self::Num, Value::Int(_))
            | (Self::Num, Value::Float(_))
            | (Self::Str, Value::Str(_))
            | (Self::Arr, Value::Seq(_))
            | (Self::Obj, Value::Map(_)) => true,
            (Self::Int, Value::Float(f)) => f.fract() == 0.0,
            _ => false,
        }
    }
}

/// The kind of a node, as a schema type name.
fn kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Int(_) => "integer",
        Value::Float(_) => "number",
        Value::Str(_) => "string",
        Value::Seq(_) => "array",
        Value::Map(_) => "object",
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Extra {
    /// No `additionalProperties`: any other key is allowed unchecked.
    #[default]
    Any,
    Forbid,
    Schema(usize),
}

/// One compiled schema object.
#[derive(Debug, Default)]
struct S {
    ty: Option<Ty>,
    refd: Option<usize>,
    props: Vec<(String, usize)>,
    required: Vec<String>,
    extra: Extra,
    items: Option<usize>,
    any_of: Vec<usize>,
    /// The `anyOf` branches are objects told apart by their `type` const.
    tagged: bool,
    konst: Option<String>,
    enumv: Option<Vec<String>>,
    minimum: Option<f64>,
    maximum: Option<f64>,
    exclusive_minimum: Option<f64>,
    min_items: Option<usize>,
    max_items: Option<usize>,
    /// The pydantic class whose deprecations apply to mappings typed by this
    /// object: a `$def`'s name, or [`ROOT_CLASS`]. `None` for the `*Entry`
    /// wrappers, which are not models at runtime.
    class: Option<String>,
}

impl S {
    fn prop(&self, key: &str) -> Option<usize> {
        self.props.iter().find(|(k, _)| k == key).map(|(_, i)| *i)
    }
}

/// A loaded schema.
#[derive(Debug)]
pub struct Schema {
    nodes: Vec<S>,
    root: usize,
    #[cfg(test)]
    defaults: Vec<(usize, J)>,
}

/// One hit of the walk, positioned in `config.yaml`.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub rule: &'static str,
    pub severity: Severity,
    pub line: u32,
    pub column: u32,
    /// YAML key path; empty at the root.
    pub path: String,
    pub args: Vec<(&'static str, String)>,
}

/// The pinned schema, loaded once.
///
/// # Errors
/// The loader's message, if the shipped file uses something the checker
/// doesn't support (a test loads it, so this is a build bug).
pub fn pinned() -> Result<&'static Schema, &'static str> {
    static CELL: OnceLock<Result<Schema, String>> = OnceLock::new();
    CELL.get_or_init(|| Schema::load(PINNED))
        .as_ref()
        .map_err(String::as_str)
}

const ANNOTATIONS: &[&str] = &["default", "title", "description"];

impl Schema {
    /// Loads a schema in the pinned file's shape.
    ///
    /// # Errors
    /// What is not supported, with where it is.
    pub fn load(text: &str) -> Result<Self, String> {
        let top: J = serde_json::from_str(text).map_err(|e| format!("not JSON: {e}"))?;
        let J::Object(top) = top else {
            return Err("the root is not an object".into());
        };
        let mut l = Loader {
            nodes: Vec::new(),
            names: HashMap::new(),
            #[cfg(test)]
            defaults: Vec::new(),
        };
        let defs = match top.get("$defs") {
            None => serde_json::Map::new(),
            Some(J::Object(m)) => m.clone(),
            Some(_) => return Err("$defs is not an object".into()),
        };
        for name in defs.keys() {
            l.names.insert(name.clone(), l.nodes.len());
            l.nodes.push(S::default());
        }
        for (name, def) in &defs {
            let at = l.names[name];
            l.fill(at, def, &format!("$defs.{name}"))?;
            l.nodes[at].class = Some(name.clone());
        }
        let mut root = top.clone();
        root.remove("$defs");
        let root_at = l.nodes.len();
        l.nodes.push(S::default());
        l.fill(root_at, &J::Object(root), "root")?;
        l.nodes[root_at].class = Some(ROOT_CLASS.into());
        l.finish()?;
        Ok(Self {
            nodes: l.nodes,
            root: root_at,
            #[cfg(test)]
            defaults: l.defaults,
        })
    }

    /// Walks `root` (a `config.yaml` tree): rewrites it and returns the hits.
    #[must_use]
    pub fn check(&self, root: &mut Node) -> Vec<Hit> {
        let mut hits = Vec::new();
        self.walk(self.root, root, "", &mut hits);
        hits
    }

    fn walk(&self, s: usize, node: &mut Node, path: &str, hits: &mut Vec<Hit>) {
        let sn = &self.nodes[s];
        if let Some(r) = sn.refd {
            return self.walk(r, node, path, hits);
        }
        if !sn.any_of.is_empty() {
            return self.branch(s, node, path, hits);
        }
        if let Some(ty) = sn.ty
            && !ty.fits(&node.value)
        {
            hits.push(
                l3(node, path, "wrong_type")
                    .with("expected", ty.name())
                    .with("found", kind(&node.value)),
            );
            return;
        }
        if let Some(k) = &sn.konst
            && !matches!(&node.value, Value::Str(v) if v == k)
        {
            hits.push(l3(node, path, "not_allowed").with("allowed", k));
        }
        if let Some(allowed) = &sn.enumv
            && !matches!(&node.value, Value::Str(v) if allowed.contains(v))
        {
            hits.push(l3(node, path, "not_allowed").with("allowed", allowed.join(", ")));
        }
        let (line, column) = (node.line, node.column);
        match &mut node.value {
            Value::Map(pairs) => {
                if let Some(class) = &sn.class {
                    deprecations(sn, class, pairs, path, hits);
                }
                for (key, child) in pairs.iter_mut() {
                    let at = join(path, key);
                    match (sn.prop(key), sn.extra) {
                        (Some(p), _) | (None, Extra::Schema(p)) => self.walk(p, child, &at, hits),
                        (None, Extra::Forbid) => {
                            hits.push(l3(child, &at, "unknown_key").with("key", key.as_str()));
                        }
                        (None, Extra::Any) => {}
                    }
                }
                for r in &sn.required {
                    if !pairs.iter().any(|(k, _)| k == r) {
                        hits.push(Hit {
                            rule: "L3-001",
                            severity: Severity::Error,
                            line,
                            column,
                            path: path.to_owned(),
                            args: vec![("problem", "missing_key".into()), ("key", r.clone())],
                        });
                    }
                }
            }
            Value::Seq(items) => {
                let n = items.len();
                if let Some(min) = sn.min_items
                    && n < min
                {
                    hits.push(seq_hit(line, column, path, "too_few_items", min));
                }
                if let Some(max) = sn.max_items
                    && n > max
                {
                    hits.push(seq_hit(line, column, path, "too_many_items", max));
                }
                if let Some(item) = sn.items {
                    for (i, child) in items.iter_mut().enumerate() {
                        self.walk(item, child, &short(&format!("{path}[{i}]")), hits);
                    }
                }
            }
            Value::Int(_) | Value::Float(_) => {
                let x = match node.value {
                    Value::Int(i) => i as f64,
                    Value::Float(f) => f,
                    _ => unreachable!("matched a number"),
                };
                let bound = |problem: &str, limit: f64| {
                    l3(node, path, problem).with("limit", limit.to_string())
                };
                if let Some(m) = sn.minimum
                    && x < m
                {
                    hits.push(bound("below_minimum", m));
                }
                if let Some(m) = sn.exclusive_minimum
                    && x <= m
                {
                    hits.push(bound("not_above", m));
                }
                if let Some(m) = sn.maximum
                    && x > m
                {
                    hits.push(bound("above_maximum", m));
                }
            }
            Value::Null | Value::Bool(_) | Value::Str(_) => {}
        }
    }

    /// An `anyOf`: the branch whose type fits the node, or for tagged
    /// branches (the widget entries) the one whose `type` const matches.
    fn branch(&self, s: usize, node: &mut Node, path: &str, hits: &mut Vec<Hit>) {
        let sn = &self.nodes[s];
        if sn.tagged {
            return self.entry(s, node, path, hits);
        }
        let fits: Vec<usize> = sn
            .any_of
            .iter()
            .copied()
            .filter(|b| self.ty_of(*b).is_some_and(|t| t.fits(&node.value)))
            .collect();
        let Some(&first) = fits.first() else {
            let mut names: Vec<&str> = Vec::new();
            for b in &sn.any_of {
                if let Some(t) = self.ty_of(*b)
                    && !names.contains(&t.name())
                {
                    names.push(t.name());
                }
            }
            hits.push(
                l3(node, path, "no_branch")
                    .with("expected", names.join(", "))
                    .with("found", kind(&node.value)),
            );
            return;
        };
        // An integer fits both an `integer` and a `number` branch: the first
        // that passes, else the one with the fewest hits.
        let mut best = (first, usize::MAX);
        for b in fits {
            let mut trial = node.clone();
            let mut found = Vec::new();
            self.walk(b, &mut trial, path, &mut found);
            if found.len() < best.1 {
                best = (b, found.len());
            }
            if found.is_empty() {
                break;
            }
        }
        self.walk(best.0, node, path, hits);
    }

    /// A widget entry: read as YASB's widget builder reads it (only `type`
    /// and `options`, `options` defaulting to `{}`), then checked against
    /// the `*Entry` whose `type` const matches.
    fn entry(&self, s: usize, node: &mut Node, path: &str, hits: &mut Vec<Hit>) {
        let (line, column) = (node.line, node.column);
        let Value::Map(pairs) = &mut node.value else {
            hits.push(l3(node, path, "widget_not_a_mapping").with("found", kind(&node.value)));
            return;
        };
        let tag = match pairs.iter().find(|(k, _)| k == "type") {
            None => {
                hits.push(l3(node, path, "widget_without_type"));
                return;
            }
            Some((
                _,
                Node {
                    value: Value::Str(t),
                    ..
                },
            )) => t.clone(),
            Some((_, other)) => {
                hits.push(
                    l3(other, &join(path, "type"), "widget_type_not_a_string")
                        .with("found", kind(&other.value)),
                );
                return;
            }
        };
        let Some(b) = self.nodes[s]
            .any_of
            .iter()
            .copied()
            .find(|b| self.tag_of(*b) == Some(tag.as_str()))
        else {
            hits.push(l3(node, &join(path, "type"), "unknown_widget_type").with("type", &tag));
            return;
        };
        pairs.retain(|(k, v)| {
            let keep = k == "type" || k == "options";
            if !keep {
                hits.push(Hit {
                    rule: "L3-006",
                    severity: Severity::Remove,
                    line: v.line,
                    column: v.column,
                    path: join(path, k),
                    args: vec![("key", k.clone())],
                });
            }
            keep
        });
        if !pairs.iter().any(|(k, _)| k == "options") {
            pairs.push((
                "options".into(),
                Node {
                    value: Value::Map(Vec::new()),
                    line,
                    column,
                },
            ));
            hits.push(Hit {
                rule: "L3-007",
                severity: Severity::Info,
                line,
                column,
                path: path.to_owned(),
                args: vec![("type", tag)],
            });
        }
        self.walk(b, node, path, hits);
    }

    /// The type of schema `s`, through a `$ref`.
    fn ty_of(&self, s: usize) -> Option<Ty> {
        let sn = &self.nodes[s];
        match sn.refd {
            Some(r) => self.ty_of(r),
            None => sn.ty,
        }
    }

    /// The `type` const of a tagged branch, through a `$ref`.
    fn tag_of(&self, s: usize) -> Option<&str> {
        let sn = &self.nodes[s];
        if let Some(r) = sn.refd {
            return self.tag_of(r);
        }
        let t = sn.prop("type")?;
        self.nodes[t].konst.as_deref()
    }
}

/// DP-001 and DP-002 on one mapping of class `class` (spec 004 §5.4): keys
/// the class defines are never touched.
fn deprecations(
    sn: &S,
    class: &str,
    pairs: &mut Vec<(String, Node)>,
    path: &str,
    hits: &mut Vec<Hit>,
) {
    let present: Vec<String> = pairs.iter().map(|(k, _)| k.clone()).collect();
    let mut kept = Vec::with_capacity(pairs.len());
    for (key, node) in std::mem::take(pairs) {
        let fate = if sn.prop(&key).is_some() {
            None
        } else {
            deprecation::fate(class, &key)
        };
        let hit = |rule, args| Hit {
            rule,
            severity: Severity::Info,
            line: node.line,
            column: node.column,
            path: join(path, &key),
            args,
        };
        match fate {
            None => kept.push((key, node)),
            Some(Fate::Remove) => hits.push(hit("DP-001", vec![("key", key.clone())])),
            Some(Fate::Rename(new)) => {
                // As YASB: the value moves only if the new key isn't there.
                let taken = present.iter().any(|k| k == new);
                hits.push(hit(
                    "DP-002",
                    vec![
                        ("key", key.clone()),
                        ("new", new.to_owned()),
                        ("kept", if taken { "new" } else { "old" }.to_owned()),
                    ],
                ));
                if !taken {
                    kept.push((new.to_owned(), node));
                }
            }
        }
    }
    *pairs = kept;
}

/// The longest path a finding keeps, in bytes (a cut one ends in `…`).
pub const MAX_PATH: usize = 256;

/// `path`, cut to [`MAX_PATH`] bytes on a character boundary.
#[must_use]
pub fn short(path: &str) -> String {
    if path.len() <= MAX_PATH {
        return path.to_owned();
    }
    let mut cut = MAX_PATH;
    while !path.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}…", &path[..cut])
}

/// `path.key`, capped: a long key can't make every path below it long
/// (PR 13 review finding 3).
fn join(path: &str, key: &str) -> String {
    if path.is_empty() {
        short(key)
    } else {
        short(&format!("{path}.{}", short(key)))
    }
}

fn l3(node: &Node, path: &str, problem: &str) -> Hit {
    Hit {
        rule: "L3-001",
        severity: Severity::Error,
        line: node.line,
        column: node.column,
        path: path.to_owned(),
        args: vec![("problem", problem.to_owned())],
    }
}

fn seq_hit(line: u32, column: u32, path: &str, problem: &str, limit: usize) -> Hit {
    Hit {
        rule: "L3-001",
        severity: Severity::Error,
        line,
        column,
        path: path.to_owned(),
        args: vec![
            ("problem", problem.to_owned()),
            ("limit", limit.to_string()),
        ],
    }
}

impl Hit {
    fn with(mut self, key: &'static str, value: impl Into<String>) -> Self {
        self.args.push((key, value.into()));
        self
    }
}

struct Loader {
    nodes: Vec<S>,
    names: HashMap<String, usize>,
    #[cfg(test)]
    defaults: Vec<(usize, J)>,
}

impl Loader {
    fn compile(&mut self, j: &J, at: &str) -> Result<usize, String> {
        let i = self.nodes.len();
        self.nodes.push(S::default());
        self.fill(i, j, at)?;
        Ok(i)
    }

    /// Reads schema object `j` into node `i`. `at` names the place, for errors.
    fn fill(&mut self, i: usize, j: &J, at: &str) -> Result<(), String> {
        let J::Object(o) = j else {
            return Err(format!("{at}: a schema must be an object"));
        };
        let mut s = S::default();
        for (key, v) in o {
            let bad = || format!("{at}: unsupported `{key}`: {v}");
            match key.as_str() {
                "$ref" => {
                    let name = v
                        .as_str()
                        .and_then(|r| r.strip_prefix("#/$defs/"))
                        .ok_or_else(bad)?;
                    s.refd = Some(*self.names.get(name).ok_or_else(bad)?);
                }
                "type" => s.ty = Some(v.as_str().and_then(Ty::parse).ok_or_else(bad)?),
                "properties" => {
                    let J::Object(p) = v else { return Err(bad()) };
                    for (name, sub) in p {
                        let c = self.compile(sub, &format!("{at}.{name}"))?;
                        #[cfg(test)]
                        if let Some(d) = sub.get("default") {
                            self.defaults.push((c, d.clone()));
                        }
                        s.props.push((name.clone(), c));
                    }
                }
                "required" => {
                    let J::Array(r) = v else { return Err(bad()) };
                    for name in r {
                        s.required.push(name.as_str().ok_or_else(bad)?.to_owned());
                    }
                }
                "additionalProperties" => {
                    s.extra = match v {
                        J::Bool(false) => Extra::Forbid,
                        J::Object(_) => Extra::Schema(self.compile(v, &format!("{at}.*"))?),
                        _ => return Err(bad()),
                    };
                }
                "items" => s.items = Some(self.compile(v, &format!("{at}[]"))?),
                "anyOf" => {
                    let J::Array(bs) = v else { return Err(bad()) };
                    if bs.is_empty() {
                        return Err(bad());
                    }
                    for (n, b) in bs.iter().enumerate() {
                        let c = self.compile(b, &format!("{at}|{n}"))?;
                        s.any_of.push(c);
                    }
                }
                "const" => s.konst = Some(v.as_str().ok_or_else(bad)?.to_owned()),
                "enum" => {
                    let J::Array(vs) = v else { return Err(bad()) };
                    let mut all = Vec::new();
                    for x in vs {
                        all.push(x.as_str().ok_or_else(bad)?.to_owned());
                    }
                    s.enumv = Some(all);
                }
                "minimum" => s.minimum = Some(v.as_f64().ok_or_else(bad)?),
                "maximum" => s.maximum = Some(v.as_f64().ok_or_else(bad)?),
                "exclusiveMinimum" => s.exclusive_minimum = Some(v.as_f64().ok_or_else(bad)?),
                "minItems" => s.min_items = Some(count(v).ok_or_else(bad)?),
                "maxItems" => s.max_items = Some(count(v).ok_or_else(bad)?),
                k if ANNOTATIONS.contains(&k) => {}
                _ => return Err(bad()),
            }
        }
        if s.refd.is_some()
            && o.keys()
                .any(|k| k != "$ref" && !ANNOTATIONS.contains(&k.as_str()))
        {
            return Err(format!("{at}: `$ref` with a keyword beside it"));
        }
        self.nodes[i] = s;
        Ok(())
    }

    /// Checks what needs the whole schema: every `anyOf` branch has a type,
    /// two branches of one type only when all are tagged objects, and no
    /// `$ref`/`anyOf` chain returns to itself without going down a level.
    fn finish(&mut self) -> Result<(), String> {
        for i in 0..self.nodes.len() {
            self.redirect_cycle(i, &mut Vec::new())?;
        }
        for i in 0..self.nodes.len() {
            if self.nodes[i].any_of.is_empty() {
                continue;
            }
            let branches = self.nodes[i].any_of.clone();
            let mut tys = Vec::new();
            for &b in &branches {
                tys.push(self.ty_of(b).ok_or("an `anyOf` branch without a type")?);
            }
            let repeated = (1..tys.len()).any(|n| tys[..n].contains(&tys[n]));
            if !repeated {
                continue;
            }
            let tags: Vec<Option<String>> = branches.iter().map(|&b| self.tag_of(b)).collect();
            let all_tagged = tys.iter().all(|t| *t == Ty::Obj) && tags.iter().all(Option::is_some);
            let distinct = (1..tags.len()).all(|n| !tags[..n].contains(&tags[n]));
            if !all_tagged || !distinct {
                return Err(
                    "an `anyOf` with two branches of one type that no `type` const tells apart"
                        .into(),
                );
            }
            self.nodes[i].tagged = true;
            for &b in &branches {
                let target = self.target(b);
                self.nodes[target].class = None; // `*Entry`: not a model at runtime
            }
        }
        Ok(())
    }

    fn redirect_cycle(&self, i: usize, seen: &mut Vec<usize>) -> Result<(), String> {
        if seen.contains(&i) {
            return Err("a `$ref` or `anyOf` chain returns to itself".into());
        }
        seen.push(i);
        let s = &self.nodes[i];
        for next in s.refd.iter().chain(&s.any_of) {
            self.redirect_cycle(*next, seen)?;
        }
        seen.pop();
        Ok(())
    }

    fn target(&self, s: usize) -> usize {
        match self.nodes[s].refd {
            Some(r) => self.target(r),
            None => s,
        }
    }

    fn ty_of(&self, s: usize) -> Option<Ty> {
        let t = self.target(s);
        self.nodes[t].ty
    }

    fn tag_of(&self, s: usize) -> Option<String> {
        let t = &self.nodes[self.target(s)];
        let ty = t.prop("type")?;
        self.nodes[ty].konst.clone()
    }
}

fn count(v: &J) -> Option<usize> {
    v.as_u64().and_then(|n| usize::try_from(n).ok())
}

#[cfg(test)]
#[path = "schema_tests.rs"]
mod tests;
