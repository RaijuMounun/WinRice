<#
.SYNOPSIS
M0 spike 3 (throwaway): YASB MSI install, upgrade, downgrade and uninstall leftovers.

.DESCRIPTION
Runs inside the test VM, elevated, from C:\harness (Invoke-VmScenario.ps1 copies it there with
the harness). Downloads the two official MSIs, checks their SHA-256 against the digests GitHub
publishes, then walks: install 2.0.8 -> upgrade to 2.0.9 -> try 2.0.8 over 2.0.9 (downgrade) ->
uninstall. After each step it snapshots the profile, HKCU, Program Files and the all-users Start
menu (Snapshot.ps1), plus machine state the harness doesn't cover (uninstall entries, Installer
registration, Run keys, services, scheduled tasks, machine PATH, running YASB processes).
Everything goes to C:\results\spike3.
#>
$ErrorActionPreference = 'Stop'
$out = 'C:\results\spike3'
New-Item -ItemType Directory -Force $out | Out-Null
$log = Join-Path $out 'steps.txt'
function Note([string]$text) { "$(Get-Date -Format o) $text" | Tee-Object -FilePath $log -Append | Write-Host }

$msis = @(
    @{ Version = '2.0.8'; Sha = 'fe1197bf739117be7c29cc858a4852f0a6c9e23134f094f6630f539347051404' },
    @{ Version = '2.0.9'; Sha = '910b1162968912328fb1bb7dd2f052f0bcf27b6c24c669ef229b91b000cc85cd' }
)
$dl = 'C:\spike3-msi'
New-Item -ItemType Directory -Force $dl | Out-Null
foreach ($m in $msis) {
    $name = "yasb-$($m.Version)-x64.msi"
    $m.Path = Join-Path $dl $name
    $ProgressPreference = 'SilentlyContinue'
    Invoke-WebRequest -UseBasicParsing "https://github.com/amnweb/yasb/releases/download/v$($m.Version)/$name" -OutFile $m.Path
    $hash = (Get-FileHash $m.Path -Algorithm SHA256).Hash.ToLower()
    if ($hash -ne $m.Sha) { Note "HASH MISMATCH $name $hash"; throw "Hash mismatch for $name" }
    Note "downloaded $name ($((Get-Item $m.Path).Length) bytes), SHA-256 matches"
}

# MSI properties without installing: ProductCode, UpgradeCode, ALLUSERS, custom actions.
function Get-MsiInfo([string]$path) {
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $db = $installer.GetType().InvokeMember('OpenDatabase', 'InvokeMethod', $null, $installer, @($path, 0))
    $query = {
        param($sql)
        $view = $db.GetType().InvokeMember('OpenView', 'InvokeMethod', $null, $db, @($sql))
        $view.GetType().InvokeMember('Execute', 'InvokeMethod', $null, $view, $null) | Out-Null
        $rows = @()
        while ($rec = $view.GetType().InvokeMember('Fetch', 'InvokeMethod', $null, $view, $null)) {
            $fields = $rec.GetType().InvokeMember('FieldCount', 'GetProperty', $null, $rec, $null)
            # [int] and [object[]]: a PowerShell-wrapped number fails COM's type check.
            $cells = foreach ($i in 1..[int]$fields) {
                $rec.GetType().InvokeMember('StringData', 'GetProperty', $null, $rec, [object[]]@([int]$i))
            }
            $rows += $cells -join ' | '
        }
        $rows
    }
    "## Property"
    & $query 'SELECT Property, Value FROM Property'
    "## CustomAction"
    & $query 'SELECT Action, Type, Source, Target FROM CustomAction'
    "## Upgrade"
    try { & $query 'SELECT UpgradeCode, VersionMin, VersionMax, Attributes, ActionProperty FROM Upgrade' } catch { "(none)" }
    "## Shortcut"
    try { & $query 'SELECT Shortcut, Directory_, Name FROM Shortcut' } catch { "(none)" }
    "## Registry"
    try { & $query 'SELECT Root, Key, Name, Value FROM Registry' } catch { "(none)" }
    "## ServiceInstall"
    try { & $query 'SELECT Name, StartType FROM ServiceInstall' } catch { "(none)" }
}
foreach ($m in $msis) { Get-MsiInfo $m.Path | Set-Content (Join-Path $out "msi-$($m.Version).txt") -Encoding utf8 }

