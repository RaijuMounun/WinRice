# Windows Sandbox harness (ADR 0009, level 7)

Proves the zero-residue claim on a clean Windows: snapshot the user profile and HKCU, run a scenario, snapshot again, diff. Any difference that is not on an allowlist fails.

- `Run-Scenario.ps1 -Scenario <name>` runs inside the Sandbox; scenarios live in `scenarios/`.
- `Start-Sandbox.ps1 [-Scenario noop]` (on the host) writes a `.wsb` that maps this folder read-only at `C:\harness` and `results\` (git-ignored) writable at `C:esults`, opens the Sandbox and runs the scenario at logon. The result is in `results\done.txt` and `resultsesidue.txt`.
- On Windows 11 24H2 and later, the `wsb` command line can start the Sandbox and run commands in it, so scenarios can be driven without clicking.
- `Run-Scenario.ps1` waits `-SettleSeconds` (default 120) before the first snapshot: logon keeps changing the profile (taskbar size, Start, search, account tokens) for a while, and waiting is safer than allowlisting that noise. A no-op run takes about 3 minutes.
- `Snapshot.ps1` records folders, files (size and SHA-256), links and junctions (with their target, never followed), folders it could not list, and every HKCU key and value. Files held open by other programs are still hashed (opened with full sharing); files no one can open, such as the registry hive, are recorded by their last write time, so a change still shows. Rows are sorted ordinally and `Compare-Snapshot.ps1` diffs them case-sensitively, so a rename that only changes letter case is a difference too.
- `allowlist-windows.txt` holds Windows' own noise, filled from real no-op runs. Scenario allowlists add the residue contract rows of spec 001 §8.

Windows Sandbox needs Windows 11 Pro and virtualization enabled in the UEFI firmware (AMD-V/SVM or Intel VT-x; `systeminfo` shows "Virtualization Enabled In Firmware"). Turn it on once from an elevated PowerShell, then restart:

    Enable-WindowsOptionalFeature -Online -FeatureName Containers-DisposableClientVM -All
