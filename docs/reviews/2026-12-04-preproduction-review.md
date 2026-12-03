# Pre-production review (2026-12-04)

Independent, adversarial review of the whole pre-production document set before any code is written. Reviewer: Claude (Opus), read-only; no document was edited.

**Scope and depth.** Full review: ADR 0008, ADR 0009, spec 002. Consistency review plus missed issues: vision, decisions.md, spec 001, ADRs 0001–0007, ADR README. Facts checked against `docs/research/2026-12-02-yasb-config-reference.md` ("YASB ref"), `2026-12-03-adr-facts.md` ("ADR facts"), `2026-12-03-distribution-facts.md` ("dist facts"), and these primary sources fetched on 2026-12-04:
- Tauri NSIS template, `crates/tauri-bundler/src/bundle/windows/nsis/installer.nsi` and `includes/pages/reinstall.nsh` (tauri-apps/tauri `dev` branch).
- cargo-fuzz README (rust-fuzz/cargo-fuzz `main`).
- Microsoft Learn, winget docs (Windows Sandbox does not include WinGet or the Store; WinGet is unavailable until the user's first logon).

**Counts:** 6 critical, 22 important, 15 minor. Plus a "cut or postpone for v1" list.

---

## 1. Verdict per document

| Document | Verdict |
| :- | :- |
| `vision.md` | Sound. However, principle 2 and the "Later" list contradict the approved consent and scripts decision (I16). It also says "GitHub link", while ADR 0005 puts three hosts in v1 (cut list). |
| `decisions.md` | Accurate as a log. The "Where things stand" header is stale and the Open list is out of order (M10). No substantive errors. |
| Spec 001 | The model is solid. The validator has a parser-differential hole (C1). Command stripping can leave a config that YASB rejects (C2). Path rewriting covers only CSS `url()` (I11). Keybindings and destructive verbs need rules (I2). The identity format breaks on GitLab subgroups (I15). |
| Spec 002 | Good flows and principles. It is inconsistent with ADR 0003 and ADR 0008 on rollback after the elevated step (I5), "Before WinRice" (I6), slot removal (I7) and uninstall (C3). The pack-update and collection flows are missing (I17). |
| ADR 0001 | No issues found beyond I4 (the elevated entry point affects the shell). |
| ADR 0002 | No issues found. |
| ADR 0003 | Strong. Gaps: wallpaper before-image content (I9), OneDrive reparse points (I10), store growth claim (I12), drift noise from YASB's own wallpaper rotation (C4), WRITE_THROUGH wording (M1). |
| ADR 0004 | The elevation mechanism is undecided (I4). Multi-user handling cannot work as written (I3). Version-range switching is too much for v1 (I14). |
| ADR 0005 | Fine. Small inconsistency between "one API call" and the fork check (M2). Repo-jacking on updates is not considered (I17). |
| ADR 0006 | No factual issues. The per-release gate is heavy for a solo developer (cut list). |
| ADR 0007 | Plan-hash consent does not survive a compromised WebView (I1). The `winrice://` grammar is ambiguous on GitLab (I15). URI registration must not be part of theme generations (M12). |
| ADR 0008 | **Do not accept as written.** The uninstall design breaks in three ways (C3, C5). The updater key bypasses the SignPath gate (C6). The signing pipeline is underspecified (I22). |
| ADR 0009 | Right direction. Factual errors: cargo-fuzz does not run on Windows, and Windows Sandbox has no winget (I20). The crash-injection granularity is too coarse and the oracle too lenient (I19). Too many crates for v1 (cut list). |
| ADR README | No issues. |

---

## 2. Critical

### C1. The validator checks one parse of the file and YASB executes another (parser differential)
- **Where:** spec 001 §6 L2 / L4 / L5, §11.
- **Quote:** "**L2 YAML:** safe loader, no anchor/alias bombs, no duplicate keys." and "Validation runs after YASB's own comment stripping".
- **Problem:** WinRice validates in Rust, and YASB parses with PyYAML `safe_load` (YAML 1.1, YASB ref §8). The two parsers disagree on several inputs that can hide a command from the validator:
  - **Merge keys:** `<<: *anchor` is honoured by PyYAML `safe_load`. Only alias *bombs* are banned, so an anchor can carry `exec_options.run_cmd` or `callbacks.on_left: "exec …"` into a widget that the Rust validator saw without it.
  - **YAML 1.1 scalars:** `on`/`off`/`yes` become booleans, and there are octal and sexagesimal ints.
  - **Escapes:** a double-quoted `"\x24env:PATH"` becomes `$env:PATH` after unescaping.
  - **`$env:` case:** YASB matches `$env:` case-insensitively and recursively (YASB ref §1).
  - **CSS:** YASB's own `//.*` comment stripper eats the rest of a line (YASB ref §6). A Rust re-implementation that differs by one rule can pass an `@import` or `url()` that YASB then honours.

  Any such gap turns "Install without commands" into command execution without consent. That breaks vision principle 2 and spec 001 §11 ("no command key … reaches disk").
- **Fix:** Add to spec 001 §5 and §6:
  1. "The installed `config.yaml` and `styles.css` are **WinRice's own serialization of the validated model**, never the pack's bytes."
  2. Parse the YAML into a typed tree, rejecting all anchors, aliases, merge keys, tags, and non-string mapping keys.
  3. Check every string *after* unescaping, with a case-insensitive `$env:` check.
  4. Emit canonical YAML in which every string is quoted.
  5. For CSS, tokenize after replicating YASB's preprocessing order, then re-emit only the accepted tokens.

  Add a fixture per differential (merge key, `\x24env`, `$ENV:`, `//` inside `url()`) to ADR 0009 level 4. Record the YAML library choice. `serde_yaml` is archived; pick one that exposes events, so anchors, aliases and tags can be refused.

### C2. A stripped or "valid" config can make YASB exit, and the journal still reports success
- **Where:** spec 001 §7, §6 L3, §11; ADR 0003 §7.
- **Quote:** "**Without consent:** command keys are removed from the installed copy and the affected widgets are listed".
- **Problem:** YASB exits at startup on an invalid config (`sys.exit(1)`, YASB ref §1). Removing a key can produce exactly that:
  - A required field such as `CustomWidget` without `exec_options` makes the config invalid.
  - A widget instance that is removed but still named in `bars.*.widgets.left/center/right` or a `grouper.widgets[]` list is a dangling reference.

  The result is no bar at all, which is the "breaks" that the core value forbids. The journal still marks every step done, because file writes succeeded. Nothing in ADR 0003 checks that YASB actually came up.
- **Fix:**
  1. Spec 001 §7: stripping removes whole widget instances and every reference to them. Re-run L3 on the **output** config.
  2. Spec 001 §11: add "the installed config passes the schema of the installed YASB version".
  3. ADR 0003 §7: add a post-start health check. `yasb.exe` must still be running after N seconds, and `yasb.log` must have no config error. If the check fails, the apply rolls back automatically, as spec 002 F5.3 already promises for failures.

### C3. The NSIS uninstall hook also runs on manual upgrades and silent uninstalls, and it cannot clean what it says it cleans
- **Where:** ADR 0008 Decision §6; spec 002 F10.
- **Quote:** "the NSIS pre-uninstall hook runs WinRice in a cleanup mode that asks one question … Either way it removes everything WinRice owns: its state folder, the WebView2 user data folder, the `winrice://` registration under HKCU and its uninstaller entry".
- **Problem (checked in the Tauri NSIS template):**
  1. **Manual upgrade.** In `reinstall.nsh`, a user who runs a newer installer by hand gets the option "Uninstall before installing". If they choose it, the old `uninstall.exe` runs via `ExecWait`. `NSIS_HOOK_PREUNINSTALL` is not gated on update mode (`installer.nsi`, `Section Uninstall`). So a plain upgrade would wipe all restore points and possibly roll the desktop back. (The Tauri updater passes `/UPDATE` and skips uninstalling, so only manual reinstalls hit this. That is still a normal path.)
  2. **Silent uninstall.** `winget uninstall` and `/S` run silently, so the "one question" cannot be shown. No default is defined.
  3. **WebView2 data.** If cleanup mode shows a WebView window, the WebView2 processes hold the `EBWebView` folder open, so WinRice cannot delete its own WebView2 data while it runs.
  4. **Uninstaller entry.** The uninstaller entry is removed by NSIS itself, not by WinRice.
  5. **Two app-data folders.** Tauri's uninstaller deletes `$LOCALAPPDATA\${BUNDLEID}` only when "Delete app data" is checked (`$DeleteAppDataCheckboxState = 1` and not update mode). ADR 0003 §4 puts the state in `%LOCALAPPDATA%\WinRice`, a different folder. Nothing aligns the two.
  6. **F10 duplicates the flow.** F10 ("Remove WinRice completely") is a second, separate flow with different wording. It offers no "keep the look" choice, while ADR 0008 does.
- **Fix:** Write one uninstall spec.
  1. The hook exits immediately when `$UpdateMode = 1`, or when it is a reinstall-uninstall (the `_?=` argument is present).
  2. In silent mode, the hook does the non-destructive thing: it leaves the desktop as is (see C5 for what that requires) and keeps the state folder unless `/DELETEAPPDATA` is passed.
  3. The question is a native TaskDialog from Rust, not a WebView window.
  4. If cleanup fails or ends in "needs repair", the hook returns non-zero and the uninstaller aborts. The store must not be deleted under a half-finished restore.
  5. Point the WebView2 data directory into `%LOCALAPPDATA%\WinRice\webview`, or set the bundle identifier to match. NSIS deletes it after WinRice has exited.
  6. F10 runs the same cleanup, then starts the uninstaller with a flag that skips the hook.
  7. Remove "its uninstaller entry" from WinRice's own list.

### C4. YASB's wallpaper rotation turns drift detection into restore-point spam that prunes real restore points
- **Where:** ADR 0003 §8; spec 002 F8, §5 (30 points); decisions 2026-12-02 ("Wallpaper rotation uses YASB").
- **Quote:** "**Drift detection** before every apply **and** rollback, for everything WinRice tracks: files, registry values, wallpaper (YASB's wallpaper widget changes it)…" and "Default retention: **30 restore points**".
- **Problem:** The decisions endorse `change_automatically` for rotation. With it on, the wallpaper differs from the recorded after-state on almost every WinRice start, so each start creates a "Manual changes found" generation and a dialog. With a retention of 30 and pruning by reachability, about 30 opens are enough to prune every real restore point except the baseline. The dialog on every launch also contradicts "Calm and fast" (spec 002 §1.5).
- **Fix:**
  - Spec 001 §2: when the active `yasb` component contains a `WallpapersWidget` with `change_automatically: true`, the `wallpaper` slot becomes "managed by YASB". WinRice records the *pre-WinRice* wallpaper as that slot's baseline and stops drift-tracking the current wallpaper. Alternatively, v1 forbids `change_automatically`.
  - In general, drift generations should not count toward retention, or consecutive drift generations should be coalesced into one.

### C5. "Keep the current look" leaves a broken desktop, because the look points into the folder the uninstaller deletes
- **Where:** ADR 0008 Decision §6; spec 001 §5 step 4, §7.
- **Quote:** "asks one question: keep the current look, or go back to 'Before WinRice'. Either way it removes everything WinRice owns: its state folder".
- **Problem:** The installed `styles.css` `url()` paths, the wallpaper widget's `image_path`, and consented `scripts/` are all rewritten to `%LOCALAPPDATA%\WinRice\packs\<pack>@<commit>\…` (spec 001 §5, §6 L5, §7). Deleting the state folder therefore breaks:
  - icons and images in the bar,
  - the wallpaper rotation folder,
  - every consented command that calls a script.

  Fonts installed by WinRice would also be removed unless "keep" keeps them, and keeping them is residue by definition.
- **Fix:** Either drop "keep the current look", or define it as an explicit **detach** operation:
  1. Copy the referenced assets and scripts into a user-owned folder, for example `<YASB config dir>\winrice-detached\`.
  2. Rewrite the paths.
  3. Keep the fonts.
  4. Show the user a list of what stays and that WinRice no longer tracks it.

  Add a level 7 test that YASB still starts with the same look after a "keep" uninstall.

### C6. The updater key in a CI secret bypasses the SignPath manual-approval gate
- **Where:** ADR 0008 Decision §3, §5; dist facts §4 (b).
- **Quote:** "The updater private key lives only in a GitHub Actions secret plus an offline backup".
- **Problem:** The Tauri updater verifies only its own minisign signature, not Authenticode (dist facts §4). It can install per-user silently without UAC. Anyone who can read that secret can push code to every user, with no SignPath approval involved. Ways the secret can be read:
  - a compromised workflow or third-party action pinned by tag,
  - a malicious npm or crates dependency running in the release job,
  - a pull-request workflow misconfiguration.

  The manual-approval step that ADR 0008 relies on protects only Authenticode.
- **Fix:** Add to ADR 0008 §3 and §5:
  1. Keep the updater key in a GitHub **Environment** with required reviewers, used only by a separate final job that downloads the already-signed installer and only signs it. Or make the updater signature offline on the developer's PC, which is feasible at this release pace.
  2. Pin all actions by commit SHA; use `npm ci` and `cargo --locked`; give the release job no PR triggers.
  3. Optionally, before running a downloaded update, check in Rust that it carries a valid Authenticode signature with the expected publisher.
  4. Write a key-compromise procedure: rotate the key, ship the new pubkey in a release signed with the old key.

---

## 3. Important

### I1. Plan-hash consent does not stop a compromised UI from choosing "with commands"
- **Where:** ADR 0007 Context and Decision §2.
- **Quote:** "so it must not be bypassable by a bug or injection in the UI" / "an apply request must carry that plan hash and the consent choice".
- **Problem:** The hash proves that the plan is the one shown. It does not prove that the user clicked. Script running in the WebView can send `{planHash, consent: "with_commands"}` itself. The stated guarantee is therefore not met. The WebView renders stranger-supplied Markdown and images, so injection is the threat that matters.
- **Fix:** For the risky choice only, the backend shows a **native** confirmation (Win32 TaskDialog from Rust, outside the WebView) that names the number of commands, before it accepts the apply. Update the ADR 0007 wording to say that the native dialog is what enforces consent.

### I2. "Appearance-only" packs can still hijack global hotkeys and run destructive built-in verbs
- **Where:** spec 001 §6 L4.
- **Quote:** "`exec`, `exec_custom` and unknown verbs count as commands."
- **Problem:** Every other known verb passes, including:
  - `empty_bin` on `recycle_bin`, which empties the bin without confirmation when `show_confirmation: false`,
  - `close_app` and `delete_desktop`/`delete_workspace`,
  - `open_cgm`, which runs ShellExecute on an arbitrary string,
  - `open_media_source`.

  YASB ref §4 explicitly lists these as exclusions. Separately, `keybindings[].keys` is unconstrained. A pack can bind `ctrl+c` or `alt+tab` system-wide via `RegisterHotKey`, which breaks copy for the whole OS. That is a "breaks" outcome with no command at all.
- **Fix:**
  - L4 uses a per-widget **allowlist** of verbs (YASB ref §4, last paragraph). Destructive and ShellExecute verbs go into the command list.
  - `keybindings[].keys` must contain `win` or `alt+shift`/`ctrl+alt`. Common editing and system shortcuts are rejected.
  - Add fixtures for both.

### I3. Multi-user PCs: the shared per-machine YASB makes ownership, version switching and the "other users" check unworkable as written
- **Where:** ADR 0004 Context, §5; spec 002 F10.
- **Quote:** "removal also checks for other Windows user profiles that have a YASB config and asks before uninstalling."
- **Problem:**
  - WinRice runs unelevated. Other users' profile folders are ACL'd to their owner, Administrators and SYSTEM, so the check cannot read them and silently finds nothing.
  - Automatic version switches (ADR 0004 §4) change YASB for everyone, and another user's running `yasb.exe` in a fast-user-switching session holds files in `C:\Program Files\YASB`. That causes MSI 3010 or a forced close.
  - User A restoring "Before WinRice" uninstalls the YASB that user B now relies on.
- **Fix:**
  - Run the profile check in the elevated step, which can read every profile: enumerate `HKLM\…\ProfileList` and check each `%USERPROFILE%\.config\yasb` and each `YASB_CONFIG_HOME` in the user hives.
  - Check for `yasb.exe` in any session (elevated) before an MSI operation, and abort with a message if one is found.
  - v1 rule: if another profile uses YASB, WinRice never uninstalls or downgrades it. "Before WinRice" then keeps YASB installed and says so.

### I4. The elevation mechanism is undecided, and the obvious choices fail in known ways
- **Where:** ADR 0004 §2, §4; ADR 0003 §2; ADR 0009 (`Elevation` trait).
- **Quote:** "Only the install step is elevated" / "`winget install --id AmN.yasb … --silent …`".
- **Problems:**
  1. `msiexec /qn` started unelevated cannot show a UAC prompt for a per-machine MSI and fails. It must be started with ShellExecuteEx `runas`.
  2. **Standard users:** with over-the-shoulder UAC credentials, the elevated process runs as the *admin account*. winget is per-user App Installer and may not be registered for that account, and is unavailable until a first logon (Microsoft Learn).
  3. Through winget, MSI codes 1618/3010 come back as winget's own `APPINSTALLER_CLI_ERROR_*` HRESULTs, not as the MSI codes ADR 0004 §4 handles.
  4. Without `--source winget`, the msstore source can prompt or fail.
  5. The winget path does not verify the catalogue-pinned hash, so the "hash pinned in the catalogue" protects only the fallback.
- **Fix:** Add a decision to ADR 0004:
  - The elevated step is `msiexec` launched via `runas` on an MSI that WinRice downloaded and verified against the pinned hash.
  - Exit codes are read from the process handle.
  - winget is dropped from v1 (see cut list), or kept with `--source winget` and an HRESULT map.
  - After install, verify the ProductCode and version against the catalogue.
  - Test the standard-user path in Sandbox with a second, non-admin account.

### I5. A failed apply after the elevated step needs a second UAC prompt and an unverified downgrade
- **Where:** spec 002 F4.1, F5.3; ADR 0003 §2–3; ADR 0004 §3; decisions 2026-12-03 ("one UAC prompt").
- **Quote:** "On failure at any later step: WinRice rolls back automatically" and "YASB 2.0.9 will be installed (Windows will ask for permission)".
- **Problem:** The tool step runs first. Rolling it back means uninstalling YASB or downgrading it, which needs another UAC prompt. Downgrade is "not verified yet". If the user declines, the result is "needs repair" after a failure the user did not cause. Spec 002 tells the user Windows will ask once. ADR 0003 §3 also leaves open whether crash recovery rolls *forward* or *back*.
- **Fix:**
  - Split every apply that changes the tool into two transactions: (a) tool install or version switch, committed as its own generation ("YASB 2.0.9 installed by WinRice"), then (b) the theme change.
  - A failure in (b) rolls back only (b), with no UAC. F5.3 then says "the theme was not applied; YASB stays installed; you can remove it in Settings".
  - ADR 0003 §3: recovery rolls back the unfinished transaction. Rolling forward only applies to (a) when the MSI already reported success.

### I6. "Before WinRice" means two different things
- **Where:** spec 002 F1.2, F7; ADR 0003 §5; decisions 2026-12-03 ("baseline").
- **Quote:** F1: "It saves the current state as the first restore point ('Before WinRice')". ADR 0003 §5: "the **baseline** (the state before WinRice first touched a slot …)".
- **Problem:** F1 snapshots at first launch. The ADR captures each slot lazily, at first touch. If the user edits their YASB config or changes the wallpaper between first launch and first apply, the two disagree, and nobody has defined which one F7 restores. F1 also does not say what is captured (all monitors' wallpaper? fonts? autostart? the whole config dir?).
- **Fix:** Define "Before WinRice" as generation 0 = the union of per-slot baselines. F1 records only *detection* (YASB present, version, config present). Each slot's baseline is captured at first touch, and any drift between F1 and that moment is the user's own state, so it goes into the baseline. Write in ADR 0003 the exact capture list per slot.

### I7. Emptying the `yasb` slot, and the first install, collide with YASB's lifecycle
- **Where:** ADR 0003 §7; spec 001 §5 step 4, §8; spec 002 F6.
- **Quote:** "After the last step, start YASB only if it was running before." versus spec 001 §5: "restart YASB (`yasbc stop`, write, `yasbc start`)". And F6: "'Remove' (empties the part back to how it was before WinRice)".
- **Problem:**
  - (a) On a first install, YASB was not running, so per ADR 0003 nothing starts. The user applies a theme and sees no bar.
  - (b) If the baseline had no YASB config, emptying the slot deletes `config.yaml`/`styles.css`. A still-installed YASB with an HKCU Run entry then launches the **first-run wizard** at next logon, which installs fonts and enables autostart behind WinRice's back. ADR 0003 §7 exists to prevent exactly that.
- **Fix:**
  - The start rule: start if YASB was running before **or** this transaction fills the `yasb` slot from empty. Enable HKCU Run in the same case, as a tracked operation.
  - Emptying the slot to "no config" must also stop YASB and remove the Run entry WinRice added. If WinRice installed YASB, the plan offers to uninstall it in the same step.

### I8. The residue contract for files YASB generates is contradictory and incomplete
- **Where:** spec 001 §8; ADR 0004 §6; ADR 0009 level 7.
- **Quote:** ADR 0009: "The diff must be empty except for an allowlist (Windows' own noise, YASB's runtime files per spec 001 §8)". ADR 0004 §6: "WinRice removes it only when it uninstalls a YASB it installed".
- **Problem:**
  - When WinRice installed YASB and removes it, ADR 0004 says `%LOCALAPPDATA%\YASB` is removed. The level 7 allowlist exempts it, so the test cannot catch the residue the ADR promises to remove.
  - Files YASB generates *because of the pack's config* are not covered by any document: `yasb_colors.css` (from `system_colors: true`), `alarms.json`, `notes.json`, `launchpad\`, `%USERPROFILE%\Pictures\YASB_Screenshots`. They stay after rollback to a baseline without a config. YASB ref §11.4 recommended deleting a generated `yasb_colors.css` that did not exist before.
- **Fix:** Add a "residue contract" table to spec 001 §8, with one row per path and the rule (removed by rollback / by tool uninstall / by WinRice uninstall / never, because it is user data). Make level 7's allowlist reference that table per scenario: "WinRice installed YASB" versus "user's YASB".

### I9. The wallpaper before-image is underspecified, so exact restore can fail
- **Where:** ADR 0003 §1, §10; spec 001 §11.
- **Quote:** "`SetWallpaper` (previous image and fit per monitor)".
- **Problem:** "Image" could mean a path or the bytes. Users often set a wallpaper from a file they later delete, or one that is a OneDrive placeholder. Windows keeps only `TranscodedWallpaper`. Other before-states are not covered at all: slideshow, Windows Spotlight, solid colour, and per-virtual-desktop wallpapers. ADR facts §6 listed position, background colour and slideshow state as "not verified". Spec 001 §11 promises a "byte-identical" wallpaper.
- **Fix:** Before-image = for each monitor, the path, a **copy of the bytes** in the store (from the source, or `TranscodedWallpaper` if the source is missing), position, background colour, and the slideshow or Spotlight state. If the prior mode was slideshow or Spotlight, restore that mode, or tell the user that WinRice cannot restore it exactly *before* applying.

### I10. Refusing reparse points also refuses OneDrive files
- **Where:** ADR 0003 §6.
- **Quote:** "Reparse points (symlinks, junctions, as dotfile managers use) are detected and refused".
- **Problem:** OneDrive Files On-Demand placeholders are reparse points (cloud tags). If `YASB_CONFIG_HOME` or the wallpaper source sits in a OneDrive folder, which is common with Known Folder Move and with "sync my dotfiles" setups, every file is refused. When offline, reading a cloud-only before-image fails.
- **Fix:** Refuse only name-surrogate reparse tags (symlink, mount point/junction). For cloud tags, hydrate the file before snapshotting, or refuse with a specific message ("This file is only in OneDrive; make it available offline"). Add both cases to ADR 0009 level 5.

### I11. Path rewriting covers only CSS `url()`, but YASB needs absolute paths in config fields too
- **Where:** spec 001 §3, §5 step 4, §6 L5.
- **Quote:** "rewrite asset paths (section 6, L5)" and "`$env:` / `%VAR%` are invalid anywhere".
- **Problem:**
  - `wallpapers.image_path` must be an absolute folder, and `applications.app_list[].icon` is a literal path. Relative paths resolve against YASB's working directory (YASB ref §1, §5). The spec defines no way for a pack to write either.
  - A pack also cannot point its wallpapers widget at its own `wallpaper` component, which is a cross-component reference.
- **Fix:** Define a placeholder token (YASB ref §11.2 suggested `${PACK_ASSETS}`, plus `${COMPONENT:<id>}` for cross-references), list exactly which config keys may contain it, and rewrite it at install. Validate that it resolves to an existing folder in the pack.

### I12. "The store stays small" is wrong once fonts and wallpapers are counted
- **Where:** ADR 0003 §4, Consequences.
- **Quote:** "Store size grows with after-images; config files are KBs, so this stays small."
- **Problem:**
  - The store holds after-images of *every file WinRice writes*, which includes font files (a Nerd Font family is tens of MB).
  - Pack folders `packs\<pack>@<commit>` are kept per commit, so every pack update duplicates its wallpapers (4K images are 5–20 MB each).
  - With 30 restore points this reaches hundreds of MB to GB.
- **Fix:** Store pack files content-addressed too, with `packs\<pack>@<commit>` as a manifest of hashes, so identical wallpapers are stored once. Show the size per restore point in Settings → Storage. Correct the consequence text.

### I13. Fonts: no pinned hash, ownership by family not defined, and removal "on the next run" may never happen
- **Where:** spec 001 §4 (`fonts`); ADR 0003 §9.
- **Quote:** "`fonts`: names from a WinRice allowlist of known fonts with an official download source" / "Fonts still in use at removal are queued and removed on the next run."
- **Problem:**
  - Font files are parsed by system components and are a classic attack surface, yet they are downloaded at apply time with no pinned hash. The tool MSI is pinned (ADR 0004 §2); fonts are not.
  - "Already installed" must be checked by *family* in both the machine and per-user font registries. GDI and DirectWrite use different names for the same font (YASB ref §6).
  - The user's other apps (for example a terminal) may start using a WinRice-installed font, and removing it breaks them.
  - There is no background process, so "next run" may be never, and the queue is lost on uninstall.
- **Fix:**
  - The catalogue pins the URL, SHA-256 and the exact file list per font.
  - Ownership: a family present before WinRice is never removed.
  - Removal deletes the HKCU value immediately and moves the file into WinRice's trash. The uninstaller retries the delete, and the UI says "finishes after you sign out".

### I14. Validating against the 2.0.9 schema while allowing any 2.x YASB can break the bar
- **Where:** spec 001 §4 (`tool.version`), §6 L3; ADR 0004 §1, §5.
- **Quote:** "the YASB v2.0.9 tag's `schema.json`" and `"version": ">=2.0.0, <3.0.0"`.
- **Problem:** A user's own YASB 2.0.7 satisfies the range, so no switch happens. A config that is valid for 2.0.9 can still use keys that 2.0.7 lacks (adaptive bar, new widgets; YASB ref §8 lists what was added in 2.0.7 and 2.0.8), and YASB 2.0.7 exits on unknown keys. The reverse also holds: YASB 2.x is LTS and may ship 2.0.10.
- **Fix (v1):**
  - Exactly one supported YASB version per WinRice release (2.0.9 now).
  - If the installed YASB differs, the plan offers an update (with the ownership question for a user-installed YASB) or refuses.
  - Validate against the schema of the version that will actually run.
  - Version ranges remain in the manifest but are informational until a second version is supported.

### I15. The identity and `winrice://` grammar are ambiguous on GitLab
- **Where:** spec 001 §4.1; ADR 0007 §4; ADR 0005 §1.
- **Quote:** "`<host>/<owner>/<repo>[/<subpath>]`" and "`install/<host>/<owner>/<repo>[/<subpath>][@<commit>]`".
- **Problem:** GitLab namespaces nest (`group/subgroup/repo`). `gitlab.com/a/b/c` can be repo `a/b` with subpath `c`, or repo `a/b/c`. Identity, and therefore history and ownership, would differ depending on how it was resolved. Case is also not normalized (GitHub owner and repo names are case-insensitive), so the same pack can appear as two.
- **Fix:**
  - Separate the subpath with `//` (Terraform's convention): `host/owner/repo//subpath`. Or drop GitLab from v1 (cut list).
  - Normalize owner and repo to the canonical case returned by the host API.
  - `@<commit>` accepts only a full 40-hex SHA.

### I16. The vision contradicts the approved consent and scripts path, and the conflict is unresolved
- **Where:** vision §Principles 2, §MVP, §Later; spec 001 §7; decisions 2026-12-02 ("Scripts allowed with consent").
- **Quote:** vision: "Packs are declarative: settings and assets only, never scripts or installers. The app validates every pack and refuses anything that can run code." and, under Later, "'Advanced' packs that show every command they run and need explicit consent."
- **Problem:** Spec 001 §3 and §7 put `scripts/` and "Install with commands, I accept the risk" into v1. The approved vision says the opposite and lists consent as later. An implementer cannot tell which one holds. The decision log says not to rewrite entries, but the vision is a versioned document and is now wrong.
- **Fix:** Either publish vision v0.2 matching spec 001, or (recommended, see cut list) move the consent path to "Later" in spec 001 and spec 002. v1 then becomes strip-only, plus the named safe-action table. Record the choice in decisions.md.

### I17. Spec 002 has no flow for pack updates or for collections
- **Where:** spec 002 §3 (F1–F10); spec 001 §4.2, §7 ("A pack update whose command list differs asks again"); ADR 0005 §4 ("update check").
- **Quote (spec 001 §7):** "A pack update whose command list differs asks again."
- **Problem:**
  - There is no screen for when WinRice checks for pack updates, how the user sees and applies one, or what the update diff shows.
  - A repo that is a collection (spec 001 §4.2) has no picker in F2.
  - Updates also open a repo-jacking risk: if an author renames their account, someone else can claim the old `owner/repo` and publish "updates" under the same identity.
- **Fix:**
  - Add F11 "Update available": checked only when My setup is opened, at most one API call per pack per day, showing an update plan in F4 style, and changes in the command list highlighted.
  - Add a collection list step to F2.
  - Store the host's immutable repository id (GitHub `repository.id`) at install, and warn if it changes on update.

### I18. Drift found at apply time silently changes a plan the user already approved
- **Where:** ADR 0007 §2; ADR 0003 §8; spec 002 F8.
- **Quote:** "A plan whose content changed since it was shown is refused." versus F8: "a dialog says what changed …, that it was saved as a restore point, and continues."
- **Problem:** Drift detection runs "before every apply". If it fires between F4 and Apply, either the plan's before-images change and the hash refuses the apply (confusing error), or the apply "continues" with a plan the user did not see.
- **Fix:** Run drift detection when the plan is *built*. Define the plan hash over user-visible content: slots, tool version, fonts and the command list. If drift is found at apply time, abort with "Something changed since you reviewed this; review again", rebuild the plan, and re-show it.

### I19. ADR 0009 crash-injection is too coarse, and its pass condition is too lenient
- **Where:** ADR 0009 Test levels §2.
- **Quote:** "run with a fake that aborts after step k for every k in 0..n … assert … the before-state or the after-state exactly, or the engine is in 'needs repair' with the pending steps named."
- **Problem:**
  - Real bugs sit *inside* a step: temp file written but not renamed, renamed but journal not marked, registry value set but type not. Aborting only between steps misses them.
  - The "or needs repair" branch lets an engine that always gives up pass every test.
- **Fix:**
  - Crash at every **call into a `winrice-sys` trait** (every syscall-level operation), not every step.
  - "Needs repair" is an accepted outcome only when the fake also injects a *persistent* fault (UAC declined, file locked past the retry budget). For a pure crash, recovery must reach the exact before-state or after-state.

### I20. ADR 0009 rests on two wrong facts: cargo-fuzz does not run on Windows, and Sandbox has no winget
- **Where:** ADR 0009 Test levels §6, §7; Continuous integration.
- **Quote:** "**Fuzzing** (`cargo-fuzz`) … Run locally and nightly" and "GitHub Actions on `windows-latest`"; level 7: "apply a pack (with a real YASB install and UAC)".
- **Problem:**
  - The cargo-fuzz README says it works "only on Unix-like operating systems (not Windows)" and needs a nightly compiler. The developer's PC and the CI are both Windows.
  - Microsoft Learn: Windows Sandbox does not include WinGet or the Store. Level 7 would silently test only the MSI fallback.
- **Fix:**
  - Keep `winrice-pack` and the parsers platform-independent and fuzz them on an `ubuntu-latest` job or in WSL. Alternatively use a Windows-capable property and fuzz approach (`proptest`/`arbitrary` with long runs).
  - Level 7: the `.wsb` logon script installs winget from its GitHub release (or the Sandbox run tests only the path v1 actually uses; see I4).
  - Add a second, non-admin user to the Sandbox scenario for I3 and I4.

### I21. Decisions missing that a developer will hit in the first milestone
- **Where:** ADR 0003 §2, §4, §11; ADR 0009 Layout; decisions Open 5(e).
- **Quote (ADR 0003 §11):** "**State format is versioned** and migrated on upgrade."
- **Problem:** These are undecided and block milestone 1:
  1. The on-disk format of the journal, generations and index: files with fsync, or SQLite.
  2. The YAML library (see C1).
  3. The QSS tokenizer approach for L5.
  4. How typed IPC bindings reach TypeScript (hand-written or generated, for example `tauri-specta`).
  5. Logging crate and rotation (decided in principle on 2026-12-03 but not in an ADR).
  6. The elevation mechanism (I4).
  7. The milestone plan (Open 5e).
- **Fix:** A short ADR 0010 "Persistence and core libraries". Recommendation: SQLite (`rusqlite`, `journal_mode=WAL`, `synchronous=FULL`) for journal, generations and index, and plain files for store blobs. That gives atomic multi-row commits for free and replaces a hand-written fsync protocol. Then write the milestone plan before code.

### I22. The signing pipeline needs two signatures per release, but the ADR describes one
- **Where:** ADR 0008 Decision §2, §5.
- **Quote:** "Every release binary and installer is Authenticode-signed before the updater signature is made" and "build, tests (ADR 0009), Authenticode signing through SignPath, updater signature".
- **Problem:** The app `.exe` must be signed *before* NSIS packs it, and the installer after. `tauri build` builds and bundles in one go and calls `signCommand` per binary. With SignPath, each call is an asynchronous submission that needs manual approval, so a CI job would block mid-build. Neither the pipeline nor the approval count per release is designed.
- **Fix:** Specify the job graph:
  1. Build the exe (`tauri build --no-bundle`, or `signCommand` pointing at a SignPath submit-and-wait step).
  2. SignPath signs the exe (approval 1).
  3. Bundle NSIS with the signed exe.
  4. SignPath signs the installer (approval 2), or use one SignPath signing policy that deep-signs both.
  5. Make the updater signature (C6) and publish.

  Verify that SignPath can deep-sign inside an NSIS installer before choosing. Add this to "Still to verify".

---

## 4. Minor

### M1. MOVEFILE_WRITE_THROUGH does not guarantee what ADR 0003 implies
- **Where:** ADR 0003 §6; ADR 0009 level 5.
- **Quote:** "call `MoveFileExW(MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)` directly (Rust `std::fs::rename` does not pass `WRITE_THROUGH`)".
- **Problem:** Per the MoveFileExW docs (ADR facts §5), the flush is guaranteed only for the cross-volume copy+delete case. Level 5's "replace with `WRITE_THROUGH`" cannot test durability.
- **Fix:** Keep the flag, but state that durability rests on `FlushFileBuffers` of the temp file plus recovery's hash re-check of each step. Reword the level 5 item as "replace + recovery re-check".

### M2. "One API call per install" is incompatible with the fork check
- **Where:** ADR 0005 §2, §4.
- **Quote:** "API calls are kept to one per install/update check".
- **Problem:** Resolving a ref is one call; checking that a commit is reachable from a branch or tag is at least one more.
- **Fix:** Run the fork check only when the commit came from the user or a link (`@<commit>`). A commit resolved from the default branch is reachable by construction. Reword to "at most two".

### M3. 1618 "retries later" has no defined owner
- **Where:** ADR 0004 §4.
- **Quote:** "the first retries later, the second finishes the transaction and tells the user a restart is needed."
- **Problem:** There is no background process, so "later" means nothing. After 3010, YASB files may be pending replacement, and `yasbc start` can run a mixed install.
- **Fix:**
  - 1618: retry in-app for 2 minutes with visible text, then abort cleanly with nothing changed.
  - 3010: do not start YASB. Mark the slot "finishes after restart" and verify the version on the next WinRice start.

### M4. `winget list` is a slow detection method
- **Where:** ADR 0004 §5.
- **Quote:** "installed programs (HKLM/HKCU uninstall keys), `winget list`, Scoop's apps folder".
- **Problem:** `winget list` can take seconds, may prompt for source agreements, and adds nothing beyond the registry for an MSI.
- **Fix:** Use `MsiEnumRelatedProducts` with the catalogue UpgradeCode, the uninstall keys, Scoop, and PATH. Also never install a second copy when a Scoop or Python YASB is found. Refuse an installed YASB 3.x (YASB ref §11.1).

### M5. `YASB_CONFIG_HOME` is read from WinRice's process environment
- **Where:** ADR 0004 §6.
- **Quote:** "The config folder is found through `YASB_CONFIG_HOME` if set, otherwise the default."
- **Problem:** WinRice's environment can differ from what YASB sees at logon, for example if the user set the variable without restarting Explorer.
- **Fix:** Read `HKCU\Environment`, then the machine environment key, and expand the value.

### M6. ADR 0009 says no clock fake is needed, but retries are time-based
- **Where:** ADR 0009 Layout.
- **Quote:** "so tests need no time fake for correctness".
- **Problem:** Retry with backoff "for a bounded time" (ADR 0003 §6), rate-limit messages and log rotation are all time-based. Without a fake, those tests are slow or flaky.
- **Fix:** Add a `Clock`/`Sleeper` trait to `winrice-sys`.

### M7. The update check is a network call that the privacy statement must cover
- **Where:** ADR 0008 §3, §7; decisions 2026-12-03 (Privacy).
- **Quote:** "WinRice checks for an update when it opens".
- **Problem:** The check contacts GitHub on every open, revealing the user's IP. The privacy statement says "no telemetry" but does not mention this.
- **Fix:** Name the update check (and pack fetches) in the privacy statement, and add a Settings toggle.

### M8. L3 rejects deprecated keys that YASB tolerates
- **Where:** spec 001 §6 L3; spec 001 §10.3 (gallery import).
- **Quote:** "the YASB v2.0.9 tag's `schema.json` (59 widget types, unknown keys rejected)".
- **Problem:** YASB silently strips deprecated keys (YASB ref §2). The exported schema very likely lacks them, so many older gallery themes would fail WinRice validation although YASB accepts them.
- **Fix:** Apply YASB's `deprecation.py` registry (strip with a note) before L3. Add one gallery theme with deprecated keys as a fixture.

### M9. Spec 001 is out of date on `winrice://` links and hosts
- **Where:** spec 001 §4.1, §1.
- **Quote:** "Later: a `winrice://install/<identity>` link" and "a plain folder in a public GitHub repo".
- **Problem:** ADR 0007 and spec 002 F2 put links in v1. ADR 0005 allows other hosts.
- **Fix:** Update the wording in the next spec revision.

### M10. decisions.md housekeeping
- **Where:** decisions.md header and Open list.
- **Quote:** "## Where things stand (updated 2026-12-02)".
- **Problem:** The header still describes the pre-ADR state, and the Open list runs 1, 2, 3, 5, 4.
- **Fix:** Refresh the header and renumber.

### M11. "The only UAC prompt" in ADR 0008 is wrong
- **Where:** ADR 0008 §1.
- **Quote:** "the only UAC prompt users ever see is for a tool install (ADR 0004)".
- **Problem:** Tool uninstall (F10, the uninstall hook) and tool rollback (I5) also prompt.
- **Fix:** Reword to "only tool install, change and removal need UAC".

### M12. URI registration must live outside theme generations
- **Where:** ADR 0007 §4, §5.
- **Quote:** "The scheme is registered per user under `HKCU\Software\Classes` as a tracked operation".
- **Problem:** If the registration is a generation operation, restoring "Before WinRice" would unregister `winrice://`.
- **Fix:** WinRice's own residue (scheme, state, WebView2 data) is tracked in a separate app-level ledger, not in slot generations.

### M13. Root config keys a pack may set are not listed
- **Where:** spec 001 §6.
- **Problem:** YASB ref §11.5 said a pack must not set `watch_*`, `debug`, `update_check` or `show_systray`. Spec 001 is silent. `systray.use_hook` (DLL injection into the tray host) and `notifications` (reads other apps' notifications) are not in the default-deny list.
- **Fix:** Add a root-key policy (forced values or rejected keys) and decide on these two widgets.

### M14. The per-folder extension allowlist is not enumerated
- **Where:** spec 001 §6 L1, §3.
- **Quote:** "only allowed extensions per folder".
- **Problem:** The allowed extensions are not listed, notably for `scripts/` (`.ps1`, `.vbs`, `.bat`? `.exe`/`.dll` must be refused, as YASB 3 addons do).
- **Fix:** Add a table of allowed extensions per folder.

### M15. Spec 002 wording promises what v1 cannot do
- **Where:** spec 002 F1.2, F3.
- **Quote:** "is YASB installed, by whom" and "Needs YASB 2.x, WinRice will switch it".
- **Problem:** Who installed YASB cannot be determined, and v1 has no version switching (I14).
- **Fix:** Use "installed before WinRice / by WinRice" and "WinRice will install/update YASB".

### Also noted (no separate id)
- ADR 0003 §11: a manually installed older WinRice must refuse a state folder with a newer format version, not migrate it down.
- ADR 0007 §3: how preview images reach the WebView is undecided (Tauri `asset:` protocol scope or a custom protocol serving validated files by id). Decide this with the CSP `img-src`.

---

## 5. Cut or postpone for v1

1. **GitLab and Codeberg adapters (ADR 0005 §1).** Ship GitHub only and keep the host-qualified identity format. This removes I15's ambiguity for v1, two adapters with recorded-response tests, and GitLab's 5/min limit. The vision itself says "GitHub link".
2. **"Install with commands" and `scripts/` (spec 001 §7, spec 002 F4.2).** v1 is strip-only, plus the named safe-action table. This removes I1's native-consent work, the scripts folder, script path rewriting, and "ask again on update". It also resolves I16. Keep the command *list* and the "these widgets won't work" sentence, because they are needed anyway.
3. **Tool version ranges, automatic switching and downgrades (spec 001 §4, ADR 0004 §3).** Support one pinned YASB version (I14). Downgrade testing and the Sandbox matrix "for every catalogue version" disappear.
4. **The winget install path (ADR 0004 §2).** Use one path: the release MSI verified against the pinned hash, run with `msiexec` via `runas` (I4). One code path, direct exit codes, no winget registration issues.
5. **A four-crate workspace (ADR 0009 Layout).** Start with `winrice-core` (modules `engine`, `pack`, `fetch`, `sys`) plus the Tauri shell. Keep the `sys` traits and fakes, which are what make crash tests possible. Split crates when a boundary actually hurts. Exception: keep `pack` platform-independent so it can be fuzzed on Linux (I20).
6. **Nightly fuzzing (ADR 0009 level 6).** Run it once before the first public release on a Linux job, for the manifest/YAML/CSS/archive parsers only.
7. **The per-release benchmark gate (ADR 0006).** Measure at milestones and before v1.0. Make the 20% regression gate active after v1.
8. **winget as a channel for WinRice itself (ADR 0008 §4).** Wait until signing is approved. An unsigned, zero-reputation NSIS installer may fail winget validation (dist facts §5).
9. **The app accent following the active theme's palette (spec 002 §6, "proposed signature").** Nice, but it adds palette extraction and a contrast fallback. Postpone.
10. **The variant picker (spec 002 F3).** Possibly postpone. Separate packs or components already cover it in v1, and palette templating will replace whole-file variants later anyway.
11. **"Keep the current look" on uninstall (ADR 0008 §6).** Drop it for v1 unless the detach operation in C5 is implemented. "Go back to Before WinRice" plus "keep the state" covers the safe cases.
