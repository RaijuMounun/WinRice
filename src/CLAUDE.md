# Frontend rules (Svelte 5, ADR 0002)

- Runes only. `svelte.config.js` forces runes mode, so `export let` and `$:` don't compile. Also don't use `on:event` (use `onclick`), `createEventDispatcher` (use callback props), `<slot>` (use snippets and `{@render}`), or stores for component state (use `$state` in `.svelte.ts` modules).
- Props: `let { a, b = 1 }: Props = $props();`. Derived values: `$derived` / `$derived.by`, never `$effect` that sets state. `$effect` only for real side effects (DOM, timers, IPC subscriptions), with cleanup.
- Read the official Svelte docs for AI (`https://svelte.dev/llms.txt`, or the Svelte MCP server if installed) before writing non-trivial components.
- The UI never sends paths, commands or registry keys to Rust. It calls typed commands that refer to backend-held objects such as a plan id (ADR 0007).
- Every user-visible string goes through the i18n catalogue (TR and EN). No string concatenation for sentences; use ICU messages with plurals. Case changes and sorting use the active locale (`toLocaleUpperCase(locale)`, `Intl.Collator`); ESLint rejects `toUpperCase` / `toLowerCase`.
- Accessibility: every control works by keyboard, has a visible focus ring and an accessible name; contrast meets WCAG AA; respect `prefers-reduced-motion`.
- No remote resources (scripts, styles, fonts, images): the CSP blocks them (ADR 0007).
- Before committing: `npm run lint` and `npm run check` must pass (CI runs both).
