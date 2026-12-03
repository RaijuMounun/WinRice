# ADR 0003: Transactions and generations

Status: Accepted (2026-12-03)

## Context
The core value is that applying, switching and removing themes never breaks anything and leaves zero residue (decisions, 2026-12-02). Changes span files, directories, per-user registry values, fonts, the wallpaper, the running state of YASB and tool installs. WinRice runs unelevated; tool installs need one elevated step (ADR 0004). Windows has no usable multi-resource transaction: Transactional NTFS is still flagged by Microsoft as a deprecation candidate. Approved behaviour: append-only generation history, content-addressed storage, manual edits captured as a generation on the next run.

## Options
- **Copy-and-overwrite with backups** (what YASB's own theme manager and the Linux shell installers do): simple, but files created by an apply are never removed and a crash leaves a mix.
- **Snapshot the whole config directory per apply:** simple rollback for files, but no answer for registry, fonts, wallpaper or tools, and large.
- **Typed operations with inverses and a write-ahead journal** (chosen): every kind of change is explicit and reversible, crash recovery is possible, residue is countable.

## Decision
1. **Typed operations, each with a recorded inverse:** `CreateDirectory`, `CreateFile`, `WriteFile` (before-hash, after-hash), `DeleteFile`, `CreateRegistryKey` / `DeleteRegistryKey`, `SetRegistryValue` (previous value and type, or "absent"; HKCU only), `InstallFont`, `SetWallpaper` (previous image and fit per monitor), `StopTool` / `StartTool` (and whether it was running before), `InstallTool` / `ChangeToolVersion` / `UninstallTool`. A pack cannot introduce a new kind.
2. **Write-ahead journal.** The full plan is written and flushed before the first system change, with every before-image and after-image already in the store, and every temp file name WinRice will create. Each step is marked done after its result is re-checked, so replaying a step is idempotent. The elevated step (tool install or version change) runs first, before any user file changes, so a declined UAC prompt aborts with nothing changed.
3. **Recovery.** On start, an unfinished journal is completed or rolled back. Inverses are compare-and-swap: an inverse only acts if the current state still equals the step's after-state. If recovery cannot finish (UAC declined during recovery, a file locked beyond the retry budget, MSI busy or needing a reboot), WinRice enters a visible **needs repair** state that names what is pending, blocks new applies, and offers retry. The guarantee is: never silently half-applied; either consistent, or clearly reported with a way to finish.
4. **Content-addressed store** (`%LOCALAPPDATA%\WinRice\store`, SHA-256): holds before-images and **after-images of every file WinRice writes** (the installed config differs from the pack: commands stripped, paths and templates rendered), so any retained generation can be rebuilt without the network. Pack folders (`packs\<pack>@<commit>`) stay while a retained generation uses them.
5. **Generations** are append-only and ordered by a monotonic sequence number (never the clock). Rollback to N appends a new generation equal to N. Pruning is by reachability from retained generations; it never removes the active generation, the previous one, or the **baseline** (the state before WinRice first touched a slot, needed to empty a slot).
6. **File replacement.** Write a temp file in the target's directory, `FlushFileBuffers`, then call `MoveFileExW(MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)` directly (Rust `std::fs::rename` does not pass `WRITE_THROUGH`). Reparse points (symlinks, junctions, as dotfile managers use) are detected and refused with a clear message instead of being silently replaced. File ACLs of replaced files are preserved (or the replacement is done with `ReplaceFileW`, decided in implementation with tests). On sharing violations (antivirus, indexer) retry with backoff for a bounded time, then fail the step.
7. **YASB lifecycle.** Before changing YASB files: `yasbc stop`, then confirm no `yasb.exe` is running for the user (its watcher and autostart can relaunch it). After the last step, start YASB only if it was running before. Config is always written before YASB's first start, so its first-run wizard (fonts, autostart) never runs behind WinRice's back.
8. **Drift detection** before every apply **and** rollback, for everything WinRice tracks: files, registry values, wallpaper (YASB's wallpaper widget changes it), fonts and the tool version (`yasbc update` can change it). Drift is recorded as a "manual changes" generation and shown to the user, so nothing they did is lost and inverses don't overwrite it.
9. **Concurrency and resources.** Single instance (a second launch hands its arguments to the first) plus an exclusive lock on the state directory. A disk-space precheck before applying. Fonts still in use at removal are queued and removed on the next run.
10. **Monitors.** Wallpaper is recorded per monitor ID. If monitors change between apply and rollback, the previous image is restored to the monitors that still exist and to the "all monitors" setting otherwise.
11. **State format is versioned** and migrated on upgrade.

## Consequences
- Rollback is exact for everything WinRice touched, including files and directories that did not exist before (the scaffold could not do this).
- Every operation kind needs tests for apply, inverse, compare-and-swap refusal, and crash at every step k (abort after k, restart, check recovery).
- Store size grows with after-images; config files are KBs, so this stays small. Pruning keeps it bounded.
- `write_atomically` from the scaffold is the starting point for item 6, extended with flush, reparse-point checks, retry and failure-path tests.

## Revisit when
A supported tool needs machine-wide or elevated changes beyond its installer, or Windows offers a supported transaction API.