function Get-MachineState {
    $rows = [System.Collections.Generic.List[string]]::new()
    $keys = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall',
            'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall',
            'HKLM:\SOFTWARE\Classes\Installer\Products',
            'HKLM:\SOFTWARE\Classes\Installer\UpgradeCodes',
            'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData\S-1-5-18\Products',
            'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run',
            'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run'
    foreach ($k in $keys) {
        if (-not (Test-Path $k)) { $rows.Add("K`t$k`tMISSING"); continue }
        foreach ($item in @(Get-Item $k) + @(Get-ChildItem $k -Recurse -ErrorAction SilentlyContinue)) {
            $rows.Add("K`t$($item.Name)")
            foreach ($v in $item.GetValueNames()) { $rows.Add("V`t$($item.Name)`t$v`t$($item.GetValue($v, $null, 'DoNotExpandEnvironmentNames'))") }
        }
    }
    Get-ChildItem 'HKLM:\SOFTWARE' -ErrorAction SilentlyContinue | ForEach-Object { $rows.Add("SW`t$($_.PSChildName)") }
    Get-Service | ForEach-Object { $rows.Add("SVC`t$($_.Name)`t$($_.StartType)") }
    Get-ScheduledTask | ForEach-Object { $rows.Add("TASK`t$($_.TaskPath)$($_.TaskName)") }
    $rows.Add("PATH`t$([Environment]::GetEnvironmentVariable('Path', 'Machine'))")
    Get-ChildItem C:\Windows\Installer -Filter *.msi -ErrorAction SilentlyContinue | ForEach-Object { $rows.Add("MSICACHE`t$($_.Name)`t$($_.Length)") }
    $rows | Sort-Object
}

function Save-State([string]$label) {
    Start-Sleep -Seconds 20
    & C:\harness\Snapshot.ps1 -OutFile (Join-Path $out "$label-profile.tsv") `
        -Roots @($env:USERPROFILE, 'C:\Program Files', 'C:\Program Files (x86)', 'C:\ProgramData\Microsoft\Windows\Start Menu')
    Get-MachineState | Set-Content (Join-Path $out "$label-machine.tsv") -Encoding utf8
    $procs = Get-CimInstance Win32_Process | Where-Object { $_.Name -like '*yasb*' -or $_.ExecutablePath -like '*YASB*' } |
        ForEach-Object { "$($_.ProcessId) $($_.Name) session=$($_.SessionId) $($_.ExecutablePath)" }
    Note "state '$label' saved; yasb processes: $(if ($procs) { $procs -join '; ' } else { 'none' })"
}

function Invoke-Msi([string]$label, [string[]]$arguments) {
    $logFile = Join-Path $out "msiexec-$label.log"
    $started = Get-Date
    $p = Start-Process msiexec.exe -ArgumentList ($arguments + @('/qn', '/norestart', '/l*v', "`"$logFile`"")) -Wait -PassThru
    Note "msiexec $label exit=$($p.ExitCode) seconds=$([int]((Get-Date) - $started).TotalSeconds)"
    return $p.ExitCode
}

Save-State '0-before'
Invoke-Msi 'install-2.0.8' @('/i', "`"$($msis[0].Path)`"") | Out-Null
Save-State '1-installed-2.0.8'
Invoke-Msi 'upgrade-2.0.9' @('/i', "`"$($msis[1].Path)`"") | Out-Null
Save-State '2-upgraded-2.0.9'
Invoke-Msi 'downgrade-2.0.8' @('/i', "`"$($msis[0].Path)`"") | Out-Null
Save-State '3-after-downgrade-try'
$code = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue |
    Where-Object { $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -like '*yasb*' }).PSChildName
Note "installed product codes: $($code -join ', ')"
foreach ($c in $code) { Invoke-Msi "uninstall-$c" @('/x', $c) | Out-Null }
Save-State '4-uninstalled'
Note 'done'
