# ADR 0002: Frontend framework

Status: Proposed (2026-12-03), waiting for the user's choice.

## Context
The UI runs in WebView2 (ADR 0001). It is a small app: a gallery, a pack detail and install plan screen, a consent screen, history/rollback, settings. It must be localized from the first line (Turkish and English; Turkish plural categories are `one` and `other`). The user dislikes React. Most code will be written with AI assistance, so the quality of generated code matters.

## Options
- **React.** Largest ecosystem and the most AI training data; heavier runtime and more boilerplate (hooks, effects). The user dislikes it.
- **Svelte 5.** Compiled, small output, little boilerplate; official create-tauri-app template. Risk: Svelte 5 "runes" are newer than much of the training data, so AI may write Svelte 4 style code; a project rule and lint catch that.
- **SolidJS.** JSX like React with fine-grained reactivity and a small runtime; official template; smallest ecosystem of the three.

Size and speed differences come from blog-tier sources only; for a UI this small, all three are fast enough in WebView2. The deciding factors are developer preference, maintainability and AI code quality.

## Decision (recommended, not yet chosen)
Svelte 5 with TypeScript, for readability and low boilerplate, with a project rule that requires runes syntax. i18n through a typed message catalogue with ICU/Fluent-style plurals (library chosen when the UI work starts).

## Consequences
- The scaffold's React components are not reused (they were a mock anyway; see the assessment).
- If AI output quality in Svelte 5 turns out poor in the first feature, revisit with a superseding ADR before the UI grows.
