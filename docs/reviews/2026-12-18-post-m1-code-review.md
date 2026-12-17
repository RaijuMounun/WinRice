# Post-M1 code review: review fixes, CLI, VM tooling (2026-12-18)

## Scope and method

- **Range:** `git diff 7c49ad4..HEAD` (HEAD = 005e481) for `crates/winrice-core/src/engine/{txn,step,recovery,observe,history,resource}.rs`, `sys.rs`, `sys/{fake,win32}.rs`, `crates/winrice-cli/src/{main,desired,crash}.rs` and `crates/winrice-cli/tests`. This covers the fixes for the 2026-12-08 findings, which had never been reviewed. Every touched function was read whole: `roll_back`, `undo`, `commit`, `flush_touched`, `needs_repair`/`stop_rollback`, `step::run`, `write_file`, `repair_half_replace`, `restore_before`, `recover`, `keep_as_is`, `retry_ledger_temps`, `keep_occupied`/`foreign_entries`, `apply_target`/`plan_to`, `Roots::resolve`/`is_own_state`, `flush_dir`, `list_key`/`enum_names`, and the whole CLI `app` module.
- **Test tooling run with admin rights:** `tools/vm/{New-TestVm,Prepare-TestVm,Invoke-VmScenario}.ps1`, the `tools/sandbox` diff (`Run-Scenario.ps1`, `Snapshot.ps1`, `allowlist-windows.txt`, `scenarios/m1-cli*.ps1`), `.github/workflows/ci.yml`, `deny.toml`, `.cargo/config.toml`. `tools/vm/out/` was not opened.
- **Checked against:** spec 003, ADR 0003, ADR 0009, and `docs/decisions.md` from 2026-12-07 onward.
- **Angles:** for every hunk, which input, state, crash point or platform makes it wrong; where the guarantee of a replaced line is re-established; every caller of a changed function; a crash between any two calls (journal, disk, database). For the scripts: destructive commands, host vs VM target, credentials in logs or the repo, errors that are swallowed, quoting.
- **Verification:** finding 1 was reproduced with a throwaway test on the fake system, added to `recovery_tests.rs` and then removed with `git checkout` (the repository is unchanged apart from this report). Finding 4 was checked by creating a folder with the state folder's name in the scratchpad and listing its 8.3 name (`IOGITH~1.WIN`); the folder was then deleted. The `bcdboot /s` use in `New-TestVm.ps1` was checked against Microsoft's BCDBoot documentation.
- **Verdicts:** *confirmed* = reproduced, or certain from the code; *plausible* = the code path is certain but the trigger depends on Windows behaviour or rare conditions.

Summary: 1 high, 0 medium, 4 low.

---

## 1. Start-up cleanup deletes the backup that proves a replace was cut in half; the user's file stays deleted

- **Severity:** high
- **Verdict:** confirmed (reproduced on the fake). The trigger is plausible on real Windows: it needs a held backup plus a crash in a short window.
- **Where:** `crates/winrice-core/src/engine/recovery.rs:49` (`retry_ledger_temps` runs before `txn::roll_back`), `recovery.rs:172-200`, `crates/winrice-core/src/engine/txn.rs:328-336` (`repair_half_replace` needs the backups), `crates/winrice-core/src/engine/step.rs:100-109` (a held backup is now left behind). The CLI's `resolve --keep-as-is` path calls `retry_ledger_temps` the same way (`crates/winrice-cli/src/main.rs:407`), but keep-as-is promises no repair, so only `recover` is a bug.
- **What goes wrong:** the fix for 2026-12-08 finding 1 repairs a half-done replace in `roll_back` before any temp file is deleted. But `recover` deletes the temp files listed in the app ledger first, and the ledger can list the open transaction's own temp files. So the backup that is the only evidence is deleted before the repair looks for it. `roll_back` then reads the target as `Absent`, treats it as the user's deletion, keeps it, and records a "kept changes" point saying so. This is exactly the symptom of the 2026-12-08 critical finding, reached another way.
- **Trigger:**
  1. An apply replaces `config.yaml` (step k). A virus scanner holds the forward backup `.config.yaml.wr-<txn>-<k>.old`, so `step::run` leaves it (new since review finding 7).
  2. A later step fails, and the rollback starts. Its first `clean_all` still can't delete the held backup, so it adds `temp:<txn>:<k>` to the app ledger.
  3. The undo of step k calls `ReplaceFileW`, which stops between its two renames (process killed, power loss): the target is missing and `after` sits at the undo backup `...-<k>u.old`.
  4. Next start: `retry_ledger_temps` runs `clean_temps(<txn>, k)`, which deletes both backups and both temp files. Then `roll_back` finds no backup, so no repair. `config.yaml` stays deleted, and history records that as the user's choice.

  The same happens without a crash if the undo's replace returns `ReplaceIncomplete` and its `restore_before` also fails (needs repair). The next start then deletes the undo backup before the retry.
