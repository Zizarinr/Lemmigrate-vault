#Requires -Version 5.1
<#
.SYNOPSIS
    Executes inside Windows Sandbox (or a fresh Windows VM) to validate
    `lemmigrate inspect`, `restore --dry-run`, real `restore`, anti-clobber
    safety, `--overwrite`, and desktop wallpaper registry persistence.
#>
[CmdletBinding()]
param(
    [string]$InDir  = 'C:\LemmigrateTest\in',
    [string]$OutDir = 'C:\LemmigrateTest\out'
)

$ErrorActionPreference = 'Stop'
if (-not (Test-Path $OutDir)) {
    New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
}

$ReportPath = Join-Path $OutDir 'verification-report.txt'
$StatusPath = Join-Path $OutDir 'status.txt'
$Lines = [System.Collections.Generic.List[string]]::new()

function Add-Log([string]$Message) {
    $Stamp = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
    $Lines.Add("[$Stamp] $Message")
}

$Exe     = Join-Path $InDir 'lemmigrate.exe'
$Archive = Join-Path $InDir 'sample.lmg'
$Hashes  = Get-Content (Join-Path $InDir 'expected-hashes.json') -Raw | ConvertFrom-Json
$Target  = $env:USERPROFILE

try {
    Add-Log "Starting clean-machine verification in profile: $Target"

    # 1. Inspect
    $InspectOut = & $Exe inspect --in $Archive 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0) {
        throw "lemmigrate inspect failed ($LASTEXITCODE): $InspectOut"
    }
    foreach ($Folder in @('Documents', 'Desktop', 'Pictures', 'Music', 'Videos', 'Downloads')) {
        if ($InspectOut -notmatch $Folder) {
            throw "inspect output missed folder '$Folder':`n$InspectOut"
        }
    }
    Add-Log 'PASS: `lemmigrate inspect` listed all 6 standard user folders without extracting.'

    # 2. Dry-run restore
    $SentinelFile = Join-Path $Target 'Documents\Kuliah\skripsi.md'
    $DryRunOut = & $Exe restore --in $Archive --dry-run 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0) {
        throw "lemmigrate restore --dry-run failed ($LASTEXITCODE): $DryRunOut"
    }
    if (Test-Path $SentinelFile) {
        throw "dry-run wrote $SentinelFile to the target profile!"
    }
    Add-Log 'PASS: `lemmigrate restore --dry-run` verified checksums and modified nothing.'

    # 3. Full restore (files + wallpaper)
    $RestoreOut = & $Exe restore --in $Archive --no-apps --no-wifi 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0) {
        throw "lemmigrate restore failed ($LASTEXITCODE): $RestoreOut"
    }

    foreach ($Prop in $Hashes.PSObject.Properties) {
        $RestoredFile = Join-Path $Target $Prop.Name
        if (-not (Test-Path $RestoredFile)) {
            throw "Missing restored file: $RestoredFile"
        }
        $ActualHash = (Get-FileHash -Algorithm SHA256 -Path $RestoredFile).Hash.ToLowerInvariant()
        if ($ActualHash -ne $Prop.Value) {
            throw "SHA-256 mismatch on $($Prop.Name): expected $($Prop.Value), got $ActualHash"
        }
    }
    Add-Log 'PASS: All restored user files exist and match their source SHA-256 digests.'

    # 4. Wallpaper check (if the host had a wallpaper captured)
    if ($InspectOut -match 'settings/wallpaper\.(jpg|png|bmp)') {
        $Ext = $Matches[1]
        $ExpectedPaper = Join-Path $Target "Pictures\Lemmigrate\wallpaper.$Ext"
        if (-not (Test-Path $ExpectedPaper)) {
            throw "Expected restored wallpaper file missing at $ExpectedPaper"
        }
        $RegPaper = (Get-ItemProperty -Path 'HKCU:\Control Panel\Desktop' -Name WallPaper).WallPaper
        if ($RegPaper -ne $ExpectedPaper) {
            throw "Registry WallPaper mismatch: expected '$ExpectedPaper', got '$RegPaper'"
        }
        Add-Log "PASS: Desktop wallpaper restored and registered at $ExpectedPaper."
    } else {
        Add-Log 'INFO: Source archive had no wallpaper; skipped registry check.'
    }

    # 5. Anti-clobber & --overwrite check
    [System.IO.File]::WriteAllText($SentinelFile, 'EDITED ON NEW MACHINE')
    & $Exe restore --in $Archive --no-apps --no-wifi --no-wallpaper | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw 'Second restore (anti-clobber test) exited non-zero'
    }
    if ([System.IO.File]::ReadAllText($SentinelFile) -ne 'EDITED ON NEW MACHINE') {
        throw 'Default restore clobbered an existing file on the target machine!'
    }
    Add-Log 'PASS: Default restore preserved pre-existing destination files.'

    & $Exe restore --in $Archive --overwrite --no-apps --no-wifi --no-wallpaper | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw 'Overwrite restore exited non-zero'
    }
    $OverwrittenHash = (Get-FileHash -Algorithm SHA256 -Path $SentinelFile).Hash.ToLowerInvariant()
    if ($OverwrittenHash -ne $Hashes.'Documents\Kuliah\skripsi.md') {
        throw '--overwrite did not restore the archived file contents!'
    }
    Add-Log 'PASS: `--overwrite` replaced existing files when explicitly requested.'

    Add-Log ''
    Add-Log 'OVERALL RESULT: PASS'
    [System.IO.File]::WriteAllLines($ReportPath, $Lines)
    [System.IO.File]::WriteAllText($StatusPath, 'PASS')
} catch {
    Add-Log "FAIL: $($_.Exception.Message)"
    Add-Log ''
    Add-Log 'OVERALL RESULT: FAIL'
    [System.IO.File]::WriteAllLines($ReportPath, $Lines)
    [System.IO.File]::WriteAllText($StatusPath, 'FAIL')
}

# Surface the report visually when running interactively inside Windows Sandbox.
if ($env:USERNAME -eq 'WDAGUtilityAccount') {
    Start-Process notepad.exe -ArgumentList "`"$ReportPath`""
}
