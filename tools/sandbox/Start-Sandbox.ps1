<#
.SYNOPSIS
  Runs on the host: writes a .wsb with absolute paths and opens Windows Sandbox,
  which runs the given scenario at logon. Results appear in tools\sandbox\results.
#>
param([string]$Scenario = 'noop')

$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$results = Join-Path $here 'results'
New-Item -ItemType Directory -Force -Path $results | Out-Null
Remove-Item -Path (Join-Path $results '*') -Force -ErrorAction SilentlyContinue

$wsb = @"
<Configuration>
  <Networking>Enable</Networking>
  <MappedFolders>
    <MappedFolder><HostFolder>$here</HostFolder><SandboxFolder>C:\harness</SandboxFolder><ReadOnly>true</ReadOnly></MappedFolder>
    <MappedFolder><HostFolder>$results</HostFolder><SandboxFolder>C:\results</SandboxFolder><ReadOnly>false</ReadOnly></MappedFolder>
  </MappedFolders>
  <LogonCommand>
    <Command>powershell.exe -ExecutionPolicy Bypass -NoProfile -File C:\harness\Run-Scenario.ps1 -Scenario $Scenario</Command>
  </LogonCommand>
</Configuration>
"@
$file = Join-Path $env:TEMP "winrice-$Scenario.wsb"
Set-Content -LiteralPath $file -Value $wsb -Encoding utf8
Start-Process -FilePath $file
Write-Host "Sandbox started for '$Scenario'. Wait for $results\done.txt."
