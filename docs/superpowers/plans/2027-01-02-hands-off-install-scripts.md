# Hands-Off Remote Install Scripts (Linux & Windows) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver inspectable, hands-off one-liner remote installers (`install.sh` for Linux `curl | bash` and `install.ps1` for Windows PowerShell `irm | iex`) attached directly to GitHub Releases, with SHA-256 verification, full Windows desktop integration, automated CI tests on Linux and Windows, and updated `README.md` instructions.

**Architecture:** Both scripts resolve the concrete release tag and expected SHA-256 directly from `SHA256SUMS.txt` (zero GitHub REST API calls) and verify the downloaded release artifact before modifying the host. `install.sh` becomes dual-mode so piped remote installs and existing local/tarball installs share one code path; `install.ps1` handles Windows download, graceful `WM_CLOSE` daemon shutdown, per-user install (`%LOCALAPPDATA%\Programs\swirl-wallpaper`), user `PATH` (`REG_EXPAND_SZ`-safe), Start Menu shortcut, Windows Installed Apps offline uninstaller, autostart (`HKCU\...\Run\SwirlWallpaper`), and immediate launch. `.github/workflows/release.yml` attaches both scripts to every GitHub Release, and `.github/workflows/ci.yml` verifies both on `ubuntu-latest` and `windows-latest`.

**Tech Stack:** Bash (`install.sh`), Windows PowerShell 5.1+ / PowerShell 7+ (`install.ps1`, `tools/tests/test_install_ps1.ps1`), Rust integration tests (`crates/swirl-linux/tests/cli_smoke.rs`), Python `unittest` (`tools/tests/test_install_scripts.py`), GitHub Actions YAML.

