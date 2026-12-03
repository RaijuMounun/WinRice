# WinRice: vision and MVP scope

Status: v0.2, 2026-12-04. v0.1 was approved by the user on 2026-12-02. v0.2 brings the vision in line with decisions approved since then (command consent and scripts, 2026-12-02; scope decisions after the pre-production review, 2026-12-04; finding I16). Source: the interview in `docs/decisions.md`.

## Problem

Making Windows look and work better ("ricing") means finding tools like YASB, learning their config files, and editing them by hand. Shared themes are installed by copying files over each other. Nothing records what changed, so switching or removing a theme leaves residue, and stacked themes conflict. On Linux this is how whole "shell" setups break systems (end-4, HyDE and ML4W only do best-effort uninstall).

## Target user

A Windows user who wants a nicer, more usable desktop but doesn't know how, doesn't know these tools exist, or doesn't want to tinker. They want to pick a ready-made theme, apply it, and switch to another one later without anything breaking.

## Core value

**Applying, switching and removing themes and tools never breaks or conflicts, and leaves zero residue.** Installing a theme is easy; doing it cleanly is the product. Every design choice is judged against this.

## Principles

1. **Transactional.** Every apply is recorded in a manifest and snapshotted. Rollback is a normal operation, not a best effort. (Model: Nix home-manager generations.)
2. **Safe by default.** Packs are declarative: settings and assets, never installers. The app validates every pack and finds everything that can run a command. By default nothing from a pack runs: commands are removed and the screen says which parts won't work. A user may choose "Install with commands, I accept the risk" after seeing every command; only then are the commands and the pack's scripts installed, and rollback removes them again. Safety does not depend on anyone reviewing packs.
3. **Ownership tracked.** WinRice removes only what it added, including tools it installed. Tools the user already had are left alone.
4. **Lightweight.** No background process or tray icon. The app is opened, used and closed. Recommended tool settings favour performance (for example, costly animations off by default).
5. **No lock-in.** Packs are plain folders in git repos that anyone can read.

## MVP (v1)

- Tool: **YASB only**, one pinned version per WinRice release. WinRice installs YASB if it is missing, switches it to the pinned version, and removes it on request if WinRice installed it.
- Install a theme pack from a pasted GitHub link or a `winrice://` link, pinned to the exact commit. Other git hosts come later.
- Validate the pack: appearance settings pass; everything that can run a command is listed. The user installs without commands (the default) or, after an explicit confirmation, with them.
- Apply, switch, roll back and fully remove, with zero residue. Install single parts of a pack; pick a variant.
- Wallpapers that come with a pack.
- Pack updates, shown as a plan before anything changes.
- A simple GUI for all of the above; its accent follows the active theme (last milestone).

## Later (not in v1)

- More tools: Zebar, GlazeWM, whkd with a hotkey-binding UI; komorebi low priority.
- Game mode for hotkeys (with whkd support): pause the global hotkeys while a game window is focused, so keys like Alt+S reach the game (the developer's own rice already does this with a foreground-window watcher; whkd's `Ignore` still swallows keys).
- More git hosts: GitLab, Codeberg.
- Export my setup as a pack: scan the user's own YASB setup, write the pack folder and manifest; the user only runs `git init` and pushes.
- Publish from the app: after the user signs in with GitHub (OAuth device flow; the token is kept in Windows Credential Manager), WinRice creates the repo, commits the exported pack, and adds the `winrice-theme` topic.
- Discovery through a GitHub topic (for example `winrice-theme`).
- Palette templates (one design, many colour palettes).
- Keeping the current look when WinRice is uninstalled.
- An MCP server so a user's AI assistant can work with WinRice ("make my desktop Catppuccin"), built over the same core as `winrice-cli` (ADR 0009). Rules: it can read state, search and validate packs and build plans; applying always needs the user's approval in WinRice's native dialog on that PC; consent to install commands is never given through MCP. It runs only while the AI client runs it (no background process).

## Out of scope

- A curated, reviewed pack catalog.
- Running pack code without the user's explicit, informed consent.
- System tweaks unrelated to theming (debloat, registry tweaks) the way WinUtil does them.

## Competitors

See `docs/research/2026-12-02-competitors.md`. Closest: OttoRice (.NET GUI, GitHub packs, claims rollback; created 2026-08, inactive, 0 stars). WinRice's gap: tracked full-residue removal including tools, pack validation for safety, conflict-free switching.
