# Architecture review (2026-12-18)

## Scope and method

- **What:** the whole design as built at `005e481` (M1 done, M2 at step 2 of 9). Not line-level bugs; earlier reviews covered those.
- **Read:** `docs/decisions.md` (all of it), ADRs 0003, 0004, 0005, 0007, 0009, 0010, specs 003 and 004 (structure, §2, §4, §9), `docs/milestones.md`, `docs/technical-overview.md` (headings), `CLAUDE.md`, all crate manifests, `winrice-core` module roots and public signatures (`engine/*`, `sys.rs`, `sys/error.rs`, `pack/mod.rs`, `pack/report.rs`, `pack/tree.rs`, parts of `pack/files.rs`), the whole CLI (`main.rs`, `validate.rs`, `desired.rs`, `crash.rs`), `src-tauri` (`lib.rs`, `tauri.conf.json`), CI.
- **Ran:** `cargo test --workspace --locked` (all green: 95 core unit tests, 2 fixture, 18 + 12 contract, 14 + 3 + 1 Win32, 4 CLI), and `cargo tree -p winrice-core --target x86_64-unknown-linux-gnu` (no Windows dependency on Linux).
- **Judged against:** the project's own ADRs and specs, and common practice for desktop apps with a transactional core (application-service layer over a domain core, a single worker for state, stable error codes at the UI boundary, numbered schema migrations).
- **Not covered:** the frontend (only a placeholder exists), the VM harness scripts, the YAML/CSS parts of the validator (not built yet).

## Summary

