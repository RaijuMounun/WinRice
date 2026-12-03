# WinRice

Windows rice manager (Tauri: Rust backend in `src-tauri/`, React frontend in `src/`). Public repo.

- Read `docs/decisions.md` at the start of every conversation and after every context compaction. Record each decision there when it is made.
- Phase: pre-production finished (2026-12-04); work follows `docs/milestones.md`, starting at M0. Every feature still needs an approved spec in `docs/specs/` before code.
- Research agents record everything they find, including things that look out of scope; nothing is dropped as "not useful" (it may be wanted later).
- Specs go in `docs/specs/`, ADRs in `docs/adr/`. The user approves every spec and design before implementation.
- Keep the main context small: send heavy reading to one subagent that writes its result to a file and returns a short summary.
- The existing code is a Gemini-written scaffold (see `docs/assessment/`); don't treat its patterns as conventions.
