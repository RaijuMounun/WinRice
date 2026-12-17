# WinRice: technical overview

Status on 2026-12-18. What is done, and what is left. The details live in the linked documents; this page is the map. Turkish version: [technical-overview.tr.md](technical-overview.tr.md). The two are kept in step.

## What WinRice is

WinRice installs and themes Windows ricing tools, starting with YASB, from theme packs shared as git repositories. The core promise: applying, switching or removing a theme never breaks your setup and leaves nothing behind. Every change can be undone, back to "Before WinRice".

The positioning is "make Windows yours, safely". WinRice behaves like a Windows app (dialogs, permissions, uninstall) but has its own look. Its accent colour follows the active theme.

## How it works, in one page

1. **A theme pack** is a git repository with a manifest and the files for one or more parts (bar config, styles, wallpaper, fonts). Spec 001 defines the format.
2. **The validator** reads the pack and decides what may be installed. YASB configs can run commands, so command-running widgets are stripped unless the user explicitly agrees in a native dialog. WinRice never installs the pack's raw files: it writes its own clean copy of the YAML and CSS. This blocks tricks that hide a command from the checker.
3. **A plan** is computed: the exact list of steps (write this file, set this registry value, create this folder). The user sees it before anything happens, and the apply request must carry the plan's hash, so what runs is exactly what was shown.
4. **A transaction** runs the plan:
   - Each step first checks that the thing is still as the plan expected. If it isn't, that is a conflict.
   - The step then acts, then reads the result back and verifies it.
   - A journal written before the first step lets WinRice finish or undo the work after a crash or power loss.
5. **Generations** are full snapshots of everything WinRice manages, numbered in order. Undo means "make the system match generation N", which itself becomes a new generation, so history only grows. Generation 0 is "Before WinRice".
6. **The store** keeps every file version WinRice ever wrote or replaced, named by its SHA-256 hash. Because of that, any restore point can be rebuilt offline.
7. **Drift.** If the user edits a managed file by hand, WinRice notices it, saves that version as a "manual changes" point and never silently overwrites it.

## Done

### Pre-production: the design, written before any code

- **Vision and scope** (`docs/vision.md`):
  - v1 covers YASB, wallpaper and fonts.
  - Later ideas are recorded: game mode for hotkeys, an MCP server, more tools.
- **Spec 001, theme pack format.** The manifest, parts and variants. Six validation layers. The command rules: which YASB keys can run programs, and what happens to them. The residue contract: what each operation may leave behind and what it must clean up.
- **Spec 002, UX flows.** Every screen flow, F1 to F12: discover, install plan and consent, applying, undo, history, settings, the update flow, uninstall, and "needs repair". Spec 002 also sets the visual direction.
- **Spec 003, engine and state format.** Resources, step kinds, the SQLite tables, apply, recovery, drift, retention, and the developer CLI. It also covers a last-resort way out of "needs repair": restart, then "keep things as they are", which saves the current state as a manual-changes point and lifts the block without deleting anything.
- **Ten architecture decision records** (`docs/adr/`):

  | ADR | Decision |
  | :- | :- |
  | 0001 | Tauri 2 (Rust backend, system WebView). |
  | 0002 | Svelte 5 for the UI. |
  | 0003 | Transactions, generations, the content store, drift, and file replacement rules. |
  | 0004 | YASB is installed from its official MSI, pinned by version and checksum. |
  | 0005 | Packs are fetched as GitHub archives by full commit hash. |
  | 0006 | Performance budget (cold start, validation time). |
  | 0007 | The trust boundary: the UI never sends paths or commands, only references to plans the backend holds, and the WebView is locked down. |
  | 0008 | Distribution: per-user installer; signing through SignPath Foundation; signed offline updates; an uninstall that asks "go back to Before WinRice and delete everything" (default) or "keep for reinstall". |
  | 0009 | Code layout and the eight test levels. |
  | 0010 | SQLite for state, a strict YAML parser that refuses anchors and tags, a real CSS tokenizer, generated IPC types, and local-only logs. |
- **Reviews.** A full review of all specs and ADRs found gaps and contradictions; every finding was resolved and recorded (`docs/reviews/`). A second pass recovered ideas that were discussed but never written down.
- **Policy:**
  - Licence: MIT OR Apache-2.0.
  - No telemetry, local logs only, plus a "copy diagnostic info" button.
  - The developer CLI is in v1; the MCP server comes later.
- **A clickable prototype** of the app (a Claude design canvas). It is the working direction, not the final look. To keep the look easy to change, the UI will be built from design tokens and a few own components, so a new design doesn't mean a rewrite.

