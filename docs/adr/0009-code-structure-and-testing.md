# ADR 0009: Code structure and testing

Status: Accepted (2026-12-04). Revised 2026-12-04: `winrice-cli` added. Proposed (2026-12-03), revised after review (2026-12-04; findings C1, C2, I2, I3, I4, I8, I10, I19, I20, M1, M6, M8; cut-list items 5 and 6 as decided in decisions.md 2026-12-04).

## Context
The core value (zero residue, never silently half-applied; vision, ADR 0003) is a claim that only tests can back. ADR 0003 already requires, for every operation kind, tests for apply, inverse, compare-and-swap refusal and crash recovery. Most code is written with AI assistance, so structure and automated checks have to catch mistakes a reviewer might miss. The scaffold mixes logic into Tauri commands, which makes it testable only through the app (assessment). WinRice talks to things that are slow, global or dangerous to touch in a test: the real `%APPDATA%`, HKCU, the wallpaper, fonts, `msiexec`, UAC, YASB processes and the network.

## Options
- **One Tauri crate, logic inside command handlers.** Least setup; logic can only be tested with the app and the real system. Rejected.
- **A UI-free core library and a thin Tauri shell** (chosen). The core is plain Rust, testable with `cargo test` without a window. It starts as **one crate with modules**; a four-crate workspace was considered and postponed (decided 2026-12-04), because crate boundaries cost more than they give before the code exists.
- **A separate backend process (CLI or service) the UI talks to.** Strong isolation, but a second process, IPC and install surface for no gain at this size (ADR 0006: no process left behind). Not now; the core library makes it possible later.

## Decision

### Layout
```
Cargo workspace
  crates/winrice-core      one crate, modules:
    engine                 plan, journal, store, generations, operations, recovery, drift
    pack                   manifest parsing and the validator L1–L6 (spec 001); pure, no system access
    fetch                  GitHub adapter, archive download and extraction (ADR 0005)
    sys                    traits for every system access, their fakes, and (in sys::win32,
                           behind cfg(windows)) the only code that calls Windows
  crates/winrice-cli       developer and test CLI over winrice-core; no logic of its own
  src-tauri                thin shell: typed IPC commands, window, deep links, the windowless
                           entry points (ADR 0001); no logic
frontend (Svelte, ADR 0002) talks only to src-tauri's typed commands (ADR 0007)
```
- Dependencies point one way: `src-tauri` → `engine` → `pack`, `fetch` and the `sys` traits. `pack` uses nothing else of ours and nothing Windows-only, so `winrice-core` builds on Linux for fuzzing (level 6). A module becomes its own crate when a boundary actually hurts.
- **System access only through traits** in `sys` (`Fs`, `Registry`, `Fonts`, `Wallpaper`, `Processes`, `ToolInstaller`, `Elevation`, `Clock`). Ordering never depends on the clock (sequence numbers, ADR 0003 §5), but retries with backoff, rate-limit waits and log rotation do, so `Clock` (now and sleep) has a fake that tests advance by hand. The real implementations call Win32; test implementations are in-memory fakes that can inject faults: a crash at any call, sharing violation, disk full, UAC declined, a file locked for good, MSI 1618/3010.
- `Fs::replace` (ADR 0003 §6) is written from scratch in `sys::win32`; no scaffold code is reused (decided 2026-12-04).
- Persistence and the parsing libraries are chosen in ADR 0010.
- **`winrice-cli`** (added 2026-12-04, user): `validate <pack dir>`, `plan`, `apply <plan id>`, `rollback <generation>`, `status`, `history`, `doctor`, with JSON output for scripts and AI agents. It lets the developer and Claude Code test the engine without the UI, including over Remote Control, and drives the Sandbox end-to-end tests (level 7). Same rules as the app: the same plan hash is required to apply, and consent to install commands is given only in the native dialog (ADR 0007), never by a flag. In v1 it is a development tool, not shipped in the installer; shipping it is decided together with the MCP server (vision, Later).

### Test levels
1. **Unit tests** per module, against fakes. Every operation kind: apply, inverse, compare-and-swap refusal, idempotent replay.
2. **Crash-injection tests** for the engine. For each fixture plan, count every call into a `sys` trait (every system-level operation, not every step): n calls. Run once per k in 0..n with a fake that crashes at call k, restart recovery, and assert:
   - after a pure crash, the system state equals the before-state or the after-state exactly; "needs repair" is a failure here;
   - "needs repair", with the pending steps named, is accepted only when the fake also injects a persistent fault (UAC declined, a file locked past the retry budget, MSI busy).
   This catches bugs inside a step (temp file written but not renamed, renamed but not marked done).
