//! The state database (spec 003 §5.1, ADR 0010): SQLite in WAL mode with
//! `synchronous=FULL`, so a committed transaction survives a power loss.

use super::{EngineError, EngineResult};
pub use rusqlite::Connection;
use rusqlite::OptionalExtension;
use std::path::Path;

/// The schema this version writes. A newer one is refused, never modified.
pub const SCHEMA_VERSION: i64 = 1;

/// Schema version 1. `STRICT` tables reject values of the wrong type.
/// `AUTOINCREMENT` makes sure a generation or transaction number is never
/// reused, even after the newest one is deleted (spec 003 §5.1).
const SCHEMA_V1: &str = "
CREATE TABLE meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE generations (
    seq        INTEGER PRIMARY KEY AUTOINCREMENT,
    kind       TEXT    NOT NULL CHECK (kind IN ('baseline', 'apply', 'restore', 'drift', 'remove')),
    label_key  TEXT    NOT NULL,
    label_args TEXT    NOT NULL DEFAULT '{}',
    created_at INTEGER NOT NULL,
    pinned     INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1))
) STRICT;

CREATE TABLE generation_entries (
    seq          INTEGER NOT NULL REFERENCES generations (seq) ON DELETE CASCADE,
    resource_key TEXT    NOT NULL,
    state        TEXT    NOT NULL,
    tracked      INTEGER NOT NULL DEFAULT 1 CHECK (tracked IN (0, 1)),
    PRIMARY KEY (seq, resource_key)
) STRICT, WITHOUT ROWID;

CREATE TABLE active (
    id  INTEGER PRIMARY KEY CHECK (id = 1),
    seq INTEGER NOT NULL REFERENCES generations (seq)
) STRICT;

CREATE TABLE journal (
    txn            INTEGER PRIMARY KEY AUTOINCREMENT,
    -- Pruning may delete a finished transaction's target generation; the
    -- journal row stays as history. An open one's target is kept (trigger below).
    target_seq     INTEGER REFERENCES generations (seq) ON DELETE SET NULL,
    gen_kind       TEXT    NOT NULL CHECK (gen_kind IN ('baseline', 'apply', 'restore', 'drift', 'remove')),
    gen_label_key  TEXT    NOT NULL,
    gen_label_args TEXT    NOT NULL DEFAULT '{}',
    plan_hash      TEXT    NOT NULL,
    status         TEXT    NOT NULL CHECK (status IN ('pending', 'committed', 'rolled_back', 'needs_repair')),
    started_at     INTEGER NOT NULL,
    retries        INTEGER NOT NULL DEFAULT 0,
    resolution     TEXT    CHECK (resolution IS NULL OR resolution = 'keep_as_is')
) STRICT;

CREATE TRIGGER keep_open_journal_target
BEFORE DELETE ON generations
WHEN EXISTS (
    SELECT 1 FROM journal
    WHERE target_seq = OLD.seq AND status IN ('pending', 'needs_repair')
)
BEGIN
    SELECT RAISE(ABORT, 'generation is the target of an open transaction');
END;

CREATE TABLE journal_steps (
    txn          INTEGER NOT NULL REFERENCES journal (txn) ON DELETE CASCADE,
    idx          INTEGER NOT NULL,
    kind         TEXT    NOT NULL,
    resource_key TEXT    NOT NULL,
    before       TEXT    NOT NULL,
    after        TEXT    NOT NULL,
    temp_name    TEXT,
    status       TEXT    NOT NULL CHECK (status IN ('todo', 'done', 'undone')),
    reason       TEXT,
    PRIMARY KEY (txn, idx)
) STRICT, WITHOUT ROWID;

