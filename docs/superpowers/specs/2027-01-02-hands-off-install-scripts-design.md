# Hands-Off Remote Install Scripts (Linux & Windows) — Design

## Intent & Why

Make installing **Swirl Wallpaper** on **Windows** and **Linux** feel safer, cleaner, and completely hands-off for KNPiMI club peers by replacing "download a raw `.exe` (or manually unpack a tarball)" with inspectable one-liner install scripts hosted directly on GitHub Releases:

```bash
# Linux
curl -fsSL https://github.com/MooZeKMZK/knpimi-wallpapers/releases/latest/download/install.sh | bash
```

```powershell
# Windows (PowerShell)
irm https://github.com/MooZeKMZK/knpimi-wallpapers/releases/latest/download/install.ps1 | iex
```

Downloading a bare unsigned `.exe` directly in a browser feels sketchy to peers, triggers browser download blocks and Windows SmartScreen Mark-of-the-Web warnings, leaves the executable sitting in `Downloads` (where moving/deleting it breaks **Start with Windows**), and gives users no `PATH` entry, Start Menu shortcut, or standard uninstall flow. Meanwhile, Linux peers currently have to manually download a tarball, extract it, run `./install.sh --no-build`, and manually invoke `systemctl --user`.

Providing version-locked remote install scripts that verify `SHA256SUMS.txt` before installing — and then automatically configure autostart and launch the wallpaper — gives both desktop platforms a single paste-and-go experience while keeping every step transparent and auditable.

---

## Goals, Non-Goals & Anti-Goals

