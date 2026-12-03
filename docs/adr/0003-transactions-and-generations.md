# ADR 0003: Transactions and generations

Status: Proposed (2026-12-03)

## Context
The core value is that applying, switching and removing themes never breaks anything and leaves zero residue (decisions, 2026-12-02). Changes span several files plus registry values, a scheduled task, fonts, the wallpaper and tool installs. Windows has no usable multi-resource transaction: Transactional NTFS is still flagged by Microsoft as a deprecation candidate. Approved behaviour: append-only generation history, whole-file content-addressed storage, manual edits captured as a generation on the next run.

## Decision
1. **Typed operations with inverses.** Every change is an operation of a known kind, each with a recorded inverse: `WriteFile` (before-hash, after-hash), `CreateFile`, `DeleteFile`, `SetRegistryValue` (previous value or "absent"), `CreateScheduledTask`, `InstallFont`, `SetWallpaper` (previous path and fit per monitor), `InstallTool` / `ChangeToolVersion`. No pack can introduce a new kind.
2. **Write-ahead journal.** The full plan, with every before-image saved to the store, is written and flushed before the first system change. Each step is marked done as it completes. On start, an unfinished journal is either completed or rolled back; the system is never left half-applied.
3. **Content-addressed store.** Before-images are stored once per SHA-256 in `%LOCALAPPDATA%\WinRice\store`. Pack assets are not stored (re-fetchable from the pinned commit).
4. **Append-only generations.** Each apply or rollback appends a generation; rollback to N appends a new generation equal to N. Old generations are pruned by count and age; pruning never removes the active or the previous generation.
5. **File replacement.** Write to a temp file in the same directory, flush (`FlushFileBuffers`), then `MoveFileExW(MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)` (what Rust `std::fs::rename` calls first). On sharing violations (antivirus, indexer, YASB still running) retry with backoff for a bounded time, then fail the transaction cleanly. YASB is stopped before its files change (`yasbc stop`, wait for exit).
6. **Drift detection.** Before applying, WinRice compares current files with the active generation's after-hashes. A mismatch means the user edited something; WinRice records a "manual changes" generation first and tells the user, so nothing they wrote is lost.
7. **State format is versioned** and migrated on upgrade.

## Consequences
- Rollback is exact for everything WinRice touched, including files that did not exist before (the scaffold could not do this).
- Every operation kind needs apply, inverse, and failure tests at each step (crash simulation by aborting after step k and checking recovery).
- `write_atomically` from the scaffold is the starting point for step 5, extended with flush, retry and failure-path tests.
