# ADR 0010: Persistence and core libraries

Status: Accepted (2026-12-04); YAML parser changed 2026-12-07 (decision 2, after M0 spike 5). Proposed (2026-12-04), written after the pre-production review (finding I21, with parts of C1 and I4).

## Context
The review found decisions that block the first milestone: how the journal, generations and index are stored on disk, which YAML library parses untrusted packs, how CSS is tokenized, how IPC types reach TypeScript, and logging. ADR 0003 needs atomic, durable commits of several records at once (a journal step and its "done" mark, a generation and its index rows). Spec 001 §6 needs a YAML parser that shows anchors, aliases, merge keys and tags so they can be refused (C1). `serde_yaml` is archived (2024-03-25) and hides these details.

## Options
- **State storage:** (a) plain files with a hand-written fsync and rename protocol; (b) SQLite through `rusqlite`, which gives atomic multi-row transactions.
- **YAML:** (a) a serde-based loader (hides anchors and tags); (b) an event-level parser such as `saphyr-parser` (YAML 1.2, emits parse events), with WinRice building its own typed tree.
- **CSS:** (a) regex checks; (b) a real CSS tokenizer (the `cssparser` crate) after replicating YASB's preprocessing.
- **IPC types:** (a) hand-written TypeScript types; (b) generated from Rust (`tauri-specta`).

## Decision
1. **SQLite** (`rusqlite`, bundled SQLite, `journal_mode=WAL`, `synchronous=FULL`) holds the journal, generations, the index of store blobs, the app ledger and settings, in `<state>\winrice.db`. Store blobs and pack files stay plain files under `<state>\store`, named by SHA-256: a blob is written and flushed before the database row that refers to it commits, so a crash can leave an unused blob (removed by pruning) but never a row without its blob. The schema has a version number (ADR 0003 §11).
2. **YAML:** an event-level parser: **`libyaml-safer`** (a safe Rust port of libyaml, MIT). The first choice, `saphyr-parser`, was replaced on 2026-12-07 after M0 spike 5 (`docs/research/2026-12-04-m0-spikes.md` §5): it refused 67 of YASB's 73 gallery themes, while `libyaml-safer` reads all 73 with values identical to PyYAML, YASB's own parser.
   - **Surrogate pairs:** most YASB themes write Nerd Font icons as UTF-16 surrogate-pair escapes in double-quoted strings (`"\uDB81\uDF17"`), which the YAML spec doesn't allow and PyYAML accepts. WinRice decodes a high-surrogate escape followed by a low-surrogate escape as one character and refuses a lone half. This lives in the parser's escape decoder: a small patch to `libyaml-safer`, offered upstream as an option, and a patched dependency until it is merged.
   - **Depth:** `libyaml-safer` has no nesting limit of its own, so WinRice's tree builder caps the depth.
   - **Duplicate keys:** the parser doesn't report them (PyYAML silently keeps the last one), so the tree builder refuses them.
   - WinRice builds a typed tree and refuses any anchor, alias, merge key (`<<`), tag or non-string mapping key. Plain scalars are typed with the YAML 1.1 rules PyYAML uses (YASB's parser), so `on` is a boolean as YASB would read it. The installed `config.yaml` is WinRice's own canonical output with every string quoted (spec 001 §6).
   - **Schema check (L3), added 2026-12-15 (spec 004):** the tree is validated against YASB's own `schema.json` with a JSON Schema crate (for example `jsonschema`), not with typed Rust models generated from the schema. The typed tree is converted to JSON for the check. **Changed 2026-12-23 (user, spec 004 §5.5):** checked by WinRice's own walker for the keywords the pinned `schema.json` uses, on the typed tree directly, instead of a crate; still not typed Rust models.
3. **CSS:** WinRice first applies YASB's preprocessing in YASB's order (comment stripping including its `//` rule, then the rest, research §6), then tokenizes with `cssparser` and writes out only accepted tokens (spec 001 §6 L5).
4. **IPC types** are generated from the Rust command definitions (`tauri-specta`) if it has a stable release for Tauri 2 when UI work starts; otherwise hand-written, with the IPC contract test of ADR 0009 level 8 checking both sides.
5. **Logging:** `tracing`, written to `<state>\logs` with size-capped rotation (privacy decision, 2026-12-03); the exact writer crate is chosen in implementation.
6. **Elevation** is decided in ADR 0004 §4 (`ShellExecuteExW` with `runas`, a windowless entry point, `msiexec`).

## Consequences
- Atomic commits come from SQLite instead of a hand-written fsync protocol, which removes a whole class of crash bugs; crash tests (ADR 0009 level 2) still cover the blob-then-row order.
- A bundled SQLite adds to the installer size (expected around 1 MB, measured with the first build against the 15 MB budget of ADR 0006).
- Owning the YAML tree and the CSS output means WinRice never installs bytes it didn't check.

## Revisit when
`libyaml-safer` or `cssparser` can't express a case the fixtures need, `libyaml-safer` stops being maintained (the patch can then move to a fork), or the state grows past what one SQLite file handles comfortably.
