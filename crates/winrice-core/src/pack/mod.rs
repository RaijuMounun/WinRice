//! The validator: reads a pack offline and says exactly what would be
//! installed (spec 004). Pure: no system access, builds on Linux for fuzzing
//! (ADR 0009). The caller reads the pack folder and hands over a [`PackTree`].
//!
//! Built step by step in M2; [`RULES`] lists the rules implemented so far, and
//! the fixture tests fail if one of them has no fixture (spec 004 §10.4).

mod files;
mod json;
mod manifest;
mod report;
mod tree;
mod yaml;

pub use files::MAX_FILE_BYTES;
pub use manifest::{Component, Manifest, Tool};
pub use report::{ComponentReport, Finding, PackVerdict, Report, Severity, Verdict};
pub use tree::{Entry, EntryKind, PackTree};

/// What ships with WinRice and changes only with a WinRice release
/// (spec 004 §2.1).
#[derive(Debug, Clone)]
pub struct Context {
    /// The one YASB version this WinRice release supports (ADR 0004).
    pub yasb_pin: semver::Version,
    /// Fonts a component may ask for (spec 001 §4).
    pub fonts: Vec<String>,
}

impl Context {
    /// The context of this WinRice release.
    ///
    /// The font list is a stand-in until M3's tool catalogue pins each font's
    /// download (ADR 0004 §1); the names are the ones the gallery uses most.
    #[must_use]
    pub fn current() -> Self {
        Self {
            yasb_pin: semver::Version::new(2, 0, 9),
            fonts: [
                "JetBrainsMono Nerd Font",
                "JetBrainsMono Nerd Font Propo",
                "JetBrainsMono Nerd Font Mono",
                "CaskaydiaCove Nerd Font",
                "CaskaydiaCove Nerd Font Propo",
                "CaskaydiaCove Nerd Font Mono",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
        }
    }
}

/// Rule ids implemented so far, in spec order (spec 004 §5).
pub const RULES: &[&str] = &[
    "MF-001", "MF-002", "MF-003", "MF-004", "MF-005", "MF-006", "MF-007", "MF-008", "MF-009",
    "MF-010", "MF-011", "MF-012", "L1-001", "L1-002", "L1-003", "L1-004", "L1-005", "L1-006",
    "L1-007", "L1-008", "L1-009", "L1-011", "L1-012", "L2-001", "L2-002", "L2-003", "L2-004",
    "L2-005", "L2-006", "L2-007", "L2-008", "L2-009", "L2-010", "L2-011", "L2-012", "L2-013",
    "L2-014",
];

/// Validates a pack tree (spec 004 §2.3: manifest first, then the layers).
#[must_use]
pub fn validate(tree: &PackTree, ctx: &Context) -> Report {
    let mut out = report::Builder::default();
    let manifest = manifest::check(tree, ctx, &mut out);
    if let Some(m) = &manifest {
        files::check(tree, m, &mut out);
        let _configs = yaml::check(tree, m, &mut out); // L3 reads these (M2 step 4)
    }
    out.finish(manifest.as_ref())
}
