<#
.SYNOPSIS
  Runs inside Windows Sandbox: snapshot, run a scenario, snapshot, diff.
  Results go to C:\results (mapped to tools\sandbox\results on the host).
#>
param(
    [Parameter(Mandatory)][string]$Scenario,
    # Logon keeps changing the profile for a while (window resize, Start, search,
    # account tokens). Wait so that noise lands before the first snapshot.
    [int]$SettleSeconds = 120
)

$ErrorActionPreference = 'Stop'
$out = 'C:\results'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$here = $PSScriptRoot

# Optional <scenario>.setup.ps1 creates what exists before WinRice (the user's files); it runs
# before the first snapshot, so it is part of the baseline, not of the diff.
$setup = "$here\scenarios\$Scenario.setup.ps1"
if (Test-Path -LiteralPath $setup) { & $setup }

"settling for $SettleSeconds s" | Set-Content -LiteralPath "$out\progress.txt"
Start-Sleep -Seconds $SettleSeconds
& "$here\Snapshot.ps1" -OutFile "$out\before.tsv"
# A failing scenario still gets its after-snapshot, diff and done.txt, so its
# log and residue reach the host (review 2026-12-18 #5).
$scenarioResult = 'ok'
try { & "$here\scenarios\$Scenario.ps1" }
catch {
    $scenarioResult = 'failed'
    "$_" | Set-Content -LiteralPath "$out\scenario-error.txt"
}
& "$here\Snapshot.ps1" -OutFile "$out\after.tsv"
& "$here\Compare-Snapshot.ps1" -Before "$out\before.tsv" -After "$out\after.tsv" -Report "$out\residue.txt"
"exit=$LASTEXITCODE scenario=$scenarioResult" | Set-Content -LiteralPath "$out\done.txt"
