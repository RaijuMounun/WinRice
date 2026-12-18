//! The validation report (spec 004 §2.2).

use super::manifest::Manifest;
use serde::Serialize;
use std::collections::BTreeMap;

/// What a finding does (spec 004 §2.2). Ordered from strongest to weakest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// The component (or the pack, for a pack-level rule) is rejected.
    Error,
    /// The item goes into the command list and the without-commands output
    /// drops it.
    Strip,
    /// The item is removed from both outputs; shown as a warning.
    Remove,
    Warning,
    Info,
}

/// One rule hit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub rule: &'static str,
    pub severity: Severity,
    /// `None` for pack-level findings.
    pub component: Option<String>,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub column: Option<u32>,
    /// YAML key path, CSS selector or file path.
    pub path: Option<String>,
    /// i18n key, `validator.<rule>`; never a sentence.
    pub message_key: String,
    pub args: BTreeMap<String, String>,
}

impl Finding {
    /// A finding with no position or arguments yet.
    #[must_use]
    pub fn new(rule: &'static str, severity: Severity) -> Self {
        Self {
            rule,
            severity,
            component: None,
            file: None,
            line: None,
            column: None,
            path: None,
            message_key: format!("validator.{rule}"),
            args: BTreeMap::new(),
        }
    }
    #[must_use]
    pub fn component(mut self, id: &str) -> Self {
        self.component = Some(id.to_owned());
        self
    }
    #[must_use]
    pub fn file(mut self, file: &str) -> Self {
        self.file = Some(file.to_owned());
        self
    }
    #[must_use]
    pub fn at(mut self, line: u32, column: u32) -> Self {
        self.line = Some(line);
        self.column = Some(column);
        self
    }
    #[must_use]
    pub fn path(mut self, path: &str) -> Self {
        self.path = Some(path.to_owned());
        self
    }
    #[must_use]
    pub fn arg(mut self, key: &str, value: impl ToString) -> Self {
        self.args.insert(key.to_owned(), value.to_string());
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PackVerdict {
    Ok,
    Rejected,
}

/// A component's verdict (spec 004 §2.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// No errors, no commands.
    Ok,
    /// Commands found; the without-commands variant is valid too.
    Consent,
    /// Commands found; it installs only with them (spec 001 §7).
    ConsentOnly,
    Rejected,
}

#[derive(Debug, Clone, Serialize)]
pub struct ComponentReport {
    pub id: String,
    pub slot: String,
    pub verdict: Verdict,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub format_version: u32,
    pub pack: PackVerdict,
    /// English name and version from the manifest, when it could be read.
    pub name: Option<String>,
    pub version: Option<String>,
    /// For a collection (MF-001): the subfolders that hold a pack.
    pub collection: Vec<String>,
    pub components: Vec<ComponentReport>,
    /// Sorted by component, file, line, column, rule (then path and args,
    /// so the order never depends on the order of the entries); at most
    /// [`MAX_FINDINGS`].
    pub findings: Vec<Finding>,
}

/// More findings than this are cut, with one `info` saying so (spec 004 §2.2).
pub const MAX_FINDINGS: usize = 1_000;

impl Report {
    /// Findings of one component (`None`: pack-level).
    pub fn findings_of<'a>(
        &'a self,
        component: Option<&'a str>,
    ) -> impl Iterator<Item = &'a Finding> {
        self.findings
            .iter()
            .filter(move |f| f.component.as_deref() == component)
    }
}

/// Collects findings while the layers run.
#[derive(Debug, Default)]
pub struct Builder {
    pub findings: Vec<Finding>,
    pub collection: Vec<String>,
}

impl Builder {
    pub fn push(&mut self, f: Finding) {
        self.findings.push(f);
    }

    fn has_error(&self, component: Option<&str>) -> bool {
        self.findings
            .iter()
            .any(|f| f.severity == Severity::Error && f.component.as_deref() == component)
    }

    pub fn finish(mut self, manifest: Option<&Manifest>) -> Report {
        let pack = if manifest.is_none() || self.has_error(None) {
            PackVerdict::Rejected
        } else {
            PackVerdict::Ok
        };
        let components = match (pack, manifest) {
            (PackVerdict::Ok, Some(m)) => m
                .components
                .iter()
                .map(|c| ComponentReport {
                    id: c.id.clone(),
                    slot: c.slot.clone(),
                    verdict: if self.has_error(Some(&c.id)) {
                        Verdict::Rejected
                    } else {
                        Verdict::Ok
                    },
                })
                .collect(),
            _ => Vec::new(),
        };
        self.findings.sort_by(|a, b| {
            (
                &a.component,
                &a.file,
                a.line,
                a.column,
                a.rule,
                &a.path,
                &a.args,
            )
                .cmp(&(
                    &b.component,
                    &b.file,
                    b.line,
                    b.column,
                    b.rule,
                    &b.path,
                    &b.args,
                ))
        });
        if self.findings.len() > MAX_FINDINGS {
            let cut = self.findings.len() - MAX_FINDINGS;
            self.findings.truncate(MAX_FINDINGS);
            self.findings
                .push(Finding::new("REPORT-CUT", Severity::Info).arg("more", cut));
        }
        Report {
            format_version: 1,
            pack,
            name: manifest.and_then(|m| m.name.get("en").cloned()),
            version: manifest.map(|m| m.version.clone()),
            collection: self.collection,
            components,
            findings: self.findings,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(n: usize) -> Report {
        let mut b = Builder::default();
        for i in 0..n {
            b.push(Finding::new("L1-012", Severity::Info).file(&format!("f{i:05}")));
        }
        b.finish(None)
    }

    #[test]
    fn findings_are_cut_at_the_limit_with_a_note() {
        assert_eq!(with(MAX_FINDINGS).findings.len(), MAX_FINDINGS);
        assert!(
            with(MAX_FINDINGS)
                .findings
                .iter()
                .all(|f| f.rule != "REPORT-CUT")
        );
        let r = with(MAX_FINDINGS + 3);
        assert_eq!(r.findings.len(), MAX_FINDINGS + 1);
        let cut = r.findings.last().expect("note");
        assert_eq!(cut.rule, "REPORT-CUT");
        assert_eq!(cut.args.get("more").map(String::as_str), Some("3"));
    }
}
