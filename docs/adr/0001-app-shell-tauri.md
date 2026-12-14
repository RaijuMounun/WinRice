# ADR 0001: App shell: Tauri 2

Status: Accepted (2026-12-03)
Revised 2026-12-04 after the pre-production review (findings I4, C3).

## Context
WinRice is opened, used and closed; it has no background process (vision). Its core is careful system work: file transactions, registry values, scheduled tasks, fonts, wallpaper, tool installs. It needs a polished, localized UI for non-technical users. **The user's first criterion is how good the UI looks and feels; memory only decides between options that can reach a similar visual quality** (user, 2026-12-03). The developer knows Rust. The existing scaffold is Tauri 2.

## Options
- **Tauri 2 (Rust backend + WebView2 UI).** WebView2 ships with Windows 11 and is shared (Evergreen), so the installer stays small (reported 1–12 MB vs 100–200 MB for Electron). Capabilities and CSP give a documented permission model for what the UI may call. Memory is Chromium-class (several WebView2 processes); no rigorous Windows benchmark found.
- **WinUI 3 / .NET.** Native Windows look, lower memory, but C# instead of Rust for the system core and a heavier toolchain.
- **Rust-native GUI (Slint, egui, iced).** Lowest footprint, one language; polished, accessible, localized UI takes much more work, and these were not researched in depth.
- **Electron.** Bundles Chromium; largest installer and memory. No advantage here.

## Decision
Tauri 2. The Rust side owns every system change; the WebView side only renders and sends typed requests.

Why it wins on the first criterion: the web platform has the richest tools for a beautiful UI (CSS layout and animation, mature component libraries, design prototypes that are already HTML/CSS). WinUI 3 looks most "native Windows"; Tauri windows are expected to reach a similar feel with Mica/Acrylic backdrops (verified 2026-12-14, M0 spike 2: Mica, Mica Alt and Acrylic work and switch at runtime with no lag). Rust-native GUIs would need far more work for the same visual result.

## Consequences
- Memory while open is Chromium-class. Acceptable because the app is closed after use; it never runs during gaming. The installer and memory numbers found are blog-tier, so a release build is measured locally before implementation goes far (budget in ADR 0006).
- The UI is untrusted relative to the backend: strict CSP, minimal capabilities (no shell, no fs, no opener unless needed), every IPC command validated in Rust, consent enforced in the backend (ADR 0007). This fixes the scaffold's null CSP and unused grants.
- The WebView2 user data folder is WinRice residue. Tauri puts it in `%LOCALAPPDATA%\<bundle identifier>` (checked in the Tauri 2.11 source), which is also WinRice's state folder and the folder the uninstaller deletes (ADR 0008 §6).
- **Two windowless entry points** live in the same executable (revised 2026-12-04). `main` checks the arguments before Tauri starts, so neither creates a WebView:
  - `--elevated-tool-step <request file>`: started through UAC for the tool step (ADR 0004 §4). It does only that step and exits.
  - `--uninstall-cleanup`: started by the uninstaller hook (ADR 0008 §6). Any question it asks is a native Windows dialog.
  Both accept a fixed, strictly parsed argument set and refuse anything else.
- **Backdrop (added 2026-12-14, M0 spike 2).** The window is transparent and Mica is the default backdrop (spec 002). The page background is transparent only while a backdrop effect is applied; when none is (Windows 10, or `set_effects` fails), the page paints a solid theme colour, because a transparent window with no effect shows the desktop straight through. Windows itself draws a solid colour for inactive windows and when the user turns transparency effects off.
- Frontend framework is a separate decision (ADR 0002).

## Revisit when
The first UI prototype can't reach the intended visual quality, or the measured footprint misses ADR 0006 by a wide margin.