- The core design is sound. The engine is cleanly layered on `sys`, all Windows calls sit in `sys::win32`, and `winrice-core` builds and tests on Linux. The transaction model matches ADR 0003 and spec 003 closely.
- The main gap is a missing layer: there is no engine "front door". The start-up sequence, plan storage, apply-by-rebuild, labels and pruning live in the CLI (`crates/winrice-cli/src/main.rs`). The Tauri app would have to copy all of it. Build an application service in `winrice-core` before M3.
- Errors reach callers as English strings. The UI needs stable codes with arguments, as decided on 2026-12-02. Fix it together with the front door.
- Nothing yet says how the engine runs inside the app: threads, progress, cancel. The `sys` traits are not `Send + Sync`, so they can't sit in Tauri state today. Add the bounds now; decide the runtime model before M5.
- M3 needs model decisions before code: how tools, fonts, wallpaper, YASB start/stop and the health check fit the snapshot model, and what happens to user before-images over the 16 MB blob cap.
- Some rules exist twice and already differ (Windows name rules and case folding in `engine` and `pack`). The pack-tree reader lives in the CLI. Both should move into one place in the core.
- Several documents have drifted (`CLAUDE.md` says React, the CSP allows `asset:` against ADR 0007, ADR 0009's arrows and test claims). All are small fixes.
- Little is over-engineered. The biggest cost for a one-person project is process: an 81 KB decision log read in full at every start.

## Findings and recommendations

### 1. The engine has no front door; the CLI holds the orchestration

**Found.** `winrice-core::engine` is a set of free functions (`txn::apply`, `recovery::recover`, `history::check_drift`, `history::plan_to`, `history::prune`, `StateLock::acquire`, `db::open`, `BlobStore::open`). The order in which they must be called lives in `crates/winrice-cli/src/main.rs` `app::run`:
- start-up in spec order: lock, database, store, recovery (or ledger temps for `keep-as-is`), drift check (lines ~330–375);
- the "blocked while needs repair" rule (`blocked_exit`);
- saved plans in `<state>\plans\<id>.json`, the plan id, and apply-by-rebuild: capture, `build`, compare hash (`save_plan`, `load_plan`, the `Apply` arm);
- generation labels as i18n keys (`"history.applied"`, `"history.restored"`);
- after a commit: drop saved plans, then prune with the retention setting, a failed prune only warns.

ADR 0009 says the CLI has "no logic of its own" and `src-tauri` has "no logic". Today the CLI breaks that rule, and the app would have to repeat it.

**Why it matters.** Every rule above is part of the safety promise (spec 003 §6, §7, §11). Two copies will drift. The rules are also tested only through the CLI's 4 process-level tests on the real system, not against the fake.

**Recommendation.** Add an application service to `winrice-core`, for example `winrice_core::app::Engine` (or `Session`):
- `Engine::open(state_dir, sys) -> (Engine, StartReport)` takes the lock, opens the database and store, runs recovery and the drift check, and reports what happened.
- Methods for each use case: `plan_apply(desired)`, `plan_restore(seq | pristine)`, `apply(plan_id, shown_hash)`, `status()`, `history()`, `resolve_retry()`, `keep_as_is()`, `doctor()`, `set_pinned()`.
- Plans held by id inside the engine (in memory for the app; the CLI can still persist them to `<state>\plans`).
- Labels, the needs-repair block and prune-after-commit live here.
The CLI becomes argument parsing and printing. The Tauri commands become one-line calls. Add fake-system tests for the start-up sequence and the "blocked" rule.

**Effort:** medium (mostly moving code; about 300 lines). **When:** before M3 (M3 adds tool and YASB phases to exactly this orchestration). **Needs ADR/spec change:** yes, ADR 0009 layout (add the service layer) and spec 003 §6/§11 (say the engine owns the sequence, the CLI only drives it).

### 2. Errors cross the boundary as English sentences, not codes

**Found.** `EngineError` (`engine/error.rs`) and `SysError` (`sys/error.rs`) carry English `Display` text. The CLI turns every error into a `String` (`fn err(e) -> String`). `Conflict` and `VerifyFailed` carry the internal state text (`to_db()` strings). `EngineError` holds `rusqlite::Error`, so it is neither `Clone` nor `Serialize`. The decision of 2026-12-02 says "the backend returns error codes, not display text". The validator already does this well: `Finding` has `message_key` and `args` (`pack/report.rs`).

**Why it matters.** The UI must show every engine error in Turkish and English (spec 002, milestones M5). M3 adds many new failures (UAC declined, MSI 1618/3010, YASB health check, cloud-only files). If they are added as sentences, all of them have to be redone later.

**Recommendation.** Keep `thiserror` for internal use. At the service boundary (finding 1), return a serializable `ErrorInfo { code: &'static str, args: BTreeMap<String, String>, detail: String }`. `code` is an i18n key such as `engine.busy` or `engine.conflict`; `detail` is the technical text for "Show technical details" (spec 003 §6). Add `EngineError::code()` and a test that every variant has a code with a translation key. Describe resources in `args` by resource key, not by the database state text.

**Effort:** small to medium. **When:** with finding 1, before M3. **Needs ADR/spec change:** yes, a short section in spec 003 (error codes), later referenced by spec 007.

### 3. No runtime model for the engine inside the app (threads, progress, cancel)

**Found.**
- `Fs`, `Registry` and `Clock` are `trait X: Debug` without `Send + Sync` (`sys.rs`). `Sys<'a>` holds `&'a dyn Fs`, and `Held<'a>` boxes a `dyn Debug` that is not `Send`. So `StateLock` and `Sys` can't be put in Tauri managed state, which requires `Send + Sync + 'static`.
- `txn::apply` runs every step synchronously with no progress callback. Retries can sleep up to 10 s per step (`sys/retry.rs`). An MSI install in M3 will take much longer.
- No document says whether a running apply can be cancelled, or what "cancel" means after the journal is written.
- Tauri runs commands concurrently. Nothing stops two IPC calls from using the engine at once inside one process (the state lock only stops a second process).

**Why it matters.** These choices shape every engine signature. Changing them after M3 and M4 add long-running steps (downloads, MSI, health check) costs much more.

**Recommendation.**
- Now: add `Send + Sync` to the `sys` traits and make `Held` hold `Box<dyn Debug + Send + Sync>`. `FakeSystem` already uses a `Mutex`. Small change.
- Before M3: add a progress sink to the service (`trait Progress { fn step(&self, i, n, key); fn phase(&self, Phase); }`, a no-op for the CLI). M3's MSI wait and M4's download report through it.
- Before M5, in a short ADR: the engine runs on **one dedicated worker thread** that owns the `Engine`. IPC commands send requests over a channel and get a reply; progress goes out as Tauri events. That serializes all engine work in the app, which is the usual pattern for a single-writer state.
- Cancellation rule (proposal): cancel is allowed before the journal is written (planning, downloads, waiting for UAC). After that the UI shows "can't stop now", because a cancel would mean a rollback that the user can do afterwards anyway with Undo. See question 4.

**Effort:** small now (bounds), medium before M5 (worker and events). **When:** bounds now; progress before M3; worker ADR before M5. **Needs ADR/spec change:** yes, new ADR 0011 "app runtime model" (or a section in spec 007), and a line in spec 002 about cancel.

### 4. M3 needs model decisions that spec 003 left open, and some will strain the current design

**Found.** Spec 003 §1 says later kinds will "add new operation kinds without changing the format". Looking at the code, that holds for some and not for others:
- **Fonts** fit today: a per-user font is a file under `%LOCALAPPDATA%\Microsoft\Windows\Fonts` plus an HKCU `Fonts` value. Only the "fonts changed" broadcast is extra.
- **Wallpaper** needs a new resource kind (per-monitor state through `IDesktopWallpaper`, ADR 0003 §1). The kind list is a closed enum used in `resource.rs`, `observe.rs`, `step.rs`, `plan.rs` and the `to_db` text. That is fine; the compiler finds every place.
- **The tool** (YASB version) can be a resource too: its state is readable (installed version through the UpgradeCode, ADR 0004 §5), so compare-and-swap works. But its "act" needs one UAC prompt for the whole tool transaction, and recovery must roll it forward after MSI success (ADR 0003 §3). `step::run` acts one step at a time and recovery always rolls back.
- **YASB stop/start and the health check** are not state that a snapshot can hold. `txn::apply` commits right after the last step; there is no point between "steps done" and "commit" where a health check could run and cause a rollback (ADR 0003 §7, spec 002 F5).
- **Store cap.** `MAX_BLOB` is 16 MB (`engine/store.rs`, spec 003 §9). Pack files are capped by the validator, but ADR 0003 §1 also stores a copy of the user's **current** wallpaper as a before-image. A user's own 8K PNG can be larger than 16 MB, and `observe` refuses it (`TooLarge`), so the apply would fail. `Fs::read` and `Fs::write_new` also take the whole file in memory.
- **Disk-space precheck** (ADR 0003 §9, spec 003 §6 step 4) is not built; `Fs` has no free-space call. With fonts and wallpapers in M3 this starts to matter.

**Why it matters.** These are the places where the engine's clean model meets the messy parts of Windows. Deciding them in spec 005 before code avoids reshaping the transaction loop twice.

**Recommendation.** In spec 005, decide explicitly:
- Fonts as existing file and registry resources plus a post-commit broadcast; wallpaper and tool as new resource kinds.
- **Effects outside the snapshot** (stop YASB, start YASB, font broadcast) run in phases around the file transaction, and the journal records what to undo ("YASB was running"). Don't turn them into snapshot entries.
- **Health check:** either a pre-commit hook (`apply` gets a `verify` callback that can fail the transaction, which then rolls back as usual), or commit first and run an automatic restore to the previous point on failure. The first keeps history clean; the second reuses everything. See question 2.
- **Tool transaction:** one step, one elevated process, with a per-step "roll forward when done" flag in the journal for recovery.
- **Store cap:** a separate, higher cap (or streaming) for user before-images; keep 16 MB for pack content.
- Add `Fs::free_space` and the precheck.

**Effort:** medium (mostly spec work; the code follows in M3). **When:** before M3, in spec 005. **Needs ADR/spec change:** yes, spec 005 (new), spec 003 §1/§9 note, ADR 0003 §3 note on roll-forward and §7 on the health check.

### 5. Windows name rules and case folding exist twice and already differ

**Found.**
- Device names: `engine/resource.rs` `DEVICE_NAMES` lists `COM1`–`COM9`, `LPT1`–`LPT9`. `pack/files.rs` `reserved` also treats `COM0`, `LPT0` and the superscript forms (`COM¹`) as reserved. So the engine would accept a resource name that the validator refuses as a device.
- Case folding: `sys::fold_case` uses Windows' own upcase table (decided 2026-12-07, "Rust's rules differ in about 250 characters"). `pack/files.rs` `fold` uses Rust's `to_uppercase`, the very thing that decision replaced. It errs on the safe side for `ı`, but the two layers no longer agree on what "the same name" is.
- ADR 0005 §4 (M4 extraction) will need the same rules a third time.

The cause is ADR 0009's rule that `pack` "uses nothing else of ours". `fold_case` is pure, but it lives in `sys`.

**Why it matters.** The validator, the extractor and the engine must agree on names; a disagreement is either a false refusal or a gap between check and use.

**Recommendation.** Move `fold_case`, the upcase table, the device-name list and the bad-character rules into one pure module (for example `winrice_core::winname`), with no system access. `engine`, `pack` and later `fetch` use it. Amend ADR 0009: `pack` may use pure shared modules of the core.

**Effort:** small. **When:** now (before M2 step 3, while `pack/files.rs` is fresh). **Needs ADR/spec change:** yes, one sentence in ADR 0009.

### 6. The pack ingestion path is split across the CLI and leaves a gap for M3/M4

**Found.**
- `crates/winrice-cli/src/validate.rs` `read_tree` reads a pack folder with `std::fs`: link detection (`FILE_ATTRIBUTE_REPARSE_POINT`), the read cap of `MAX_FILE_BYTES + 1`, and which files are read at all (L1-012). These are security rules, and they live in the CLI. `tests/fixtures.rs` has its own reader too.
- Nothing yet says that the bytes the validator checked are the bytes that get installed. Spec 004 §9 gives a SHA-256 per file, which makes it possible, but it is not stated as a rule.
- ADR 0005 §1 extracts the archive "into a temp folder". That adds disk residue, a second reparse-point surface and a second reader.

**Why it matters.** M3 applies packs from a local folder, M4 from an archive. If the app re-reads files from disk after validation, a file changed in between is installed unchecked (a time-of-check to time-of-use gap).

**Recommendation.**
- Move the folder reader into `winrice-core` and build it on `Fs` (`node`, `list_dir`, `read`), so it is testable on the fake and shared by the CLI, the app and the fixture tests.
- State a rule in spec 005: install from the validated `PackTree` only. Its bytes go into the blob store by hash and are materialized from there; the pack folder is never read again.
- For M4: extract the archive straight into an in-memory `PackTree` (the caps of ADR 0005 §4 bound the memory: 128 MiB, 1,000 files), with no temp folder. The same code path is then fuzzable on Linux (ADR 0009 level 6).

**Effort:** small to medium. **When:** reader before M3; extraction rule before M4. **Needs ADR/spec change:** yes, spec 005 (the rule) and ADR 0005 §1 (in-memory extraction).

### 7. No logging yet

**Found.** ADR 0010 §5 chose `tracing` with rotated logs in `<state>\logs`; spec 003 §5 lists the folder. Neither `tracing` nor any log call is in `winrice-core`. The privacy decision (2026-12-03) and the first public preview (2026-12-07: "asks people to open issues with their log file") depend on it.

**Why it matters.** M3 is the first milestone with failures nobody can reproduce on the developer PC (MSI codes, YASB exits, antivirus). Without logs, VM runs and later user reports can only be debugged by guessing.

**Recommendation.** Add `tracing` spans in the service layer (finding 1) and at each step, retry and recovery decision. The subscriber (file writer, rotation) is set up by the CLI and the app, not by the core. Never log file contents or full user paths (privacy decision); log resource keys.

**Effort:** small. **When:** before M3. **Needs ADR/spec change:** no (ADR 0010 already decides it).

### 8. State-format versioning has a policy gap

**Found.** `engine/db.rs` creates schema v1 and refuses newer ones, which matches ADR 0003 §11. There is no migration code yet, which is fine. But schema v1 has been "changed in place (nothing shipped)" several times (decisions 2026-12-07, 2026-12-08). Two other formats are versioned only implicitly: the `ResourceState::to_db` text (`resource.rs`) and the canonical step text behind the plan hash (`plan.rs` `hash_steps`). M3 adds new resource kinds to both.

**Why it matters.** Once the first public preview ships (M6), state on users' PCs must be migrated, never reset. If the rule for "when do we stop changing v1 in place" is not written down, the first real migration will be improvised.

**Recommendation.** Record a policy: until the first public preview, schema changes are made in place and a developer state from an older build is refused with "delete the test state" (the decision of 2026-12-02 already allows this). From the first preview on: numbered migrations in one SQLite transaction each, with a test per migration that opens a checked-in database file of the previous version. Add a version prefix to the `to_db` state text and keep the plan-hash format version (already in the canonical text) in step with it.

**Effort:** small now (a decision entry), medium later (migrations). **When:** decide now; build before M6. **Needs ADR/spec change:** yes, a note in ADR 0003 §11 or spec 003 §5.

### 9. The public API of `winrice-core` is everything

**Found.** All engine modules are `pub` (`engine.rs`), including internals such as `step::run`, `step::temp_names`, `txn::roll_back` and `db::open`. `engine::db` re-exports `rusqlite::Connection`, so every caller depends on rusqlite. `sys::fake` is compiled into release builds.

**Why it matters.** With a service layer (finding 1), the app and CLI should only see that layer, the pack report and DTOs. A wide surface lets the shell call internals and skip safety checks, which is the exact problem ADR 0009 wants to avoid.

**Recommendation.** After finding 1: make engine internals `pub(crate)`; expose `app::Engine`, its request and result types, `pack::validate` and the report. Put `sys::fake` behind a `test-support` feature that the core's own dev-dependencies and the CLI tests enable. Integration tests that need internals move into unit tests or use the feature.

**Effort:** small to medium. **When:** right after finding 1, before M3. **Needs ADR/spec change:** no.

### 10. Documents have drifted from the code and from each other

**Found.**
- `CLAUDE.md`: "React frontend in `src/`". The frontend is Svelte 5 (ADR 0002, decisions 2026-12-03).
- `src-tauri/tauri.conf.json` CSP: `img-src 'self' asset: data:`. ADR 0007 §3 says the `asset:` protocol is not used and `img-src` allows only `'self'` and the preview protocol. This is a security setting, so it should match before M5.
- ADR 0009 layout: "`src-tauri` → `engine` → `pack`, `fetch` and the `sys` traits". The engine does not use `pack`, and per the decision of 2026-12-07 ("the tool adapter must stay separate from the engine") it should not. The adapter (spec 005) has no place in the layout.
- ADR 0009 level 3 names `proptest`; the property tests are hand-rolled seeds (decisions 2026-12-07: "8 seeds × 60 operations"), and `proptest` is not a dependency.
- ADR 0009 CI section: "Tests never touch the developer's real ... registry". `tests/win32_registry.rs` and `registry_contract.rs` write `HKCU\Software\WinRice-Test` on the developer PC when `cargo test` runs. Spec 003 §9 allows that key. The ADR should say so.
- ADR 0003 §5 describes "Before WinRice" as generation 0, a union of per-slot baselines. The code uses the `first_seen` table instead (decided 2026-12-08). ADR 0003 has no note.
- `docs/decisions.md` "Where things stand (updated 2026-12-04)" says M2 "is next"; `docs/technical-overview.md` still has "M1 so far" headings and "M1, the rest" under To do. The decision of 2026-12-06 says to update it at milestone ends.
- `docs/milestones.md` M0 still names `saphyr-parser` (replaced 2026-12-07).
- The reviews of 2026-12-07 and 2026-12-18 have no report in `docs/reviews/`; only the decision log describes them.

**Why it matters.** The project relies on documents to steer AI-written code (ADR README, `CLAUDE.md`). A wrong line in `CLAUDE.md` is read by every session.

**Recommendation.** Fix all of the above in one docs commit. Add notes rather than rewriting accepted ADRs (the project's revision rule).

**Effort:** small. **When:** now. **Needs ADR/spec change:** yes, notes in ADR 0003, 0007 (or fix the CSP instead), 0009; `CLAUDE.md`; milestones; overview.

### 11. Test strategy: strong at the bottom, thin in the middle

**Found.**
- Strong: fake-vs-real contract tests (`tests/fs_contract.rs`, `registry_contract.rs`), crash at every call in the engine and in the CLI (`crash-test` feature in CI), randomized history, the fixture harness that fails when a rule has no fixture (`tests/fixtures.rs`), the VM diff harness.
- Thin: the start-up sequence and the "needs repair blocks changes" rule are tested only through 4 CLI process tests on the real system (finding 1). There is no test that the app and the CLI behave the same, because there is nothing shared to test.
- The level-7 VM runs are manual. That is reasonable for one person, but the M3 scenarios (install, switch, partial, pristine, remove) will be run many times.
- There are three pack-tree readers (CLI, fixture harness, later the app).

**Recommendation.**
- With finding 1, move the start-up, blocked and prune-after-commit tests to the fake system, and run the crash-at-every-call loop over a whole service call (start-up included), not only `txn::apply`.
- Before M5, add one IPC contract test per command (ADR 0009 level 8) against the service with a fake system; the browser mode (milestones M5) can reuse that fake.
- Keep VM runs manual, but script the M3 scenario list as one `Invoke-VmScenario.ps1` call per scenario so a full pass is one command.
- Update ADR 0009 level 3 to name what is really used (seeded random sequences); add `proptest` only if shrinking is missed.

**Effort:** small to medium. **When:** with findings 1 and 6; IPC tests before M5. **Needs ADR/spec change:** yes, a note in ADR 0009 (level 3).

### 12. The decision log costs a lot to read and keeps growing

**Found.** `docs/decisions.md` is about 81 KB (about 20,000 tokens). `CLAUDE.md` says to read it at the start of every conversation and after every compaction. The user is on a quota-limited plan (global instructions).

**Why it matters.** That is a fixed cost on every session, and it grows with every entry. It also mixes current rules with history (VM setup details, spike logs).

**Recommendation.** Keep the log append-only, but split reading from storing: a short `docs/status.md` (current phase, open items, the rules in force, under about 2 KB) that sessions read every time, and the full log read only when a question needs history. Move long investigation details (VM setup, Sandbox debugging) into `docs/research/` and leave a one-line entry. This is the usual "ADRs plus a changelog" split.

**Effort:** small. **When:** now. **Needs ADR/spec change:** yes, `CLAUDE.md` and the log's header.

### 13. Smaller design notes

- **Single instance and the lock.** The app will hold `<state>\lock` for its whole life (spec 003 §5). Write down that the elevated helper (`--elevated-tool-step`) never takes the lock or opens the database (the parent does both), that the uninstaller cleanup takes it like the app, and that the single-instance hand-off (ADR 0003 §9, ADR 0007 §4) happens before the lock. Spec 005 / spec 008. Small.
- **The YASB pin and font list** are hard-coded in `pack::Context::current()`. M3's tool catalogue (ADR 0004 §1) should be the one source for both. Before M3. Small.
- **Fuzzing build.** `cargo-fuzz` on `winrice-core` also builds bundled SQLite. If that is slow or troublesome at M2 step 9, split `pack` into its own crate then (ADR 0009 allows it "when a boundary actually hurts"). Not before.
- **IPC types.** ADR 0010 §4 makes `tauri-specta` conditional. If the service DTOs (finding 1) derive `Serialize`, either choice works later. Decide at M5 start.

## What is sound

- The layering inside the core: `engine` reaches Windows only through `Fs`, `Registry` and `Clock`. Only `sys::win32` uses `unsafe` and `windows-sys`. `winrice-core` has no Windows dependency on Linux, and CI proves it (`core-linux`).
- `pack` is pure, takes an in-memory tree and returns a serializable report with rule ids and i18n keys. This is the right shape for the UI and for fuzzing.
- The transaction model: full snapshots, plans derived from them, compare-and-swap steps with read-back, recovery that reads the system instead of trusting the journal, append-only history, `first_seen` for "as before WinRice". It is simple to reason about and matches spec 003.
- SQLite with `STRICT` tables, `CHECK` constraints, triggers and one transaction per commit. Blob-before-row ordering. A newer schema is refused.
- `HkcuKey` makes other hives impossible to express. `Fs::replace` with a named backup makes every failure recoverable.
- The fake-vs-real contract tests and the crash-at-every-call tests are well above what most projects of this size have, and they directly back the safety promise.
- The decision log and spec discipline: almost every surprise found in code was traced back into a document.
- Not over-engineered where it counts: one core crate (not four), an enum of resource kinds (not a plugin system), plain files for blobs. Keep it that way; don't add a trait-object plugin model for resource kinds in M3.

## Questions for the user

1. **Order of work.** I suggest: findings 5 and 10 now (small); then finish M2 as planned; then findings 1, 2, 3 (bounds and progress), 6, 7 and 9 as a short "M2.5 core service" step before M3. Or do you want findings 1–2 before M2 continues?
2. **Health check failure (finding 4).** If YASB fails its health check after an apply, should history show nothing (pre-commit check, rolled back like any failed apply), or show the apply and an automatic "undone" point (commit first, then restore)?
3. **State format (finding 8).** Is it fine to keep changing schema v1 in place, and to refuse old developer state with "delete the test state", until the first public preview?
4. **Cancel (finding 3).** Should "Cancel" work only before changes start (my proposal), or also during an apply, meaning "stop and roll back"?
5. **Decision log (finding 12).** May I split it into a short `docs/status.md` that sessions read every time and the full log read on demand?
