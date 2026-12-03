# ADR 0001: App shell: Tauri 2

Status: Proposed (2026-12-03)

## Context
WinRice is opened, used and closed; it has no background process (vision). Its core is careful system work: file transactions, registry values, scheduled tasks, fonts, wallpaper, tool installs. It needs a polished, localized UI for non-technical users. The developer knows Rust. The existing scaffold is Tauri 2.

## Options
- **Tauri 2 (Rust backend + WebView2 UI).** WebView2 ships with Windows 11 and is shared (Evergreen), so the installer stays small (reported 1–12 MB vs 100–200 MB for Electron). Capabilities and CSP give a documented permission model for what the UI may call. Memory is Chromium-class (several WebView2 processes); no rigorous Windows benchmark found.
- **WinUI 3 / .NET.** Native Windows look, lower memory, but C# instead of Rust for the system core and a heavier toolchain.
- **Rust-native GUI (Slint, egui, iced).** Lowest footprint, one language; polished, accessible, localized UI takes much more work, and these were not researched in depth.
- **Electron.** Bundles Chromium; largest installer and memory. No advantage here.

## Decision
Tauri 2. The Rust side owns every system change; the WebView side only renders and sends typed requests.

## Consequences
- Memory while open is Chromium-class. Acceptable because the app is closed after use; it never runs during gaming. Verified locally before implementation: measure cold start and working set of a release build (budget in ADR 0006).
- The UI is untrusted relative to the backend: strict CSP, minimal capabilities (no shell, no fs, no opener unless needed), every IPC command validated in Rust. This fixes the scaffold's null CSP and unused grants.
- Frontend framework is a separate decision (ADR 0002).
