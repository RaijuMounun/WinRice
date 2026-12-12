<#
.SYNOPSIS
Turns the first-desktop checkpoint (`clean`) into a quieter one for residue tests (`ready`).

.DESCRIPTION
Runs on the host, by a member of Hyper-V Administrators. The first no-op run in the VM
(2026-12-10) showed Windows still busy after first logon: Store app updates (Paint, App
Installer), new app packages (Xbox TCUI) and their caches. Those are not WinRice's doing,
but they make a diff noisy. This script:
  1. restores `clean` and starts the VM;
  2. turns off automatic Store app updates and automatic Windows Update (machine policies;
     WinRice never touches HKLM, and the profile and HKCU, which the tests diff, stay as they are);
  3. leaves the VM idle for -IdleMinutes, so first-logon work finishes;
  4. replaces the checkpoint `ready` with the result.
#>
[CmdletBinding()]
param(
    [string] $Name = 'WinRice-Test',
    [int] $IdleMinutes = 15
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$pw = ConvertTo-SecureString (Get-Content (Join-Path $PSScriptRoot 'out\tester-password.txt') -Raw).Trim() -AsPlainText -Force
$cred = [pscredential]::new('tester', $pw)

Restore-VMSnapshot -VMName $Name -Name 'clean' -Confirm:$false
if ((Get-VM -Name $Name).State -ne 'Running') { Start-VM -Name $Name }
$deadline = (Get-Date).AddMinutes(5)
while ($true) {
    try { Invoke-Command -VMName $Name -Credential $cred -ScriptBlock { 1 } -ErrorAction Stop | Out-Null; break }
    catch { if ((Get-Date) -gt $deadline) { throw "PowerShell Direct didn't answer: $_" }; Start-Sleep 5 }
}

Invoke-Command -VMName $Name -Credential $cred -ScriptBlock {
    $store = 'HKLM:\SOFTWARE\Policies\Microsoft\WindowsStore'
    New-Item -Path $store -Force | Out-Null
    Set-ItemProperty -Path $store -Name AutoDownload -Value 2 -Type DWord   # 2 = never
    $au = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU'
    New-Item -Path $au -Force | Out-Null
    Set-ItemProperty -Path $au -Name NoAutoUpdate -Value 1 -Type DWord
}

Write-Host "Idle for $IdleMinutes minutes so first-logon work finishes..."
Start-Sleep -Seconds ($IdleMinutes * 60)

Get-VMSnapshot -VMName $Name -Name 'ready' -ErrorAction SilentlyContinue | Remove-VMSnapshot
Checkpoint-VM -Name $Name -SnapshotName 'ready'
# Seen on 2026-12-10: a Restore-VMSnapshot right after this didn't find 'ready' yet.
$deadline = (Get-Date).AddMinutes(2)
while (-not (Get-VMSnapshot -VMName $Name -Name 'ready' -ErrorAction SilentlyContinue)) {
    if ((Get-Date) -gt $deadline) { throw "Checkpoint 'ready' didn't appear." }
    Start-Sleep 2
}
Stop-VM -Name $Name -TurnOff -Force   # the VM only runs while we use it
Write-Host "Checkpoint 'ready' taken; VM turned off."
