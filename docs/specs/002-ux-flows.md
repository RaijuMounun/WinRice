# Spec 002: UX flows (v1)

Status: approved by the user, 2026-12-03 (open questions resolved in section 5). The clickable prototype is built from this.
Revised 2026-12-04 after the pre-production review (findings C2, C3, C4, I1, I3, I5, I6, I7, I12, I14, I17, I18, M3, M7, M15; scope decisions in decisions.md 2026-12-04).
Inputs: `docs/vision.md`, spec 001, ADRs 0003, 0004, 0007, 0008, `docs/decisions.md`.

## 1. UX principles

1. **Beginner first, expert reachable.** Plain words by default; details one click away (progressive disclosure). No jargon on the surface: "generation" is shown as a **restore point** ("geri dönüş noktası"), "slot" as the thing it is ("Bar", "Wallpaper").
2. **Nothing happens without a plan.** Every change shows what will change before it happens, in one screen.
3. **Undo is always visible.** After every apply, an "Undo" action stays on screen; History can go back to any point.
4. **Safe default, honest cost.** The default choice is always the safe one, and the screen says what it costs.
5. **Calm and fast.** No spinners without text; long steps say what they are doing; animations are short and can be turned off (Windows "reduce motion" is respected).
6. **Localized and accessible from day one.** Turkish and English; full keyboard use; visible focus; contrast at WCAG AA; screen-reader labels.

## 2. Navigation

A left sidebar with four places, plus a top area for the "add theme" field:
- **Discover** (Keşfet): add a theme by link; later, the YASB gallery and topic search.
- **My setup** (Kurulumum): what is active now, per part (Bar, Wallpaper).
- **History** (Geçmiş): restore points.
- **Settings** (Ayarlar): language, tools, storage, privacy, about.

## 3. Flows

### F1. First run
1. Welcome screen: one sentence on what WinRice does, language picker (defaults to the Windows language), "Get started".
2. WinRice looks at the PC: is YASB installed (before WinRice), which version, is there an existing YASB config. It changes nothing and saves nothing but this detection. One line says: "Before WinRice is kept: each part is saved the first time WinRice changes it." ("Before WinRice" is defined in spec 001 §2.)
3. Lands on Discover with an empty state: "Paste a theme link to start" and an example link.

### F2. Add a theme
1. The user pastes a link (`owner/repo`, a full GitHub URL, or opens a `winrice://` link). WinRice normalizes it and shows the identity it understood. A link to another host gets "Only GitHub links work in this version".
2. Progress with text: "Downloading", "Checking safety", "Reading the theme". Errors are specific and fixable ("This repo has no winrice.json", "GitHub limit reached, try again in a few minutes").
3. If the repo is a collection (spec 001 §4.2), a list of its packs with name and preview; the user picks one.
4. Opens the **theme page** (F3).

### F3. Theme page
- Preview images (carousel), name, author, licence, short description (sanitized Markdown, ADR 0007).
- **Parts** list: each component with a checkbox (all checked by default). Unchecking one installs the rest only (partial install). A part that would replace something active says so: "Replaces your current bar".
- **Variant picker** per part when the part has variants (colour swatches for palettes).
- **Compatibility line:** "Works with your YASB" / "WinRice will install YASB 2.0.9 (Windows will ask for permission)" / "WinRice will update YASB to 2.0.9 (Windows will ask for permission)" / "Your YASB was installed before WinRice; you'll be asked before it is updated" / "Update YASB with Scoop to 2.0.9 first" / "Not supported by this WinRice version".
- A **safety line** if commands were found: "Runs 3 commands, you'll choose on the next screen".
- Main button: "Review and apply".

### F4. Install plan and consent (one screen)
1. **What will change**, in plain sentences: "Your bar will change to Catppuccin Mocha", "Wallpaper will change", "1 font will be installed".
   - If YASB must be installed or switched: "First, YASB 2.0.9 will be installed, as its own restore point (Windows will ask for permission)."
   - If the wallpaper can't be restored exactly later (slideshow, Spotlight): it says so here.
2. **Commands** block, only if commands were found:
   - Summary: "This theme runs 3 commands on your computer. The safe way is to install without them, but these won't work then: weather widget, power menu."
   - Two choices, safe one selected: "Install without commands" / "Install with commands, I accept the risk".
   - "Show details": each command, when it runs (click, timer, startup, hotkey), the raw command, risk tag; high-risk ones highlighted.
3. **Restore point line:** "You can undo this at any time from History."
4. Buttons: "Apply" and "Cancel". The plan id and hash go with Apply (ADR 0007). If "with commands" is selected, Windows shows a WinRice confirmation dialog naming the number of commands; only "Install with commands" there enables them (ADR 0007 §2).

