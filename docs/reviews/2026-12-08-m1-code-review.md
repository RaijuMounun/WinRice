# M1 code review: transactions, recovery, history, CLI (2026-12-08)

## Scope and method

- **Range:** `git diff 4fdf575..HEAD -- crates` (HEAD = 743af66): `engine/{observe,lock,step,txn,recovery,history}.rs`, the `db.rs`/`store.rs`/`sys` changes (`hold`, fake faults), and `winrice-cli` (`main.rs`, `desired.rs`, `crash.rs`), plus their tests. Older code was read only where the new code depends on it (`Roots::resolve`, `win32` replace/registry).
- **Checked against:** spec 003 (§4–§12), ADR 0009, and the 2026-12-07/08 entries in `docs/decisions.md`.
- **Angles:** line-by-line logic; crash and failure between any two calls (journal, disk, database order); spec conformance; caller/callee contracts; the CLI's safety guards; test gaps.
- **Verification:** every finding was re-read against the code. Findings 1, 2, 3, 4 and 5 were also reproduced:
  - 1 and 2 with throwaway tests on the fake, run in a scratch copy of `winrice-core` (the repository was not changed);
  - 3, 4 and 5 by running the built `winrice.exe` against scratch folders only. No real profile folder and no registry key was used.
- **Verdicts:** *confirmed* = reproduced, or certain from the code; *plausible* = the code path is certain but the trigger depends on Windows behaviour or on rare conditions.

Severity: **critical** = can lose or corrupt user data or break the undo promise; **important** = wrong behaviour a user can hit; **minor** = small bug, unclear code or a test gap.

Summary: 1 critical, 5 important, 11 minor (the last one groups the test gaps).

---

## 1. Recovery deletes the replace backup, then records a half-done replace as the user deleting the file

- **Severity:** critical
- **Verdict:** confirmed (reproduced on the fake). The trigger is plausible on real Windows (see below).
- **Where:** `crates/winrice-core/src/engine/txn.rs:316` (`clean_all` before the undo loop), `txn.rs:331-352` (conflict path), `crates/winrice-core/src/engine/step.rs:121-125` (`clean_temps` deletes `.old`), `step.rs:213-215`.
- **What goes wrong:** `ReplaceFileW` is not atomic. It renames the target to the backup name and then renames the replacement into place (error 1177 exists because of that window). If the process dies between those two renames (killed, power loss), the disk holds:
  - no target;
  - the old content at `.<name>.wr-<txn>-<idx>.old`;
  - the new content still at `.tmp`.

  At the next start, `roll_back` first calls `clean_all`, which deletes both the `.tmp` and the `.old`. Only then does it read the resource. It finds `Absent`, which is neither `before` nor `after`, so it treats that as a user conflict. The result:
  - the file stays deleted;
  - its "kept changes" drift generation records `Absent` as the user's choice;
  - recovery reports a clean `RolledBack`.

  The original content survives only in the store (`first_seen`, the older generation), so a later restore can bring it back. Until then the file is gone, and history says the user deleted it.
- **Second way to reach it, in-process:** in `write_file`, when `replace` returns `ReplaceIncomplete` and `restore_before` then fails (for example `write_new` of the rescue file gets access denied), the step returns that error. The file is absent and its old content sits at `.old`. The rollback that follows reaches the same state.
- **Reproduction:**
  1. Inject `ReplaceIncomplete` on `CONFIG.YAML` and crash `AfterEffect` at the apply's replace call.
  2. Restart and run `recover`.
  3. Result: `RolledBack { drift_seq: Some(1) }`, and `config.yaml` is still absent.

  The spec (§4: "rollback restores the target from the store") and the acceptance criterion (§12: "leaves the system equal to the before-state") are both violated.
- **Suggested fix:** in `undo` (or before `clean_all`), handle a `WriteFile` step whose `before` is `File(a)` and whose resource reads `Absent`:
  - if the forward or undo `.old` exists and hashes to `a`, move it back (or write `a` from the store, as `restore_before` does);
  - then treat the step as being at `before`.

  Run `clean_all` only after that check, or have it skip backups whose content is a step's `before` while the target is missing. Add the fake test described above to the level 2 suite: crash `AfterEffect` combined with a `ReplaceIncomplete` fault at every replace call.

