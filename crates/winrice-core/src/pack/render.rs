//! Rendering the output templates (spec 004 §7.4): each `${COMPONENT}` /
//! `${COMPONENT:<id>}` becomes a component's materialized folder, an
//! absolute path written with forward slashes. Spec 005 renders with the
//! real folders before planning, so the plan hash covers the final bytes;
//! `winrice validate --emit` renders with a stand-in (spec 004 §11).
//!
//! The templates only hold placeholders L4-025 and L4-026 checked (L4-026
//! refuses one in a map key), and `url()` targets L5-006 checked, so
//! rendering is plain substitution; the YAML header comment, which names
//! the pack as written, is left alone. What
//! it must check is the folder: YASB reads the rendered text with regexes
//! again, so a folder that holds `//` (its comment regex strips to the end
//! of the line), `/*`, a quote, a parenthesis (its `url()` regex), `$` (a
//! placeholder), `#` (its `#RRGGBBAA` regex) or a control character is
//! refused rather than written.

use super::canon;
use super::paths::PLACEHOLDER;
use super::report::Outputs;

/// Why a template could not be rendered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderError {
    /// A folder that isn't an absolute drive path YASB reads back intact.
    BadFolder(String),
    /// A component no folder was given for.
    UnknownComponent(String),
    /// Text that starts like a placeholder but isn't one.
    BadPlaceholder,
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadFolder(p) => write!(f, "folder {p:?} can't be written into a YASB config"),
            Self::UnknownComponent(id) => write!(f, "no folder for component `{id}`"),
            Self::BadPlaceholder => write!(f, "malformed placeholder"),
        }
    }
}

impl std::error::Error for RenderError {}

/// Renders a component's outputs. `folder` gives the materialized folder
/// of a component by id; `me` is the component the outputs belong to.
///
/// # Errors
/// A folder `folder` gives that can't be written, a component it has no
/// folder for, or a malformed placeholder.
pub fn render(
    outputs: &Outputs,
    me: &str,
    folder: &dyn Fn(&str) -> Option<String>,
) -> Result<Outputs, RenderError> {
    // The header comment names the pack as its author wrote it; it is
    // never rendered (PR 22 review finding 1).
    let yaml = |t: &str| {
        let (head, body) = match t.split_once('\n') {
            Some((h, b)) if h.starts_with('#') => (&t[..=h.len()], b),
            _ => ("", t),
        };
        fill(body, me, folder, |p| yaml_text(&p)).map(|b| format!("{head}{b}"))
    };
    Ok(Outputs {
        config_with: yaml(&outputs.config_with)?,
        config_without: yaml(&outputs.config_without)?,
        // The models keep their placeholders: they are the templates'.
        model_with: outputs.model_with.clone(),
        model_without: outputs.model_without.clone(),
        styles: outputs
            .styles
            .as_deref()
            .map(|t| fill(t, me, folder, |p| p))
            .transpose()?,
    })
}

/// A path inside a canonical YAML string: escaped as `canon` escapes.
fn yaml_text(path: &str) -> String {
    let q = canon::quoted(path);
    q[1..q.len() - 1].to_owned()
}

/// Replaces every placeholder in `template`; `write` turns a checked
/// folder into the text that goes in its place.
fn fill(
    template: &str,
    me: &str,
    folder: &dyn Fn(&str) -> Option<String>,
    write: impl Fn(String) -> String,
) -> Result<String, RenderError> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(i) = rest.find(PLACEHOLDER) {
        out.push_str(&rest[..i]);
        let after = &rest[i + PLACEHOLDER.len()..];
        let (id, tail) = if let Some(t) = after.strip_prefix('}') {
            (me, t)
        } else {
            let t = after.strip_prefix(':').ok_or(RenderError::BadPlaceholder)?;
            t.split_once('}').ok_or(RenderError::BadPlaceholder)?
        };
        let path = folder(id).ok_or_else(|| RenderError::UnknownComponent(id.to_owned()))?;
        out.push_str(&write(checked(&path)?));
        rest = tail;
    }
    out.push_str(rest);
    Ok(out)
}

/// The folder with forward slashes, when YASB reads it back intact.
fn checked(path: &str) -> Result<String, RenderError> {
    let p = path.replace('\\', "/");
    let b = p.as_bytes();
    // `X:/…`; `X:/` alone ends with `/`, which is refused below.
    let drive = matches!(b, [d, b':', b'/', ..] if d.is_ascii_alphabetic());
    let bad = !drive
        || p.ends_with('/')
        || p.contains("//")
        || p.contains("/*")
        || p.chars().any(|c| c.is_control() || "\"'()$#".contains(c));
    if bad {
        return Err(RenderError::BadFolder(path.to_owned()));
    }
    Ok(p)
}

/// The stand-in folder `winrice validate --emit` renders with (spec 004
/// §11).
#[must_use]
pub fn stand_in(id: &str) -> String {
    format!("C:/WinRice/packs/{id}")
}

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;
