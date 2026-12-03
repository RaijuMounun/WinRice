# ADR 0008: Distribution, code signing and updates

Status: Accepted (2026-12-04). Proposed 2026-12-03, revised after review (2026-12-04; findings C3, C5, C6, I22, M7, M11; cut-list items 8 and 11 as decided in decisions.md 2026-12-04).

## Context
The target users are not technical (vision). A "Windows protected your PC" (SmartScreen) warning on first run makes many of them give up, and Windows 11 Smart App Control blocks unsigned, unknown apps outright, with no per-app exception (only turning the feature off system-wide). WinRice is free and open source (MIT OR Apache-2.0); the developer is an individual in Turkey with a near-zero budget. WinRice runs per user and must remove its own residue on uninstall (ADR 0007 §5). Installer budget: under 15 MB (ADR 0006). Facts and sources: `docs/research/2026-12-03-distribution-facts.md`; uninstall details checked in the Tauri NSIS template (`installer.nsi`, `reinstall.nsh`, `dev` branch, 2026-12-04).

Key facts:
- Azure Artifact (Trusted) Signing is not available to individuals or organizations in Turkey.
- EV certificates no longer give a SmartScreen advantage (Microsoft); reputation builds per publisher and file over time for any signature.
- SignPath Foundation signs open-source projects for free, with conditions (a public code-signing policy page, privacy statement, MFA, manual approval of each release, an existing public release before applying). The publisher shown is "SignPath Foundation".
- Certum's open-source certificate costs about EUR 49 (listed) and shows the developer's own name; signing from CI is unverified.
- Tauri 2 builds NSIS (per-user `currentUser` mode, no admin, uninstall hooks) and MSI (WiX, per-machine oriented). The WebView2 download bootstrapper adds nothing to size.
- The Tauri updater requires its own signature key (separate from Authenticode), works with GitHub Releases (`latest.json`), blocks downgrades, and can update a per-user install silently without UAC. It checks only its own signature, so whoever holds that key can ship code to every user.
- The Tauri NSIS template: a per-user install goes to `%LOCALAPPDATA%\<product name>`. The uninstaller's pre-uninstall hook runs on every uninstall, including silent (`/S`) ones and the "uninstall before installing" step of a manual reinstall; only updater runs (`/UPDATE`) skip uninstalling. The reinstall step passes no flag that marks it. "Delete app data" (a checkbox, or `/DELETEAPPDATA` in silent mode) removes `%APPDATA%\<bundle identifier>` and `%LOCALAPPDATA%\<bundle identifier>`, never during an update. Tauri puts the WebView2 user data in `%LOCALAPPDATA%\<bundle identifier>`.
- The Microsoft Store is the only channel that guarantees no SmartScreen warning, but Tauri has no MSIX output and WinRice's behaviour (writing other apps' config, a URI scheme) likely conflicts with packaged-app rules.

## Options
1. **SignPath Foundation signing + NSIS per-user + GitHub Releases + winget + Tauri updater** (chosen).
2. Certum open-source certificate with the same pipeline: paid, own name shown; the fallback.
3. Unsigned: free and immediate, but SmartScreen for everyone and Smart App Control blocks it. Only while option 1 or 2 is pending.
4. Azure Artifact Signing: not available in Turkey. Ruled out unless that changes.
5. Commercial OV/EV: USD 219–600 a year, no SmartScreen benefit over others. Ruled out.
6. Microsoft Store: revisit after v1.

## Decision
1. **Installer: NSIS, per user** (`installMode: currentUser`), WebView2 `downloadBootstrapper`. No admin needed to install WinRice itself; only installing, changing or removing a tool needs UAC (ADR 0004). One multi-language installer (Turkish and English).
2. **Signing:** apply to SignPath Foundation as soon as there is a first public pre-release. Until approved, pre-releases are unsigned, marked as previews, and the README explains the SmartScreen warning and that Smart App Control blocks them. If SignPath declines or stalls past the first stable release, buy the Certum open-source certificate. The app executable is signed before NSIS packs it, and the installer after (§5); the updater signature is made last, over the final signed bytes.
3. **Updates:** the Tauri updater plugin, `latest.json` on GitHub Releases, HTTPS only, downgrades blocked. WinRice checks for an update when it opens (no background process, ADR 0006) and asks before installing; it never updates during an apply or while the journal is unfinished (ADR 0003). The check can be turned off in Settings, and the privacy statement names it and the pack fetches as the only network calls.
   - **The updater key never enters CI.** The updater signature is made on the developer's PC with `tauri signer sign`, from a password-protected key kept offline with a second offline backup. At this release pace that is one extra manual step, next to the SignPath approval the developer already does.
   - Once releases are Authenticode-signed, WinRice also checks before running a downloaded update that it carries a valid Authenticode signature from the expected publisher, so a stolen updater key alone is not enough.
   - **Key compromise:** generate a new key, ship its public key in a release signed with the old key, then revoke the old one by never using it again; announce it in the release notes. If the old key is lost instead, users must reinstall by hand; the offline backup exists to prevent that.
