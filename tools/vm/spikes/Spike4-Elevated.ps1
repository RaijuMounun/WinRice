<#
.SYNOPSIS
M0 spike 4 (throwaway), the elevated half. Started by Spike4-User.ps1 through UAC.
Records who it runs as and what it can see, then does the MSI step. Output: C:\spike4\out\elevated-<step>.txt.
#>
param([Parameter(Mandatory)][ValidateSet('A', 'B', 'C')][string]$Step)
$ErrorActionPreference = 'Continue'
$out = 'C:\spike4\out'
$file = "$out\elevated-$Step.txt"
function Log([string]$text) { "$(Get-Date -Format o) $text" | Add-Content -Path $file -Encoding utf8 }

$id = [Security.Principal.WindowsIdentity]::GetCurrent()
$admin = ([Security.Principal.WindowsPrincipal]$id).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
Log "identity=$($id.Name) sid=$($id.User) admin=$admin session=$((Get-Process -Id $PID).SessionId)"
Log "USERPROFILE=$env:USERPROFILE APPDATA=$env:APPDATA TEMP=$env:TEMP"
Log "HKCU Volatile USERNAME=$((Get-ItemProperty 'HKCU:\Volatile Environment' -ErrorAction SilentlyContinue).USERNAME)"
Log "integrity: $((whoami /groups | Select-String 'Mandatory Label|Zorunlu Etiket') -join ' ')"

$request = Get-Content "$out\request-$Step.json" -Raw -ErrorAction SilentlyContinue
Log "request file: $request"

function Get-YasbProcesses {
    Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'yasb.exe' } | ForEach-Object {
        $owner = Invoke-CimMethod -InputObject $_ -MethodName GetOwner
        "pid=$($_.ProcessId) session=$($_.SessionId) owner=$($owner.Domain)\$($owner.User) $($_.ExecutablePath)"
    }
}

if ($Step -eq 'A') {
    # What ADR 0004 §4 needs: every profile, its YASB config, YASB_CONFIG_HOME in each loaded hive.
    foreach ($p in Get-ChildItem 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList') {
        $sid = $p.PSChildName
        $path = $p.GetValue('ProfileImagePath')
        $cfg = Join-Path $path '.config\yasb\config.yaml'
        $read = try { (Get-Content $cfg -Raw -ErrorAction Stop).Trim() } catch { "not readable: $($_.Exception.GetType().Name)" }
        $hive = Test-Path "Registry::HKEY_USERS\$sid"
        $env = if ($hive) { (Get-ItemProperty "Registry::HKEY_USERS\$sid\Environment" -ErrorAction SilentlyContinue).YASB_CONFIG_HOME } else { '' }
        Log "profile sid=$sid path=$path hiveLoaded=$hive YASB_CONFIG_HOME=$env config=$read"
    }
    Log "yasb.exe processes (any session): $((Get-YasbProcesses) -join '; ')"

    # The MSI step, as WinRice would run it: per-machine install, exit code from the process.
    $msi = 'C:\spike4\yasb-2.0.9-x64.msi'
    Log "msi folder ACL: $((Get-Acl C:\spike4).Access | ForEach-Object { "$($_.IdentityReference):$($_.FileSystemRights)" } | Out-String -Width 400)"
    $p = Start-Process msiexec.exe -Wait -PassThru -ArgumentList @('/i', "`"$msi`"", '/qn', '/norestart', '/l*v', "`"$out\msiexec-install.log`"")
    Log "msiexec install exit=$($p.ExitCode)"
    $u = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*' |
        Where-Object { $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -eq 'YASB Reborn' }
    Log "installed: $($u.PSChildName) $($u.DisplayVersion)"
    exit $p.ExitCode
}

if ($Step -eq 'C') {
    Log "yasb.exe processes before uninstall: $((Get-YasbProcesses) -join '; ')"
    $u = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*' |
        Where-Object { $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -eq 'YASB Reborn' }
    $p = Start-Process msiexec.exe -Wait -PassThru -ArgumentList @('/x', $u.PSChildName, '/qn', '/norestart', '/l*v', "`"$out\msiexec-uninstall.log`"")
    Log "msiexec uninstall exit=$($p.ExitCode)"
    Log "yasb.exe processes after uninstall: $((Get-YasbProcesses) -join '; ')"
    Log "left in Program Files\YASB: $((Get-ChildItem 'C:\Program Files\YASB' -Recurse -Force -ErrorAction SilentlyContinue).FullName -join '; ')"
    Log "PendingFileRenameOperations: $((Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager' -ErrorAction SilentlyContinue).PendingFileRenameOperations -join '; ')"
    exit $p.ExitCode
}

Log 'step B: should never run (the prompt is declined)'
exit 0
