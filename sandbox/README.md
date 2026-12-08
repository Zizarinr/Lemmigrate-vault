# Clean-Machine Restore Verification (Windows Sandbox / VM)

This folder automates the **Phase 1 exit criterion**: validating `lemmigrate` end-to-end inside a fresh Windows installation without risking your host profile.

## Quick start (Windows Sandbox)

Prerequisite: Windows 10/11 Pro, Enterprise, or Education with **Windows Sandbox** enabled:

```powershell
# Run once in an elevated PowerShell if Windows Sandbox is not enabled yet:
Enable-WindowsOptionalFeature -Online -FeatureName "Containers-DisposableClientVM" -All
```

Then run from the repository root:

```powershell
powershell -ExecutionPolicy Bypass -File .\sandbox\run-sandbox-test.ps1 -Launch
```

What it does:
1. Builds `target\release\lemmigrate.exe` (`--locked`).
2. Creates a synthetic user profile containing all 6 standard Migration Assistant folders (`Documents`, `Desktop`, `Pictures`, `Music`, `Videos`, `Downloads`) and captures `sample.lmg` (with `--no-wifi` so your real Wi-Fi passwords never leave your system).
3. Boots Windows Sandbox with `C:\LemmigrateTest\in` mapped **read-only** and runs `guest-verify.ps1` automatically on logon.
4. Inside the clean guest, `guest-verify.ps1` verifies:
   - `lemmigrate inspect` (instant header read without payload extraction)
   - `lemmigrate restore --dry-run` (SHA-256 verification with zero filesystem mutations)
   - `lemmigrate restore` (byte-identical SHA-256 check across all 6 profile folders + desktop wallpaper registry persistence)
   - Default anti-clobber protection and explicit `--overwrite`
5. Writes `sandbox\.run\shared_out\verification-report.txt` (`PASS` / `FAIL`) back to the host and exits `0` on `PASS`.

## Running in a regular VM (Hyper-V, VirtualBox, VMware)

If your Windows edition does not include Windows Sandbox:

```powershell
powershell -ExecutionPolicy Bypass -File .\sandbox\run-sandbox-test.ps1
```

Copy `sandbox\.run\shared_in` into your clean Windows VM (e.g. to `C:\LemmigrateTest\in`) and run:

```powershell
powershell -ExecutionPolicy Bypass -File C:\LemmigrateTest\in\guest-verify.ps1
```
