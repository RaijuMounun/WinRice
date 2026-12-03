# ADR 0009: Code structure and testing

Status: Proposed (2026-12-03)

## Context
The core value (zero residue, never silently half-applied; vision, ADR 0003) is a claim that only tests can back. ADR 0003 already requires, for every operation kind, tests for apply, inverse, compare-and-swap refusal and a crash at every step. Most code is written with AI assistance, so structure and automated checks have to catch mistakes a reviewer might miss. The scaffold mixes logic into Tauri commands, which makes it testable only through the app (assessment). WinRice talks to things that are slow, global or dangerous to touch in a test: the real `%APPDATA%`, HKCU, the wallpaper, fonts, winget, UAC, YASB processes and the network.

## Options
- **One Tauri crate, logic inside command handlers.** Least setup; logic can only be tested with the app and the real system. Rejected.
- **A Cargo workspace with a UI-free core library and a thin Tauri shell** (chosen). The core is plain Rust, testable with `cargo test` on any Windows machine without a window.
- **A separate backend process (CLI or service) the UI talks to.** Strong isolation, but a second process, IPC and install surface for no gain at this size (ADR 0006: no process left behind). Not now; the core library makes it possible later.

## Decision

### Layout
```
Cargo workspace
  crates/winrice-core      engine: plan, journal, store, generations, operations, recovery, drift
  crates/winrice-pack      manifest parsing and the validator L1–L6 (spec 001); pure, no system access
  crates/winrice-fetch     host adapters, archive download and extraction (ADR 0005)
  crates/winrice-sys       the only crate that calls Windows: filesystem replace, registry, fonts,
                           wallpaper, processes, winget, elevation; behind traits
  src-tauri                thin shell: typed IPC commands, window, deep links; no logic
frontend (Svelte, ADR 0002) talks only to src-tauri's typed commands (ADR 0007)
```
- Dependencies point one way: `src-tauri` → `core` → `pack`, `fetch`, and the `sys` traits. `pack` depends on nothing of ours.
- **System access only through traits** in `winrice-sys` (`Fs`, `Registry`, `Fonts`, `Wallpaper`, `Processes`, `ToolInstaller`, `Elevation`). Ordering never depends on the clock (sequence numbers, ADR 0003 §5), so tests need no time fake for correctness. The real implementations call Win32; test implementations are in-memory fakes that can inject failures (sharing violation, disk full, UAC declined, crash after step k).
- The scaffold's `write_atomically` moves into `winrice-sys` as the start of the real `Fs::replace` (ADR 0003 §6).

### Test levels
1. **Unit tests** in each crate, against fakes. Every operation kind: apply, inverse, compare-and-swap refusal, idempotent replay.
2. **Crash-injection tests** for the engine: for each fixture plan with n steps, run with a fake that aborts after step k for every k in 0..n, restart recovery, and assert the system state equals either the before-state or the after-state exactly, or the engine is in "needs repair" with the pending steps named. Never anything else.
3. **Property tests** (`proptest`) for the store and generations: random sequences of apply / rollback / prune / drift keep invariants (baseline never pruned, every retained generation rebuildable offline, sequence numbers strictly increase).
4. **Validator fixture packs** in `tests/fixtures/packs/`: one pack per rule in spec 001 §6 (each command key path from research §4, each forbidden CSS form, traversal, symlink, oversize, alias bomb), each with the expected verdict. Real-world packs (later, the YASB gallery) are added as a regression set.
5. **Real-filesystem integration tests** for `winrice-sys`, in a temp directory under a test-only root (never the real `%APPDATA%`): replace with `WRITE_THROUGH`, reparse-point refusal, ACL preservation, retry on a held file handle.
6. **Fuzzing** (`cargo-fuzz`) for the untrusted parsers: manifest, YAML front door, CSS checker, archive extraction, `winrice://` grammar. Run locally and nightly, not on every push.
7. **End-to-end on Windows Sandbox** (a `.wsb` config with a script): install WinRice, apply a pack (with a real YASB install and UAC), switch, roll back, uninstall WinRice, then diff the file tree under the profile and the HKCU registry against a snapshot taken before. The diff must be empty except for an allowlist (Windows' own noise, YASB's runtime files per spec 001 §8). Run by hand before each release; also covers the "still to verify" items in decisions.md.
8. **Frontend:** `svelte-check` and `eslint-plugin-svelte` (ADR 0002), component tests with Vitest for logic-bearing components (plan screen, consent choice), and an IPC contract test that each command rejects unknown or out-of-range input (ADR 0007).

### Continuous integration
- GitHub Actions on `windows-latest`, on every push and pull request: `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test --workspace`, `cargo deny` (licences compatible with MIT OR Apache-2.0, known vulnerabilities), frontend lint, `svelte-check`, Vitest, and a release build. A red build blocks merging.
- The benchmark (ADR 0006) and Sandbox end-to-end run before each release, not on every push.
- Tests never touch the developer's real profile, registry or wallpaper; a test that needs the real system runs only in Sandbox or CI.

### Coverage rule
Instead of a coverage percentage: every operation kind, every validator rule and every IPC command has at least one test that fails if it is removed. Reviews check this list.

## Consequences
- More setup before the first visible feature (workspace, traits, fakes, CI). This is the cost of being able to prove the core value.
- Fakes can drift from real Windows behaviour; level 5 and 7 tests exist to catch that, and every bug found on real Windows gets a fake-level regression test.
- The engine can later run headless (a CLI for authors or a test harness) without changes.

## Revisit when
The crate split causes more friction than it prevents, or Windows Sandbox stops being available on the developer's edition (Windows 11 Pro today).
