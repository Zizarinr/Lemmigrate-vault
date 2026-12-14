#Requires -Version 5.1
<#
.SYNOPSIS
    Generates a ready-to-submit `microsoft/winget-pkgs` manifest directory for a
    published Lemmigrate GitHub Release.

.EXAMPLE
    .\packaging\winget\update-manifest.ps1 -Version 0.3.0 -Sha256SumsPath .\SHA256SUMS.txt
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidatePattern('^\d+\.\d+\.\d+$')]
    [string]$Version,

    [string]$Tag = "v$Version",

    [string]$Sha256SumsPath,

    [string]$NsisSha256,

    [string]$MsiSha256,

    [string]$OutRoot = ""
)

$ErrorActionPreference = 'Stop'

if (-not $OutRoot) {
    $OutRoot = Join-Path $PSScriptRoot "dist\manifests\z\Zizarinr\Lemmigrate\$Version"
}

$NsisName = "Lemmigrate_${Version}_x64-setup.exe"
$MsiName  = "Lemmigrate_${Version}_x64_en-US.msi"

if ($Sha256SumsPath) {
    foreach ($Line in Get-Content -Path $Sha256SumsPath) {
        if ($Line -match '^([0-9a-fA-F]{64})\s+(.+)$') {
            $Hash = $Matches[1].ToUpperInvariant()
            $File = $Matches[2].Trim()
            if ($File -eq $NsisName) { $NsisSha256 = $Hash }
            if ($File -eq $MsiName)  { $MsiSha256  = $Hash }
        }
    }
}

if (-not $NsisSha256 -or $NsisSha256 -notmatch '^[0-9a-fA-F]{64}$') {
    throw "Missing or invalid 64-hex SHA-256 for $NsisName. Pass -Sha256SumsPath or -NsisSha256."
}
if (-not $MsiSha256 -or $MsiSha256 -notmatch '^[0-9a-fA-F]{64}$') {
    throw "Missing or invalid 64-hex SHA-256 for $MsiName. Pass -Sha256SumsPath or -MsiSha256."
}

$NsisSha256 = $NsisSha256.ToUpperInvariant()
$MsiSha256  = $MsiSha256.ToUpperInvariant()

New-Item -ItemType Directory -Path $OutRoot -Force | Out-Null

foreach ($Template in Get-ChildItem -Path $PSScriptRoot -Filter 'Zizarinr.Lemmigrate*.yaml') {
    $Content = Get-Content -Path $Template.FullName -Raw
    $Content = $Content -replace 'PackageVersion:\s*\d+\.\d+\.\d+', "PackageVersion: $Version"
    $Content = $Content -replace 'releases/tag/v[^\s]+', "releases/tag/$Tag"

    if ($Template.Name -like '*.installer.yaml') {
        $BaseUrl = "https://github.com/Zizarinr/Lemmigrate-vault/releases/download/$Tag"
        $Content = @"
# Created with Lemmigrate packaging/winget/update-manifest.ps1
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.installer.1.6.0.schema.json

PackageIdentifier: Zizarinr.Lemmigrate
PackageVersion: $Version
Platform:
  - Windows.Desktop
MinimumOSVersion: 10.0.19041.0
UpgradeBehavior: install
Commands:
  - lemmigrate-gui
FileExtensions:
  - lmg
Installers:
  - Architecture: x64
    InstallerType: nullsoft
    InstallerUrl: $BaseUrl/$NsisName
    InstallerSha256: $NsisSha256
  - Architecture: x64
    InstallerType: wix
    InstallerUrl: $BaseUrl/$MsiName
    InstallerSha256: $MsiSha256
ManifestType: installer
ManifestVersion: 1.6.0
"@
    }

    $DestFile = Join-Path $OutRoot $Template.Name
    [System.IO.File]::WriteAllText($DestFile, $Content, [System.Text.UTF8Encoding]::new($false))
}

Write-Host "Generated winget-pkgs v1.6.0 manifests at: $OutRoot"
Write-Host "Validate locally with: winget validate --manifest `"$OutRoot`""
