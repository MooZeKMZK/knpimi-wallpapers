# KNPiMI Dithered Swirl — Wallpaper Engine Scene

Self-contained Wallpaper Engine **Scene** wallpaper targeting **Windows**, **Android 17** (via Wallpaper Engine `.mpkg` export), and **`linux-wallpaperengine`**.

It renders the exact 3-layer counter-rotating analytical conic swirl + 4×4 Bayer ordered dithering + Gaussian pointer/touch orb + responsive monochrome white club branding in a single shader pass using one compact `2048×2048` logo atlas (~2–4 MB compressed VRAM).

## User Settings

All 15 properties are exposed directly in Wallpaper Engine's customization sidebar:

- **Palette Preset (`palette_preset`):** `KNPiMI` *(default)*, `WebDev`, `Data&AI`, `CyberSec`, `OLED Dark`, `Custom`
- **Background Shape (`shape`):** `Swirl (Conic)` *(default)*, `Spiral (Vortex)`, `Warped Ribbons`, `Moire Ripples`, `Metaballs`, `Aurora Waves`
- **Custom Colors (`color_from`, `color_to`):** Shown when `Palette Preset` is `Custom` (defaults `#9f64a6` / `#2e64ae`)
- **Club Logo (`logo_brand`):** `Auto (Match Preset)` *(default; follows section preset, falling back to `KNPiMI` on `OLED Dark` / `Custom`)*, `KNPiMI`, `WebDev`, `Data&AI`, `CyberSec`, `None`
- **Logo Language (`logo_language`):** `PL` *(default)* or `EN` (for horizontal widescreen logos)
- **Logo Layout (`logo_layout`):** `Auto (Wide/Mobile)` *(default: horizontal when screen aspect `>= 1.2`, 1:1 sygnet when `< 1.2`)*, `Horizontal`, `Sygnet`
- **Logo Position (`logo_position`):** `Center` *(default)*, `Bottom-Right`, `Bottom-Left`, `Top-Right`, `Top-Left`
- **Logo Scale (`logo_scale`):** `0.15`–`0.75` *(default `0.38`)*
- **Logo Opacity (`logo_opacity`):** `0.1`–`1.0` *(default `1.0`)*
- **Match Pixel Grid (`logo_pixelated`):** `false` *(crisp anti-aliased default)* or `true` *(snaps logo to virtual pixel cells)*
- **Virtual Pixel Size (`pixel_size`):** `1`–`12` *(default `4`)*
- **Max Virtual Dimension (`max_dim`):** `160`–`1080` *(default `640`)*
- **Pointer / Touch Orb (`orb_enabled`):** `true` *(default; smoothly tracks cursor/touch and fades out after 1.5s of stillness)*
- **Animation Speed (`speed`):** `0.25`–`2.0` *(default `1.0`)*

## Frame Rate & Power Configuration

Wallpaper Engine controls the master render cadence globally rather than from inside a Scene script. Because this wallpaper does **not** fake-throttle inside the shader, GPU and battery usage scale honestly with your Wallpaper Engine FPS cap:

1. Open Wallpaper Engine **Settings → Performance**.
2. Set **FPS** to **`15`** (lowest power / classic crisp cadence), **`30`** (balanced), or **`60`** (ultra-smooth pointer orb).
3. Keep Wallpaper Engine's built-in **Pause** rules enabled for fullscreen apps, maximized windows, and battery saver (Android automatically pauses when the screen is off or an app is in the foreground).

> On Linux desktops, if you want true dynamic **`Auto` FPS (`15` idle ↔ `60` AC / `30` battery ↔ `0` occluded)** without Steam, use the native Wayland/X11 runner in [`../linux-runner/`](../linux-runner/).

## Opening in Windows Wallpaper Engine Editor

Authoring and static validation happen on Linux, while final Workshop publishing and Android `.mpkg` packaging require opening this folder once in the Windows Wallpaper Engine desktop app.

> **Note:** Wallpaper Engine Editor's **File → Open** does **not** show a Windows file picker — it only lists project folders placed directly inside Wallpaper Engine's `projects\myprojects\` directory.

1. Open Wallpaper Engine's installation directory on Windows (default: `C:\Program Files (x86)\Steam\steamapps\common\wallpaper_engine\`, or in **Steam** right-click **Wallpaper Engine** → **Manage → Browse local files**) and navigate into `projects\myprojects\`.
2. Copy the `wallpaper-engine/` folder into `projects\myprojects\` as its own subfolder (for example `projects\myprojects\knpimi-dithered-swirl\`) so that `project.json` sits directly inside it:
   `...\wallpaper_engine\projects\myprojects\knpimi-dithered-swirl\project.json`
3. Restart Wallpaper Engine completely (right-click its system tray icon → **Quit**, then relaunch) so it scans the new folder.
4. Open the project in the Editor either way:
   - Open **Wallpaper Engine** → **Wallpaper Editor** (`Create Wallpaper`) → **File → Open** (or the **Open Project** / **Recent Projects** screen) and select **KNPiMI Dithered Swirl**, **or**
   - In the main Wallpaper Engine **Installed** tab, right-click **KNPiMI Dithered Swirl** → **Open in Editor**.
5. Confirm the texture import for `materials/logo_atlas.png` uses **Clamp UV** (`clamp`) with **Mipmaps enabled** (BC3/DXT5 on desktop, ETC2/ASTC on Android).
6. Verify both **Desktop (16:9 / 21:9)** preview (horizontal `PL`/`EN` logo, smooth pointer orb) and **Mobile / Portrait (9:20)** preview (auto-switched 1:1 sygnet, circular swirl/orb, 1.5s fade-out after touch).

## Exporting `.mpkg` for Android 17 & Publishing to Steam Workshop

- **Android 17 (`.mpkg` / Direct Transfer):**
  1. In Wallpaper Engine Editor, click **File → Apply Wallpaper** to confirm everything compiles cleanly with zero shader warnings.
  2. In the main Wallpaper Engine browser, right-click **KNPiMI Dithered Swirl** → **Send to Mobile Device** (paired over Wi-Fi) **or** **Export Mobile Package (`.mpkg`)**.
  3. Choose **Balanced** or **High** quality (the single atlas texture stays ~2–4 MB VRAM on Android 17) and set your preferred **15 / 30 / 60 FPS** cap inside Wallpaper Engine for Android.
- **Steam Workshop:**
  1. In Wallpaper Engine Editor, choose **Steam → Prepare Wallpaper for Publishing**.
  2. Confirm `preview.jpg`, title, tags (`Abstract`, `Customizable`, `Minimalist`), and description, then publish.

## Running Under `linux-wallpaperengine`

```bash
linux-wallpaperengine --fps 30 /path/to/swirl-wallpaper/wallpaper-engine
```

## Static Validation

From the repository root:

```bash
python3 -m unittest tools/tests/test_validate_we.py -v
python3 tools/validate_we.py wallpaper-engine
```
