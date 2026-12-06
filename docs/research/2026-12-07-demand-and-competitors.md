# Demand and competitors for a safe Windows rice manager (2026-12-07)

Method: GitHub API (via `gh`), Discord public invite API, repo READMEs, web search. Reddit was NOT reachable (WebFetch blocked; direct JSON returned an HTML shell; web search returned no subreddit stats). All numbers are dated 2026-12-07 unless stated.

## Summary

- Demand for *customizing* Windows is real and growing: YASB ~5.9k stars (created 2024-07-03, ~29 months), 42k downloads for its biggest MSI release (v2.0.7), Seelen UI 18.8k stars, Windhawk 10.3k, komorebi 15.5k, GlazeWM 13.1k. Rainmeter is a mature market (~94M GitHub release downloads, 6.2k stars). Confidence: high.
- Direct evidence for a *manager/installer* is thin and mostly indirect: only a handful of YASB issues/discussions touch theme install/uninstall; no explicit request for a GUI theme manager/backup/rollback was found in YASB issues. Confidence: medium (Reddit not checked).
- One concrete pain point matches the promise: YASB discussion #1226 (2026-11-04), a user "installed Theme Kirakira" and cannot uninstall it ("It is all a bit technical for me"). Also issue #991 (2026-06-25) "YASB erroring when installing themes". Both are single data points.
- Biggest change to the picture: YASB 3 (rewrite on Qt Quick/QML) is on `main` since 2026-12-01; it cannot read YASB 2 `config.yaml`; themes/layouts/widgets become QML files. This threatens the "edit config.yaml/styles.css" target format, and it may also create a migration/backup need. Not stable yet (dev release only).
- Competitor picture is worse than the 2026-12-02 note: two new Windows rice managers with near-identical promises appeared (riceverse-apps/winrice, Tauri 2 + Rust + Vue, transaction engine, same name "WinRice"; ayokiru/winrice, Rust CLI dotfiles-for-Windows with rollback). Both 0 stars, created Oct/Nov 2026, in active development. OttoRice is dead (0 stars, last push 2026-08-25).
- Verdict: demand for the underlying hobby is high; demand for a transactional manager is plausible but unproven (no organic requests found, three zero-star competitors suggest others see the same gap but nobody has validated it). Overall confidence: medium-low. Recommend early community feedback (YASB Discord ~957 members, YASB GitHub discussions) before further building, and a decision on YASB 3.

## 1. YASB growth

