# Migration from Wallpaper Engine to Shared Native Rust Library & Cross-Platform Apps — Design

## Intent & Why

Replace Wallpaper Engine (`wallpaper-engine/`) completely with a **shared native Rust library (`swirl-core`)** powering standalone native apps for **Linux**, **Windows**, and **Android 15+** — distributed from **one single GitHub Releases link** so every KNPiMI club peer can grab the right installer for their device in one place.

Previously, Windows and Android relied on Wallpaper Engine, which introduced paid Steam/app bloat, a separate Steam Workshop + Windows-only `.mpkg` export pipeline, and static-only FPS on Windows/Android. Meanwhile, [linux-runner/](file:///home/moozek/Projekty/swirl-wallpaper__worktrees/feat-we-to-native-migration/linux-runner) already contains ~1,900 LOC of mostly portable Rust (`config`, `fps`, `gl_renderer`) that can be extracted into a shared core library and paired with thin native platform hosts, desktop systray + on-demand Settings UI, and an Android 15+ live-preview wallpaper app.

---

## Goals, Non-Goals & Anti-Goals

### Goals
- **One single download place for KNPiMI peers:** A unified GitHub Actions release pipeline publishes native Linux, Windows, and Android 15+ artifacts together on one GitHub Release page.
- **Zero Wallpaper Engine dependency:** Remove `wallpaper-engine/`, `tools/validate_we.py`, `tools/tests/test_validate_we.py`, and WE shader emission completely.
- **Shared native Rust core (`swirl-core`):** One canonical library owning the 14 visual settings + `FpsMode`, palette/brand/logo-slot resolution, `FpsController` (`Auto` 15↔30/60 + 0 FPS occluded + static 15/30/60), `PointerState` (exponential smoothing, 1.5s fade-out, 360s wrap, 0.1s dt clamp), `PowerSource`, embedded `2048×2048` `logo_atlas.png` (`GL_R8`), and `GlRenderer` (`glow`).
- **Single-source-of-truth shader math:** `shaders/swirl_core.glsl` + `shaders/atlas_layout.json` emit both `#version 300 es` (shared by Linux and Android 15+) and `#version 330 core` (Windows WGL), maintaining bit-for-bit visual fidelity with the existing parity-tested swirl and responsive monochrome branding.
- **Desktop systray + on-demand Settings UI (Linux & Windows):**
  - Right-click tray quick-menu (Preset, Club Logo, Language, FPS Mode, Startup-with-Windows on Windows, Settings…, Quit).
  - Lightweight Settings window spawned on demand (`swirl-wallpaper settings`) exposing all 14 controls + FPS mode + live apply, freeing 100% of GUI memory on close so the 24/7 wallpaper daemon stays ~10–15 MB RAM.
  - Existing `config.toml` and `swirl-wallpaper set` / `show` CLI stay intact and synced on both desktops.
- **Native Windows runner (`swirl-windows`):** Single standalone `.exe` (no external DLLs) running behind desktop icons via `WorkerW`, WGL OpenGL 3.30 core, independent per-monitor aspect ratio & Per-Monitor DPI v2, unobstructed-desktop pointer orb, fullscreen/lock-screen 0 FPS occlusion pause, `GetSystemPowerStatus` AC/battery `Auto` FPS, Win32 systray, and optional Start-with-Windows toggle.
- **Native Android 15+ app (`swirl-android` + `android/`):** Standalone APK (`minSdk = 35`, `targetSdk = 35`) wrapping `swirl-core` as a 16 KB ELF page-aligned JNI `cdylib`, providing a `WallpaperService` with `Surface.setFrameRate()` true `Auto` FPS + LTPO scaling and a launcher `MainActivity` (also `android:settingsActivity`) with edge-to-edge live shader preview, all 14 controls + FPS mode, and a **"Set as Wallpaper"** button.
- **Full Linux backwards compatibility:** Preserve existing Wayland (`wlr-layer-shell`), X11 fallback, `--preview`, `--render-frame`, `set`/`show` CLI, `systemd --user` unit, `install.sh`, and pixel-parity tests, while gracefully skipping the systray if no StatusNotifier tray host exists.

### Non-Goals
- Keeping Wallpaper Engine compatibility or `.mpkg` / Steam Workshop export.
- Supporting Android < 15 (API < 35), macOS, or iOS.
- WebView / Electron / Tauri UIs or pre-rendered video wallpapers.
- Play Store or Microsoft Store publishing (direct download from GitHub Releases).
- Paid Authenticode / EV Windows code signing (unsigned Windows `.exe` SmartScreen prompt is documented plainly for peers).

### Anti-Goals
- **Resident GUI RAM bloat:** Never keep an `egui`/windowing toolkit initialized inside the 24/7 wallpaper daemon process when Settings is closed.
- **Breaking Linux sessions without a tray:** On minimal Wayland compositors without `StatusNotifierWatcher`, the Linux daemon must continue running cleanly with a single stderr notice (and support `--no-tray`).
- **Stretched multi-monitor Windows wallpapers:** Never render one stretched quad across mixed landscape/portrait Windows monitors; render each monitor's viewport/aspect ratio independently.
- **Android 15+ compliance failures:** Never ship non-16 KB page-aligned `.so` binaries or UI clipped behind Android 15+ edge-to-edge system bars.
- **Invasive Windows mouse hooks:** Avoid global `WH_MOUSE_LL` hooks (AV false-positive risk); use lightweight cursor polling + `WindowFromPoint` desktop hit-testing.

---

## Constraints

1. **Development host environment:** Local development runs on Linux x86_64 (`rustc`, Mesa headless EGL, `glslangValidator` available locally). Native Windows execution cannot run locally (verified via unit tests, optional cross-check, and GitHub Actions `windows-latest` builds). Android APK compilation requires Android SDK 35, Android NDK (r28+ recommended for native 16 KB alignment), and `cargo-ndk` (installed locally when testing on device and automated in GitHub Actions `ubuntu-latest`).
2. **Android 15+ (API 35+) platform requirements:**
   - Native `.so` libraries must use 16 KB ELF `LOAD` segment alignment (`-C link-arg=-Wl,-z,max-page-size=16384`, uncompressed `jniLibs` in APK).
   - Activities default to edge-to-edge display and must handle `WindowInsets` cleanly.
   - `WallpaperService.Engine` surfaces and EGL contexts can be destroyed and recreated on rotation, fold/unfold, or lock/unlock — `GlRenderer` must initialize and drop cleanly on the EGL thread across recreations.
3. **Windows 11 24H2+ `Progman`/`WorkerW` changes:** Recent Windows 11 builds changed desktop window parenting (`SHELLDLL_DefView` may remain a direct child of `Progman` with `WorkerW` nested inside `Progman` rather than as a top-level sibling). The Windows host must detect both Win10/early-Win11 and Win11 24H2+ topologies and recover when `Explorer.exe` restarts (`TaskbarCreated`).
4. **Windows WGL OpenGL 3.30 Core:** Desktop WGL expects `#version 330 core` GLSL (no ES `precision highp` statements) and requires an explicit 3.3 Core context via `wglCreateContextAttribsARB`.
5. **Single-binary desktop experience:** On both Linux and Windows, one `swirl-wallpaper` executable serves daemon mode, `set`, `show`, `settings` (on-demand GUI), and `--preview` (plus `--render-frame` on Linux).

---

## Approaches Considered

Pure-Rust Android without Kotlin was ruled out upfront (Android requires a JVM `WallpaperService` subclass registered in `AndroidManifest.xml`), and WebView/Tauri Settings UIs were ruled out as unnecessary bloat. Three rendering/packaging approaches were evaluated:

| Approach | Summary | Tradeoffs |
|---|---|---|
| **1. `glow` + GLES 3.00 (Linux & Android 15+) + WGL GL 3.30 Core (Windows) *(Chosen)*** | Reuse existing `GlRenderer` (`glow`) and `#version 300 es` shader untouched on Linux and Android 15+; emit a tiny `#version 330 core` variant for Windows WGL; shared on-demand `egui` Settings window. | **Pros:** Lowest 24/7 daemon RAM (~10–15 MB desktop, ~15–25 MB Android), fastest migration preserving working Linux GLES3 + parity tests, single standalone `.exe` on Windows with zero external DLLs. **Cons:** Relies on Windows GPU OpenGL 3.3 drivers (great on NVIDIA/AMD/modern Intel; ARM64/legacy iGPUs rely on Microsoft's OpenGL-on-D3D12 compatibility pack). |
| **2. `glow` + Bundled ANGLE on Windows** | Identical to Approach 1 on Linux/Android, but Windows loads `libEGL.dll` + `libGLESv2.dll` (ANGLE over D3D11) to run exact `#version 300 es` everywhere. | **Pros:** Single GLES 3.00 shader dialect across all 3 platforms; D3D11 driver safety on Windows Intel/ARM64. **Cons:** Windows ships as a `.zip`/installer with ~4–5 MB of ANGLE DLLs instead of one standalone `.exe`. |
| **3. `wgpu` Unified Backend (WGSL)** | Rewrite `GlRenderer` to `wgpu` and port `swirl_core.glsl` to WGSL for native DX12/DX11, Vulkan, and GLES. | **Pros:** Single `.exe` on Windows with native DX12/DX11 and single WGSL shader. **Cons:** +6–12 MB binaries, higher 24/7 daemon RAM (~30–60 MB), and full rewrite of the already-working Linux EGL/GLES3 renderer and tests. |

**Why Approach 1 was chosen:** Preserves the project's core anti-bloat ethos (lowest RAM, single-file `.exe` on Windows, zero redundant dependencies) while reusing the battle-tested `GlRenderer` and GLES 3.00 shader directly on Linux and Android 15+.

---

## Decided Design

### Workspace & Repository Layout

Convert the standalone `linux-runner/` crate into a Cargo workspace at the repository root while removing `wallpaper-engine/` and WE validator tooling:

```text
Cargo.toml                        # Workspace root (members: crates/*)
assets/
  logos/                          # 12 source monochrome white PNGs (unchanged)
  logo_atlas.png                  # Generated 2048x2048 atlas (unchanged)
shaders/
  swirl_core.glsl                 # Canonical swirl + Bayer4 + logo composite math (unchanged math)
  atlas_layout.json               # Generated atlas UV/aspect metadata (unchanged)
tools/
  build_atlas.py                  # Unchanged
  emit_shaders.py                 # Simplified: emits gles300 + gl330 into crates/swirl-core/shaders/
  tests/                          # test_build_atlas.py + updated test_emit_shaders.py
crates/
  swirl-core/                     # Shared Rust library (rlib)
    shaders/
      gles300/swirl.{vert,frag}   # Generated #version 300 es (Linux + Android 15+)
      gl330/swirl.{vert,frag}     # Generated #version 330 core (Windows WGL)
    src/
      lib.rs
      config.rs                   # CoreConfig (14 visual settings + FpsMode), presets, validation, TOML
      fps.rs                      # FpsController + PointerState (unchanged behavior)
      power.rs                    # PowerSource enum (Ac | Battery)
      gl_renderer.rs              # GlRenderer, RenderParams, ShaderProfile (Gles300 | Gl330)
  swirl-desktop-ui/               # Shared on-demand egui/eframe Settings window (Linux & Windows)
  swirl-linux/                    # Binary `swirl-wallpaper`: Wayland, X11, preview, headless, CLI, ksni tray, settings
    systemd/swirl-wallpaper.service
    config.example.toml
  swirl-windows/                  # Binary `swirl-wallpaper.exe`: WorkerW, WGL, multi-monitor/DPI, Win32 tray, settings, CLI
  swirl-android/                  # cdylib `libswirl_android.so`: JNI bindings to swirl-core (16 KB aligned)
android/                          # Android 15+ Kotlin + Gradle project (minSdk 35, targetSdk 35)
  app/src/main/
    AndroidManifest.xml
    res/xml/swirl_wallpaper.xml
    kotlin/pl/knpimi/swirl/
      NativeBridge.kt             # JNI declarations
      SwirlWallpaperService.kt    # WallpaperService + EGL14 + Surface.setFrameRate()
      MainActivity.kt             # Edge-to-edge Compose UI: live preview + settings + "Set as Wallpaper"
      ConfigStore.kt              # Canonical config.toml persistence + live change broadcast
.github/workflows/
  ci.yml                          # Automated checks on push/PR (Linux, Windows, Android 15+)
  release.yml                     # Unified single-link GitHub Release on v* tag
install.sh                        # Updated to build/install crates/swirl-linux
```

### Shared Core Library (`crates/swirl-core`)
- **`CoreConfig` (in `swirl-core::config`):** Contains the 14 visual settings (`palette_preset`, `color_from`, `color_to`, `logo_brand`, `logo_language`, `logo_layout`, `logo_position`, `logo_scale`, `logo_opacity`, `logo_pixelated`, `pixel_size`, `max_dim`, `orb_enabled`, `speed`) plus `fps_mode`. Exposes `from_toml_str`, `to_toml_string`, `save_atomic`, `clamp_and_warn`, `resolve_colors`, `resolve_brand`, `resolve_logo_slot`, and `parse_hex_color`.
- **Platform config wrappers:**
  - `swirl-linux` wraps `#[serde(flatten)] pub core: CoreConfig` with `pub backend: BackendChoice`, preserving 100% file-format compatibility with existing `~/.config/swirl-wallpaper/config.toml` files.
  - `swirl-windows` uses `CoreConfig` directly at `%APPDATA%\swirl-wallpaper\config.toml` (Startup-with-Windows is stored natively in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` rather than duplicating state in TOML).
  - `android/` persists `CoreConfig` as `config.toml` inside `context.filesDir` and passes the TOML string straight into `swirl-core::CoreConfig::from_toml_str` over JNI — zero duplicated preset/clamping/validation logic in Kotlin!
- **Dual GLSL Emitter & `GlRenderer`:**
  - `tools/emit_shaders.py` generates both `gles300/swirl.{vert,frag}` (`#version 300 es` + `precision highp`) and `gl330/swirl.{vert,frag}` (`#version 330 core`, no `precision` qualifiers) from the same `shaders/swirl_core.glsl` + `shaders/atlas_layout.json`.
  - `GlRenderer::new_with_profile(gl, profile)` selects `ShaderProfile::Gles300` (default on Linux/Android) or `ShaderProfile::Gl330` (default on Windows). Embedded `logo_atlas.png` uploads as `GL_R8` with mipmaps on all 3 platforms (~4 MB base + mipchain ≈ 5.3 MB VRAM).

### Desktop Systray & On-Demand Settings Window (Linux & Windows)

- **Process separation for zero daemon RAM bloat:**
  - The 24/7 wallpaper daemon hosts only the lightweight systray icon + menu.
  - Selecting **Settings…** spawns `std::env::current_exe()` with the `settings` subcommand (passing `--config <path>` if set).
  - The `settings` subcommand acquires a per-user single-instance lock (Unix flock/socket in `$XDG_RUNTIME_DIR`; Windows named mutex `Local\swirl-wallpaper-settings`), shows an `egui`/`eframe` window with all 14 controls + FPS mode (+ Linux `backend` / Windows `Start with Windows`), writes `config.toml` atomically on change (debounced ~150ms for sliders, immediate for toggles/dropdowns), and triggers live reload on the running daemon. Closing the window exits the subprocess, releasing 100% of GUI memory.
- **Tray icon & menu (shared UX on Linux & Windows):**
  - Icon embedded from `assets/logos/knpimi_sygnet.png` (downscaled cleanly at build/init to 32×32 RGBA).
  - Menu items:
    - **Settings…** (spawns `swirl-wallpaper settings`)
    - **Preset ▸** (`KNPiMI`, `WebDev`, `Data&AI`, `CyberSec`, `OLED Dark`, `Custom`)
    - **Club Logo ▸** (`Auto (Match Preset)`, `KNPiMI`, `WebDev`, `Data&AI`, `CyberSec`, `None`)
    - **Language ▸** (`PL`, `EN`)
    - **FPS Mode ▸** (`Auto`, `15`, `30`, `60`)
    - **Start with Windows** checkbox *(Windows only)*
    - **Quit**
  - Clicking a tray quick-menu item updates `config.toml` atomically and reloads the daemon immediately (no Settings window needed for quick club-section switches).
- **Linux tray integration (`swirl-linux`):**
  - Uses `ksni` (pure-Rust D-Bus StatusNotifierItem, zero GTK/AppIndicator runtime dependency) on a background thread that notifies the Wayland/X11 `poll()` loop via a pipe/eventfd on reload or quit.
  - Gracefully degrades when no D-Bus session bus or `StatusNotifierWatcher` is present (logs a single warning to stderr and keeps rendering). Disabled explicitly with `--no-tray`.

### Native Windows Runner (`crates/swirl-windows`)

- **Single-instance & lifecycle:**
  - Named mutex `Local\swirl-wallpaper-daemon` prevents multiple wallpaper daemons. Double-clicking `swirl-wallpaper.exe` when a daemon is already running launches the `settings` window instead of silently failing or spawning a duplicate.
  - Hidden message-only window (`swirl-wallpaper-ipc`) receives reload notifications (`RegisterWindowMessageW("SwirlWallpaperReload")` / `WM_COPYDATA`) from `swirl-wallpaper set` and `swirl-wallpaper settings`, replacing Unix `SIGHUP` + PID files.
  - Clean exit restores the static desktop backdrop via `SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, NULL, SPIF_SENDCHANGE)` so no stale frame lingers.
- **Desktop hosting (`WorkerW`):**
  - Sends `0x052C` (`WM_SPAWN_WORKER`) to `Progman` with `SendMessageTimeoutW`.
  - Resolves target parent across both legacy Win10/early-Win11 (sibling `WorkerW` behind the `WorkerW` owning `SHELLDLL_DefView`) and Win11 24H2+ (`WorkerW` child inside `Progman` behind `SHELLDLL_DefView`).
  - Subscribes to `RegisterWindowMessageW("TaskbarCreated")` to detect `Explorer.exe` restarts and re-attach automatically.
- **Multi-monitor, DPI & WGL rendering:**
  - Sets `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2` at process start.
  - Enumerates physical monitor rects via `EnumDisplayMonitors`, covers the virtual desktop behind icons, and renders each monitor in its own GL viewport/scissor (`glViewport` + `glScissor`) using that monitor's physical `(width, height)` — so a portrait side monitor automatically gets the 1:1 sygnet while a landscape primary monitor gets the horizontal `PL`/`EN` logo.
  - Re-enumerates monitors on `WM_DISPLAYCHANGE`.
  - Creates a WGL OpenGL 3.3 Core context (`wglCreateContextAttribsARB`) with `wglSwapIntervalEXT(0)` and sleeps cleanly between frames with `MsgWaitForMultipleObjectsEx` (zero busy-spinning).
- **Pointer orb, occlusion & power:**
  - Samples `GetCursorPos` during active/idle ticks and checks `WindowFromPoint` matches desktop classes (`Progman`, `WorkerW`, `SHELLDLL_DefView`, `SysListView32`); converts cursor coordinates to the hovered monitor's normalized `[0, 1]` UV and feeds `PointerState` + `FpsController`.
  - Pauses to `0` FPS when `SHQueryUserNotificationState` reports fullscreen/D3D (`QUNS_RUNNING_D3D_FULL_SCREEN`, `QUNS_BUSY`), when a non-desktop foreground window covers all monitors, or when the session is locked (`WTSRegisterSessionNotification` → `WTS_SESSION_LOCK` / `WTS_SESSION_UNLOCK`).
  - Polls `GetSystemPowerStatus` every 2 seconds (`ACLineStatus == 0` → `PowerSource::Battery`, else `PowerSource::Ac`) for true `Auto` 15↔30/60 FPS.
- **CLI & Autostart:**
  - Supports `swirl-wallpaper.exe` (daemon + tray), `set`, `show`, `settings`, `--preview --size WxH`, `--config`, `--no-tray`.
  - **Start with Windows** toggles `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\SwirlWallpaper` pointing to the current `.exe` path.
  - Uses `#![windows_subsystem = "windows"]` with console attachment (`AttachConsole(ATTACH_PARENT_PROCESS)`) for CLI subcommands (`set`, `show`, `--help`) so double-clicking from Explorer never flashes a black terminal window while terminal invocations still print normal stdout/stderr.

### Native Android 15+ App (`crates/swirl-android` + `android/`)

- **Target platform & packaging:**
  - `minSdk = 35`, `targetSdk = 35`, `compileSdk = 35` (Android 15+, forward-compatible with Android 16/17).
  - Release APK ships `arm64-v8a` (keeps APK compact, ~2–4 MB); debug/local builds can include `x86_64` for emulator testing.
  - Enforces **16 KB ELF page alignment** via `-C link-arg=-Wl,-z,max-page-size=16384` (and `jniLibs.useLegacyPackaging = false`) and verifies alignment in CI with `readelf -l`.
- **Rust `cdylib` JNI contract (`crates/swirl-android`):**
  - Thin `jni` wrapper around an opaque `SwirlEngine` struct owning `GlRenderer` (`ShaderProfile::Gles300`), `CoreConfig`, `FpsController`, and `PointerState`:
    - `nativeCreate(configToml: String): Long` — loads GLES 3.0 functions via `eglGetProcAddress` on the caller's current EGL context, compiles shader, uploads `GL_R8` atlas, parses config.
    - `nativeDestroy(handle: Long)` — deletes GL resources while context is current and frees state.
    - `nativeUpdateConfig(handle: Long, configToml: String)` — parses and applies updated TOML live.
    - `nativeResize(handle: Long, width: Int, height: Int)` — updates viewport dimensions (re-resolving sygnet vs horizontal slot automatically at `aspect >= 1.2`).
    - `nativeOnTouch(handle: Long, nx: Float, ny: Float)` — feeds normalized touch coordinates to `PointerState` and ramps `FpsController`.
    - `nativeSetOccluded(handle: Long, occluded: Boolean)` — toggles `0` FPS pause state.
    - `nativeStepAndRender(handle: Long, dtSec: Double, onBattery: Boolean): Int` — steps animation/orb, draws one frame, and returns target FPS (`0`, `15`, `30`, or `60`).
- **Live Wallpaper Service (`SwirlWallpaperService.kt`):**
  - Dedicated render thread per `Engine` managing `EGL14` ES 3.0 display/config/context/surface; cleanly calls `nativeDestroy` before surface/context teardown and `nativeCreate` on recreation (surviving rotation, fold/unfold, and lock/unlock).
  - Calls `Surface.setFrameRate(fps.toFloat(), Surface.FRAME_RATE_COMPATIBILITY_DEFAULT, Surface.CHANGE_FRAME_RATE_ONLY_IF_SEAMLESS)` whenever `nativeStepAndRender` returns a new non-zero target FPS so LTPO displays scale refresh rate natively.
  - True sleep pacing between frames (`wait(intervalMs)` on render monitor) and indefinite wait (`0` FPS) when `onVisibilityChanged(false)` or `nativeStepAndRender` returns `0`, waking immediately on visibility restore, touch, resize, or config update.
  - Reads `BatteryManager` (`EXTRA_PLUGGED`) and `PowerManager.isPowerSaveMode` (charging/plugged without power-saver → `Ac` 60 FPS active; discharging or power-saver → `Battery` 30 FPS active).
  - Registers `onTouchEvent` (`ACTION_DOWN` / `ACTION_MOVE`) to drive the Gaussian touch orb (fades cleanly after 1.5s stillness via `PointerState`).
- **Launcher & Settings Activity (`MainActivity.kt`):**
  - Serves as both app-drawer `MAIN/LAUNCHER` activity and `android:settingsActivity` in `res/xml/swirl_wallpaper.xml`.
  - Edge-to-edge Jetpack Compose (`enableEdgeToEdge()`, `WindowInsets.safeDrawing`) layout:
    - Live shader preview viewport (`SurfaceView` running the exact same `NativeBridge` + `SwirlEngine` handle, responding to touch and config changes in real time).
    - Scrollable settings panel exposing all 14 visual controls (including custom hex/RGB color pickers when `Custom` is selected) + `FPS Mode` (`Auto` / `15` / `30` / `60`) + Reset to Defaults.
    - Prominent **"Set as Wallpaper"** button launching `WallpaperManager.ACTION_CHANGE_LIVE_WALLPAPER` pre-targeted at `SwirlWallpaperService` (with fallback to `ACTION_LIVE_WALLPAPER_CHOOSER` on OEMs that restrict direct intents).
  - Saves changes atomically to `context.filesDir/config.toml` and broadcasts live updates to any running `SwirlWallpaperService.Engine`.

### Unified Single-Link Release Pipeline (`.github/workflows/`)

- **`ci.yml` (push & PR):**
  - **Linux (`ubuntu-latest`):** Python unit tests (`test_build_atlas.py`, `test_emit_shaders.py` validating both GLES 3.00 and GL 3.30 with `glslangValidator`), `cargo test --workspace --exclude swirl-windows --exclude swirl-android`, `cargo clippy -- -D warnings`, headless GLES3 pixel-parity tests.
  - **Windows (`windows-latest`):** `cargo test -p swirl-core -p swirl-desktop-ui -p swirl-windows`, `cargo clippy -p swirl-windows --all-targets -- -D warnings`, `cargo build --release -p swirl-windows`.
  - **Android 15+ (`ubuntu-latest`):** Install Android SDK 35 + NDK + `cargo-ndk` + `aarch64-linux-android`, build `libswirl_android.so`, assert `LOAD` segment `Align == 0x4000` (16 KB) via `readelf -l`, build APK via Gradle (`assembleDebug` + unit tests).
- **`release.yml` (tag push `v*` or manual dispatch):**
  - Builds all three release artifacts in parallel and publishes **one GitHub Release** containing:
    - `swirl-wallpaper-<tag>-linux-x86_64.tar.gz` (binary + `install.sh` + `swirl-wallpaper.service` + `config.example.toml`)
    - `swirl-wallpaper-<tag>-windows-x86_64.exe` (single standalone executable)
    - `swirl-wallpaper-<tag>-android15-arm64.apk` (signed with release keystore from GitHub Actions secrets `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD`)
  - `README.md` links KNPiMI peers directly to the single GitHub Releases page with concise install steps for Linux, Windows, and Android 15+.

---

## Explicit Calls Made by Designer (Reviewable by User)

The following defaults were selected to keep the architecture cohesive and can be adjusted before planning:

1. **On-demand `egui` subprocess for desktop Settings (`swirl-wallpaper settings`):** Keeps one shared Rust Settings UI across Linux and Windows while guaranteeing 0 bytes of resident GUI RAM in the 24/7 wallpaper daemon.
2. **Linux systray via `ksni` (D-Bus StatusNotifierItem):** Pure Rust with zero GTK/AppIndicator runtime dependency; degrades gracefully if a compositor has no tray host; opt-out via `--no-tray`.
3. **Windows pointer tracking via cursor polling + `WindowFromPoint`:** Avoids global `WH_MOUSE_LL` hooks to minimize antivirus/SmartScreen false positives while keeping the orb restricted to unobstructed desktop space.
4. **Canonical `config.toml` on Android too:** Android saves `config.toml` in `context.filesDir` and passes it to `swirl-core` over JNI so preset colors, clamping, and validation live in one single place (Rust).
5. **Android release ABI (`arm64-v8a` only for release APK, `x86_64` for debug):** Keeps peer APK downloads small (~2–4 MB) since all Android 15+ phones are 64-bit ARM.
6. **Android application ID (`pl.knpimi.swirl`):** Namespaced to KNPiMI (`knpimi.github.io`) with release signing configured via GitHub Actions keystore secrets.
7. **Single-instance relaunch behavior on Windows:** Double-clicking `swirl-wallpaper.exe` while it is already running opens the Settings window instead of spawning a second daemon or silently exiting.
8. **GitHub Releases as the single distribution link:** Automated via `.github/workflows/release.yml` so releasing a new version builds Linux, Windows, and Android 15+ from one git tag.

---

## Verification Strategy

- **Core & shader verification (Linux local + CI):**
  - `python3 -m unittest discover -s tools/tests -v` confirming `glslangValidator` compiles both `#version 300 es` and `#version 330 core` shaders cleanly with identical atlas UVs and uniform-control-flow logo sampling.
  - `cargo test` across `swirl-core`, `swirl-desktop-ui`, and `swirl-linux` including existing `parity_render.rs` (99.5%+ pixel parity, 0s == 360s loop seam, portrait 9:20 sygnet & orb circularity, widescreen PL/EN, ultrawide clamping, OLED black band, pixelated mode) and `cli_smoke.rs` (`set`, `show`, `install.sh`).
- **Desktop systray & Settings verification:**
  - Automated tests for config round-trip, live-reload IPC/SIGHUP signaling, and single-instance lock behavior.
  - Manual smoke test on local Linux Wayland desktop: verify tray icon + quick menu + Settings window live apply + daemon RSS returns to baseline after closing Settings.
- **Windows verification (CI `windows-latest` + manual on Windows 11):**
  - CI builds release `.exe`, runs unit tests (`WorkerW` topology selection helper, monitor rect/DPI UV mapping, occlusion/power logic, `CoreConfig` round-trip, CLI `set`/`show` smoke test), and `clippy -D warnings`.
  - Manual smoke test on Windows 11 (including 24H2+): verify wallpaper renders behind icons across mixed monitors, survives `Explorer.exe` restart, pauses on fullscreen app/lock screen, responds to tray + Settings + Startup toggle.
- **Android 15+ verification (CI + real device / emulator):**
  - CI compiles `aarch64-linux-android` `libswirl_android.so`, verifies `readelf -l` 16 KB (`0x4000`) alignment, builds APK, and runs Kotlin unit tests (`ConfigStore`, TOML round-trip).
  - Manual smoke test on Android 15+ device: sideload APK, verify edge-to-edge live preview + settings + **"Set as Wallpaper"**, rotation/foldable resize, touch orb + 1.5s fade-out, lock/app-switch 0 FPS pause, and LTPO refresh scaling.

---

## What's Left to the Builder

- Exact crate versions and feature flags (`egui`/`eframe`, `ksni`, `tray-icon` vs raw `Shell_NotifyIconW`, `windows`, `jni`, `single-instance`/OS primitives, Jetpack Compose BOM & Gradle plugin versions).
- Exact Win32 `WorkerW` enumeration implementation, dummy-window WGL extension bootstrap (`wglChoosePixelFormatARB` / `wglCreateContextAttribsARB`), and hidden IPC message-window wiring.
- Exact Kotlin Compose component breakdown and color-picker control styling inside `MainActivity.kt`.
- Exact JNI thread-safety guards ensuring `GlRenderer` methods execute strictly on the owning EGL thread while config updates arrive from the UI thread.
- Exact release tarball / `install.sh` path updates for the new `crates/swirl-linux` workspace layout.
