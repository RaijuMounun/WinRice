# ADR 0004: Installing tools

Status: Accepted (2026-12-03)

## Context
WinRice installs YASB when a pack needs it, switches its version automatically (decisions, 2026-12-02), and removes it only if WinRice installed it. YASB 2.0.9 is in winget as `AmN.yasb`. Its MSI is **per-machine** (installs to `C:\Program Files\YASB`, writes HKLM, adds to the system PATH), so installing, upgrading or downgrading it always needs administrator approval (UAC), and the installed YASB is shared by every Windows user on the PC.

## Options
- **winget** (Windows' package manager, preinstalled on Windows 11): versioned installs, silent mode, known ids.
- **Direct MSI download** from the tool's GitHub releases: works without winget, but WinRice must verify the file itself.
- **Bundling tools inside WinRice:** large, and WinRice would have to track every tool release. Rejected.

## Decision
1. **WinRice's tool catalogue** (shipped with WinRice, updated with WinRice releases) lists, per tool: winget id, supported versions, the SHA-256 of each supported MSI, scope, whether elevation is needed, known side effects, and how to detect it.
2. **Install path:** `winget install --id AmN.yasb --version <v> --exact --silent --accept-package-agreements --accept-source-agreements --disable-interactivity`. Fallback when winget is missing or fails: the release MSI, verified against the hash **pinned in the catalogue** (a hash published next to the file proves nothing), run with `msiexec`. The elevated command line is built only in Rust from catalogue data, never from pack or UI input.
3. **Downgrades** through `winget --version` are not verified yet. Before the version-switching feature ships, test upgrade and downgrade on Windows Sandbox for every catalogue version; if winget can't downgrade cleanly, downgrade = uninstall + install of the exact version, inside the same transaction.
4. **WinRice itself runs without admin rights.** Only the install step is elevated, run first in the transaction (ADR 0003). Version switches are automatic, with one UAC prompt; the install plan says so up front. MSI exit codes 1618 (another install running) and 3010 (reboot required) are handled: the first retries later, the second finishes the transaction and tells the user a restart is needed.
5. **Ownership and detection.** Before the first install, WinRice records whether YASB was present: installed programs (HKLM/HKCU uninstall keys), `winget list`, Scoop's apps folder, and `yasb.exe` on PATH. Only a WinRice-installed YASB is removed or switched without asking. Because the per-machine YASB is shared, removal also checks for other Windows user profiles that have a YASB config and asks before uninstalling.
6. **Side effects are tracked operations** (ADR 0003). Autostart uses **HKCU `Run`** only. The "YASB Reborn" scheduled task needs admin, so WinRice never creates it; if one exists, WinRice leaves it and reports it. YASB's first-run wizard is avoided by writing the config before the first start. The config folder is found through `YASB_CONFIG_HOME` if set, otherwise the default. YASB's runtime data (`%LOCALAPPDATA%\YASB`, logs) belongs to YASB; WinRice removes it only when it uninstalls a YASB it installed, together with the config folder if WinRice created it.

## Consequences
- The "automatic version switching" decision gains a visible UAC prompt (recorded in decisions.md).
- Uninstall cleanliness of the YASB MSI is not verified: test on Windows Sandbox and record what remains before relying on it.
- Other tools later follow the same catalogue pattern.

## Revisit when
YASB ships a per-user installer, winget changes its downgrade behaviour, or YASB 3.x support starts.
