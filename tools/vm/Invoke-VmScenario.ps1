<#
.SYNOPSIS
Runs a harness scenario (tools\sandbox\scenarios) in the WinRice test VM and brings the results back.

.DESCRIPTION
Runs on the host, by a member of Hyper-V Administrators; no elevation needed. It:
  1. restores the VM to its checkpoint (default `ready`, made by Prepare-TestVm.ps1) and starts it;
  2. waits until PowerShell Direct answers as `tester` (password from tools\vm\out\tester-password.txt);
  3. copies tools\sandbox (without results) to C:\harness in the VM;
  4. runs Run-Scenario.ps1 there: settle, snapshot, scenario, snapshot, diff;
  5. copies C:\results back to tools\sandbox\results\<scenario>-<time>\ (also after a failure) and prints the residue.
Exits 1 unless the scenario passed and the diff found no residue.
The VM is turned off at the end (it only runs while a scenario runs); the next run restores the checkpoint.
#>
[CmdletBinding()]
param(
    [string] $Scenario = 'noop',
    [string] $Name = 'WinRice-Test',
    [string] $Checkpoint = 'ready',
    [int] $SettleSeconds = 120
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$harness = Join-Path (Split-Path $PSScriptRoot) 'sandbox'
if (-not (Test-Path (Join-Path $harness "scenarios\$Scenario.ps1"))) { throw "No scenario '$Scenario' in $harness\scenarios." }
$pwFile = Join-Path $PSScriptRoot 'out\tester-password.txt'
$pw = ConvertTo-SecureString (Get-Content $pwFile -Raw).Trim() -AsPlainText -Force
$cred = [pscredential]::new('tester', $pw)

Write-Host "Restoring '$Checkpoint'..."
Restore-VMSnapshot -VMName $Name -Name $Checkpoint -Confirm:$false
if ((Get-VM -Name $Name).State -ne 'Running') { Start-VM -Name $Name }

$session = $null
$deadline = (Get-Date).AddMinutes(5)
while (-not $session) {
    try { $session = New-PSSession -VMName $Name -Credential $cred -ErrorAction Stop }
    catch {
        if ((Get-Date) -gt $deadline) { throw "PowerShell Direct didn't answer within 5 minutes: $_" }
        Start-Sleep -Seconds 5
    }
}
$dest = Join-Path $harness ("results\{0}-{1:yyyyMMdd-HHmmss}" -f $Scenario, (Get-Date))
try {
    Invoke-Command -Session $session -ScriptBlock {
        Remove-Item C:\harness, C:\results -Recurse -Force -ErrorAction SilentlyContinue
        New-Item -ItemType Directory C:\harness | Out-Null
    }
    Get-ChildItem $harness -Exclude results | Copy-Item -Destination C:\harness -ToSession $session -Recurse

    Write-Host "Running '$Scenario' (settle $SettleSeconds s, then snapshots)..."
    Invoke-Command -Session $session -ScriptBlock {
        param($Scenario, $SettleSeconds)
        Set-ExecutionPolicy -Scope Process -ExecutionPolicy Bypass -Force
        & C:\harness\Run-Scenario.ps1 -Scenario $Scenario -SettleSeconds $SettleSeconds
    } -ArgumentList $Scenario, $SettleSeconds
}
finally {
    # Bring back whatever the run left, even when it failed, before the VM goes
    # off and the next run's restore deletes it (review 2026-12-18 #5).
    New-Item -ItemType Directory -Force $dest | Out-Null
    try { Copy-Item -Path 'C:\results\*' -Destination $dest -FromSession $session -Recurse -ErrorAction Stop }
    catch { Write-Warning "Couldn't copy the results back: $_" }
    Remove-PSSession $session
    # The VM only runs while we use it (user, 2026-12-12). Turning it off loses nothing:
    # every run starts by restoring the checkpoint.
    Stop-VM -Name $Name -TurnOff -Force
}

Write-Host "Results: $dest"
$doneFile = Join-Path $dest 'done.txt'
$done = if (Test-Path $doneFile) { (Get-Content $doneFile -Raw).Trim() } else { '(no done.txt)' }
$done
$residue = Join-Path $dest 'residue.txt'
if (Test-Path $residue) { Get-Content $residue }
# A clean run is "exit=0 scenario=ok"; anything else fails the command, so a
# script reading only the exit code can't take a dirty run for a clean one.
if ($done -ne 'exit=0 scenario=ok') { exit 1 }