-- The state each resource had before WinRice first managed it. Restoring a
-- generation puts every managed resource it doesn't list back to this state,
-- so the baseline means: as before WinRice touched anything.
CREATE TABLE first_seen (
    resource_key TEXT PRIMARY KEY,
    state        TEXT NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE blobs (
    hash     TEXT    PRIMARY KEY CHECK (length(hash) = 64),
    size     INTEGER NOT NULL,
    added_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE app_ledger (
    item TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    data TEXT NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT, WITHOUT ROWID;
";

/// Opens (and on first use creates) the state database at `path`.
pub fn open(path: &Path) -> EngineResult<Connection> {
    let conn = Connection::open(path)?;
    // WAL reports its mode back; anything else means the pragma didn't apply.
    let mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
    if !mode.eq_ignore_ascii_case("wal") {
        return Err(EngineError::BadState(format!("journal mode is {mode}")));
    }
    prepare(conn)
}

/// An in-memory database with the same schema, for tests.
pub fn open_in_memory() -> EngineResult<Connection> {
    prepare(Connection::open_in_memory()?)
}

fn prepare(mut conn: Connection) -> EngineResult<Connection> {
    conn.execute_batch(
        "PRAGMA synchronous = FULL;
         PRAGMA foreign_keys = ON;",
    )?;
    migrate(&mut conn)?;
    Ok(conn)
}

/// The schema version in the database, or `None` for an empty database.
pub fn schema_version(conn: &Connection) -> EngineResult<Option<i64>> {
    let has_meta: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'meta')",
        [],
        |r| r.get(0),
    )?;
    if !has_meta {
        return Ok(None);
    }
    let v: Option<String> = conn
        .query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    match v {
        None => Err(EngineError::BadState("schema version missing".into())),
        Some(v) => v
            .parse()
            .map(Some)
            .map_err(|_| EngineError::BadState(format!("schema version {v:?}"))),
    }
}

fn migrate(conn: &mut Connection) -> EngineResult<()> {
    match schema_version(conn)? {
        Some(found) => match found.cmp(&SCHEMA_VERSION) {
            std::cmp::Ordering::Equal => Ok(()),
            std::cmp::Ordering::Greater => Err(EngineError::SchemaTooNew {
                found,
                known: SCHEMA_VERSION,
            }),
            std::cmp::Ordering::Less => {
                Err(EngineError::BadState(format!("unknown schema {found}")))
            }
        },
        None => {
            // One transaction: a crash leaves either no schema or all of it.
            let tx = conn.transaction()?;
            tx.execute_batch(SCHEMA_V1)?;
            tx.execute(
                "INSERT INTO meta (key, value) VALUES ('schema_version', ?1), ('created_by_version', ?2)",
                (SCHEMA_VERSION.to_string(), crate::VERSION),
            )?;
            tx.commit()?;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_schema_once() {
        let dir = tempfile::tempdir().expect("temp");
        let path = dir.path().join("winrice.db");
        {
            let conn = open(&path).expect("create");
            assert_eq!(schema_version(&conn).expect("v"), Some(SCHEMA_VERSION));
            conn.execute(
                "INSERT INTO settings (key, value) VALUES ('retention', '30')",
                [],
            )
            .expect("insert");
        }
        let conn = open(&path).expect("reopen");
        let v: String = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'retention'",
                [],
                |r| r.get(0),
            )
            .expect("kept");
        assert_eq!(v, "30");
        let sync: i64 = conn
            .query_row("PRAGMA synchronous", [], |r| r.get(0))
            .expect("pragma");
        assert_eq!(sync, 2, "FULL");
    }

    #[test]
    fn refuses_newer_schema() {
        let dir = tempfile::tempdir().expect("temp");
        let path = dir.path().join("winrice.db");
        {
            let conn = open(&path).expect("create");
            conn.execute(
                "UPDATE meta SET value = '99' WHERE key = 'schema_version'",
                [],
            )
            .expect("bump");
        }
        assert!(matches!(
            open(&path),
            Err(EngineError::SchemaTooNew { found: 99, .. })
        ));
    }

    #[test]
    fn sequence_numbers_are_never_reused() {
        let conn = open_in_memory().expect("open");
        let add = || -> i64 {
            conn.execute(
                "INSERT INTO generations (kind, label_key, created_at) VALUES ('apply', 'x', 0)",
                [],
            )
            .expect("insert");
            conn.last_insert_rowid()
        };
        let a = add();
        let b = add();
        conn.execute("DELETE FROM generations WHERE seq = ?1", [b])
            .expect("delete newest");
        let c = add();
        assert!(a < b && b < c, "{a} {b} {c}");
    }

    #[test]
    fn constraints_hold() {
        let conn = open_in_memory().expect("open");
        assert!(
            conn.execute(
                "INSERT INTO generations (kind, label_key, created_at) VALUES ('nonsense', 'x', 0)",
                []
            )
            .is_err(),
            "kind is checked"
        );
        assert!(
            conn.execute("INSERT INTO active (id, seq) VALUES (1, 12345)", [])
                .is_err(),
            "active must point to a generation"
        );
        assert!(
            conn.execute(
                "INSERT INTO generations (kind, label_key, created_at) VALUES ('apply', 'x', 'yesterday')",
                []
            )
            .is_err(),
            "STRICT rejects the wrong type"
        );
    }

    /// Retention deletes old generations. A finished transaction that
    /// targeted one must not block that (review finding 4); an open one must.
    #[test]
    fn pruning_a_journal_target() {
        let conn = open_in_memory().expect("open");
        let generation = || -> i64 {
            conn.execute(
                "INSERT INTO generations (kind, label_key, created_at) VALUES ('apply', 'x', 0)",
                [],
            )
            .expect("generation");
            conn.last_insert_rowid()
        };
        let journal = |seq: i64, status: &str| {
            conn.execute(
                "INSERT INTO journal (target_seq, gen_kind, gen_label_key, plan_hash, status, started_at)
                 VALUES (?1, 'apply', 'x', 'h', ?2, 0)",
                rusqlite::params![seq, status],
            )
            .expect("journal");
            conn.last_insert_rowid()
        };
        let (old, open_target) = (generation(), generation());
        let done = journal(old, "committed");
        journal(open_target, "pending");

        conn.execute("DELETE FROM generations WHERE seq = ?1", [old])
            .expect("a finished transaction doesn't block pruning");
        let target: Option<i64> = conn
            .query_row(
                "SELECT target_seq FROM journal WHERE txn = ?1",
                [done],
                |r| r.get(0),
            )
            .expect("journal row kept");
        assert_eq!(target, None);

        assert!(
            conn.execute("DELETE FROM generations WHERE seq = ?1", [open_target])
                .is_err(),
            "an open transaction's target is kept"
        );
    }

    #[test]
    fn other_schema_versions_are_refused() {
        let dir = tempfile::tempdir().expect("temp");
        let path = dir.path().join("winrice.db");
        let set = |v: &str| {
            let conn = open(&path).expect("open");
            conn.execute(
                "UPDATE meta SET value = ?1 WHERE key = 'schema_version'",
                [v],
            )
            .expect("update");
        };
        set(&(SCHEMA_VERSION + 1).to_string());
        assert!(matches!(open(&path), Err(EngineError::SchemaTooNew { .. })));
        let conn = rusqlite::Connection::open(&path).expect("raw");
        conn.execute(
            "UPDATE meta SET value = '0' WHERE key = 'schema_version'",
            [],
        )
        .expect("update");
        drop(conn);
        assert!(matches!(open(&path), Err(EngineError::BadState(_))));
    }
}
