# Migration from Wallpaper Engine to Shared Native Rust Library & Cross-Platform Apps — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace Wallpaper Engine (`wallpaper-engine/`) completely with a shared native Rust core library (`crates/swirl-core`) powering standalone native apps for **Linux**, **Windows**, and **Android 15+**, with desktop systray + on-demand Settings UI, Android 15+ live-preview Settings + `WallpaperService`, and one unified GitHub Releases pipeline.

**Architecture:** Convert the repository into a Cargo workspace anchored by `crates/swirl-core` (config, `FpsController`, `PointerState`, `PowerSource`, embedded `2048×2048` `GL_R8` atlas, and `GlRenderer` supporting both `#version 300 es` for Linux/Android 15+ and `#version 330 core` for Windows WGL). Linux and Windows share an on-demand `egui` Settings subprocess (`crates/swirl-desktop-ui`) launched from lightweight native systrays so 24/7 wallpaper daemons keep ~10–15 MB RSS; Android 15+ wraps `swirl-core` as a 16 KB ELF-aligned JNI `cdylib` (`crates/swirl-android`) consumed by a thin Kotlin `WallpaperService` + Jetpack Compose live-preview app (`android/`).

**Tech Stack:** Rust 1.101+ Cargo workspace (`glow`, `image`, `serde`, `toml`, `clap`, `egui`/`eframe`, `ksni`, `wayland-*`, `khronos-egl`, `x11-dl`, `windows`, `jni`), GLSL ES 3.00 & Desktop GLSL 3.30 Core (`glslangValidator`), Python 3.14 (`tools/build_atlas.py`, `tools/emit_shaders.py`), Kotlin + Gradle + Jetpack Compose (Android SDK/NDK 35, `cargo-ndk`), GitHub Actions CI/Release.

