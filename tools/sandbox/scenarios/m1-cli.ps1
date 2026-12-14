# M1 done condition (docs/milestones.md): a CLI apply and rollback of a file-and-registry
# plan leaves an empty diff. m1-cli.setup.ps1 has created the user's files and values first.
#   1. plan + apply a desired state that changes, deletes and creates files and registry values;
#   2. check the system matches it;
#   3. rollback pristine ("as before WinRice") + apply;
#   4. check the user's files and values are back byte for byte (the snapshot diff checks again);
#   5. delete WinRice's own state folder, as uninstalling WinRice does (ADR 0008 §6).
# Fails (throws) at the first unexpected result; the log goes to C:\results\m1-cli.log.
param(
    [string]$Base = "$env:USERPROFILE\WinRiceM1",
    [string]$Exe = "$PSScriptRoot\..\bin\winrice.exe",
    [string]$Log = 'C:\results\m1-cli.log',
    # Outside the profile, so the desired-state input is not part of the diff.
    [string]$Work = 'C:\m1-work'
)

$ErrorActionPreference = 'Stop'
$root = "$Base\root"
$state = "$env:LOCALAPPDATA\WinRiceM1-state"
$yasb = "$root\RoamingAppData\yasb"
$key = 'HKCU:\Software\WinRice-Test'

function Log([string]$text) { "$(Get-Date -Format o) $text" | Tee-Object -FilePath $Log -Append | Write-Host }

function Invoke-Cli([string[]]$cliArgs, [int[]]$okCodes = @(0)) {
    $all = @('--state-dir', $state, '--root', $root, '--json') + $cliArgs
    $text = & $Exe @all 2>&1 | Out-String
    $code = $LASTEXITCODE
    Log "winrice $($cliArgs -join ' ') -> exit $code"
    Log $text.Trim()
    if ($okCodes -notcontains $code) { throw "winrice $($cliArgs -join ' ') exited $code" }
    return ($text.Trim() -split "`r?`n" | Where-Object { $_ -like '{*' } | Select-Object -Last 1 | ConvertFrom-Json)
}

function Assert([bool]$ok, [string]$what) {
    if (-not $ok) { Log "FAIL: $what"; throw "FAIL: $what" }
    Log "ok: $what"
}

function Get-Hash([string]$path) { (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash }

New-Item -ItemType Directory -Force -Path (Split-Path $Log), $Work | Out-Null
$Exe = (Resolve-Path $Exe).Path
$before = @{
    config = Get-Hash "$yasb\config.yaml"
    oldcss = Get-Hash "$yasb\old.css"
    notes  = Get-Hash "$yasb\notes.txt"
}

# Desired state: new config, old.css gone, a new stylesheet, a new folder with a file in
# LocalAppData; one registry value changed, one removed, one added, plus a new subkey.
New-Item -ItemType Directory -Force -Path "$Work\files" | Out-Null
Set-Content -LiteralPath "$Work\files\config.yaml" -Value 'winrice: new config' -Encoding UTF8
Set-Content -LiteralPath "$Work\files\styles.css" -Value '.bar { color: red; }' -Encoding UTF8
Set-Content -LiteralPath "$Work\files\cache.txt" -Value 'new folder content' -Encoding UTF8
$desired = @{
    resources = @(
        @{ key = 'dir:{RoamingAppData}\yasb' }
        @{ key = 'file:{RoamingAppData}\yasb\config.yaml'; from = 'files/config.yaml' }
        @{ key = 'file:{RoamingAppData}\yasb\old.css'; absent = $true }
        @{ key = 'file:{RoamingAppData}\yasb\styles.css'; from = 'files/styles.css' }
        @{ key = 'dir:{LocalAppData}\WinRiceNew' }
        @{ key = 'file:{LocalAppData}\WinRiceNew\cache.txt'; from = 'files/cache.txt' }
        @{ key = 'regval:HKCU\Software\WinRice-Test|Change'; type = 'dword'; value = 2 }
        @{ key = 'regval:HKCU\Software\WinRice-Test|Remove'; absent = $true }
        @{ key = 'regval:HKCU\Software\WinRice-Test|Added'; type = 'sz'; value = 'by WinRice' }
        @{ key = 'regkey:HKCU\Software\WinRice-Test\Sub' }
        @{ key = 'regval:HKCU\Software\WinRice-Test\Sub|Inner'; type = 'qword'; value = 42 }
    )
}
# Without a BOM: Windows PowerShell's -Encoding UTF8 writes one, and JSON doesn't allow it.
[IO.File]::WriteAllText("$Work\desired.json", ($desired | ConvertTo-Json -Depth 5), [Text.UTF8Encoding]::new($false))

# 1. plan + apply
$plan = Invoke-Cli @('plan', "$Work\desired.json")
$null = Invoke-Cli @('apply', $plan.plan, '--hash', $plan.hash)

# 2. the system matches the desired state
Assert ((Get-Content -LiteralPath "$yasb\config.yaml" -Raw).Trim() -eq 'winrice: new config') 'config.yaml replaced'
Assert (-not (Test-Path -LiteralPath "$yasb\old.css")) 'old.css deleted'
Assert (Test-Path -LiteralPath "$yasb\styles.css") 'styles.css created'
Assert (Test-Path -LiteralPath "$root\LocalAppData\WinRiceNew\cache.txt") 'new folder and file created'
Assert ((Get-Hash "$yasb\notes.txt") -eq $before.notes) 'unmanaged notes.txt untouched'
$v = Get-ItemProperty -Path $key
Assert ($v.Change -eq 2) 'Change = 2'
Assert ($null -eq $v.PSObject.Properties['Remove']) 'Remove deleted'
Assert ($v.Added -eq 'by WinRice') 'Added created'
Assert ($v.Keep -eq 'untouched') 'unmanaged Keep untouched'
Assert ((Get-ItemProperty -Path "$key\Sub").Inner -eq 42) 'Sub\Inner created'
$null = Invoke-Cli @('status')
$null = Invoke-Cli @('history')

# 3. back to "as before WinRice"
$back = Invoke-Cli @('rollback', 'pristine')
$null = Invoke-Cli @('apply', $back.plan, '--hash', $back.hash)

# 4. the user's state is back
Assert ((Get-Hash "$yasb\config.yaml") -eq $before.config) 'config.yaml restored byte for byte'
Assert ((Get-Hash "$yasb\old.css") -eq $before.oldcss) 'old.css restored byte for byte'
Assert (-not (Test-Path -LiteralPath "$yasb\styles.css")) 'styles.css removed'
Assert (-not (Test-Path -LiteralPath "$root\LocalAppData\WinRiceNew")) 'new folder removed'
$v = Get-ItemProperty -Path $key
Assert ($v.Change -eq 1) 'Change back to 1'
Assert ($v.Remove -eq 'removed by the apply') 'Remove restored'
Assert ($null -eq $v.PSObject.Properties['Added']) 'Added removed'
Assert (-not (Test-Path -Path "$key\Sub")) 'Sub removed'
$null = Invoke-Cli @('doctor')

# 5. WinRice's own state goes with WinRice (uninstall)
Remove-Item -LiteralPath $state -Recurse -Force
Log 'scenario finished'
