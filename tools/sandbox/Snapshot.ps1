<#
.SYNOPSIS
  Records the state WinRice may touch: files under the user profile and the HKCU registry.
  Used before and after a scenario; Compare-Snapshot.ps1 diffs two snapshots (ADR 0009, level 7).
#>
param(
    [Parameter(Mandatory)][string]$OutFile,
    [string[]]$Roots = @($env:USERPROFILE),
    [switch]$NoRegistry
)

$ErrorActionPreference = 'Stop'
$rows = [System.Collections.Generic.List[string]]::new()

# Files: path, size, SHA-256. Reparse points are recorded but not followed.

foreach ($root in $Roots) {
    Get-ChildItem -LiteralPath $root -Recurse -Force -Attributes !ReparsePoint -ErrorAction SilentlyContinue |
        ForEach-Object {
            if ($_.PSIsContainer) {
                $rows.Add("D`t$($_.FullName)")
            } else {
                $hash = try { (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash } catch { 'LOCKED' }
                $rows.Add("F`t$($_.FullName)`t$($_.Length)`t$hash")
            }
        }
}

# Registry: every value under HKCU, as key, name, kind and data.
function Get-RegRows([Microsoft.Win32.RegistryKey]$key) {
    $rows.Add("K`t$($key.Name)")
    foreach ($name in $key.GetValueNames()) {
        $kind = $key.GetValueKind($name)
        $data = $key.GetValue($name, $null, 'DoNotExpandEnvironmentNames')
        if ($data -is [byte[]]) { $data = [Convert]::ToBase64String($data) }
        elseif ($data -is [string[]]) { $data = $data -join '|' }
        $rows.Add("V`t$($key.Name)`t$name`t$kind`t$data")
    }
    foreach ($sub in $key.GetSubKeyNames()) {
        try { $child = $key.OpenSubKey($sub) } catch { continue }
        if ($child) { Get-RegRows $child; $child.Close() }
    }
}
if (-not $NoRegistry) { Get-RegRows ([Microsoft.Win32.Registry]::CurrentUser) }

$rows | Sort-Object | Set-Content -LiteralPath $OutFile -Encoding utf8
Write-Host "Snapshot: $($rows.Count) rows -> $OutFile"
