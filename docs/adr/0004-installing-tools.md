# ADR 0004: Installing tools

Status: Accepted (2026-12-03)
Revised 2026-12-04 after the pre-production review (findings I3, I4, I5, I14, M3, M4, M5; cut-list items 3 and 4 as decided in decisions.md 2026-12-04).

## Context
WinRice installs YASB when a pack needs it, switches its version automatically (decisions, 2026-12-02), and removes it only if WinRice installed it. YASB 2.0.9 is in winget as `AmN.yasb` and is published as `yasb-2.0.9-x64.msi` on GitHub Releases. Its MSI is **per-machine** (installs to `C:\Program Files\YASB`, writes HKLM, adds to the system PATH), so installing, upgrading or downgrading it always needs administrator approval (UAC), and the installed YASB is shared by every Windows user on the PC.

## Options
- **winget** (Windows' package manager, preinstalled on Windows 11): versioned installs and known ids, but it is a per-user App Installer that may not be registered for the admin account a standard user types in at the UAC prompt, it is unavailable until a user's first sign-in, it reports MSI results as its own error codes, the msstore source can prompt, and it does not check WinRice's pinned hash. Not used in v1 (decided 2026-12-04).
- **Direct MSI download** from the tool's official GitHub release, verified against a hash pinned in WinRice, run with `msiexec` (chosen): one code path, direct MSI exit codes.
- **Bundling tools inside WinRice:** large, and WinRice would have to track every tool release. Rejected.

## Decision
1. **WinRice's tool catalogue** (shipped with WinRice, updated with WinRice releases) lists, per tool: the **one pinned version** this WinRice release supports (YASB 2.0.9 now), its official MSI URL and SHA-256, ProductCode and UpgradeCode, scope, whether elevation is needed, known side effects, and how to detect it. It also pins the allowlisted fonts (spec 001 §4).
2. **Install path.** WinRice downloads the MSI from the catalogue URL and checks its SHA-256 against the catalogue (a hash published next to the file proves nothing). The elevated step (§4) checks the hash again after copying the file to a folder that only administrators can write, then runs `msiexec /i <file> /qn /norestart /l*v <log>`. The elevated command line is built only in Rust from catalogue data, never from pack or UI input. After install, WinRice checks that the catalogue's ProductCode is registered with the pinned version.
3. **One version per release; automatic switching.** A pack component's version range must include the pinned version (spec 001 §4). If the installed YASB differs from the pinned version:
   - **Installed by WinRice:** WinRice switches it to the pinned version inside the tool transaction, without asking; the plan says so and Windows asks for permission once. An upgrade is a normal MSI install of the newer version. A downgrade (only after `yasbc update` or a newer WinRice) is uninstall plus install of the pinned version; it is tested on Windows Sandbox before the release that first needs it.
   - **Installed before WinRice (MSI):** the plan asks once (ownership rule) and switches only if the user agrees; otherwise the theme is not applied.
   - **Installed through Scoop or run from Python:** WinRice never installs a second copy. At the pinned version it is used as is; otherwise the plan says "Update YASB with Scoop to 2.0.9" and stops.
   - **YASB 3.x installed:** refused with a clear message; v1 never downgrades a major version.
4. **The elevated step.** WinRice itself runs without admin rights. The tool transaction (ADR 0003 §2) is the only elevated work, and it runs first. WinRice writes a request file, then starts its own executable with `ShellExecuteExW` and the `runas` verb (`--elevated-tool-step`, ADR 0001). That process shows no UI, does only the request, writes a result file and exits. WinRice waits on the process handle. A declined UAC prompt makes `ShellExecuteExW` fail with `ERROR_CANCELLED`, which means "nothing was changed". Before any MSI operation the elevated process:
   - checks that no `yasb.exe` runs in **any** session, and stops with a message if one does (another signed-in user would block the MSI);
   - for an uninstall or a downgrade, checks the other Windows profiles: it reads the profile list under `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList` and looks for a YASB config in each profile's default folder and in `YASB_CONFIG_HOME` from each loaded user hive. **If another profile uses YASB, WinRice never uninstalls or downgrades it**; the result says so, and "Before WinRice" then keeps YASB installed.
   - MSI exit codes are read directly. **1618** (another install running): retry for up to 2 minutes with visible text, then abort with nothing changed. **3010 / 1641** (restart needed): the tool transaction commits, YASB is not started, the slot shows "finishes after restart", and WinRice checks the version on its next start.
   - Standard users: when a standard user types an administrator's credentials, the elevated process runs as that administrator. Nothing in the elevated step depends on that account's profile, so this works the same way; it is tested with a second, non-admin account (ADR 0009 level 7).
5. **Ownership and detection.** Before the first install, WinRice records whether YASB was present, using `MsiEnumRelatedProducts` with the catalogue UpgradeCode, the HKLM/HKCU uninstall keys, Scoop's apps folder and `yasb.exe` on PATH (not `winget list`, which is slow and can prompt). The record says "installed before WinRice" or "installed by WinRice"; WinRice can't know who installed a YASB it didn't install. Only a WinRice-installed YASB is removed or switched without asking.
6. **Side effects are tracked operations** (ADR 0003). Autostart uses **HKCU `Run`** only. The "YASB Reborn" scheduled task needs admin, so WinRice never creates it; if one exists, WinRice leaves it and reports it. YASB's first-run wizard is avoided by writing the config before the first start (ADR 0003 §7). The config folder is found through `YASB_CONFIG_HOME` read from `HKCU\Environment`, then from the machine environment key, expanded, otherwise the default `%USERPROFILE%\.config\yasb`; WinRice's own process environment is not used, because it can differ from what YASB sees at sign-in. Which YASB files WinRice removes, and when, is the residue contract in spec 001 §8.

## Consequences
- The "automatic version switching" decision gains a visible UAC prompt (recorded in decisions.md).
- WinRice ships a new release for every YASB version it supports; a user's YASB that updated itself is switched back on the next apply.
- Uninstall cleanliness of the YASB MSI is not verified: test on Windows Sandbox and record what remains before relying on it.
- Holding the downloaded MSI where only administrators can write closes the gap between the hash check and `msiexec`.
- Other tools later follow the same catalogue pattern.

## Revisit when
YASB ships a per-user installer, a second YASB version must be supported at once, or YASB 3.x support starts.
