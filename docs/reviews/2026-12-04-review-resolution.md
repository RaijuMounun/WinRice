# Pre-production review: resolution (2026-12-04)

How each finding of `2026-12-04-preproduction-review.md` and each "cut or postpone" item was handled. Scope decisions come from decisions.md, entry "2026-12-04: Pre-production review: scope decisions"; they override the review where they differ.

## Findings

| Id | Resolution | Where | Note |
| :- | :- | :- | :- |
| C1 | applied | spec 001 §6 (intro, L2, L5); ADR 0010 §2–3; ADR 0009 level 4 | WinRice installs its own serialization; typed YAML tree refuses anchors, aliases, merge keys, tags; strings checked after unescaping; CSS re-emitted from tokens; differential fixtures. |
| C2 | applied | spec 001 §6 L3, §7, §11; ADR 0003 §7 | Stripping removes whole widgets and their references; L3 re-run on output; post-start health check rolls back. |
| C3 | applied | ADR 0008 §6, Key facts; spec 002 F10, F12; ADR 0001 Consequences | Hook skips updates; reinstall keeps data unless "Delete app data"; silent = non-destructive; native dialog; failure aborts uninstall; state folder = `%LOCALAPPDATA%\<bundle identifier>` so NSIS deletes it and WebView2 data; F10 reuses the cleanup. `_?=` not used as a signal (NSIS reinstall passes no marking flag; checked in `reinstall.nsh`). |
| C4 | applied | spec 001 §2; ADR 0003 §5, §8; spec 002 F6, F8 | Wallpaper "managed by YASB" not drift-tracked; drift generations merged and outside retention. |
| C5 | applied (by removal) | ADR 0008 §6; spec 002 F12, §4 | "Keep the current look" dropped for v1 (scope decision); detach listed as later. |
| C6 | applied | ADR 0008 §3, §5 | Updater key never in CI, signed offline on the developer's PC; Authenticode check of updates; CI hardening; key-compromise procedure. |
| I1 | applied | ADR 0007 Options, §2; spec 001 §7; spec 002 F4 | Native TaskDialog from Rust enforces "with commands"; backend-held token rejected (readable by injected script). |
| I2 | applied | spec 001 §6 L4; ADR 0009 level 4 | Per-widget verb allowlist; destructive and ShellExecute verbs go to the command list; keybinding key rules and denylist; fixtures. |
| I3 | applied | ADR 0004 §4; spec 002 F7, F10; ADR 0009 level 7 | Profile and any-session `yasb.exe` checks in the elevated step; never uninstall/downgrade if another profile uses YASB. |
| I4 | applied | ADR 0004 Options, §2, §4; ADR 0001 Consequences; ADR 0010 §6 | `ShellExecuteExW` runas on a windowless WinRice entry point running `msiexec`; exit codes direct; hash re-checked in an admin-only folder; ProductCode/version verified; no winget. |
| I5 | applied | ADR 0003 §2, §3; ADR 0004 §4; spec 002 F4, F5, F7 | Tool change is its own transaction and restore point; theme failure rolls back without UAC; recovery rolls back, forward only after MSI success. |
| I6 | applied | ADR 0003 §5; spec 001 §2; spec 002 F1, F7 | Generation 0 = union of per-slot baselines captured at first touch; F1 records detection only; capture list per slot. |
| I7 | applied | ADR 0003 §7; spec 001 §8; spec 002 F6 | Start rule includes filling an empty slot (with Run entry); emptying to no config stops YASB, removes Run entry, offers uninstall. |
| I8 | applied | spec 001 §8 (residue contract); ADR 0009 level 7; ADR 0004 §6 | Table of every path and who removes it; level 7 allowlist per scenario. |
| I9 | applied | ADR 0003 §1 | Before-image = per-monitor path, byte copy (or `TranscodedWallpaper`), position, colour, slideshow and Spotlight state; inexact cases told before applying. |
| I10 | applied | ADR 0003 §6; ADR 0009 level 5 | Only name-surrogate reparse points refused; OneDrive placeholders read (hydrated) or refused with a specific message. |
| I11 | applied | spec 001 §3 (path placeholders) | `${COMPONENT}` and `${COMPONENT:<id>}` for listed keys, validated to resolve inside the pack. |
| I12 | applied | ADR 0003 §4, Consequences; spec 002 F10 | Pack files content-addressed, materialized only for the active generation; size per restore point shown; consequence corrected. |
| I13 | applied | ADR 0003 §9; ADR 0004 §1; spec 001 §4 | Fonts pinned (URL, SHA-256, file list); ownership by family; immediate HKCU removal, retry, `RunOnce` fallback at uninstall. |
| I14 | applied (modified) | ADR 0004 §1, §3; spec 001 §4, §6 L3; spec 002 F3 | One pinned YASB per release, switched automatically (scope decision); ranges must include the pinned version; schema of that version. |
| I15 | applied | spec 001 §4.1; ADR 0005 §2; ADR 0007 §4 | `//` subpath separator; canonical case from the API; full 40-hex SHA only; GitHub only in v1. |
| I16 | applied | vision.md (v0.2, Principles 2, MVP, Later, Out of scope) | Vision now matches the approved consent and scripts path (cut rejected by the user). |
| I17 | applied | spec 002 F2 (step 3), F11; ADR 0005 §2, §5 | Update flow, collection picker, repository-id check against repo-jacking. |
| I18 | applied | ADR 0003 §8; ADR 0007 §2; spec 002 F5 | Drift checked when the plan is built; hash over user-visible content; apply-time drift aborts and re-shows the plan. |
| I19 | applied | ADR 0009 level 2; ADR 0009 Layout (fault list) | Crash at every `sys` call; "needs repair" passes only with a persistent fault. |
| I20 | applied | ADR 0009 levels 6, 7; CI | cargo-fuzz on Linux once before first public release; Sandbox needs no winget (MSI path); non-admin account scenario. |
| I21 | applied (partly) | new ADR 0010; decisions.md Open 4(f) | Storage (SQLite + blob files), YAML, CSS, IPC types, logging, elevation decided. The milestone plan is not written here: it is its own document, kept as an open item. |
| I22 | applied | ADR 0008 §2, §5, Still to verify | Job graph with `--no-bundle`, `tauri bundle`, two SignPath approvals (or one deep-sign, to verify). |
| M1 | applied | ADR 0003 §6; ADR 0009 level 5 | Durability rests on the flushed temp file plus recovery re-check; test reworded. |
| M2 | applied | ADR 0005 §3, §5 | Fork check only for user/link commits; "at most two" API calls. |
| M3 | applied | ADR 0004 §4; ADR 0003 §7; spec 002 F5 | 1618: 2-minute in-app retry then clean abort; 3010/1641: no start, "finishes after restart", version re-checked. |
| M4 | applied | ADR 0004 §3, §5 | `MsiEnumRelatedProducts` instead of `winget list`; no second copy over Scoop/Python; 3.x refused. |
| M5 | applied | ADR 0004 §6 | `YASB_CONFIG_HOME` from `HKCU\Environment`, then the machine key, expanded. |
| M6 | applied | ADR 0009 Layout | `Clock` trait with a fake. |
| M7 | applied | ADR 0008 §3; spec 002 F10 (Privacy); decisions.md Open 4(b) | Privacy statement names the update check and pack fetches; Settings toggle. |
| M8 | applied | spec 001 §6 (deprecated keys); ADR 0009 level 4 | YASB's deprecation registry applied before L3; gallery fixture. |
| M9 | applied | spec 001 §1, §2, §4.1 | `winrice://` links in v1; hosts wording matches ADR 0005. |
| M10 | applied | decisions.md "Where things stand", "Open" | Header refreshed; Open list renumbered 1–6. |
| M11 | applied | ADR 0008 §1 | "Only installing, changing or removing a tool needs UAC". |
| M12 | applied | ADR 0003 §5; ADR 0007 §5 | App ledger separate from generations. |
| M13 | applied | spec 001 §6 L4 (root keys, widgets with system reach) | Root-key policy; systray and notifications allowed and named in details. |
| M14 | applied | spec 001 §3 (allowed files table) | Extensions per folder; executables never allowed in `scripts/`. |
| M15 | applied | spec 002 F1, F3, F6, F10 | "installed before WinRice / by WinRice"; "WinRice will install/update YASB". |
| Also noted 1 (newer state format) | applied | ADR 0003 §11 | Older WinRice refuses a newer state format; never migrates down. |
| Also noted 2 (preview images) | applied | ADR 0007 §3 | Custom protocol serving validated files by opaque id; CSP `img-src` limited to it; `asset:` not used. |