- **Resolution (fixed 2026-12-08):** `step::repair_half_replace` runs for every step before `roll_back` deletes any temp file. A `WriteFile` step whose target is missing while a backup holds the old content (the forward backup holds `before`, the undo backup holds `after`) gets `before` written back from the store. A file the user deleted leaves no such backup and stays deleted. A failure there sets `needs_repair` like any failed undo. Test: `a_crash_in_a_half_done_replace_is_recoverable` crashes at every call, with the replace half-done in the forward pass and in the undo pass; it failed with this exact symptom before the fix. Not changed: `resolve --keep-as-is` still deletes the backups without this repair, because it promises to change nothing on the system; the old content stays in the store.

## 2. Rollback and recovery judge steps that never ran, which records spurious "kept changes" or "needs repair"

- **Severity:** important
- **Verdict:** confirmed (reproduced on the fake)
- **Where:** `crates/winrice-core/src/engine/txn.rs:319-367` (loops over all steps), `txn.rs:375-377` (`record_first_seen` for kept keys)
- **What goes wrong:** spec §7 says recovery inspects each `done` step and the first `todo` step. `roll_back` instead reads every step, including `todo` steps after the one that was in flight, whose resources WinRice never touched in this transaction. Two outcomes are wrong:
  - **(a) Spurious kept change.** A user edit to such a resource is classed as a conflict. It is recorded in a "kept changes" drift generation, and `first_seen` gets the plan-time `before`. A later `rollback pristine` then writes that old content over the user's edit to a file WinRice never changed.

    Reproduction:
    1. Crash at the apply's first `create_dir`.
    2. Edit `gone.css`, which belongs to step 5 (`delete_file`, still `todo`).
    3. Run `recover`. Result: `drift_seq: Some(1)`, and step 5's reason reads "kept the current content … expected absent".
    4. `plan_restore(None)` now contains `write_file gone.css <user edit> -> <old content>`.
  - **(b) Spurious needs repair.** If a never-run step's file is held open by another program at start-up, `read_state` returns `SharingViolation`, which is not a conflict. `roll_back` then sets `needs_repair` and blocks everything, over a file WinRice never wrote.

  The failed-apply path (`apply` → `roll_back`) has the same problem, though the window there is short.
- **Suggested fix:** skip steps after the first `todo` one. The steps whose effect may exist are those with status `done`, plus the first `todo` (status is written after each step, so later ones cannot have run). Only those should be checked, undone or kept.

- **Resolution (fixed 2026-12-08):** `roll_back` now looks only at the steps that may have run: the `done` ones and the first `todo` one. Later steps are neither repaired, undone nor kept; only their temp names are still cleaned, which deletes nothing of the user's. Test: `rollback_ignores_steps_that_never_ran` crashes at every point before the `gone.css` step, then edits `gone.css` (or holds it open) and checks the rollback finishes with no kept-changes point and leaves the edit alone; it failed with the reported symptom before the fix.

## 3. Resource keys can address WinRice's own state: database, store, lock

- **Severity:** important
- **Verdict:** confirmed (reproduced with the CLI in a scratch folder)
- **Where:** `crates/winrice-cli/src/desired.rs:54` (any key is accepted apart from the registry check), `crates/winrice-core/src/engine/resource.rs:59,84` (`{State}` resolves to the whole state folder), spec 003 §9
- **What goes wrong:** a desired file may list `file:{State}\store\55\559a…` or `file:{State}\winrice.db`. The same happens if `--root` overlaps `--state-dir` and a `{RoamingAppData}\…` key points into it. Reproduction:
  1. A desired file with `"absent": true` for a referenced blob and for `winrice.db`.
  2. `plan` accepts it, and even reads `winrice.db` into the store.
  3. `apply` deletes the blob. Deleting the database then fails, and the rollback cannot write the blob back, because the blob is its own source. Result: `needs_repair`.
  4. `doctor` now reports `559a…: not found`: a restore point can no longer be rebuilt.

  In M1 this needs a hand-written desired file. Spec 005's pack adapter will produce `{State}` keys (packs live under `<state>`), so the engine itself should refuse this, not only the CLI.
- **Suggested fix:** narrow the `{State}` root to the pack area (for example `<state>\packs`) in `Roots`/`ResourceKey`. Refuse any key that resolves to `winrice.db*`, `store`, `lock`, `plans` or `logs`. In the CLI, refuse a `--root` that contains `--state-dir` or lies inside it.

