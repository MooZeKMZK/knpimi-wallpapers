# Universal Dithered Swirl Animated Wallpaper Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a self-contained repository (`/home/moozek/Projekty/swirl-wallpaper`) containing a single canonical GPU shader core + packed monochrome white club logo atlas that powers both a Wallpaper Engine Scene (Windows, Android 17 via WE `.mpkg`, `linux-wallpaperengine`) and a native Linux Wayland (`wlr-layer-shell`) + X11 GLES 3.0 runner with dynamic `Auto` (15 ↔ 30/60 ↔ 0) and static `15 / 30 / 60` FPS.

**Architecture:** One canonical fragment math core (`shaders/swirl_core.glsl`) plus a build-time 2048×2048 logo atlas (`assets/logo_atlas.png` + `shaders/atlas_layout.json`) emit both the Wallpaper Engine HLSL/GLES3-compatible shader and the Linux GLES 3.00 shader. The Wallpaper Engine Scene binds all 14 user properties declaratively with a tiny SceneScript for smooth orb tracking + idle fade-out, while the Rust Linux runner owns a true sleep-paced render loop across Wayland `wlr-layer-shell` outputs (with X11 fallback, `--preview`, and headless `--render-frame` parity verification).

**Tech Stack:** GLSL ES 3.00 / Wallpaper Engine GLSL-HLSL dialect, Python 3.14 + Pillow 13 + stdlib `unittest` (`tools/`), `glslangValidator`, Rust 1.101 (`linux-runner/`: `wayland-client` + `wayland-protocols-wlr` + `wayland-protocols` + `wayland-egl`, `khronos-egl`, `glow`, `x11-dl` or Xlib FFI for X11+EGL, `clap`, `serde`/`toml`, `image`, `signal-hook`), EGL/GLES 3.0 + `/dev/dri/renderD128` headless verification.

