# Spec 001: Theme pack format (v1, YASB 2.x)

Status: approved by the user, 2026-12-02 (open questions resolved in section 10).
Revised 2026-12-04 after the pre-production review (findings C1, C2, C4, I2, I6, I7, I8, I11, I13, I14, I15, I17, M8, M9, M13, M14; scope decisions in decisions.md 2026-12-04).
Inputs: `docs/vision.md`, `docs/decisions.md`, `docs/research/2026-12-02-yasb-config-reference.md` (cited as "research §N").

## 1. Goals

- A pack is a plain folder in a public GitHub repo that a person can read and an author can write by hand (or generate with the later "export my setup" feature).
- WinRice can install a whole pack or any single component of it, validate it offline before touching the system, and roll it back with zero residue.
- The format carries tool version ranges from day one, so YASB 3.x and other tools fit in later without breaking v1 packs.

Non-goals for v1: tools other than YASB, hosts other than GitHub, a central catalog, signing.

## 2. Terms

- **Pack:** one repo, or a subfolder of one, pinned to a commit. Its identity is its location (section 4.1), so the format is not tied to GitHub: any git host with an adapter can work (ADR 0005). v1 has only the GitHub adapter; GitLab and Codeberg come later.
- **Component:** one installable unit inside a pack. Each component fills one **slot** on the user's system.
- **Slot:** a place where only one thing can be active at a time. v1 slots: `yasb` (bar config + styles) and `wallpaper`. Installing a component into a slot replaces what is in that slot and leaves every other slot untouched. This is what makes partial install safe.
- **Wallpaper managed by YASB:** when the active `yasb` component's config has a `WallpapersWidget` with `change_automatically: true`, YASB changes the wallpaper on a timer. While that is so, the `wallpaper` slot shows "Changed by YASB", WinRice does not drift-track the current wallpaper (ADR 0003 §8), and the slot's baseline still restores the wallpaper from before WinRice. When the bar stops rotating (another `yasb` component, or the slot is emptied), the wallpaper slot goes back to what it holds: a wallpaper component's image, or its baseline.
- **Before WinRice:** generation 0, the union of every slot's baseline. A slot's baseline is captured the first time WinRice touches that slot (ADR 0003 §5).

## 3. Folder layout

