<#
.SYNOPSIS
Creates the WinRice test VM in Hyper-V (decision 2026-12-08: a Hyper-V VM replaces Windows Sandbox).

.DESCRIPTION
Run from an elevated PowerShell on the host. It:
  1. writes an answer file (autounattend.xml) that creates a local administrator `tester` and skips the
     online-account and privacy screens, and packs it into a small ISO (Windows Setup reads an answer file
     from the root of any CD drive);
  2. creates a generation 2 VM with Secure Boot and a virtual TPM (Windows 11 needs both), the
     Windows ISO and the answer-file ISO in two DVD drives, and the "Default Switch" network;
  3. opens the VM window and starts the VM.

Windows Setup still asks for the disk and the edition; choose "I don't have a product key" and
Windows 11 Pro. Press a key when the VM shows "Press any key to boot from CD or DVD".

The `tester` password is generated once and kept in tools\vm\out\tester-password.txt (git-ignored).
It is a test value for this VM only.

-AnswerIsoOnly writes the answer-file ISO and stops; it needs no elevation.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $WindowsIso,
    [string] $Name = 'WinRice-Test',
    [string] $VmRoot = 'C:\HyperV',
    [int] $Cpus = 4,
    [long] $MemoryBytes = 8GB,
    [long] $DiskBytes = 100GB,
    [string] $Switch = 'Default Switch',
    [switch] $AnswerIsoOnly
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$out = Join-Path $PSScriptRoot 'out'
New-Item -ItemType Directory -Force $out | Out-Null

function New-TesterPassword {
    $file = Join-Path $out 'tester-password.txt'
    if (Test-Path $file) { return (Get-Content $file -Raw).Trim() }
    # Letters and digits only, so the value needs no escaping in XML.
    $chars = [char[]]'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789'
    $bytes = [byte[]]::new(20)
    [System.Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($bytes)
    $pw = -join ($bytes | ForEach-Object { $chars[$_ % $chars.Length] })
    Set-Content -Path $file -Value $pw -NoNewline -Encoding ascii
    return $pw
}

function New-AnswerFile([string] $Password, [string] $Dir) {
    $shell = 'name="Microsoft-Windows-Shell-Setup" processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS"'
    $intl = 'name="Microsoft-Windows-International-Core" processorArchitecture="amd64" publicKeyToken="31bf3856ad364e35" language="neutral" versionScope="nonSxS"'
    $xml = @"
<?xml version="1.0" encoding="utf-8"?>
<unattend xmlns="urn:schemas-microsoft-com:unattend" xmlns:wcm="http://schemas.microsoft.com/WMIConfig/2002/State">
  <settings pass="oobeSystem">
    <component $intl>
      <InputLocale>041f:0000041f</InputLocale>
      <SystemLocale>tr-TR</SystemLocale>
      <UILanguage>tr-TR</UILanguage>
      <UserLocale>tr-TR</UserLocale>
    </component>
    <component $shell>
      <OOBE>
        <HideEULAPage>true</HideEULAPage>
        <HideOEMRegistrationScreen>true</HideOEMRegistrationScreen>
        <HideOnlineAccountScreens>true</HideOnlineAccountScreens>
        <HideWirelessSetupInOOBE>true</HideWirelessSetupInOOBE>
        <ProtectYourPC>3</ProtectYourPC>
      </OOBE>
      <UserAccounts>
        <LocalAccounts>
          <LocalAccount wcm:action="add">
            <Name>tester</Name>
            <Group>Administrators</Group>
            <Password>
              <Value>$Password</Value>
              <PlainText>true</PlainText>
            </Password>
          </LocalAccount>
        </LocalAccounts>
      </UserAccounts>
      <TimeZone>Turkey Standard Time</TimeZone>
    </component>
  </settings>
</unattend>
"@
    [xml]$xml | Out-Null  # fail early if it isn't well-formed
    New-Item -ItemType Directory -Force $Dir | Out-Null
    [System.IO.File]::WriteAllText((Join-Path $Dir 'autounattend.xml'), $xml, [System.Text.UTF8Encoding]::new($false))
}

# Writes the files in $SourceDir to an ISO with IMAPI2 (built into Windows; no ADK needed).
function New-IsoFile([string] $SourceDir, [string] $Path, [string] $Label) {
    if (-not ('WinRiceIsoWriter' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Runtime.InteropServices.ComTypes;
public static class WinRiceIsoWriter {
    public static void Write(string path, object stream, int blockSize, int blocks) {
        var input = (IStream)stream;
        var buffer = new byte[blockSize];
        using (var output = File.Create(path)) {
            for (int i = 0; i < blocks; i++) {
                input.Read(buffer, blockSize, IntPtr.Zero);
                output.Write(buffer, 0, blockSize);
            }
        }
    }
}
'@
    }
    $fsi = New-Object -ComObject IMAPI2FS.MsftFileSystemImage
    $fsi.ChooseImageDefaultsForMediaType(13)  # DVD+R dual layer: room enough, any size
    $fsi.FileSystemsToCreate = 3               # ISO 9660 + Joliet (long file names)
    $fsi.VolumeName = $Label
    $fsi.Root.AddTree($SourceDir, $false)
    $image = $fsi.CreateResultImage()
    [WinRiceIsoWriter]::Write($Path, $image.ImageStream, $image.BlockSize, $image.TotalBlocks)
}

$WindowsIso = (Resolve-Path $WindowsIso).Path
$answerDir = Join-Path $out 'answer'
$answerIso = Join-Path $out 'autounattend.iso'
New-AnswerFile -Password (New-TesterPassword) -Dir $answerDir
New-IsoFile -SourceDir $answerDir -Path $answerIso -Label 'UNATTEND'
Write-Host "Answer file ISO: $answerIso"
if ($AnswerIsoOnly) { return }

$principal = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run this from an elevated PowerShell (Hyper-V needs it).'
}
if (Get-VM -Name $Name -ErrorAction SilentlyContinue) {
    throw "A VM named '$Name' already exists; remove it first or pass -Name."
}

$vmDir = Join-Path $VmRoot $Name
$vhd = Join-Path $vmDir "$Name.vhdx"
$vm = New-VM -Name $Name -Generation 2 -MemoryStartupBytes $MemoryBytes -Path $VmRoot `
    -NewVHDPath $vhd -NewVHDSizeBytes $DiskBytes -SwitchName $Switch
# Standard checkpoints keep memory too, so going back lands on a running desktop.
Set-VM -VM $vm -ProcessorCount $Cpus -StaticMemory -CheckpointType Standard `
    -AutomaticCheckpointsEnabled $false -AutomaticStopAction ShutDown
Set-VMKeyProtector -VM $vm -NewLocalKeyProtector
Enable-VMTPM -VM $vm
$install = Add-VMDvdDrive -VM $vm -Path $WindowsIso -Passthru
Add-VMDvdDrive -VM $vm -Path $answerIso
Set-VMFirmware -VM $vm -EnableSecureBoot On -SecureBootTemplate MicrosoftWindows -FirstBootDevice $install

Start-Process vmconnect.exe -ArgumentList 'localhost', $Name
Start-VM -VM $vm
Write-Host "Started '$Name'. In the VM window, press a key to boot from the DVD."
Write-Host "Account: tester; password in $(Join-Path $out 'tester-password.txt')."
