# Universal Dithered Swirl Animated Wallpaper

Ultra-lightweight procedural GPU animated wallpaper for **Linux**, **Windows**, and **Android 17** branded for **KNPiMI** (*Koło Naukowe Programistów i Miłośników Informatyki*) and its sections (**WebDev**, **Data&AI**, **CyberSec**).

Three counter-rotating analytical conic-gradient layers (24 s CW, 18 s CCW, 30 s CW; seamless 360-second loop) plus a smooth Gaussian pointer/touch orb are screen-blended, quantized into 4 palette bands, and shaded with 4×4 Bayer ordered dithering on a crisp virtual pixel grid — composited in a single GPU pass with a packed `2048×2048` monochrome white club logo atlas.

## Features

- **Responsive club & section branding:** `Auto (Match Preset)` default plus explicit `KNPiMI`, `WebDev`, `Data&AI`, `CyberSec`, or `None`. Automatically selects monochrome white **horizontal logos with text (`PL` / `EN`)** on widescreen/landscape (`aspect >= 1.2`) and **1:1 sygnets** on portrait/mobile/square screens (`aspect < 1.2`), per monitor.
- **6 palette presets:** `KNPiMI` (`#2e64ae` → `#9f64a6`), `WebDev` (`#102a4c` → `#2e64ae`), `Data&AI` (`#2b1830` → `#9f64a6`), `CyberSec` (`#0b2418` → `#2e8555`), `OLED Dark` (`#000000` → `#5c3a66`), and `Custom`.
- **Single-source-of-truth shader math:** `shaders/swirl_core.glsl` + `shaders/atlas_layout.json` generate both the native Linux GLES 3.00 shader and the Wallpaper Engine HLSL / Android GLES 3.0 shader.
- **Ultra-low resource usage:** single `2048×2048` logo atlas uploaded as `GL_R8` (~4 MB VRAM) on Linux and BC3/ETC2 (~2–4 MB VRAM) in Wallpaper Engine; true sleep-paced render loop with zero busy-spinning and `0` FPS pause when occluded.

---

## Linux Native Runner (`linux-runner/`)

Supports **Wayland** (`wlr-layer-shell`: COSMIC, Hyprland, Sway, River, Niri, etc., with independent multi-monitor aspect ratio & DPI scale handling) and **X11** fallback (EWMH desktop window with `VisibilityNotify` occlusion pausing).

### Build & Install

Requirements: Rust toolchain, `libEGL`, `libGLESv2`, `libwayland-client`, `libwayland-egl`, `libX11`.

```bash
cd linux-runner
cargo build --release
install -Dm755 target/release/swirl-wallpaper ~/.local/bin/swirl-wallpaper
```

### Configuration & Live Reload (`SIGHUP`)

Copy the example config to `$XDG_CONFIG_HOME/swirl-wallpaper/config.toml` (default `~/.config/swirl-wallpaper/config.toml`):

```bash
mkdir -p ~/.config/swirl-wallpaper
cp linux-runner/config.example.toml ~/.config/swirl-wallpaper/config.toml
```

Edit settings (preset, brand, `pl`/`en` language, layout, position, scale, opacity, `logo_pixelated`, `pixel_size`, `max_dim`, `speed`, `orb_enabled`, `fps_mode`) and reload live without restarting:

```bash
pkill -HUP swirl-wallpaper
# or with systemd:
systemctl --user reload swirl-wallpaper
```

Malformed TOML or invalid hex colors during reload keep the previous valid configuration running with a clear stderr warning.

### Frame Rate Modes (`fps_mode`)

- **`auto` (default):** `15` FPS idle → ramps to `60` FPS on AC power or `30` FPS on battery (`/sys/class/power_supply/*/status`, AC fallback on desktops) on pointer motion, holds for `1.5 s` before stepping back to `15` FPS → pauses to `0` FPS when occluded/invisible.
- **`15` / `30` / `60`:** Static locked cadence while still pausing cleanly to `0` FPS when occluded.

### Autostart with `systemd --user`

```bash
install -Dm644 linux-runner/systemd/swirl-wallpaper.service ~/.config/systemd/user/swirl-wallpaper.service
systemctl --user daemon-reload
systemctl --user enable --now swirl-wallpaper
```

### Windowed Preview & Headless Rendering

Preview desktop widescreen or mobile 9:20 portrait layouts locally (press `Esc` or `q` to quit):

```bash
# Desktop 16:9 widescreen preview (horizontal PL logo)
swirl-wallpaper --preview --size 1280x720

# Mobile 9:20 portrait preview (auto-switches to 1:1 sygnet)
swirl-wallpaper --preview --size 450x960

# CyberSec preset in English with pixelated logo mode
swirl-wallpaper --preview --preset cybersec --lang en --pixelated
```

Render a single frame headlessly (PNG or JPEG):

```bash
swirl-wallpaper --render-frame frame.png --size 1920x1080 --preset knpimi --lang pl --time 8.0
```

Run `swirl-wallpaper --help` to see all CLI override flags.

---

## Windows & Android 17 (Wallpaper Engine)

The `wallpaper-engine/` folder is a complete, self-contained Wallpaper Engine **Scene** package (also compatible with `linux-wallpaperengine`), exposing all 14 user properties (`palette_preset`, `color_from`, `color_to`, `logo_brand`, `logo_language`, `logo_layout`, `logo_position`, `logo_scale`, `logo_opacity`, `logo_pixelated`, `pixel_size`, `max_dim`, `orb_enabled`, `speed`) and automatic desktop/mobile logo switching via `g_Screen`.

- **FPS:** Configure static `15`, `30`, or `60` FPS in Wallpaper Engine's Performance settings (WE handles fullscreen/maximized/battery auto-pause automatically).
- **Workshop publish & Android 17 `.mpkg` export:** See [wallpaper-engine/README-WE.md](wallpaper-engine/README-WE.md) for step-by-step instructions to open `wallpaper-engine/` in the Windows Wallpaper Engine Editor, verify Desktop + Mobile previews, publish to Steam Workshop, and export `.mpkg` for Android 17.

---

## Repository Layout & Verification

```text
assets/logos/              12 source monochrome white PNGs (4 sygnets, 4 PL, 4 EN)
assets/logo_atlas.png      Generated 2048x2048 atlas with 4px transparent gutters
shaders/swirl_core.glsl    Canonical swirl + Bayer4 + logo composite math
shaders/atlas_layout.json  Generated atlas slot UVs and intrinsic aspect ratios
tools/                     Atlas builder, dual-target shader emitter, WE validator + tests
wallpaper-engine/          Complete Wallpaper Engine Scene (Windows & Android 17)
linux-runner/              Native Rust Wayland/X11/GLES3 runner + tests + systemd unit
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
