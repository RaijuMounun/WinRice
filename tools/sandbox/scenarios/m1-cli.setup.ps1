# Runs before the first snapshot of the m1-cli scenario: the "user's" files and registry
# values that exist before WinRice touches anything. They belong to the baseline, so the
# diff shows only what the CLI leaves behind.
param([string]$Base = "$env:USERPROFILE\WinRiceM1")

$ErrorActionPreference = 'Stop'
$root = "$Base\root"
foreach ($f in 'Profile', 'RoamingAppData', 'LocalAppData') {
    New-Item -ItemType Directory -Force -Path "$root\$f" | Out-Null
}
New-Item -ItemType Directory -Force -Path "$root\RoamingAppData\yasb" | Out-Null
Set-Content -LiteralPath "$root\RoamingAppData\yasb\config.yaml" -Value 'user: old config' -Encoding UTF8
Set-Content -LiteralPath "$root\RoamingAppData\yasb\old.css" -Value '/* user css, removed by the apply */' -Encoding UTF8
Set-Content -LiteralPath "$root\RoamingAppData\yasb\notes.txt" -Value 'not managed by WinRice' -Encoding UTF8

$key = 'HKCU:\Software\WinRice-Test'
New-Item -Path $key -Force | Out-Null
New-ItemProperty -Path $key -Name Keep -Value 'untouched' -PropertyType String -Force | Out-Null
New-ItemProperty -Path $key -Name Change -Value 1 -PropertyType DWord -Force | Out-Null
New-ItemProperty -Path $key -Name Remove -Value 'removed by the apply' -PropertyType String -Force | Out-Null
