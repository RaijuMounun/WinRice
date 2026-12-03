# Spec 001: Theme pack format (v1, YASB 2.x)

Status: approved by the user, 2026-12-02 (open questions resolved in section 10).
Inputs: `docs/vision.md`, `docs/decisions.md`, `docs/research/2026-12-02-yasb-config-reference.md` (cited as "research §N").

## 1. Goals

- A pack is a plain folder in a public GitHub repo that a person can read and an author can write by hand (or generate with the later "export my setup" feature).
- WinRice can install a whole pack or any single component of it, validate it offline before touching the system, and roll it back with zero residue.
- The format carries tool version ranges from day one, so YASB 3.x and other tools fit in later without breaking v1 packs.

Non-goals for v1: tools other than YASB, a central catalog, signing.

## 2. Terms

- **Pack:** one repo, or a subfolder of one, pinned to a commit. Its identity is its location (section 4.1), so WinRice is not tied to GitHub: any git host with an adapter works (ADR 0005; v1: GitHub, GitLab, Codeberg/Forgejo).
- **Component:** one installable unit inside a pack. Each component fills one **slot** on the user's system.
- **Slot:** a place where only one thing can be active at a time. v1 slots: `yasb` (bar config + styles) and `wallpaper`. Installing a component into a slot replaces what is in that slot and leaves every other slot untouched. This is what makes partial install safe.

## 3. Folder layout

```
<pack root>/
  winrice.json            manifest (required)
  preview/                screenshots shown in WinRice (png/jpg/webp)
  components/
    <component-id>/
      config.yaml         YASB 2.x config (yasb component)
      styles.css          YASB stylesheet (yasb component)
      assets/             images/icons referenced from config or CSS
      scripts/            optional; installed only with the user's consent (section 7)
    <wallpaper-id>/
      *.png|*.jpg|*.webp  wallpaper images (wallpaper component)
  README.md               optional, for humans
  LICENSE                 recommended
```

Paths inside a component are relative to the component folder. `..` traversal, absolute paths, drive letters, UNC paths and `$env:` / `%VAR%` are invalid anywhere.

## 4. Manifest (`winrice.json`)

JSON with a published JSON Schema (`"$schema"` gives editors autocompletion and validation). Chosen over TOML/YAML (user, 2026-12-02): more widely known, schema-driven editing for authors, one standard for the Rust validator.

### 4.1 Pack identity

A pack is identified by where it lives, like Go module paths: `<host>/<owner>/<repo>[/<subpath>]`, for example `github.com/RaijuMounun/winrice-default` or `codeberg.org/someone/themes/nord`.
- The short form `owner/repo[/subpath]` means `github.com`, so people can share `RaijuMounun/winrice-default` on Reddit; WinRice also accepts a full URL and normalizes it.
- Other git hosts work through the full form, so WinRice does not depend on GitHub.
- The manifest has no `id` field; two packs can't collide because their locations differ. Component ids stay unique within a pack.
- Later: a `winrice://install/<identity>` link for one-click installs from a web page.

### 4.2 One pack per repo or several

Both are allowed (user, 2026-12-02). A repo with `winrice.json` at its root is one pack. A repo with no root manifest but several subfolders that each have a `winrice.json` is a collection; each subfolder is a pack addressed by its subpath. A pack may hold a single component, so a lone YASB theme doesn't need anything more than one folder.

```json
{
  "$schema": "https://winrice.dev/schema/pack-v1.json",
  "schema_version": 1,
  "version": "1.2.0",
  "name": { "en": "Catppuccin Mocha", "tr": "Catppuccin Mocha" },
  "description": { "en": "Soft pastel dark theme", "tr": "Yumuşak pastel koyu tema" },
  "author": "someone",
  "license": "MIT",
  "preview": ["preview/desktop.png"],
  "components": [
    {
      "id": "bar",
      "slot": "yasb",
      "name": { "en": "Top bar" },
      "tool": { "name": "yasb", "version": ">=2.0.0, <3.0.0" },
      "path": "components/bar",
      "fonts": ["JetBrainsMono Nerd Font Propo"]
    },
    {
      "id": "walls",
      "slot": "wallpaper",
      "name": { "en": "Wallpapers" },
      "path": "components/walls"
    }
  ]
}
```

Rules:
- Component `id`: lowercase letters, digits and `-`; unique within the pack.
- `name` / `description`: a map of language codes; `en` is required, others optional (localization decision).
- `tool.version`: a semver range. WinRice picks the YASB version that satisfies it and switches automatically inside the apply transaction (decisions: automatic tool versions, with the ownership exception).
- `fonts`: names from a WinRice allowlist of known fonts with an official download source (for example Nerd Fonts releases). WinRice installs them per user as part of the transaction and removes them on rollback if it installed them. Packs do not ship font files in v1 (licensing and trust).
- No field in the manifest can declare commands, capabilities or trust. Everything risky is detected by the validator from the actual files (research §11.6: computed, not self-declared).

