//! The in-memory pack the validator reads (spec 004 §2.1).

/// What an entry is. Links (symlinks, junctions, any reparse point) are
/// reported by the caller and always rejected (L1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Dir,
    Link,
}

/// One file, folder or link of the pack.
#[derive(Debug, Clone)]
pub struct Entry {
    /// Relative to the pack root, `/`-separated, as the caller found it.
    pub path: String,
    pub kind: EntryKind,
    /// File content; empty for folders and links.
    pub bytes: Vec<u8>,
}

/// A whole pack as the caller read it.
#[derive(Debug, Clone, Default)]
pub struct PackTree {
    pub entries: Vec<Entry>,
}

impl PackTree {
    /// The file at `path`, if there is one.
    #[must_use]
    pub fn file(&self, path: &str) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|e| e.kind == EntryKind::File && e.path == path)
    }

    /// Whether `path` is a folder: listed as one, or the parent of an entry.
    #[must_use]
    pub fn is_dir(&self, path: &str) -> bool {
        let prefix = format!("{path}/");
        self.entries
            .iter()
            .any(|e| (e.kind == EntryKind::Dir && e.path == path) || e.path.starts_with(&prefix))
            && self.file(path).is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(path: &str, kind: EntryKind) -> Entry {
        Entry {
            path: path.to_owned(),
            kind,
            bytes: Vec::new(),
        }
    }

    #[test]
    fn folders_are_listed_or_implied() {
        let t = PackTree {
            entries: vec![
                e("a", EntryKind::Dir),
                e("b/c.txt", EntryKind::File),
                e("f", EntryKind::File),
                e("ab", EntryKind::Dir),
                e("l", EntryKind::Link),
            ],
        };
        assert!(t.is_dir("a"), "listed");
        assert!(t.is_dir("b"), "parent of an entry");
        assert!(!t.is_dir("f"), "a file");
        assert!(!t.is_dir("x"), "absent");
        assert!(!t.is_dir("l"), "a link is not a folder");
        assert!(!t.is_dir("a/b"), "no such child");
        assert!(!t.is_dir("c"), "not a prefix match on names");
        let shadowed = PackTree {
            entries: vec![e("g", EntryKind::File), e("g/h", EntryKind::File)],
        };
        assert!(!shadowed.is_dir("g"), "a file of the same name wins");
    }
}