3. **Property tests** (`proptest`) for the store and generations: random sequences of apply / rollback / prune / drift keep invariants (baseline never pruned, drift never pushes out real restore points, every retained generation rebuildable offline, sequence numbers strictly increase). These run on Windows CI with long runs before releases.
4. **Validator fixture packs** in `tests/fixtures/packs/`, each with the expected verdict:
   - one pack per rule in spec 001 §6: each command key path from research §4, each forbidden CSS form, traversal, symlink, oversize, alias bomb, each disallowed extension per folder;
   - **parser differentials:** a merge key carrying a command, `"\x24env:PATH"`, `$ENV:` in another case, a YAML 1.1 scalar (`on`, an octal), and `//` inside `url()`;
   - destructive verbs (`empty_bin`, `close_app`, `delete_desktop`, `open_cgm`) and forbidden `keybindings[].keys` (`ctrl+c`, `alt+tab`);
   - stripping that would leave a dangling widget reference or a `CustomWidget` without `exec_options`: the output config must still pass L3;
   - one gallery theme with deprecated keys.
   Real-world packs (later, the YASB gallery) are added as a regression set.
5. **Real-filesystem integration tests** for `sys::win32`, in a temp directory under a test-only root (never the real `%APPDATA%`): replace followed by a recovery re-check of the hash, symlink and junction refusal, a OneDrive cloud placeholder (allowed when it can be read, refused with the specific message when it can't), ACL preservation, retry on a held file handle.
6. **Fuzzing** with `cargo-fuzz` (it runs only on Unix-like systems and needs a nightly compiler) of the `pack` parsers: manifest, YAML front door, CSS checker, archive extraction, `winrice://` grammar. It runs once before the first public release, on an `ubuntu-latest` job (or WSL), and again when a parser changes substantially. Crashes found become fixtures in level 4.
7. **End-to-end on Windows Sandbox** (a `.wsb` config with a logon script). *Amended 2026-12-08: level 7 runs in a Hyper-V VM with checkpoints instead, because the Sandbox is broken on the developer PC (`docs/decisions.md`, "Hyper-V test VM replaces Windows Sandbox"). The scenarios, diff and allowlist rules below are unchanged.* Scenarios: install WinRice, apply a pack with a real YASB install through `msiexec` and UAC, check the bar is running, switch, roll back, uninstall WinRice with and without "Delete app data", and a manual reinstall over an existing install. Then diff the file tree under the profile and the HKCU registry against a snapshot taken before. The allowlist is Windows' own noise plus the rows of spec 001 §8's residue contract for that scenario ("WinRice installed YASB" versus "the user's YASB"), so residue that the contract says WinRice removes fails the test. A second, non-admin account covers the standard-user UAC path and the other-profile check (ADR 0004 §4); if Sandbox can't show a UAC credential prompt for a standard user, this scenario runs in a Hyper-V VM instead (to verify). Run by hand before each release; also covers the "still to verify" items in decisions.md.
8. **Frontend:** `svelte-check` and `eslint-plugin-svelte` (ADR 0002), component tests with Vitest for logic-bearing components (plan screen, consent choice), and an IPC contract test that each command rejects unknown or out-of-range input (ADR 0007).

### Continuous integration
- GitHub Actions on `windows-latest`, on every push and pull request: `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test --workspace --locked`, `cargo deny` (licences compatible with MIT OR Apache-2.0, known vulnerabilities), frontend lint, `svelte-check`, Vitest, and a release build. A small `ubuntu-latest` job builds `winrice-core`, lints it and runs every test that doesn't need Windows (the engine against the fake system, the database, the store, the `pack` code), which keeps it buildable for fuzzing. A red build blocks merging.
- The benchmark (ADR 0006) and Sandbox end-to-end run before releases, not on every push.
- Tests never touch the developer's real profile, registry or wallpaper; a test that needs the real system runs only in Sandbox or CI.

### Coverage rule
Instead of a coverage percentage: every operation kind, every validator rule and every IPC command has at least one test that fails if it is removed. Reviews check this list.

## Consequences
- More setup before the first visible feature (traits, fakes, CI). This is the cost of being able to prove the core value.
- Crash tests at every system call run many cases per plan; fixture plans stay small to keep CI fast.
- Fakes can drift from real Windows behaviour; level 5 and 7 tests exist to catch that, and every bug found on real Windows gets a fake-level regression test.
- The engine can later run headless (a CLI for authors or a test harness) without changes.

## Notes (2026-12-18, architecture review)
- **Layout as built:** the engine doesn't use `pack`, and the tool adapter (spec 005) stays separate from the engine (decision of 2026-12-07). From M2.5 on: `src-tauri` and the CLI → `winrice_core::app::Engine` → `engine`, `pack` and the adapter → the `sys` traits.
- **Shared pure modules:** `pack` may use pure modules of the core that touch no system (the Windows name rules and case folding, `winname`), never `engine` or `sys`'s system access. Validator, extractor and engine then agree on what a valid and "the same" name is.
- **Level 3:** the property tests are hand-written seeded sequences (8 seeds × 60 operations), not `proptest`.
- **Tests on the developer PC** may write `HKCU\Software\WinRice-Test` (spec 003 §9) and nothing else in the real registry.

## Revisit when
The single crate causes compile-time or boundary problems, `cargo-fuzz` gains Windows support, or Windows Sandbox stops being available on the developer's edition (Windows 11 Pro today).
