# WinRice: vision and MVP scope

Status: v0.1, approved by the user on 2026-12-02. Source: the interview in `docs/decisions.md`.

## Problem

Making Windows look and work better ("ricing") means finding tools like YASB, learning their config files, and editing them by hand. Shared themes are installed by copying files over each other. Nothing records what changed, so switching or removing a theme leaves residue, and stacked themes conflict. On Linux this is how whole "shell" setups break systems (end-4, HyDE and ML4W only do best-effort uninstall).

## Target user

A Windows user who wants a nicer, more usable desktop but doesn't know how, doesn't know these tools exist, or doesn't want to tinker. They want to pick a ready-made theme, apply it, and switch to another one later without anything breaking.

## Core value

**Applying, switching and removing themes and tools never breaks or conflicts, and leaves zero residue.** Installing a theme is easy; doing it cleanly is the product. Every design choice is judged against this.

## Principles

1. **Transactional.** Every apply is recorded in a manifest and snapshotted. Rollback is a normal operation, not a best effort. (Model: Nix home-manager generations.)
2. **Safe by construction.** Packs are declarative: settings and assets only, never scripts or installers. The app validates every pack and refuses anything that can run code. Safety does not depend on anyone reviewing packs.
3. **Ownership tracked.** WinRice removes only what it added, including tools it installed. Tools the user already had are left alone.
4. **Lightweight.** No background process or tray icon. The app is opened, used and closed. Recommended tool settings favour performance (for example, costly animations off by default).
5. **No lock-in.** Packs are plain folders in GitHub repos that anyone can read.

## MVP (v1)

- Tool: **YASB only.** WinRice installs YASB if it is missing, and removes it on request if WinRice installed it.
- Install a theme pack from a pasted GitHub link, pinned to the exact commit.
- Validate the pack: appearance-only YASB settings (styles, colours, fonts, layout, allowlisted built-in widgets); command-running fields are rejected or stripped, with a clear message.
- Apply, switch, roll back and fully remove, with zero residue.
- Wallpapers that come with a pack.
- A simple GUI for all of the above.

## Later (not in v1)

- More tools: Zebar, GlazeWM, whkd with a hotkey-binding UI; komorebi low priority.
- Export my setup as a pack: scan the user's own YASB setup, write the pack folder and manifest; the user only runs `git init` and pushes.
- Publish from the app: after the user signs in with GitHub (OAuth device flow; the token is kept in Windows Credential Manager), WinRice creates the repo, commits the exported pack, and adds the `winrice-theme` topic.
- Discovery through a GitHub topic (for example `winrice-theme`).
- "Advanced" packs that show every command they run and need explicit consent.

## Out of scope

- A curated, reviewed pack catalog.
- Running any code from a pack.
- System tweaks unrelated to theming (debloat, registry tweaks) the way WinUtil does them.

## Competitors

See `docs/research/2026-12-02-competitors.md`. Closest: OttoRice (.NET GUI, GitHub packs, claims rollback; created 2026-08, inactive, 0 stars). WinRice's gap: tracked full-residue removal including tools, pack validation for safety, conflict-free switching.
