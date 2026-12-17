# WinRice

Windows rice manager (Tauri 2: Rust backend in `src-tauri/` and `crates/`, Svelte 5 frontend in `src/`). Public repo.

- Read `docs/status.md` at the start of every conversation and after every context compaction. Read the `docs/decisions.md` entries for the area you touch (`status.md` says where). Record each decision in `docs/decisions.md` when it is made, and update `status.md` when the phase or an open item changes.
- Git: one branch per step or fix, a PR, a code review of the PR diff, green CI, then squash merge; never commit to `master`. Fix review findings with a failing test first.
- Phase and next step: `docs/status.md`; work follows `docs/milestones.md`. Every feature still needs an approved spec in `docs/specs/` before code.
- Research agents record everything they find, including things that look out of scope; nothing is dropped as "not useful" (it may be wanted later).
- Specs go in `docs/specs/`, ADRs in `docs/adr/`. The user approves every spec and design before implementation.
- Keep the main context small: send heavy reading to one subagent that writes its result to a file and returns a short summary.
- The existing code is a Gemini-written scaffold (see `docs/assessment/`); don't treat its patterns as conventions.
