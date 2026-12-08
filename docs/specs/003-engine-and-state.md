# Spec 003: Engine and state format (milestone M1)

Status: approved by the user, 2026-12-04.
Inputs: ADR 0003 (transactions and generations), ADR 0009 (structure and testing), ADR 0010 (SQLite, logging), `docs/milestones.md` M1.

## 1. Goal and scope

M1 builds the part of WinRice that makes the core value true: a change is either fully applied, fully rolled back, or clearly reported as "needs repair", and any restore point can be rebuilt offline.

- **In M1:** files and directories, HKCU registry keys and values, the journal, the store, generations, drift, retention, recovery, the state lock, and the CLI commands that drive them.
- **Later (spec 005, M3):** wallpaper, fonts, YASB stop/start and health check, tool install/switch/uninstall, slots and baselines as the user sees them. The model below is built so they add new operation kinds without changing the format.

## 2. The model in one paragraph

WinRice manages a set of **resources** (a file, a directory, a registry key, a registry value). A **generation** is a complete snapshot of the desired content of every managed resource, not a diff. To change the system, WinRice computes the difference between the current state and a target generation; that difference is a **plan** of typed **steps**. Applying a plan runs the steps under a write-ahead **journal**; when every step has been checked, the target generation is committed. Rolling back to generation N is the same thing with N's snapshot as the target, so it appends a new generation (ADR 0003 §5). This is the Nix home-manager model: snapshots are the truth, plans are derived.

## 3. Resources

