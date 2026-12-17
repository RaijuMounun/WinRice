# Residue harness (ADR 0009, level 7)

Proves the zero-residue claim on a clean Windows: snapshot the user profile and HKCU, run a scenario, snapshot again, diff. Any difference that is not on an allowlist fails.

Since 2026-12-10 it runs in the Hyper-V test VM (`tools/vm/`), because Windows Sandbox is broken on the developer PC (`docs/decisions.md`, "Hyper-V test VM replaces Windows Sandbox"). The folder keeps its name.

## Running a scenario in the test VM

    tools\vm\Invoke-VmScenario.ps1 -Scenario noop

- It runs on the host as a member of Hyper-V Administrators; no elevation is needed.
- It restores the `ready` checkpoint, copies this folder (without `results\`) to `C:\harness` in the VM, and runs `Run-Scenario.ps1` there over PowerShell Direct as `tester`.
- It copies the results back to `results\<scenario>-<time>\` (git-ignored): `before.tsv`, `after.tsv`, `residue.txt` (empty means clean), `done.txt` (`exit=0 scenario=ok` for a clean run) and, if the scenario threw, `scenario-error.txt`. The VM runner brings the results back after a failure too and exits 1 unless the run was clean.
- A no-op run takes about 5 minutes.
- `tools\vm\New-TestVm.ps1` creates the VM. `tools\vm\Prepare-TestVm.ps1` makes the `ready` checkpoint from `clean`: it turns off automatic Store and Windows updates and leaves the VM idle until first-logon work is done.

## The pieces

- `Run-Scenario.ps1 -Scenario <name>` runs inside the VM; scenarios live in `scenarios/`. Results go to `C:\results`. An optional `scenarios\<name>.setup.ps1` runs first, before the settle and the first snapshot: it creates what exists before WinRice (the user's files), so that is part of the baseline.
- Scenarios that run the CLI expect `bin\winrice.exe` (git-ignored): `cargo build --release -p winrice-cli`, then copy `target\release\winrice.exe` there. `m1-cli` is M1's done condition (plan, apply, checks, rollback to "as before WinRice", checks, state folder removed).
- The `ready` checkpoint's clock is behind, so after a restore Windows catches up on timed jobs (updaters, token caches) during the run. That noise is allowlisted path by path; if a new kind shows up, confirm it is Windows' own before adding it, or refresh the checkpoint with `Prepare-TestVm.ps1`.
- `Run-Scenario.ps1` waits `-SettleSeconds` (default 120) before the first snapshot. Logon and the restore of a checkpoint keep changing the profile for a while, and waiting is safer than allowlisting that noise.
- `Snapshot.ps1` records:
  - folders, and folders it could not list;
  - files, with their size and SHA-256;
  - links and junctions, with their target (never followed);
  - every HKCU key and value.

  Files held open by other programs are still hashed (opened with full sharing), and their size is read from the open file, because NTFS updates the folder listing late. Files no one can open, such as the registry hive, are recorded by their last write time, so a change still shows.

  Rows are sorted ordinally and `Compare-Snapshot.ps1` diffs them case-sensitively, so a rename that only changes letter case is a difference too.
- `allowlist-windows.txt` holds Windows' own noise, filled from real no-op runs. Scenario allowlists add the residue contract rows of spec 001 §8.

## Windows Sandbox (no longer used)

`Start-Sandbox.ps1 [-Scenario noop]` writes a `.wsb` that maps this folder read-only at `C:\harness` and `results\` writable at `C:\results`, then opens the Sandbox and runs the scenario at logon. It needs Windows 11 Pro, virtualization enabled in the UEFI firmware, and the Windows Sandbox feature (`Containers-DisposableClientVM`).