### Goals
- **One-liner hands-off install on Linux and Windows:** Pasting the `curl | bash` or PowerShell `irm | iex` command downloads the matching release asset, verifies its SHA-256 against `SHA256SUMS.txt`, installs per-user (no `sudo` / admin elevation), enables autostart, and starts the animated wallpaper immediately.
- **Full Windows desktop integration (`install.ps1`):**
  - Installs to `%LOCALAPPDATA%\Programs\swirl-wallpaper\swirl-wallpaper.exe` (stable path outside `Downloads`, canonical binary name).
  - Adds the install directory to user `PATH` (without expanding unrelated `%VAR%` entries) and broadcasts `WM_SETTINGCHANGE` so `swirl-wallpaper set/show/settings` works in new terminals immediately (plus updates current session `$env:PATH`).
  - Creates a Start Menu shortcut (`Swirl Wallpaper`) that launches the wallpaper if stopped or opens the Settings window if already running (matching existing `swirl-windows` single-instance behavior).
  - Registers an entry in Windows **Installed Apps** (`HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\SwirlWallpaper`) wired to a locally saved `uninstall.ps1`, so peers can uninstall through Windows Settings without needing internet access.
  - Enables **Start with Windows** via the exact registry value (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run\SwirlWallpaper`) read by `crates/swirl-windows/src/startup.rs`, keeping the tray/Settings toggle in sync.
- **Seamless upgrades & safe uninstall on both OSes:**
  - Stops any running wallpaper daemon gracefully before replacing the binary (on Windows: sends `WM_CLOSE` to `SwirlWallpaperControlClass` so the tray icon cleans up and the static desktop wallpaper restores cleanly, falling back to process termination only if stuck; on Linux: `systemctl --user restart swirl-wallpaper.service` after replacing the binary).
  - Preserves user `config.toml` across upgrades and uninstalls (`~/.config/swirl-wallpaper/config.toml` on Linux, `%APPDATA%\swirl-wallpaper\config.toml` on Windows).
- **Zero GitHub REST API rate-limit exposure:** Resolve the concrete release tag without calling `api.github.com` (avoiding the 60 req/hr unauthenticated limit on shared university/club NAT IPs).
- **Full backward compatibility for Linux local/source/tarball workflows:** Existing `./install.sh`, `./install.sh --no-build`, `--prefix`, `--config-dir`, `--systemd-dir`, `--uninstall`, and all existing tests in `crates/swirl-linux/tests/cli_smoke.rs` keep working unchanged.
- **Release-coupled distribution & CI verification:** `.github/workflows/release.yml` attaches `install.sh` and `install.ps1` directly to every GitHub Release; `.github/workflows/ci.yml` tests both scripts (including Windows PowerShell install/reinstall/uninstall on `windows-latest` and Linux local + mocked-remote SHA-256 verification on `ubuntu-latest`).

### Non-Goals
- Changing Android installation (Android 15+ stays a direct APK download from GitHub Releases).
- Custom short domains, GitHub Pages hosting, or third-party URL shorteners (keep GitHub Releases URL for now; can migrate to a shorter club/Pages URL later).
- Paid Authenticode code signing, MSI/MSIX/Inno Setup installers, or `winget` / Scoop / AUR packaging.
- Embedding a `.ico` Windows resource into `swirl-wallpaper.exe` (keep Rust crates untouched unless strictly needed).
- Silently modifying user shell dotfiles (`.bashrc`, `.zshrc`, `config.fish`) on Linux when `~/.local/bin` is not on `PATH` (print a clear hint instead, matching existing `install.sh`).
- Supporting non-`x86_64` desktop binaries (releases currently publish `linux-x86_64` and `windows-x86_64` only; scripts should fail cleanly with a clear message on unsupported architectures).

### Anti-Goals
- **Installing an unverified binary:** Never install or execute a downloaded `.exe` or `.tar.gz` if `SHA256SUMS.txt` is missing, malformed, or does not match the downloaded file's SHA-256 digest.
- **Corrupting Windows user `PATH`:** Never overwrite a `REG_EXPAND_SZ` user `Path` with expanded values (e.g., turning `%USERPROFILE%` into a literal path) or leave duplicate entries on repeated installs.
- **Host side effects during automated tests:** Passing custom directories (`--systemd-dir` on Linux, test parameters on Windows) must never enable/restart the developer's or CI runner's real wallpaper daemon or clobber real configs.
- **Breaking PowerShell 5.1:** `install.ps1` must run cleanly on stock Windows 10/11 **Windows PowerShell 5.1** as well as PowerShell 7+ (`pwsh`), including explicitly enabling TLS 1.2 for HTTPS requests.
- **Abruptly killing Windows daemon without trying graceful close:** Killing `swirl-wallpaper.exe` with `Stop-Process -Force` immediately leaves a ghost tray icon and skips static wallpaper restoration on uninstall; always attempt graceful `WM_CLOSE` first.

---

## Constraints

1. **Repository & Release URL:** `MooZeKMZK/knpimi-wallpapers` on GitHub. Release assets follow the naming scheme in `.github/workflows/release.yml`:
   - `swirl-wallpaper-<tag>-linux-x86_64.tar.gz`
   - `swirl-wallpaper-<tag>-windows-x86_64.exe`
   - `swirl-wallpaper-<tag>-android15-arm64.apk`
   - `SHA256SUMS.txt`
   - Plus the newly attached `install.sh` and `install.ps1`.
2. **Piped execution constraints:**
   - `curl -fsSL ... | bash` runs with `stdin` attached to the pipe and without a local script directory (`BASH_SOURCE[0]` empty/unavailable). Any script logic must avoid reading interactive prompts from `stdin` and must not rely on files next to `install.sh` when in remote mode.
   - `irm ... | iex` runs in memory with empty `$MyInvocation.MyCommand.Path` and `$PSScriptRoot`. `install.ps1` must therefore generate/write the standalone `%LOCALAPPDATA%\Programs\swirl-wallpaper\uninstall.ps1` itself rather than copying `$PSCommandPath`.
3. **Existing Windows daemon contract (`crates/swirl-windows`):**
   - Control window class: `SwirlWallpaperControlClass` (`WS_POPUP` top-level hidden window; responds to `WM_CLOSE` with clean teardown + static wallpaper restoration).
   - Single-instance mutex: `Local\SwirlWallpaperDaemon` (re-running `swirl-wallpaper.exe` when active launches `settings`).
   - Autostart registry value: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value name `SwirlWallpaper`, `REG_SZ` data `"<quoted_exe_path>"`.
   - Config path: `%APPDATA%\swirl-wallpaper\config.toml`.
4. **Local development environment:** Linux x86_64 host locally; Windows execution of `install.ps1` is verified in GitHub Actions `windows-latest` CI (and manual Windows 10/11 verification).

---

## Approaches Considered

| Approach | Summary | Tradeoffs |
|---|---|---|
| **1. Release-hosted scripts (`releases/latest/download/install.{sh,ps1}`) using existing assets *(Chosen)*** | Upgrade root `install.sh` to dual-mode (remote `curl \| bash` + existing local/tarball mode), add root `install.ps1`, and attach both scripts to every GitHub Release alongside the existing `.tar.gz`, `.exe`, `.apk`, and `SHA256SUMS.txt`. | **Pros:** Scripts stay version-locked to the exact release they install (`main` commits can't break live peer installs); clean `github.com` URL; single Linux installer to maintain; PowerShell `Invoke-WebRequest` avoids browser download blocks and Mark-of-the-Web SmartScreen friction; manual portable `.exe` remains available as fallback. **Cons:** `releases/latest/download/install.{sh,ps1}` URLs go live once the next tag is released; bare `.exe` still appears in the Releases asset list. |
| **2. Release-hosted scripts + switch Windows release asset to `.zip`** | Same as Approach 1, except `release.yml` packages `swirl-wallpaper-<tag>-windows-x86_64.zip` (containing `.exe`, `install.ps1`, `config.example.toml`) instead of a standalone `.exe`. | **Pros:** Eliminates the bare `.exe` from GitHub Releases completely; symmetric Linux/Windows bundles. **Cons:** Removes the single-click portable `.exe` fallback and changes the existing Windows release asset filename. |
| **3. `main`-branch thin bootstrappers (`raw.githubusercontent.com/.../main/...`)** | Leave local `install.sh` untouched and host separate remote downloader scripts on `main`. | **Pros:** Works immediately upon merging to `main` before tagging a release; keeps local `install.sh` simpler. **Cons:** Longer `raw.githubusercontent.com` URLs, duplicated Linux install logic, and commits on `main` can drift out of sync with `releases/latest`. |

**Why Approach 1 was chosen:** The user selected Approach 1 (and explicitly chose to keep the `github.com/MooZeKMZK/knpimi-wallpapers/releases/latest/download/install.{sh,ps1}` URLs as-is for now, with the option to switch to a shorter URL in the future).

---

## Decided Design

### 1. Tag-Consistent, API-Free Release Resolution (Both Scripts)
To avoid GitHub's 60 req/hr unauthenticated REST API rate limit on shared campus NAT IPs and guarantee `SHA256SUMS.txt` and the downloaded binary always match the exact same release tag:
- **Latest version (default):** Download `SHA256SUMS.txt` from `${BASE_URL}/releases/latest/download/SHA256SUMS.txt` (default `BASE_URL=https://github.com/MooZeKMZK/knpimi-wallpapers`).
- **Pinned version (`--version <tag>` / `-Version <tag>`):** Validate tag format (`^[A-Za-z0-9._-]+$`) and download `${BASE_URL}/releases/download/<tag>/SHA256SUMS.txt`.
- Parse the matching asset line from `SHA256SUMS.txt`:
  - Linux: `^([0-9a-fA-F]{64})[[:space:]]+(\*?)swirl-wallpaper-([A-Za-z0-9._-]+)-linux-x86_64\.tar\.gz$`
  - Windows: `^([0-9a-fA-F]{64})\s+\*?swirl-wallpaper-([A-Za-z0-9._-]+)-windows-x86_64\.exe$`
- Extract both `<expected_sha256>` and `<resolved_tag>` from that line, then download the asset from `${BASE_URL}/releases/download/<resolved_tag>/<asset_filename>`.
- Compute the actual SHA-256 of the downloaded file and compare case-insensitively against `<expected_sha256>`; abort immediately without modifying the system on mismatch.
- Both scripts support overriding the base URL via an environment variable (`SWIRL_RELEASE_BASE_URL`) for local/CI testing against a mock HTTP server or `file://` path (Linux `curl`).

### 2. Windows Hands-Off Installer & Uninstaller (`install.ps1`)
- **PowerShell compatibility:** Supports Windows PowerShell 5.1+ and PowerShell 7+ (`Set-StrictMode -Version Latest`, `$ErrorActionPreference = 'Stop'`, TLS 1.2 enabled before network calls, no PS 7-only syntax).
- **Parameters (all optional so `irm ... | iex` works with zero arguments):**
  - `-Version <tag>` — install a specific release tag instead of latest.
  - `-InstallDir <dir>` — override install directory (default: `Join-Path $env:LOCALAPPDATA 'Programs\swirl-wallpaper'`).
  - `-BinaryPath <path>` — install from an already-built local `.exe` (skips download & SHA-256; useful for local source builds and CI smoke tests).
  - `-NoStart` — skip launching `swirl-wallpaper.exe` after install.
  - `-NoAutostart` — skip writing the `HKCU\...\Run\SwirlWallpaper` autostart entry.
  - `-NoPath` — skip modifying user `PATH` (useful for isolated tests or opt-out).
  - `-NoShortcut` — skip creating the Start Menu shortcut.
  - `-NoUninstallEntry` — skip registering in Windows Installed Apps.
  - `-Uninstall` — uninstall Swirl Wallpaper (same cleanup as the saved `uninstall.ps1`).
  - `-Purge` — with `-Uninstall`, also remove `%APPDATA%\swirl-wallpaper\config.toml` (otherwise preserved).
- **Install flow:**
  1. Verify 64-bit Windows (`[Environment]::Is64BitOperatingSystem`; fail cleanly with a clear message on 32-bit/unsupported setups; note ARM64 Windows 11 can run x64 via emulation or warn — fail only if not 64-bit OS).
  2. Download `SHA256SUMS.txt` and `swirl-wallpaper-<tag>-windows-x86_64.exe` into a unique temp directory under `$env:TEMP` (cleaned up in `finally`), and verify SHA-256 via `Get-FileHash -Algorithm SHA256` (unless `-BinaryPath` was provided).
  3. Gracefully stop any running Swirl Wallpaper daemon:
     - Locate `SwirlWallpaperControlClass` via Win32 `FindWindowW` and post `WM_CLOSE` (`0x0010`), waiting up to ~3 seconds for the owning PID (and any `swirl-wallpaper.exe` running from `$InstallDir`) to exit cleanly.
     - Fall back to `Stop-Process -Force` only if the process is still alive after the grace timeout.
  4. Create `$InstallDir`, copy/move the verified binary into `$InstallDir\swirl-wallpaper.exe`, and write a self-contained `$InstallDir\uninstall.ps1` (embedding the resolved `$InstallDir`, Start Menu shortcut path, registry key paths, and graceful-stop logic so offline uninstall from Windows Settings always works).
  5. Add `$InstallDir` to user `PATH` in `HKCU:\Environment` (reading raw unexpanded value with `RegistryValueOptions::DoNotExpandEnvironmentNames`, deduplicating case-insensitively with trailing-slash normalization, writing back preserving `ExpandString`, updating current `$env:PATH`, and broadcasting `WM_SETTINGCHANGE` for `"Environment"`).
  6. Create Start Menu shortcut `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Swirl Wallpaper.lnk` targeting `$InstallDir\swirl-wallpaper.exe`.
  7. Register in `HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SwirlWallpaper` with `DisplayName = "Swirl Wallpaper"`, `DisplayVersion = <tag without leading v>`, `Publisher = "KNPiMI"`, `InstallLocation = $InstallDir`, `DisplayIcon = "$InstallDir\swirl-wallpaper.exe"`, `UninstallString = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$InstallDir\uninstall.ps1`""`, `NoModify = 1`, `NoRepair = 1`, `EstimatedSize` (KB).
  8. Write `HKCU:\Software\Microsoft\Windows\CurrentVersion\Run\SwirlWallpaper` = `"$InstallDir\swirl-wallpaper.exe"` (unless `-NoAutostart`).
  9. Launch `$InstallDir\swirl-wallpaper.exe` detached (`Start-Process`) unless `-NoStart`.
  10. Print a concise summary showing install path, version, tray/CLI hints (`swirl-wallpaper settings`, `swirl-wallpaper set ...`), and how to uninstall (Windows Settings → Installed Apps or `uninstall.ps1`).
- **Uninstall flow (`install.ps1 -Uninstall` and generated `$InstallDir\uninstall.ps1`):**
  1. Gracefully stop running Swirl Wallpaper daemon (`WM_CLOSE` to `SwirlWallpaperControlClass`, fallback `Stop-Process`).
  2. Remove `HKCU:\Software\Microsoft\Windows\CurrentVersion\Run\SwirlWallpaper` (if present).
  3. Remove `HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SwirlWallpaper` (if present).
  4. Remove Start Menu shortcut `Swirl Wallpaper.lnk` (if present).
  5. Remove `$InstallDir` from user `HKCU:\Environment\Path` (preserving unexpanded `%VAR%` entries) and broadcast `WM_SETTINGCHANGE`.
  6. `Set-Location $env:TEMP` and delete `$InstallDir` (including `swirl-wallpaper.exe` and `uninstall.ps1`).
  7. Preserve `%APPDATA%\swirl-wallpaper\config.toml` (printing its path) unless `-Purge` is specified.

### 3. Linux Dual-Mode Hands-Off Installer (`install.sh`)
- **Mode detection (automatic, zero breaking changes):**
  - **Remote mode:** Used when `--remote` or `--version <TAG>` is specified, OR when neither a local repo (`Cargo.toml` + `crates/swirl-linux/...`) nor an extracted tarball (`swirl-wallpaper` + `swirl-wallpaper.service` + `config.example.toml`) exists beside the script (which covers `curl -fsSL ... | bash` automatically!).
  - **Local mode:** Used when run as `./install.sh` inside a git clone or extracted release tarball (exact existing behavior for source builds and `--no-build`).
- **New CLI options (preserving all existing options `--prefix`, `--config-dir`, `--systemd-dir`, `--no-build`, `--uninstall`, `-h/--help`):**
  - `--remote` — force downloading the release tarball from GitHub Releases even inside a checkout.
  - `--version <TAG>` — install a specific release tag (implies `--remote`).
  - `--no-start` — skip running `systemctl --user daemon-reload / enable / restart` (and skip `disable --now` on `--uninstall`).
- **Remote download & verification:**
  - Verify `uname -s == Linux` and `uname -m == x86_64` (clear error otherwise).
  - Fetch `SHA256SUMS.txt` via `curl -fsSL` (fallback `wget -qO-`), parse matching `swirl-wallpaper-<tag>-linux-x86_64.tar.gz` and expected SHA-256, download the tarball into a `mktemp -d` staging folder (cleaned up via `EXIT` trap), verify SHA-256 (`sha256sum` or `shasum -a 256`), extract, and feed extracted files into the shared install step.
- **Hands-off systemd activation & test safety:**
  - Track whether `--systemd-dir` was explicitly overridden by the caller (`SYSTEMD_DIR_CUSTOM=0|1`).
  - When `--no-start` is NOT set AND `SYSTEMD_DIR_CUSTOM=0`:
    - On install: if `command -v systemctl >/dev/null 2>&1` and `systemctl --user show-environment >/dev/null 2>&1`, run `systemctl --user daemon-reload`, `systemctl --user enable swirl-wallpaper.service`, and `systemctl --user restart swirl-wallpaper.service` (starts cleanly on fresh install and reloads the new binary on upgrade). If `systemctl --user` is unavailable (non-systemd or headless), warn cleanly and print manual launch instructions without failing the install.
    - On `--uninstall`: if `systemctl --user` is available, run `systemctl --user disable --now swirl-wallpaper.service >/dev/null 2>&1 || true`, remove the unit file and binary, and run `systemctl --user daemon-reload`.
  - When `SYSTEMD_DIR_CUSTOM=1` (such as existing `cli_smoke.rs` tests), skip touching the host's live `systemctl --user` daemon automatically.

### 4. Release Workflow, CI & Documentation
- **`.github/workflows/release.yml`:**
  - Check out the tagged commit in the `release` job (`actions/checkout@v7`), copy `install.sh` and `install.ps1` into `dist/`, include them in `SHA256SUMS.txt` alongside the `.tar.gz`, `.exe`, and `.apk`, and upload all 6 files to the GitHub Release.
- **`.github/workflows/ci.yml`:**
  - `linux` job: existing `cargo test --workspace` executes expanded `crates/swirl-linux/tests/cli_smoke.rs` tests covering `install.sh` remote mode (via local `file://` mock release directory: valid checksum install, checksum mismatch rejection, invalid `--version` rejection, and existing local/tarball/uninstall tests) plus `bash -n install.sh`.
  - `windows` job: add a PowerShell verification step on `windows-latest` running `install.ps1` against the freshly built `target/release/swirl-wallpaper-win.exe` (syntax check, local `-BinaryPath` install into a temp dir with `-NoStart`, asserting binary/uninstaller/PATH/Start Menu/Uninstall & Run registry entries exist, reinstall preserving config, mocked remote SHA-256 match + mismatch rejection via local HTTP listener, and clean `-Uninstall` asserting all artifacts and registry/PATH entries are removed while config is preserved).
- **`README.md`:**
  - Update the **Download** section to lead with the Linux `curl | bash` and Windows PowerShell `irm | iex` one-liners, include concise uninstall commands (`curl ... | bash -s -- --uninstall` and Windows Settings → Installed Apps / `uninstall.ps1`), and retain a compact note pointing to GitHub Releases for manual archive / `.exe` / `.apk` downloads and `SHA256SUMS.txt`.

---

## Explicit Calls Made by Designer (Reviewable by User)

1. **Windows install directory (`%LOCALAPPDATA%\Programs\swirl-wallpaper`):** Standard modern per-user Windows app location (same convention as VS Code, Python, etc.), keeping the binary named cleanly `swirl-wallpaper.exe` so CLI invocations match Linux (`swirl-wallpaper set`, `swirl-wallpaper show`, `swirl-wallpaper settings`).
2. **Release resolution via `SHA256SUMS.txt` instead of `api.github.com`:** Zero GitHub API rate-limit issues at KNPiMI club events behind a shared university NAT IP, zero JSON parsing dependencies (`jq`), and guaranteed tag match between checksums and binary.
3. **Graceful Windows daemon stop via `WM_CLOSE` to `SwirlWallpaperControlClass`:** Ensures upgrades and uninstalls cleanly remove the tray icon and restore the user's previous static desktop wallpaper before removing/replacing the `.exe`.
4. **Linux `PATH` handling:** Keep printing a clear hint when `~/.local/bin` isn't on `PATH` instead of auto-editing shell dotfiles (`.bashrc`/`.zshrc`/`config.fish`), avoiding surprising dotfile mutations.
5. **Preserve `config.toml` on upgrade and uninstall by default:** Users keep their chosen preset/shape/logo settings across updates and reinstalls (with `-Purge` on Windows if they want a full wipe).
6. **Keep `install.sh` and `install.ps1` listed in `SHA256SUMS.txt` too:** Every asset attached to a GitHub Release has a verifiable checksum.

---

## What's Left to the Builder

- Exact PowerShell P/Invoke C# helper (`Add-Type`) structure for `FindWindowW` / `PostMessageW` / `GetWindowThreadProcessId` / `SendMessageTimeoutW` (making sure repeated invocations in the same PowerShell session don't collide on already-loaded type names).
- Exact local mock HTTP server / `file://` fixture implementation in `crates/swirl-linux/tests/cli_smoke.rs` and the `windows-latest` CI PowerShell test script.
- Exact terminal output formatting and error wording in `install.sh` and `install.ps1`.
- Optional `-Purge` / `--purge` flag parity on Linux if desired (keep existing `--uninstall` default preserving `config.toml`).