### M0: clean start

- **New project skeleton:**
  - One `winrice-core` library holds all logic: engine, packs, fetching, and system access.
  - `winrice-cli` is the developer tool.
  - The Tauri app is a thin shell.
  - The old scaffold was removed completely.
- **Guard rails, checked by CI on Windows for every push:**
  - Formatting and lints, with `unsafe` code allowed in one module only.
  - Tests.
  - A dependency licence and vulnerability check.
  - Svelte 5 syntax only.
  - No locale-unaware upper- and lower-case conversion in the UI. This matters for Turkish: "i" becomes "İ".
  - Pinned toolchain and pinned CI actions.
- **Windows Sandbox test harness** (`tools/sandbox/`):
  - It takes a snapshot of the user profile and HKCU, runs a scenario, takes another snapshot, and reports every difference that isn't on an allowlist. This is how "leaves nothing behind" gets proven.
  - Findings from the first runs: Windows itself changes about 100 things in the first minute after logon, including the taskbar size values that YASB also touches. Instead of hiding that noise in the allowlist, the harness now waits two minutes before the first snapshot. An empty scenario now produces zero differences, with a single narrow allowlist entry (the registry hive's own log file).
- **GitHub download spike:** downloading a repository archive by full commit hash from GitHub's download host doesn't count against the API rate limit. The API's own archive endpoint does count.

### M1: the system layer

All system access goes through three small interfaces: files, the HKCU registry, and a clock. The engine never calls Windows directly. This gives two implementations of everything.

**The fake system, for tests.** An in-memory Windows that:
- counts every system call;
- can "crash" at any call, before or after that call took effect;
- can make one file or registry key fail with "in use", "access denied" and similar errors, a few times or permanently;
- can compare its whole state before and after.

This makes the key test possible: run a theme change, crash it at every single step in turn, restart, and check that the system is exactly as before or exactly as after, never half-changed.

**The real system, on Windows.** What tests on a real disk found and fixed:
- **Files are written safely.** New content goes to a temporary file next to the target, is forced to disk, and then takes the target's place in one step. A crash leaves either the old file or the new one, never a mix.
- **Antivirus locks are waited out, not mistaken for permission errors.** When another program (antivirus, search indexer) has a file open, Windows reports "access denied" instead of "file in use". WinRice now checks which of the two it really is. A lock is retried for up to 10 seconds with growing pauses; a real permission problem stops at once.
- **Read-only files are respected.** Rust's standard delete function silently deletes read-only files on Windows. WinRice refuses them, the same way it refuses to overwrite them: a user who made a file read-only meant to protect it.
- **File permissions and attributes are kept.** Replacing a file by simply moving the new one into place drops the old file's permission entries (measured). WinRice uses Windows' "replace file" operation instead, which carries the permissions and attributes (for example "hidden") over to the new content.
- **Links are never followed.** Symbolic links and junctions are reported as such and refused, so a theme can't trick WinRice into writing somewhere else.
- **The registry is handled exactly.** Only HKCU can even be expressed in the code, so other hives are out of reach by construction. Keys are created one level at a time and deleted only when empty, never as a whole tree. Values are stored as raw bytes, so something like `%LOCALAPPDATA%` is kept as written, never expanded.

### M1: state database and content store

- **Database:** the schema from the spec.
  - Tables reject values of the wrong type and invalid states.
  - Generation numbers are never reused, even after the newest one is deleted.
  - Every open checks that the database is in its safest write mode, so a committed write survives a power loss.
  - A database written by a newer WinRice is left untouched.
- **Content store:**
  - Each file version is kept once under its SHA-256 name, and every read re-checks the hash, so damaged content is caught.
  - A file is fully on disk before any database row points to it.
  - Saving was tested by crashing it at every system call, before and after the call took effect. The result is always a whole file or nothing, and trying again always succeeds.

### M1: resources and plans

- **Resource keys** name what WinRice manages, for example `file:{RoamingAppData}\yasb\config.yaml` or a registry value under HKCU.
  - Paths start from a known folder (profile, roaming or local app data, WinRice's state folder), so a moved profile still works.
  - Keys are checked strictly: no `..`, no reserved Windows names like `CON`, no stream syntax, no hives other than HKCU. A key can't point outside its folder.
  - Keys compare without regard to case, like Windows.
- **Plans** are computed from two full snapshots:
  - Anything not in the target snapshot is not managed and never touched.
  - The order is computed, never taken from a pack: folders and registry keys parent-first, then files, then registry values that may point to them; all removals come after all writes, children first.
  - A target that would put a file into a folder it also removes is refused.
  - Every step has an exact inverse, used for rollback.
  - The plan's hash covers every step, so even a one-byte change in a file gives a different hash.

### Code review of M0 and M1 so far (2026-12-07)

A hostile review of the engine code, the tests, the Sandbox harness and CI found ten problems; each was checked while fixing it, and fixing them turned up an eleventh. All are fixed:

- **A failed file replace can no longer lose the old file.** Windows' replace operation, called without a backup name, can delete the old file or leave it under a name nobody knows when it fails halfway. WinRice now always gives it a backup name, which the journal will record. If the replace stops halfway, WinRice moves the old file back or reports exactly where it is.
- **Long paths work everywhere.** Paths over 260 characters could be created but not replaced or deleted.
- **Registry values are stored byte for byte.** Windows' usual registry write function quietly added a terminator to some text values, about one write in four (found while verifying the fixes). WinRice now writes and reads through the lower-level calls that store exactly what they are given.
- **Junctions on the way are refused.** Only the last part of a path used to be checked. A folder such as `%APPDATA%\yasb` that is a junction into a dotfiles repository is now refused instead of written through.
- **Names compare exactly like Windows.** Rust's uppercase rules differ from Windows' in about 250 characters (`ß`, the Turkish dotless `ı`, Georgian). Two files that are different on Windows could have become one key. WinRice now uses a copy of Windows' own table, generated from Windows itself, and a test checks it against the real disk.
- **The fake behaves like the real system, provably.** One set of contract checks runs against both the fake and real Windows (files and registry). The fake learned read-only files on the way.
- **Smaller fixes:**
  - A damaged file in the content store is now repaired, not trusted because its size is right.
  - Pruning old restore points is no longer blocked by the history of past transactions.
  - CI now also builds the engine on Linux, as ADR 0009 requires.
- **The Sandbox harness sees more.** Leftover links and junctions, folders it can't read, renames that only change letter case, and content changes in files held open by other programs now all show up in the diff.

**Reading the current state and the state lock (2026-12-07).** The engine can now read what every managed file, folder and registry value holds right now, and save file contents into the store before recording them. Something it doesn't manage under a key (a folder where a file belongs, a link, an unknown registry type) is reported as such, never guessed. The state lock lets only one WinRice run at a time; Windows releases it when the program ends, even after a crash, so a stale lock can never block the next start.

**Transactions (2026-12-07).** Applying a plan now works end to end. WinRice re-reads every resource first, so nothing runs if something changed since the plan was shown, and the plan must carry the hash the user saw. It writes the journal, then runs each step: check, act, read back. If a step fails, the finished steps are undone newest first, and the system ends exactly as it was. If an undo is impossible too (a file held open for good, a resource someone else changed), the transaction is marked "needs repair", the reason is stored on the step, and new changes are refused until it is resolved. A test crashes an apply at every one of its 85 system calls, before and after each call's effect, and checks that rolling back afterwards always gives back exactly the starting state. Another applies a change to a real temp folder and registry key and restores the start byte for byte.

**Recovery and "keep things as they are" (2026-12-07).** On every start, WinRice now finishes what a crash interrupted: it rolls the unfinished transaction back by reading the system, so a crash during recovery is recovered by the next start too. If the user changed a file in between, WinRice keeps their version, never overwrites it, and records it as a manual-changes point. If something still can't be undone, the transaction stays in "needs repair" with the reason per resource and a retry counter for the restart hint. "Keep things as they are" then accepts what is on disk as a new restore point and lifts the block without changing or deleting anything; earlier restore points stay restorable. Temp files that were held open are deleted at a later start. Tests crash recovery itself at every system call and check the next start still ends exactly at the starting state.

**Manual changes, retention and cleanup (2026-12-07).** WinRice can now notice when a managed file or registry value was changed outside it: it saves what is there and records a "manual changes" point, and several manual changes in a row become one point. Old restore points are cleaned up by the retention rule (30 by default): the baseline, pinned points, the current and previous point and the newest 30 stay, plus the manual-changes points that sit on a kept point. Then every stored file no kept point needs is deleted. A randomized test runs hundreds of applies, edits, drift checks and cleanups and checks after each step that numbers only grow, the current point and the baseline are never deleted, and every kept point can still be rebuilt from the store.

**Restoring a point (2026-12-08).** WinRice remembers how each file and registry value was before it first touched it. Restoring an older point therefore also removes things installed after that point, and "as before WinRice" puts everything back to the untouched state. The randomized test restores random points and checks each result exactly.

**Developer command line (2026-12-08).** A `winrice` command-line tool now drives the engine for testing: plan a desired state, apply it, list restore points, roll back (also to "as before WinRice"), check the store and resolve a blocked repair. It only works on test folders and a test registry key, never on the real profile. A test runs it as a separate program through a whole session; another kills it at every step of an apply and checks the next start puts everything back exactly.

**Code review fixes (2026-12-08).** A review of the M1 engine and command line found 17 problems; 16 are fixed, each with a test that failed before the fix. The most important: a crash in the middle of replacing a file could leave the user's file deleted after recovery (now put back from the backup); a folder WinRice created but that YASB later filled made going back to "as before WinRice" impossible (now the folder stays, and the plan says so); a theme switch left the old theme's files behind (now removed); and WinRice's own database could be named as a file to manage (now refused). Changes are also written to disk before they are recorded, so a power cut can't make the history disagree with the disk. One item, registry links, waits for the tool adapter.

Test count: 138 tests, all passing (139 with the crash test). 101 run against the fake system and an in-memory database; 37 run on the real disk and registry, in a temp folder and under `HKCU\Software\WinRice-Test` only.

### M1: the engine, the CLI and the test VM (done 2026-12-14)

- Transactions with a journal, rollback, crash recovery, "needs repair" and "keep things as they are", history, restore points, drift and pruning (spec 003). The developer CLI drives all of it on a test root. Crash-at-every-call and random-sequence tests pass.
- The Hyper-V test VM replaced Windows Sandbox (`tools/vm/`); M1's done condition ran there with no residue. All M0 spikes (YASB MSI, standard-user UAC, Mica) are answered in `docs/research/`.

## To do

### M2 Packs and the validator (in progress)

- **Done:** steps 1 and 2 of 9 (spec 004): the validation report, the manifest rules (MF), the file rules (L1), the fixture harness with generated cases, and `winrice validate`. Next: L2 YAML.
- **Reviews on 2026-12-18:** the validator (8 findings), the engine code that had never been reviewed (5 findings) and the whole design (architecture review, 13 findings). All code findings are fixed. Work now goes through branches and pull requests.

### M2.5 Core service (between M2 and M3)

- One front door for the engine (`winrice_core::app::Engine`) that the CLI and the app share; error codes instead of English sentences; thread-safe system traits and progress reports; a narrow public API. From the architecture review (`docs/reviews/2026-12-18-architecture-review.md`).

### Still open

- **OneDrive placeholders.** Files that live only in the cloud until opened. WinRice already reports "this file is only in OneDrive" when it can't download one, but there is no automatic test yet. Real OneDrive needs an account sign-in and isn't wanted on the development PC for now.
- **VM no-op baseline:** a `noop` run on 2026-12-18 found 43 rows of Windows background noise; the allowlist needs them before the runner's exit code means anything.

### Later milestones

| Milestone | Goal |
| :- | :- |
| **M2** Packs and the validator | Read any pack and say exactly what would be installed. Every validation rule has a fixture pack. Parsers are fuzzed. Validation takes under 200 ms. |
| **M2.5** Core service | One engine front door for the CLI and the app, error codes, progress, a narrow API (architecture review, 2026-12-18). |
| **M3** YASB end to end | The first real theme apply from a local folder: stop YASB, write, start, check it is healthy, roll back if not. Also wallpaper, fonts, installing YASB through its MSI with elevation, and the command consent dialog. |
| **M4** Fetching and links | Packs from GitHub links, `winrice://` links, pack updates shown as a plan, repo-hijack checks. |
| **M5** The app | The Svelte UI for every flow, Turkish and English, keyboard and screen-reader support, cold start under 1.5 s, and a browser mode against a fake backend. |
| **M6** Distribution | The installer, the uninstall question, the signed updater, a privacy statement, and the first public preview, followed by the SignPath signing application. |
| **M7** YASB gallery import | Bring in themes from YASB's own gallery; they also become a large real-world test set. |
| **M8** Polish and v1.0 | The accent that follows the theme, the performance benchmark, a signed release, and winget. |

### Open questions, not blocking

- **Monetization.** WinRice stays open source. Options were noted but nothing is decided (decision log, Open 7).
- **Visual direction.** 2–3 alternative designs to compare with the prototype before M5.
- **Demand and the risks of the approach.** See the decision log entry of 2026-12-06.
