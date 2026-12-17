# WinRice v1 milestone plan

Status: approved by the user, 2026-12-04.
Inputs: `docs/vision.md` (MVP), specs 001–002, ADRs 0001–0010, `docs/decisions.md`.

## How we build

- **Riskiest first.** The core value (zero residue, never silently half-applied) is proven before the UI exists. The engine is driven by `winrice-cli` (ADR 0009) until the UI arrives, so every milestone can be tested from a terminal, including over Remote Control.
- **Each feature gets its own spec before code** (`docs/specs/`), approved by the user. A milestone lists the specs it needs.
- **Every milestone ends green:** CI passes (ADR 0009), the milestone's demo works, `docs/decisions.md` is updated, and anything learned that changes an ADR is written down before the next milestone starts.
- **Real system changes run in Windows Sandbox**, never on the developer's desktop. Since 2026-12-08 this means a Hyper-V test VM with checkpoints, since the Sandbox is broken on the developer PC (`docs/decisions.md`, "Hyper-V test VM replaces Windows Sandbox"); "Sandbox" below means that VM.
- No dates: the user is not in a hurry. Order matters, not speed.

## Milestones

### M0. Clean start and spikes
Goal: a clean repository and answers to the facts we haven't verified yet.
- Remove the whole Gemini scaffold, including `write_atomically` (rewritten from scratch in M1 with its tests). Rewrite the README to match the vision.
- Create the workspace layout (ADR 0009): `winrice-core`, `winrice-cli`, `src-tauri`, Svelte frontend. Set the licence fields, the bundle identifier, the Svelte 5 rules file and lint config (ADR 0002).
- CI on `windows-latest`: fmt, clippy, tests, `cargo deny`, frontend lint and `svelte-check`.
- Windows Sandbox harness: a `.wsb` config and a script that snapshots the profile and HKCU, runs a scenario and diffs.
- **Spikes** (throwaway code, findings written to `docs/research/`): Mica/Acrylic in Tauri 2; the YASB MSI's install, upgrade, downgrade and uninstall leftovers; UAC for a standard user in Sandbox; GitHub archive download by commit SHA; whether the YAML parser and `cssparser` handle the fixtures (ADR 0010; `saphyr-parser` was replaced by `libyaml-safer` on 2026-12-07).
- Specs: none (setup work).
- Done when: CI is green on an empty skeleton, the Sandbox harness produces an empty diff for a no-op scenario, and every spike has a written answer.

### M1. Engine: transactions on files and registry
Goal: the heart of ADR 0003 works with fakes and on real files.
- `sys` traits and fakes with fault injection; `Fs::replace` on real Windows; HKCU registry operations.
- SQLite state (ADR 0010): journal, content-addressed store, generations, baseline, pruning by reachability.
- Apply, rollback, recovery after a crash, compare-and-swap inverses, "needs repair".
- CLI: `plan`, `apply`, `rollback`, `status`, `history` on hand-written test plans.
- Specs: 003 engine and state format.
- Done when: crash-at-every-step tests and the generation property tests pass, and a CLI apply and rollback of a file-and-registry plan leaves an empty Sandbox diff.

### M2. Packs and the validator
Goal: WinRice can read any pack and say exactly what it would install.
- Manifest parsing, layers L1–L6, the command list, stripping, WinRice's own canonical YAML and CSS output (spec 001 §6).
- Fixture packs for every rule; parser-differential fixtures (YAML and CSS).
- CLI: `validate <pack dir>` with the plan of what would be installed and which widgets lose commands.
- Specs: 004 validator rules and fixtures.
- Done when: every fixture gets its expected verdict, typical pack validation is under 200 ms (ADR 0006), and a fuzzing run on Linux finds no crash.

### M2.5. Core service (added 2026-12-18, from the architecture review)
Goal: the engine has one front door that the CLI and the app both use, before M3 adds long-running steps.
- `winrice_core::app::Engine`: start-up order, the needs-repair block, saved plans, labels and pruning move out of the CLI (review finding 1).
- Engine errors as stable codes with arguments, like validator findings, so the UI can translate them (finding 2).
- `Send + Sync` on the `sys` traits and a progress sink (finding 3); the pack ingestion path in the core (finding 6); logging (finding 7); a narrow public API, `sys::fake` behind a `test-support` feature (finding 9).
- Specs: ADR 0009 and spec 003 notes; ADR 0011 (app runtime model: one engine worker thread, progress events, cancel only before the journal is written) can wait until before M5.
- Done when: the CLI is a thin shell over `Engine`, every engine error has a code, and all tests pass unchanged in what they check.

