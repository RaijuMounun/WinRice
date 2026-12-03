# ADR 0007: Trust boundary and external input

Status: Accepted (2026-12-03)
Revised 2026-12-04 after the pre-production review (findings I1, I15, I18, M12, and the note on preview images).

## Context
WinRice changes the user's system based on content from strangers (packs) and on input from outside the app (`winrice://` links, decided 2026-12-02). The WebView UI renders pack text and images. Consent to install commands is a security decision (decisions, 2026-12-02), so it must not be bypassable by a bug or injection in the UI. Script injected into the WebView can send any IPC request the UI can send, so nothing the WebView sends can prove that the user clicked.

## Options for enforcing command consent
- **Plan hash plus a consent flag from the UI** (the original design): proves the plan is the one shown, not that the user chose "with commands". Injected script can send the flag itself. Not enough.
- **A backend-held token** given to the UI after the plan is shown: the token lives in the WebView, so injected script can read and use it. Not enough.
- **A native confirmation shown by the backend** (chosen): a Win32 TaskDialog created from Rust, outside the WebView. Script in the WebView can't draw, read or click it, so the click is the user's.

## Decision
1. **The Rust backend is the only authority.** The UI never sends file paths, commands or registry keys; it sends typed requests that refer to backend-held objects (a plan id).
2. **Consent is enforced in the backend.**
   - The backend builds the install plan and hashes its user-visible content: slots and what fills them, the tool version, fonts, and the command list. An apply request carries the plan id and hash; a plan that changed since it was shown is refused, and drift found at apply time stops the apply so the plan is rebuilt and shown again (ADR 0003 §8).
   - **"Install with commands" is confirmed in a native dialog.** When an apply asks for commands, the backend shows a TaskDialog owned by the main window, with text built only from the plan: the theme name, the number of commands, how many are high-risk, and the two buttons "Install with commands" and "Cancel" (default: Cancel). Only that click enables commands. The WebView choice alone means "without commands". One dialog per apply request; a second request for the same plan while a dialog is open is refused.
   - "Install without commands" needs no dialog, because it is the safe default.
3. **The WebView is locked down:** strict CSP, no remote scripts, styles or fonts, no navigation away from the app, external links open in the default browser only after a confirmation. Pack README and descriptions are rendered as sanitized Markdown (no HTML, no remote images).
   - **Preview images** are served by a custom Tauri protocol that maps an opaque id to a file in the downloaded pack, after type and size checks. The UI never sees a file path, and the CSP `img-src` allows only `'self'` and that protocol's origin. Tauri's `asset:` protocol is not used, because its scope is path-based.
4. **`winrice://` input** is parsed in Rust from the raw argument (no URL normalization first) against a strict grammar: `install/<host>/<owner>/<repo>[//<subpath>][@<commit>]`, where v1 accepts only `github.com`, `//` separates the subpath (spec 001 §4.1), and `<commit>` must be a full 40-character hex SHA. Anything else is refused. A link only opens the install plan screen; it never installs (decisions, 2026-12-02). Single instance (ADR 0003 §9) routes a link to the running window.
5. **WinRice's own residue** is tracked in the **app ledger** (ADR 0003 §5), separate from theme generations, so restoring "Before WinRice" never unregisters the scheme. The ledger holds the `winrice://` registration under `HKCU\Software\Classes` (written by WinRice at runtime and checked on every start), the state folder, the WebView2 user data folder and font deletions still pending. The uninstall cleanup removes the ledger's items (ADR 0008 §6); the uninstaller entry itself belongs to NSIS, which removes it.

## Consequences
- IPC commands are few and typed; each has a test that it rejects out-of-range or unknown input.
- Showing pack content is safe by construction; no pack can run script in the UI.
- Consent to commands costs one extra native click. That click is the security boundary, so its text must be clear in both languages.

## Revisit when
Packs gain richer content (videos, interactive previews) or WinRice adds network features beyond fetching packs.