- **Reproduction:** World fixture. Forward backup of `config.yaml` held after its first write (`inject_after(..., SharingViolation, 1, None)`). The `Run|YASB` value fails once, so the apply rolls back. The second replace of `config.yaml` is half-done and crashes `AfterEffect`. Then restart and clear faults:
  - `txn::roll_back` called directly: `Done { drift_seq: None }`, `config.yaml` = `"old config"` (correct);
  - `recovery::recover`: `RolledBack { drift_seq: Some(1) }`, `config.yaml` absent (bug).
- **Proposed fix:** in `retry_ledger_temps`, skip ledger rows whose transaction is still open (`pending` or `needs_repair`). `roll_back`'s own `clean_all` deletes them after the repair has run. Or run the ledger cleanup after `roll_back` in `recover`. Add the reproduction above as a level 2 test that goes through `recover`. The existing `a_crash_in_a_half_done_replace_is_recoverable` calls `roll_back` directly and can't see this.

## 2. A changed resource the rollback can't read blocks with "needs repair" instead of being kept

- **Severity:** low
- **Verdict:** confirmed from the code; the trigger is rare.
- **Where:** `crates/winrice-core/src/engine/txn.rs:485-496` (`undo` turns only `Foreign` into a conflict), `txn.rs:385`.
- **What goes wrong:** spec 003 §7 (as clarified on 2026-12-07) says a conflict never blocks: the user's version is kept. `undo` treats `EngineError::Foreign` as a conflict, but not the other ways a resource the user changed can be unreadable:
  - `TooLarge`: the user replaced a managed file with one over 16 MB;
  - `Sys(LinkRefused)`: the user turned a folder on the way into a junction (for example a dotfiles setup that links `%APPDATA%\yasb` elsewhere).

  Both errors fall through to `needs_repair`. A retry hits the same error every time, so the block holds until the user picks "keep things as they are". The conflict branch already handles an unreadable resource: it records it untracked with its last known state.
- **Trigger:** a crash or a failed apply, then one of the two changes above before the rollback runs.
- **Proposed fix:** in `undo`, map `TooLarge` and `Sys(LinkRefused)` from `read_state` to `Conflict`, as `Foreign` is mapped. Test: crash an apply, put a 17 MB file at a written path, recover, and expect `RolledBack` with a kept, untracked entry.

## 3. A leftover forward backup makes rollback undo the user's deletion of the file

- **Severity:** low
- **Verdict:** plausible (the path is certain; the trigger needs a held backup and a user deleting the file in the window)
- **Where:** `crates/winrice-core/src/engine/step.rs:256-276` (`repair_half_replace`), with `step.rs:100-109`.
- **What goes wrong:** `repair_half_replace` takes "target missing and the forward backup holds `before`" as proof that a replace was cut in half. Since review finding 7, a forward backup can also survive a replace that finished: `run` leaves it when a scanner holds it. If the user then deletes the file before the rollback runs (between a crash and the next start), the repair writes `before` back. Spec §7 says a resource that is neither `before` nor `after` is the user's change and is kept. Here the user's deletion is silently undone, with no "kept changes" record.
- **Trigger:** step k replaces the file and is marked done, but its `.old` is still held. A later step fails or the process dies. The user deletes the file. Then the rollback or recovery runs.
- **Proposed fix:** only accept the forward backup as evidence for the step that may have been cut off: the first `todo` step, or a step whose undo backup is also present. A `done` step's forward replace finished by definition, so a missing target there is a conflict.

## 4. The "own state" guard compares text, so an 8.3 short name reaches the database

