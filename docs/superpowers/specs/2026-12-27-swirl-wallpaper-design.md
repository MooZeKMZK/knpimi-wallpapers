# Universal Dithered Swirl Animated Wallpaper — Design

## Intent & Why

Build a universal, ultra-lightweight animated wallpaper for **Android 17**, **Windows**, and **Linux** inspired by [swirlRenderer.ts](file:///home/moozek/WebstormProjects/knpimi.github.io/src/components/swirlRenderer.ts), branded for the **KNPiMI** student science club and its sections (**WebDev**, **Data&AI**, **CyberSec**) using the club's official identity assets from [knpimi.github.io/public](file:///home/moozek/WebstormProjects/knpimi.github.io/public) and [identityLogos.ts](file:///home/moozek/WebstormProjects/knpimi.github.io/src/lib/identityLogos.ts).

The reference swirl renders a distinctive low-resolution, crisp-upscaled procedural field: three counter-rotating analytical conic-gradient layers (24s CW, 18s CCW off-center, 30s CW double-lobe off-center; seamless 360-second loop) plus a smooth Gaussian pointer-following orb, screen-blended, quantized into 4 palette bands (`#2e64ae` → `#9f64a6`), and shaded with 4×4 Bayer ordered dithering on a virtual pixel grid (`PIXEL_SIZE = 4`, capped at 640px).

Users across phones and desktops deserve **lossless visual quality at the lowest possible runtime cost** (CPU, GPU, RAM, battery) — without the compression mush of video loops or the 150–300 MB browser RAM tax of web wallpapers — plus configurable and (where supported) dynamically scaling frame rates across **15 / 30 / 60 FPS**, and clean, responsive club/section branding.

---

## Goals, Non-Goals & Anti-Goals

### Goals
- **Visual fidelity:** Pixel-accurate GPU port of [swirlRenderer.ts](file:///home/moozek/WebstormProjects/knpimi.github.io/src/components/swirlRenderer.ts) — exact 3 conic swirl layers, Gaussian pointer/touch orb, 4-band linear palette, and 4×4 Bayer ordered dithering on a crisp nearest-neighbor virtual pixel grid.
- **Responsive monochrome white club logos:** Built-in selectable branding for `None`, `KNPiMI`, `WebDev`, `Data&AI`, and `CyberSec`, using monochrome white assets from `knpimi.github.io/public/png/`:
  - **Widescreen / landscape** (`aspect >= 1.2`, e.g., 16:9, 16:10, 21:9): monochrome white **horizontal logo with text** (`PL` or `EN` selectable).
  - **Mobile / portrait / square** (`aspect < 1.2`, e.g., Android 17 phones, vertical monitors, narrow foldables): monochrome white **1:1 sygnet** (language-neutral).
  - Single-pass GPU texture atlas (~2–4 MB VRAM total, <300 KB compressed on disk, zero cost when set to `None`) so portrait/landscape switching works automatically per screen/monitor without reloading assets.
- **Universal aspect-ratio support:** Renders cleanly without squishing, stretching, or cropping on vertical Android 17 phones (e.g., 9:20), foldables, 16:9 desktops, 4K monitors, and 21:9+ ultrawides.
- **Single source of truth for shader math:** One canonical swirl + logo-composite core generates/feeds both platform targets so visual behavior stays locked in sync.
- **User configurability:**
  - Palette presets matching club identity (`KNPiMI`, `WebDev`, `Data&AI`, `CyberSec`, `OLED Dark`, `Custom`) plus custom `color_from` / `color_to` pickers.
  - Logo controls: brand (`Auto (Match Preset)` default / `KNPiMI` / `WebDev` / `Data&AI` / `CyberSec` / `None`), language (`PL` / `EN`), layout override (`Auto` / `Horizontal` / `Sygnet`), scale, opacity, position (`Center` or corners), and optional `Match Pixel Grid` toggle (crisp anti-aliased by default).
  - Swirl controls: virtual pixel size (`PIXEL_SIZE`, default `4`), max virtual dimension (`640`), pointer/touch orb toggle, animation speed.
  - Frame rate mode: **`Auto` (15 ↔ 30 ↔ 60 FPS)** where the host owns the render loop (Linux native runner), and **static configurable `15 / 30 / 60 FPS`** where the host controls master FPS (Wallpaper Engine on Windows & Android 17).
- **Lowest runtime cost:** Single-pass ALU-only swirl + 1-tap atlas lookup, tiny RAM footprint (~10–15 MB on native Linux runner), zero busy-waiting, and 0 FPS sleep when occluded/invisible.
- **End-to-end verifiable on Linux:** Headless GLES3 compilation + pixel-parity validation against `swirlRenderer.ts`'s reference math, atlas generation & bounds verification, live desktop preview mode, and WE shader compatibility lint checks.

### Non-Goals
- Pre-rendered video wallpapers (MP4/WebM) — destroys 4×4 Bayer dithering under 4:2:0 lossy compression, fixed aspect ratio, large files, and higher decoder battery/RAM cost.
- Web / HTML5 Canvas wallpapers — unsupported on Wallpaper Engine for Android and incurs Chromium/CEF RAM overhead on desktop.
- Standalone native Windows (`WorkerW`) executable or standalone native Android Live Wallpaper APK (ruled out by selecting Option 1).
- University (`PK`) or sponsor (`Botland`) logos, vertical-with-text variants, audio reactivity, or clocks/widgets.
- Compiling Wallpaper Engine's proprietary Android `.mpkg` binary natively on Linux (Wallpaper Engine's Windows desktop app is required for `.mpkg` export and Steam Workshop publishing).

### Anti-Goals
- **Blurry upscaling or sub-pixel Bayer shimmer:** Every virtual pixel cell in the swirl must be a sharp, uniform color block with Bayer coordinates locked to virtual pixel indices.
- **Distorted geometry or stretched logos:** Swirl circles/orbs must remain circular, and horizontal/sygnet logos must preserve their exact intrinsic aspect ratios on every screen shape.
- **Bloated logo VRAM on Android 17:** Never load 12 raw 2048px/2400px RGBA PNGs (~120 MB uncompressed VRAM); pack all 12 monochrome masks into one compact atlas.
- **Fake throttling that burns full GPU power:** Never busy-loop or render at 60/120 Hz while merely stepping shader time at 15 FPS when true render throttling is available.
- **Mobile GLES 3.0 breakage:** Shipping desktop-forgiving shader syntax that fails Android's strict GLES 3.0 compiler inside Wallpaper Engine.
- **Desktop-environment lock-in on Linux:** Relying on COSMIC-only private APIs instead of standard `wlr-layer-shell` + X11 fallback.

---

## Constraints

1. **Wallpaper Engine Android format restriction:** Wallpaper Engine on Android only supports **Scene** and **Video** wallpapers — not Web wallpapers.
2. **Wallpaper Engine FPS architecture:** A Wallpaper Engine Scene cannot programmatically change WE's master render FPS at runtime. Users configure static 15 / 30 / 60 FPS in WE's Performance settings, while WE handles automatic pausing on fullscreen apps, maximized windows, and battery saver.
3. **Wallpaper Engine shader dialect & Android GLES 3.0 strictness:** WE cross-compiles custom scene shaders to DX11 HLSL on Windows and GLSL ES 3.0 on Android (and runs under `linux-wallpaperengine` on Linux). Shaders must stick to WE-safe syntax (`vec2`/`vec3`/`vec4`, `CAST2`/`CAST3`/`CAST4`, `frac()`, `texSample2D()`, no `#elif`, no bitwise ops or dynamic array indexing — pure float math for the 4×4 Bayer threshold, and constant-index/branch-based atlas slot UV selection).
4. **Wallpaper Engine `.mpkg` export:** Authoring and validating the Scene source files happens on Linux, but final Steam Workshop upload and Android `.mpkg` export require opening the project once in the Windows Wallpaper Engine desktop app.
5. **Wayland input & occlusion model (Linux):** Under `wlr-layer-shell` (COSMIC, Hyprland, Sway, etc.), background surfaces only receive pointer events when the cursor is over unobstructed desktop space — not while hovering over other app windows. This naturally bounds pointer-orb activation to visible desktop interaction and avoids invasive global input grabs.
6. **Android 17 power & memory expectations:** Android 17 enforces stricter background RAM and resource-anomaly profiling; keeping the WE Scene single-pass with one compact atlas texture minimizes RAM and GPU footprint.

---

## Approaches Considered

Video and Web formats were eliminated upfront (video smears 4×4 Bayer dithering and fixes aspect ratio/FPS; Web cannot run on Android WE and embeds Chromium). Three shader-based approaches were evaluated:

| Approach | Summary | Tradeoffs |
|---|---|---|
| **1. Wallpaper Engine Scene + Native Linux Runner *(Chosen)*** | One shared GPU shader core + logo atlas powering (a) a Wallpaper Engine Scene for Windows, Android 17 (via WE `.mpkg`), and `linux-wallpaperengine`; and (b) a lightweight native Linux Wayland (`wlr-layer-shell`) + X11 GLES3 runner with true `Auto` (15↔30↔60) and static 15/30/60 FPS. | **Pros:** Smallest maintainable surface area; WE handles Windows/Android multi-monitor, fullscreen/battery auto-pause, settings UI, and Workshop distribution; Linux gets zero-Steam native performance and true `Auto` FPS. **Cons:** Windows/Android users need WE (~$4 Steam), static FPS on WE (no runtime `Auto` ramp), and one pass through Windows WE to export `.mpkg`/publish. |
| **2. Hybrid: WE Scene (Windows) + Native Android 17 APK + Native Linux Runner** | Shared shader core + atlas driving WE Scene for Windows, a standalone Android 17 `WallpaperService` APK (with `Surface.setFrameRate()` true `Auto` FPS), and a native Linux runner. | **Pros:** $0 install and true `Auto` FPS with LTPO refresh scaling on Android 17 & Linux, all buildable locally on Linux. **Cons:** Extra build/signing/distribution overhead maintaining a separate Android APK alongside the WE Scene. |
| **3. Full Native Everywhere** | Shared shader core + atlas wrapped in standalone native apps for Android 17, Linux, and Windows (`WorkerW`). | **Pros:** $0 for every user and true `Auto` FPS on all three OSes. **Cons:** Highest maintenance burden — Windows `WorkerW` injection is brittle across Windows 11 updates, mixed-DPI multi-monitor setups, fullscreen game detection, and SmartScreen signing. |

**Why Option 1 was chosen:** The user selected Option 1 to keep the project lean, lean on Wallpaper Engine where they already plan to use it (Windows and Android), and pair it with a clean native Linux solution — accepting static 15 / 30 / 60 FPS config where `Auto` isn't supported by the host.

---

## Decided Design

### What the User Decided
- **Visual identity:** Faithful port of [swirlRenderer.ts](file:///home/moozek/WebstormProjects/knpimi.github.io/src/components/swirlRenderer.ts) (3 counter-rotating conic swirl layers, Gaussian pointer/touch orb, crisp virtual pixelation, 4-band 4×4 Bayer ordered dithering).
- **Club logos:** Monochrome white club/section logos from `knpimi.github.io/public`: **horizontal with text (`PL` / `EN`) on widescreen**, and **1:1 sygnet on mobile/portrait**, covering KNPiMI + sections (`WebDev`, `Data&AI`, `CyberSec`) plus `None`.
- **Platform targets:** Android 17 (via Wallpaper Engine), Windows (via Wallpaper Engine), and Linux (native runner + `linux-wallpaperengine` compatibility).
- **Controls & behavior:** Configurable palette (default `#2e64ae` → `#9f64a6`, section presets, OLED dark preset, custom colors), pixel size, orb toggle, logo controls, and FPS mode (`Auto` 15↔30↔60 where supported, static 15/30/60 where not).
- **Architecture:** Option 1 (Wallpaper Engine Scene + Native Linux Runner).

### Canonical Shader Specification (Shared Core)
The core fragment math matches [swirlRenderer.ts](file:///home/moozek/WebstormProjects/knpimi.github.io/src/components/swirlRenderer.ts) analytically on the GPU, then composites the optional logo overlay in the same pass:

1. **Virtual pixel grid (Swirl):**
   - Given screen/output pixel resolution `res = (W, H)`, `pixelSize` (default `4.0`), and `maxDim` (default `640.0`):
     - `scale = min(1.0 / pixelSize, maxDim / max(W, H))`
     - `vRes = max(vec2(96.0), floor(res * scale + 0.5))`
   - Discrete virtual cell index `cell = floor(uvTopDown * vRes)` (normalized top-left origin `(0, 0)` to bottom-right `(1, 1)` across all backends so rotation directions, pointer Y, and logo orientation match identically across DX11, GLES3, and Wayland/X11).
   - Aspect-corrected centered coordinates:
     - `vmax = max(vRes.x, vRes.y)`
     - `p = ((cell + 0.5) / vRes - 0.5) * (vRes / vmax)`
2. **Swirl field evaluation (`elapsed` wrapped mod `360.0` seconds):**
   - `conicPhase(x, y, fromTurns) = frac(atan2(x, -y) / (2 * PI) - fromTurns)` (`atan(x, -y)` in GLSL / `atan2(x, -y)` in HLSL).
   - **Layer 1 (24s CW):** rotated by `+elapsed * 2π/24`; `smoothstep(0, 0.4, u1) * (1 - smoothstep(0.6, 1, u1))`; radial center blend `0.6` over `[0, 0.24]`; outer falloff `[0.62, 0.86]`; weight `0.62`.
   - **Layer 2 (18s CCW, off-center `(+0.13, -0.13)`):** rotated by `-elapsed * 2π/18`; `fromTurns = 0.25`; `smoothstep(0, 0.3, u2) * (1 - smoothstep(0.3, 0.6, u2))`; center blend `0.3`; outer falloff `[0.52, 0.76]`; weight `0.52`.
   - **Layer 3 (30s CW, off-center `(-0.11, +0.11)`):** rotated by `+elapsed * 2π/30`; `fromTurns = 0.5`; double-lobe `smoothstep(0, 0.2)*(1-smoothstep(0.2, 0.4)) + smoothstep(0.4, 0.6)*(1-smoothstep(0.6, 0.8))`; center blend `0.4`; outer falloff `[0.42, 0.66]`; weight `0.48`.
   - **Layer 4 (Pointer/Touch Orb, when enabled and `orbAlpha > 0.002`):** Gaussian `exp(-dot(p - mp, p - mp) / (2 * 0.125^2)) * 0.65 * orbAlpha`, where `mp = (pointerTopDown - 0.5) * (vRes / vmax)`.
   - **Screen blend & normalize:**
     - `raw = 1 - (1 - l1) * (1 - l2) * (1 - l3) * (1 - l4)`
     - `norm = clamp((raw - 0.12) / 0.76, 0.0, 1.0)`
3. **4-Band 4×4 Bayer ordered dithering (pure float math — no arrays, no bitwise ops):**
   - `bayer2(a) = a.x * 2.0 + a.y * 3.0 - a.x * a.y * 4.0` for `a ∈ {0,1}²`
   - `bayer4(cell)`: `p = floor(mod(cell, 4.0))`; `v = 4.0 * bayer2(mod(p, 2.0)) + bayer2(floor(p * 0.5))` (exact match to `BAYER_4X4` in `swirlRenderer.ts`).
   - `offset = ((v + 0.5) / 16.0 - 0.5) * 0.55`
   - `band = clamp(floor(norm * 3.0 + 0.5 + offset), 0.0, 3.0)`
   - `swirlColor = mix(colorTo, colorFrom, band / 3.0)`
4. **Logo Overlay Composite (Single-Pass, Skipped When `logoBrand == None`):**
   - **Responsive layout selection:**
     - If `logoLayout == Auto`: choose `Horizontal` when `res.x / res.y >= 1.2`, else `Sygnet`.
     - Otherwise honor explicit `Horizontal` or `Sygnet` override.
   - **Aspect-preserving placement:**
     - Target box width is `logoScale * min(res.x, res.y)` for `Sygnet` (default `logoScale = 0.42`) and `logoScale * res.x` (clamped so height stays within safe margin, default `logoScale = 0.36` of viewport width) for `Horizontal`, preserving each slot's exact intrinsic aspect ratio (1:1 for sygnets; 3.3–3.7:1 per brand/language for horizontal logos).
     - Supports anchor positions: `Center` (default) or corners (`Top-Left`, `Top-Right`, `Bottom-Left`, `Bottom-Right`) with safe inset margin (e.g., 6% of `min(res.x, res.y)`).
   - **Crisp vs Pixel-Matched sampling:**
     - Default (`matchPixelGrid = false`): sample atlas at continuous screen UV with bilinear filtering + mipmaps (or crisp native resolution) for smooth vector-like edges over the pixelated swirl.
     - Optional (`matchPixelGrid = true`): snap logo sample UV to the swirl's virtual pixel cell centers `(cell + 0.5) / vRes` so the logo locks to the retro pixel grid.
   - **Compositing:** Premultiplied/straight alpha blend `mix(swirlColor, vec3(1.0), logoMask * logoOpacity)`.

### Logo Texture Atlas Specification
Generated deterministically at build time from the 12 source PNGs in `/home/moozek/WebstormProjects/knpimi.github.io/public/png/` (committed into the new repo under `assets/logos/` so the repo is self-contained):

- **Source assets (all monochrome white):**
  - 4 Sygnets (1:1): `Logo_{KNPIMI,WEBDEV,DATA&AI,CYBERSEC}_white.png`
  - 4 PL Horizontal: `Logo_{KNPIMI,WEBDEV,DATA&AI,CYBERSEC}_white_with_text.png`
  - 4 EN Horizontal: `{KNPIMI,WEBDEV,DATA&AI,CYBERSEC}/eng/Logo_*_white_with_text_en.png`
- **Atlas layout:** Single power-of-two **`2048×2048` PNG** (`assets/logo_atlas.png`) with 4px transparent gutter padding per slot to prevent mipmap/linear bleed:
  - **Row 0 (`y: 0..512`):** 4 sygnets at `512×512` each (504×504 active area).
  - **Rows 1–4 (`y: 512..2048`, 4 rows × `384px` height, 2 columns × `1024px` width):** 8 horizontal logos (`PL` in left column, `EN` in right column; each scaled to fit `1016×376` preserving exact intrinsic aspect ratio, with exact UV rect & aspect ratio emitted into a generated metadata constant table consumed by the shader!).
- **VRAM footprint:**
  - Native Linux runner uploads as single-channel **`GL_R8`** (alpha channel only) with mipmaps → **~4 MB VRAM** total (~5.3 MB with mipchain).
  - Wallpaper Engine compresses to BC3/DXT5 (Windows) and ETC2/ASTC (Android 17) → **~2–4 MB VRAM** total.

### Color & Brand Presets
| Preset | `color_to` (Base) | `color_from` (Swirl) | Resolved Brand when `logo_brand = Auto` |
|---|---|---|---|
| `KNPiMI` *(Default)* | `#2e64ae` | `#9f64a6` | `KNPiMI` |
| `WebDev` | `#102a4c` | `#2e64ae` | `WebDev` |
| `Data&AI` | `#2b1830` | `#9f64a6` | `Data&AI` |
| `CyberSec` | `#0b2418` | `#2e8555` | `CyberSec` |
| `OLED Dark` | `#000000` | `#5c3a66` | `KNPiMI` |
| `Custom` | user `color_to` | user `color_from` | `KNPiMI` |

`logo_brand` defaults to **`Auto (Match Preset)`**, which declaratively resolves to the table above in both Wallpaper Engine (`project.json` + shader/SceneScript) and Linux (`config.toml` / CLI) with zero dropdown desync or cold-start ambiguity. Selecting any explicit brand (`KNPiMI`, `WebDev`, `Data&AI`, `CyberSec`, or `None`) overrides the preset cleanly and persists independently.

### Target 1: Wallpaper Engine Scene (Windows, Android 17 WE, `linux-wallpaperengine`)
- **Structure:** Self-contained WE Scene project (`wallpaper-engine/`) with `project.json`, `scene.json`, fullscreen material/effect JSONs, generated WE-compatible `.vert`/`.frag` shaders, `logo_atlas.png` material texture, a small SceneScript for smooth pointer/touch orb tracking + idle fade-out, and `preview.jpg`.
- **Responsive fullscreen rendering:** Fullscreen shader uses `g_Screen` (not fixed 1920×1080 texture ratios) so Android 17 portrait displays, foldables, and ultrawide desktops all render crisp virtual pixels AND automatically switch between widescreen horizontal logos and mobile sygnets via `g_Screen.z`.
- **User Properties (`project.json`):**
  - `palette_preset` (combo: `KNPiMI`, `WebDev`, `Data&AI`, `CyberSec`, `OLED Dark`, `Custom`)
  - `color_from` (color, default `#9f64a6`) & `color_to` (color, default `#2e64ae`) — active when `palette_preset == Custom`
  - `logo_brand` (combo: `Auto (Match Preset)` *(default)*, `KNPiMI`, `WebDev`, `Data&AI`, `CyberSec`, `None`)
  - `logo_language` (combo: `PL`, `EN`, default `PL`)
  - `logo_layout` (combo: `Auto (Wide/Mobile)`, `Horizontal`, `Sygnet`, default `Auto`)
  - `logo_position` (combo: `Center`, `Bottom-Right`, `Bottom-Left`, `Top-Right`, `Top-Left`, default `Center`)
  - `logo_scale` (slider: `0.15`–`0.75`, default `0.38`)
  - `logo_opacity` (slider: `0.1`–`1.0`, default `1.0`)
  - `logo_pixelated` (bool, default `false`)
  - `pixel_size` (slider: `1`–`12`, default `4`)
  - `max_dim` (slider: `160`–`1080`, default `640`)
  - `orb_enabled` (bool, default `true`)
  - `speed` (slider: `0.25`–`2.0`, default `1.0`)
- **FPS handling:** Driven by Wallpaper Engine's native 15 / 30 / 60 FPS Performance setting and built-in fullscreen/battery auto-pause (documented clearly in the Workshop description & `README-WE.md`). No fake shader-side time-stepping so GPU power scales honestly with the user's WE FPS cap.
- **Pointer/touch smoothing:** Lightweight WE SceneScript tracks pointer/touch motion using `engine.frametime`, applies exponential smoothing matching `swirlRenderer.ts` (`1 - exp(-dt * 14)` position, `1 - exp(-dt * 10)` alpha), and fades the orb out after 1.5s of no motion so it never stays pinned on idle touchscreens.
- **Android `.mpkg` & Workshop export:** Ships with concise step-by-step instructions (`README-WE.md`) for opening the folder in Windows WE Editor, verifying desktop + mobile preview, publishing to Steam Workshop, and exporting `.mpkg` for Android 17.

### Target 2: Native Linux Runner (Wayland `wlr-layer-shell` + X11 Fallback)
- **Backends:**
  - **Primary (Wayland):** Connects to Wayland compositor, creates one `zwlr_layer_surface_v1` per connected output on the `BACKGROUND` layer (exclusive zone `-1`, keyboard interactivity `NONE`), attaches an EGL/GLES 3.0 surface per output, and dynamically handles monitor hotplug/resize/scale changes. Each monitor evaluates `aspect = W / H` independently, so a landscape primary monitor shows the horizontal logo while a vertical side monitor automatically shows the sygnet. Works natively on COSMIC, Hyprland, Sway, River, Niri, and other `wlr-layer-shell` compositors.
  - **Fallback (X11):** Detects non-Wayland sessions (or `--backend x11`) and renders via EGL/GLES 3.0 to the X11 root/desktop window with `VisibilityNotify` occlusion pausing.
- **True Dynamic & Static FPS Engine:**
  - `fps_mode`: `auto` (default) | `15` | `30` | `60`.
  - In **`auto`** mode:
    - **0 FPS (paused):** No draws scheduled when Wayland stops delivering frame callbacks (output off / fullscreen occlusion) or X11 window is fully obscured.
    - **15 FPS (idle / power-saver):** Default ambient cadence; process sleeps cleanly between frames with zero busy-polling.
    - **Active ramp on pointer motion:** When pointer enters/moves on the desktop surface, immediately switches target cadence to **60 FPS on AC power** or **30 FPS on battery** (read from `/sys/class/power_supply/*` with graceful fallback to AC if unavailable), holding for **1.5s** after the last pointer event before stepping back to **15 FPS** as the orb fades out.
  - In **static (`15` / `30` / `60`)** modes: locks render pacing to the chosen FPS while still pausing to 0 FPS when occluded/invisible.
- **Configuration & UX:**
  - Config file at `$XDG_CONFIG_HOME/swirl-wallpaper/config.toml` (default `~/.config/swirl-wallpaper/config.toml`) exposing the exact same swirl, palette, logo, and FPS settings.
  - Live reload on `SIGHUP` (and optional file change reload) so users can tweak settings without restarting.
  - CLI flags override config, including `--preview` windowed mode (supports arbitrary `--size WxH` so you can preview both widescreen desktop and 9:20 mobile portrait locally!) and `--render-frame <path.png>` headless render mode for automated parity testing and generating `preview.jpg`.
  - Includes a `systemd --user` service unit (`swirl-wallpaper.service`) for autostart.

### Explicit Calls Made by Designer (Reviewable by User)
The following defaults/choices were filled in and can be changed before planning:
1. **Repository location:** Standalone git repository at `/home/moozek/Projekty/swirl-wallpaper` (separate from `knpimi.github.io`, with the 12 source monochrome white PNGs copied in so the repo is self-contained).
2. **Linux runner language:** **Rust** (already installed locally; single low-RAM native binary with clean unit tests, TOML config, CLI parsing, and safe Wayland/X11 event handling).
3. **Single-atlas logo packing:** One `2048×2048` texture atlas holding all 12 monochrome white logos (4 sygnets + 4 PL horizontal + 4 EN horizontal), uploaded as single-channel `GL_R8` on Linux and compressed BC3/ETC2 in WE, keeping VRAM ~2–4 MB on Android 17 & Linux.
4. **Widescreen vs Mobile threshold:** `aspect >= 1.2` selects Horizontal (`PL`/`EN`), `aspect < 1.2` selects Sygnet (with explicit `Auto` / `Horizontal` / `Sygnet` user override).
5. **Logo defaults & preset pairing:** `logo_brand = Auto (Match Preset)` (follows `KNPiMI` / `WebDev` / `Data&AI` / `CyberSec` palette presets automatically, falling back to `KNPiMI` on `OLED Dark` / `Custom`, while allowing explicit override to any brand or `None`), language `PL`, `Auto` layout, `Center`, crisp anti-aliased (`logo_pixelated = false`), opacity `1.0`.
6. **Section color presets:** `KNPiMI` (`#2e64ae → #9f64a6`), `WebDev` (`#102a4c → #2e64ae`), `Data&AI` (`#2b1830 → #9f64a6`), `CyberSec` (`#0b2418 → #2e8555`), `OLED Dark` (`#000000 → #5c3a66`), plus `Custom`.
7. **Auto FPS behavior on Linux:** `15` FPS idle → `60` FPS active on AC / `30` FPS active on battery, 1.5s active hold timeout, `0` FPS when occluded.
8. **Wallpaper Engine orb behavior:** Smooth pointer/touch tracking with 1.5s idle fade-out via a tiny SceneScript so the orb doesn't stay stuck on touchscreens.

---

## Verification Strategy

- **Unit tests (Rust):** FPS state machine transitions (`auto` idle/active/battery/occluded + static `15/30/60`), config parsing & validation, palette/brand preset resolution, responsive logo layout selection (`aspect >= 1.2` vs `< 1.2`), atlas UV bounds checks, and shader generator checks.
- **Atlas build verification:** Automated check verifying all 12 logos pack inside `2048×2048` with intact 4px gutters, non-empty alpha, and preserved intrinsic aspect ratios.
- **Headless GLES3 shader & parity test:** Compile the generated Linux GLSL ES 3.0 shader against a real headless EGL/GLES3 context, render test frames (landscape 16:9 widescreen with PL & EN horizontal logos, portrait 9:20 mobile with sygnet, ultrawide 21:9, logo-off swirl-only), and compare swirl output against a reference implementation of [swirlRenderer.ts](file:///home/moozek/WebstormProjects/knpimi.github.io/src/components/swirlRenderer.ts) math (verifying exact 4-color palette, Bayer pattern alignment, aspect-ratio circularity, and logo placement/non-distortion).
- **Wallpaper Engine validation:** Automated static check verifying `project.json` and `scene.json` schemas, required uniform bindings, atlas texture references, and WE GLES 3.0 / HLSL compatibility rules (no `fract`, no `#elif`, no bare integer bitwise ops, valid `CAST*` macros), plus optional live run in `linux-wallpaperengine` if installed.
- **Interactive Linux smoke test:** Verify `--preview` mode (both desktop 16:9 and portrait 9:20) and live `wlr-layer-shell` background rendering on COSMIC Wayland, confirming pointer orb response, `Auto` FPS transitions, and low CPU/RAM footprint.

---

## What's Left to the Builder

- Exact Rust crate selection and module breakdown (e.g., `smithay-client-toolkit` vs direct `wayland-client` + `wayland-protocols-wlr`, `khronos-egl` + `glow`, `x11rb`, `clap`, `serde`/`toml`, `png`/`image`).
- Exact Wallpaper Engine `scene.json` / `materials/` / `effects/` / SceneScript boilerplate details required for clean import in Windows WE Editor, Android WE, and `linux-wallpaperengine`.
- Choice of build-time asset/shader generator tooling (`build.rs` vs Python 3 script for atlas packing + shader template emission) and headless EGL context setup (GBM/surfaceless EGL vs hidden pbuffer).
- Exact Linux event-loop sleep/pacing primitives (`epoll` timeout / `timerfd` / `calloop`) as long as the process sleeps cleanly at target FPS with zero busy-spinning.
- Exact visual parity tolerance thresholds (allowing minor edge-pixel differences where `swirlRenderer.ts` used coarse-grid bilinear interpolation while the GPU evaluates exact per-virtual-pixel math).