```
<pack root>/
  winrice.json            manifest (required)
  preview/                screenshots shown in WinRice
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

Allowed files per folder (L1). Files outside these folders (for example `.github/`) are ignored and never installed; a file with another extension inside them is an error.

| Folder | Allowed |
| :- | :- |
| pack root | `winrice.json`, `README.md`, `LICENSE`, `LICENSE.md`, `LICENSE.txt` |
| `preview/` | `.png`, `.jpg`, `.jpeg`, `.webp` |
| yasb component root | `config.yaml`, `styles.css` |
| `assets/` | `.png`, `.jpg`, `.jpeg`, `.webp`, `.gif`, `.ico` (`.svg` dropped for v1, spec 004 §15) |
| `scripts/` | `.ps1`, `.bat`, `.cmd`, `.vbs` (never `.exe`, `.dll`, `.msi`, `.scr`, `.com`, `.lnk` or anything else) |
| wallpaper component | `.png`, `.jpg`, `.jpeg`, `.webp` |

Paths inside a component are relative to the component folder. `..` traversal, absolute paths, drive letters, UNC paths and `$env:` / `%VAR%` are invalid anywhere.

**Path placeholders.** YASB needs absolute paths in some config fields (research §1, §5), and the installed location is known only at install time. A pack writes:
- `${COMPONENT}`: this component's installed folder;
- `${COMPONENT:<id>}`: another component of the same pack (for example a wallpapers widget pointing at the pack's wallpaper component).

A placeholder may appear only at the start of these values: `wallpapers.image_path` (each entry), `applications.app_list[].icon`, and, with consent, command strings that call a file in `scripts/`. It must resolve to an existing file or folder in the pack, inside `assets/`, `scripts/` or a wallpaper component. WinRice replaces it with the absolute path at install. CSS `url()` uses ordinary relative paths (L5).

## 4. Manifest (`winrice.json`)

JSON with a published JSON Schema (`"$schema"` gives editors autocompletion and validation). Chosen over TOML/YAML (user, 2026-12-02): more widely known, schema-driven editing for authors, one standard for the Rust validator.

### 4.1 Pack identity

A pack is identified by where it lives, like Go module paths: `<host>/<owner>/<repo>[//<subpath>]`, for example `github.com/RaijuMounun/winrice-default` or `github.com/someone/themes//nord`.
- `//` separates the repo from the subpath (Terraform's convention), so the identity stays unambiguous when hosts with nested namespaces (GitLab groups) are added later.
- The short form `owner/repo[//subpath]` means `github.com`, so people can share `RaijuMounun/winrice-default` on Reddit; WinRice also accepts a full GitHub URL and normalizes it.
- Owner and repo are stored in the case the host returns (ADR 0005 §2). A pinned commit is always a full 40-character SHA.
- Other hosts use the full form once they have an adapter; v1 refuses them with a clear message.
- The manifest has no `id` field; two packs can't collide because their locations differ. Component ids stay unique within a pack.
- A `winrice://install/<identity>[@<commit>]` link opens the install plan from a web page (ADR 0007 §4; in v1).

### 4.2 One pack per repo or several

Both are allowed (user, 2026-12-02). A repo with `winrice.json` at its root is one pack. A repo with no root manifest but several subfolders that each have a `winrice.json` is a collection; each subfolder is a pack addressed by its subpath, and WinRice shows a list to pick from (spec 002 F2). A pack may hold a single component, so a lone YASB theme doesn't need anything more than one folder.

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
- `tool.version`: a semver range. **Each WinRice release supports exactly one pinned YASB version** (2.0.9 now; ADR 0004). v1 accepts a component only if its range includes the pinned version; otherwise it says "Not supported by this WinRice version". WinRice switches the installed YASB to the pinned version automatically, in its own transaction before the theme (decisions: automatic tool versions, with the ownership exception).
- `fonts`: names from a WinRice allowlist of known fonts. The tool catalogue pins each font's official download URL, SHA-256 and exact file list (ADR 0004 §1). A font counts as present if its family is already installed per machine or per user; WinRice installs missing ones per user as part of the transaction and removes on rollback only families it installed (ADR 0003 §9). Packs do not ship font files in v1 (licensing and trust).
- No field in the manifest can declare commands, capabilities or trust. Everything risky is detected by the validator from the actual files (research §11.6: computed, not self-declared).

## 5. What WinRice does on install

1. **Fetch** the repo at the pinned commit (or the latest commit, then pin it). Record the commit hash, the repository id (ADR 0005 §2) and the SHA-256 of every file.
2. **Validate** offline (section 6). Nothing on the system changes before validation passes.
3. **Plan** the change: which slots change, the YASB version needed, which fonts are needed, which commands exist. Drift is checked while the plan is built (ADR 0003 §8). Show the user one screen (section 7, spec 002 F4).
4. **Apply.** If YASB must be installed or switched, that is its own transaction and restore point, run first (ADR 0003 §2). Then the theme transaction: snapshot everything the plan touches, store the component's files in WinRice's content-addressed store and materialize them in `<state>\packs\<pack>@<commit>\<component>` (`<state>` per ADR 0008 §6), write WinRice's own serialization of the validated config and stylesheet (section 6) atomically, with YASB stopped (`yasbc stop`, write, start per ADR 0003 §7), then check that YASB came up (health check, ADR 0003 §7). A failed health check rolls the theme transaction back.
5. **Record** a generation: what changed, what was created, what was installed, and the user's consent choice. Rollback restores the previous generation exactly.

Partial install runs the same steps for the chosen components only.

## 6. Validator (offline, layered)

Based on research §11.3. A component fails if any layer reports an error; warnings are shown but don't block.

**WinRice never installs the pack's bytes.** The installed `config.yaml` and `styles.css` are WinRice's own serialization of the validated model: what the validator checked is exactly what YASB reads, and parser differences between WinRice and YASB can't hide anything.

- **L1 Files:** size limits per file and per pack; only the allowed extensions per folder (section 3); no symlinks; no traversal.
- **L2 YAML:** parsed into a typed tree with an event-level parser (ADR 0010). Any anchor, alias, merge key (`<<`), tag or non-string mapping key is an error; duplicate keys are an error. Plain scalars are typed with the YAML 1.1 rules YASB's PyYAML uses (`on`/`yes` are booleans, octal ints). Every string is checked **after unescaping** (so `"\x24env:PATH"` counts as `$env:PATH`), and `$env:` is matched case-insensitively. The output is canonical YAML with every string quoted.
- **Deprecated keys:** before L3, keys in YASB's own deprecation registry (`deprecation.py`, research §2) are removed with a note, as YASB itself does, so older gallery themes still pass.
- **L3 Schema:** the `schema.json` of the pinned YASB version (v2.0.9 now: 59 widget types, unknown keys rejected). The schema is regenerated per pinned release. L3 runs again on the **output** config after stripping (section 7), and every widget name in `bars.*.widgets.left/center/right` and in grouper `widgets[]` must exist.
- **L4 Commands and policy:** every command-capable key path from research §4 and every widget type on the default-deny list (research §11.3) is collected into a **command list**, not silently dropped.
  - Callback and keybinding strings are parsed with YASB's own rule. Only verbs on a **per-widget allowlist** pass: research §4's verbs except `exec`, `exec_custom`, `open_media_source`, `open_cgm`, `empty_bin`, `close_app`, `delete_*`, `move_window_*` and the OBS control verbs. Those, and unknown verbs, go into the command list. A small table maps harmless built-ins (open Start menu, Task Manager, a Settings page) to named actions that need no consent.
  - `keybindings[].keys` must include `win`, or `ctrl+alt`, or `alt+shift`. Common editing and system shortcuts (for example `ctrl+c`, `ctrl+v`, `alt+tab`, `alt+f4`, `win+l`, `win+d`, `win+e`, `win+r`, `win+tab`) are rejected from a list kept with the validator.
  - **Root keys:** a pack may set `system_colors`, `tooltip`, `bars` and `widgets`. `watch_config`, `watch_stylesheet`, `debug` and `show_systray` are removed with a warning (YASB's defaults apply). `update_check` is always written as `false`, because WinRice manages the YASB version (ADR 0004 §3). Root `komorebi` and `glazewm` commands go into the command list.
  - **Widgets with system reach:** `yasb.systray.SystrayWidget` (its `use_hook` injects YASB's own DLL into the tray host) and `yasb.notifications.NotificationsWidget` (reads other apps' notifications) are allowed, because the code is YASB's, not the pack's; the plan names them in its details.
  - Secrets, tokens and server URLs are always rejected (they are never needed in a theme).
- **L5 CSS:** WinRice applies YASB's preprocessing in YASB's order first (research §6, including its `//` comment rule), then tokenizes (ADR 0010) and writes out only accepted tokens. `@import` only of `yasb_colors.css` (and only with `system_colors: true`); `url()` only to an image inside the component's `assets/` (rewritten to the absolute installed path); `http(s):`, `file:`, `qrc:`, UNC and absolute paths rejected; `qproperty-` limited to the adaptive-bar properties.
- **L6 Cost:** caps on animation durations, bar count and widget count; warnings for very short update intervals (performance principle).

## 7. Consent screen

Shown only when L4 found commands. Progressive disclosure (decisions: consent wording):

- **Summary (everyone):** "This theme runs 3 commands on your computer. The safe way is to install without them, but these parts won't work then: weather widget, power menu." Choices: **Install without commands** (default) and **Install with commands, I accept the risk**.
- **Details (expand):** each command with what starts it (click, timer, startup, hotkey), the raw command, and a risk tag; high-risk patterns (downloads, encoded PowerShell, `iwr`/`curl`, script hosts) are highlighted.
- **With commands** is confirmed in a native Windows dialog that names the number of commands (ADR 0007 §2). Then commands are kept, `scripts/` is installed with the component, and `${COMPONENT}` script paths are resolved.
- **Without commands**, the installed config is stripped so YASB still accepts it:
  - a callback with a listed verb becomes `do_nothing`;
  - a keybinding with a listed action is removed;
  - a command item inside a widget (a `run_after` entry, a `menu_list` entry, a root command) is removed;
  - a widget instance of a default-deny type, or one that is invalid without its command (`CustomWidget` without `exec_options`), is removed **together with every reference to it** in bars and groupers;
  - `scripts/` is not installed.
  The result must pass L3 (section 6). If it can't, the component can only be installed with commands, and the plan says so. The affected widgets are listed.
- The choice is stored in the generation. A pack update whose command list differs asks again (spec 002 F11).

## 8. Rollback and removal

- Rollback restores the previous generation byte for byte and deletes everything the generation created (materialized pack files, scripts, fonts it installed, wallpaper it set).
- **Removing a component** empties its slot back to its baseline (the state before WinRice first filled it). If the `yasb` baseline had no config, emptying the slot also stops YASB and removes the autostart entry WinRice added, and if WinRice installed YASB the plan offers to uninstall it (ADR 0003 §7).
- Removing YASB is offered only if WinRice installed it and no other Windows user uses it (ADR 0004 §4).

**Residue contract.** Every path YASB or WinRice can create because of a theme, and who removes it. The Sandbox test (ADR 0009 level 7) uses this table as its allowlist, per scenario.

| Path | Created by | Removed by |
| :- | :- | :- |
| `config.yaml`, `styles.css` in the YASB config folder | WinRice | rollback (back to the baseline: restored or deleted) |
| `yasb_colors.css` in the config folder | YASB, because the installed config has `system_colors: true` | rollback, if it did not exist in the baseline |
| HKCU `Run` value `YASB` | WinRice (tracked) | rollback or emptying the slot, if WinRice added it |
| `<state>\packs\…` (assets, wallpapers, scripts) | WinRice | rollback (no longer materialized); WinRice uninstall with the clean-up answer (ADR 0008 §6) |
| Per-user font files and HKCU `Fonts` values | WinRice | rollback, only families WinRice installed (ADR 0003 §9) |
| The Windows wallpaper | WinRice, or YASB's wallpapers widget | rollback restores the before-image (ADR 0003 §1) |
| `notes.json`, `todo.json`, `alarms.json`, `launchpad\` in the config folder; `%USERPROFILE%\Pictures\YASB_Screenshots` | YASB, from what the user does in widgets | never: user data. The rollback summary says where they are |
| `yasb.log*`, `dumps\` in the config folder; `%LOCALAPPDATA%\YASB\` | YASB at runtime | when WinRice uninstalls a YASB it installed; never for the user's own YASB |
| The YASB config folder itself | WinRice, if it did not exist before | when WinRice uninstalls a YASB it installed and only the files above are left |
| `C:\Program Files\YASB`, the MSI's HKLM keys, PATH entry and shortcut | the YASB MSI | `msiexec` uninstall of a YASB WinRice installed |
| HKCU `Software\Microsoft\RestartManager` (empty key), `…\CurrentVersion\UFH\SHC` values naming `YASB.lnk`, `CloudStore` app inventory (`windows.data.apps.unpackagedproducts`) | Windows, when any program is installed (spike 3, 2026-12-10) | never: Windows' own bookkeeping. WinRice doesn't touch it; the residue test allows it in the "WinRice installed YASB" scenario |
| `.env` in the config folder | never written by WinRice | never touched |

## 9. Versioning of the format

- `schema_version` is an integer. WinRice refuses packs with a higher version than it knows. The message depends on the update check (ADR 0008): an update is available: "this pack needs a newer WinRice" with an Update button; WinRice is up to date: "no WinRice release knows this format (format N); the pack may be broken, ask its author"; the check is off or failed: "this pack uses format N, this WinRice reads up to 1; check for updates". It never promises an update it hasn't seen (user, 2026-12-18).
- A YASB 3.x component uses the same manifest with `"tool": {"name": "yasb", "version": ">=3.0.0"}` and its own files; it is handled by a separate adapter. v1 reports "not supported yet".

## 10. Resolved questions (user, 2026-12-02)

1. Manifest format: JSON.
2. Pack identity: the location (section 4.1), the user's idea; host included so other git hosts work.
3. Official YASB gallery import: in v1, as a later milestone after the core apply/rollback works. WinRice fetches the gallery theme's two files, generates a manifest (one `yasb` component), and runs the full validator. It doubles as a large real-world test set.
4. One or several packs per repo: both allowed (section 4.2).

## 11. Acceptance (what tests will check)

- A pack with only appearance settings installs, switches and rolls back with a byte-identical system state for files, registry values WinRice touches and autostart, and the wallpaper's recorded before-image restored (or the plan said beforehand that it can't be restored exactly).
- A component installs alone and leaves other slots byte-identical.
- Every key path in research §4 is detected by L4; every forbidden CSS form in L5 is rejected; each parser differential (merge key, `\x24env`, `$ENV:`, `//` inside `url()`) is caught; fixture packs cover each one.
- The installed config passes the schema of the installed YASB version, and YASB is running after the health check.
- Without consent, no command key and no script reaches disk; with consent, the exact listed commands do and nothing else.
- A failed apply at any step leaves the previous generation intact.