4. **Channels:** GitHub Releases is the source of truth. winget accepts an individual's installer with no company behind it: the developer's own app IntQual is already published there unsigned (user, 2026-12-04). winget (`RaijuMounun.WinRice`) is the second channel from the first public release: first manifest by hand, later automated (Komac or winget-releaser) from the release workflow. An unsigned, zero-reputation installer may need manual retries in winget's validation; that risk is accepted. The Microsoft Store is revisited after v1.
5. **Release pipeline.** GitHub Actions on `windows-latest`, triggered only by a version tag (no pull-request triggers), with minimal token permissions, every action pinned by commit SHA, `npm ci` and `cargo build --locked`. Jobs:
   1. Build and test (ADR 0009); build the app with `tauri build --no-bundle`.
   2. SignPath signs the app executable (approval 1).
   3. Bundle NSIS around the signed executable with `tauri bundle`.
   4. SignPath signs the installer (approval 2). If SignPath can sign the executable inside the NSIS installer in one request, one approval is used instead; verified before the first signed release.
   5. A draft GitHub Release with the signed installer and its SHA-256.
   6. On the developer's PC: download, check the Authenticode signature and the hash, make the updater signature, upload the `.sig` and `latest.json`, publish, then update winget.
6. **Uninstall.** One design for every path (the Windows uninstaller, silent uninstall, a manual reinstall, and "Remove WinRice completely" in Settings).
   - **State location.** WinRice's state folder is `%LOCALAPPDATA%\<bundle identifier>` (for example `io.github.raijumounun.winrice`, fixed before the first release because changing it moves the state). The same folder holds the WebView2 data and is what "Delete app data" removes. The program itself is in `%LOCALAPPDATA%\WinRice`.
   - **The pre-uninstall hook** does nothing when `$UpdateMode = 1`. Otherwise it runs `WinRice.exe --uninstall-cleanup` (windowless, ADR 0001) and passes on whether "Delete app data" is set. If WinRice is open, cleanup says "Close WinRice first" and fails.
   - **Interactive uninstall asks one question** (user, 2026-12-04: zero residue is the promise, so cleaning up is the recommended answer). The hook's cleanup shows a native dialog:
     - **"Go back to how it was before WinRice and delete everything" (recommended, default button):** cleanup restores "Before WinRice" for every slot (the theme transaction first, ADR 0003 §2), then removes the app ledger's items (ADR 0007 §5). If WinRice installed YASB, the same dialog has a checkbox "Also remove YASB" (UAC follows); YASB's autostart entry added by WinRice is removed either way, and YASB stays installed if another Windows user uses it (ADR 0004 §4). As its last step, after closing its database and log files, cleanup deletes the state folder.
     - **"Keep my theme and history for a reinstall":** the desktop stays as it is and the state folder is kept, so a reinstall finds all restore points. Cleanup only removes the `winrice://` registration, which would point at a deleted program; the next WinRice start registers it again.
     - Ticking NSIS's own "Delete app data" box selects the first answer without the question.
   - **Silent uninstall** (`/S`, for example `winget uninstall`): no question can be asked, so nothing on the desktop is changed and the state folder is kept, exactly like the second answer. Reinstalling WinRice and choosing the first answer, or "Remove WinRice completely", cleans up.
   - **Failure stops the uninstall.** If cleanup fails or ends in "needs repair", the hook returns an error and the uninstaller aborts, so the store is never deleted under a half-finished restore.
   - **"Keep the current look" is not offered in v1** (decided 2026-12-04). The installed look points into the state folder (assets, wallpapers, scripts), so keeping it would need a detach operation that copies those files out; that is a later feature.
   - **"Remove WinRice completely"** (spec 002 F10) runs the same cleanup inside the app, where it can show progress, then starts the uninstaller with `/DELETEAPPDATA` and exits. The hook's cleanup then finds nothing left to do.
   - WinRice registers the URI scheme itself as a tracked HKCU operation, not through an installer side effect. A Sandbox end-to-end test checks that nothing is left (ADR 0009, level 7).
7. **Release transparency:** each release lists SHA-256 hashes of its files; the code-signing policy page and privacy statement that SignPath requires live in the repo and match the privacy decision (decisions, 2026-12-03).

## Consequences
- Until signing is approved, early testers see warnings; this is accepted for previews only.
- With SignPath, Windows shows "SignPath Foundation" as the publisher, not WinRice; reputation still has to build up over the first releases.
- Each release needs up to two SignPath approvals and a manual updater-signing step on the developer's PC. That is acceptable at this release pace and keeps the one key that can push silent updates out of CI.
- A silent uninstall, or the "keep for a reinstall" answer, leaves the theme and the state folder in place on purpose; the dialog and the docs say so.
- The Tauri deep-link plugin's install-time registration is not used; registration and removal are WinRice's own tracked operations.

## Still to verify (before the first public release)
SignPath approval time and that "MIT OR Apache-2.0" meets their licence terms; whether SignPath can sign an executable inside an NSIS installer in one request; Certum renewal price and CI signing; whether an updater-downloaded installer triggers SmartScreen (no Mark of the Web expected); the exact NSIS `installMode` spelling in the Tauri config schema; how the hook passes the "Delete app data" state and reads WinRice's exit code; the uninstaller's wording for the kept theme; Store availability for individuals in Turkey.

## Revisit when
SignPath declines or changes terms, Azure Artifact Signing opens to Turkey, Tauri gains MSIX output, or users report SmartScreen problems after signing.