### F5. Applying
1. Step list with live status. A tool install or switch comes first, as its own step: the UAC prompt appears here. While another installer is busy: "Waiting for another installation to finish" (up to 2 minutes, then it stops with nothing changed).
2. If the user declines UAC: "Nothing was changed" and back to the plan.
3. If something changed since the user reviewed the plan: "Something changed since you reviewed this; review again", and the rebuilt plan is shown.
4. The last step is "Checking that the bar started" (ADR 0003 §7).
5. On failure in the theme part (including a bar that doesn't start): WinRice rolls the theme back automatically, with no second permission prompt, and says what failed in plain words, with "Show technical details". If YASB was installed in step 1, it says: "The theme was not applied. YASB stays installed; you can remove it in Settings."
6. If Windows needs a restart for YASB: "Restart Windows to finish installing YASB"; the bar part shows "finishes after restart".
7. "Cancel" works until changes start: while planning, downloading, waiting for another installer or for the UAC prompt; nothing is changed then. Once the first change is written the button reads "Can't stop now" and is disabled, because stopping would mean a rollback in the middle; the user can undo from History right after (decided 2026-12-18, architecture review).
7. On success: "Done" screen with a screenshot-like summary, "Undo" button, and "Go to My setup".

### F6. My setup
- One card per part (Bar, Wallpaper): what fills it (theme name, variant, source), applied when, and actions: "Change variant", "Remove", "Open theme page".
  - "Remove" empties the part back to how it was before WinRice. For the bar, if there was no YASB setup before WinRice, this also stops YASB and its autostart; if WinRice installed YASB, the plan offers to uninstall it too.
  - While the bar rotates wallpapers, the Wallpaper card says "Changed by YASB" (spec 001 §2).
- Tool card: YASB version, "installed by WinRice" or "installed before WinRice", running or not.
- Opening My setup checks for pack updates (F11).

### F7. History and restore
- List of restore points, newest first, each with a one-line summary ("Applied Catppuccin Mocha bar", "YASB 2.0.9 installed by WinRice", "Manual changes found", "Restored to 12 Nov"), date, and what it changed (expand).
- "Restore this point" opens the same plan screen (F4 style) showing what will change, then applies as a new restore point (append-only). Restoring past a YASB install includes removing that YASB as its own step (UAC). If the user declines, the theme is still restored and YASB stays installed; the result says so.
- The "Before WinRice" point is pinned at the bottom and can't be deleted. If another Windows user on this PC uses YASB, restoring it keeps YASB installed and says so (ADR 0004 §4).

### F8. Manual changes found (drift)
When WinRice starts or builds a plan, if something it manages was changed outside WinRice, it is saved as a restore point and a short notice says what changed ("Your bar settings were edited outside WinRice; saved as a restore point"). The notice doesn't block; it stays until dismissed. Repeated manual changes are merged into one restore point and don't count toward the 30 kept, so no real restore point is lost. No data is lost.

### F9. Needs repair
If an earlier operation could not finish (ADR 0003): a banner on every screen: "An earlier change didn't finish: 2 steps pending", with "Try again" and "Details". New applies are disabled until it is fixed.
- After three failed tries in a row, the banner suggests restarting the PC and trying again (most locks clear on restart).
- After that, "Details" also offers a last resort: "Keep things as they are". It explains that nothing is deleted: the current state, half-finished parts included, is saved as a "manual changes" restore point, the block is lifted, and any earlier point can still be restored from History. It asks for confirmation before acting.

### F10. Settings
- Language.
- Tools: YASB (version, "installed by WinRice" or "installed before WinRice", "Uninstall" only if WinRice installed it). Uninstalling asks for Windows permission; if another Windows user uses YASB, it is kept and the result says so (the check needs that permission).
- Storage: restore points kept (default 30), space used in total and per restore point, "Clean up old points".
- Privacy: "Check for WinRice updates when it opens" (on by default). The text says WinRice contacts GitHub only for this check and for themes the user adds.
- About: version, licence, links.
- "Remove WinRice completely": explains that every part goes back to "Before WinRice", that YASB is removed if WinRice installed it and the user agrees, and that WinRice's restore points are deleted. Then it does that and starts the Windows uninstaller (F12).

### F11. Update available
- Checked only when My setup opens, at most once per pack per day (ADR 0005 §5).
- A part with an update shows "Update available"; "Review update" opens an F4-style plan for the new commit with what changes. Changes to the command list are highlighted, and the consent choice is asked again if the list differs.
- If the repository behind the link is no longer the same one (its GitHub id changed), the update is not offered as the same theme and a warning explains why.

### F12. Uninstalling WinRice
From Windows Settings, from "Remove WinRice completely", or silently (ADR 0008 §6):
- An interactive uninstall asks one question in a native WinRice dialog: **"Go back to how it was before WinRice and delete everything" (recommended, default)**, with an "Also remove YASB" checkbox if WinRice installed it, or **"Keep my theme and history for a reinstall"**. NSIS's "Delete app data" box picks the first answer without asking.
- A silent uninstall (for example `winget uninstall`) changes nothing on the desktop and keeps the history, because it can't ask.
- If WinRice is open: "Close WinRice first". If going back fails, the uninstall stops and WinRice shows "needs repair" when opened again.
- "Keep the current look and delete WinRice's data" is not offered in v1.

## 4. Later flows (not in the v1 prototype)
YASB gallery import (v1 milestone after the core), export my setup as a pack, publish to GitHub, topic discovery, palette templates, keeping the current look on uninstall (detach).

## 5. Resolved questions (user, 2026-12-03 and 2026-12-04)
1. Restore points kept by default: 30.
2. Visual direction: "Windows behaviour, WinRice personality" (section 6).
3. The app accent follows the active theme (section 6): decided, built in the last v1 milestone (user, 2026-12-04).

## 6. Visual direction

Positioning: WinRice is neither "Windows is bad, we fix it" nor a plain Windows helper. It is "make Windows yours, safely". An anti-Windows tone would scare the target user and undercut trust in a tool that asks for UAC; a Settings-app look would make WinRice feel like more of the same.

- **Behaves like Windows:** window chrome and caption buttons, a subtle Mica backdrop, scrolling, keyboard and focus rules, dialogs and UAC wording. This is where trust comes from.
- **Looks like WinRice:** its own accent, heading typeface and dark showcase surfaces; not the default Windows blue, not grey Settings-style lists. Theme previews are the largest thing on Discover and theme pages.
- **Wears your rice (decided signature, last v1 milestone):** the app's accent follows the palette of the active theme, so the app itself changes when the desktop does. Falls back to the WinRice accent when nothing is applied. Contrast is checked against WCAG AA; a palette that fails falls back.