- **Severity:** low (latent: nothing in M1 can reach it, see below)
- **Verdict:** confirmed from the code. 8.3 names are generated on this PC's `C:`: a folder named `io.github.raijumounun.winrice` got `IOGITH~1.WIN`.
- **Where:** `crates/winrice-core/src/engine/resource.rs:111-126` (`is_own_state`), called from `Roots::resolve` (`resource.rs:85`).
- **What goes wrong:** spec 003 §9 refuses any path into WinRice's database, store, lock, plans or logs, "whatever token or root leads there". `is_own_state` compares the joined text with the state folder's text, after case folding only. In production `{LocalAppData}` contains the state folder. So `file:{LocalAppData}\IOGITH~1.WIN\winrice.db` passes the text check, and `resolve` accepts it (a short name isn't a link). Windows then opens the real database, and a plan could overwrite or delete it, which is the outcome of 2026-12-08 finding 3. The CLI fix for finding 4 compares resolved paths for this reason. The engine check doesn't.
- **Why latent:** in M1 only the CLI builds keys, and its roots and state folder are checked not to overlap by resolved path. This becomes reachable when packs or the adapter (spec 005) can name `{LocalAppData}` paths.
- **Proposed fix:** compare the resolved path. Before the check, expand each existing folder on the way with `GetLongPathNameW`, or compare `GetFinalPathNameByHandleW` of the deepest existing ancestor. Or refuse path parts that are 8.3 aliases (a `~` followed by digits, in an 8.3-shaped name). Note it under spec 005 with open item 9.

## 5. The VM runner loses the scenario log on failure and exits 0 when residue is found

- **Severity:** low (test tooling)
- **Verdict:** confirmed from the code for the exit code; plausible for the lost log (it depends on how Windows PowerShell passes on a remote `throw` with `$ErrorActionPreference = 'Stop'`).
- **Where:** `tools/vm/Invoke-VmScenario.ps1:52-63`, `tools/sandbox/Run-Scenario.ps1`, `tools/sandbox/scenarios/m1-cli.ps1:8`.
- **What goes wrong:**
  - `m1-cli.ps1` throws at the first failed check and says the log goes to `C:\results\m1-cli.log`. The throw ends `Run-Scenario.ps1`, and the error stops `Invoke-VmScenario.ps1` before `Copy-Item -FromSession`. The `finally` turns the VM off, and the next run restores the checkpoint, so the log of the failed run is gone.
  - When `Compare-Snapshot.ps1` finds residue (`exit 1`), `Run-Scenario.ps1` only writes `exit=1` into `done.txt`. `Invoke-VmScenario.ps1` prints it and still ends with success. A script or agent that only checks the exit code reads a dirty run as clean.
- **Proposed fix:** run the scenario inside `try`/`finally` in `Run-Scenario.ps1`, so the after-snapshot and `done.txt` are always written. In `Invoke-VmScenario.ps1`, copy `C:\results` back in the `finally` before `Stop-VM`. End with `exit 1` when `done.txt` isn't `exit=0`.

---

## Checked and fine

- **`roll_back` only judges the steps that may have run** (first `todo` inclusive). Statuses after partial rollbacks, retries and in-process failures all keep the first `todo` at the step that was cut off.
- **`restore_before` with the undo pass:** the rescue file and the undo backup share names, but the target is absent, so `replace` is a plain move and doesn't touch the backup. The backup of the right pass is deleted afterwards.
- **`undo`'s `NotEmpty` → kept:** only for `RemoveDir` and `DeleteRegKey` inverses. The folder is recorded with its current state, and its first-seen state stays `Absent` (`INSERT OR IGNORE`), so a later restore removes it.
- **`flush_touched`:** it runs before the database commit in both `commit` and `roll_back`, and only `Crashed` is passed on (best effort, spec §4). `flush_dir` opens the folder itself and doesn't follow a reparse point. The contract test covers both the fake and Win32.
- **`recover` → `stop_rollback`:** every non-crash error becomes `needs_repair` with a counted retry. A bad ledger row is skipped. `repair_info` hides kept conflicts by prefix.
- **`keep_occupied`:** the fixed-point loop keeps the parents of kept folders. Children are matched case-insensitively through `ResourceKey`. A name that doesn't parse counts as foreign, which is the safe side. Missing folders and keys give no foreign entries.
- **`list_key` (Win32):** the buffer grows to 32,768 units for value names over 255 characters. Other errors are returned, not swallowed.
- **CLI:**
  - `check_test_paths` resolves junctions, 8.3 names and `\\?\` before anything is created.
  - The registry restriction to `HKCU\Software\WinRice-Test` is checked on every desired key.
  - `apply` rebuilds the plan and checks the hash.
  - Exit 4 after the journal is written. A prune failure only warns.
  - Saved plans are deleted on commit. Plan ids are hex-checked before they are used as file names.
- **`crash.rs`:** every new trait method is counted. Taking the lock isn't counted, as documented.
- **CLI tests:** they use temp folders and per-test subkeys under `HKCU\Software\WinRice-Test`, deleted on drop. No real profile path is used.
- **`New-TestVm.ps1`:**
  - Disk commands target only the disk number of the VHD it just mounted.
  - It refuses to overwrite an existing VM or VHD.
  - `bcdboot ... /s <efi> /f UEFI` doesn't add a firmware entry on the host (Microsoft's BCDBoot docs: with `/s`, no NVRAM entry is created).
  - The password stays in git-ignored `tools/vm/out/` and is only printed as a path.
- **`Prepare-TestVm.ps1` / `Invoke-VmScenario.ps1`:**
  - Every HKLM change and every `Remove-Item` runs inside the VM over PowerShell Direct, never on the host.
  - Credentials aren't logged.
  - The VM is turned off in `finally`.
- **Allowlist additions:** each pattern is anchored to a Windows or Edge/OneDrive folder that WinRice never writes. None covers the test roots, the test key or the state folder.
- **CI:** actions are pinned by commit SHA, `permissions: contents: read`, and the crash-feature tests run. **`deny.toml`:** it denies unknown registries and git sources, yanked crates and wildcards. Only the Windows target graph is checked, so Linux-only dependencies of the `core-linux` job aren't licence-checked. That job builds tests only and ships nothing. **`.cargo/config.toml`:** the static CRT applies to the MSVC target only.
