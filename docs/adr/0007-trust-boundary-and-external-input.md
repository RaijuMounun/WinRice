# ADR 0007: Trust boundary and external input

Status: Accepted (2026-12-03)

## Context
WinRice changes the user's system based on content from strangers (packs) and on input from outside the app (`winrice://` links, decided 2026-12-02). The WebView UI renders pack text and images. Consent to install commands is a security decision (decisions, 2026-12-02), so it must not be bypassable by a bug or injection in the UI.

## Decision
1. **The Rust backend is the only authority.** The UI never sends file paths, commands or registry keys; it sends typed requests that refer to backend-held objects (a plan id).
2. **Consent is enforced in the backend.** The backend builds the install plan, hashes it, and shows it; an apply request must carry that plan hash and the consent choice. A plan whose content changed since it was shown is refused.
3. **The WebView is locked down:** strict CSP, no remote scripts, styles or fonts, no navigation away from the app, external links open in the default browser only after a confirmation. Pack README and descriptions are rendered as sanitized Markdown (no HTML, no remote images); preview images are loaded only from the downloaded pack, after type and size checks.
4. **`winrice://` input** is parsed in Rust against a strict grammar (`install/<host>/<owner>/<repo>[/<subpath>][@<commit>]`); anything else is refused. A link only opens the install plan screen; it never installs (decisions, 2026-12-02). The scheme is registered per user under `HKCU\Software\Classes` as a tracked operation and removed on uninstall. Single instance (ADR 0003 §9) routes a link to the running window.
5. **WinRice's own residue** is tracked too: its state folder, the WebView2 user data folder, the URI scheme and its uninstaller entry are all removed by WinRice's uninstaller.

## Consequences
- IPC commands are few and typed; each has a test that it rejects out-of-range or unknown input.
- Showing pack content is safe by construction; no pack can run script in the UI.

## Revisit when
Packs gain richer content (videos, interactive previews) or WinRice adds network features beyond fetching packs.
