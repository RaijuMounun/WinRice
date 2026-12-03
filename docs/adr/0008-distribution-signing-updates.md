# ADR 0008: Distribution, code signing and updates

Status: Proposed (2026-12-03)

## Context
The target users are not technical (vision). A "Windows protected your PC" (SmartScreen) warning on first run makes many of them give up, and Windows 11 Smart App Control blocks unsigned, unknown apps outright, with no per-app exception (only turning the feature off system-wide). WinRice is free and open source (MIT OR Apache-2.0); the developer is an individual in Turkey with a near-zero budget. WinRice runs per user and must remove its own residue on uninstall (ADR 0007 §5). Installer budget: under 15 MB (ADR 0006). Facts and sources: `docs/research/2026-12-03-distribution-facts.md`.

Key facts:
- Azure Artifact (Trusted) Signing is not available to individuals or organizations in Turkey.
- EV certificates no longer give a SmartScreen advantage (Microsoft); reputation builds per publisher and file over time for any signature.
- SignPath Foundation signs open-source projects for free, with conditions (a public code-signing policy page, privacy statement, MFA, manual approval of each release, an existing public release before applying). The publisher shown is "SignPath Foundation".
- Certum's open-source certificate costs about EUR 49 (listed) and shows the developer's own name; signing from CI is unverified.
- Tauri 2 builds NSIS (per-user `currentUser` mode, no admin, uninstall hooks) and MSI (WiX, per-machine oriented). The WebView2 download bootstrapper adds nothing to size.
- The Tauri updater requires its own signature key (separate from Authenticode), works with GitHub Releases (`latest.json`), blocks downgrades, and can update a per-user install silently without UAC.
- The Microsoft Store is the only channel that guarantees no SmartScreen warning, but Tauri has no MSIX output and WinRice's behaviour (writing other apps' config, running winget, a URI scheme) likely conflicts with packaged-app rules.

## Options
1. **SignPath Foundation signing + NSIS per-user + GitHub Releases + winget + Tauri updater** (chosen).
2. Certum open-source certificate with the same pipeline: paid, own name shown; the fallback.
3. Unsigned: free and immediate, but SmartScreen for everyone and Smart App Control blocks it. Only while option 1 or 2 is pending.
4. Azure Artifact Signing: not available in Turkey. Ruled out unless that changes.
5. Commercial OV/EV: USD 219–600 a year, no SmartScreen benefit over others. Ruled out.
6. Microsoft Store: revisit after v1.

## Decision
1. **Installer: NSIS, per user** (`installMode: currentUser`), WebView2 `downloadBootstrapper`. No admin needed to install WinRice itself; the only UAC prompt users ever see is for a tool install (ADR 0004). One multi-language installer (Turkish and English).
2. **Signing:** apply to SignPath Foundation as soon as there is a first public pre-release. Until approved, pre-releases are unsigned, marked as previews, and the README explains the SmartScreen warning and that Smart App Control blocks them. If SignPath declines or stalls past the first stable release, buy the Certum open-source certificate. Every release binary and installer is Authenticode-signed before the updater signature is made, because the updater signs the final bytes.
3. **Updates:** the Tauri updater plugin, `latest.json` on GitHub Releases, HTTPS only, downgrades blocked. WinRice checks for an update when it opens (no background process, ADR 0006) and asks before installing; it never updates during an apply or while the journal is unfinished (ADR 0003). The updater private key lives only in a GitHub Actions secret plus an offline backup; losing it means users can't receive updates, so the backup is part of the release checklist.
4. **Channels:** GitHub Releases is the source of truth. winget accepts an individual's installer with no company behind it: the developer's own app IntQual is already published there (user, 2026-12-04). winget (`RaijuMounun.WinRice`) is the second channel: first manifest by hand, later automated (Komac or winget-releaser) from the release workflow. The Microsoft Store is revisited after v1.
5. **Release pipeline:** GitHub Actions on `windows-latest`, triggered by a version tag: build, tests (ADR 0009), Authenticode signing through SignPath, updater signature, GitHub Release with `latest.json`, winget update.
6. **Uninstall:** the NSIS pre-uninstall hook runs WinRice in a cleanup mode that asks one question: keep the current look, or go back to "Before WinRice". Either way it removes everything WinRice owns: its state folder, the WebView2 user data folder, the `winrice://` registration under HKCU and its uninstaller entry (ADR 0007 §5), and tools only if WinRice installed them and the user agrees (spec 001 §8). WinRice registers the URI scheme itself as a tracked HKCU operation, not through an installer side effect, so removal is under its control. A Sandbox end-to-end test checks that nothing is left (ADR 0009, level 7).
7. **Release transparency:** each release lists SHA-256 hashes of its files; the code-signing policy page and privacy statement that SignPath requires live in the repo and match the privacy decision (decisions, 2026-12-03).

## Consequences
- Until signing is approved, early testers see warnings; this is accepted for previews only.
- With SignPath, Windows shows "SignPath Foundation" as the publisher, not WinRice; reputation still has to build up over the first releases.
- Each release needs a manual approval step in SignPath, which is acceptable at this release pace.
- The Tauri deep-link plugin's install-time registration is not used; registration and removal are WinRice's own tracked operations.

## Still to verify (before the first public release)
SignPath approval time and that "MIT OR Apache-2.0" meets their licence terms; Certum renewal price and CI signing; whether an updater-downloaded installer triggers SmartScreen (no Mark of the Web expected); the exact NSIS `installMode` spelling in the Tauri config schema; Store availability for individuals in Turkey.

## Revisit when
SignPath declines or changes terms, Azure Artifact Signing opens to Turkey, Tauri gains MSIX output, or users report SmartScreen problems after signing.
