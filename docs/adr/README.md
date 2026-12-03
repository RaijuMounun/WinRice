# Architecture decision records

Why this matters here: most code is written with AI help, and after a context reset an AI forgets why a choice was made and may "fix" it back. ADRs keep the reason next to the decision.

One file per significant architecture decision (Michael Nygard's format): context, options, decision, consequences, when to revisit, status. Until implementation starts, an accepted ADR may be revised in place with a dated revision note (decided 2026-12-04). After that, an accepted ADR is never rewritten; a changed decision gets a new ADR that supersedes the old one. `docs/decisions.md` links each one.

Facts behind these ADRs: `docs/research/2026-12-03-adr-facts.md`, `docs/research/2026-12-02-yasb-config-reference.md`, `docs/research/2026-12-03-distribution-facts.md`. All of 0001–0007 were reviewed independently before acceptance (2026-12-03). The whole set was reviewed again on 2026-12-04 (`docs/reviews/2026-12-04-preproduction-review.md`); how each finding was handled is in `docs/reviews/2026-12-04-review-resolution.md`.

| # | Title | Status |
| :- | :- | :- |
| 0001 | [App shell: Tauri 2](0001-app-shell-tauri.md) | Accepted, revised 2026-12-04 |
| 0002 | [Frontend framework: Svelte 5](0002-frontend-framework.md) | Accepted |
| 0003 | [Transactions and generations](0003-transactions-and-generations.md) | Accepted, revised 2026-12-04 |
| 0004 | [Installing tools](0004-installing-tools.md) | Accepted, revised 2026-12-04 |
| 0005 | [Fetching packs](0005-fetching-packs.md) | Accepted, revised 2026-12-04 |
| 0006 | [Performance budget](0006-performance-budget.md) | Accepted, revised 2026-12-04 |
| 0007 | [Trust boundary and external input](0007-trust-boundary-and-external-input.md) | Accepted, revised 2026-12-04 |
| 0008 | [Distribution, signing and updates](0008-distribution-signing-updates.md) | Accepted |
| 0009 | [Code structure and testing](0009-code-structure-and-testing.md) | Accepted |
| 0010 | [Persistence and core libraries](0010-persistence-and-core-libraries.md) | Accepted |
