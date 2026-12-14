# Publishing Lemmigrate to `microsoft/winget-pkgs`

Once a GitHub Release (`v0.3.0` or `v1.0.0`) finishes building via [`.github/workflows/release.yml`](../../.github/workflows/release.yml):

1. Download `SHA256SUMS.txt` from the GitHub Release assets.
2. Generate the versioned `winget-pkgs` folder:
   ```powershell
   powershell -ExecutionPolicy Bypass -File .\packaging\winget\update-manifest.ps1 `
     -Version 0.3.0 `
     -Sha256SumsPath .\SHA256SUMS.txt
   ```
3. Validate the generated manifests with Windows Package Manager:
   ```powershell
   winget validate --manifest .\packaging\winget\dist\manifests\z\Zizarinr\Lemmigrate\0.3.0
   ```
4. Open a Pull Request copying `manifests/z/Zizarinr/Lemmigrate/<Version>/` into a fork of [`microsoft/winget-pkgs`](https://github.com/microsoft/winget-pkgs) (or run `wingetcreate submit`). Once merged, any Windows user can install Lemmigrate with:
   ```powershell
   winget install Zizarinr.Lemmigrate
   ```
