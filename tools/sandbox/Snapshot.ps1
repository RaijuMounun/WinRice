<#
.SYNOPSIS
  Records the state WinRice may touch: files under the user profile and the HKCU registry.
  Used before and after a scenario; Compare-Snapshot.ps1 diffs two snapshots (ADR 0009, level 7).

.DESCRIPTION
  Runs in Windows PowerShell 5.1 (the only PowerShell in Windows Sandbox).

  Row kinds, tab separated:
    D  path                          a folder
    F  path  size  hash              a file; hash is SHA-256, or LOCKED:<last write time>
    L  path  target                  a symbolic link or junction (recorded, never followed)
    E  path  error                   a folder that could not be listed
    K  key                           a registry key
    V  key  name  kind  data         a registry value
#>
param(
    [Parameter(Mandatory)][string]$OutFile,
    [string[]]$Roots = @($env:USERPROFILE),
    [switch]$NoRegistry
)

$ErrorActionPreference = 'Stop'
$rows = [System.Collections.Generic.List[string]]::new()

# Hash with full sharing, so files other programs hold open for writing are still read.
# Files opened exclusively (the registry hive and its logs) can't be read by anyone; their
# last write time stands in for the content, so a change still shows up.
# Returns "size<TAB>hash". The size comes from the open file, not from the folder listing:
# NTFS updates a folder entry's size lazily while a program holds the file open, so the
# listing can say 0 bytes for a file that has content (seen in the test VM, 2026-12-10).
function Get-SizeAndHash([System.IO.FileInfo]$file) {
    try {
        $share = [System.IO.FileShare]::ReadWrite -bor [System.IO.FileShare]::Delete
        $stream = [System.IO.File]::Open($file.FullName, 'Open', 'Read', $share)
        try {
            $sha = [System.Security.Cryptography.SHA256]::Create()
            $hash = [BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-', '')
            return "$($stream.Length)`t$hash"
        } finally { $stream.Dispose() }
    } catch {
        return "$($file.Length)`tLOCKED:$($file.LastWriteTimeUtc.ToString('o'))"
    }
}

function Get-LinkTarget([System.IO.FileSystemInfo]$item) {
    $target = $item.Target
    if ($target) { return ($target -join '|') }
    return '?'
}

# Walks folders by hand instead of Get-ChildItem -Recurse: in Windows PowerShell 5.1 that
# follows junctions into other trees, and -Attributes !ReparsePoint would drop links from
# the snapshot altogether, so a link WinRice left behind would be invisible.
$folders = [System.Collections.Generic.Stack[string]]::new()
foreach ($root in $Roots) { $folders.Push($root) }
while ($folders.Count -gt 0) {
    $folder = $folders.Pop()
    try {
        $items = Get-ChildItem -LiteralPath $folder -Force -ErrorAction Stop
    } catch {
        # Unreadable folders are recorded, not skipped: if one appears or disappears, the
        # diff shows it.
        $rows.Add("E`t$folder`t$($_.Exception.GetType().Name)")
        continue
    }
    foreach ($item in $items) {
        if ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint -and
            $item.LinkType) {
            $rows.Add("L`t$($item.FullName)`t$(Get-LinkTarget $item)")
        } elseif ($item.PSIsContainer) {
            $rows.Add("D`t$($item.FullName)")
            $folders.Push($item.FullName)
        } else {
            $rows.Add("F`t$($item.FullName)`t$(Get-SizeAndHash $item)")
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
        try { $child = $key.OpenSubKey($sub) } catch {
            $rows.Add("E`t$($key.Name)\$sub`t$($_.Exception.GetType().Name)")
            continue
        }
        if ($child) { Get-RegRows $child; $child.Close() }
    }
}
if (-not $NoRegistry) { Get-RegRows ([Microsoft.Win32.Registry]::CurrentUser) }

# Ordinal sort: the same order on every machine and culture, case kept apart.
$sorted = [string[]]$rows.ToArray()
[Array]::Sort($sorted, [System.StringComparer]::Ordinal)
$sorted | Set-Content -LiteralPath $OutFile -Encoding utf8
Write-Host "Snapshot: $($sorted.Count) rows -> $OutFile"
