# WinRice current-state assessment (2026-12-02)

Scope: all tracked and uncommitted code (Rust in `src-tauri/`, React in `src/`, `.agents/rules/`). Read-only review; nothing was edited.

## Overall verdict

This is a **scaffold with a thin, partly good file-IO layer on top**, not a prototype of the product. About 1,100 lines of source in total. The core value (transactional, zero-residue apply/rollback across multiple files) **does not exist yet**. What exists is three single-file helpers (atomic write, snapshot, restore) and a template render call. The IPC commands are stubs that check magic strings. The frontend is a hardcoded mock gallery whose Apply button does not apply anything.

Keep as starting points: `atomic.rs`, `renderer.rs`, the `AppError` pattern, `ErrorBoundary`, the Vite/Tauri skeleton. Rewrite or delete almost everything else.

## Build and test results

| Command | Result |
|---|---|
| `cargo test` (src-tauri) | Builds. 24 passed, 0 failed, 0 ignored. 1 warning (`greet` dead code). |
| `cargo clippy --all-targets` | Only the same `greet` dead-code warning. Clippy does not catch the real problems below. |
| `npx tsc --noEmit` | Passes (exit 0). |
| `npx vitest run` | Fails: "No test files found". Vitest 5, jsdom and Testing Library are installed, but there is no test file, no vitest config and no `test` npm script. |
| App launch (`tauri dev`) | Not run. Runtime claims about capabilities are derived from the generated ACL manifest (`src-tauri/gen/schemas/acl-manifests.json`), not observed. |

Green tests mean little here; see "Test quality".

## Per-file verdicts

### Rust (`src-tauri/`)