## 5. What WinRice does on install

1. **Fetch** the repo at the pinned commit (or the latest commit, then pin it). Record the commit hash and the SHA-256 of every file.
2. **Validate** offline (section 6). Nothing on the system changes before validation passes.
3. **Plan** the transaction: which slots change, which tool version is needed, which fonts are needed, which commands exist. Show the user one screen (section 7).
4. **Apply** as one transaction: snapshot everything the plan touches (research §11.4), install or switch YASB if needed, copy assets to a WinRice-owned folder (`%LOCALAPPDATA%\WinRice\packs\<pack>@<commit>\<component>`), rewrite asset paths (section 6, L5), write `config.yaml` and `styles.css` atomically, restart YASB (`yasbc stop`, write, `yasbc start`).
5. **Record** a generation: what changed, what was created, what was installed, and the user's consent choice. Rollback restores the previous generation exactly.

Partial install runs the same steps for the chosen components only.

## 6. Validator (offline, layered)

Based on research §11.3. A component fails if any layer reports an error; warnings are shown but don't block.

- **L1 Files:** size limits per file and per pack; only allowed extensions per folder; no symlinks; no traversal.
- **L2 YAML:** safe loader, no anchor/alias bombs, no duplicate keys.
- **L3 Schema:** the YASB v2.0.9 tag's `schema.json` (59 widget types, unknown keys rejected). The schema is regenerated per supported YASB release.
- **L4 Commands:** every command-capable key path from research §4 and every widget type on the default-deny list (research §11.3) is collected into a **command list**, not silently dropped. Callback and keybinding strings are parsed with YASB's own rule; `exec`, `exec_custom` and unknown verbs count as commands. A small table maps harmless built-ins (open Start menu, Task Manager, a Settings page) to named actions that need no consent. Secrets, tokens and server URLs are always rejected (they are never needed in a theme).
- **L5 CSS:** `@import` only of `yasb_colors.css`; `url()` only to an image inside the component's `assets/` (rewritten to the absolute WinRice-owned path at install); `http(s):`, `file:`, `qrc:`, UNC and absolute paths rejected; `qproperty-` limited to the adaptive-bar properties. Validation runs after YASB's own comment stripping (research §11.3, L4 note).
- **L6 Cost:** caps on animation durations, bar count and widget count; warnings for very short update intervals (performance principle).

## 7. Consent screen

Shown only when L4 found commands. Progressive disclosure (decisions: consent wording):

- **Summary (everyone):** "This theme runs 3 commands on your computer. The safe way is to install without them, but these parts won't work then: weather widget, power menu." Buttons: **Install without commands** (default) and **Install with commands, I accept the risk**.
- **Details (expand):** each command with what starts it (click, timer, startup), the raw command, and a risk tag; high-risk patterns (downloads, encoded PowerShell, `iwr`/`curl`, script hosts) are highlighted.
- **Without consent:** command keys are removed from the installed copy and the affected widgets are listed; `scripts/` is not copied.
- **With consent:** commands are kept and `scripts/` is copied to the WinRice-owned folder; script paths in the config are rewritten to it.
- The choice is stored in the generation. A pack update whose command list differs asks again.

## 8. Rollback and removal

- Rollback restores the previous generation byte for byte and deletes everything the generation created (assets folder, scripts, fonts it installed, wallpaper it set).
- Removing a component empties its slot back to the state before WinRice first filled it.
- Removing YASB is offered only if WinRice installed it; it also removes YASB's autostart entries WinRice created. YASB's own runtime files (`%LOCALAPPDATA%\YASB`, logs) are treated as YASB's, not the pack's (research §11.4).

## 9. Versioning of the format

- `schema_version` is an integer. WinRice refuses packs with a higher version than it knows and says "update WinRice".
- A YASB 3.x component uses the same manifest with `"tool": {"name": "yasb", "version": ">=3.0.0"}` and its own files; it is handled by a separate adapter. v1 reports "not supported yet".

## 10. Resolved questions (user, 2026-12-02)

1. Manifest format: JSON.
2. Pack identity: the location (section 4.1), the user's idea; host included so other git hosts work.
3. Official YASB gallery import: in v1, as a later milestone after the core apply/rollback works. WinRice fetches the gallery theme's two files, generates a manifest (one `yasb` component), and runs the full validator. It doubles as a large real-world test set.
4. One or several packs per repo: both allowed (section 4.2).

## 11. Acceptance (what tests will check)

- A pack with only appearance settings installs, switches and rolls back with a byte-identical system state (files, registry values WinRice touches, autostart, wallpaper).
- A component installs alone and leaves other slots byte-identical.
- Every key path in research §4 is detected by L4; every forbidden CSS form in L5 is rejected; fixture packs cover each one.
- Without consent, no command key and no script reaches disk; with consent, the exact listed commands do and nothing else.
- A failed apply at any step leaves the previous generation intact.