- Stars: 5,904; forks 253; open issues 117; watchers 35. Created 2024-07-03 (amnweb/yasb, "YASB Reborn" fork of da-rth/yasb). Last push 2026-12-06. Source: GitHub API.
- Star history over time: NOT found (stargazers-with-timestamps endpoint returned 404 via API; searched). Only a single listing seen quoting "5.5k stars" (undated, search result). Average ~200 stars/month since creation.
- Contributors: 53 (GitHub API, 2026-12-07).
- Releases: v2.0.7 2026-09-11, v2.0.8 2026-11-07, v2.0.9 2026-11-27, `dev` (YASB 3) 2026-12-05, `preview` 2026-10-25. Roughly one stable release every 3-4 weeks.
- MSI download counts per release (GitHub asset counts): v2.0.7 42,227; v2.0.5 35,629; v2.0.6 30,891; v1.8.6 26,805; v2.0.2 22,669. (WinGet/Scoop/Chocolatey installs not included.)
- Discord ("YASB Reborn", invite qkeunvBFgX, public API): ~957 members, ~202 online (2026-12-07).
- GitHub Discussions: enabled, 192 total. Most are Q&A (setup, "YASB won't open", "text is gone and yasb be broken, idk what to do" 2026-09-12, errors 2502/2503 2026-10-03).
- Theme gallery: amnweb/yasb-themes, 473 stars, 29 forks, 73 themes in `themes.json` (2026-12-07), submission via issue template + bot, active (push 2026-12-06). YASB has a built-in theme install flow (issue #991 mentions installing themes; "Gallery Icon bug" #1108) - details of the in-app flow not verified.
- YASB 3 (announcement discussion #1273, 2026-12-01): rewrite on Qt Quick; bar, widgets, themes and layouts are QML files in the config folder; "YASB 3 can't read a YASB 2 config.yaml, so back up your config first"; YASB 2 on `v2` branch with critical fixes only; no stable YASB 3 yet; YASB Skills repo (AI agents write widgets/themes). Discussion #1265 (2026-11-30) shows users asking why the rewrite.
- Prior art on the in-ecosystem GUI: amnweb/yasb-gui (WinUI 3 config app, 65 stars, created 2026-01-13) was ARCHIVED 2026-09-12; README says development stopped. Reason not stated (not verified).

## 2. Windows rice sharing (Reddit etc.)

- r/unixporn, r/desktops, r/Windows11, r/Rainmeter subscriber counts and Windows-post activity: NOT found. Searched: direct reddit.com JSON (blocked), web search "r/Rainmeter subreddit members", "r/unixporn Windows ricing". Only stale mirrors (2023) surfaced. Would be settled by opening the subreddits in a browser.
- Complaints about setups breaking / hard to undo on Reddit: not found (searched web for yasb/komorebi/glazewm "setup broke hard to undo").
- Indirect sharing pattern: dotfile repos on GitHub. `ashish0kumar/windots` 1,885 stars (last push 2026-04-24), `scottmckendry/Windots` 477 stars (2026-09-18), many 0-2 star personal repos (e.g. Erzkanzler2k/winRice, Tokyo-Night-WinRice). People share rices as git repos + README install steps, which matches the "theme pack as git repo" model.
- Editorial coverage (tier 3-4): Windows Central "The Windows 11 customization scene is thriving because Microsoft won't give users what they want" (date not captured); articles describe a Windhawk + PowerToys + Rainmeter stack; one review notes lack of a GUI for initial setup deters novices (komorebi/GlazeWM). windowsforum.com / windowsnews.ai items are low-quality aggregators.
- Existing complaint-level evidence in YASB: discussion #1226 uninstall theme (2026-11-04), #1096-type "broke, idk what to do" (2026-09-12), issue #991 (2026-06-25), #1104 "Vague installer text" (closed 2026-09-12), #1156 "Themes should include config for both Komorebi and GlazeWM out-of-the-box" (2026-10-05, open; shows demand for multi-tool theme packs).

## 3. Rainmeter numbers

- GitHub rainmeter/rainmeter: 6,205 stars, 167 watchers, created 2012-03-31, latest releases v5.0.0.5363 (2026-11-15), v4.5.28 (2026-10-12). Still actively released.
- Release asset downloads summed across all releases: about 94.3M (two paginated pages gave 77,075,718 and 17,185,769; sum is my addition; includes all installer/portable assets, so it overstates unique users).
- Chocolatey package ~55k downloads (undated snapshot, search result). Semrush estimate of rainmeter.net traffic ~893-959k visits/month (Aug-Sep 2025; estimate, tier 4).
- DeviantArt / VisualSkins skin counts, r/Rainmeter subscriber count and trend: NOT found. DeviantArt "Rainmeter World" group showed 2.6K members (undated, search snippet).

## 4. YASB community requests

Searched amnweb/yasb issues for: GUI, theme manager, theme installer, backup, installer, switch theme, restore; and read all 2025-12 to 2026-12 discussion titles.
- No issue or discussion explicitly asking for a theme manager GUI, backup/restore, or one-click theme switching was found among the results (results were mostly unrelated keyword hits).
- Closest: discussion #816 "The idea is to add saving and deleting theme presets" (2026-03-23, 0 comments, body deleted); #1226 uninstall theme (above); #1156 multi-tool themes (above); #619 auto-installing common fonts via Chocolatey (2025-12-31, open); #877 wallpaper per light/dark (2026-04-23).
- Discussion "Share your Desktop" category exists (e.g. "I need Chinese" 2025-12-07) but is little used among the titles seen.
- Maintainer plans for a theme manager: no sign. The maintainer archived yasb-gui and YASB 3 rewrite makes themes QML. YASB 3 docs on theme handling not read (docs.yasb.dev/preview not fetched).

## 5. Competitors (light pass, 2026-12-07)

| Project | Link | What | Stars | Created | Last activity |
|---|---|---|---|---|---|
| riceverse-apps/winrice | https://github.com/riceverse-apps/winrice | Tauri 2 + Rust + Vue 3; 20-tool catalog, transaction engine (plan, backup, apply, verify, commit/rollback), try mode with auto-revert, theme library (5 official, import from GitHub link, export zip), profiles, widget; MIT; no public release yet; 19 commits | 0 | 2026-10-23 | 2026-11-07 |
| ayokiru/winrice | https://github.com/ayokiru/winrice | Rust CLI, "dotfiles for your Windows look": captures wallpaper/theme/accent/taskbar/cursors/fonts/Terminal/ricing tools into a repo, `winrice apply`, `winrice rollback`; single exe, MIT; 1 release; 30 commits | 0 | 2026-11-05 | 2026-11-06 |
| GuiOttoni/ottorice (OttoRice) | https://github.com/GuiOttoni/ottorice | .NET GUI, JSON manifests, GlazeWM/YASB/Zebar/VS Code/Zed/Windhawk, transactional rollback; also on winget (v1.0.7 per wingetgui listing) | 0 | 2026-08 | 2026-08-25 (inactive ~3.5 months) |
| MrDLingters/YASB_ThemeSwitcher | https://github.com/MrDLingters/YASB_ThemeSwitcher | PowerShell script to switch YASB color schemes | 8 | 2026-09-30 | 2026-09-30 |
| rudroneelp-sketch/RICEHUB | https://github.com/rudroneelp-sketch/RICEHUB | Personal Python ricing manager | 0 | 2026-07-14 | 2026-07-14 |
| amnweb/yasb-gui | https://github.com/amnweb/yasb-gui | WinUI 3 YASB config app, ARCHIVED 2026-09-12 | 65 | 2026-01-13 | 2026-09-12 |
| alex-ds13/komorice | https://github.com/alex-ds13/komorice | komorebi config GUI | 20 | 2024-11-04 | 2026-05-13 |
| Windhawk | https://github.com/ramensoftware/windhawk | mod manager (not theme suite) | 10,334 | 2022-01-15 | 2026-12-03 |
| Seelen UI | https://github.com/eythaann/Seelen-UI | all-in-one shell/desktop replacement with themes; named in alternatives lists as popular Rainmeter alternative | 18,833 | 2024-02-16 | 2026-12-06 |
| Zebar (glzr-io) | https://github.com/glzr-io/zebar | status bar widgets, GlazeWM sibling | 3,154 | 2023-06-30 | 2026-09-26 |

- Also note-worthy: several 0-star repos named winrice/WinRice (Erzkanzler2k, daom98749-jpg, LennoWeber, QelIz, ayokiru, riceverse-apps) - name is crowded, branding/search collision risk.
- Official YASB theme manager: none found; YASB has an in-app theme/gallery mechanism backed by yasb-themes (not fully inspected).
- Competitor claims are from READMEs only, not tested.

## Other findings

- YASB 3 incompatibility is the largest strategic risk/opportunity: WinRice's YASB support is planned around config.yaml/styles.css (YASB 2, now critical-fixes-only on `v2`). YASB 3 stable date unknown. A manager that safely backs up/migrates configs across the YASB 2 to 3 jump has a concrete moment of need.
- riceverse-apps/winrice has the same idea, name, stack (Tauri 2, Rust), engine design and rollback promise as WinRice. Worth reading its `docs/` and `catalog/` in depth; it verified 19/20 tool installs in Windows Sandbox.
- Windows Central/others frame Windows customization as "thriving" (tier 3, undated in my capture).
- YASB maintainer promotes AI-assisted theme/widget authoring (yasb-skills), which could flood the theme gallery and raise the need for safe apply/undo, or reduce need for managers if AI edits configs directly (speculation).
- GlazeWM has had stability praise and a crash-recovery watcher (search snippet, tier 3-4); komorebi/GlazeWM lack a GUI for first setup (review claim, tier 3).
- Windows Terminal, Windhawk, PowerToys, komorebi, GlazeWM are in the common stack; PowerToys 141.9k stars shows the wider Windows power-user audience.

## Not verified

- All Reddit data (sizes, trends, complaint threads). Needs browser access.
- YASB star-over-time curve; Discord size trend (only one snapshot).
- Rainmeter skin counts (DeviantArt/VisualSkins) and subreddit trend.
- How YASB's in-app theme install works and whether YASB 3 will ship a theme manager.
- Whether riceverse-apps/winrice or ayokiru/winrice will release, and their quality.

## Sources

1. YASB repo, https://github.com/amnweb/yasb (GitHub API, 2026-12-07, tier 1)
2. YASB 3 announcement, https://github.com/amnweb/yasb/discussions/1273 (2026-12-01, tier 1)
3. What to expect from YASB 3, https://github.com/amnweb/yasb/discussions/1265 (2026-11-30, tier 1/3)
4. Uninstall theme Kirakira, https://github.com/amnweb/yasb/discussions/1226 (2026-11-04, tier 3)
5. Installing themes error, https://github.com/amnweb/yasb/issues/991 (2026-06-25, tier 3)
6. Themes for both Komorebi and GlazeWM, https://github.com/amnweb/yasb/issues/1156 (2026-10-05, tier 3)
7. YASB themes repo, https://github.com/amnweb/yasb-themes (2026-12-07, tier 1)
8. YASB GUI (archived), https://github.com/amnweb/yasb-gui (archived 2026-09-12, tier 1)
9. YASB Discord invite API, https://discord.com/api/v9/invites/qkeunvBFgX?with_counts=true (2026-12-07, tier 1)
10. Rainmeter repo and releases, https://github.com/rainmeter/rainmeter (2026-12-07, tier 1)
11. riceverse-apps/winrice, https://github.com/riceverse-apps/winrice (2026-11-07, tier 1)
12. ayokiru/winrice, https://github.com/ayokiru/winrice (2026-11-06, tier 1)
13. GuiOttoni/ottorice, https://github.com/GuiOttoni/ottorice (2026-08-25, tier 1); listing https://wingetgui.com/apps/GuiOttoni-OttoRice (tier 4)
14. YASB_ThemeSwitcher, https://github.com/MrDLingters/YASB_ThemeSwitcher (2026-09-30, tier 1)
15. RICEHUB, https://github.com/rudroneelp-sketch/RICEHUB (2026-07-14, tier 1)
16. Seelen UI, Windhawk, Zebar, komorice, GlazeWM, komorebi, PowerToys repos via GitHub API (2026-12-07, tier 1)
17. Windows Central, https://www.windowscentral.com/microsoft/windows-11/windows-11-customization-thriving-microsoft-wont-give-users-what-they-want (date not captured, tier 2-3)
18. Rainmeter Chocolatey package https://community.chocolatey.org/packages/rainmeter and Semrush https://nl.semrush.com/website/rainmeter.net/overview (undated / Oct 2025, tier 4)
19. Dotfile repos: https://github.com/ashish0kumar/windots, https://github.com/scottmckendry/Windots (2026-12-07, tier 1)
