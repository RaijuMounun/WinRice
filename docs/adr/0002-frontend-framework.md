# ADR 0002: Frontend framework: Svelte 5

Status: Accepted (2026-12-03)

## Context
The UI runs in WebView2 (ADR 0001). It is a small app: a gallery, a pack detail and install plan screen, a consent screen, history/rollback, settings. Visual quality comes first (ADR 0001). It must be localized from the first line (Turkish and English; Turkish plural categories are `one` and `other`). Most code is written with AI assistance, so the quality of generated code matters. The user has no objection to React (an earlier note saying otherwise was a misreading); the user prefers Svelte if its risks are manageable.

## Options
- **React.** Largest ecosystem and the most AI training data; more boilerplate (hooks, effect dependency arrays, memoization) and a larger runtime.
- **Svelte 5.** Compiled, small output, little boilerplate, readable components; official create-tauri-app template; component libraries exist (for example shadcn-svelte / Bits UI). Risk: Svelte 5 "runes" (`$state`, `$derived`, `$props`, `$effect`) replaced Svelte 4 syntax, and AI tools sometimes still write Svelte 4 style code.
- **SolidJS.** JSX with fine-grained reactivity and a small runtime; official template; smallest ecosystem of the three.

Size and speed differences come from blog-tier sources only; for a UI this small all three are fast enough. The deciding factors are readability, maintainability and AI code quality.

## Decision
Svelte 5 with TypeScript (user, 2026-12-03, on the condition that the syntax risk is controlled). Controls:
1. Project rule (in `CLAUDE.md` and a frontend rules file): runes only; no `export let`, `$:`, `on:event`, stores for component state, or `createEventDispatcher`.
2. `svelte-check` and `eslint-plugin-svelte` run in CI and before every commit; Svelte 4 patterns fail the build.
3. The official Svelte documentation for AI tools is given to the coding agent when frontend work starts (to verify then: the `llms.txt` docs and the official Svelte MCP server).
4. i18n through a typed message catalogue with ICU-style plurals; the library is chosen when UI work starts. Case changes and sorting always use the active locale (`toLocaleUpperCase('tr')`, `Intl.Collator`), never locale-free `toUpperCase`, because Turkish has dotted and dotless i (i/İ, ı/I).

## Consequences
- The scaffold's React components are not reused (they were a mock; see the assessment).
- If generated Svelte code is poor in the first UI feature despite the controls, a superseding ADR revisits the choice before the UI grows.
