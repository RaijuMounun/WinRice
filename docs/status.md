# WinRice: where things stand

Read this at the start of every conversation and after every compaction. It is short on purpose. History and reasons live in `docs/decisions.md` (the full log, newest first); read the entries for the area you are about to touch, not the whole file.

## Now (2026-12-31)

- **Phase:** M2 (packs and the validator, spec 004), **all 9 steps done**. Steps 1–7: the manifest, L1–L6, the command list, stripping, canonical outputs, rendering and `winrice validate` (PRs up to #22). Step 8: the PyYAML and CSSProcessor harnesses and the gallery regression set (#24–#26). Step 9 (#28–#33): install plan data (spec 004 §9), the 200 ms budget (27.7 ms developer PC, 34.3 ms CI), five cargo-fuzz targets (`fuzz.yml`, by hand) and a clean 30-minute run of each (run 53027304889), after fixing what the earlier runs found. **Now: the M2 milestone review** (security against ADR 0007, architecture against the ADRs and specs, performance; two reviewers on different models; a full mutation run with its score), then M2.5. Still open from step 7: §13's walk of the without-commands output for command keys, and the spec 005 notes on rendered folders in commands (decisions 2026-12-26, step 7e).
- **Then:** M2.5 core service (`docs/milestones.md`), then M3 (spec 005 first).
- **Done:** pre-production, M0 (skeleton, CI, VM, all spikes), M1 (engine, CLI, done condition in the VM).

## Rules in force

- Every feature needs an approved spec in `docs/specs/` before code; the user approves every spec and ADR change.
- Git: one branch per step or fix, a PR, a code review of the PR diff by a fresh subagent that did not write it, green CI (including mutation testing of the diff), then squash merge. Never commit to `master`. Review findings are fixed with a failing test first.
- Record each decision in `docs/decisions.md` when it is made (append, newest first; supersede, don't rewrite). Update this file when the phase, the next step or an open item changes.
- Heavy reading goes to one subagent that writes its result to a file. The user is on the Pro plan.

## Where to read before touching an area

| Area | Read |
| :- | :- |
| Engine, state, transactions | spec 003, ADR 0003, ADR 0010; reviews `docs/reviews/2026-12-08-*`, `2026-12-18-post-m1-*` |
| Validator (`pack`) | spec 004, spec 001, ADR 0010; decisions from 2026-12-15 on |
| Code layout and tests | ADR 0009 (with its 2026-12-18 notes), `docs/reviews/2026-12-18-architecture-review.md` |
| VM and Sandbox tools | the help header of each `tools/vm/*.ps1`, `tools/sandbox/README.md`; decisions 2026-12-08 to 2026-12-14 |
| UI and flows | spec 002, ADRs 0001, 0002, 0007 |
| Tool installs (M3) | ADR 0004, spikes in `docs/research/` |

## Open items

- **YASB's Python validators (M2, before step 9):** `docs/research/2026-12-23-yasb-python-validators.md` lists 9; 4 refuse input the schema lets through (bar `width`, audio visualizer `edge_fade` and `freq_min < freq_max`, unique quick-action ids) and 2 `time` fields. Three rewrite old input the schema refuses (`servers` string list, the VSCode icon keys, which DP now drops before YASB would copy them into `icons`, and notes `copy_icon`). Each becomes a rule or a recorded difference in a later M2 step.
- **Gallery import (M7, user's call):** 43 of the 61 rejected gallery themes fail only L4-023 (a real API key) or L4-025 (the author's own absolute paths). Decide before M7 whether import keeps rejecting them or clears those fields and asks the user (recommended).
- **No measurement on ADR 0006's reference machine yet** (Windows, 4 cores, 2020+); CI's Linux runner stands in (decisions 2026-12-31, step 9b).
- **Quality plan (2026-12-18):** mutation testing runs on every PR (`--in-diff`) and the baseline's missed mutants are all closed (decisions 2026-12-18); coverage (`cargo-llvm-cov`) still to add; PR reviews run in a fresh subagent; security reviews at the end of M2 and before M4; Windows end-to-end CLI tests in M2.5.
1. **Registry symbolic links** (due with spec 005): refuse `REG_LINK` keys at every level before packs or the adapter can name registry keys.
2. **VM no-op baseline:** 43 rows of Windows background noise from 2026-12-18 need allowlist entries.
3. **Architecture review findings** not yet scheduled in a milestone: 4 (M3 model questions, in spec 005), 8 (migrations, before M6), 11 (middle test layer), 13 (smaller notes).
4. **Monetization:** open, nothing decided (decisions, Open 7).
5. **UI:** the custom title bar is decided in the UI prototype; 2–3 visual directions before M5.
