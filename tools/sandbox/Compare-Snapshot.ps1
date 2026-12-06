<#
.SYNOPSIS
  Diffs two snapshots and fails (exit 1) on any difference not covered by the allowlist.
  The allowlist holds Windows' own noise and the residue contract rows for the scenario
  (spec 001 §8); one regular expression per line, '#' starts a comment.
#>
param(
    [Parameter(Mandatory)][string]$Before,
    [Parameter(Mandatory)][string]$After,
    [string[]]$Allowlist = @("$PSScriptRoot\allowlist-windows.txt"),
    [string]$Report
)

$ErrorActionPreference = 'Stop'
$patterns = foreach ($file in $Allowlist) {
    Get-Content -LiteralPath $file | Where-Object { $_ -and -not $_.StartsWith('#') }
}

# Case-sensitive: renaming a file or value to other letter case is a change too
# (Compare-Object ignores case by default).
$diff = Compare-Object (Get-Content -LiteralPath $Before) (Get-Content -LiteralPath $After) -CaseSensitive
$unexpected = foreach ($d in $diff) {
    $line = "$($d.SideIndicator) $($d.InputObject)"
    if (-not ($patterns | Where-Object { $d.InputObject -match $_ })) { $line }
}

if ($Report) {
    # Always write the report, so an empty file means "clean", not "never ran".
    Set-Content -LiteralPath $Report -Value @($unexpected) -Encoding utf8
}
if ($unexpected) {
    Write-Host "RESIDUE: $(@($unexpected).Count) unexpected differences" -ForegroundColor Red
    $unexpected | Select-Object -First 50 | ForEach-Object { Write-Host $_ }
    exit 1
}
Write-Host "CLEAN: no unexpected differences ($(@($diff).Count) allowed)" -ForegroundColor Green
exit 0
