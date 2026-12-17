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
