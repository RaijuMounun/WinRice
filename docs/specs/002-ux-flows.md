# Spec 002: UX flows (v1)

Status: approved by the user, 2026-12-03 (open questions resolved in section 5). The clickable prototype is built from this.
Inputs: `docs/vision.md`, spec 001, ADRs 0003, 0004, 0007, `docs/decisions.md`.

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
- **Settings** (Ayarlar): language, tools, storage, about.

## 3. Flows

### F1. First run
1. Welcome screen: one sentence on what WinRice does, language picker (defaults to the Windows language), "Get started".
2. WinRice looks at the PC: is YASB installed, by whom, which version; is there an existing YASB config. It saves the current state as the first restore point ("Before WinRice") and says so in one line.
3. Lands on Discover with an empty state: "Paste a theme link to start" and an example link.

### F2. Add a theme
1. The user pastes a link (`owner/repo`, a full URL, or opens a `winrice://` link). WinRice normalizes it and shows the identity it understood.
2. Progress with text: "Downloading", "Checking safety", "Reading the theme". Errors are specific and fixable ("This repo has no winrice.json", "GitHub limit reached, try again in a few minutes").
3. Opens the **theme page** (F3).

### F3. Theme page
- Preview images (carousel), name, author, licence, short description (sanitized Markdown, ADR 0007).
- **Parts** list: each component with a checkbox (all checked by default). Unchecking one installs the rest only (partial install). A part that would replace something active says so: "Replaces your current bar".
- **Variant picker** per part when the part has variants (colour swatches for palettes).
- **Compatibility line:** "Works with your YASB" / "Needs YASB 2.x, WinRice will switch it (Windows will ask for permission once)" / "Not supported yet".
- A **safety line** if commands were found: "Runs 3 commands, you'll choose on the next screen".
- Main button: "Review and apply".

### F4. Install plan and consent (one screen)
1. **What will change**, in plain sentences: "Your bar will change to Catppuccin Mocha", "Wallpaper will change", "YASB 2.0.9 will be installed (Windows will ask for permission)", "1 font will be installed".
2. **Commands** block, only if commands were found:
   - Summary: "This theme runs 3 commands on your computer. The safe way is to install without them, but these won't work then: weather widget, power menu."
   - Two choices, safe one selected: "Install without commands" / "Install with commands, I accept the risk".
   - "Show details": each command, when it runs (click, timer, startup), the raw command, risk tag; high-risk ones highlighted.
3. **Restore point line:** "You can undo this at any time from History."
4. Buttons: "Apply" and "Cancel". The plan hash goes with Apply (ADR 0007).

### F5. Applying
1. Step list with live status (elevated step first: the UAC prompt appears here if needed).
2. If the user declines UAC: "Nothing was changed" and back to the plan.
3. On failure at any later step: WinRice rolls back automatically and says what failed in plain words, with "Show technical details".
4. On success: "Done" screen with a screenshot-like summary, "Undo" button, and "Go to My setup".

### F6. My setup
- One card per part (Bar, Wallpaper): what fills it (theme name, variant, source), applied when, and actions: "Change variant", "Remove" (empties the part back to how it was before WinRice), "Open theme page".
- Tool card: YASB version, installed by WinRice or by the user, running or not.

### F7. History and restore
- List of restore points, newest first, each with a one-line summary ("Applied Catppuccin Mocha bar", "Manual changes found", "Restored to 12 Nov"), date, and what it changed (expand).
- "Restore this point" opens the same plan screen (F4 style) showing what will change, then applies as a new restore point (append-only).
- The "Before WinRice" point is pinned at the bottom and can't be deleted.

### F8. Manual changes found (drift)
When WinRice starts or before an apply/restore, if something it manages was changed outside WinRice: a dialog says what changed ("Your bar settings were edited outside WinRice"), that it was saved as a restore point, and continues. No data is lost.

### F9. Needs repair
If an earlier operation could not finish (ADR 0003): a banner on every screen: "An earlier change didn't finish: 2 steps pending", with "Try again" and "Details". New applies are disabled until it is fixed.

### F10. Settings
- Language.
- Tools: YASB (version, owner, "Uninstall" only if WinRice installed it; warns if other Windows users have a YASB setup).
- Storage: restore points kept (default 30), space used, "Clean up old points".
- About: version, licence, links.
- "Remove WinRice completely": explains what will be restored and removed, then does it.

## 4. Later flows (not in the v1 prototype)
YASB gallery import (v1 milestone after the core), export my setup as a pack, publish to GitHub, topic discovery, palette templates.

## 5. Resolved questions (user, 2026-12-03)
1. Restore points kept by default: 30.
2. Visual direction: "Windows behaviour, WinRice personality" (section 6).

## 6. Visual direction

Positioning: WinRice is neither "Windows is bad, we fix it" nor a plain Windows helper. It is "make Windows yours, safely". An anti-Windows tone would scare the target user and undercut trust in a tool that asks for UAC; a Settings-app look would make WinRice feel like more of the same.

- **Behaves like Windows:** window chrome and caption buttons, a subtle Mica backdrop, scrolling, keyboard and focus rules, dialogs and UAC wording. This is where trust comes from.
- **Looks like WinRice:** its own accent, heading typeface and dark showcase surfaces; not the default Windows blue, not grey Settings-style lists. Theme previews are the largest thing on Discover and theme pages.
- **Wears your rice (proposed signature):** the app's accent follows the palette of the active theme, so the app itself changes when the desktop does. Falls back to the WinRice accent when nothing is applied. Contrast is checked against WCAG AA; a palette that fails falls back.
