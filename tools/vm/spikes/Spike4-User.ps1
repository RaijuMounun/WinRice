<#
.SYNOPSIS
M0 spike 4 (throwaway), the unelevated half. Run by the standard user `stduser` in the test VM:
    powershell -ExecutionPolicy Bypass -File C:\spike4\Spike4-User.ps1

It plays WinRice's role (ADR 0004 §4): it writes a request, asks for elevation with ShellExecuteEx
"runas" (Start-Process -Verb RunAs), waits on the process and reads its exit code. The elevated
half is Spike4-Elevated.ps1. Three UAC prompts:
  A. enter `tester` and its password: the elevated step inspects what it can see and installs YASB 2.0.9;
  B. click "No": records what a declined prompt returns;
  C. enter `tester` again, while YASB runs in this session: the elevated step uninstalls YASB.
Everything is logged to C:\spike4\out.
#>
$ErrorActionPreference = 'Stop'
$out = 'C:\spike4\out'
function Log([string]$text) { "$(Get-Date -Format o) $text" | Tee-Object -FilePath "$out\user.txt" -Append | Write-Host }

function Request-Elevation([string]$step) {
    @{ step = $step; requestedBy = "$env:USERDOMAIN\$env:USERNAME"; profile = $env:USERPROFILE } |
        ConvertTo-Json | Set-Content "$out\request-$step.json" -Encoding utf8
    try {
        $p = Start-Process powershell.exe -Verb RunAs -Wait -PassThru -ArgumentList @(
            '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'C:\spike4\Spike4-Elevated.ps1', '-Step', $step)
        Log "step ${step}: elevated process exit code $($p.ExitCode)"
    } catch {
        $e = $_.Exception
        while ($e.InnerException) { $e = $e.InnerException }
        $code = if ($e -is [System.ComponentModel.Win32Exception]) { $e.NativeErrorCode } else { 'n/a' }
        Log "step ${step}: $($e.GetType().FullName) native=$code message=$($e.Message)"
    }
}

function Get-YasbProcesses {
    Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'yasb.exe' } |
        ForEach-Object { "pid=$($_.ProcessId) session=$($_.SessionId) $($_.ExecutablePath)" }
}

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
# The spike is about a standard user who has to ask an administrator; an elevated
# shell or an administrator account skips every prompt and tests nothing.
if ($admin -or $env:USERNAME -ne 'stduser') {
    Write-Host "Run this as stduser in a normal (not administrator) PowerShell. Now: $env:USERNAME, admin=$admin" -ForegroundColor Red
    exit 1
}
Log "user=$(whoami) admin=$admin session=$((Get-Process -Id $PID).SessionId) profile=$env:USERPROFILE"

# For step A: a YASB config in this profile and a process named yasb.exe in this session, so
# the elevated step can show whether it sees another user's config and processes (ADR 0004 §4).
$config = Join-Path $env:USERPROFILE '.config\yasb'
New-Item -ItemType Directory -Force $config | Out-Null
Set-Content (Join-Path $config 'config.yaml') '# spike 4 marker' -Encoding utf8
[Environment]::SetEnvironmentVariable('YASB_CONFIG_HOME', $config, 'User')
$fake = Join-Path $env:TEMP 'yasb.exe'
Copy-Item "$env:SystemRoot\System32\PING.EXE" $fake -Force
$fakeProc = Start-Process $fake -ArgumentList '-n', '3600', '127.0.0.1' -WindowStyle Hidden -PassThru
Log "marker config at $config; fake yasb.exe pid=$($fakeProc.Id)"

Write-Host ''
Write-Host 'STEP A: Windows will ask for an administrator. Enter tester and its password, then click Yes (Evet).' -ForegroundColor Yellow
$null = Read-Host 'Press Enter to start step A'
Request-Elevation 'A'

Write-Host ''
Write-Host 'STEP B: Windows will ask again. Type nothing; click No (Hayir) this time.' -ForegroundColor Yellow
$null = Read-Host 'Press Enter to start step B'
Request-Elevation 'B'

# Step C: the real YASB, started by this user, running while an administrator uninstalls it.
Stop-Process -Id $fakeProc.Id -Force -ErrorAction SilentlyContinue
Remove-Item $config -Recurse -Force
[Environment]::SetEnvironmentVariable('YASB_CONFIG_HOME', $null, 'User')
$yasb = 'C:\Program Files\YASB\yasb.exe'
if (Test-Path $yasb) {
    Start-Process $yasb
    Start-Sleep -Seconds 30
    Log "yasb running: $((Get-YasbProcesses) -join '; ')"
    Log "first-run files in .config\yasb: $((Get-ChildItem $config -Recurse -Force -ErrorAction SilentlyContinue).FullName -join '; ')"
    Log "first-run files in LOCALAPPDATA\YASB: $((Get-ChildItem "$env:LOCALAPPDATA\YASB" -Recurse -Force -ErrorAction SilentlyContinue).FullName -join '; ')"
    Write-Host ''
    Write-Host 'STEP C: leave YASB open. Windows will ask again: enter tester and its password, then click Yes (Evet).' -ForegroundColor Yellow
    $null = Read-Host 'Press Enter to start step C'
    Request-Elevation 'C'
    Start-Sleep -Seconds 5
    Log "yasb after uninstall: $((Get-YasbProcesses) -join '; ')"
} else {
    Log 'YASB is not installed (step A did not install it); step C skipped'
}
Log 'done'
Write-Host 'Done. You can close this window.' -ForegroundColor Green