| File | Verdict | Reason |
|---|---|---|
| `src/file_manager/atomic.rs` | **Refactor** | Correct basic pattern (temp file in same dir, `sync_all`, `persist`). The hard-link test is a genuinely good behavioural test. Lacks Windows hardening (problem 3). |
| `src/file_manager/backup.rs` | **Rewrite** | A snapshot is just a random-named sibling file in the user's config dir. No manifest, hash, ownership record or cleanup. Cannot represent "file did not exist before". Empty `BackupManager` struct is dead (`backup.rs:4`). |
| `src/file_manager/rollback.rs` | **Rewrite** | Single-file copy-back. No verification, no deletion of files the apply created, no multi-file semantics. Duplicates the atomic.rs logic instead of calling it. |
| `src/file_manager/mod.rs` | **Refactor** | Two unused error variants (`BackupError`, `RollbackError`, `mod.rs:11-14`). Fine as a shell. |
| `src/template_engine/renderer.rs` | **Refactor** | Tera `one_off` with autoescape off is the right choice for config files; a missing variable fails loudly (tested). But it is a 10-line wrapper: no per-format value escaping (a value containing `"` or `\` breaks TOML/JSON/YAML), no template files, no theme-pack schema. `render_and_deploy` writes one file only. |
| `src/template_engine/mod.rs` | **Refactor** | `FileError(String)` discards the `io::ErrorKind`, which a retry-on-lock policy needs. |
| `src/commands.rs` | **Rewrite** | Stubs (problem 1). |
| `src/error.rs` | **Refactor** | `thiserror` plus manual `Serialize` is the standard approach. But it serialises only a display string, so the frontend cannot branch on error kind, and IO messages can leak absolute paths. |
| `src/state.rs` | **Rewrite** | A `RwLock<String>` with a theme name that is never persisted. Not a state model for applied packs. Tests only check that a lock stores a string. |
| `src/lib.rs` | **Refactor** | `greet` is dead scaffold (`lib.rs:8-11`). A fatal startup error is written to `tauri_fatal_crash.log` in the CWD and then swallowed, so the process exits 0 (`lib.rs:26-28`). Log level hard-coded to Debug. |
| `src/main.rs` | **Keep** | Standard. The agent-note comment can go. |
| `Cargo.toml` | **Refactor** | Package/lib name `tauri-app`, authors "you". `thiserror = "1.0"` (2.x is current). `env_logger` and `chrono` are declared but unused (grep finds no use). `regex` is used only for one trivial check. `tokio` is added directly although Tauri ships its own async runtime. |
| `tauri.conf.json` | **Refactor** | productName, identifier and title still `tauri-app`. `csp: null`. `decorations: true` conflicts with the custom titlebar. |
| `capabilities/default.json` | **Refactor** | Not over-broad (good), but also insufficient for the frontend (problem 5). Includes `opener:default`, which nothing uses. |
| `build.rs` | **Keep** | Standard. |

### Frontend (`src/` and root)

| File | Verdict | Reason |
|---|---|---|
| `src/App.tsx` | **Rewrite** | Six hardcoded themes with Unsplash hotlinks and invented colours (`App.tsx:8-56`). "Active" is matched by display name. Mixes window-show logic, data and layout. |
| `src/main.tsx` | **Keep** | Standard bootstrap. Provider nesting will change. |
| `src/contexts/ThemeContext.tsx` | **Rewrite** | One global `loading` and `error` shared by every operation. Three near-identical try/catch blocks. `err: any`. Context value not memoised. Exposes `applyTemplate` and `rollback`, which nothing calls. |
| `src/services/ipc.ts` | **Refactor** | A thin typed wrapper over `invoke` is a fine pattern. The `ThemeState` type is hand-written, not derived from Rust. Will change with the backend contract. |
| `src/components/ThemeCard.tsx` | **Refactor** | Reasonable presentational component. "Preview" has no handler. Remote image. No aria labels or test ids. |
| `src/components/ColorPaletteStrip.tsx` | **Keep** | Tiny and pure. |
| `src/components/ErrorBoundary.tsx` | **Keep** | Correct class boundary. |
| `src/components/Sidebar.tsx` | **Delete** | Entirely static: no routing, no handlers, a fake "Pro User / Premium" footer, inline SVG path strings. |
| `src/components/Titlebar.tsx` | **Rewrite** | Custom titlebar while native decorations are on. Needs window permissions the capability does not grant. Maximize button shows a hamburger-style icon. Names the product "WinRice Pro". |
| `src/index.css` | **Refactor** | Fine content, but uses the `@config` bridge to a v3-style config. |
| `src/App.css` | **Delete** | 116 lines of leftover create-tauri-app CSS, not imported anywhere. |
| `src/assets/react.svg`, `public/tauri.svg`, `public/vite.svg` | **Delete** | Template leftovers. |
| `tailwind.config.js` | **Delete** | Tailwind 4 needs no `content` list; the colour overrides add nothing. |
| `postcss.config.js` | **Refactor** | Tailwind 4 plus `autoprefixer` is redundant; `@tailwindcss/vite` is the usual route. |
| `vite.config.ts` | **Keep** | Stock Tauri template config. No `test` block. |
| `package.json` | **Refactor** | Name `tauri-app`. Test tooling installed but unused, no `test` script. |
| `tsconfig*.json`, `index.html` | **Keep** | Stock. |
| `.agents/rules/*.md` (6 files) | **Delete from repo** | Rules for another tool (codegraph, "superpowers" skills, a multi-agent review loop). Aspirational and largely not followed (see problem 6). Useful only as a record of what the previous tool was told. |

## Top problems (with evidence)

### 1. The IPC commands are fakes, and the tests prove the fakes
- `commands.rs:72-74`: a template "does not exist" only if its name equals the literal `non_existent_template`. `commands.rs:82-84`: a backup is "not found" only if the id equals `invalid_backup_id`. Tests at `commands.rs:119-123` and `131-135` assert exactly those magic strings. They are tautologies.
- `commands.rs:21-23`: `apply_template` renders the literal `"dummy content string"` with an empty context into `./<name>.rendered`, relative to the process CWD.
- `commands.rs:37-39`: `rollback_system` always restores onto a hard-coded relative `system.toml`, and treats the frontend-supplied `backup_id` as a filesystem path. There is no backup registry, so the caller picks the path.
- `commands.rs:12-14, 59-65`: `update_theme` only sets an in-memory string. The UI Apply button calls this (via `setTheme` in `App.tsx`), so **clicking Apply applies nothing**, and nothing survives a restart.

### 2. No transaction, no multi-file atomicity, no journal
- Every helper is single-file. Nothing applies N files and rolls all back if the Nth fails. No manifest records what a pack changed, so "zero residue" cannot be verified.
- `backup.rs:8-14` errors when the target is missing, so files a pack creates (no prior version) cannot be backed up, and rollback cannot know to delete them.
- `backup.rs:19-27`: snapshots are written next to the target as `<name>_backup_XXXXXX` and `keep()`-ed with no registry or cleanup. This leaves exactly the residue the product promises not to leave, inside the tools' config folders.
- A crash between steps leaves a half-applied state and no recovery record on disk. State is in memory only (`state.rs:17-19`).

### 3. Atomic write is not Windows-hardened
- `atomic.rs:12`: `persist` replaces the target by rename. On Windows this fails with access denied or a sharing violation when another process holds the target open without delete-share (editors, a running YASB, antivirus scanning a just-written file). There is no retry or backoff, and the failure surfaces as a plain IO error.
- Rename replaces a symlink or junction itself rather than its target, and does not preserve ACLs or attributes. Both matter for dotfile setups. Not handled or tested.
- Temp files use the default random `.tmpXXXX` name in the user's directory. If the process dies before `persist` they are orphaned, with no sweep.
- `atomic.rs:8`: a bare relative path yields an empty parent. Behaviour is untested.
- `rollback.rs:14-20` repeats the temp-and-persist code instead of calling `write_atomically`, so any hardening must be done twice.
- Tests cover only the happy path on an unlocked file in a fresh temp dir. No test holds the target open, injects a mid-sequence failure, or checks cleanup after a failed `persist`.

### 4. Error handling discards what recovery needs
- `template_engine/mod.rs:9-10` and `renderer.rs:17-18` convert file errors to `String`, losing `ErrorKind` (the signal for locked vs denied vs missing).
- `error.rs:35-41`: errors cross IPC as bare strings, so the frontend cannot offer a specific action. IO text can expose absolute user paths.
- `commands.rs:19,35`: `.clone()` only to satisfy the closure, which the project's own Rust rule bans.

### 5. Tauri security and capabilities are wrong in both directions
- `tauri.conf.json:23-25`: `"csp": null` while the page loads remote images from images.unsplash.com. Set a real CSP.
- Over-granted: `capabilities/default.json:8` grants `opener:default` and `lib.rs:17` registers the plugin, but the frontend never uses it.
- Under-granted: `core:default` pulls in `core:window:default`, which in the generated manifest contains only read-style permissions (is-*, size, position, title, monitors, theme, internal-toggle-maximize). It lacks minimize, close, toggle-maximize, show and start-dragging. `Titlebar.tsx:18-24`, `data-tauri-drag-region` and the `getCurrentWindow().show()` call in `App.tsx` should be rejected at runtime (derived from the manifest, not run).
- `tauri.conf.json:18` sets `decorations: true` while `Titlebar.tsx` draws a second fixed titlebar, so two title bars would show. The note in `main.rs` and the rules file describe an "invisible window" workaround that treated this symptom.
- Positive: no `fs`, `shell` or wildcard scopes. `is_valid_identifier` (`commands.rs:48-51`) rejects separators and `..`. Sound instinct, but it is a regex on strings, not a typed, canonicalised path boundary.

### 6. Frontend is a mock, and the intended architecture is absent
- `App.tsx`: all data hardcoded; "active" is `current_theme === theme.name`, using a display name as an identifier.
- `ThemeContext.tsx`: a successful call clears an error from a different failed call, and one `loading` flag covers everything.
- `Sidebar.tsx`: dead navigation and a fake account block. `Titlebar.tsx:14` says "WinRice Pro".
- The `.agents` rules require TanStack Query, Zod, Zustand/Jotai, `data-testid` on interactive elements, FSD layering, a Windows Fluent/Mica/OLED look, and an approved wireframe before UI code. **None of this is implemented.** The UI is a generic dark SaaS gallery with violet accents. Icon-only buttons have `title` but no `aria-label`. No frontend test files exist despite the TDD "iron law".

### 7. Repo hygiene
- The whole frontend (`src/components`, `contexts`, `services`) and `error.rs` are uncommitted. The last commit message ("implement tauri ipc bindings and app state") describes stubs.
- Template leftovers remain (App.css, svgs, `greet`, `tauri-app` names).
- The rules files describe a workflow (mandatory subagent delegation, "flawless" reviews, a `codegraph` CLI) that is specific to another tool and does not apply here.

## Test quality

| Area | Tests | Do they prove behaviour? |
|---|---|---|
| `atomic.rs` | 2 | Partly. The hard-link test proves replace-not-overwrite, and the leftover check is useful. No failure-path or lock tests. |
| `backup.rs` | 2 | Weakly. Copy and independence only, trivial case. |
| `rollback.rs` | 2 | Weakly. One success, one missing-backup. |
| `renderer.rs` | 7 | Mostly. "Failed render preserves the existing file" is the best test in the repo. Nothing on escaping or multi-file. |
| `commands.rs` | 7 | No for 4 of 7 (magic strings). The identifier-rejection tests are meaningful but trivial. |
| `state.rs` | 3 | No. They test a std lock and a serde derive. |
| Frontend | 0 | n/a |

Mental mutation check: replacing `persist` with an in-place write is caught (hard-link test). Dropping `sync_all` is not caught. Making `apply_template` ignore the template is not caught. A missing lock-retry cannot be caught because none exists.

## What is worth keeping

1. `write_atomically` and its hard-link test: right primitive, right test style. Needs retry and error classification, not a rethink.
2. `render_template` (Tera, autoescape off, strict missing variables) and the "failed render must not touch the target" test.
3. The `AppError` with `thiserror` and a `Serialize` impl, as the base for a tagged IPC error enum.
4. The `inner_*` testable-logic split (the pattern only, not the contents).
5. The identifier-validation instinct for IPC input.
6. `ErrorBoundary`, `ColorPaletteStrip`, the `ThemeCard` structure and the typed `ipc.ts` wrapper idea.
7. The verified toolchain: Tauri 2.11, React 19, Vite 7, Tailwind 4 and vitest all install and compile, so the stack needs no change to proceed.

## Bottom line

Roughly 15 to 20 percent of the Rust (atomic write, renderer, error pattern) and about 10 percent of the frontend is reusable. The transactional core, the data model (theme pack, manifest, applied-state record), the IPC contract and the whole UI still have to be designed and built. Existing tests are green because they exercise stubs, so a passing `cargo test` is not evidence that apply or rollback works.
