# Universal Dithered Swirl Animated Wallpaper

Ultra-lightweight native procedural GPU animated wallpaper for **Linux**, **Windows**, and **Android 15+** branded for **KNPiMI** (*Koło Naukowe Programistów i Miłośników Informatyki*) and its sections (**WebDev**, **Data&AI**, **CyberSec**).

![KNPiMI default desktop wallpaper animated runtime preview](docs/screenshots/knpimi-preview.gif)

## Download (Single Link for KNPiMI Peers)

Grab the latest release for every platform from one link:

**[GitHub Releases — Latest](https://github.com/MooZeKMZK/knpimi-wallpapers/releases/latest)**

Each release includes `install.sh`, `install.ps1`, `swirl-wallpaper-<tag>-linux-x86_64.tar.gz`, `swirl-wallpaper-<tag>-windows-x86_64.exe`, `swirl-wallpaper-<tag>-android15-arm64.apk`, and `SHA256SUMS.txt` for checksum verification.

### Linux (`x86_64`)

1. Install hands-off in one command (verifies the SHA-256 checksum against `SHA256SUMS.txt`, enables and starts the `systemd --user` service automatically, and preserves any existing `config.toml` on upgrade):
   ```bash
   curl -fsSL https://github.com/MooZeKMZK/knpimi-wallpapers/releases/latest/download/install.sh | bash
   ```
   *(Prefer manual installation? Download and extract `swirl-wallpaper-*-linux-x86_64.tar.gz`, then run `./install.sh --no-build`.)*
2. Use the system tray icon (StatusNotifierItem) or CLI to customize live:
   - `swirl-wallpaper settings` — open the graphical Settings window
   - `swirl-wallpaper set --preset cybersec --shape moire --lang en` — update config and reload immediately
   - `swirl-wallpaper show` — print the active TOML configuration
3. To uninstall later (preserves `config.toml`):
   ```bash
   curl -fsSL https://github.com/MooZeKMZK/knpimi-wallpapers/releases/latest/download/install.sh | bash -s -- --uninstall
   ```

### Windows (`x86_64`)

1. Install hands-off in PowerShell with one command (verifies the SHA-256 checksum against `SHA256SUMS.txt`, installs to `%LOCALAPPDATA%\Programs\swirl-wallpaper`, adds `swirl-wallpaper` to your user `PATH`, creates a Start Menu shortcut and **Installed Apps** entry, enables **Start with Windows**, preserves any existing `%APPDATA%\swirl-wallpaper\config.toml` on upgrade, and launches immediately):
   ```powershell
   irm https://github.com/MooZeKMZK/knpimi-wallpapers/releases/latest/download/install.ps1 | iex
   ```
   - Because this club release is not code-signed, Windows SmartScreen may show a warning on first run: click **More info → Run anyway**.
   - *(Manual fallback: the standalone portable `swirl-wallpaper-<tag>-windows-x86_64.exe` remains available on GitHub Releases if you prefer running without installing.)*
2. Use the system tray icon to switch presets/shapes/branding/FPS, open the **Settings** window, or toggle **Start with Windows**, or manage settings from a terminal:
   - `swirl-wallpaper settings` — open the graphical Settings window
   - `swirl-wallpaper set --preset cybersec --shape moire --lang en` — update config and reload immediately
   - `swirl-wallpaper show` — print the active TOML configuration
3. To uninstall later (preserves `%APPDATA%\swirl-wallpaper\config.toml`), remove **Swirl Wallpaper** via Windows Settings → **Installed Apps**, or run in PowerShell (pass `-Purge` to also remove saved configuration):
   ```powershell
   & "$env:LOCALAPPDATA\Programs\swirl-wallpaper\uninstall.ps1"
   ```

### Android 15+ (`arm64-v8a`)

1. Download and install `swirl-wallpaper-*-android15-arm64.apk` (allow installing from unknown sources if prompted).
2. Open **Swirl Wallpaper** (picker label: **KNPiMI Swirl**), customize the live preview, and tap **Set as Wallpaper**.

---

Six single-pass procedural background heightfields — the default three-layer counter-rotating conic swirl (`24 s` CW, `18 s` CCW, `30 s` CW) plus `spiral`, `warped`, `moire`, `metaballs`, and `aurora` (all looping seamlessly every `360 s`) — are screen-blended with a smooth Gaussian pointer/touch orb, quantized into 4 palette bands, and shaded with 4×4 Bayer ordered dithering on a crisp virtual pixel grid, composited in one GPU pass with a packed `2048×2048` monochrome white club logo atlas.

## Features

- **Shared native Rust core (`crates/swirl-core`):** identical configuration schema, power/FPS scheduler, and OpenGL renderer shared across Linux, Windows, and Android 15+.
- **Responsive club & section branding:** `Auto (Match Preset)` default plus explicit `KNPiMI`, `WebDev`, `Data&AI`, `CyberSec`, or `None`. Automatically selects monochrome white **horizontal logos with text (`PL` / `EN`)** on widescreen/landscape (`aspect >= 1.2`) and **1:1 sygnets** on portrait/mobile/square screens (`aspect < 1.2`), per monitor.
- **6 procedural background shapes:** `swirl` *(default counter-rotating conic wedges)*, `spiral` *(Archimedean vortex arms)*, `warped` *(domain-warped liquid conic ribbons)*, `moire` *(orbiting interference wave rings)*, `metaballs` *(orbiting Gaussian blobs that fuse with the pointer orb)*, and `aurora` *(diagonal drifting wave curtains)* — all sharing the same 360 s seamless loop, 4-band Bayer dither, and interactive orb.
- **6 palette presets:** `KNPiMI` (`#2e64ae` → `#9f64a6`), `WebDev` (`#061224` → `#2e64ae`), `Data&AI` (`#301042` → `#9f64a6`), `CyberSec` (`#0b2418` → `#2e8555`), `OLED Dark` (`#000000` → `#5c3a66`), and `Custom`.
- **Single-source-of-truth shader math:** `shaders/swirl_core.glsl` + `shaders/atlas_layout.json` generate both GLES 3.00 shaders (Linux / Android 15+) and Desktop GL 3.30 Core shaders (Windows).
- **Ultra-low resource usage:** single `2048×2048` logo atlas uploaded as `GL_R8` (~4 MB VRAM) on every platform; true sleep-paced render loop with zero busy-spinning and `0` FPS pause when occluded.

## Runtime Previews

Captured directly from the live GLES 3.0 shader via `swirl-wallpaper --render-frame`.

### Background Shapes (Animated)

Select any shape via `--shape <name>`, `shape = "<name>"` in `config.toml`, the desktop **Settings** window / system tray menu, or the Android app.

| `swirl` *(default — Conic Wedges)* | `spiral` *(Archimedean Vortex)* |
| :---: | :---: |
| ![Swirl default animated preview](docs/screenshots/knpimi-preview.gif) | ![Spiral animated preview](docs/screenshots/shape-spiral.gif) |

| `warped` *(Domain-Warped Ribbons)* | `moire` *(Interference Wave Rings)* |
| :---: | :---: |
| ![Warped Ribbons animated preview](docs/screenshots/shape-warped.gif) | ![Moire Ripples animated preview](docs/screenshots/shape-moire.gif) |

| `metaballs` *(Orbiting Lava Blobs)* | `aurora` *(Diagonal Wave Curtains)* |
| :---: | :---: |
| ![Metaballs animated preview](docs/screenshots/shape-metaballs.gif) | ![Aurora Waves animated preview](docs/screenshots/shape-aurora.gif) |

### Desktop Presets (16:9 — Horizontal PL / EN Logos)

| WebDev (`en`) | Data&AI (`pl`) |
| :---: | :---: |
| ![WebDev desktop wallpaper](docs/screenshots/webdev-desktop.png) | ![Data&AI desktop wallpaper](docs/screenshots/data-ai-desktop.png) |

| CyberSec (`en`) | OLED Dark (`en`, `bottom_right`) |
| :---: | :---: |
| ![CyberSec desktop wallpaper](docs/screenshots/cybersec-desktop.png) | ![OLED Dark desktop wallpaper with bottom-right logo](docs/screenshots/oled-dark-desktop.png) |

### Mobile / Portrait (9:20 — Auto-Switched 1:1 Sygnets)

| KNPiMI | WebDev | Data&AI | CyberSec |
| :---: | :---: | :---: | :---: |
| ![KNPiMI mobile wallpaper](docs/screenshots/knpimi-mobile.png) | ![WebDev mobile wallpaper](docs/screenshots/webdev-mobile.png) | ![Data&AI mobile wallpaper](docs/screenshots/data-ai-mobile.png) | ![CyberSec mobile wallpaper](docs/screenshots/cybersec-mobile.png) |

---

## Linux Native Runner (`crates/swirl-linux`)

Supports **Wayland** (`wlr-layer-shell`: COSMIC, Hyprland, Sway, River, Niri, etc., with independent multi-monitor aspect ratio & DPI scale handling) and **X11** fallback (EWMH desktop window with `VisibilityNotify` occlusion pausing).

### Build from Source & Install

Requirements: Rust toolchain, `libEGL`, `libGLESv2`, `libwayland-client`, `libwayland-egl`, `libX11`, `libxkbcommon`.

```bash
./install.sh
systemctl --user daemon-reload
systemctl --user enable --now swirl-wallpaper
```

Installer options:

- `--prefix <DIR>` — install binary to `<DIR>/bin/swirl-wallpaper` (default: `$HOME/.local`)
- `--config-dir <DIR>` — config directory (default: `${XDG_CONFIG_HOME:-$HOME/.config}/swirl-wallpaper`)
- `--systemd-dir <DIR>` — user unit directory (default: `$HOME/.config/systemd/user`)
- `--no-build` — skip `cargo build --release` and install an already built binary
- `--uninstall` — remove the installed binary and systemd unit while preserving `config.toml`

Manual build:

```bash
cargo build --release -p swirl-linux
install -Dm755 target/release/swirl-wallpaper ~/.local/bin/swirl-wallpaper
```

### Changing Settings Live (`settings`, `set`, `show`)

The single `swirl-wallpaper` binary includes a StatusNotifierItem system tray icon, a graphical `settings` window, and `set` / `show` CLI subcommands backed by `$XDG_CONFIG_HOME/swirl-wallpaper/config.toml` (default `~/.config/swirl-wallpaper/config.toml`):

```bash
# Open the graphical settings window
swirl-wallpaper settings

# Switch preset, background shape, and language live (only explicitly passed keys change)
swirl-wallpaper set --preset cybersec --shape moire --lang en

# Toggle pixelated logo mode or disable/re-enable the pointer orb
swirl-wallpaper set --pixelated --no-orb
swirl-wallpaper set --no-pixelated --orb

# Custom colors, positioning, and static FPS
swirl-wallpaper set --preset custom --color-from "#9f64a6" --color-to "#102a4c" --position bottom_right --fps 30

# Reset all settings back to defaults (optionally applying overrides right away)
swirl-wallpaper set --reset --preset oled_dark

# Save without reloading a running daemon (or target a custom config path)
swirl-wallpaper set --config /path/to/config.toml --preset webdev --no-reload

# Print the current effective TOML configuration
swirl-wallpaper show
```

Run `swirl-wallpaper set --help` to see all supported flags (`--preset`, `--shape`, `--color-from`, `--color-to`, `--brand`, `--lang`, `--layout`, `--position`, `--scale`, `--opacity`, `--pixelated`/`--no-pixelated`, `--pixel-size`, `--max-dim`, `--speed`, `--orb`/`--no-orb`, `--fps`, `--backend`, `--reset`, `--no-reload`, `--config`).

Invalid hex colors exit non-zero without touching the existing config file, and out-of-range numbers clamp cleanly with stderr warnings. `swirl-wallpaper set` verifies the daemon PID file (`$XDG_RUNTIME_DIR/swirl-wallpaper.pid`, fallback `/tmp/swirl-wallpaper-<uid>.pid`) against `/proc/<pid>` before sending `SIGHUP`, so it never signals an unrelated process.

You can also edit `config.toml` directly and send `SIGHUP` manually (`systemctl --user reload swirl-wallpaper` or `pkill -HUP swirl-wallpaper`). Malformed TOML or invalid hex colors during reload keep the previous valid configuration running with a clear stderr warning.

### Frame Rate Modes (`fps_mode`)

- **`auto` (default):** `15` FPS idle → ramps to `60` FPS on AC power or `30` FPS on battery (AC fallback on desktops) on pointer motion, holds for `1.5 s` before stepping back to `15` FPS → pauses to `0` FPS when occluded/invisible.
- **`15` / `30` / `60`:** Static locked cadence while still pausing cleanly to `0` FPS when occluded.

### Windowed Preview & Headless Rendering

Preview desktop widescreen or mobile 9:20 portrait layouts locally (press `Esc` or `q` to quit):

```bash
# Desktop 16:9 widescreen preview (horizontal PL logo)
swirl-wallpaper --preview --size 1280x720

# Mobile 9:20 portrait preview (auto-switches to 1:1 sygnet)
swirl-wallpaper --preview --size 450x960

# CyberSec preset with Moire Ripples shape in English and pixelated logo mode
swirl-wallpaper --preview --preset cybersec --shape moire --lang en --pixelated
```

Render a single frame headlessly (PNG or JPEG):

```bash
swirl-wallpaper --render-frame frame.png --size 1920x1080 --preset knpimi --shape spiral --lang pl --time 8.0
```

Run `swirl-wallpaper --help` to see all CLI override flags (including `--no-tray`).

---

## Windows Native Runner (`crates/swirl-windows`)

Standalone Win32 + Desktop GL 3.30 Core desktop wallpaper runner (`swirl-wallpaper-win.exe`) with WorkerW desktop embedding, multi-monitor aspect-aware logo rendering, occlusion pausing, system tray menu, graphical **Settings** window, optional **Start with Windows** registry entry, and CLI configuration (`%APPDATA%\swirl-wallpaper\config.toml`).

Build from source on Windows:

```powershell
cargo build --release -p swirl-windows
```

The compiled executable is written to `target/release/swirl-wallpaper-win.exe`. You can also install a local source build using:

```powershell
.\install.ps1 -BinaryPath target\release\swirl-wallpaper-win.exe
```

---

## Android 15+ Live Wallpaper (`crates/swirl-android`, `android/`)

Native `arm64-v8a` GLES 3.00 live wallpaper (`minSdk = 35`, `targetSdk = 35`) with 16 KB ELF page-size alignment (`-Wl,-z,max-page-size=16384` and `useLegacyPackaging = false`), Kotlin/Jetpack Compose live preview editor, and one-tap **Set as Wallpaper**.

Build from source (requires JDK 21, Gradle 8.11+, Android SDK 35, NDK r28, `aarch64-linux-android` Rust target, and `cargo-ndk`):

```bash
rustup target add aarch64-linux-android
cargo install cargo-ndk
cargo ndk -t arm64-v8a --platform 35 -o android/app/src/main/jniLibs build --release -p swirl-android
gradle -p android testDebugUnitTest assembleDebug
```

---

## Repository Layout & Verification

```text
.github/workflows/         Unified CI and single-link GitHub Release workflows
assets/logos/              12 source monochrome white PNGs (4 sygnets, 4 PL, 4 EN)
assets/logo_atlas.png      Generated 2048x2048 atlas with 4px transparent gutters
crates/swirl-core/         Shared config, power/FPS pacing, GL renderer, tray icon
crates/swirl-desktop-ui/   Shared on-demand egui settings window (Linux & Windows)
crates/swirl-linux/        Native Wayland/X11/GLES 3.00 runner, tray, systemd unit
crates/swirl-windows/      Native Win32/WGL/GL 3.30 runner, tray, startup helper
crates/swirl-android/      Native Android 15+ JNI/EGL/GLES 3.00 library (libswirl_android.so)
android/                   Android 15+ Gradle project (Kotlin/Compose preview + wallpaper service)
docs/screenshots/          Runtime animated shape GIFs & desktop (16:9) / mobile (9:20) PNG previews
shaders/swirl_core.glsl    Canonical 6-shape heightfield + Bayer4 + logo composite math
shaders/atlas_layout.json  Generated atlas slot UVs and intrinsic aspect ratios
tools/                     Atlas builder, dual-target shader emitter + Python unit tests
install.sh                 Hands-off Linux installer / uninstaller (remote or source build)
install.ps1                Hands-off Windows installer / uninstaller (remote or local binary)
```

Regenerate assets/shaders and run the full test suite:

```bash
python3 tools/build_atlas.py
python3 tools/emit_shaders.py
python3 -m unittest discover -s tools/tests -v

cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```
