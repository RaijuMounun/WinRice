<#
.SYNOPSIS
Creates the WinRice test VM in Hyper-V (decision 2026-12-08: a Hyper-V VM replaces Windows Sandbox).

.DESCRIPTION
Run from an elevated PowerShell on the host. It doesn't use Windows Setup: the Windows 11 build tried
on 2026-12-09 (26300) ignored an answer file on a second DVD and asked for a Microsoft account. Instead:
  1. it writes an answer file that creates the local administrator `tester` and skips the account
     and privacy screens;
  2. it creates a GPT virtual disk (EFI, MSR and Windows partitions), applies the Windows 11 Pro
     image from the ISO to it, makes it bootable (bcdboot) and puts the answer file at
     Windows\Panther\unattend.xml, where Windows reads it at first start;
  3. it creates a generation 2 VM with Secure Boot and a virtual TPM on that disk, opens the VM
     window and starts it. First start goes through "getting ready" and ends at the `tester` desktop.

The `tester` password is generated once and kept in tools\vm\out\tester-password.txt (git-ignored).
It is a test value for this VM only.

-AnswerFileOnly writes the answer file and stops; it needs no elevation.
#>
[CmdletBinding()]
param(
    [string] $WindowsIso,
    [string] $Name = 'WinRice-Test',
    [string] $Edition = 'Windows 11 Pro',
    [string] $VmRoot = 'C:\HyperV',
    [int] $Cpus = 4,
    [long] $MemoryBytes = 8GB,
    [long] $DiskBytes = 100GB,
    [string] $Switch = 'Default Switch',
    [switch] $AnswerFileOnly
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
        <HideLocalAccountScreen>true</HideLocalAccountScreen>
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


$answerDir = Join-Path $out 'answer'
New-AnswerFile -Password (New-TesterPassword) -Dir $answerDir
$answer = Join-Path $answerDir 'autounattend.xml'
Write-Host "Answer file: $answer"
if ($AnswerFileOnly) { return }

if (-not $WindowsIso) { throw 'Pass -WindowsIso <path to the Windows 11 ISO>.' }
$WindowsIso = (Resolve-Path $WindowsIso).Path
$principal = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run this from an elevated PowerShell (Hyper-V and disk changes need it).'
}
if (Get-VM -Name $Name -ErrorAction SilentlyContinue) {
    throw "A VM named '$Name' already exists; remove it first (Remove-VM, then delete its folder) or pass -Name."
}
$vmDir = Join-Path $VmRoot $Name
$vhd = Join-Path $vmDir "$Name.vhdx"
if (Test-Path $vhd) { throw "$vhd already exists; delete it first." }
New-Item -ItemType Directory -Force $vmDir | Out-Null

$iso = $null
$mounted = $false
try {
    # The Windows image to apply.
    $iso = Mount-DiskImage -ImagePath $WindowsIso -PassThru
    $isoDrive = ($iso | Get-Volume).DriveLetter
    $image = @("${isoDrive}:\sources\install.wim", "${isoDrive}:\sources\install.esd") |
        Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $image) { throw 'The ISO has no sources\install.wim or install.esd.' }
    $index = Get-WindowsImage -ImagePath $image | Where-Object ImageName -EQ $Edition
    if (-not $index) {
        $names = (Get-WindowsImage -ImagePath $image).ImageName -join ', '
        throw "No '$Edition' in the ISO; it has: $names"
    }

    # GPT disk: EFI system, MSR, Windows.
    New-VHD -Path $vhd -SizeBytes $DiskBytes -Dynamic | Out-Null
    $disk = Mount-VHD -Path $vhd -Passthru | Get-Disk
    $mounted = $true
    Initialize-Disk -Number $disk.Number -PartitionStyle GPT
    $efi = New-Partition -DiskNumber $disk.Number -Size 260MB -GptType '{c12a7328-f81f-11d2-ba4b-00a0c93ec93b}'
    $efi | Format-Volume -FileSystem FAT32 -NewFileSystemLabel 'System' -Force -Confirm:$false | Out-Null
    New-Partition -DiskNumber $disk.Number -Size 16MB -GptType '{e3c9e316-0b5c-4db8-817d-f92df00215ae}' | Out-Null
    $os = New-Partition -DiskNumber $disk.Number -UseMaximumSize -GptType '{ebd0a0a2-b9e5-4433-87c0-68b6b72699c7}'
    $os | Format-Volume -FileSystem NTFS -NewFileSystemLabel 'Windows' -Force -Confirm:$false | Out-Null
    $efi | Add-PartitionAccessPath -AssignDriveLetter
    $os | Add-PartitionAccessPath -AssignDriveLetter
    $efiDrive = (Get-Partition -DiskNumber $disk.Number -PartitionNumber $efi.PartitionNumber).DriveLetter
    $osDrive = (Get-Partition -DiskNumber $disk.Number -PartitionNumber $os.PartitionNumber).DriveLetter

    Write-Host "Applying '$Edition' (index $($index.ImageIndex)); this takes a few minutes..."
    Expand-WindowsImage -ImagePath $image -Index $index.ImageIndex -ApplyPath "${osDrive}:\" | Out-Null
    & "$env:SystemRoot\System32\bcdboot.exe" "${osDrive}:\Windows" /s "${efiDrive}:" /f UEFI
    if ($LASTEXITCODE -ne 0) { throw "bcdboot failed with exit code $LASTEXITCODE." }
    $panther = "${osDrive}:\Windows\Panther"
    New-Item -ItemType Directory -Force $panther | Out-Null
    Copy-Item $answer (Join-Path $panther 'unattend.xml')
}
finally {
    if ($mounted) { Dismount-VHD -Path $vhd }
    if ($iso) { Dismount-DiskImage -ImagePath $WindowsIso | Out-Null }
}

$vm = New-VM -Name $Name -Generation 2 -MemoryStartupBytes $MemoryBytes -Path $VmRoot -VHDPath $vhd -SwitchName $Switch
# Standard checkpoints keep memory too, so going back lands on a running desktop.
Set-VM -VM $vm -ProcessorCount $Cpus -StaticMemory -CheckpointType Standard `
    -AutomaticCheckpointsEnabled $false -AutomaticStopAction ShutDown -AutomaticStartAction Nothing
Set-VMKeyProtector -VM $vm -NewLocalKeyProtector
Enable-VMTPM -VM $vm
Set-VMFirmware -VM $vm -EnableSecureBoot On -SecureBootTemplate MicrosoftWindows `
    -FirstBootDevice (Get-VMHardDiskDrive -VM $vm)

Start-Process vmconnect.exe -ArgumentList 'localhost', $Name
Start-VM -VM $vm
Write-Host "Started '$Name'. First start prepares Windows and ends at the tester desktop."
Write-Host "Account: tester; password in $(Join-Path $out 'tester-password.txt')."
