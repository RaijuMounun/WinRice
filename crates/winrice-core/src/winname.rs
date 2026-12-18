//! Windows name rules, shared by the engine, the validator and (M4) the
//! extractor, so they agree on what a valid name is and when two names are
//! the same (architecture review finding 5, ADR 0009 note of 2026-12-18).
//! Pure: no system access; builds and tests on Linux.

mod upcase_table;

/// Folds a name for case-insensitive comparison the way NTFS and the
/// registry do: each UTF-16 unit is mapped through Windows' own upcase table
/// (generated from `RtlUpcaseUnicodeChar`, see `tools/upcase`).
///
/// Rust's `to_uppercase` is not that table. It is the full Unicode mapping
/// (`ß` becomes `SS`), and even its one-to-one part differs from Windows in
/// about 250 characters: Windows leaves the Turkish dotless `ı` alone, so
/// `ı.txt` and `I.txt` are two files there. Units outside the table, and
/// characters outside the Basic Multilingual Plane, are kept as they are.
///
/// A volume keeps the table of the Windows that formatted it; tables of
/// current Windows versions agree on everything names use in practice.
#[must_use]
pub fn fold_case(s: &str) -> String {
    s.chars()
        .map(|c| {
            let Ok(unit) = u16::try_from(u32::from(c)) else {
                return c;
            };
            match upcase_table::UPCASE.binary_search_by_key(&unit, |&(from, _)| from) {
                Ok(i) => char::from_u32(u32::from(upcase_table::UPCASE[i].1)).unwrap_or(c),
                Err(_) => c,
            }
        })
        .collect()
}

/// Why one path segment is not a valid Windows file name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameError {
    /// Empty, `.` or `..`.
    Dots,
    /// A `:`, which names an alternate data stream on NTFS.
    Stream,
    /// A control character or one of `< > " / \ | ? *`.
    Character,
    /// Ends with a dot or a space, which Windows strips.
    Trailing,
    /// Opens a device instead of a file (`CON`, `NUL.txt`, `COM¹`).
    Device,
}

impl NameError {
    /// A short stable word for reports and messages.
    #[must_use]
    pub fn reason(self) -> &'static str {
        match self {
            Self::Dots => "dots",
            Self::Stream => "stream",
            Self::Character => "character",
            Self::Trailing => "trailing",
            Self::Device => "reserved",
        }
    }
}

/// Checks one path segment (no separators expected; a `/` or `\` in it is a
/// bad character).
pub fn check_segment(segment: &str) -> Result<(), NameError> {
    if segment.is_empty() || segment == "." || segment == ".." {
        return Err(NameError::Dots);
    }
    if segment.contains(':') {
        return Err(NameError::Stream);
    }
    if segment
        .chars()
        .any(|c| c.is_control() || matches!(c, '<' | '>' | '"' | '/' | '\\' | '|' | '?' | '*'))
    {
        return Err(NameError::Character);
    }
    if segment.ends_with(['.', ' ']) {
        return Err(NameError::Trailing);
    }
    if is_device_name(segment) {
        return Err(NameError::Device);
    }
    Ok(())
}

/// Windows device names, with or without an extension (`NUL.txt` too):
/// `CON`, `PRN`, `AUX`, `NUL`, `CONIN$`, `CONOUT$`, `COM0`–`COM9`,
/// `LPT0`–`LPT9` and the superscript forms `COM¹`–`COM³`, `LPT¹`–`LPT³`.
#[must_use]
pub fn is_device_name(segment: &str) -> bool {
    let stem = segment.split('.').next().unwrap_or("").trim_end();
    let upper = stem.to_uppercase();
    if matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    let mut chars = upper.chars();
    let head: String = chars.by_ref().take(3).collect();
    let tail: Vec<char> = chars.collect();
    (head == "COM" || head == "LPT")
        && tail.len() == 1
        && matches!(tail[0], '0'..='9' | '¹' | '²' | '³')
}

/// Whether a segment has the shape of an 8.3 short name (`WINRIC~1`,
/// `DOCUM~12.TXT`). Windows resolves such an alias to a long name, so a
/// text comparison of paths could be walked around with one.
#[must_use]
pub fn is_short_name(segment: &str) -> bool {
    let (base, ext) = segment.rsplit_once('.').unwrap_or((segment, ""));
    let Some((_, digits)) = base.rsplit_once('~') else {
        return false;
    };
    base.len() <= 8
        && ext.len() <= 3
        && !ext.contains('~')
        && !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_case_is_one_to_one_like_windows() {
        assert_eq!(fold_case("Config.yaml"), "CONFIG.YAML");
        assert_eq!(fold_case("ı"), "ı", "Windows leaves dotless i alone");
        assert_eq!(fold_case("i"), "I");
        assert_eq!(fold_case("ß"), "ß", "no simple uppercase: kept");
        assert_ne!(fold_case("straße"), fold_case("STRASSE"));
        assert_eq!(fold_case("ﬁ"), "ﬁ");
        assert_eq!(fold_case("𐐨"), "𐐨", "outside the BMP: kept");
        assert_eq!(fold_case("ä"), "Ä");
        assert!(
            upcase_table::UPCASE.windows(2).all(|w| w[0].0 < w[1].0),
            "sorted for the binary search"
        );
    }

    #[test]
    fn reasons_are_stable_words() {
        let all = [
            (NameError::Dots, "dots"),
            (NameError::Stream, "stream"),
            (NameError::Character, "character"),
            (NameError::Trailing, "trailing"),
            (NameError::Device, "reserved"),
        ];
        for (e, word) in all {
            assert_eq!(e.reason(), word);
        }
    }

    #[test]
    fn device_names() {
        for n in [
            "CON", "nul.txt", "COM0", "COM1", "lpt9.png", "COM¹", "aux .css", "CONIN$",
        ] {
            assert!(is_device_name(n), "{n}");
        }
        for n in ["CONSOLE", "COM10", "nulls.txt", "config.yaml", "COM"] {
            assert!(!is_device_name(n), "{n}");
        }
    }

    #[test]
    fn segments() {
        assert_eq!(check_segment("config.yaml"), Ok(()));
        assert_eq!(check_segment(".."), Err(NameError::Dots));
        assert_eq!(check_segment("a.png:hidden"), Err(NameError::Stream));
        assert_eq!(check_segment("a|b"), Err(NameError::Character));
        assert_eq!(check_segment("a\u{7}"), Err(NameError::Character));
        assert_eq!(check_segment("b.png."), Err(NameError::Trailing));
        assert_eq!(check_segment("CON.png"), Err(NameError::Device));
    }

    #[test]
    fn short_names() {
        assert!(is_short_name("WINRIC~1"));
        assert!(is_short_name("DOCUM~12.TXT"));
        assert!(!is_short_name("a~b"));
        assert!(!is_short_name("name~1.longext"));
        assert!(!is_short_name("release~2024.zip"));
    }
}