- **Resolution (fixed 2026-12-08):** `Roots::resolve` refuses any path inside the state folder except `<state>\packs`, compared by path and case-insensitively, so `{State}\winrice.db` and a `{LocalAppData}` key that leads into the state folder are both refused before planning, in the engine rather than only in the CLI. Spec 003 section 9 now says so. Tests: `resolve_refuses_winrice_own_state` (tokens, overlapping roots, case) and the CLI guard test (`plan` refuses `{State}\winrice.db` and `{State}\store`; it accepted them before the fix). The `--root` overlap check in the CLI is part of finding 4.

## 4. The CLI's state-folder guard is textual and case-sensitive

- **Severity:** important
- **Verdict:** confirmed for case and `\\?\`. Plausible for junctions and 8.3 short names.
- **Where:** `crates/winrice-cli/src/main.rs:123-146` (`check_test_paths`), `main.rs:265-277`
- **What goes wrong:** `std::path::absolute` plus `Path::starts_with` compares components byte-for-byte. Both runs below used a fake `LOCALAPPDATA`:
  - `--state-dir <LOCALAPPDATA>\IO.GITHUB.RAIJUMOUNUN.WINRICE` (other case) was accepted (exit 0) and created the state there;
  - `--state-dir \\?\<LOCALAPPDATA>\io.github.raijumounun.winrice` was accepted too (the verbatim prefix differs from `C:`).

  Not tested, but the same weakness applies:
  - a junction or 8.3 short name (`IO6B2~1.WIN`) gets through as well;
  - so does a `--root` whose `Profile`/`RoamingAppData`/`LocalAppData` subfolder is a junction to the real folder, because `create_dir_all` accepts an existing junction and `Roots::resolve` trusts the known folder itself.

  The same case and prefix gaps apply to the "contains the real USERPROFILE/APPDATA/LOCALAPPDATA" check. In practice that one is mostly harmless, because the CLI appends its own subfolder names.

  There is also a mismatch with the 2026-12-08 decision. The decision says the CLI refuses a folder *inside* the real profile folders; the code only refuses one that *contains* them. It can't refuse "inside", because temp folders live in `LOCALAPPDATA`.
- **Suggested fix:**
  - Create the folders, then canonicalize `--state-dir`, `--root` and the three root subfolders, and the real folders too, via `GetFinalPathNameByHandleW` (this resolves junctions, short names and `\\?\`).
  - Compare with `sys::fold_case`.
  - Refuse if any root folder is a reparse point.
  - Fix the decision text ("contains", not "inside").
  - Add guard tests for case, `\\?\` and junction variants.

- **Resolution (fixed 2026-12-08):** `check_test_paths` now resolves every folder (`--root`, its three root folders, `--state-dir`, and the real folders) with `std::fs::canonicalize`, which uses `GetFinalPathNameByHandleW`, so junctions, 8.3 names and `\\?\` prefixes are resolved. A folder that doesn't exist yet is resolved through its deepest existing ancestor, so nothing is created before the check. Paths are compared with `sys::fold_case` by whole components. It also refuses root folders that overlap the state folder. The decision text now says "is or contains". Test: `the_guard_sees_through_case_prefixes_and_junctions` (fake profile variables for the child process: other case, `\\?\`, a subfolder of the real state, a `Profile` junction to the profile, overlaps); it failed on the case variant with the old guard. 8.3 names are covered by the same canonicalization but not tested (short names may be disabled on the volume).

## 5. An apply records only the listed keys; earlier managed files are left behind, and restoring the active point changes the system

- **Severity:** important
- **Verdict:** confirmed (reproduced with the CLI in a scratch folder)
- **Where:** `crates/winrice-cli/src/main.rs:329-340` (target = the desired file only), `crates/winrice-core/src/engine/txn.rs:554-567` (`commit` records `target` as the whole generation), spec 003 §2 ("a complete snapshot of … every managed resource")
- **What goes wrong:** reproduction:
  1. Apply desired 1 `{dir t, file t\a.txt}`, which becomes generation 1.
  2. Apply desired 2 `{dir t, file t\b.txt}`, which becomes generation 2. Both `a.txt` and `b.txt` are now on disk.
  3. Generation 2 does not list `a.txt`, so:
     - the drift check no longer watches it;
     - `rollback 2` (the active point) plans `delete_file a.txt`.

  A generation is therefore not a snapshot of what is on disk. Restoring "the point I am on" is not a no-op, and a switch between two desired states leaves residue (the zero-residue promise).
- **Suggested fix:** make the apply target complete. Recommended: the engine (or the CLI) builds it as the `first_seen` state of every previously managed key, overlaid with the desired entries, which is what `restore_target(None)` does. An apply then removes what it no longer lists, and the generation matches the disk. If "leave unlisted things alone" is the wanted meaning instead, then overlay the active entries, so the generation still lists them. Either way, record the choice in `decisions.md` and add a two-applies test.

- **Resolution (fixed 2026-12-08):** the recommended option. `history::apply_target` overlays the desired entries on the first-seen state of every managed key, and the CLI's `plan` uses it, so an apply removes what it no longer lists and the generation matches the disk. Recorded in `decisions.md`. Test: `an_apply_removes_what_the_new_desired_state_drops` (two applies, the second drops a file; restoring the active point is then an empty plan).

## 6. "As before WinRice" becomes unreachable once a folder or key WinRice created holds anything else

- **Severity:** important
- **Verdict:** confirmed (from the code; it is the spec's own rule applied as written)
- **Where:** `crates/winrice-core/src/engine/plan.rs` (`build`, `Step::between`: a first-seen `Absent` dir/key becomes `RemoveDir`/`DeleteRegKey`), `crates/winrice-core/src/sys/win32.rs:297-299` and `:524-551` (remove only when empty), `crates/winrice-core/src/engine/observe.rs:52-60,118-120` (a folder or key is just `Dir`/`RegKey`, so drift never sees its contents)
- **What goes wrong:** WinRice creates `{RoamingAppData}\yasb` (first seen `Absent`). YASB, or the user, later writes its own files there (logs, a cache, a widget's data). `rollback pristine`, or a restore to any point before the folder was created, plans `remove_dir`. That step fails with `NotEmpty`, so the whole restore is rolled back (exit 3), every time. The user cannot go back to "as before WinRice", and nothing tells them which foreign files are in the way. The same applies to a registry key that gains foreign values. No data is lost, but the core "go back" promise fails for an ordinary YASB setup.
- **Suggested fix:** decide the rule (spec 003 §4 and §7) and record it. One option: at plan time, a `RemoveDir`/`DeleteRegKey` whose folder or key holds unmanaged entries becomes "keep and report", and the folder stays as residue owned by the user. Then show this in the plan, so the user sees it before applying. Add a test: create a folder, add a foreign file, restore pristine.

- **Resolution (fixed 2026-12-08, user decision "keep and report"):** at plan time `observe::keep_occupied` lists every folder or key the plan would remove; if it holds anything the plan doesn't remove too, the removal is dropped, the target keeps its current state, and the plan reports it with its foreign entries. Needed a new `Registry::list_key`. Spec 003 section 4 and `decisions.md` record the rule. Test: `a_folder_with_foreign_files_is_kept_and_reported` (a WinRice-created folder with a user file and a key with a foreign value; "as before WinRice" restores the rest, keeps both, and removes them once they are empty).

## 7. A backup that can't be deleted after a verified write fails the step and rolls back the whole apply

- **Severity:** minor
- **Verdict:** confirmed (from the code)
- **Where:** `crates/winrice-core/src/engine/step.rs:99-103`
- **What goes wrong:** after `replace` and the verify succeed, `remove_if_present(backup)?` turns a sharing violation that lasts the 10 s retry budget into a step error. A virus scanner opening the fresh `.old` would do it. `apply` then rolls back a change that was applied correctly. Spec §6 and §7 put leftover temp files in the app ledger instead.
- **Suggested fix:** on failure, record the backup in the app ledger (as `clean_all` does) and report the step as done.

- **Resolution (fixed 2026-12-08):** a failure to delete the backup after a verified write no longer fails the step; the backup is deleted with the transaction's other temp files after the commit, or goes into the app ledger and is deleted at a later start. Test: `a_held_backup_does_not_undo_a_good_write` (it rolled back before the fix).

## 8. `restore_before` uses the forward pass's backup name, even during an undo

- **Severity:** minor
- **Verdict:** confirmed (from the code)
- **Where:** `crates/winrice-core/src/engine/step.rs:239-245`
- **What goes wrong:** in an undo pass, the replace used the `-<idx>u` names, so the old content is at `-<idx>u.old`. `restore_before` passes that path as the "unused" backup and deletes `-<idx>.old` instead. The real backup is left behind (`clean_all` removes it later), and the rescue reuses the undo temp name. The code doesn't match its comment, and the outcome depends on a later cleanup.
- **Suggested fix:** pass `pass` into `restore_before`, and take the backup to delete from that pass's names.

- **Resolution (fixed 2026-12-08):** `restore_before` takes the pass whose replace stopped halfway and deletes that pass's backup; `repair_half_replace` passes the pass whose backup it matched. Test: `a_half_done_undo_replace_leaves_no_backup` (the undo's `.old` was left before the fix).

## 9. An unreadable or foreign resource in a "kept changes" point is recorded with the step's `after`

- **Severity:** minor
- **Verdict:** confirmed (from the code)
- **Where:** `crates/winrice-core/src/engine/txn.rs:342`
- **What goes wrong:** when the conflicting resource can't be read (still held open, or a folder now sits where the file was), the drift generation records `js.step.after`, WinRice's content, with `tracked = false`. Restoring that point later writes `after` there, even though it may never have been on disk. "Keep things as they are" uses the last known state (the active generation's, or `before`), as spec §7 says. The two paths disagree.
- **Suggested fix:** use the active generation's state for the key, else `before`, as `keep_as_is` does.

- **Resolution (fixed 2026-12-08):** an unreadable or foreign resource in a kept-changes point is recorded with the active generation's state for it, else the step's `before`, as "keep things as they are" does. Test: `an_unreadable_kept_change_records_the_last_known_state` (a folder where the file was; it recorded WinRice's content before the fix).

## 10. If recovery fails with an error, every CLI command fails, including `resolve --keep-as-is`

- **Severity:** minor
- **Verdict:** plausible
- **Where:** `crates/winrice-cli/src/main.rs:300`, `crates/winrice-core/src/engine/recovery.rs:49-53,175-177`, `crates/winrice-core/src/engine/txn.rs:335`
- **What goes wrong:** `recover` returns `Err`, not `needs_repair`, in these cases:
  - a `store.put` fails in the conflict path (disk full);
  - an `app_ledger` row is malformed;
  - a database error occurs.

  The journal stays `pending`, `retries` is not counted, and since the CLI runs `recover` before every command, `resolve --keep-as-is` is never reached. The last-resort exit can't be used in exactly the situation it exists for.
- **Suggested fix:** if recovery fails, record the failure (count the retry, set `needs_repair` with the error), and let `status` and `resolve --keep-as-is` continue. Skip ledger rows that can't be parsed (log them) instead of failing.

- **Resolution (fixed 2026-12-08):** when `roll_back` fails with an error that no step reported, `recover` now sets `needs_repair` (reason on the newest step still done, prefixed "rollback failed") and counts the attempt, instead of returning the error; the CLI then reaches `status` and `resolve --keep-as-is`. A ledger row that can't be parsed is skipped instead of failing every start. Tests: `a_recovery_error_needs_repair_and_keep_as_is_still_works` (a full disk while saving the user's content) and `a_bad_ledger_row_is_skipped`; both failed before the fix. A database that can't be written at all still fails the start: there is nowhere to record anything.

## 11. File changes are not flushed before the database commit

- **Severity:** minor
- **Verdict:** plausible
- **Where:** `crates/winrice-core/src/engine/txn.rs:130-135,568-572` (database written with `synchronous=FULL`), `crates/winrice-core/src/sys/win32.rs` (`ReplaceFileW`, `DeleteFileW`, `RemoveDirectory`: no write-through or flush; only `move_into_place` uses `MOVEFILE_WRITE_THROUGH`)
- **What goes wrong:** after a power loss, the NTFS metadata log can lose a rename or delete that the database already records as `done` or committed. Nothing is lost: the old content wins. But the next drift check records it as "manual changes" the user never made, and the apply silently disappears from the user's view. The same can happen to the file side of a rollback.
- **Suggested fix:** before the commit transaction, flush the folders touched (`FlushFileBuffers` on a directory handle opened with backup semantics). Or document this as accepted, and label the resulting drift accordingly.

- **Resolution (fixed 2026-12-08):** new `Fs::flush_dir` (Win32: the folder opened for writing with backup semantics, then `FlushFileBuffers`) and `Registry::flush` (`RegFlushKey(HKEY_CURRENT_USER)`). `commit` and `roll_back` flush the parent folder of every step's resource, and HKCU if a registry step ran, before their database transaction. Errors other than a crash are ignored. Spec 003 section 4 says so. Tests: contract tests on the fake and the real system, `a_commit_flushes_what_it_touched_first`, and the crash tests, which now also crash at each flush. A real power loss is not tested.

## 12. CLI exit codes after the journal is written

- **Severity:** minor
- **Verdict:** confirmed (from the code)
- **Where:** `crates/winrice-cli/src/main.rs:387-399,403-404`
- **What goes wrong:**
  - An `Err` from `txn::apply` after the journal is written (a database error while marking a step, an error inside `roll_back`) exits 1, "error or refused". The system is then half-applied, with a pending journal, and a script can't tell this from "nothing changed".
  - A `prune` failure after a successful commit also exits 1, though the change was applied.
- **Suggested fix:** after the journal exists, map an unexpected error to exit 4 (or a new code), and say that recovery runs at the next start. Report a prune failure as a warning, keeping exit 0.

- **Resolution (fixed 2026-12-08):** an error from `txn::apply` while a transaction is open exits 4 with "interrupted, recovery runs at the next start"; a prune failure after a commit is reported as a warning (`prune_error` in `--json`) with exit 0. Not covered by a test: both need a database error mid-apply, which the CLI tests can't inject.

## 13. Saved plans: the id covers only the steps, and their content can be pruned

- **Severity:** minor
- **Verdict:** confirmed (from the code)
- **Where:** `crates/winrice-cli/src/main.rs:176-197`, `crates/winrice-core/src/engine/history.rs:240-269`
- **What goes wrong:**
  - The plan hash, and so the id, is computed from the steps only. Two desired files that differ only in keys already in their target state get the same id, and the second `plan` overwrites the first's saved target. All empty plans share one id. `apply` then records the managed set of whichever was saved last.
  - Also, `prune` (run after every commit) doesn't count saved plans. The content a pending `plan` put into the store can be deleted, and the later `apply` then fails with "content … is not in the store".
- **Suggested fix:** include the target snapshot in the id (or hash it into the plan hash), and either re-read `from` files at `apply` or refuse stale plans clearly. Optionally keep the blobs of saved plans during pruning.

- **Resolution (fixed 2026-12-08):** the plan id is the hash of the whole saved plan (kind, target generation, plan hash and target), and a commit deletes every saved plan, so a stale plan can neither run with another's target nor point at pruned content. Test: `plan_ids_cover_the_target_and_a_commit_drops_other_plans` (same steps, different targets, different ids; the second plan is refused after the first commits). It failed on the shared id before the fix.

## 14. Registry symbolic links under the test key are followed

- **Severity:** minor
- **Verdict:** plausible
- **Where:** `crates/winrice-core/src/sys/win32.rs:437-443` (`RegOpenKeyExW` without `REG_OPTION_OPEN_LINK`), `crates/winrice-cli/src/desired.rs:55-65`
- **What goes wrong:** the CLI guard checks the key's text only. A key under `HKCU\Software\WinRice-Test` that is a registry symbolic link (`REG_LINK`, which a standard user can create inside HKCU) redirects reads and writes to another HKCU key. Files get reparse-point checks; the registry has none.
- **Suggested fix:** open each key level with `REG_OPTION_OPEN_LINK` and refuse a link, like file reparse points (spec 003 §4). Low priority until packs can name registry keys.

- **Not fixed now (deferred, 2026-12-08):** as the review says, low priority until packs can name registry keys; in M1 only `HKCU\Software\WinRice-Test` is reachable. Recorded as an open item in `decisions.md` for spec 005 (tool adapter), to refuse registry links like file reparse points.

## 15. `resolve --keep-as-is` first retries the rollback

- **Severity:** minor
- **Verdict:** confirmed (from the code)
- **Where:** `crates/winrice-cli/src/main.rs:300,549`
- **What goes wrong:** start-up recovery runs before every command, so `resolve --keep-as-is` first re-runs the rollback (counting a retry). If the blocking file was freed in the meantime, it undoes more steps, or everything, before "keeping". That follows spec §7's start-up order, but not §12's "changes nothing on the system" as a user reads it. The engine-level test checks `keep_as_is` alone.
- **Suggested fix:** for `resolve --keep-as-is`, skip the start-up rollback (still clean ledger temps). Or state in spec 003 §11 that a retry always comes first.

- **Resolution (fixed 2026-12-08):** `resolve --keep-as-is` no longer runs the start-up rollback; it only retries deleting leftover temp files (`recovery::retry_ledger_temps`, now public) and then keeps things as they are. Spec 003 section 11 says so. Not covered by a CLI test: reaching "needs repair" through the CLI needs a file held open past the 10-second retry budget; the engine path is covered by the `keep_as_is` tests.

## 16. "Needs repair" details list kept conflicts and stale reasons as pending

- **Severity:** minor
- **Verdict:** confirmed (from the code)
- **Where:** `crates/winrice-core/src/engine/recovery.rs:81-87`, `crates/winrice-core/src/engine/txn.rs:322-328,344-351`
- **What goes wrong:**
  - `repair_info` returns every step with a non-null `reason`. That includes the "kept the current content" steps, which are not pending.
  - A step whose earlier failure reason was stored, but which later reads `before` while its status is `todo`, keeps its stale reason, because the update only runs for `changed || done`.

  `status` then shows the user items that need no repair.
- **Suggested fix:** store kept conflicts with a distinct marker (or a status), filter them out in `repair_info`, and clear `reason` whenever a step is found at `before`.

- **Resolution (fixed 2026-12-08):** `repair_info` leaves out steps whose reason starts with the kept-content marker (`txn::KEPT_REASON`). A step found at `before` always has its reason cleared; a done step becomes `undone`, and the step that was cut off stays `todo`, so on a retry the steps after it still count as never run (finding 2). Found while testing: a rollback that would remove a folder or key WinRice created, but which now holds a kept user file, failed with `NotEmpty` and needed repair forever; that undo is now a kept change too, the rollback side of the finding 6 decision. Test: `needs_repair_lists_only_what_needs_repair` (it listed the kept theme before the fix; the retry now finishes, keeps the folder with the user's file, and leaves no stale reason).

## 17. Test gaps

- **Severity:** minor
- **Verdict:** confirmed
- **(a)** No test crashes in the middle of a replace. The fake can model it: a `ReplaceIncomplete` fault together with an `AfterEffect` crash at the same call (finding 1). `a_crash_at_any_call_is_recoverable` only crashes at call boundaries of a successful replace.
- **(b)** No test edits, or holds open, a resource of a `todo` step that never ran before recovery (finding 2).
- **(c)** No test applies two different desired states one after the other, or restores the active point (finding 5).
- **(d)** No test restores pristine past a folder or key that gained foreign content (finding 6).
- **(e)** The CLI guard test (`crates/winrice-cli/tests/cli.rs:203-221`) covers only `--root = USERPROFILE` and one foreign registry key. It does not cover the state-dir variants (case, `\\?\`, junction), `{State}` keys, or root/state overlap (findings 3, 4).
- **(f)** Two gaps in `a_killed_apply_is_recovered_at_the_next_start` (`cli.rs:227-266`):
  - after a rollback it checks only the `Mode` value with `reg query /v`, which also fails when the key itself was left behind, so a leftover empty `Cli-crashN` key would pass;
  - in the "not rolled back" branch it accepts any tree, as long as `config.yaml` has the new content, and never compares the full target or the registry.
- **(g)** Plausible flake: the CLI tests list the shared `regkey:HKCU\Software\WinRice-Test` as a managed key (`cli.rs:33`). On a machine where it doesn't exist yet, its first-seen state is `Absent`, so a pristine rollback plans to delete it. That fails while a parallel test still has a subkey there.
- **(h)** The real-system crash test (`--crash-after`) only crashes `apply`. There is no real-system crash during recovery or during a restore. The `Crashing` wrapper also only crashes *after* a call; that limit is worth a comment in `crash.rs`.
- **Resolution (2026-12-08):**
  - (a)–(e) are covered by the tests added with findings 1, 2, 5, 6, 3 and 4.
  - (f) The CLI crash test now checks that the test key itself is gone after a rollback or a crash before the journal, and compares a crash after the commit with the full tree of a finished apply and the registry value.
  - (g) Every CLI test creates `HKCU\Software\WinRice-Test` first, so its first-seen state is "present" and no test plans to delete it. Finding 6 also keeps it when it holds other tests' keys.
  - (h) For every tenth crash point the CLI crash test also kills recovery at every call in turn until a start gets through, then checks the same end state. `crash.rs` says that it only aborts after a call returns.