**Spec:** [2026-12-31-we-to-native-migration-design.md](file:///home/moozek/Projekty/swirl-wallpaper__worktrees/feat-we-to-native-migration/docs/superpowers/specs/2026-12-31-we-to-native-migration-design.md)

## Global Constraints

- Canonical swirl constants and presets stay unchanged: `pixel_size = 4` (`1..=12`), `max_dim = 640` (`160..=1080`), `logo_scale = 0.38` (`0.15..=0.75`), `logo_opacity = 1.0` (`0.1..=1.0`), `speed = 1.0` (`0.25..=2.0`), `logo_pixelated = false`, `orb_enabled = true`, `fps_mode = "auto"`, `logo_brand = "auto"`, `logo_language = "pl"`, `logo_layout = "auto"` (`aspect >= 1.2` horizontal, `< 1.2` 1:1 sygnet), `logo_position = "center"`.
- Presets: `knpimi` (`#2e64ae` → `#9f64a6`), `webdev` (`#102a4c` → `#2e64ae`), `data_ai` (`#2b1830` → `#9f64a6`), `cybersec` (`#0b2418` → `#2e8555`), `oled_dark` (`#000000` → `#5c3a66`), `custom`.
- `Auto` FPS: `15` idle → `60` active on AC / `30` active on battery (`1.5s` hold) → `0` occluded; static `15`/`30`/`60` also pause to `0` when occluded; zero busy-spinning everywhere.
- Single `2048×2048` atlas (`assets/logo_atlas.png`) uploaded as `GL_R8` with mipmaps on all three platforms; no Wallpaper Engine files or validator remain.
- Desktop Settings window runs strictly on demand as a short-lived `swirl-wallpaper settings` subprocess (0 resident GUI RAM in the 24/7 wallpaper daemon); single-instance guards prevent duplicate daemons or duplicate Settings windows.
- Windows ships as a single standalone `.exe` (`#![windows_subsystem = "windows"]` with parent console attach for CLI subcommands), supporting Win10/early-Win11 and Win11 24H2+ `Progman`/`WorkerW` hierarchies, Per-Monitor DPI v2, independent per-monitor aspect ratios, and cursor polling + `WindowFromPoint` (no global `WH_MOUSE_LL` hook).
- Android targets API 35+ (`minSdk = 35`, `targetSdk = 35`, `compileSdk = 35`, `applicationId = "pl.knpimi.swirl"`), release ABI `arm64-v8a` (`x86_64` in debug), mandatory **16 KB ELF `LOAD` alignment** (`-Wl,-z,max-page-size=16384`, `jniLibs.useLegacyPackaging = false`), edge-to-edge `WindowInsets`, `Surface.setFrameRate()`, and canonical `config.toml` storage in `context.filesDir`.
- `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` must pass cleanly on Linux (Windows-only Win32 FFI gated behind `#[cfg(windows)]` while pure Windows logic stays host-testable).

## Review Focus

1. **Linux desktop session without D-Bus or `StatusNotifierWatcher`:** Missing or unreachable tray host must never abort daemon startup or stall the render loop; tray degrades cleanly with one stderr warning, and `--no-tray` skips D-Bus completely. *(Pinned in Task 5)*
2. **Windows negative-origin multi-monitor layouts and Win11 24H2+ `Progman`/`WorkerW` hierarchy:** Secondary monitors left/above primary have negative Win32 coordinates (requiring bounding-box normalization and GL bottom-up Y-flip for `glViewport`/`glScissor`), and Win11 24H2+ nests `WorkerW` inside `Progman` instead of as a top-level sibling. *(Pinned in Task 6)*
3. **Android 15+ 16 KB ELF page alignment and EGL surface teardown/recreation:** Non-16 KB `LOAD` alignment breaks Android 15+ 16 KB devices, and destroying/recreating the surface while config updates arrive must never leak GL handles or panic on stale/null handles. *(Pinned in Task 7 & Task 8)*
4. **Backward compatibility of existing Linux `config.toml` and partial/invalid hex edits in Settings UI:** Existing `~/.config/swirl-wallpaper/config.toml` files (with `backend = "wayland"` at top level) must deserialize identically after extracting `CoreConfig`, and typing an incomplete hex color (`#12`) in Settings must never clobber `config.toml`. *(Pinned in Task 3 & Task 4)*
5. **Dual GLSL dialect drift (`#version 300 es` vs `#version 330 core`) and residual WE symbols:** Any `precision` qualifier in `gl330` fails Windows WGL compilation, and any drift in `getAtlasSlot` UVs or non-uniform atlas sampling breaks logo rendering across platforms. *(Pinned in Task 1 & Task 2)*

---

## File Map

- `Cargo.toml`, `.cargo/config.toml`, `.gitignore` — Cargo workspace root, Android 16 KB linker flags, ignore rules.
- `tools/emit_shaders.py`, `tools/tests/test_emit_shaders.py` — dual GLSL emitter (`gles300` + `gl330`) and `glslangValidator` verification (WE files removed).
- `crates/swirl-core/` — shared Rust library (`config.rs`, `fps.rs`, `power.rs`, `gl_renderer.rs`, `icon.rs`, `build.rs`, generated `shaders/{gles300,gl330}/swirl.{vert,frag}`).
- `crates/swirl-desktop-ui/` — shared on-demand `egui`/`eframe` Settings window (`draft.rs`, `single_instance.rs`, `ui.rs`, `lib.rs`).
- `crates/swirl-linux/` — migrated Linux runner (`wayland.rs`, `x11.rs`, `preview.rs`, `headless.rs`, `pid.rs`, `power.rs`, `tray.rs`, `config.rs`, `lib.rs`, `main.rs`, `systemd/`, `config.example.toml`, `tests/`).
- `crates/swirl-windows/` — native Windows runner (`workerw.rs`, `monitors.rs`, `occlusion.rs`, `cli.rs`, `win32_host.rs`, `wgl.rs`, `ipc.rs`, `tray.rs`, `startup.rs`, `preview.rs`, `main.rs`, `lib.rs`).
- `crates/swirl-android/` — Android 15+ JNI `cdylib` (`engine.rs`, `lib.rs`).
- `android/` — Kotlin + Gradle Android 15+ project (`NativeBridge.kt`, `ConfigStore.kt`, `SwirlEglRenderer.kt`, `SwirlWallpaperService.kt`, `MainActivity.kt`, unit tests, Gradle config & manifest).
- `.github/workflows/ci.yml`, `.github/workflows/release.yml`, `install.sh`, `README.md` — automated CI, unified single-link GitHub Release pipeline, updated installer & peer docs.

---

### Task 1: Remove Wallpaper Engine & Dual-Emit GLES 3.00 + Desktop GL 3.30 Shaders

**Files:**
- Delete: `wallpaper-engine/` (entire directory)
- Delete: `tools/validate_we.py`, `tools/tests/test_validate_we.py`
- Modify: `shaders/swirl_core.glsl:1-9` (update header comment only; math unchanged)
- Modify: `tools/emit_shaders.py`
- Modify: `tools/tests/test_emit_shaders.py`
- Modify: `.gitignore`
- Output: `crates/swirl-core/shaders/gles300/swirl.{vert,frag}`, `crates/swirl-core/shaders/gl330/swirl.{vert,frag}`

**Interfaces:**
- Consumes: `shaders/swirl_core.glsl`, `shaders/atlas_layout.json`
- Produces:
  - `emit_all(core_path: Path, atlas_json: Path, gles300_dir: Path, gl330_dir: Path) -> None` in `tools/emit_shaders.py`
  - `crates/swirl-core/shaders/gles300/swirl.{vert,frag}` (`#version 300 es`, `precision highp float;`, `precision highp int;`)
  - `crates/swirl-core/shaders/gl330/swirl.{vert,frag}` (`#version 330 core`, zero `precision` qualifiers, identical uniforms & `getAtlasSlot`)

- [ ] **Step 1: Remove Wallpaper Engine files and update `.gitignore`**

Delete `wallpaper-engine/`, `tools/validate_we.py`, and `tools/tests/test_validate_we.py`.
Update `.gitignore` to ignore `/target/`, `linux-runner/target/`, `android/.gradle/`, `android/app/build/`, `android/local.properties`, `android/app/src/main/jniLibs/`, `__pycache__/`, `*.py[cod]`, `.pytest_cache/`.

- [ ] **Step 2: Write failing tests in `tools/tests/test_emit_shaders.py` (pins Review Focus #5)**

Replace WE tests in `tools/tests/test_emit_shaders.py` with tests covering both `gles300` and `gl330`:

```python
class TestEmitShaders(unittest.TestCase):
    def test_gles300_and_gl330_shaders_compile_with_glslang(self):
        with tempfile.TemporaryDirectory() as tmp:
            gles_dir = Path(tmp) / "gles300"
            gl330_dir = Path(tmp) / "gl330"
            emit_all(CORE_PATH, ATLAS_JSON, gles_dir, gl330_dir)

            for profile, directory, header in (
                ("gles300", gles_dir, "#version 300 es"),
                ("gl330", gl330_dir, "#version 330 core"),
            ):
                vert = directory / "swirl.vert"
                frag = directory / "swirl.frag"
                self.assertIn(header, vert.read_text(encoding="utf-8"))
                self.assertIn(header, frag.read_text(encoding="utf-8"))
                if profile == "gl330":
                    self.assertNotIn("precision highp", vert.read_text(encoding="utf-8"))
                    self.assertNotIn("precision highp", frag.read_text(encoding="utf-8"))
                for shader_path in (vert, frag):
                    res = subprocess.run(
                        ["glslangValidator", str(shader_path)],
                        capture_output=True, text=True, check=False,
                    )
                    self.assertEqual(res.returncode, 0, f"{profile} {shader_path.name}: {res.stdout}\n{res.stderr}")

    def test_no_residual_we_tokens_and_identical_atlas_rects(self):
        meta = json.loads(ATLAS_JSON.read_text(encoding="utf-8"))
        expected_rects = [tuple(s["uv_rect"]) for s in meta["slots"]]
        with tempfile.TemporaryDirectory() as tmp:
            gles_dir, gl330_dir = Path(tmp) / "gles300", Path(tmp) / "gl330"
            emit_all(CORE_PATH, ATLAS_JSON, gles_dir, gl330_dir)
            for label, frag_path in (("gles300", gles_dir / "swirl.frag"), ("gl330", gl330_dir / "swirl.frag")):
                src = frag_path.read_text(encoding="utf-8")
                for forbidden in ("g_Screen", "g_Time", "texSample2D", "CAST2(", "CAST3(", "CAST4("):
                    self.assertNotIn(forbidden, src, f"{label} leaked WE token {forbidden}")
                rects = _extract_uv_rects(src)
                self.assertEqual(len(rects), 12)
                for got, exp in zip(rects, expected_rects):
                    for c in range(4):
                        self.assertAlmostEqual(got[c], exp[c], delta=1e-5)

    def test_uniform_control_flow_logo_sampling_both_profiles(self):
        with tempfile.TemporaryDirectory() as tmp:
            gles_dir, gl330_dir = Path(tmp) / "gles300", Path(tmp) / "gl330"
            emit_all(CORE_PATH, ATLAS_JSON, gles_dir, gl330_dir)
            for frag_path in (gles_dir / "swirl.frag", gl330_dir / "swirl.frag"):
                src = frag_path.read_text(encoding="utf-8")
                comp = src[src.index("vec3 compositeLogo(") : src.index("void main()")]
                self.assertLess(comp.index("SWIRL_SAMPLE_ATLAS("), comp.index("if (!inside)"))
                self.assertLess(comp.index("SWIRL_SAMPLE_ATLAS_LOD("), comp.index("if (!inside)"))
```

- [ ] **Step 3: Run Python tests to verify failure**

Run: `python3 -m unittest discover -s tools/tests -v`
Expected: FAIL (`emit_all` still emits WE shaders and writes `g_Screen` / lacks `#version 330 core`).

- [ ] **Step 4: Update `tools/emit_shaders.py` and `shaders/swirl_core.glsl`, then emit shaders**

Refactor `tools/emit_shaders.py`:
- Replace `LINUX_VERT`/`WE_VERT`/`_build_we_frag` with `_build_vert(version_line: str, include_precision: bool) -> str` and `_build_frag(core_src, atlas_lookup, atlas_size, version_line, include_precision) -> str`.
- Update `emit_all(core_path: Path, atlas_json: Path, gles300_dir: Path, gl330_dir: Path) -> None` and CLI args `--gles300-dir` (default `crates/swirl-core/shaders/gles300`) and `--gl330-dir` (default `crates/swirl-core/shaders/gl330`).
- Update top 2 comment lines of `shaders/swirl_core.glsl` to reference GLES 3.00 and Desktop GL 3.30 Core (zero math changes).
- Run `python3 tools/emit_shaders.py`.

- [ ] **Step 5: Run Python test suite to verify pass**

Run: `python3 -m unittest discover -s tools/tests -v`
Expected: PASS (both `test_build_atlas.py` and `test_emit_shaders.py` pass with 0 failures).

- [ ] **Step 6: Commit**

```bash
git add -A
git commit -m "refactor: remove Wallpaper Engine and emit GLES 3.00 + GL 3.30 shaders"
```

---

### Task 2: Create Cargo Workspace & Shared `crates/swirl-core` Library

**Files:**
- Create: `Cargo.toml` (workspace root)
- Create: `crates/swirl-core/Cargo.toml`
- Create: `crates/swirl-core/build.rs`
- Create: `crates/swirl-core/src/lib.rs`
- Create: `crates/swirl-core/src/config.rs`
- Create: `crates/swirl-core/src/fps.rs`
- Create: `crates/swirl-core/src/power.rs`
- Create: `crates/swirl-core/src/gl_renderer.rs`
- Create: `crates/swirl-core/src/icon.rs`

**Interfaces:**
- Consumes: `crates/swirl-core/shaders/{gles300,gl330}/swirl.{vert,frag}`, `assets/logo_atlas.png`, `assets/logos/knpimi_sygnet.png`
- Produces (public API of `swirl_core`):
  - `swirl_core::config`: `CoreConfig`, `PalettePreset`, `LogoBrandSetting`, `ResolvedBrand`, `LogoLanguage`, `LogoLayout`, `LogoPosition`, `FpsMode`, `ConfigError`, `parse_hex_color(&str, &'static str) -> Result<[f32; 3], ConfigError>`, constants (`DEFAULT_*`, `MIN_*`, `MAX_*`), `CoreConfig::{from_toml_str, to_toml_string, save_atomic, clamp_and_warn, reload_or_keep, load_or_default, resolve_colors, resolve_brand, resolve_logo_slot}`.
  - `swirl_core::fps`: `FpsController`, `PointerState`, constants (`IDLE_FPS`, `ACTIVE_BATTERY_FPS`, `ACTIVE_AC_FPS`, `ACTIVE_HOLD_SEC`, `LOOP_PERIOD_SEC`, `MAX_STEP_DT_SEC`, `ORB_POS_RATE`, `ORB_ALPHA_RATE`).
  - `swirl_core::power`: `PowerSource::{Ac, Battery}`.
  - `swirl_core::gl_renderer`: `ShaderProfile::{Gles300, Gl330}` (`ShaderProfile::platform_default() -> Self`, `ShaderProfile::sources(self) -> (&'static str, &'static str)`), `RenderParams` (`RenderParams::from_config(&CoreConfig, u32, u32, f32, Option<(f32, f32, f32)>) -> Self`), `GlRenderer` (`new(glow::Context)`, `new_with_profile(glow::Context, ShaderProfile)`, `gl(&self)`, `render(&self, &RenderParams)`, `read_rgba_top_down(&self, u32, u32) -> Vec<u8>`).
  - `swirl_core::icon`: `tray_icon_rgba32() -> Result<(u32, u32, Vec<u8>), String>` (32×32 RGBA8) and `tray_icon_argb32() -> Result<(i32, i32, Vec<u8>), String>` (32×32 network-byte-order ARGB32 for D-Bus StatusNotifierItem).

- [ ] **Step 1: Scaffold root `Cargo.toml` and `crates/swirl-core/Cargo.toml` + `build.rs`**

Create root `Cargo.toml` with `[workspace]` (`resolver = "2"`, `members = ["crates/swirl-core"]` — subsequent tasks add each crate as it is created so every commit builds cleanly) and `[workspace.package]` (`version = "0.2.0"`, `edition = "2021"`).
Create `crates/swirl-core/Cargo.toml` with `glow = "0.17"`, `image = { version = "0.25", default-features = false, features = ["png"] }`, `serde = { version = "1", features = ["derive"] }`, `toml = "1"`, and dev-dep `tempfile = "3"`.
Create `crates/swirl-core/build.rs` emitting `cargo:rerun-if-changed` for `shaders/gles300/swirl.{vert,frag}`, `shaders/gl330/swirl.{vert,frag}`, `../../assets/logo_atlas.png`, and `../../assets/logos/knpimi_sygnet.png`.

- [ ] **Step 2: Write failing unit tests in `crates/swirl-core/src/{config,fps,gl_renderer,icon}.rs` (pins Review Focus #5)**

Port the existing `config.rs` (excluding Linux `BackendChoice`/XDG path tests) and `fps.rs` unit tests into `crates/swirl-core`, and add new tests:
- `gl_renderer::tests::test_shader_profiles_embed_expected_headers`: asserts `ShaderProfile::Gles300.sources()` contains `#version 300 es` + `precision highp` in both vert/frag, while `ShaderProfile::Gl330.sources()` contains `#version 330 core` and neither vert nor frag contains `precision highp`.
- `icon::tests::test_tray_icon_rgba_and_argb_dimensions_and_non_empty`: asserts `tray_icon_rgba32()` returns `(32, 32, buf)` with `buf.len() == 32 * 32 * 4` and >50 non-transparent pixels, and `tray_icon_argb32()` matches ARGB byte-swizzling `[A, R, G, B]` for every pixel.

- [ ] **Step 3: Run `cargo test -p swirl-core` to verify failure**

Run: `cargo test -p swirl-core`
Expected: FAIL (missing module implementations).

- [ ] **Step 4: Implement `crates/swirl-core/src/{lib,config,fps,power,gl_renderer,icon}.rs`**

- `config.rs`: Extract `CoreConfig` and all shared types/methods from `linux-runner/src/config.rs`, removing `BackendChoice` and `default_config_path()`. Preserve exact field names, aliases, defaults, clamping, and atomic temp-file save (`save_atomic` works on both Unix and Windows via `std::fs::rename` with Windows replace fallback if target exists — on Windows `fs::rename` fails if destination exists, so handle overwrite cleanly via `std::fs::rename` with `#[cfg(windows)]` `MoveFileExW(MOVEFILE_REPLACE_EXISTING)` or safe fallback!).
- `fps.rs`: Move `FpsController` and `PointerState` directly from `linux-runner/src/fps.rs`.
- `power.rs`: Define `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum PowerSource { Ac, Battery }`.
- `gl_renderer.rs`: Add `ShaderProfile::{Gles300, Gl330}` with `include_str!("../shaders/gles300/...")` and `include_str!("../shaders/gl330/...")`, `platform_default()` returning `Gl330` on `#[cfg(target_os = "windows")]` and `Gles300` otherwise, `GlRenderer::new_with_profile`, and `include_bytes!("../../../assets/logo_atlas.png")`.
- `icon.rs`: Decode embedded `../../../assets/logos/knpimi_sygnet.png`, resize to `32×32` with `image::imageops::FilterType::Lanczos3`, return RGBA8 and ARGB32 buffers.

- [ ] **Step 5: Run tests and clippy to verify pass**

Run: `cargo test -p swirl-core && cargo clippy -p swirl-core --all-targets -- -D warnings`
Expected: PASS with 0 warnings.

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml Cargo.lock crates/swirl-core
git commit -m "feat(core): extract shared swirl-core library into Cargo workspace"
```

---

### Task 3: Migrate `linux-runner/` → `crates/swirl-linux` & Preserve Full Parity

**Files:**
- Modify: `Cargo.toml` (add `"crates/swirl-linux"` to workspace members)
- Create: `crates/swirl-linux/Cargo.toml` (`name = "swirl-linux"`, `[[bin]] name = "swirl-wallpaper"`)
- Create: `crates/swirl-linux/src/config.rs` (`LinuxConfig`, `BackendChoice`, `default_config_path`)
- Move/Adapt: `linux-runner/src/{lib,main,wayland,x11,preview,headless,pid,power}.rs` → `crates/swirl-linux/src/`
- Move: `linux-runner/systemd/swirl-wallpaper.service`, `linux-runner/config.example.toml` → `crates/swirl-linux/`
- Move/Adapt: `linux-runner/tests/{parity_render,cli_smoke}.rs` → `crates/swirl-linux/tests/`
- Delete: `linux-runner/` (entire legacy directory)
- Modify: `install.sh` (build workspace `-p swirl-linux`, locate `target/release/swirl-wallpaper`, reference `crates/swirl-linux/systemd/` and `crates/swirl-linux/config.example.toml`)

**Interfaces:**
- Consumes: `swirl_core::{config::*, fps::*, power::PowerSource, gl_renderer::*}`
- Produces:
  - `swirl_linux::config::{BackendChoice, LinuxConfig}` (`LinuxConfig` flattens `CoreConfig` + `backend: BackendChoice`, preserving exact TOML schema of `linux-runner/config.example.toml`)
  - Binary `swirl-wallpaper` with identical CLI flags, `set`/`show`, `--preview`, `--render-frame`, and `install.sh` compatibility.

- [ ] **Step 1: Add `crates/swirl-linux` to workspace and write failing backward-compatibility test in `crates/swirl-linux/src/config.rs` (pins Review Focus #4)**

Write `test_legacy_linux_config_toml_deserializes_identically` parsing the verbatim contents of `config.example.toml` (with `backend = "x11"` and `palette_preset = "cybersec"`) into `LinuxConfig` and asserting `cfg.backend == BackendChoice::X11`, `cfg.core.palette_preset == PalettePreset::Cybersec`, and `cfg.to_toml_string()` round-trips back to an equal `LinuxConfig` with `backend = "x11"` at top level.

- [ ] **Step 2: Run test to verify failure**

Run: `cargo test -p swirl-linux test_legacy_linux_config_toml_deserializes_identically`
Expected: FAIL (unimplemented `LinuxConfig`).

- [ ] **Step 3: Implement `crates/swirl-linux`, migrate tests, update `install.sh`, and delete `linux-runner/`**

- Implement `LinuxConfig` with `#[serde(flatten)] pub core: CoreConfig` and `pub backend: BackendChoice`, delegating `from_toml_str`, `to_toml_string`, `save_atomic`, `reload_or_keep`, `load_or_default`, and `default_config_path()`.
- Adapt `wayland.rs`, `x11.rs`, `preview.rs`, `headless.rs`, `power.rs` (re-exporting `swirl_core::power::PowerSource`), `pid.rs`, `lib.rs`, `main.rs`, `tests/parity_render.rs`, and `tests/cli_smoke.rs` to import shared types from `swirl_core`.
- Update `install.sh` so it supports **both** building from the repo workspace (`cargo build --release --manifest-path "${SCRIPT_DIR}/Cargo.toml" -p swirl-linux`, binary at `${SCRIPT_DIR}/target/release/swirl-wallpaper`, service/config under `crates/swirl-linux/`) AND installing from an extracted release tarball (`--no-build` checking `${SCRIPT_DIR}/swirl-wallpaper`, `${SCRIPT_DIR}/swirl-wallpaper.service`, and `${SCRIPT_DIR}/config.example.toml` as fallbacks).
- Remove `linux-runner/`.

- [ ] **Step 4: Run full Linux test suite and clippy**

Run: `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS (all unit tests, `parity_render.rs` headless GLES3 parity tests, and `cli_smoke.rs` including `install.sh` tests pass with 0 warnings).

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "refactor(linux): migrate linux-runner to crates/swirl-linux using swirl-core"
```

---

### Task 4: Build Shared On-Demand Desktop Settings UI (`crates/swirl-desktop-ui`)

**Files:**
- Modify: `Cargo.toml` (add `"crates/swirl-desktop-ui"` to workspace members)
- Create: `crates/swirl-desktop-ui/Cargo.toml`
- Create: `crates/swirl-desktop-ui/src/lib.rs`
- Create: `crates/swirl-desktop-ui/src/draft.rs`
- Create: `crates/swirl-desktop-ui/src/single_instance.rs`
- Create: `crates/swirl-desktop-ui/src/ui.rs`

**Interfaces:**
- Consumes: `swirl_core::config::*`, `swirl_core::icon::tray_icon_rgba32`
- Produces:
  - `pub enum PlatformExtra { Linux { backend_label: &'static str, backend_idx: usize, backends: &'static [&'static str] }, Windows { start_with_windows: bool } }`
  - `pub struct SettingsDraft` with `new(CoreConfig, PlatformExtra)`, `set_color_from_text(&mut self, String)`, `set_color_to_text(&mut self, String)`, `mark_slider_changed(&mut self, now: Instant)`, `mark_immediate_change(&mut self)`, `take_ready_commit(&mut self, now: Instant) -> Option<CoreConfig>`, `reset_defaults(&mut self)`, `color_error(&self) -> Option<&str>`.
  - `pub struct SingleInstanceGuard` (`acquire(lock_name: &str) -> Result<Option<Self>, String>` — returns `Ok(None)` if another Settings window already holds the lock, `Ok(Some(guard))` when acquired; releases on `Drop`).
  - `pub fn run_settings_window<F>(title: &str, initial: CoreConfig, extra: PlatformExtra, on_apply: F) -> Result<(), String> where F: FnMut(&CoreConfig, &PlatformExtra) -> Result<(), String> + 'static`

- [ ] **Step 1: Add `crates/swirl-desktop-ui` to workspace with `eframe` (`glow`, `default_fonts`) and write failing unit tests in `draft.rs` and `single_instance.rs` (pins Review Focus #4)**

Tests in `draft.rs`:
- `test_invalid_hex_blocks_commit_and_preserves_valid_config`: setting `color_from_text` to `"#12"` records a non-empty `color_error()`, returns `None` from `take_ready_commit()`, and keeps `draft.last_valid().color_from == "#9f64a6"`. Fixing it to `"#112233"` clears the error and commits `"#112233"`.
- `test_slider_debounce_150ms_and_immediate_toggle`: `mark_slider_changed(t0)` returns `None` at `t0 + 100ms` and `Some(cfg)` at `t0 + 160ms`; `mark_immediate_change()` commits immediately at `t0`.
- `test_reset_defaults_restores_all_fields_and_triggers_commit`: mutating preset, pixel_size, orb_enabled, then calling `reset_defaults()` restores `CoreConfig::default()` and produces a ready commit.

Tests in `single_instance.rs`:
- `test_single_instance_guard_blocks_second_acquire_until_drop`: acquiring a unique temp lock name returns `Ok(Some(g1))`, second acquire returns `Ok(None)`, dropping `g1` lets third acquire return `Ok(Some(g2))`.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p swirl-desktop-ui`
Expected: FAIL (unimplemented modules).

- [ ] **Step 3: Implement `draft.rs`, `single_instance.rs`, `ui.rs`, and `lib.rs`**

- `draft.rs`: Pure `SettingsDraft` with 150ms slider debounce (`Duration::from_millis(150)`), hex color text buffers synced with `egui` RGB color picker, validation via `swirl_core::config::parse_hex_color`, and `clamp_and_warn()` before commit.
- `single_instance.rs`: On `#[cfg(unix)]`, `flock(LOCK_EX | LOCK_NB)` on a lock file in `$XDG_RUNTIME_DIR` (fallback `/tmp`); on `#[cfg(windows)]`, `CreateMutexW` (`Local\<lock_name>`) checking `ERROR_ALREADY_EXISTS`.
- `ui.rs`: Clean `eframe::App` (`460×680` default viewport, embedded KNPiMI window icon from `tray_icon_rgba32()`) exposing all 14 visual controls (hiding `color_from`/`color_to` unless `PalettePreset::Custom`, hiding logo controls when `LogoBrandSetting::None`), `fps_mode`, platform extra control (`Backend` selector on Linux; `Start with Windows` checkbox on Windows), inline status/error line, and **Reset to Defaults** button. Invokes `on_apply(&cfg, &extra)` whenever `draft.take_ready_commit(Instant::now())` fires.
- Note on `eframe` deps: configure `eframe` with `default-features = false, features = ["default_fonts", "glow", "wayland", "x11"]` on Unix and `features = ["default_fonts", "glow"]` on Windows to keep binary size minimal and avoid pulling unused `wgpu`/`persistence` bloat.

- [ ] **Step 4: Run tests and clippy**

Run: `cargo test -p swirl-desktop-ui && cargo clippy -p swirl-desktop-ui --all-targets -- -D warnings`
Expected: PASS with 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml Cargo.lock crates/swirl-desktop-ui
git commit -m "feat(desktop-ui): add shared on-demand egui settings window crate"
```

---

### Task 5: Integrate Linux Systray (`ksni`) & `swirl-wallpaper settings` Subcommand

**Files:**
- Modify: `crates/swirl-linux/Cargo.toml` (add `swirl-desktop-ui`, `ksni = "0.3"`)
- Create: `crates/swirl-linux/src/tray.rs`
- Modify: `crates/swirl-linux/src/lib.rs` (export `pub mod tray;`)
- Modify: `crates/swirl-linux/src/main.rs` (add `Commands::Settings(SettingsArgs)` and `--no-tray` flag)
- Modify: `crates/swirl-linux/src/wayland.rs` (start optional tray, poll tray event fd alongside Wayland & signal fds)
- Modify: `crates/swirl-linux/src/x11.rs` (start optional tray, poll tray event fd alongside X11 & signal fds)
- Modify: `crates/swirl-linux/tests/cli_smoke.rs` (add CLI + tray-fallback tests)

**Interfaces:**
- Consumes: `swirl_desktop_ui::{PlatformExtra, SingleInstanceGuard, run_settings_window}`, `swirl_core::icon::tray_icon_argb32`, `swirl_linux::pid::reload_running_daemon`
- Produces:
  - `swirl_linux::tray::{TrayAction, TrayHandle, apply_tray_action}`:
    - `apply_tray_action(action: TrayAction, config_path: &Path, current: &LinuxConfig) -> Result<Option<LinuxConfig>, String>`
    - `TrayHandle::spawn(config_path: Option<PathBuf>, initial: LinuxConfig) -> Option<Self>` (returns `None` after logging one stderr warning if D-Bus/SNI fails; exposes `read_fd() -> i32`, `drain_events() -> TrayEvents { reload, quit }`, `update_config(&LinuxConfig)`)
  - CLI: `swirl-wallpaper settings [--config <path>]` and `swirl-wallpaper --no-tray`.

- [ ] **Step 1: Write failing tests in `crates/swirl-linux/src/tray.rs` and `crates/swirl-linux/tests/cli_smoke.rs` (pins Review Focus #1)**

In `tray.rs`:
- `test_apply_tray_action_updates_config_atomically`: verifies `TrayAction::SetPreset(Cybersec)`, `TrayAction::SetBrand(Webdev)`, `TrayAction::SetLanguage(En)`, and `TrayAction::SetFps(FpsMode::Fps30)` save updated `LinuxConfig` atomically while preserving `backend` and untouched fields.
- `test_tray_spawn_degrades_gracefully_without_dbus`: running `TrayHandle::spawn` with `DBUS_SESSION_BUS_ADDRESS="unix:path=/nonexistent/swirl-test-dbus"` (in a subprocess or isolated test) does not panic and returns `None` cleanly.

In `cli_smoke.rs`:
- `test_cli_help_lists_settings_subcommand_and_no_tray_flag`: verifies `swirl-wallpaper --help` includes `settings` and `--no-tray`, and `swirl-wallpaper settings --help` exits 0.

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p swirl-linux tray cli_help`
Expected: FAIL (missing `tray` module and `settings` / `--no-tray`).

- [ ] **Step 3: Implement `crates/swirl-linux/src/tray.rs` and wire into `wayland.rs`, `x11.rs`, and `main.rs`**

- Implement `TrayService` (`ksni::Tray`) with `icon_pixmap()` returning `swirl_core::icon::tray_icon_argb32()`, menu entries (`Settings…`, `Preset ▸`, `Club Logo ▸`, `Language ▸`, `FPS Mode ▸`, `Quit`), using a non-blocking `pipe2` self-pipe (`O_NONBLOCK | O_CLOEXEC`) so tray actions immediately wake `poll()` in `wayland.rs` and `x11.rs` (zero busy-wait!).
- `Settings…` spawns `std::env::current_exe()` with `["settings"]` (plus `["--config", path]` if explicit).
- Implement `run_settings()` in `main.rs`: acquires `SingleInstanceGuard::acquire("swirl-wallpaper-settings")` (exits 0 cleanly if already open), loads effective `LinuxConfig`, runs `swirl_desktop_ui::run_settings_window(...)` whose `on_apply` saves atomically and calls `pid::reload_running_daemon(&pid::default_pid_path())`.
- Wire `no_tray: bool` into `wayland::run_wayland` and `x11::run_x11`, and call `tray.update_config(&config)` on `SIGHUP` reload so checkmarks stay in sync with CLI `set` / Settings window changes!

- [ ] **Step 4: Run full workspace tests and clippy**

Run: `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS with 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml Cargo.lock crates/swirl-linux
git commit -m "feat(linux): add ksni systray and on-demand swirl-wallpaper settings window"
```

---

### Task 6: Build Native Windows Runner (`crates/swirl-windows`)

**Files:**
- Modify: `Cargo.toml` (add `"crates/swirl-windows"` to workspace members)
- Create: `crates/swirl-windows/Cargo.toml` (`name = "swirl-windows"`, `[[bin]] name = "swirl-wallpaper"`)
- Create: `crates/swirl-windows/src/lib.rs`
- Create: `crates/swirl-windows/src/workerw.rs` (portable topology resolver + `#[cfg(windows)]` Win32 discovery)
- Create: `crates/swirl-windows/src/monitors.rs` (portable multi-monitor bounding box, GL viewport/scissor Y-flip, cursor UV mapping)
- Create: `crates/swirl-windows/src/occlusion.rs` (portable fullscreen/lock/desktop-hit-test decision logic)
- Create: `crates/swirl-windows/src/cli.rs` (CLI args + `%APPDATA%\swirl-wallpaper\config.toml` path resolver)
- Create: `crates/swirl-windows/src/wgl.rs` (`#[cfg(windows)]` WGL OpenGL 3.30 Core context + `GlRenderer`)
- Create: `crates/swirl-windows/src/ipc.rs` (`#[cfg(windows)]` single-instance mutex + hidden reload message window)
- Create: `crates/swirl-windows/src/startup.rs` (`#[cfg(windows)]` `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`)
- Create: `crates/swirl-windows/src/tray.rs` (`#[cfg(windows)]` Win32 `Shell_NotifyIconW` / `tray-icon` menu)
- Create: `crates/swirl-windows/src/preview.rs` (`#[cfg(windows)]` resizable WGL preview window)
- Create: `crates/swirl-windows/src/win32_host.rs` (`#[cfg(windows)]` `WorkerW` host + `MsgWaitForMultipleObjectsEx` loop)
- Create: `crates/swirl-windows/src/main.rs`

**Interfaces:**
- Consumes: `swirl_core::{config::CoreConfig, fps::*, power::PowerSource, gl_renderer::{GlRenderer, RenderParams, ShaderProfile}, icon::tray_icon_rgba32}`, `swirl_desktop_ui::{PlatformExtra, SingleInstanceGuard, run_settings_window}`
- Produces:
  - `swirl_windows::workerw`: `WindowNode { hwnd: usize, parent: Option<usize>, class_name: String, has_shelldll_defview_child: bool }`, `resolve_wallpaper_parent(progman: usize, nodes: &[WindowNode]) -> Option<usize>`
  - `swirl_windows::monitors`: `MonitorRect { left: i32, top: i32, right: i32, bottom: i32 }`, `GlViewport { x: i32, y: i32, width: u32, height: u32 }`, `VirtualDesktopLayout::from_monitors(Vec<MonitorRect>)`, `gl_viewport_for(&self, idx: usize) -> GlViewport`, `cursor_to_monitor_uv(&self, cursor_x: i32, cursor_y: i32) -> Option<(usize, f32, f32)>`
  - `swirl_windows::occlusion`: `OcclusionSnapshot { session_locked: bool, quns_fullscreen_or_busy: bool, all_monitors_covered_by_foreground: bool }`, `should_pause(&OcclusionSnapshot) -> bool`, `is_desktop_window_class(class_name: &str) -> bool`
  - `swirl_windows::cli`: `default_windows_config_path(appdata: Option<&str>) -> Option<PathBuf>`, `Cli` (`set`, `show`, `settings`, `--preview`, `--size`, `--config`, `--no-tray`)
  - Binary `swirl-wallpaper.exe` (Windows single standalone executable).

- [ ] **Step 1: Add `crates/swirl-windows` to workspace with `[target.'cfg(windows)'.dependencies]` (`windows`, `tray-icon`) and write failing unit tests in `workerw.rs`, `monitors.rs`, `occlusion.rs`, and `cli.rs` (pins Review Focus #2)**

- `workerw::tests::test_resolves_legacy_win10_and_win11_24h2_topologies`:
  - Case A (legacy Win10 / early Win11): top-level `WorkerW` #1 contains `SHELLDLL_DefView`, next top-level sibling `WorkerW` #2 is empty → returns `Some(workerw_2)`.
  - Case B (Win11 24H2+): `SHELLDLL_DefView` is a direct child of `Progman`, and `WorkerW` #3 is a child of `Progman` below `SHELLDLL_DefView` → returns `Some(workerw_3)`.
  - Case C (missing WorkerW): falls back cleanly to `Some(progman)` when `Progman` is valid, `None` when `progman == 0`.
- `monitors::tests::test_negative_origin_dual_monitor_gl_viewports_and_cursor_uv`:
  - Portrait secondary monitor `(-1080, -200, 0, 1720)` (1080×1920) to the left of landscape primary `(0, 0, 1920, 1080)`:
    - Virtual desktop total size is `3000×1920`, origin `(-1080, -200)`.
    - Primary monitor top-down offset `(1080, 200)` maps to OpenGL bottom-up `GlViewport { x: 1080, y: 1920 - (200 + 1080) = 640, width: 1920, height: 1080 }`.
    - Portrait secondary maps to `GlViewport { x: 0, y: 0, width: 1080, height: 1920 }`.
    - Cursor at `(-540, 760)` maps to `Some((0, 0.5, 0.5))` on portrait secondary; cursor at `(960, 540)` maps to `Some((1, 0.5, 0.5))` on landscape primary.
- `occlusion::tests::test_fullscreen_lock_and_desktop_class_detection`:
  - Verifies `should_pause` returns `true` for locked session, fullscreen D3D/busy, or foreground covering all monitors, `false` otherwise; `is_desktop_window_class` returns `true` for `Progman`, `WorkerW`, `SHELLDLL_DefView`, `SysListView32` and `false` for `Chrome_WidgetWin_1`.
- `cli::tests::test_windows_appdata_config_path`: verifies `default_windows_config_path(Some(r"C:\Users\Peer\AppData\Roaming"))` ends with `swirl-wallpaper/config.toml`.

- [ ] **Step 2: Run tests on Linux to verify failure**

Run: `cargo test -p swirl-windows`
Expected: FAIL (unimplemented modules).

- [ ] **Step 3: Implement portable modules (`workerw.rs`, `monitors.rs`, `occlusion.rs`, `cli.rs`) and `#[cfg(windows)]` host modules (`wgl.rs`, `ipc.rs`, `startup.rs`, `tray.rs`, `preview.rs`, `win32_host.rs`, `main.rs`)**

- Implement `workerw.rs`, `monitors.rs`, `occlusion.rs`, `cli.rs` cleanly with zero `#[cfg(windows)]` requirements for their core logic.
- Implement `#[cfg(windows)]` modules using `windows` crate:
  - `main.rs`: `#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]`; on CLI subcommands (`set`, `show`, `--help`, `--version`) call `AttachConsole(ATTACH_PARENT_PROCESS)` so terminal output works while Explorer double-click never flashes a console window; non-Windows `main()` prints clear message and exits non-zero (so workspace builds on Linux).
  - `wgl.rs`: temporary hidden dummy window to load `wglChoosePixelFormatARB`, `wglCreateContextAttribsARB` (3.3 Core Profile), `wglSwapIntervalEXT(0)`, then creates real pixel format + 3.3 Core context on the wallpaper/preview HWND and instantiates `GlRenderer::new_with_profile(gl, ShaderProfile::Gl330)`.
  - `win32_host.rs`: single-instance daemon mutex (relaunch spawns `settings`), `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)`, `SendMessageTimeoutW(progman, 0x052C, ...)`, attaches child window to `resolve_wallpaper_parent`, listens for `TaskbarCreated`, `WM_DISPLAYCHANGE`, `WM_WTSSESSION_CHANGE`, and reload IPC message; renders each monitor independently using `glViewport` + `glScissor` + `RenderParams::from_config(&config, vp.width, vp.height, ...)` (so mixed portrait/landscape monitors pick sygnet vs horizontal independently); polls `GetCursorPos` + `WindowFromPoint` and `GetSystemPowerStatus` every 2s; sleeps via `MsgWaitForMultipleObjectsEx` with exact timeout from `FpsController::frame_interval`; calls `SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, None, SPIF_SENDCHANGE)` on clean exit.
  - `tray.rs` & `startup.rs`: Win32 systray menu (`Settings…`, `Preset ▸`, `Club Logo ▸`, `Language ▸`, `FPS Mode ▸`, `Start with Windows`, `Quit`) synced with `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\SwirlWallpaper`.

- [ ] **Step 4: Run workspace tests and clippy on Linux (and check Windows target if installed)**

Run: `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS (all portable Windows tests pass on Linux, 0 warnings; full Windows binary compilation verified on `windows-latest` in Task 8 CI).

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml Cargo.lock crates/swirl-windows
git commit -m "feat(windows): add native WorkerW + WGL GL 3.30 runner with systray and settings"
```

---

### Task 7: Build Native Android 15+ Library (`crates/swirl-android`) & Kotlin App (`android/`)

**Files:**
- Modify: `Cargo.toml` (add `"crates/swirl-android"` to workspace members)
- Create: `.cargo/config.toml` (16 KB ELF alignment linker flags for `aarch64-linux-android` & `x86_64-linux-android`)
- Create: `crates/swirl-android/Cargo.toml` (`crate-type = ["cdylib", "rlib"]`, deps: `swirl-core`, `glow`, `jni = "0.21"`, `khronos-egl = { version = "6", features = ["dynamic"] }`)
- Create: `crates/swirl-android/src/engine.rs`
- Create: `crates/swirl-android/src/lib.rs`
- Create: `android/settings.gradle.kts`, `android/build.gradle.kts`, `android/gradle.properties`
- Create: `android/app/build.gradle.kts` (`minSdk = 35`, `targetSdk = 35`, `compileSdk = 35`, `applicationId = "pl.knpimi.swirl"`, `jniLibs.useLegacyPackaging = false`)
- Create: `android/app/src/main/AndroidManifest.xml`
- Create: `android/app/src/main/res/xml/swirl_wallpaper.xml`
- Create: `android/app/src/main/res/values/strings.xml`, `android/app/src/main/res/values/themes.xml`
- Create: `android/app/src/main/res/mipmap-anydpi-v26/ic_launcher.xml` + PNG icon generated from `assets/logos/knpimi_sygnet.png`
- Create: `android/app/src/main/kotlin/pl/knpimi/swirl/NativeBridge.kt`
- Create: `android/app/src/main/kotlin/pl/knpimi/swirl/ConfigStore.kt`
- Create: `android/app/src/main/kotlin/pl/knpimi/swirl/SwirlEglRenderer.kt`
- Create: `android/app/src/main/kotlin/pl/knpimi/swirl/SwirlWallpaperService.kt`
- Create: `android/app/src/main/kotlin/pl/knpimi/swirl/MainActivity.kt`
- Create: `android/app/src/test/kotlin/pl/knpimi/swirl/ConfigStoreTest.kt`

**Interfaces:**
- Consumes: `swirl_core::{config::CoreConfig, fps::*, power::PowerSource, gl_renderer::{GlRenderer, RenderParams, ShaderProfile}}`
- Produces:
  - `swirl_android::engine::{SwirlEngine, StepOutcome}` (`new_headless(toml: &str)`, `update_config(&mut self, toml: &str) -> Result<(), String>`, `resize(&mut self, w: u32, h: u32)`, `on_touch(&mut self, nx: f32, ny: f32)`, `set_occluded(&mut self, occluded: bool)`, `step_logic(&mut self, dt_sec: f64, power: PowerSource) -> StepOutcome { should_render: bool, target_fps: u32, params: RenderParams }`)
  - Exact JNI exports in `pl.knpimi.swirl.NativeBridge`:
    - `nativeCreate(configToml: String): Long`
    - `nativeDestroy(handle: Long)`
    - `nativeUpdateConfig(handle: Long, configToml: String): Boolean`
    - `nativeResize(handle: Long, width: Int, height: Int)`
    - `nativeOnTouch(handle: Long, nx: Float, ny: Float)`
    - `nativeSetOccluded(handle: Long, occluded: Boolean)`
    - `nativeStepAndRender(handle: Long, dtSec: Double, onBattery: Boolean): Int`
    - `nativeDefaultConfigToml(): String`

- [ ] **Step 1: Add `crates/swirl-android` to workspace, create `.cargo/config.toml` (16 KB alignment), and write failing unit tests in `crates/swirl-android/src/engine.rs` (pins Review Focus #3)**

Configure `.cargo/config.toml`:
```toml
[target.aarch64-linux-android]
rustflags = ["-C", "link-arg=-Wl,-z,max-page-size=16384"]

[target.x86_64-linux-android]
rustflags = ["-C", "link-arg=-Wl,-z,max-page-size=16384"]
```

Write host-runnable unit tests in `crates/swirl-android/src/engine.rs`:
- `test_engine_auto_fps_touch_ramp_battery_and_occlusion`: verifies idle `15` FPS → `on_touch` ramps to `60` on AC / `30` on battery → decays back to `15` after `1.6s` → `set_occluded(true)` returns `target_fps == 0` and `should_render == false`.
- `test_engine_portrait_vs_landscape_logo_slot_and_invalid_config_preserved`: verifies `resize(1080, 2400)` yields sygnet slot `0` while `resize(2400, 1080)` yields horizontal PL slot `4`; passing malformed TOML to `update_config()` returns `Err` and preserves the previous valid config.
- `test_engine_zero_size_and_null_handle_safety`: verifies `resize(0, 0)` sets `should_render == false` without panicking, and `destroy_handle(0)` / operations on `handle == 0` are safe no-ops.

- [ ] **Step 2: Run Rust tests to verify failure**

Run: `cargo test -p swirl-android`
Expected: FAIL (unimplemented `engine.rs`).

- [ ] **Step 3: Implement `crates/swirl-android/src/{engine,lib}.rs`**

- `engine.rs`: Implement `SwirlEngine` separating pure state stepping (`step_logic`) from GL draw (`attach_gl(gl)` / `step_and_render(dt_sec, on_battery)`), clamping `dt_sec <= 0.1` via `PointerState`, rejecting malformed config updates while keeping prior valid config, and safely ignoring `0×0` dimensions.
- `lib.rs`: Implement all 8 `#[no_mangle] pub extern "system" fn Java_pl_knpimi_swirl_NativeBridge_*` functions using `jni::JNIEnv`, checking `handle == 0` safely before `Box::from_raw` / deref, and loading GLES 3.0 proc addresses via `khronos_egl::DynamicInstance` (`libEGL.so`).

- [ ] **Step 4: Run Rust workspace tests and clippy**

Run: `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS (`swirl-core`, `swirl-desktop-ui`, `swirl-linux`, `swirl-windows`, and `swirl-android` all build and pass tests cleanly on Linux with 0 warnings).

- [ ] **Step 5: Scaffold Android 15+ Kotlin + Gradle project (`android/`) and JVM tests**

- Build `android/` Gradle Kotlin DSL project (`minSdk = 35`, `targetSdk = 35`, `compileSdk = 35`, `applicationId = "pl.knpimi.swirl"`, Jetpack Compose BOM, `packaging { jniLibs { useLegacyPackaging = false } }`, ABI splits/filter `arm64-v8a` for release and `arm64-v8a` + `x86_64` for debug, release signing read from `ANDROID_KEYSTORE_PATH` / `ANDROID_KEYSTORE_PASSWORD` / `ANDROID_KEY_ALIAS` / `ANDROID_KEY_PASSWORD` env vars when present).
- Implement `NativeBridge.kt` matching exact JNI signatures.
- Implement `ConfigStore.kt` reading/writing canonical `config.toml` inside `context.filesDir` (serializing all 14 visual settings + `fps_mode` matching `swirl-core::CoreConfig` keys exactly) + `MutableStateFlow<SwirlConfig>` live broadcast, and `ConfigStoreTest.kt` verifying parse/serialize round-trip and clamping defaults.
- Implement `SwirlEglRenderer.kt`: dedicated `Thread` owning `EGL14` ES 3.0 context/surface lifecycle, calling `NativeBridge.nativeCreate` on surface attach and `nativeDestroy` before surface/context teardown (never leaking handles on rotation/fold/lock), invoking `surface.setFrameRate(fps.toFloat(), Surface.FRAME_RATE_COMPATIBILITY_DEFAULT, Surface.CHANGE_FRAME_RATE_ONLY_IF_SEAMLESS)` when target FPS changes, and sleeping cleanly (`lock.wait(intervalMs)` / indefinite wait when `fps == 0`).
- Implement `SwirlWallpaperService.kt` (`WallpaperService` + `Engine` forwarding `onSurfaceCreated`/`Changed`/`Destroyed`, `onVisibilityChanged`, `onTouchEvent`, `BatteryManager` + `PowerManager.isPowerSaveMode`, and `ConfigStore` updates).
- Implement `MainActivity.kt` (registered as both `MAIN/LAUNCHER` and `android:settingsActivity` in `res/xml/swirl_wallpaper.xml`): edge-to-edge Compose (`enableEdgeToEdge()`, `WindowInsets.safeDrawing`) with live `SurfaceView` preview running `SwirlEglRenderer`, scrollable settings controls for all 14 visual properties (conditional custom hex/RGB pickers for `Custom`, conditional logo controls when brand != `None`) + `FPS Mode`, Reset to Defaults, and **"Set as Wallpaper"** button launching `WallpaperManager.ACTION_CHANGE_LIVE_WALLPAPER` targeting `SwirlWallpaperService` (with fallback to `ACTION_LIVE_WALLPAPER_CHOOSER`).

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml Cargo.lock .cargo/config.toml crates/swirl-android android
git commit -m "feat(android): add 16KB-aligned swirl-android JNI library and Android 15+ app"
```

---

### Task 8: Unified CI, Single-Link GitHub Release Pipeline, & Documentation

**Files:**
- Create: `.github/workflows/ci.yml`
- Create: `.github/workflows/release.yml`
- Modify: `README.md`

**Interfaces:**
- Consumes: Workspace crates (`swirl-core`, `swirl-desktop-ui`, `swirl-linux`, `swirl-windows`, `swirl-android`), `android/`, `tools/`, `install.sh`
- Produces:
  - `.github/workflows/ci.yml` validating Linux, Windows, and Android 15+ (including `readelf -l` 16 KB `Align 0x4000` assertion — pins Review Focus #3)
  - `.github/workflows/release.yml` publishing one GitHub Release with:
    - `swirl-wallpaper-<tag>-linux-x86_64.tar.gz`
    - `swirl-wallpaper-<tag>-windows-x86_64.exe`
    - `swirl-wallpaper-<tag>-android15-arm64.apk`
    - `SHA256SUMS.txt`
  - Updated `README.md` pointing KNPiMI peers to the single GitHub Releases link with Linux, Windows, and Android 15+ install/usage instructions and zero Wallpaper Engine references.

- [ ] **Step 1: Create `.github/workflows/ci.yml` and `.github/workflows/release.yml` (pins Review Focus #3)**

- `ci.yml` runs on `push` / `pull_request`:
  - `linux` (`ubuntu-latest`): install `libwayland-dev`, `libx11-dev`, `libegl1-mesa-dev`, `libgles2-mesa-dev`, `glslang-tools`, `python3-pil`; run `python3 -m unittest discover -s tools/tests -v`, `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`.
  - `windows` (`windows-latest`): run `cargo test -p swirl-core -p swirl-desktop-ui -p swirl-windows`, `cargo clippy -p swirl-windows --all-targets -- -D warnings`, `cargo build --release -p swirl-windows`.
  - `android` (`ubuntu-latest`): set up JDK 21, Gradle 8.11+ (`gradle/actions/setup-gradle@v4`), Android SDK 35 + NDK r28, `rustup target add aarch64-linux-android`, install `cargo-ndk`, build `libswirl_android.so` into `android/app/src/main/jniLibs/arm64-v8a/`, verify every `LOAD` segment alignment in `readelf -l` is a multiple of `0x4000` (`>= 16384`), and run `gradle -p android testDebugUnitTest assembleDebug`.
- `release.yml` runs on `push.tags: ['v*']` and `workflow_dispatch`:
  - Builds Linux release tarball (`swirl-wallpaper`, `install.sh`, `swirl-wallpaper.service`, `config.example.toml`), Windows release `.exe`, and Android 15+ `arm64-v8a` release `.apk` (using `gradle/actions/setup-gradle@v4` and decoding `ANDROID_KEYSTORE_BASE64` secret when present, failing clearly on tag release if signing secrets are missing), runs the same 16 KB `readelf -l` assertion, generates `SHA256SUMS.txt`, and publishes all assets to one GitHub Release via `softprops/action-gh-release`.

- [ ] **Step 2: Update `README.md`**

- Remove all Wallpaper Engine sections, `.mpkg` instructions, and `validate_we.py` commands.
- Lead with a prominent **Download (Single Link for KNPiMI Peers)** section pointing to GitHub Releases with concise steps for:
  - **Linux:** extract tarball & run `./install.sh --no-build` (or build from source), systray + `swirl-wallpaper settings` + `swirl-wallpaper set/show`.
  - **Windows:** download standalone `swirl-wallpaper-*-windows-x86_64.exe` and run (document SmartScreen "More info → Run anyway" for unsigned club release, systray, Settings window, Start with Windows).
  - **Android 15+:** install `swirl-wallpaper-*-android15-arm64.apk`, open **KNPiMI Swirl**, customize live preview, tap **Set as Wallpaper**.
- Update Repository Layout & Verification commands to reflect the new workspace (`crates/*`, `android/`, `tools/`).

- [ ] **Step 3: Validate YAML syntax, Python tests, Rust workspace tests, clippy, and zero WE references**

Run:
```bash
python3 -c 'import pathlib; [assert_nonempty := p.read_text(encoding="utf-8") for p in sorted(pathlib.Path(".github/workflows").glob("*.yml"))]; print("Workflows checked:", len(list(pathlib.Path(".github/workflows").glob("*.yml"))))'
python3 -c 'import importlib.util, pathlib; yaml = __import__("yaml") if importlib.util.find_spec("yaml") else None; [yaml.safe_load(p.read_text(encoding="utf-8")) for p in pathlib.Path(".github/workflows").glob("*.yml")] if yaml else print("PyYAML not installed; skipped YAML parse")'
python3 -m unittest discover -s tools/tests -v
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
! test -e wallpaper-engine && ! test -e tools/validate_we.py && ! test -e linux-runner
```
Expected: All commands succeed with exit code 0, zero warnings, and zero legacy WE/linux-runner directories remaining.

- [ ] **Step 4: Commit**

```bash
git add .github/workflows/ci.yml .github/workflows/release.yml README.md
git commit -m "ci: add unified Linux/Windows/Android 15+ CI and single-link release workflow"
```
