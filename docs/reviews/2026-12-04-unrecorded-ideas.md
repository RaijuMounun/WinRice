# Unrecorded ideas from the pre-production conversation

Source: conversation 91129d85 (2026-11-17 to 2026-12-04), all 45 user messages and all assistant replies from 2026-12-02 onward, checked against `docs/decisions.md`, `docs/vision.md`, `docs/specs/`, `docs/adr/`, `docs/milestones.md`, `docs/research/` and `docs/reviews/`. The WinRice conversation is almost fully recorded; the gaps below are small. Quotes are translated from Turkish.

## Missing

| Idea | Raised by / approved? | Quote | Suggested place |
| :- | :- | :- | :- |
| **Monetization.** The user wants WinRice open source but needs to start earning money (not necessarily from this project). The assistant had not answered when the transcript ends (last entry is the user's message). | User, open question, no answer or decision yet | "I really want it open source but I also want to make money, in fact I need to... I don't have to earn from this project, but I need to start earning money." | `docs/decisions.md` "Open" (new item: funding model, to be researched), then a short "Funding" section in `docs/vision.md` once decided. Constraint to record: stays MIT OR Apache-2.0 open source; no paywalled core features without a decision. |
| **Focus-aware hotkeys (game mode) for the whkd feature.** Hotkeys such as Alt+S (open Spotify) fired while playing Bannerlord. The user's preferred behaviour: ignore the hotkeys while a game window is focused, not just while it is running. A small watcher was built outside WinRice. | User raised it (it was about the user's own whkd setup, though it starts with "in WinRice..."); approved the focus-based approach and the fix ("Yes, do it") | "Focus-based would be nice. We can do it that way... Alt+S... I press S to go back and Spotify opens." | `docs/vision.md` "Later", on the whkd line: whkd hotkey UI gets a per-app or per-game exclusion ("pause hotkeys while this app is focused"). Also a note in `docs/decisions.md` that if it needs a watcher process, it follows the "small separate headless process, only if a feature needs it" rule (decisions 2026-12-02 interview, tray/background). |
| **Why ADRs matter for AI work** (the user's own explanation: after a context reset the AI forgets why an architecture choice was made and rewrites it). This is the stated purpose of the ADR system. | User, approved ADRs on this basis | "...the context window fills, an architectural decision made for a specific reason is forgotten and that part is rewritten from scratch, and we search for where the problem is. Nice, I like it." | `docs/adr/README.md` intro (one sentence of purpose; the project `CLAUDE.md` only says to read decisions.md). Optional. |
| **Name of the design patterns behind generations**: command pattern (operations with recorded inverses) plus memento (stored previous state); the Prince of Persia rewind is event sourcing. The user asked which pattern it was. | User asked; assistant named them; no decision, only vocabulary | "I think this existed in game development too. It was a pattern... time rewind in a Prince of Persia game." | `docs/adr/0003-transactions-and-generations.md` context section, one line, so future readers and AI sessions find the standard terms. Optional. |
| **Research-report preference: record everything, never drop an item as "not useful".** The user asked the spec-research agent to be exhaustive because features might be added later. | User, process preference | "Let the agent do comprehensive research for the spec. It shouldn't say 'this won't help us'. Maybe we'll want to add it later." | Project `CLAUDE.md` or `docs/decisions.md` Workflow entry (applies to future research briefs). Low priority. |

## Recorded

- Core value: clean, conflict-free apply, switch, remove, zero residue; the CachyOS motive: `decisions.md` "Core value"; `vision.md` Problem, Core value.
- Target user (does not know rice or the tools; marketing is not a design input): `decisions.md` "Pre-production interview answers"; `vision.md` Target user.
- YASB first, komorebi low priority, other tools later: `decisions.md` interview; `vision.md` MVP and Later.
- whkd hotkey UI: `vision.md` Later, `decisions.md` vision entry. (Only the one line; see the game-mode gap above.)
- Performance of the app and of the tools; costly animations off by default: `vision.md` Principle 4; `adr/0006`; validator performance layer in spec 001.
- Packs are declarative, no script run without consent; consent screen with the safe default and its cost stated; scripts allowed with consent; progressive disclosure: `decisions.md` 2026-12-02 entries; `vision.md` Principle 2; spec 002 F4.
- No curated catalog, Obtainium-style GitHub link, pinned commit; GitHub topic discovery later: `decisions.md` interview; `vision.md` Later.
- Uninstall includes tools WinRice installed, but never a tool the user had before: `decisions.md` interview; `vision.md` Principle 3.
- No tray or background process; prefer features of tools or Windows (wallpaper rotation via YASB): `decisions.md` 2026-12-02 "Vision v0.1 approved".
- Export my setup as a pack: `vision.md` Later.
- Publish from the app (GitHub sign-in, create repo, `winrice-theme` topic): `vision.md` Later; `decisions.md` 2026-12-02.
- Not asking for commit and push permission: user memory file, `decisions.md` is silent (intended; not a project doc).
- One YASB tool with automatic upgrade and downgrade, a note instead of a question, ask once if user-installed: `decisions.md` 2026-12-02 "Approved: command consent..."; `adr/0004`.
- Localization from the start, Turkish and English, backend returns error codes; Turkish i/I casing: `decisions.md`; `adr/0002` §4.
- Install a single part of a pack: `decisions.md` "Consent wording explains consequences; single components installable"; spec 001 (slots).
- JSON manifest; identity is the location (`owner/repo`, host-qualified, other git hosts possible): `decisions.md` "Spec 001 approved"; spec 001.
- Official YASB gallery import (72 themes, also as test set): `decisions.md`; `milestones.md` M7.
- Repo with one pack or a collection of packs: `decisions.md` "Spec 001 approved"; spec 001 §4.2.
- Generations model (append-only, rollback creates a new generation, whole-file content-addressed store, manual-change capture, format versioning): `decisions.md` 2026-12-02 "Generation history, variants, install links"; `adr/0003`.
- Variants for colour palettes, and palette templating as the long-term model: `decisions.md` 2026-12-03 entries; spec 001; `vision.md` Later.
- `winrice://install/...` link with one-click confirmation: `decisions.md`; `adr/0007`; `milestones.md` M4.
- Svelte 5 (the React misreading corrected), visual quality first: `adr/0001`, `adr/0002`; `decisions.md` 2026-12-03.
- Positioning "make Windows yours, safely", hybrid look, accent follows active theme, 30 restore points: `decisions.md` 2026-12-03 "Spec 002"; spec 002 §6; `milestones.md` M8.
- Whole-set independent review, winget replaced by pinned MSI, commands kept in v1, no hard cut of v1: `decisions.md` 2026-12-04 entries; `docs/reviews/`.
- Uninstall asks, default is go back to Before WinRice: `decisions.md` 2026-12-04; `adr/0008` §6; spec 002 F12.
- `write_atomically` is rewritten, not reused: `decisions.md` 2026-12-04; `adr/0003`, `adr/0009`.
- MCP idea split into `winrice-cli` in v1 (dev tool, Windows Sandbox for real applies, UI checked in a browser with a fake backend for phone work) and MCP server after v1 with safety rules: `decisions.md` 2026-12-04; `adr/0009`; `vision.md` Later.
- Windows Sandbox testing and zero-residue diff: `adr/0009`; `milestones.md`.
- Workflow (no Superpowers, built-ins, decisions.md reread after compaction, small main context): `decisions.md` Workflow; project `CLAUDE.md`.
- Competitor note (OttoRice) and "no more competitor analysis": `decisions.md`; `vision.md`.
- Licence and privacy (no telemetry, "Copy diagnostic info"): `decisions.md` 2026-12-03.
- Clickable prototype with Claude design artifacts, no paid tools: `decisions.md` Open item 3; `milestones.md` M5.