### 3.1 Resource keys
Every managed resource has a stable key:
- `file:{RoamingAppData}\yasb\config.yaml`, `dir:{LocalAppData}\<bundle id>\packs\…`
- `regkey:HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, `regval:HKCU\…\Run|YASB`

Paths are stored with a **known-folder token** first (`{Profile}`, `{RoamingAppData}`, `{LocalAppData}`, `{State}`), resolved through `SHGetKnownFolderPath` at run time, so a moved or redirected profile folder still resolves. Comparison is case-insensitive using Windows' ordinal rules. A path that resolves outside the allowed roots (section 9) is refused.

### 3.2 Resource states
- `Absent`
- `File { hash, size }` (content in the store; attributes and ACLs are preserved by the replace, not recorded)
- `Dir`
- `RegKey`
- `RegValue { kind, data }` (`REG_SZ`, `REG_EXPAND_SZ`, `REG_DWORD`, `REG_QWORD`, `REG_BINARY`, `REG_MULTI_SZ`; data stored raw, never expanded)

## 4. Operations and steps

A step is one operation on one resource with an expected `before` and an `after` state. Kinds in M1:

| Kind | Does | Inverse |
| :- | :- | :- |
| `CreateDir` | `Absent → Dir` | remove the directory if empty |
| `RemoveDir` | `Dir → Absent` (only empty) | create it |
| `WriteFile` | any of `Absent / File(a)` → `File(b)` | write `File(a)` back, or delete |
| `DeleteFile` | `File(a) → Absent` | write `File(a)` back |
| `CreateRegKey` / `DeleteRegKey` | key present or absent (delete only if empty) | the opposite |
| `SetRegValue` / `DeleteRegValue` | value `before → after` | set `before` back, or delete |

Rules:
- **Compare-and-swap:** a step runs only if the resource's current state equals `before`; its inverse runs only if the current state equals `after`. Anything else is a conflict (section 7).
- **Flush before recording (added 2026-12-08, review finding 11):** before the database records a commit or a finished rollback, WinRice flushes every folder the steps touched (`FlushFileBuffers` on the folder) and, if a registry step ran, HKCU (`RegFlushKey`). So a power loss can't keep the record and lose the rename or delete it describes. Best effort: a folder that can't be flushed doesn't undo the change.
- **Verify after acting:** after each step WinRice reads the resource again and checks it equals `after` before marking the step done.
- **Occupied folders and keys stay (decided 2026-12-08, review finding 6).** When a plan would remove a folder or registry key that holds anything the same plan doesn't remove (YASB's own files, the user's files, another program's values), that removal is dropped: the folder or key keeps its current state in the target, so the new generation matches the disk, and the plan lists it with what is in it. WinRice never deletes things it doesn't manage to make a folder empty. Once those things are gone, the next restore removes it. This applies to applies and restores alike, including "as before WinRice".
- **Order:** directories are created parent-first and removed child-first; files before the registry values that point to them; all removals after all writes. The order is computed, never taken from a pack.
- **File replacement** follows ADR 0003 §6: temp file in the target's directory named `.<name>.wr-<txn>-<step>.tmp`, flushed, then moved into place. A new file is moved with `MoveFileExW(REPLACE_EXISTING | WRITE_THROUGH)`. An existing file is replaced with `ReplaceFileW`, which keeps its ACL and attributes, and always with a backup name `.<name>.wr-<txn>-<step>.old` recorded in the journal with the temp name: without one, documented failures delete the old file or leave it under an unknown name. After the step is verified the backup is deleted. An undo during a rollback uses the same names with `u` after the step number (`-<step>u.tmp`), so every temp file a transaction can leave is known by name. If a replace stops halfway (target gone, old content at the backup name) and moving it back fails too, the step fails with `ReplaceIncomplete` and rollback restores the target from the store. Name-surrogate reparse points (symbolic links, junctions) are refused at the target and in every folder between the known folder and the target, so a junction such as `%APPDATA%\yasb` pointing elsewhere is never written through; the known folder itself is trusted (folder redirection); cloud-file placeholders read (downloaded) first; sharing violations retried with backoff up to 10 seconds, then the step fails.

## 5. State on disk

`<state>` is `%LOCALAPPDATA%\io.github.raijumounun.winrice` (ADR 0008 §6).

```
<state>\winrice.db        SQLite (WAL, synchronous=FULL), schema below
<state>\store\ab\cd…      blobs named by SHA-256 (first two hex chars as folder)
<state>\logs\             tracing output, size-capped (privacy decision)
<state>\lock              exclusive lock while WinRice runs (single instance): held open with no sharing, so Windows releases it when the process ends, crashes included
```

### 5.1 Tables (schema version 1)
- `meta(key, value)`: `schema_version`, `created_by_version`.
- `generations(seq PRIMARY KEY, kind, label_key, label_args, created_at, pinned)`: `kind` is `baseline`, `apply`, `restore`, `drift`, `remove`; `seq` is monotonic and never reused; `created_at` is for display only. The label is an i18n key plus arguments, never a sentence, so history shows in the user's language.
- `generation_entries(seq, resource_key, state)`: the full snapshot; `state` is the serialized resource state (section 3.2).
- `active(id = 1, seq)`: the generation the system should match.
- `journal(txn PRIMARY KEY, target_seq, gen_kind, gen_label_key, gen_label_args, plan_hash, status, started_at, retries, resolution)`: `target_seq` is the generation being restored (null for an apply, whose target isn't a generation yet). Pruning that generation later sets it to null on a finished row (`ON DELETE SET NULL`); a trigger refuses to delete the target of a `pending` or `needs_repair` row; `gen_*` describe the generation the commit will create, so recovery and commit never need the original request; `status` is `pending`, `committed`, `rolled_back`, `needs_repair`; `retries` counts failed recovery runs (the UI uses it for the restart hint); `resolution` is null or `keep_as_is` (section 7).
- `journal_steps(txn, idx, kind, resource_key, before, after, temp_name, status, reason)`: `status` is `todo`, `done`, `undone`; `reason` says why a step is pending in `needs_repair` (section 7).
- `generation_entries` also has `tracked` (section 8). `seq` and `txn` use SQLite `AUTOINCREMENT`, so a number is never reused even after the newest row is deleted. All tables are `STRICT`.
- `blobs(hash PRIMARY KEY, size, added_at)`.
- `app_ledger(item PRIMARY KEY, kind, data)`: WinRice's own residue (ADR 0003 §5), outside generations.
- `settings(key, value)`: retention (default 30) and other preferences.
- `first_seen(resource_key, state)`: the state each resource had before WinRice first managed it (added 2026-12-08). Restoring generation N sets every managed resource N doesn't list to this state, so a file installed after N is removed; restoring with no generation means "as before WinRice".

### 5.2 Write order
A blob is written to a temp file, flushed and renamed into `store\` **before** any row that refers to it is committed (ADR 0010 §1). A crash can leave an unreferenced blob, which pruning removes; it can never leave a row without its blob.

## 6. Applying a plan

1. Take the state lock (it is held for the whole run). If `needs_repair` is set, refuse with that state's message.
2. **Drift check** (section 8). If drift is found, record it first.
3. **Build the plan** from current state to the target snapshot; compute `plan_hash` (SHA-256 of the canonical step list). The UI or CLI shows it; the apply request must carry the same hash (ADR 0007).
4. **Pre-checks:** the hash matches; nothing changed since the plan was built (re-read every `before`); enough free disk for the temp files plus a margin.
5. **Write the journal:** every blob the plan needs is already in the store; insert the `journal` row (`pending`) and all `journal_steps` (`todo`, with their temp names) in one SQLite transaction.
6. **Run the steps** in order: CAS check, act, verify, mark `done` (one small SQLite transaction per step).
7. **Commit:** in one SQLite transaction insert the new generation and its entries, set `active`, set the journal to `committed`. Delete leftover temp files named in the journal.

If a step fails (error or verify mismatch): run the inverses of the `done` steps in reverse order (each CAS-checked, each marked `undone`), then set the journal to `rolled_back`. If an inverse cannot run, the journal becomes `needs_repair` (section 7). The error shown names the failed step in plain words, with the technical detail behind "Show technical details".

## 7. Recovery and "needs repair"

On every start, before anything else, WinRice looks for a journal in `pending` or `needs_repair`:
- For each `done` step, and for the first `todo` step (it may have been in flight), read the resource:
  - equals `after`: treat as done;
  - equals `before`: treat as not done;
  - anything else: a **conflict** (someone changed it in between).
- Then roll back everything treated as done, newest first, with CAS inverses; delete the journal's temp files; set `rolled_back`. (Tool transactions that MSI already completed are rolled forward instead; that rule arrives with spec 005.)
- A file still locked after the retry budget, or any inverse that fails, sets `needs_repair`: the rollback stops at that step, which stores why. While it is set, new applies and restores are refused; the UI shows the banner (spec 002 F9) and the CLI `status` shows it. "Try again" re-runs recovery and counts the attempt (`retries`). A **conflict** (someone changed the resource in between) does not block: recovery keeps the user's current content (saved to the store first), skips that step's inverse with the reason on the step, and goes on; the kept resources are recorded as a drift generation (label key `history.keptChanges`), so nothing the user did is lost. (Clarified 2026-12-07 in implementation, approved by the user: the first wording listed a conflict among the `needs_repair` causes and also said recovery keeps the user's content; the two can't both hold.)

**Last-resort way out ("Keep things as they are").** If recovery keeps failing, the user can accept the current state instead of waiting. The engine then, under the state lock:
1. reads every resource the journal touches (plus the active generation's resources), saving each file's current content into the store;
2. in one SQLite transaction, records a `drift` generation holding exactly what it read (label key `history.keptAsIs`), sets it active, and sets the journal to `rolled_back` with a `resolved_by = keep_as_is` note;
3. deletes the journal's temp files it can; ones still locked are added to the app ledger and removed on a later start.

Nothing on the system is changed, nothing is deleted, and every earlier generation stays restorable. If a resource cannot even be read (for example still locked), that resource is recorded with its active-generation state and marked `tracked = false` until the next drift check can read it. The UI offers this only after the retry has failed (spec 002 F9); the CLI has `resolve --keep-as-is`. The `journal` table gets a nullable `resolution` column for the note.

The guarantee (ADR 0003 §3): never silently half-applied.

## 8. Drift

Drift is any managed resource whose current state differs from the active generation's snapshot.
- Checked when WinRice starts, when a plan is built, and before a rollback.
- Recorded as a `drift` generation holding the current content (saved into the store), then it becomes active. Consecutive drift generations are merged into one. Drift generations don't count toward retention (ADR 0003 §5).
- The UI shows the "manual changes found" notice (spec 002 F8); it never blocks.
- Resources excluded from drift tracking by a later spec (the YASB-managed wallpaper, ADR 0003 §8) are listed per generation entry with a `tracked = false` flag.

## 9. Safety limits in M1

- **Allowed roots.** The engine only touches paths under the known folders a resource kind allows (for YASB later: its config folder; for packs: `<state>`), plus `HKCU`. Anything else is refused before planning. Under `<state>` only `<state>\packs` may be managed: a path into WinRice's own database, store, lock, plans or logs is refused, whatever token or root leads there (compared by path, case-insensitively; added 2026-12-08, review finding 3). In tests and in the M1 CLI the roots are a temp directory and `HKCU\Software\WinRice-Test`, never the real profile.
- **No HKLM, no admin.** Machine-wide changes only come through the elevated tool transaction of spec 005.
- **Sizes.** A single managed file is capped (16 MB in M1; spec 001 sets pack limits); the store refuses a blob over the cap.

## 10. Retention and pruning

- Kept: the baseline generations, the active and previous generations, the newest N `apply`/`restore`/`remove` generations (N = 30 by default, Settings), and every drift generation between kept ones.
- Pruning runs after a commit and from Settings ("Clean up old points"): delete generations outside the kept set, then delete every blob not referenced by a kept generation, an unfinished journal, or the app ledger (reachability, ADR 0003 §5).
- Settings shows the space used in total and per restore point.

## 11. Developer CLI in M1

`winrice --state-dir <dir> --root <dir> <command>` (both required in M1; the CLI refuses the real profile):
- `plan <desired.json>`: reads a desired-state file (a list of resource keys with file paths or registry values), prints the plan and its id and hash.
- `apply <plan id> --hash <hash>`
- `rollback <seq|pristine>`: builds and prints the plan to generation `seq`, or to "as before WinRice"; applies it with `apply <id> --hash`.
- `status`: active generation, drift, `needs_repair` details.
- `history`: generations, newest first.
- `resolve --retry` / `resolve --keep-as-is`: re-run recovery, or take the last-resort way out (section 7).
- `doctor`: checks the store (every referenced blob exists and matches its hash) and the schema version.
- Plans are saved under `<state>\plans\<id>.json`. `apply` rebuilds the plan from the current system and refuses if the hash differs. Exit codes: 0 done, 1 error or refused, 3 rolled back, 4 needs repair (added 2026-12-08). The plan id covers the target as well as the steps, and a commit deletes every saved plan (a plan is valid until the next change). Exit 4 also when an apply is interrupted after its journal was written; recovery runs at the next start. A failed prune after a commit is a warning, exit 0. `resolve --keep-as-is` doesn't retry the rollback first; it only deletes leftover temp files, then keeps things as they are (review findings 12, 13, 15).
- `--json` on every command for scripts and agents. A test-only build flag adds `--crash-after <n>`, which aborts after the n-th system call so crash recovery can be exercised from the command line.

## 12. Acceptance

- ADR 0009 level 1: every operation kind has tests for apply, inverse, CAS refusal and idempotent replay.
- ADR 0009 level 2: for each fixture plan, a crash after every system call k, then recovery, leaves the system equal to the before-state, or in `needs_repair` with the pending steps named. Nothing else.
- "Keep things as they are": from any `needs_repair` reached in the level 2 runs, it changes nothing on the system, records a drift generation equal to what is on disk, lifts the block, and leaves every earlier generation restorable.
- ADR 0009 level 3: random sequences of apply, rollback, drift and prune keep the invariants: `seq` strictly increases; the baseline and the active generation are never pruned; every kept generation can be rebuilt from the store alone; consecutive drift generations are merged.
- ADR 0009 level 5: real-filesystem tests for replace, reparse-point refusal, ACL preservation and retry on a held handle.
- Sandbox (level 7), once enabled: a CLI scenario that writes files and HKCU values under the test roots, rolls back to the baseline, and produces an empty diff.

## 13. Not decided here
- Wallpaper, fonts, YASB lifecycle and tool installs (spec 005).
- How packs become desired states (spec 004 validator and spec 005 adapter).
- Exact retry and timing numbers are tuned from measurements; the ones above are starting values.
