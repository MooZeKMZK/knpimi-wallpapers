# Universal Dithered Swirl Animated Wallpaper

Ultra-lightweight procedural GPU animated wallpaper for **Linux**, **Windows**, and **Android 17** branded for **KNPiMI** (*Koło Naukowe Programistów i Miłośników Informatyki*) and its sections (**WebDev**, **Data&AI**, **CyberSec**).

![KNPiMI default desktop wallpaper animated runtime preview](docs/screenshots/knpimi-preview.gif)

Six single-pass procedural background heightfields — the default three-layer counter-rotating conic swirl (`24 s` CW, `18 s` CCW, `30 s` CW) plus `spiral`, `warped`, `moire`, `metaballs`, and `aurora` (all looping seamlessly every `360 s`) — are screen-blended with a smooth Gaussian pointer/touch orb, quantized into 4 palette bands, and shaded with 4×4 Bayer ordered dithering on a crisp virtual pixel grid, composited in one GPU pass with a packed `2048×2048` monochrome white club logo atlas.

## Features

- **Responsive club & section branding:** `Auto (Match Preset)` default plus explicit `KNPiMI`, `WebDev`, `Data&AI`, `CyberSec`, or `None`. Automatically selects monochrome white **horizontal logos with text (`PL` / `EN`)** on widescreen/landscape (`aspect >= 1.2`) and **1:1 sygnets** on portrait/mobile/square screens (`aspect < 1.2`), per monitor.
- **6 procedural background shapes:** `swirl` *(default counter-rotating conic wedges)*, `spiral` *(Archimedean vortex arms)*, `warped` *(domain-warped liquid conic ribbons)*, `moire` *(orbiting interference wave rings)*, `metaballs` *(orbiting Gaussian blobs that fuse with the pointer orb)*, and `aurora` *(diagonal drifting wave curtains)* — all sharing the same 360 s seamless loop, 4-band Bayer dither, and interactive orb.
- **6 palette presets:** `KNPiMI` (`#2e64ae` → `#9f64a6`), `WebDev` (`#102a4c` → `#2e64ae`), `Data&AI` (`#2b1830` → `#9f64a6`), `CyberSec` (`#0b2418` → `#2e8555`), `OLED Dark` (`#000000` → `#5c3a66`), and `Custom`.
- **Single-source-of-truth shader math:** `shaders/swirl_core.glsl` + `shaders/atlas_layout.json` generate both the native Linux GLES 3.00 shader and the Wallpaper Engine HLSL / Android GLES 3.0 shader.
- **Ultra-low resource usage:** single `2048×2048` logo atlas uploaded as `GL_R8` (~4 MB VRAM) on Linux and BC3/ETC2 (~2–4 MB VRAM) in Wallpaper Engine; true sleep-paced render loop with zero busy-spinning and `0` FPS pause when occluded.

## Runtime Previews

Captured directly from the live GLES 3.0 shader via `swirl-wallpaper --render-frame`.

### Background Shapes (Animated)

Select any shape via `--shape <name>`, `shape = "<name>"` in `config.toml`, or the **Background Shape** dropdown in Wallpaper Engine.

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

## Linux Native Runner (`linux-runner/`)

Supports **Wayland** (`wlr-layer-shell`: COSMIC, Hyprland, Sway, River, Niri, etc., with independent multi-monitor aspect ratio & DPI scale handling) and **X11** fallback (EWMH desktop window with `VisibilityNotify` occlusion pausing).

### Build & Install

Requirements: Rust toolchain, `libEGL`, `libGLESv2`, `libwayland-client`, `libwayland-egl`, `libX11`.

Use the single-package installer at the repository root to build and install the `swirl-wallpaper` binary (with built-in `set` and `show` subcommands), `systemd --user` service unit, and default config (without overwriting an existing `config.toml`):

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

Manual build (if you prefer not to use `./install.sh`):

```bash
cd linux-runner
cargo build --release
install -Dm755 target/release/swirl-wallpaper ~/.local/bin/swirl-wallpaper
```

### Changing Settings Live (`swirl-wallpaper set` & `show`)

The single `swirl-wallpaper` binary includes `set` and `show` subcommands to update `$XDG_CONFIG_HOME/swirl-wallpaper/config.toml` (default `~/.config/swirl-wallpaper/config.toml`) atomically and live-reload a running wallpaper daemon via `SIGHUP`:

```bash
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

- **`auto` (default):** `15` FPS idle → ramps to `60` FPS on AC power or `30` FPS on battery (`/sys/class/power_supply/*/status`, AC fallback on desktops) on pointer motion, holds for `1.5 s` before stepping back to `15` FPS → pauses to `0` FPS when occluded/invisible.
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

Run `swirl-wallpaper --help` to see all CLI override flags.

---

## Windows & Android 17 (Wallpaper Engine)

The `wallpaper-engine/` folder is a complete, self-contained Wallpaper Engine **Scene** package (also compatible with `linux-wallpaperengine`), exposing all 15 user properties (`palette_preset`, `shape`, `color_from`, `color_to`, `logo_brand`, `logo_language`, `logo_layout`, `logo_position`, `logo_scale`, `logo_opacity`, `logo_pixelated`, `pixel_size`, `max_dim`, `orb_enabled`, `speed`) and automatic desktop/mobile logo switching via `g_Screen`.

- **FPS:** Configure static `15`, `30`, or `60` FPS in Wallpaper Engine's Performance settings (WE handles fullscreen/maximized/battery auto-pause automatically).
- **Workshop publish & Android 17 `.mpkg` export:** See [wallpaper-engine/README-WE.md](wallpaper-engine/README-WE.md) for step-by-step instructions to open `wallpaper-engine/` in the Windows Wallpaper Engine Editor, verify Desktop + Mobile previews, publish to Steam Workshop, and export `.mpkg` for Android 17.

---

## Repository Layout & Verification

```text
assets/logos/              12 source monochrome white PNGs (4 sygnets, 4 PL, 4 EN)
assets/logo_atlas.png      Generated 2048x2048 atlas with 4px transparent gutters
docs/screenshots/          Runtime animated shape GIFs & desktop (16:9) / mobile (9:20) PNG previews
shaders/swirl_core.glsl    Canonical 6-shape heightfield + Bayer4 + logo composite math
shaders/atlas_layout.json  Generated atlas slot UVs and intrinsic aspect ratios
tools/                     Atlas builder, dual-target shader emitter, WE validator + tests
wallpaper-engine/          Complete Wallpaper Engine Scene (Windows & Android 17)
linux-runner/              Native Rust Wayland/X11/GLES3 runner + tests + systemd unit
install.sh                 Single-package Linux installer / uninstaller
```

Regenerate assets/shaders and run the full test suite:

```bash
python3 tools/build_atlas.py
python3 tools/emit_shaders.py
python3 -m unittest discover -s tools/tests -v
python3 tools/validate_we.py wallpaper-engine

cargo test --manifest-path linux-runner/Cargo.toml
cargo clippy --manifest-path linux-runner/Cargo.toml --all-targets -- -D warnings
```
