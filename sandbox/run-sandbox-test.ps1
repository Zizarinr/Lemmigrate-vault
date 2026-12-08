#Requires -Version 5.1
<#
.SYNOPSIS
    Builds Lemmigrate, generates a self-contained test `.lmg` fixture, and writes a
    Windows Sandbox configuration (`verify-restore.wsb`) that validates a clean
    full restore inside an isolated guest.

.PARAMETER Launch
    Automatically opens `verify-restore.wsb` in Windows Sandbox after staging and
    waits for the guest verification report to appear in `sandbox\.run\shared_out`.

.PARAMETER TimeoutSeconds
    Maximum seconds to wait for the guest report when `-Launch` is used (default: 180).
#>
[CmdletBinding()]
param(
    [switch]$Launch,
    [int]$TimeoutSeconds = 180
)

$ErrorActionPreference = 'Stop'

$RepoRoot = Split-Path -Parent $PSScriptRoot
$RunRoot  = Join-Path $PSScriptRoot '.run'
$SourceProfile = Join-Path $RunRoot 'source_profile'
$SharedIn      = Join-Path $RunRoot 'shared_in'
$SharedOut     = Join-Path $RunRoot 'shared_out'
$WsbPath       = Join-Path $RunRoot 'verify-restore.wsb'

if (Test-Path $RunRoot) {
    Remove-Item -Recurse -Force $RunRoot
}
New-Item -ItemType Directory -Path $SourceProfile, $SharedIn, $SharedOut | Out-Null

# Ensure cargo is reachable even in fresh PowerShell sessions.
$CargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
if ((Test-Path $CargoBin) -and ($env:PATH -notlike "*$CargoBin*")) {
    $env:PATH = "$CargoBin;$env:PATH"
}

Write-Host '[1/4] Building release binary (lemmigrate.exe)...'
Push-Location $RepoRoot
try {
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build --release failed with exit code $LASTEXITCODE"
    }
} finally {
    Pop-Location
}

$BinaryPath = Join-Path $RepoRoot 'target\release\lemmigrate.exe'
Copy-Item -Path $BinaryPath -Destination (Join-Path $SharedIn 'lemmigrate.exe')
Copy-Item -Path (Join-Path $PSScriptRoot 'guest-verify.ps1') -Destination (Join-Path $SharedIn 'guest-verify.ps1')

Write-Host '[2/4] Populating synthetic source user profile (6 Migration Assistant folders)...'
$FixtureFiles = @{
    'Documents\Kuliah\skripsi.md'      = "# Bab 1 Pendahuluan`r`nMigrasi Windows bersih."
    'Documents\Catatan Penting.txt'    = 'Data penting tidak boleh tertimpa tanpa --overwrite.'
    'Desktop\todo-migrasi.txt'         = '- Cek Wi-Fi`r`n- Cek Wallpaper`r`n- Cek Folder'
    'Pictures\liburan.txt'             = 'placeholder-photo-payload'
    'Music\playlist.m3u'               = '#EXTM3U'
    'Videos\demo-clip.bin'             = 'video-stream-sample-bytes'
    'Downloads\readme-installer.txt'   = 'downloaded-artifact'
}

$ExpectedHashes = [ordered]@{}
foreach ($RelPath in $FixtureFiles.Keys) {
    $FullPath = Join-Path $SourceProfile $RelPath
    $Parent = Split-Path -Parent $FullPath
    if (-not (Test-Path $Parent)) {
        New-Item -ItemType Directory -Path $Parent -Force | Out-Null
    }
    [System.IO.File]::WriteAllText($FullPath, $FixtureFiles[$RelPath], [System.Text.UTF8Encoding]::new($false))
    $ExpectedHashes[$RelPath] = (Get-FileHash -Algorithm SHA256 -Path $FullPath).Hash.ToLowerInvariant()
}

$ExpectedHashes | ConvertTo-Json -Depth 3 | Set-Content -Encoding UTF8 -Path (Join-Path $SharedIn 'expected-hashes.json')

Write-Host '[3/4] Running `lemmigrate capture` against synthetic profile (--no-wifi for secret safety)...'
$ArchiveOut = Join-Path $SharedIn 'sample.lmg'
$PreviousUserProfile = $env:USERPROFILE
try {
    $env:USERPROFILE = $SourceProfile
    & (Join-Path $SharedIn 'lemmigrate.exe') capture --out $ArchiveOut --no-apps --no-wifi
    if ($LASTEXITCODE -ne 0) {
        throw "lemmigrate capture failed with exit code $LASTEXITCODE"
    }
} finally {
    $env:USERPROFILE = $PreviousUserProfile
}

Write-Host '[4/4] Writing Windows Sandbox configuration...'
$WsbXml = @"
<Configuration>
  <VGpu>Disable</VGpu>
  <Networking>Disable</Networking>
  <MappedFolders>
    <MappedFolder>
      <HostFolder>$SharedIn</HostFolder>
      <SandboxFolder>C:\LemmigrateTest\in</SandboxFolder>
      <ReadOnly>true</ReadOnly>
    </MappedFolder>
    <MappedFolder>
      <HostFolder>$SharedOut</HostFolder>
      <SandboxFolder>C:\LemmigrateTest\out</SandboxFolder>
      <ReadOnly>false</ReadOnly>
    </MappedFolder>
  </MappedFolders>
  <LogonCommand>
    <Command>powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\LemmigrateTest\in\guest-verify.ps1</Command>
  </LogonCommand>
</Configuration>
"@
[System.IO.File]::WriteAllText($WsbPath, $WsbXml, [System.Text.UTF8Encoding]::new($false))

Write-Host ''
Write-Host "Staged Windows Sandbox bundle at: $RunRoot"
Write-Host "  WSB config : $WsbPath"
Write-Host "  Guest input: $SharedIn"
Write-Host "  Host report: $SharedOut\verification-report.txt"

if (-not $Launch) {
    Write-Host ''
    Write-Host 'Next step:'
    Write-Host "  - Double-click '$WsbPath' or re-run with -Launch on a host with Windows Sandbox enabled."
    Write-Host '  - Or copy "sandbox\.run\shared_in" into any clean Windows VM and run "guest-verify.ps1".'
    exit 0
}

$SandboxExe = Get-Command WindowsSandbox.exe -ErrorAction SilentlyContinue
if ($null -eq $SandboxExe) {
    throw 'WindowsSandbox.exe was not found. Enable the "Windows Sandbox" optional feature (Containers-DisposableClientVM) or run guest-verify.ps1 inside a Windows VM.'
}

Write-Host ''
Write-Host 'Launching Windows Sandbox and waiting for guest verification...'
Start-Process -FilePath $SandboxExe.Source -ArgumentList "`"$WsbPath`""

$ReportFile = Join-Path $SharedOut 'verification-report.txt'
$StatusFile = Join-Path $SharedOut 'status.txt'
$Deadline   = (Get-Date).AddSeconds($TimeoutSeconds)

while ((Get-Date) -lt $Deadline) {
    if (Test-Path $StatusFile) {
        Start-Sleep -Seconds 1
        Get-Content $ReportFile | ForEach-Object { Write-Host $_ }
        $Status = (Get-Content $StatusFile -Raw).Trim()
        if ($Status -ne 'PASS') {
            exit 1
        }
        exit 0
    }
    Start-Sleep -Seconds 2
}

throw "Timed out after $TimeoutSeconds seconds waiting for $StatusFile from Windows Sandbox."
