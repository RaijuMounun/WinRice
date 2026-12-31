//! The validation report (spec 004 §2.2).

use super::manifest::Manifest;
use super::plan::Plan;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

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
    /// What needs consent (spec 004 §6.1), ids `cmd-<n>` in key-path order.
    pub commands: Vec<Command>,
    /// SHA-256 over the commands without line numbers (spec 004 §6.1);
    /// `None` when there are none.
    pub commands_digest: Option<String>,
    /// Widget instances that lose something without commands (spec 004 §6.2).
    pub widgets_losing: Vec<Losing>,
    /// The canonical outputs (spec 004 §7); `None` for a rejected component
    /// or one with no YASB config.
    pub outputs: Option<Outputs>,
    /// See [`CssProcessed`]; whenever the file's own L5 checks found no
    /// error, even if the output's self-check then refuses it.
    #[doc(hidden)]
    #[serde(skip)]
    pub css_processed: Option<CssProcessed>,
    /// Install plan data (spec 004 §9); `None` for a rejected component.
    pub plan: Option<Plan>,
}

/// The text WinRice reads a `styles.css` as, before the L5-013 removals,
/// and the removed byte ranges in it: what YASB 2.0.9's `CSSProcessor`
/// must give for the same file (with `#RRGGBBAA`, `-qproperty-` and
/// `url()` left as written), and where it must still leave a `var(`
/// (spec 004 §5.7.1). For the harness only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CssProcessed {
    pub text: String,
    pub removed: Vec<(usize, usize)>,
}

/// WinRice's canonical files for one component, as templates whose
/// `${COMPONENT…}` placeholders spec 005 fills (spec 004 §7.4).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Outputs {
    /// `config.yaml` with commands.
    pub config_with: String,
    /// The tree `config_with` was written from, as JSON: what PyYAML must
    /// read it as (guarantee 3, spec 004 §7.3). For the harness only.
    #[doc(hidden)]
    #[serde(skip)]
    pub model_with: serde_json::Value,
    /// The same for `config_without`.
    #[doc(hidden)]
    #[serde(skip)]
    pub model_without: serde_json::Value,
    /// `config.yaml` without commands (identical when there are none).
    pub config_without: String,
    /// `styles.css`, the same for both variants (spec 004 §7.2); `None`
    /// when the component has none.
    pub styles: Option<String>,
}

/// What a command-list entry does (spec 004 §6.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Starts a process or shell.
    Command,
    /// Opens a URL, file or protocol.
    Open,
    /// A destructive or window verb, or one the widget doesn't have.
    Action,
    /// A default-deny widget (network, credentials, privacy).
    Widget,
    /// A file the widget reads and writes.
    File,
}

/// What the without-commands output does with an entry (spec 004 §6.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Effect {
    CallbackNeutralized,
    BindingRemoved,
    ItemRemoved,
    KeyRemoved,
    WidgetRemoved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    Normal,
    High,
}

/// One command-list entry (spec 004 §6.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Command {
    pub id: String,
    pub kind: Kind,
    /// `click-left`, `hotkey <keys>`, `tray-menu`, …
    pub trigger: String,
    /// Widget instance name and type; `None` for root keys.
    pub widget: Option<String>,
    pub widget_type: Option<String>,
    pub path: String,
    pub line: u32,
    pub column: u32,
    /// As YASB would see it, with non-printing and bidirectional
    /// characters shown as `\u{…}`.
    pub raw: String,
    pub risk: Risk,
    /// The high-risk patterns matched; empty for `normal`.
    pub patterns: Vec<&'static str>,
    pub effect: Effect,
    /// For `widget-removed`: the lists of bars and groupers it was taken
    /// out of (spec 004 §6.1).
    pub removed_from: Vec<String>,
}

/// A widget instance that loses something without commands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Losing {
    pub widget: String,
    pub widget_type: String,
    pub effects: Vec<Effect>,
}

/// What L4 and stripping found for one component.
#[derive(Debug, Clone, Default)]
pub struct Commands {
    pub list: Vec<Command>,
    pub digest: Option<String>,
    pub losing: Vec<Losing>,
    /// The without-commands output fails L3 (L3-005).
    pub consent_only: bool,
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
    /// Per component id.
    pub commands: BTreeMap<String, Commands>,
    /// Canonical outputs per component id.
    pub outputs: BTreeMap<String, Outputs>,
    /// Canonical `styles.css` per component id.
    pub styles: BTreeMap<String, String>,
    /// See [`CssProcessed`], per component id.
    pub processed: BTreeMap<String, CssProcessed>,
    /// Components rejected by an error that isn't listed (past a layer's
    /// cap, spec 004 §5.7).
    pub rejected: BTreeSet<String>,
    /// Plan data per component id, filled in by `finish`.
    pub plans: BTreeMap<String, Plan>,
}

impl Builder {
    pub fn push(&mut self, f: Finding) {
        self.findings.push(f);
    }

    /// Rejects a component whose error isn't among the findings.
    pub fn reject(&mut self, component: &str) {
        self.rejected.insert(component.to_owned());
    }

    pub(super) fn has_error(&self, component: Option<&str>) -> bool {
        component.is_some_and(|c| self.rejected.contains(c))
            || self
                .findings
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
                .map(|c| {
                    let cmds = self.commands.remove(&c.id).unwrap_or_default();
                    let verdict = if self.has_error(Some(&c.id)) {
                        Verdict::Rejected
                    } else if cmds.list.is_empty() {
                        Verdict::Ok
                    } else if cmds.consent_only {
                        Verdict::ConsentOnly
                    } else {
                        Verdict::Consent
                    };
                    let outputs = if verdict == Verdict::Rejected {
                        None
                    } else {
                        self.outputs.remove(&c.id).map(|mut o| {
                            o.styles = self.styles.remove(&c.id);
                            o
                        })
                    };
                    let plan = self
                        .plans
                        .remove(&c.id)
                        .filter(|_| verdict != Verdict::Rejected);
                    let plan = plan.map(|mut p| {
                        let mine: Vec<&Finding> = self
                            .findings
                            .iter()
                            .filter(|f| f.component.as_deref() == Some(c.id.as_str()))
                            .collect();
                        super::plan::finish(&mut p, outputs.as_ref(), &mine);
                        p
                    });
                    ComponentReport {
                        id: c.id.clone(),
                        slot: c.slot.clone(),
                        verdict,
                        commands: cmds.list,
                        commands_digest: cmds.digest,
                        widgets_losing: cmds.losing,
                        css_processed: self.processed.remove(&c.id),
                        outputs,
                        plan,
                    }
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