### M3. YASB end to end (from a local folder)
Goal: the first real "apply a theme" on a real Windows, from the CLI.
- YASB slot: stop, write, start, health check and roll back if YASB exits (spec 001 §7, ADR 0003 §7).
- Wallpaper slot, fonts from the allowlist, drift detection, the "managed by YASB" wallpaper mode.
- Pinned YASB install, switch and removal through `msiexec` with elevation, elevated step first (ADR 0004).
- Consent: "install with commands" through the native dialog (ADR 0007), scripts copied only then.
- Specs: 005 YASB adapter and tool installs.
- Done when: in Sandbox, from a local pack folder: install YASB, apply, switch to another pack, apply one part only, roll back to "Before WinRice", remove YASB; every step ends with the expected diff, and the performance targets of ADR 0006 are measured.

### M4. Fetching and links
Goal: packs come from GitHub links.
- GitHub adapter: identity parsing, archive by commit SHA, fork check, extraction limits, rate-limit messages (ADR 0005).
- `winrice://` registration and parsing (ADR 0007), single instance.
- Pack updates shown as a plan (spec 002 F11), repo-jacking checks.
- Specs: 006 fetching and links.
- Done when: CLI installs a real public test pack by link in Sandbox, an update to that pack shows the right plan, and malformed links and archives are refused by tests.

### M5. The app
Goal: everything above, for a person who never opens a terminal.
- First, the clickable prototype (Claude design artifact) from spec 002, approved by the user; design tokens come from it. (The prototype can be done earlier, any time after this plan is approved, because it needs no code.)
- Svelte UI with i18n (TR/EN), flows F1–F12, typed IPC (ADR 0010), the locked-down WebView (ADR 0007), keyboard and screen-reader support.
- Browser mode against a fake backend, for UI checks without touching the system.
- Specs: 007 UI architecture and i18n; one short spec per screen group if needed.
- Done when: every flow of spec 002 works in Sandbox through the UI, cold start is under 1.5 s, and an accessibility pass (keyboard only, contrast AA, Narrator labels) finds no blocker.

### M6. Distribution and first public preview
Goal: other people can install and remove WinRice safely.
- NSIS per-user installer, uninstall cleanup with the question (ADR 0008 §6), updater with the offline key, release workflow.
- Privacy statement and code-signing policy page; README for users.
- **First public preview** (unsigned, marked as preview), then the SignPath Foundation application, which needs a public release.
- Specs: 008 installer, uninstall and updates.
- Done when: in Sandbox, install, update, both uninstall answers, silent uninstall and a manual reinstall each end with the expected diff, and the preview is on GitHub Releases.

### M7. YASB gallery import
Goal: lots of real themes, and a large real-world test set (spec 001 §10).
- Fetch a gallery theme, generate its manifest, run the full validator, apply.
- Specs: 009 gallery import.
- Done when: a sample of gallery themes imports, and every one that fails has a clear reason; failures that are WinRice's fault are fixed.

### M8. Polish and v1.0
Goal: release.
- The app accent follows the active theme's palette, with the contrast fallback (spec 002 §6).
- Performance benchmark against ADR 0006, fixes; the 20% regression gate becomes active after this release.
- Signed release (SignPath, or Certum if SignPath declined), winget manifest.
- Done when: the v1 definition of done below holds.

## v1 definition of done
- Every MVP item in `docs/vision.md` works through the UI.
- Spec 001 §11 acceptance tests pass.
- The Sandbox end-to-end suite (ADR 0009 level 7) passes with an empty diff for every scenario, both with a YASB that WinRice installed and with the user's own YASB.
- ADR 0006 targets are met on the reference machine and the developer's PC, with both numbers recorded.
- Releases are signed, updates work, and uninstalling with the clean-up answer leaves nothing behind.
- Turkish and English are complete.