**Spec:** [docs/superpowers/specs/2027-01-02-hands-off-install-scripts-design.md](file:///home/moozek/Projekty/swirl-wallpaper__worktrees/fix-add-windows-install-script/docs/superpowers/specs/2027-01-02-hands-off-install-scripts-design.md)

## Global Constraints

- **Release URLs (exact):**
  - Linux: `curl -fsSL https://github.com/MooZeKMZK/knpimi-wallpapers/releases/latest/download/install.sh | bash`
  - Windows: `irm https://github.com/MooZeKMZK/knpimi-wallpapers/releases/latest/download/install.ps1 | iex`
  - Default base URL: `https://github.com/MooZeKMZK/knpimi-wallpapers` (overridable via `SWIRL_RELEASE_BASE_URL` env var for tests).
- **API-free tag-locked verification:** Never call `api.github.com`. Download `SHA256SUMS.txt`, extract `<expected_sha256>` and `<resolved_tag>` from the matching asset line, download `${BASE_URL}/releases/download/<resolved_tag>/<asset>`, and abort non-zero before touching the host if the SHA-256 digest does not match.
- **Tag validation regex:** `^[A-Za-z0-9._-]+$` (reject empty or unsafe version strings before constructing any URL).
- **Per-user install only (no `sudo` / admin elevation):**
  - Linux default prefix: `$HOME/.local`, config: `${XDG_CONFIG_HOME:-$HOME/.config}/swirl-wallpaper/config.toml`, systemd dir: `$HOME/.config/systemd/user`.
  - Windows default install dir: `%LOCALAPPDATA%\Programs\swirl-wallpaper`, binary: `swirl-wallpaper.exe`, offline uninstaller: `uninstall.ps1`, config: `%APPDATA%\swirl-wallpaper\config.toml`.
- **Windows daemon & registry contracts (must match `crates/swirl-windows`):**
  - Control window class: `SwirlWallpaperControlClass` (`WM_CLOSE = 0x0010` triggers clean exit + tray removal + static wallpaper restore).
  - Autostart registry value: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value name `SwirlWallpaper`, `REG_SZ` data `"<quoted_exe_path>"`.
  - Installed Apps registry key: `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\SwirlWallpaper`.
  - Start Menu shortcut: `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Swirl Wallpaper.lnk`.
- **PowerShell 5.1 & 7+ compatibility:** `install.ps1` and generated `uninstall.ps1` must run under stock Windows PowerShell 5.1 (`Set-StrictMode -Version Latest`, `$ErrorActionPreference = 'Stop'`, TLS 1.2 enabled, `Invoke-WebRequest -UseBasicParsing`, no PS 7-only operators such as `??`, `?:`, `-SkipHttpErrorCheck`, wrap collections with `@(...)` before `.Count`).
- **Config preservation:** Preserve `config.toml` across upgrades and default uninstalls on both OSes (`-Purge` on Windows opts into deleting config).
- **No host side effects in automated tests:** Passing custom `--systemd-dir` on Linux must skip real `systemctl --user` commands automatically; Windows tests use isolated temp directories and clean up all registry/PATH/shortcut state in `finally`.
- **No unrelated Rust crate modifications:** Do not modify Rust app binaries or embed `.ico` resources.

## Review Focus

1. **Piped execution with empty script path (`bash < install.sh` / `Invoke-Expression` of `install.ps1`):** `BASH_SOURCE[0]` and `$PSCommandPath`/`$PSScriptRoot` are empty when piped; scripts must not fail under `set -u` or `Set-StrictMode -Version Latest`, must enter remote mode cleanly, and `install.ps1` must still emit a valid offline `uninstall.ps1`. (Pinned in Task 1 & Task 2.)
2. **SHA-256 mismatch or missing asset entry in `SHA256SUMS.txt`:** Downloading a corrupted/tampered archive or executable must exit non-zero before modifying any existing binary, unit file, registry key, or `PATH`. (Pinned in Task 1 & Task 2.)
3. **Unexpanded `%VAR%` entries in Windows `HKCU:\Environment\Path` (`REG_EXPAND_SZ`):** Adding or removing `$InstallDir` must read via `RegistryValueOptions::DoNotExpandEnvironmentNames`, preserve existing `%VAR%` tokens unexpanded, deduplicate case-insensitively regardless of trailing backslashes, and leave unrelated entries intact. (Pinned in Task 2.)
4. **Paths containing spaces and repeated script runs in the same PowerShell session:** Spaces in `$PREFIX`/`$InstallDir` must stay properly quoted in `ExecStart`, `Run\SwirlWallpaper`, `UninstallString`, and Start Menu shortcuts; repeated `Add-Type` invocations in one PowerShell session must not fail with duplicate-type errors. (Pinned in Task 1 & Task 2.)
5. **Unsafe `--version` / `-Version` inputs and missing `systemctl --user` session on Linux:** Invalid tags (e.g. `../evil`, `v1; id`) must fail immediately before any HTTP request; on Linux environments without a reachable systemd user bus, default remote install must succeed cleanly with a clear manual-start message. (Pinned in Task 1 & Task 2.)

---

## File Structure

- **Modify `install.sh`** — Dual-mode Linux installer/uninstaller (auto-detects piped/remote vs local repo/tarball, fetches & verifies `SHA256SUMS.txt` + `.tar.gz`, hands-off `systemctl --user` activation/teardown on default `--systemd-dir`).
- **Modify `crates/swirl-linux/tests/cli_smoke.rs`** — Add integration tests covering `install.sh` piped remote install via `file://` mock release, space-in-prefix quoting, SHA-256 mismatch rejection, invalid `--version` rejection, and missing-`systemctl` graceful fallback (while preserving all existing tests).
- **Create `install.ps1`** — Windows PowerShell 5.1+ hands-off installer & uninstaller (remote `irm | iex` + local/override flags, `SHA256SUMS.txt` verification, graceful `WM_CLOSE` stop, per-user install, offline `uninstall.ps1` generation, `REG_EXPAND_SZ`-safe `PATH` + `WM_SETTINGCHANGE`, Start Menu shortcut, Installed Apps entry, `Run\SwirlWallpaper` autostart, immediate launch).
- **Create `tools/tests/test_install_ps1.ps1`** — End-to-end PowerShell 5.1 test runner for `windows-latest` CI (AST syntax parse, local `-BinaryPath` install/reinstall, `iex` in-memory execution, spaces in path + repeated session run, `REG_EXPAND_SZ` `PATH` preservation, mocked HTTP remote install + SHA-256 mismatch rejection + invalid `-Version` rejection, offline `uninstall.ps1` full cleanup).
- **Create `tools/tests/test_install_scripts.py`** — Cross-platform Python `unittest` suite validating `install.ps1` static PS 5.1 & contract invariants, `.github/workflows/release.yml`, `.github/workflows/ci.yml`, and `README.md` one-liner consistency locally and in CI.
- **Modify `.github/workflows/release.yml`** — Attach `install.sh` and `install.ps1` from tagged checkout to every GitHub Release and include them in `SHA256SUMS.txt`.
- **Modify `.github/workflows/ci.yml`** — Run `bash -n install.sh` in the `linux` job and execute `tools/tests/test_install_ps1.ps1` under Windows PowerShell 5.1 in the `windows` job.
- **Modify `README.md`** — Lead Linux and Windows Download sections with the `curl | bash` and PowerShell `irm | iex` one-liners, add uninstall instructions, keep manual GitHub Releases download fallback, and list `install.ps1` in Repository Layout.

---

### Task 1: Dual-Mode Hands-Off Linux Installer (`install.sh`)

**Files:**
- Modify: `install.sh`
- Test: `crates/swirl-linux/tests/cli_smoke.rs`

**Interfaces:**
- Consumes: `crates/swirl-linux/systemd/swirl-wallpaper.service`, `crates/swirl-linux/config.example.toml`, release tarball layout (`swirl-wallpaper`, `install.sh`, `swirl-wallpaper.service`, `config.example.toml`), `SHA256SUMS.txt` format (`<64-hex>  swirl-wallpaper-<tag>-linux-x86_64.tar.gz`).
- Produces: CLI contract for `install.sh`:
  - Existing flags unchanged: `--prefix <DIR>`, `--config-dir <DIR>`, `--systemd-dir <DIR>`, `--no-build`, `--uninstall`, `-h` / `--help`.
  - New flags: `--remote`, `--version <TAG>` (and `--version=<TAG>`), `--no-start`.
  - Env var override: `SWIRL_RELEASE_BASE_URL` (default `https://github.com/MooZeKMZK/knpimi-wallpapers`).
  - Automatic mode selection: remote when `--remote`/`--version` is set OR when `BASH_SOURCE[0]` is empty/unresolvable OR when neither local repo files (`Cargo.toml` + `crates/swirl-linux/systemd/swirl-wallpaper.service`) nor extracted tarball files (`swirl-wallpaper.service` + `config.example.toml`) exist next to the script.
  - Automatic systemd activation: runs `systemctl --user daemon-reload && systemctl --user enable swirl-wallpaper.service && systemctl --user restart swirl-wallpaper.service` on install (and `disable --now` + `daemon-reload` on `--uninstall`) only when `--no-start` is NOT passed AND `--systemd-dir` was NOT explicitly overridden AND `systemctl --user show-environment` succeeds.

- [ ] **Step 1: Write failing tests in `crates/swirl-linux/tests/cli_smoke.rs`**

Add three new integration tests to `crates/swirl-linux/tests/cli_smoke.rs` (using a helper that builds a mock release directory served over `file://<dir>` with `releases/latest/download/SHA256SUMS.txt` and `releases/download/v9.9.9/swirl-wallpaper-v9.9.9-linux-x86_64.tar.gz` built via `tar -czf` and `sha256sum`):

1. `test_install_sh_piped_stdin_remote_install_and_verify`:
   - Creates a mock release tree under `dir.path().join("mock-gh")` containing `releases/download/v9.9.9/swirl-wallpaper-v9.9.9-linux-x86_64.tar.gz` (packed with the built `bin()`, `install.sh`, `swirl-wallpaper.service`, `config.example.toml`), `releases/download/v9.9.9/SHA256SUMS.txt`, and `releases/latest/download/SHA256SUMS.txt`.
   - Pipes `install.sh` directly to `bash -s -- --prefix "<tmp>/my prefix" --config-dir "<tmp>/cfg" --systemd-dir "<tmp>/sysd"` via `Stdio::piped()` with `SWIRL_RELEASE_BASE_URL=file://<mock-gh>` (testing piped stdin, empty `BASH_SOURCE[0]`, spaces in `--prefix`, and automatic remote detection).
   - Asserts exit 0, `<tmp>/my prefix/bin/swirl-wallpaper` exists and runs `--help`, `swirl-wallpaper.service` contains quoted `ExecStart="<tmp>/my prefix/bin/swirl-wallpaper"`, and `config.toml` exists.
   - Re-runs piped `bash -s -- --uninstall --prefix ... --config-dir ... --systemd-dir ...` (with NO network / broken `SWIRL_RELEASE_BASE_URL=file:///nonexistent`) and asserts exit 0, binary & unit removed, `config.toml` preserved (verifying `--uninstall` never tries to download).

2. `test_install_sh_remote_rejects_checksum_mismatch_without_touching_existing`:
   - Pre-populates `<prefix>/bin/swirl-wallpaper` with sentinel content `b"existing-binary"`.
   - Creates a mock release where `SHA256SUMS.txt` contains a wrong 64-hex hash (`0000...0000`) for `swirl-wallpaper-v9.9.9-linux-x86_64.tar.gz`.
   - Runs `install.sh --remote --prefix ... --config-dir ... --systemd-dir ...` with `SWIRL_RELEASE_BASE_URL=file://<mock-gh>`.
   - Asserts non-zero exit, stderr mentions `checksum` / `SHA-256`, and `<prefix>/bin/swirl-wallpaper` still equals `b"existing-binary"`.

3. `test_install_sh_remote_rejects_invalid_version_and_handles_missing_systemctl`:
   - Runs `install.sh --version "../evil"` and `install.sh --version "v1;id"` and asserts non-zero exit with stderr mentioning `invalid` version before any download.
   - Runs piped remote install with default `--systemd-dir` (overriding `HOME` and `XDG_CONFIG_HOME` to temp dirs and `XDG_RUNTIME_DIR` to an empty dir so `systemctl --user` is unavailable) with `SWIRL_RELEASE_BASE_URL=file://<mock-gh>` and asserts exit 0, binary/unit/config installed under fake `$HOME`, and stdout/stderr contains manual `systemctl --user` guidance without failing; then runs `--uninstall` in the same fake `$HOME` / unavailable-systemd environment and asserts exit 0 with binary and unit removed and `config.toml` preserved.

- [ ] **Step 2: Run the new tests to verify they fail**

Run: `cargo test -p swirl-linux --test cli_smoke test_install_sh_ -- --nocapture`
Expected: Existing `test_install_sh_install_reinstall_and_uninstall_preserves_config` and `test_install_sh_supports_extracted_release_tarball_layout` PASS; the 3 new tests FAIL (unknown option `--remote` / `--version` and piped stdin failing with unbound `BASH_SOURCE[0]` or missing template).

- [ ] **Step 3: Implement dual-mode hands-off support in `install.sh`**

Update `install.sh` cleanly while keeping `set -euo pipefail`:
- Safe script path detection: `SCRIPT_PATH="${BASH_SOURCE[0]:-}"`; set `SCRIPT_DIR` only when `[[ -n "${SCRIPT_PATH}" && -f "${SCRIPT_PATH}" ]]` (otherwise `SCRIPT_DIR=""`).
- Centralized `EXIT` trap (`cleanup()`) removing `${TMP_SERVICE:-}` and `${TMP_REMOTE_DIR:-}` so temp resources never leak.
- Parse new flags `--remote`, `--version <TAG>` / `--version=<TAG>`, `--no-start`, and track `SYSTEMD_DIR_CUSTOM=1` whenever `--systemd-dir` is passed.
- Validate `--version` against `^[A-Za-z0-9._-]+$` when non-empty.
- Handle `--uninstall` BEFORE mode detection / remote download:
  - If `NO_START=0 && SYSTEMD_DIR_CUSTOM=0` and `systemctl --user show-environment >/dev/null 2>&1`, run `systemctl --user disable --now swirl-wallpaper.service >/dev/null 2>&1 || true`, remove binary and service file, then run `systemctl --user daemon-reload >/dev/null 2>&1 || true`.
  - Otherwise remove binary and service file, preserve `config.toml`, and print the existing manual disable hint.
- Auto-detect `REMOTE_MODE`:
  - `1` if `--remote` or `--version` was set, OR if `SCRIPT_DIR` is empty, OR if neither repo layout (`${SCRIPT_DIR}/Cargo.toml` + `${SCRIPT_DIR}/crates/swirl-linux/systemd/swirl-wallpaper.service`) nor extracted tarball layout (`${SCRIPT_DIR}/swirl-wallpaper.service` + `${SCRIPT_DIR}/config.example.toml`) exists.
- Implement `download_file <url> <dest>` using `curl -fsSL -o` (fallback `wget -qO`) and `compute_sha256 <file>` using `sha256sum` (fallback `shasum -a 256`).
- In remote mode:
  - Validate `uname -s == Linux` and `uname -m == x86_64` (allow `amd64`).
  - Use `BASE_URL="${SWIRL_RELEASE_BASE_URL:-https://github.com/MooZeKMZK/knpimi-wallpapers}"` (strip trailing `/`).
  - Download `SHA256SUMS.txt` from `${BASE_URL}/releases/latest/download/SHA256SUMS.txt` (or `${BASE_URL}/releases/download/${VERSION}/SHA256SUMS.txt` when `--version` is set).
  - Normalize `\r` and match `swirl-wallpaper-<tag>-linux-x86_64.tar.gz` (when `--version` is pinned, require exact `swirl-wallpaper-${VERSION}-linux-x86_64.tar.gz`), extracting `EXPECTED_SHA`, `ASSET_NAME`, and `RESOLVED_TAG`. Fail clearly if missing.
  - Download `${BASE_URL}/releases/download/${RESOLVED_TAG}/${ASSET_NAME}` into `${TMP_REMOTE_DIR}/${ASSET_NAME}`, verify `ACTUAL_SHA == EXPECTED_SHA` (case-insensitive lowercase comparison; abort non-zero with clear SHA-256 mismatch error before touching target files).
  - Extract into `${TMP_REMOTE_DIR}/extract` via `tar -xzf`, point `BIN_SRC`, `SERVICE_SRC`, and `EXAMPLE_CFG` to the extracted files.
- After installing binary, systemd unit (quoting `ExecStart` if path has whitespace), and default `config.toml` (preserving existing):
  - If `NO_START=0 && SYSTEMD_DIR_CUSTOM=0`: check `command -v systemctl >/dev/null 2>&1 && systemctl --user show-environment >/dev/null 2>&1`. If available, run `systemctl --user daemon-reload`, `systemctl --user enable swirl-wallpaper.service`, and `systemctl --user restart swirl-wallpaper.service`, reporting that the wallpaper is enabled and running. If unavailable, warn cleanly and print the `systemctl --user` commands.
  - Always print the PATH hint if `${BIN_DIR}` is not in `$PATH`, plus `swirl-wallpaper set`, `swirl-wallpaper show`, and `swirl-wallpaper settings` usage lines.

- [ ] **Step 4: Run syntax check and full `cli_smoke` test suite**

Run: `bash -n install.sh && cargo test -p swirl-linux --test cli_smoke -- --nocapture`
Expected: `bash -n` exits 0; all `cli_smoke` tests (existing + 3 new) PASS.

- [ ] **Step 5: Commit Task 1**

```bash
git add docs/superpowers/specs/2027-01-02-hands-off-install-scripts-design.md docs/superpowers/plans/2027-01-02-hands-off-install-scripts.md install.sh crates/swirl-linux/tests/cli_smoke.rs
git commit -m "feat(linux): make install.sh dual-mode remote and hands-off"
```

---

### Task 2: Windows PowerShell Hands-Off Installer (`install.ps1`) & Test Suites

**Files:**
- Create: `install.ps1`
- Create: `tools/tests/test_install_ps1.ps1`
- Create: `tools/tests/test_install_scripts.py`

**Interfaces:**
- Consumes: Windows daemon binary (`swirl-wallpaper-<tag>-windows-x86_64.exe` from GitHub Releases or local `-BinaryPath`), `SHA256SUMS.txt` format (`<64-hex>  swirl-wallpaper-<tag>-windows-x86_64.exe`), Win32 control window class `SwirlWallpaperControlClass` (`WM_CLOSE = 0x0010`), `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\SwirlWallpaper`, `%APPDATA%\swirl-wallpaper\config.toml`.
- Produces:
  - Root `install.ps1` with `param(...)`:
    - `[string]$Version = ''`
    - `[string]$InstallDir = ''` (defaults to `Join-Path $env:LOCALAPPDATA 'Programs\swirl-wallpaper'`)
    - `[string]$BinaryPath = ''`
    - `[switch]$NoStart`
    - `[switch]$NoAutostart`
    - `[switch]$NoPath`
    - `[switch]$NoShortcut`
    - `[switch]$NoUninstallEntry`
    - `[switch]$Uninstall`
    - `[switch]$Purge`
    - Honors `[Environment]::GetEnvironmentVariable('SWIRL_RELEASE_BASE_URL')` (default `https://github.com/MooZeKMZK/knpimi-wallpapers`).
  - Generated offline `$InstallDir\uninstall.ps1` (supports optional `-Purge` switch).
  - PowerShell test runner `tools/tests/test_install_ps1.ps1` accepting `-BinaryPath <path>` (invoked in Task 3 by `ci.yml` on `windows-latest`).
  - Python static/contract test module `tools/tests/test_install_scripts.py` (auto-discovered by `python3 -m unittest discover -s tools/tests -v`).

- [ ] **Step 1: Write failing static/contract tests in `tools/tests/test_install_scripts.py`**

Create `tools/tests/test_install_scripts.py` with `TestInstallPs1Contracts(unittest.TestCase)`:
- `test_install_ps1_exists_and_uses_ps51_safe_syntax`: asserts `install.ps1` exists at repo root, enables TLS 1.2 (`SecurityProtocolType]::Tls12`), sets `Set-StrictMode -Version Latest`, uses `-UseBasicParsing`, guards `Add-Type` against duplicate loads (`-as [type]`), and contains NO PowerShell 7-only constructs (`??`, `??=`, `-SkipHttpErrorCheck`).
- `test_install_ps1_matches_windows_daemon_contracts`: asserts `install.ps1` contains:
  - all 10 parameter names (`$Version`, `$InstallDir`, `$BinaryPath`, `$NoStart`, `$NoAutostart`, `$NoPath`, `$NoShortcut`, `$NoUninstallEntry`, `$Uninstall`, `$Purge`)
  - exact control window class `SwirlWallpaperControlClass` and `WM_CLOSE` (`0x0010`)
  - exact Run registry path `Software\Microsoft\Windows\CurrentVersion\Run` and value name `SwirlWallpaper`
  - exact Uninstall registry path `Software\Microsoft\Windows\CurrentVersion\Uninstall\SwirlWallpaper`
  - `DoNotExpandEnvironmentNames` and `WM_SETTINGCHANGE` (`0x001A`)
  - `SHA256SUMS.txt` and `Get-FileHash` (`SHA256`) and `SWIRL_RELEASE_BASE_URL`
  - Start Menu shortcut name `Swirl Wallpaper.lnk` and offline `uninstall.ps1` generation with `Set-Location` away from `$InstallDir` before removal
  - no calls to `api.github.com`
- `test_install_ps1_test_runner_exists`: asserts `tools/tests/test_install_ps1.ps1` exists and exercises AST parse, `Invoke-Expression` in-memory install, `DoNotExpandEnvironmentNames` `REG_EXPAND_SZ` test, spaces-in-path + repeated-session test, SHA-256 mismatch rejection, invalid `-Version` rejection, and offline `uninstall.ps1` verification.

- [ ] **Step 2: Run Python test suite to verify it fails**

Run: `python3 -m unittest tools/tests/test_install_scripts.py -v`
Expected: FAIL (`install.ps1` and `tools/tests/test_install_ps1.ps1` do not exist yet).

- [ ] **Step 3: Implement `install.ps1` at repo root**

Implement `install.ps1` cleanly for Windows PowerShell 5.1+ and PowerShell 7+:
- Top-level `param(...)` with the 10 documented switches/strings; `Set-StrictMode -Version Latest`; `$ErrorActionPreference = 'Stop'`; `$ProgressPreference = 'SilentlyContinue'`.
- Helper functions:
  - `Initialize-SwirlNativeMethods`: guards `Add-Type` with `if (-not ('SwirlWallpaper.NativeMethods' -as [type]))` defining `FindWindowW`, `GetWindowThreadProcessId`, `PostMessageW`, `SendMessageTimeoutW` (`user32.dll`).
  - `Stop-SwirlWallpaperDaemon([string]$TargetExePath)`: calls `FindWindowW('SwirlWallpaperControlClass', $null)`; if non-zero, retrieves PID via `GetWindowThreadProcessId` and posts `WM_CLOSE` (`0x0010`); waits up to 3000 ms (polling every 100 ms) for that PID AND any process whose `Path` matches `$TargetExePath` to exit; falls back to `Stop-Process -Force` only for processes still alive after timeout.
  - `Update-UserPath([string]$Dir, [bool]$Add)`: opens `HKCU:\Environment` via `[Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)`, reads raw unexpanded `Path` using `GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)` and existing `RegistryValueKind` (defaulting to `ExpandString`), splits on `;`, filters empty segments, normalizes trailing `\` for case-insensitive comparison, adds or removes `$Dir` without altering or expanding any other segment, writes back with `ExpandString` (or `String` if originally `String` and no `%` tokens, actually `ExpandString` is standard and safe for `HKCU\Environment\Path`), updates `$env:PATH` in the current process, and broadcasts `WM_SETTINGCHANGE` (`0x001A`) with `"Environment"` via `SendMessageTimeoutW(HWND_BROADCAST, 0x001A, 0, "Environment", SMTO_ABORTIFHUNG, 2000, out _)`.
  - `Resolve-AndDownloadRelease([string]$BaseUrl, [string]$RequestedVersion, [string]$TempDir)`: enables TLS 1.2 (`[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12`), validates `$RequestedVersion` against `^[A-Za-z0-9._-]+$` when non-empty, fetches `SHA256SUMS.txt` via `Invoke-WebRequest -UseBasicParsing`, splits lines on `\r?\n`, matches `^([0-9a-fA-F]{64})\s+\*?swirl-wallpaper-([A-Za-z0-9._-]+)-windows-x86_64\.exe$` (requiring exact tag when `$RequestedVersion` is set), downloads `${BaseUrl}/releases/download/${resolvedTag}/${assetName}` into `$TempDir`, verifies `(Get-FileHash -Path $downloadedExe -Algorithm SHA256).Hash.ToLowerInvariant() -eq $expectedSha.ToLowerInvariant()`, and returns `@{ ExePath = ...; Tag = $resolvedTag }`.
  - `Write-UninstallScript([string]$InstallDirPath, [string]$ShortcutPath)`: writes a self-contained `$InstallDirPath\uninstall.ps1` (UTF-8 without BOM via `[IO.File]::WriteAllText` or `Set-Content -Encoding UTF8`) containing `param([switch]$Purge)`, `Set-StrictMode -Version Latest`, the guarded `SwirlWallpaper.NativeMethods` P/Invoke block, graceful `WM_CLOSE` daemon stop, removal of `HKCU:\Software\Microsoft\Windows\CurrentVersion\Run\SwirlWallpaper` (if matching or present), removal of `HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SwirlWallpaper`, removal of `$ShortcutPath`, `DoNotExpandEnvironmentNames`-safe removal of `$InstallDirPath` from `HKCU:\Environment\Path` + `WM_SETTINGCHANGE`, `Set-Location $env:TEMP`, `Remove-Item -LiteralPath $InstallDirPath -Recurse -Force`, and config preservation notice (deleting `%APPDATA%\swirl-wallpaper\config.toml` only when `-Purge` is set). Escape interpolated single quotes with `-replace "'", "''"`.
  - `Invoke-SwirlUninstall`: runs the same cleanup logic directly (used by `install.ps1 -Uninstall`), without needing any network calls.
- Main install path:
  - Resolve default `$InstallDir` to `Join-Path $env:LOCALAPPDATA 'Programs\swirl-wallpaper'`, `$ShortcutPath` to `Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Swirl Wallpaper.lnk'`.
  - If `$Uninstall`, call `Invoke-SwirlUninstall` and return.
  - Check `[Environment]::Is64BitOperatingSystem` (throw clear error if false).
  - Create unique temp dir under `$env:TEMP` wrapped in `try { ... } finally { Remove-Item ... }` for remote download; if `-BinaryPath` is provided, verify it exists and use it directly (tag = `'local'` unless `-Version` provided).
  - Stop running daemon (`Stop-SwirlWallpaperDaemon $ExeDest`).
  - Create `$InstallDir`, copy binary to `$ExeDest = Join-Path $InstallDir 'swirl-wallpaper.exe'`, generate `$UninstallScript = Join-Path $InstallDir 'uninstall.ps1'`.
  - Unless `-NoPath`: `Update-UserPath $InstallDir $true`.
  - Unless `-NoShortcut`: create `$ShortcutPath` via `(New-Object -ComObject WScript.Shell).CreateShortcut($ShortcutPath)` (`TargetPath = $ExeDest`, `WorkingDirectory = $InstallDir`, `Description = 'KNPiMI Swirl Animated Wallpaper'`).
  - Unless `-NoUninstallEntry`: create `HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SwirlWallpaper` with `DisplayName = 'Swirl Wallpaper'`, `DisplayVersion = ($resolvedTag -replace '^v', '')`, `Publisher = 'KNPiMI'`, `InstallLocation = $InstallDir`, `DisplayIcon = $ExeDest`, `UninstallString = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$UninstallScript`""`, `NoModify = 1` (DWord), `NoRepair = 1` (DWord), `EstimatedSize = [int][Math]::Ceiling((Get-Item $ExeDest).Length / 1KB)` (DWord).
  - Unless `-NoAutostart`: set `HKCU:\Software\Microsoft\Windows\CurrentVersion\Run` value `SwirlWallpaper` to "`"$ExeDest`""` (String).
  - Unless `-NoStart`: `Start-Process -FilePath $ExeDest -WorkingDirectory $InstallDir`.
  - Print concise summary (installed path, version, CLI examples `swirl-wallpaper settings` / `swirl-wallpaper set`, tray note, and uninstall note).

- [ ] **Step 4: Implement Windows PowerShell test runner `tools/tests/test_install_ps1.ps1`**

Create `tools/tests/test_install_ps1.ps1` accepting `[Parameter(Mandatory=$true)][string]$BinaryPath` (designed to run under `powershell.exe` 5.1 on `windows-latest` CI, restoring any touched `HKCU` values in `try/finally`):
- **Case 1 (AST syntax parse):** Parse `install.ps1` with `[System.Management.Automation.Language.Parser]::ParseFile(...)` and assert `$parseErrors.Count -eq 0`.
- **Case 2 (Local install into path with spaces + `REG_EXPAND_SZ` preservation + config preservation + repeated session run):**
  - Save original `HKCU:\Environment\Path` (raw unexpanded + kind), `Run\SwirlWallpaper`, `Uninstall\SwirlWallpaper`, and `%APPDATA%\swirl-wallpaper\config.toml` (if any) so `finally` restores exact prior state.
  - Seed a sentinel `%SWIRL_TEST_VAR%\bin` into `HKCU:\Environment\Path` (`ExpandString`) and a custom `%APPDATA%\swirl-wallpaper\config.toml`.
  - Run `& $InstallScript -BinaryPath $BinaryPath -InstallDir "$tmp\Swirl Test Dir" -NoStart`.
  - Assert `swirl-wallpaper.exe` exists and runs `show` cleanly, `uninstall.ps1` exists and parses with 0 AST errors, raw `HKCU:\Environment\Path` STILL contains literal `%SWIRL_TEST_VAR%\bin` (unexpanded!) AND `$tmp\Swirl Test Dir` (exactly once), Start Menu `Swirl Wallpaper.lnk` exists, `Uninstall\SwirlWallpaper` points to `"$tmp\Swirl Test Dir\uninstall.ps1"`, `Run\SwirlWallpaper` equals `"$tmp\Swirl Test Dir\swirl-wallpaper.exe"`, and custom `config.toml` is untouched.
  - Re-run `& $InstallScript -BinaryPath $BinaryPath -InstallDir "$tmp\Swirl Test Dir" -NoStart` in the **same PowerShell session** (verifies no `Add-Type` collision, no duplicate `PATH` entry, and config preserved).
  - Run the generated offline `& "$tmp\Swirl Test Dir\uninstall.ps1"` and assert `$tmp\Swirl Test Dir` is deleted, `Run\SwirlWallpaper` removed, `Uninstall\SwirlWallpaper` removed, Start Menu `.lnk` removed, `$tmp\Swirl Test Dir` removed from `HKCU:\Environment\Path` while literal `%SWIRL_TEST_VAR%\bin` remains intact, and custom `config.toml` is preserved.
- **Case 3 (Mocked remote HTTP install via `iex`, SHA-256 verification, SHA-256 mismatch rejection, invalid `-Version` rejection):**
  - Spin up a background local HTTP server (via `python3 -m http.server` or PowerShell `HttpListener` on `127.0.0.1:<free_port>`) serving `releases/latest/download/SHA256SUMS.txt` and `releases/download/v9.9.9/swirl-wallpaper-v9.9.9-windows-x86_64.exe` (copied from `$BinaryPath`).
  - Test invalid `-Version "../evil"` fails cleanly.
  - Test tampered `SHA256SUMS.txt` (wrong hash) fails non-zero without overwriting an existing sentinel file in a test install dir.
  - Test in-memory execution (`& ([scriptblock]::Create((Get-Content -Raw $InstallScript))) -InstallDir "$tmp\Remote Dir" -NoStart` with `$env:SWIRL_RELEASE_BASE_URL = "http://127.0.0.1:$port"`) succeeds, verifies SHA-256, emits valid `uninstall.ps1`, and cleans up via `uninstall.ps1`.

- [ ] **Step 5: Run Python tests to verify Task 2 passes locally**

Run: `python3 -m unittest discover -s tools/tests -v`
Expected: PASS (all existing `test_build_atlas.py`, `test_emit_shaders.py`, and new `test_install_scripts.py` tests pass).

- [ ] **Step 6: Commit Task 2**

```bash
git add install.ps1 tools/tests/test_install_ps1.ps1 tools/tests/test_install_scripts.py
git commit -m "feat(windows): add hands-off PowerShell install script and tests"
```

---

### Task 3: Release & CI Workflows (`.github/workflows/release.yml`, `.github/workflows/ci.yml`)

**Files:**
- Modify: `.github/workflows/release.yml:277-318`
- Modify: `.github/workflows/ci.yml:40-80`
- Test: `tools/tests/test_install_scripts.py`

**Interfaces:**
- Consumes: root `install.sh`, root `install.ps1`, `tools/tests/test_install_ps1.ps1`.
- Produces:
  - GitHub Release assets published by `release.yml`:
    - `swirl-wallpaper-${RELEASE_TAG}-linux-x86_64.tar.gz`
    - `swirl-wallpaper-${RELEASE_TAG}-windows-x86_64.exe`
    - `swirl-wallpaper-${RELEASE_TAG}-android15-arm64.apk`
    - `install.sh`
    - `install.ps1`
    - `SHA256SUMS.txt` (containing SHA-256 digests for all 5 files above).
  - CI checks in `ci.yml`:
    - `linux` job runs `bash -n install.sh`.
    - `windows` job runs `powershell.exe -NoProfile -ExecutionPolicy Bypass -File tools/tests/test_install_ps1.ps1 -BinaryPath target/release/swirl-wallpaper-win.exe`.

- [ ] **Step 1: Add failing workflow contract tests in `tools/tests/test_install_scripts.py`**

Add `TestWorkflowContracts(unittest.TestCase)` to `tools/tests/test_install_scripts.py`:
- `test_release_workflow_attaches_install_scripts_and_hashes_them`: parses/inspects `.github/workflows/release.yml` and asserts the `release` job checks out the repo, copies `install.sh` and `install.ps1` into `dist/`, hashes both in `SHA256SUMS.txt`, and lists `dist/install.sh` and `dist/install.ps1` in `softprops/action-gh-release@v2` `files:`.
- `test_ci_workflow_verifies_linux_and_windows_install_scripts`: asserts `.github/workflows/ci.yml` runs `bash -n install.sh` in the `linux` job and invokes `tools/tests/test_install_ps1.ps1` with `powershell.exe` in the `windows` job.

- [ ] **Step 2: Run Python tests to verify the new workflow tests fail**

Run: `python3 -m unittest tools/tests/test_install_scripts.py -v`
Expected: FAIL on both new `TestWorkflowContracts` tests.

- [ ] **Step 3: Update `.github/workflows/release.yml` and `.github/workflows/ci.yml`**

- In `.github/workflows/release.yml` (`release` job):
  - Add `- name: Checkout repository` (`uses: actions/checkout@v7`) **before** `Download build artifacts` (so checkout does not wipe `dist/`).
  - After `Download build artifacts`, stage `install.sh` (`install -Dm755 install.sh dist/install.sh`) and `install.ps1` (`install -Dm644 install.ps1 dist/install.ps1`).
  - Update `Generate SHA256SUMS.txt` to assert `install.sh` and `install.ps1` exist in `dist` and include them in `sha256sum "${LINUX_ASSET}" "${WINDOWS_ASSET}" "${ANDROID_ASSET}" install.sh install.ps1 > SHA256SUMS.txt`.
  - Add `dist/install.sh` and `dist/install.ps1` to `softprops/action-gh-release@v2` `files:`.
- In `.github/workflows/ci.yml`:
  - In `linux` job: add `- name: Validate install.sh syntax` running `bash -n install.sh`.
  - In `windows` job (after `Build swirl-windows release binary`): add `- name: Test Windows PowerShell installer (Windows PowerShell 5.1)` with `shell: cmd` (or `powershell`) invoking `powershell.exe -NoProfile -ExecutionPolicy Bypass -File tools/tests/test_install_ps1.ps1 -BinaryPath target/release/swirl-wallpaper-win.exe`.

- [ ] **Step 4: Run Python tests to verify Task 3 passes**

Run: `python3 -m unittest discover -s tools/tests -v`
Expected: PASS.

- [ ] **Step 5: Commit Task 3**

```bash
git add .github/workflows/release.yml .github/workflows/ci.yml tools/tests/test_install_scripts.py
git commit -m "ci: attach install scripts to releases and test install.ps1 on Windows"
```

---

### Task 4: Update `README.md` & Full Verification Pass

**Files:**
- Modify: `README.md:1-50`, `README.md:180-235`
- Test: `tools/tests/test_install_scripts.py`

**Interfaces:**
- Consumes: Final one-liner URLs (`https://github.com/MooZeKMZK/knpimi-wallpapers/releases/latest/download/install.sh`, `https://github.com/MooZeKMZK/knpimi-wallpapers/releases/latest/download/install.ps1`), uninstall commands, `install.ps1` at repo root.
- Produces: Updated user-facing install/uninstall documentation in `README.md`.

- [ ] **Step 1: Add failing documentation contract test in `tools/tests/test_install_scripts.py`**

Add `TestReadmeInstallDocs(unittest.TestCase)` to `tools/tests/test_install_scripts.py`:
- `test_readme_documents_linux_and_windows_one_liners_and_uninstall`: asserts `README.md` contains the exact Linux one-liner (`curl -fsSL https://github.com/MooZeKMZK/knpimi-wallpapers/releases/latest/download/install.sh | bash`), the exact Windows one-liner (`irm https://github.com/MooZeKMZK/knpimi-wallpapers/releases/latest/download/install.ps1 | iex`), Linux uninstall instruction (`--uninstall`), Windows uninstall guidance (`Installed Apps` / `uninstall.ps1`), and lists `install.ps1` in Repository Layout.

- [ ] **Step 2: Run Python test to verify it fails**

Run: `python3 -m unittest tools/tests/test_install_scripts.py -v`
Expected: FAIL on `test_readme_documents_linux_and_windows_one_liners_and_uninstall`.

- [ ] **Step 3: Update `README.md`**

- Under `## Download (Single Link for KNPiMI Peers)`:
  - Update asset note to mention `install.sh` and `install.ps1` alongside the `.tar.gz`, `.exe`, `.apk`, and `SHA256SUMS.txt`.
  - **Linux (`x86_64`)**: lead with the hands-off `curl -fsSL https://github.com/MooZeKMZK/knpimi-wallpapers/releases/latest/download/install.sh | bash` one-liner (notes SHA-256 verification, automatic systemd enable/start, config preserved on upgrade), keep `swirl-wallpaper settings/set/show` customization lines, add one-liner uninstall (`curl -fsSL https://github.com/MooZeKMZK/knpimi-wallpapers/releases/latest/download/install.sh | bash -s -- --uninstall`), and keep a brief note that manual `.tar.gz` extraction (`./install.sh --no-build`) still works.
  - **Windows (`x86_64`)**: lead with the hands-off PowerShell `irm https://github.com/MooZeKMZK/knpimi-wallpapers/releases/latest/download/install.ps1 | iex` one-liner (notes SHA-256 verification, installs to `%LOCALAPPDATA%\Programs\swirl-wallpaper`, adds `swirl-wallpaper` to `PATH`, creates Start Menu shortcut & Installed Apps entry, enables **Start with Windows**, and launches immediately), show clean CLI commands (`swirl-wallpaper settings`, `swirl-wallpaper set ...`, `swirl-wallpaper show`), document uninstall (Windows Settings → **Installed Apps** → **Swirl Wallpaper** or `%LOCALAPPDATA%\Programs\swirl-wallpaper\uninstall.ps1`), and mention the standalone portable `.exe` remains available on GitHub Releases as a manual fallback.
- Under `## Windows Native Runner`: note that local source builds can also be installed via `.\install.ps1 -BinaryPath target\release\swirl-wallpaper-win.exe`.
- Under `## Repository Layout & Verification`: add `install.ps1` entry next to `install.sh`.

- [ ] **Step 4: Run complete local verification suite**

Run:
```bash
bash -n install.sh && \
python3 -m unittest discover -s tools/tests -v && \
LIBGL_ALWAYS_SOFTWARE=1 cargo test --workspace && \
cargo clippy --workspace --all-targets -- -D warnings
```
Expected: All syntax checks, Python tests, Rust workspace tests (including `cli_smoke` and `parity_render`), and Clippy checks PASS with 0 warnings/errors.

- [ ] **Step 5: Commit Task 4**

```bash
git add README.md tools/tests/test_install_scripts.py
git commit -m "docs: document hands-off Linux and Windows one-liner installers"
```