## Cut or postpone list

| Id | Resolution | Where | Note |
| :- | :- | :- | :- |
| Cut 1 (GitLab/Codeberg) | applied | ADR 0005; spec 001 §2, §4.1; spec 002 F2; vision | GitHub only in v1; identity stays host-qualified. |
| Cut 2 (commands and `scripts/`) | not applied | spec 001 §7; ADR 0007 §2; vision | User kept it in v1; I1 hardening (native dialog) applied instead. |
| Cut 3 (version ranges, switching, downgrades) | applied (modified) | ADR 0004 §3; spec 001 §4 | One pinned version, switched automatically; ranges kept but must include it (user's modification). |
| Cut 4 (winget install path) | applied | ADR 0004 | MSI with pinned hash via `msiexec` only. |
| Cut 5 (four-crate workspace) | applied | ADR 0009 Layout | One `winrice-core` crate with modules; `pack` platform-independent. |
| Cut 6 (nightly fuzzing) | applied | ADR 0009 level 6 | Once before first public release, on Linux. |
| Cut 7 (per-release benchmark gate) | applied | ADR 0006 Measurement | Measure at milestones; 20% gate after v1.0. |
| Cut 8 (winget channel for WinRice) | not applied | ADR 0008 §4 | User kept it (IntQual is on winget unsigned); validation risk accepted. |
| Cut 9 (theme-following accent) | not applied | spec 002 §5, §6; vision MVP | User kept it as the last milestone; marked decided. |
| Cut 10 (variant picker) | not applied | spec 002 F3; vision MVP | User kept it. Spec 001 does not yet define the variant format (model in decisions.md 2026-12-02); to add before that feature. |
| Cut 11 ("keep the current look") | applied | ADR 0008 §6; spec 002 F12 | Dropped for v1; detach is a later feature. |

## Choices that need the user's confirmation

1. Pack identity uses `//` before a subpath (`owner/repo//nord`), changing the approved format (spec 001 §4.1).
2. Uninstall without "Delete app data" (the default) keeps the theme and restore points; only a ticked box restores "Before WinRice" (ADR 0008 §6, spec 002 F12).
3. A silent uninstall keeps a WinRice-installed YASB; an interactive one asks (ADR 0008 §6).
4. A rotating YASB wallpaper puts the wallpaper slot in "Changed by YASB" mode instead of forbidding rotation (spec 001 §2).
5. Manual-change notices are non-blocking instead of a dialog (spec 002 F8).
6. WinRice always writes `update_check: false` into the YASB config (spec 001 §6 L4).
7. The systray (`use_hook`) and notifications widgets are allowed (spec 001 §6 L4).
8. User data YASB widgets write (notes, alarms, screenshots) is never removed (spec 001 §8).
9. A user-installed YASB at another version is switched only after asking; a Scoop YASB must be updated by the user (ADR 0004 §3).
10. Bundle identifier, for example `io.github.raijumounun.winrice`, fixed before the first release (ADR 0008 §6).
11. Vision v0.2 wording.
