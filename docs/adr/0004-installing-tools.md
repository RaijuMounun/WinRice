# ADR 0004: Installing tools

Status: Proposed (2026-12-03)

## Context
WinRice installs YASB when a pack needs it, switches its version automatically (decisions, 2026-12-02), and removes it only if WinRice installed it. YASB 2.0.9 is in winget as `AmN.yasb`. Its MSI is **per-machine** (installs to `C:\Program Files\YASB`, writes HKLM, adds to the system PATH), so installing, upgrading or downgrading it always needs administrator approval (UAC).

## Decision
1. **winget first**, with an exact version (`winget install --id AmN.yasb --version X --exact --silent`). Fallback when winget is missing: the official GitHub release MSI, verified by SHA-256 from the release, run with `msiexec`.
2. **WinRice itself runs without admin rights.** Only the install step is elevated; the user sees one UAC prompt per tool change. Version switches are therefore "automatic, with one UAC prompt", not silent; the install plan screen says so up front.
3. **Ownership.** Before the first install, WinRice records whether YASB was already present (installed programs registry, `winget list`). Only a WinRice-installed YASB is ever removed or switched without asking (ownership exception).
4. **Tool side effects are tracked operations** (ADR 0003): autostart `HKCU\...\Run\YASB`, the "YASB Reborn" scheduled task, fonts from its wizard. YASB's own runtime data (`%LOCALAPPDATA%\YASB`, logs) belongs to YASB; WinRice removes it only when it uninstalls a YASB it installed.

## Consequences
- The "automatic version switching" decision gains a visible UAC prompt; decisions.md is updated to say so.
- Uninstall cleanliness of the YASB MSI is not verified: test it on a clean VM (or Windows Sandbox) and record what remains, before relying on it.
- Other tools later follow the same pattern: winget id, scope, elevation need, side-effect list.