**Spec:** [2026-12-27-swirl-wallpaper-design.md](file:///home/moozek/.gemini/antigravity-cli/brain/f96eaa7c-e966-432c-97e8-8d34f1f02b07/2026-12-27-swirl-wallpaper-design.md) (copied into `docs/superpowers/specs/2026-12-27-swirl-wallpaper-design.md` in Task 1).

## Global Constraints

- Repository lives at `/home/moozek/Projekty/swirl-wallpaper` and is self-contained (12 monochrome white source PNGs copied from `/home/moozek/WebstormProjects/knpimi.github.io/public/png/`).
- Swirl constants must match [swirlRenderer.ts](file:///home/moozek/WebstormProjects/knpimi.github.io/src/components/swirlRenderer.ts) verbatim: `PIXEL_SIZE = 4` default (`1..=12`), `MAX_CANVAS_DIM = 640` default (`160..=1080`), `MIN_CANVAS_DIM = 96`, `BAND_COUNT = 4`, `DITHER_SPREAD = 0.55`, `LOOP_PERIOD_SEC = 360.0`, `INV_TWO_ORB_SIGMA_SQ = 1.0 / (2.0 * 0.125 * 0.125) = 32.0`, layers `(24s CW, 18s CCW off-center (+0.13, -0.13), 30s CW off-center (-0.11, +0.11))`, screen blend normalized `[0.12, 0.88] -> [0, 1]`, pure-float `BAYER_4X4` matching `[0,8,2,10, 12,4,14,6, 3,11,1,9, 15,7,13,5]`.
- Presets: `KNPiMI` (`#2e64ae` → `#9f64a6`), `WebDev` (`#102a4c` → `#2e64ae`), `Data&AI` (`#2b1830` → `#9f64a6`), `CyberSec` (`#0b2418` → `#2e8555`), `OLED Dark` (`#000000` → `#5c3a66`), `Custom`.
- `logo_brand` options: `Auto (Match Preset)` (default; resolves to section preset or `KNPiMI` on `OLED Dark`/`Custom`), `KNPiMI`, `WebDev`, `Data&AI`, `CyberSec`, `None`.
- Responsive logo selection: `Auto` picks monochrome white horizontal (`PL` default / `EN`) when `aspect >= 1.2`, monochrome white 1:1 sygnet when `aspect < 1.2`; defaults: `logo_language = PL`, `logo_layout = Auto`, `logo_position = Center`, `logo_scale = 0.38` (`0.15..=0.75`), `logo_opacity = 1.0` (`0.1..=1.0`), `logo_pixelated = false`.
- Single `2048×2048` logo texture atlas with 4px transparent gutters; uploaded as `GL_R8` on Linux (~4 MB VRAM) and single texture slot in WE (~2–4 MB compressed VRAM).
- WE shaders must pass strict Android GLES 3.0 + DX11 HLSL rules: use `CAST2`/`CAST3`/`CAST4`, `frac()`, `texSample2D()`, `g_Screen`, `g_Time`, no `#elif`, no bitwise ops, no dynamic array indexing.
- Linux `Auto` FPS: `15` idle → `60` active on AC / `30` active on battery with `1.5s` hold → `0` when occluded; static `15` / `30` / `60` also pause to `0` when occluded; zero busy-waiting; no COSMIC-only private APIs.

## Review Focus

1. **Malformed or half-written `config.toml` (startup and live `SIGHUP` reload):** Invalid hex strings, out-of-range sliders (`pixel_size = 0`), or syntax errors on `SIGHUP` must never crash or blank the wallpaper — startup clamps/falls back with a clear stderr warning, and `SIGHUP` preserves the previous valid config. *(Pinned in Task 4)*
2. **Degenerate or extreme output geometries (`0×0` pre-configure, `1×1`, `5120×1440` super-ultrawide, `1080×2520` tall phone):** Zero dimensions skip rendering without division-by-zero; `vRes` stays `>= 96`; horizontal logos clamp height inside safe margins on 32:9 monitors while sygnets stay 1:1 on tall phones. *(Pinned in Task 4 & Task 5)*
3. **360s loop seam and suspend/resume `dt` spikes (`dt = 300s`):** Rendering at `t = 0.0` and `t = 360.0` must produce identical frames, and huge `dt` spikes must clamp to `<= 0.1s` so pointer smoothing never yields `NaN` or gets wedged in 60 FPS active mode. *(Pinned in Task 4 & Task 5)*
4. **Missing `/sys/class/power_supply` and unbalanced Wayland pointer events:** Desktop machines with no battery entries must default cleanly to AC power, and missing/spurious `pointer_leave` events must still let `Auto` FPS decay smoothly back to `15` FPS after `1.5s`. *(Pinned in Task 4)*
5. **Wallpaper Engine coordinate orientation, color string format, and Android GLES 3.0 dialect hazards:** WE color properties use normalized `"r g b"` strings (not `#rrggbb`), DX11 vs GLES3 flip screen-space Y unless mapped consistently from `v_TexCoord`, and any `fract`/`#elif`/bitwise op breaks Android GLES 3.0 compilation. *(Pinned in Task 2 & Task 3)*

---

## File Map

- `assets/logos/*`, `assets/logo_atlas.png`, `shaders/atlas_layout.json` — 12 source PNGs + generated 2048×2048 monochrome atlas & UV/aspect metadata.
- `tools/build_atlas.py`, `tools/emit_shaders.py`, `tools/validate_we.py` (+ `tools/tests/test_*.py`) — deterministic asset packing, dual-target shader codegen, and WE validation.
- `shaders/swirl_core.glsl` — single source of truth for swirl, Bayer4, and logo compositing math.
- `wallpaper-engine/` — complete WE Scene (`project.json`, `scene.json`, `models/fullscreen.json`, `materials/swirl.json`, `materials/logo_atlas.png`, `shaders/swirl.{vert,frag}`, `preview.jpg`, `README-WE.md`).
- `linux-runner/` — Rust crate (`config.rs`, `power.rs`, `fps.rs`, `gl_renderer.rs`, `headless.rs`, `wayland.rs`, `x11.rs`, `preview.rs`, `main.rs`, `tests/parity_render.rs`, `systemd/swirl-wallpaper.service`, `config.example.toml`).
- `README.md` — top-level setup & usage docs across Windows, Android 17, and Linux.

---

### Task 1: Repository Bootstrap & Logo Texture Atlas Builder

**Files:**
- Create: `/home/moozek/Projekty/swirl-wallpaper/docs/superpowers/specs/2026-12-27-swirl-wallpaper-design.md`
- Create: `/home/moozek/Projekty/swirl-wallpaper/docs/superpowers/plans/2026-12-27-swirl-wallpaper.md`
- Create: `/home/moozek/Projekty/swirl-wallpaper/assets/logos/` (12 copied white PNGs)
- Create: `/home/moozek/Projekty/swirl-wallpaper/tools/build_atlas.py`
- Create: `/home/moozek/Projekty/swirl-wallpaper/tools/tests/test_build_atlas.py`
- Output: `/home/moozek/Projekty/swirl-wallpaper/assets/logo_atlas.png`, `/home/moozek/Projekty/swirl-wallpaper/shaders/atlas_layout.json`

**Interfaces:**
- Consumes: 12 source PNGs from `/home/moozek/WebstormProjects/knpimi.github.io/public/png/` (`{KNPIMI,WEBDEV,DATA&AI,CYBERSEC}/Logo_*_white.png`, `*_white_with_text.png`, `eng/*_white_with_text_en.png`).
- Produces:
  - `build_atlas(logos_dir: Path, out_png: Path, out_json: Path) -> dict` in `tools/build_atlas.py`
  - `assets/logo_atlas.png`: `2048×2048` RGBA PNG (white RGB `#ffffff`, alpha mask from source, 4px transparent gutters around every slot).
  - `shaders/atlas_layout.json`: `{ "atlas_size": [2048, 2048], "gutter_px": 4, "slots": [ { "index": int, "brand": "knpimi"|"webdev"|"data_ai"|"cybersec", "variant": "sygnet"|"horizontal_pl"|"horizontal_en", "uv_rect": [u0, v0, u1, v1], "aspect": float } ... ] }` with deterministic slot indices `0..3` (sygnets: KNPiMI, WebDev, Data&AI, CyberSec), `4..7` (PL horizontal), `8..11` (EN horizontal).

- [ ] **Step 1: Initialize repo, copy docs and the 12 source monochrome white PNGs**

Create `/home/moozek/Projekty/swirl-wallpaper`, run `git init`, add `.gitignore` (ignoring `linux-runner/target/`, `__pycache__/`, `.pytest_cache/`), copy the approved spec and this plan into `docs/superpowers/`, and copy the 12 verified white PNGs into `assets/logos/` using clean filesystem names (`knpimi_sygnet.png`, `knpimi_pl.png`, `knpimi_en.png`, `webdev_*`, `data_ai_*`, `cybersec_*`).

- [ ] **Step 2: Write failing tests in `tools/tests/test_build_atlas.py`**

```python
import tempfile
import unittest
from pathlib import Path
from PIL import Image
from tools.build_atlas import build_atlas

class TestBuildAtlas(unittest.TestCase):
    def test_atlas_dimensions_gutters_and_metadata(self):
        with tempfile.TemporaryDirectory() as tmp:
            out_png = Path(tmp) / "logo_atlas.png"
            out_json = Path(tmp) / "atlas_layout.json"
            meta = build_atlas(Path("assets/logos"), out_png, out_json)

            img = Image.open(out_png)
            self.assertEqual(img.size, (2048, 2048))
            self.assertEqual(img.mode, "RGBA")
            self.assertEqual([s["index"] for s in meta["slots"]], list(range(12)))

            alpha = img.getchannel("A")
            for slot in meta["slots"]:
                u0, v0, u1, v1 = slot["uv_rect"]
                x0, y0 = round(u0 * 2048), round(v0 * 2048)
                x1, y1 = round(u1 * 2048), round(v1 * 2048)
                self.assertIsNotNone(alpha.crop((x0, y0, x1, y1)).getbbox())
                self.assertLess(abs((x1 - x0) / (y1 - y0) - slot["aspect"]) / slot["aspect"], 0.015)
                if slot["variant"] == "sygnet":
                    self.assertLess(abs(slot["aspect"] - 1.0), 0.02)
                else:
                    self.assertTrue(3.0 <= slot["aspect"] <= 4.0)
                for bx in range(max(0, x0 - 1), min(2048, x1 + 1)):
                    if y0 - 1 >= 0: self.assertEqual(alpha.getpixel((bx, y0 - 1)), 0)
                    if y1 < 2048: self.assertEqual(alpha.getpixel((bx, y1)), 0)

    def test_missing_source_logo_raises(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaises(FileNotFoundError):
                build_atlas(Path(tmp), Path(tmp) / "a.png", Path(tmp) / "a.json")
```

- [ ] **Step 3: Run tests to verify failure**

Run: `python3 -m unittest tools/tests/test_build_atlas.py -v`
Expected: FAIL (`ModuleNotFoundError: No module named 'tools.build_atlas'`).

- [ ] **Step 4: Implement `tools/build_atlas.py` and generate `assets/logo_atlas.png` + `shaders/atlas_layout.json`**

Implement `SLOT_SPECS` (12 deterministic entries) and `build_atlas(logos_dir: Path, out_png: Path, out_json: Path) -> dict` + CLI `__main__`:
- Row 0 (`y: 0..512`, 4 columns × `512px`): 4 sygnets (`index 0..3`), scaled with `Image.Resampling.LANCZOS` to fit inside `504×504` (4px gutter on all 4 sides), centered in the cell, alpha preserved, RGB normalized to pure white `(255, 255, 255)` for non-zero alpha and `(0, 0, 0, 0)` where `alpha == 0`.
- Rows 1–4 (`y: 512..2048`, 4 rows × `384px`, 2 columns × `1024px`): left column (`x: 0..1024`) = PL horizontal (`index 4..7`), right column (`x: 1024..2048`) = EN horizontal (`index 8..11`); each trimmed to non-zero alpha bounding box (or preserving source aspect cleanly) and scaled with Lanczos to fit inside `1016×376` (4px gutter), recording exact active `[u0, v0, u1, v1]` UV rect (top-down normalized `[0..1]`) and `aspect = active_w / active_h`.
Run `python3 tools/build_atlas.py` to produce `assets/logo_atlas.png` and `shaders/atlas_layout.json`.

- [ ] **Step 5: Run tests to verify pass**

Run: `python3 -m unittest tools/tests/test_build_atlas.py -v`
Expected: PASS (all tests green, `assets/logo_atlas.png` is 2048×2048 and <400 KB).

- [ ] **Step 6: Commit**

```bash
git add .gitignore docs/ assets/ shaders/atlas_layout.json tools/
git commit -m "feat: bootstrap repo and build 2048x2048 monochrome club logo atlas"
```

---

### Task 2: Canonical Swirl + Logo Shader Core & Dual-Target Emitter

**Files:**
- Create: `/home/moozek/Projekty/swirl-wallpaper/shaders/swirl_core.glsl`
- Create: `/home/moozek/Projekty/swirl-wallpaper/tools/emit_shaders.py`
- Create: `/home/moozek/Projekty/swirl-wallpaper/tools/tests/test_emit_shaders.py`
- Output: `linux-runner/shaders/swirl.vert`, `linux-runner/shaders/swirl.frag`, `wallpaper-engine/shaders/swirl.vert`, `wallpaper-engine/shaders/swirl.frag`

**Interfaces:**
- Consumes: `shaders/atlas_layout.json` from Task 1 (`slots[0..11].uv_rect` and `.aspect`).
- Produces:
  - `emit_all(core_path: Path, atlas_json: Path, linux_dir: Path, we_dir: Path) -> None` in `tools/emit_shaders.py`.
  - Linux GLES 3.00 fragment shader uniforms (`linux-runner/shaders/swirl.frag`):
    - `uniform vec2 u_resolution;` (physical output size px)
    - `uniform float u_time;` (wrapped `0..360` sec)
    - `uniform vec3 u_color_from;` (`0..1` sRGB)
    - `uniform vec3 u_color_to;` (`0..1` sRGB)
    - `uniform float u_pixel_size;` (`1..12`)
    - `uniform float u_max_dim;` (`160..1080`)
    - `uniform vec2 u_pointer;` (top-down normalized `0..1`)
    - `uniform float u_orb_alpha;` (`0..1`, `0` when disabled or faded)
    - `uniform sampler2D u_logo_atlas;` (`GL_R8`, sampled via `.r`)
    - `uniform int u_logo_slot;` (`-1` for None, `0..11` for atlas slot; CPU resolves `Auto` brand & responsive aspect/layout or shader supports `-1..11`)
    - `uniform int u_logo_position;` (`0=Center, 1=BottomRight, 2=BottomLeft, 3=TopRight, 4=TopLeft`)
    - `uniform float u_logo_scale;` (`0.15..0.75`)
    - `uniform float u_logo_opacity;` (`0.1..1.0`)
    - `uniform int u_logo_pixelated;` (`0` or `1`)
  - WE fragment shader (`wallpaper-engine/shaders/swirl.frag`):
    - Uses WE built-ins `g_Screen`, `g_Time`, `g_Texture0` (atlas RGBA, sampled via `.a`), `v_TexCoord` (normalized top-down UV with `#ifdef HLSL` / `#ifndef HLSL` orientation guard so DX11 and Android GLES 3.0 match top-down!).
    - Exposes WE uniforms with inline JSON material keys (`u_palette_preset`, `u_color_from`, `u_color_to`, `u_pixel_size`, `u_max_dim`, `u_orb_enabled`, `u_orb_pos`, `u_orb_alpha`, `u_speed`, `u_logo_brand`, `u_logo_language`, `u_logo_layout`, `u_logo_position`, `u_logo_scale`, `u_logo_opacity`, `u_logo_pixelated`) using WE's `CAST2`/`CAST3`/`CAST4`, `frac()`, `texSample2D()`, and branchless/if-chain slot UV lookup (zero dynamic array indexing!).

- [ ] **Step 1: Write failing tests in `tools/tests/test_emit_shaders.py`**

Test assertions:
1. `test_linux_gles3_shaders_compile_with_glslang`: runs `emit_all(...)` into `tmp_path`, then executes `glslangValidator` against generated `swirl.vert` and `swirl.frag` (validating `#version 300 es` GLES 3.00 syntax) and asserts return code `0`.
2. `test_we_shader_dialect_rules`: checks generated WE `swirl.frag` contains `g_Screen`, `g_Time`, `texSample2D`, `frac(`, `CAST3(`, and strictly forbids `#elif`, `\bfract\s*\(`, bitwise operators (`&`, `>>`, `<<`, `^`), and non-constant array subscripting (e.g., `slots[slot]`).
3. `test_we_shader_handles_hlsl_and_glsl_uv_orientation`: checks generated WE `swirl.vert` / `swirl.frag` explicitly normalizes top-down UV for both DX11 (`HLSL`) and OpenGL ES (`GLSL`) and includes `atan2` vs `atan` compatibility (`#ifdef HLSL` or macro) — pinning **Review Focus #5**.
4. `test_emitted_atlas_uv_rects_match_json`: parses emitted UV literals in both shaders and confirms all 12 slots match `shaders/atlas_layout.json` within `1e-5`.

- [ ] **Step 2: Run tests to verify failure**

Run: `python3 -m unittest tools/tests/test_emit_shaders.py -v`
Expected: FAIL (`ModuleNotFoundError: No module named 'tools.emit_shaders'`).

- [ ] **Step 3: Write `shaders/swirl_core.glsl` and `tools/emit_shaders.py`, then run emitter**

In `shaders/swirl_core.glsl`, write the shared dialect-neutral math functions using small compatibility macros (`SWIRL_FRAC(x)`, `SWIRL_ATAN2(y, x)`, `SWIRL_MOD(x, y)`, `SWIRL_VEC2(x)`, `SWIRL_VEC3(x)`):
- `bayer2(vec2 a)` and `bayer4(vec2 cell)` matching `BAYER_4X4` bit-for-bit (`4.0 * bayer2(mod(p, 2.0)) + bayer2(floor(p * 0.5))`).
- `conicPhase(float px, float py, float fromTurns)`: `SWIRL_FRAC(SWIRL_ATAN2(px, -py) / TWO_PI - fromTurns)`.
- `evalSwirl(vec2 uvTopDown, vec2 res, float elapsed, float pixelSize, float maxDim, vec2 pointerTopDown, float orbAlpha, vec3 colorFrom, vec3 colorTo, out vec2 snappedUv)` — clamps `res = max(res, vec2(1.0))`, computes `vRes = max(vec2(96.0), floor(res * scale + 0.5))`, evaluates all 3 swirl layers + Gaussian orb, applies Bayer4 dithering, and outputs `snappedUv = (cell + 0.5) / vRes` for optional pixel-matched logo sampling.
- `compositeLogo(vec3 baseCol, vec2 uvTopDown, vec2 snappedUv, vec2 res, vec4 slotUvRect, float slotAspect, int isHorizontal, int posMode, float scale, float opacity, int pixelated, float atlasSampleFn...)` — computes aspect-preserving box (`w = scale * min(res.x, res.y)` for sygnet; for horizontal `w = scale * res.x` clamped so `h = w / slotAspect <= 0.72 * res.y` to protect super-ultrawide screens — **Review Focus #2**), applies 6% safe margin on corners, skips texture fetch outside `[0, 1]^2`, and blends `mix(baseCol, vec3(1.0), mask * opacity)`.

In `tools/emit_shaders.py`, inject the generated `getAtlasSlot(int slot, out vec4 uvRect, out float aspect)` if-else chain (zero dynamic array indexing for strict Android GLES 3.0!) and target preambles/uniforms to emit both Linux GLES 3.00 and WE shaders. Run `python3 tools/emit_shaders.py`.

- [ ] **Step 4: Run tests to verify pass**

Run: `python3 -m unittest tools/tests/test_emit_shaders.py -v`
Expected: PASS (both `glslangValidator` GLES 3.00 compile check and WE dialect checks pass).

- [ ] **Step 5: Commit**

```bash
git add shaders/swirl_core.glsl tools/emit_shaders.py tools/tests/test_emit_shaders.py linux-runner/shaders/ wallpaper-engine/shaders/
git commit -m "feat: add canonical swirl+logo shader core and dual-target emitter"
```

---

### Task 3: Wallpaper Engine Scene Package & Static Validator

**Files:**
- Create: `/home/moozek/Projekty/swirl-wallpaper/tools/validate_we.py`
- Create: `/home/moozek/Projekty/swirl-wallpaper/tools/tests/test_validate_we.py`
- Create: `/home/moozek/Projekty/swirl-wallpaper/wallpaper-engine/project.json`
- Create: `/home/moozek/Projekty/swirl-wallpaper/wallpaper-engine/scene.json`
- Create: `/home/moozek/Projekty/swirl-wallpaper/wallpaper-engine/models/fullscreen.json`
- Create: `/home/moozek/Projekty/swirl-wallpaper/wallpaper-engine/materials/swirl.json`
- Copy: `/home/moozek/Projekty/swirl-wallpaper/assets/logo_atlas.png` → `/home/moozek/Projekty/swirl-wallpaper/wallpaper-engine/materials/logo_atlas.png`
- Create: `/home/moozek/Projekty/swirl-wallpaper/wallpaper-engine/README-WE.md`

**Interfaces:**
- Consumes: `wallpaper-engine/shaders/swirl.{vert,frag}` (Task 2) and `assets/logo_atlas.png` (Task 1).
- Produces:
  - `validate_we_project(we_dir: Path) -> list[str]` (returns empty list when valid, error strings otherwise) in `tools/validate_we.py`.
  - Complete `wallpaper-engine/` Scene ready to open in Windows Wallpaper Engine Editor, test on Desktop + Android, upload to Steam Workshop, and export `.mpkg` for Android 17 (and compatible with `linux-wallpaperengine`).

- [ ] **Step 1: Write failing tests in `tools/tests/test_validate_we.py`**

Test assertions:
1. `test_valid_we_project_passes`: runs `validate_we_project(Path("wallpaper-engine"))` and asserts `errors == []`.
2. `test_project_json_properties_and_defaults`: verifies all 14 user properties exist in `project.json` under `general.properties`, `logo_brand` defaults to `"auto"` (combo with `auto`, `knpimi`, `webdev`, `data_ai`, `cybersec`, `none`), `logo_opacity` defaults to `1.0`, `logo_language` defaults to `"pl"`, `logo_layout` defaults to `"auto"`, `color_from` is `"0.6235 0.3922 0.6510"` (`#9f64a6` in WE 0..1 RGB format) and `color_to` is `"0.1804 0.3922 0.6824"` (`#2e64ae`) — pinning **Review Focus #5**.
3. `test_scene_bindings_and_textures_exist`: verifies every `user` key referenced in `scene.json` `constantshadervalues` exists in `project.json`, every material/model/shader/texture path resolves on disk, and SceneScript for orb smoothing + 1.5s fade-out uses `engine.frametime` (clamped `<= 0.1`).
4. `test_validator_catches_broken_color_hex_and_bad_binding`: feeds mutated temp copies with `#9f64a6` hex color (invalid in WE) or dangling `user` binding and asserts `validate_we_project` returns errors.

- [ ] **Step 2: Run tests to verify failure**

Run: `python3 -m unittest tools/tests/test_validate_we.py -v`
Expected: FAIL (`ModuleNotFoundError: No module named 'tools.validate_we'`).

- [ ] **Step 3: Implement `tools/validate_we.py` and author `wallpaper-engine/` scene files & `README-WE.md`**

- `project.json`: `"type": "scene"`, `"file": "scene.json"`, `"preview": "preview.jpg"`, all 14 user properties (`palette_preset`, `color_from`, `color_to`, `logo_brand`, `logo_language`, `logo_layout`, `logo_position`, `logo_scale`, `logo_opacity`, `logo_pixelated`, `pixel_size`, `max_dim`, `orb_enabled`, `speed` — with conditional visibility on `color_from`/`color_to` when `palette_preset == "custom"`).
- `scene.json`: orthographic camera + single fullscreen quad image object bound to `materials/swirl.json` with `constantshadervalues` binding every property to the shader's `u_*` material keys, plus inline SceneScript updating `u_orb_pos` and `u_orb_alpha` (exponential smoothing `1 - exp(-dt * 14)` / `1 - exp(-dt * 10)`, `dt = Math.min(Math.max(engine.frametime, 0), 0.1)`, 1.5s stillness fade-out so touchscreens never keep a stuck orb).
- `materials/swirl.json` + `models/fullscreen.json`: binds `materials/logo_atlas.png` as texture 0 (`clamp` addressing, mipmaps enabled) with `shaders/swirl`.
- `README-WE.md`: concise instructions for opening `wallpaper-engine/` in Windows Wallpaper Engine Editor, configuring static 15 / 30 / 60 FPS in WE Performance settings, testing Desktop + Mobile preview, publishing to Steam Workshop, and exporting `.mpkg` for Android 17.

- [ ] **Step 4: Run tests to verify pass**

Run: `python3 -m unittest tools/tests/test_validate_we.py -v && python3 tools/validate_we.py wallpaper-engine`
Expected: PASS (`0 errors`).

- [ ] **Step 5: Commit**

```bash
git add tools/validate_we.py tools/tests/test_validate_we.py wallpaper-engine/
git commit -m "feat: add Wallpaper Engine scene package and static validator"
```

---

### Task 4: Linux Runner Core — Config, Presets, Power Reader & Dynamic FPS State Machine

**Files:**
- Create: `/home/moozek/Projekty/swirl-wallpaper/linux-runner/Cargo.toml`
- Create: `/home/moozek/Projekty/swirl-wallpaper/linux-runner/src/lib.rs`
- Create: `/home/moozek/Projekty/swirl-wallpaper/linux-runner/src/config.rs`
- Create: `/home/moozek/Projekty/swirl-wallpaper/linux-runner/src/power.rs`
- Create: `/home/moozek/Projekty/swirl-wallpaper/linux-runner/src/fps.rs`
- Create: `/home/moozek/Projekty/swirl-wallpaper/linux-runner/config.example.toml`

**Interfaces:**
- Consumes: `shaders/atlas_layout.json` slot numbering (`0..3` sygnets, `4..7` PL horizontal, `8..11` EN horizontal).
- Produces:
  - `Config`, `PalettePreset`, `LogoBrandSetting`, `ResolvedBrand`, `LogoLanguage`, `LogoLayout`, `LogoPosition`, `FpsMode`, `BackendChoice` in `config.rs`:
    - `Config::default() -> Config` (`KNPiMI`, `LogoBrandSetting::Auto`, `PL`, `Auto`, `Center`, `logo_scale = 0.38`, `logo_opacity = 1.0`, `logo_pixelated = false`, `pixel_size = 4`, `max_dim = 640`, `orb_enabled = true`, `speed = 1.0`, `fps_mode = FpsMode::Auto`)
    - `Config::from_toml_str(s: &str) -> Result<(Config, Vec<String>), ConfigError>` (parses TOML, clamps out-of-range numeric values with warnings, validates hex colors `#rrggbb`)
    - `Config::reload_or_keep(current: &Config, path: &Path) -> (Config, Option<String>)` (preserves `current` if file is malformed or unreadable — **Review Focus #1**)
    - `Config::resolve_colors(&self) -> ([f32; 3], [f32; 3])` (`(from_rgb, to_rgb)` in `0.0..=1.0`)
    - `Config::resolve_logo_slot(&self, width: u32, height: u32) -> i32` (`-1` for None, `0..11` for atlas slot; `aspect >= 1.2` → horizontal when `Auto`)
    - `LogoPosition::as_uniform(&self) -> i32` (`0=Center, 1=BottomRight, 2=BottomLeft, 3=TopRight, 4=TopLeft`)
  - `PowerSource` (`Ac` | `Battery`) and `read_power_source_from(dir: &Path) -> PowerSource` in `power.rs` (falls back to `PowerSource::Ac` when dir missing/empty — **Review Focus #4**).
  - `FpsController` and `PointerState` in `fps.rs`:
    - `FpsController::new(mode: FpsMode) -> Self`
    - `on_pointer_motion(&mut self, now_sec: f64)`
    - `on_pointer_leave(&mut self)`
    - `set_occluded(&mut self, occluded: bool)`
    - `target_fps(&self, now_sec: f64, power: PowerSource) -> u32` (`0`, `15`, `30`, or `60`)
    - `frame_interval(&self, now_sec: f64, power: PowerSource) -> Option<Duration>` (`None` when occluded/0 FPS)
    - `PointerState::step(&mut self, dt_sec: f64)` (clamps `dt` to `0.0..=0.1`, wraps `elapsed` mod `360.0`, applies `1 - exp(-dt * 14)` and `1 - exp(-dt * 10)` — **Review Focus #3**).

- [ ] **Step 1: Create `linux-runner/Cargo.toml` and write failing unit tests in `config.rs`, `power.rs`, and `fps.rs`**

Pin all core behaviors + Review Focus #1, #2, #3, #4:
- `test_default_config_values`: asserts `logo_opacity == 1.0`, `logo_brand == Auto`, `fps_mode == Auto`, `pixel_size == 4`, `max_dim == 640`, `KNPiMI` colors `(#9f64a6, #2e64ae)`.
- `test_auto_brand_matches_section_presets_and_falls_back_to_knpimi`: verifies all 6 presets (`KNPiMI`, `WebDev`, `Data&AI`, `CyberSec`, `OLED Dark` → `KNPiMI`, `Custom` → `KNPiMI`) + explicit override (`OLED Dark` + `CyberSec`, `KNPiMI` + `None` → slot `-1`).
- `test_responsive_logo_slot_aspect_threshold`: verifies `1920×1080` (`1.78`) → horizontal (`PL` slot `4`, `EN` slot `8`), `1080×2400` (`0.45`) → sygnet (slot `0`), `1200×1000` (`1.20`) → horizontal, `1000×1000` (`1.00`) → sygnet, and `0×0` returns `-1` safely without panic (**Review Focus #2**).
- `test_invalid_hex_and_clamping_and_reload_preserves_previous`: invalid hex `#zzzzzz` errors cleanly, `pixel_size = 0` clamps to `1` with warning, and `reload_or_keep` keeps previous valid config when reloading broken TOML (**Review Focus #1**).
- `test_power_source_reader`: temp dir with `BAT0/status = "Discharging\n"` → `Battery`, `"Charging\n"` → `Ac`, missing/empty dir → `Ac` (**Review Focus #4**).
- `test_fps_auto_transitions_and_static_modes`: verifies `Auto` starts at `15`, pointer motion ramps to `60` (AC) / `30` (Battery), stays active for `1.49s`, drops back to `15` at `1.51s` even without `on_pointer_leave` (**Review Focus #4**), drops to `0` when occluded; static `15`/`30`/`60` stay locked and drop to `0` when occluded.
- `test_pointer_step_clamps_suspend_dt_and_wraps_360s`: stepping with `dt = 300.0` yields finite non-NaN state clamped to `0.1s` step and `elapsed` stays in `[0.0, 360.0)` (**Review Focus #3**).

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test --manifest-path /home/moozek/Projekty/swirl-wallpaper/linux-runner/Cargo.toml --lib`
Expected: FAIL (unimplemented functions / compilation errors).

- [ ] **Step 3: Implement `config.rs`, `power.rs`, `fps.rs`, `lib.rs`, and `config.example.toml`**

Implement the exact signatures above cleanly with zero `unwrap()` on user input or sysfs reads.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test --manifest-path /home/moozek/Projekty/swirl-wallpaper/linux-runner/Cargo.toml --lib`
Expected: PASS (all unit tests green).

- [ ] **Step 5: Commit**

```bash
git add linux-runner/Cargo.toml linux-runner/Cargo.lock linux-runner/src/ linux-runner/config.example.toml
git commit -m "feat(linux): add config, preset resolver, power reader, and dynamic FPS engine"
```

---

### Task 5: Shared GLES 3.0 Renderer, Headless Offscreen Mode & Pixel-Parity Verification

**Files:**
- Create: `/home/moozek/Projekty/swirl-wallpaper/linux-runner/build.rs`
- Create: `/home/moozek/Projekty/swirl-wallpaper/linux-runner/src/gl_renderer.rs`
- Create: `/home/moozek/Projekty/swirl-wallpaper/linux-runner/src/headless.rs`
- Create: `/home/moozek/Projekty/swirl-wallpaper/linux-runner/tests/parity_render.rs`
- Output: `/home/moozek/Projekty/swirl-wallpaper/wallpaper-engine/preview.jpg`

**Interfaces:**
- Consumes: `linux-runner/shaders/swirl.{vert,frag}` (Task 2), `assets/logo_atlas.png` (Task 1), `Config` (Task 4).
- Produces:
  - `GlRenderer` in `gl_renderer.rs`:
    - `GlRenderer::new(gl: glow::Context) -> Result<Self, String>` (compiles embedded GLES 3.00 shaders, creates empty VAO for fullscreen triangle, decodes embedded `assets/logo_atlas.png` alpha channel into `GL_R8` texture with mipmaps + `GL_CLAMP_TO_EDGE`).
    - `render(&self, params: &RenderParams)` (uploads uniforms, sets viewport, draws 3-vertex fullscreen triangle; skips safely if `width == 0 || height == 0`).
    - `read_rgba_top_down(&self, width: u32, height: u32) -> Vec<u8>` (flips OpenGL bottom-up readback to top-down RGBA).
  - `render_offscreen_rgba(config: &Config, width: u32, height: u32, elapsed: f32, pointer: Option<(f32, f32, f32)>) -> Result<Vec<u8>, String>` and `render_frame_to_file(config: &Config, width: u32, height: u32, elapsed: f32, out_path: &Path) -> Result<(), String>` in `headless.rs` (creates headless EGL surfaceless / GBM / pbuffer GLES 3.0 context using `/dev/dri/renderD128` or default EGL display + FBO).

- [ ] **Step 1: Write failing parity integration tests in `linux-runner/tests/parity_render.rs`**

Include a clean 60-line direct reference port of `swirlRenderer.ts`'s analytical math (exact per-virtual-pixel + `BAYER_4X4`) inside the test file and assert:
1. `test_swirl_only_matches_reference_palette_and_pixels`: renders `640×360` with `logo_brand = None`, `elapsed = 12.5`, asserts every pixel is strictly one of the exact 4 quantized RGB colors of `#2e64ae` → `#9f64a6` (`<= 1` LSB rounding), and `>= 99.5%` of pixels match the reference implementation identically.
2. `test_loop_seam_0s_equals_360s`: renders at `elapsed = 0.0` and `elapsed = 360.0` and asserts pixel buffers are 100% identical (**Review Focus #3**).
3. `test_portrait_mobile_auto_selects_sygnet_and_preserves_orb_circularity`: renders `540×1200` (9:20 phone) with `KNPiMI` (`Auto` layout), verifies logo bounding box of pure-white pixels is approximately square (`0.9 <= w/h <= 1.1`) and centered, and renders an orb-only test confirming equal horizontal and vertical Gaussian radius (**Review Focus #2**).
4. `test_widescreen_auto_selects_horizontal_pl_and_en_and_ultrawide_bounds`: renders `1280×720` with `PL` vs `EN` (verifying wide bounding box `w/h > 2.5` and `PL != EN`), plus `2560×720` (32:9 super-ultrawide) confirming logo stays strictly inside `[0.05*H, 0.95*H]` (**Review Focus #2**).
5. `test_oled_dark_has_pure_black_band_and_pixelated_logo_mode`: renders `OLED Dark` (`#000000` present) and `logo_pixelated = true` without error.

- [ ] **Step 2: Run parity tests to verify failure**

Run: `cargo test --manifest-path /home/moozek/Projekty/swirl-wallpaper/linux-runner/Cargo.toml --test parity_render`
Expected: FAIL (missing `gl_renderer` / `headless` modules).

- [ ] **Step 3: Implement `build.rs`, `gl_renderer.rs`, and `headless.rs`**

- `build.rs`: emits `cargo:rerun-if-changed` for `shaders/swirl.vert`, `shaders/swirl.frag`, and `../assets/logo_atlas.png` so edits rebuild cleanly.
- `gl_renderer.rs`: single fullscreen triangle (`gl_VertexID`), `GL_R8` atlas upload with `glGenerateMipmap`, `GL_LINEAR_MIPMAP_LINEAR` min filter + `GL_LINEAR` mag filter (or `GL_NEAREST` optional), uniform caching, safe no-op on zero dimensions.
- `headless.rs`: uses `khronos-egl` (`EGL_PLATFORM_SURFACELESS_MESA` or `EGL_DEFAULT_DISPLAY` fallback with `EGL_OPENGL_ES3_BIT` + offscreen FBO texture attachment) so headless rendering works cleanly inside the sandbox & CI without needing a visible window, plus saves PNG or JPEG (`image` crate).

- [ ] **Step 4: Run parity tests to verify pass**

Run: `cargo test --manifest-path /home/moozek/Projekty/swirl-wallpaper/linux-runner/Cargo.toml --test parity_render`
Expected: PASS (all 5 GPU-rendered parity & layout tests pass!).

- [ ] **Step 5: Commit**

```bash
git add linux-runner/build.rs linux-runner/src/gl_renderer.rs linux-runner/src/headless.rs linux-runner/src/lib.rs linux-runner/tests/parity_render.rs
git commit -m "feat(linux): add GLES 3.0 renderer, headless EGL mode, and GPU pixel-parity tests"
```

---

### Task 6: Native Linux Display Backends (`wlr-layer-shell` Wayland, X11, `--preview`), CLI, Live Reload & Final Packaging

**Files:**
- Create: `/home/moozek/Projekty/swirl-wallpaper/linux-runner/src/wayland.rs`
- Create: `/home/moozek/Projekty/swirl-wallpaper/linux-runner/src/x11.rs`
- Create: `/home/moozek/Projekty/swirl-wallpaper/linux-runner/src/preview.rs`
- Create: `/home/moozek/Projekty/swirl-wallpaper/linux-runner/src/main.rs`
- Create: `/home/moozek/Projekty/swirl-wallpaper/linux-runner/systemd/swirl-wallpaper.service`
- Create: `/home/moozek/Projekty/swirl-wallpaper/README.md`
- Generate: `/home/moozek/Projekty/swirl-wallpaper/wallpaper-engine/preview.jpg`

**Interfaces:**
- Consumes: `Config`, `FpsController`, `PointerState`, `read_power_source`, `GlRenderer`, `render_frame_to_file` (Tasks 4 & 5).
- Produces:
  - CLI binary `swirl-wallpaper` with flags: `--config <PATH>`, `--backend auto|wayland|x11`, `--fps auto|15|30|60`, `--preset <NAME>`, `--brand <NAME>`, `--lang pl|en`, `--layout auto|horizontal|sygnet`, `--position <POS>`, `--scale <F>`, `--opacity <F>`, `--pixelated`, `--pixel-size <N>`, `--no-orb`, `--preview`, `--size WxH` (e.g. `1280x720` or `450x960`), `--render-frame <PATH>`, `--time <SEC>`.
  - `run_wayland(config_path: Option<PathBuf>, initial: Config) -> Result<(), String>`
  - `run_x11(config_path: Option<PathBuf>, initial: Config) -> Result<(), String>`
  - `run_preview(initial: Config, width: u32, height: u32) -> Result<(), String>`

- [ ] **Step 1: Write failing CLI + end-to-end integration tests in `linux-runner/tests/cli_smoke.rs`**

Test assertions:
1. `test_cli_render_frame_generates_png_and_jpg`: runs compiled binary `swirl-wallpaper --render-frame <tmp>/out.png --size 640x360 --preset cybersec --lang en --time 5.0` and `--render-frame <tmp>/preview.jpg --size 1280x720`, asserts exit code `0`, valid image files with exact dimensions, non-empty output.
2. `test_cli_invalid_config_exits_gracefully_with_fallback_or_clear_error`: passes nonexistent or malformed `--config`, asserts no panic and clear stderr message.
3. `test_cli_help_lists_all_flags`: runs `swirl-wallpaper --help`, asserts exit code `0` and mentions `--fps`, `--preset`, `--brand`, `--lang`, `--preview`, `--render-frame`.

- [ ] **Step 2: Run CLI tests to verify failure**

Run: `cargo test --manifest-path /home/moozek/Projekty/swirl-wallpaper/linux-runner/Cargo.toml --test cli_smoke`
Expected: FAIL (`main.rs` binary not implemented yet).

- [ ] **Step 3: Implement `wayland.rs`, `x11.rs`, `preview.rs`, `main.rs`, `swirl-wallpaper.service`, and `README.md`**

- `wayland.rs`: connects via `wayland-client`, binds `wl_compositor`, `wl_output`, `wl_seat` (pointer motion/enter/leave), and `zwlr_layer_shell_v1`; spawns one `BACKGROUND` layer surface (`exclusive_zone(-1)`, `keyboard_interactivity(None)`, anchored all 4 edges) + `wl_egl_window` + EGLSurface per output; respects `wl_output` scale factor; skips drawing when `width == 0 || height == 0`; pauses to 0 FPS while waiting on compositor `wl_surface.frame` callback (automatically pausing when output is off/occluded); sleeps cleanly via `poll()` timeout matching `FpsController::frame_interval` (zero busy-spin) while waking immediately on Wayland fd events, pointer motion, `SIGHUP` reload (`Config::reload_or_keep`), or `SIGINT`/`SIGTERM`.
- `x11.rs`: connects via Xlib (`x11-dl` `XOpenDisplay` so EGL binds directly to the native `Display*`), attaches to root/desktop window with `VisibilityNotify` occlusion tracking (`VisibilityFullyObscured` → `set_occluded(true)`), polls pointer motion only when unoccluded at target cadence, supports `SIGHUP` reload and clean shutdown.
- `preview.rs`: opens a normal decorated resizable Wayland `xdg_shell` (or X11 fallback) window at `--size WxH` with live mouse orb, live `Auto`/static FPS pacing, and Escape/`q` to quit so both desktop 16:9 and mobile 9:20 layouts can be tested interactively.
- `main.rs`: parses CLI with `clap`, resolves XDG config path, merges CLI overrides, handles `--render-frame`, `--preview`, or auto-selected Wayland/X11 background mode.
- `systemd/swirl-wallpaper.service`: clean user service (`ExecStart=%h/.local/bin/swirl-wallpaper`, `ExecReload=/bin/kill -HUP $MAINPID`, `Restart=on-failure`).
- `README.md`: installation & usage for Linux (build/install, `config.toml`, `SIGHUP` reload, `systemd --user`, `--preview`), Windows Wallpaper Engine, and Android 17 Wallpaper Engine (`.mpkg`).

- [ ] **Step 4: Generate `wallpaper-engine/preview.jpg` and run the full verification suite**

Run:
```bash
cargo test --manifest-path /home/moozek/Projekty/swirl-wallpaper/linux-runner/Cargo.toml
cargo build --release --manifest-path /home/moozek/Projekty/swirl-wallpaper/linux-runner/Cargo.toml
/home/moozek/Projekty/swirl-wallpaper/linux-runner/target/release/swirl-wallpaper --render-frame /home/moozek/Projekty/swirl-wallpaper/wallpaper-engine/preview.jpg --size 1280x720 --preset knpimi --lang pl --time 8.0
python3 -m unittest discover -s /home/moozek/Projekty/swirl-wallpaper/tools/tests -v
python3 /home/moozek/Projekty/swirl-wallpaper/tools/validate_we.py /home/moozek/Projekty/swirl-wallpaper/wallpaper-engine
```
Expected: ALL Rust unit/parity/CLI tests PASS, release binary builds cleanly, `wallpaper-engine/preview.jpg` exists (1280×720), ALL Python atlas/shader/WE tests PASS, and `validate_we.py` reports 0 errors!

- [ ] **Step 5: Commit**

```bash
git add linux-runner/ wallpaper-engine/preview.jpg README.md
git commit -m "feat(linux): add Wayland layer-shell, X11, preview, CLI, and docs"
```
