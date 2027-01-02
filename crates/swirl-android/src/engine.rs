use swirl_core::config::CoreConfig;
use swirl_core::fps::{FpsController, PointerState};
use swirl_core::gl_renderer::{GlRenderer, RenderParams, ShaderProfile};
use swirl_core::power::PowerSource;

#[derive(Debug, Clone, Copy)]
pub struct StepOutcome {
    pub should_render: bool,
    pub target_fps: u32,
    pub params: RenderParams,
}

pub struct SwirlEngine {
    config: CoreConfig,
    fps: FpsController,
    pointer: PointerState,
    renderer: Option<GlRenderer>,
    width: u32,
    height: u32,
    clock_sec: f64,
}

impl SwirlEngine {
    pub fn new_headless(toml: &str) -> Result<Self, String> {
        let (config, _warnings) = CoreConfig::from_toml_str(toml).map_err(|e| e.to_string())?;
        let fps = FpsController::new(config.fps_mode);
        Ok(Self {
            config,
            fps,
            pointer: PointerState::new(),
            renderer: None,
            width: 0,
            height: 0,
            clock_sec: 0.0,
        })
    }

    pub fn update_config(&mut self, toml: &str) -> Result<(), String> {
        let (config, _warnings) = CoreConfig::from_toml_str(toml).map_err(|e| e.to_string())?;
        self.fps.set_mode(config.fps_mode);
        self.config = config;
        Ok(())
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.width = width;
        self.height = height;
    }

    pub fn on_touch(&mut self, nx: f32, ny: f32) {
        let nx = f64::from(nx);
        let ny = f64::from(ny);
        if nx.is_finite() && ny.is_finite() {
            self.pointer.set_pointer(nx, ny);
            self.fps.on_pointer_motion(self.clock_sec);
        }
    }

    pub fn set_occluded(&mut self, occluded: bool) {
        self.fps.set_occluded(occluded);
    }

    pub fn step_logic(&mut self, dt_sec: f64, power: PowerSource) -> StepOutcome {
        if dt_sec.is_finite() && dt_sec > 0.0 {
            self.clock_sec += dt_sec;
        }

        let target_fps = if self.width == 0 || self.height == 0 {
            0
        } else {
            self.fps.target_fps(self.clock_sec, power)
        };
        let should_render = target_fps > 0;

        if should_render {
            self.pointer
                .step_with_speed(dt_sec, f64::from(self.config.speed));
        }

        let (px, py) = self.pointer.position();
        let orb_alpha = self.pointer.effective_orb_alpha(self.config.orb_enabled);
        let params = RenderParams::from_config(
            &self.config,
            self.width,
            self.height,
            self.pointer.elapsed() as f32,
            Some((px, py, orb_alpha)),
        );

        StepOutcome {
            should_render,
            target_fps,
            params,
        }
    }

    pub fn attach_gl(&mut self, gl: glow::Context) -> Result<(), String> {
        let renderer = GlRenderer::new_with_profile(gl, ShaderProfile::Gles300)?;
        self.renderer = Some(renderer);
        Ok(())
    }

    pub fn step_and_render(&mut self, dt_sec: f64, on_battery: bool) -> u32 {
        let power = if on_battery {
            PowerSource::Battery
        } else {
            PowerSource::Ac
        };
        let outcome = self.step_logic(dt_sec, power);
        if outcome.should_render {
            if let Some(renderer) = &self.renderer {
                renderer.render(&outcome.params);
            }
        }
        outcome.target_fps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_engine_auto_fps_touch_ramp_battery_and_occlusion() {
        let mut engine = SwirlEngine::new_headless("").expect("default config should succeed");
        engine.resize(1080, 2400);

        let idle_ac = engine.step_logic(0.016, PowerSource::Ac);
        assert!(idle_ac.should_render);
        assert_eq!(idle_ac.target_fps, 15);

        let idle_bat = engine.step_logic(0.016, PowerSource::Battery);
        assert!(idle_bat.should_render);
        assert_eq!(idle_bat.target_fps, 15);

        engine.on_touch(0.4, 0.6);
        let active_ac = engine.step_logic(0.016, PowerSource::Ac);
        assert!(active_ac.should_render);
        assert_eq!(active_ac.target_fps, 60);

        let active_bat = engine.step_logic(0.016, PowerSource::Battery);
        assert!(active_bat.should_render);
        assert_eq!(active_bat.target_fps, 30);

        let decayed = engine.step_logic(1.6, PowerSource::Ac);
        assert!(decayed.should_render);
        assert_eq!(decayed.target_fps, 15);

        engine.on_touch(0.2, 0.3);
        engine.set_occluded(true);
        let occluded = engine.step_logic(0.016, PowerSource::Ac);
        assert!(!occluded.should_render);
        assert_eq!(occluded.target_fps, 0);
    }

    #[test]
    fn test_engine_portrait_vs_landscape_logo_slot_and_invalid_config_preserved() {
        let mut engine = SwirlEngine::new_headless(
            "palette_preset = \"cybersec\"\nlogo_language = \"pl\"\npixel_size = 6\n",
        )
        .expect("valid config should succeed");

        engine.resize(1080, 2400);
        let portrait = engine.step_logic(0.016, PowerSource::Ac);
        assert!(portrait.should_render);
        // Auto brand matches Cybersec (index 3); portrait selects sygnet slot 3.
        assert_eq!(portrait.params.logo_slot, 3);

        engine.resize(2400, 1080);
        let landscape = engine.step_logic(0.016, PowerSource::Ac);
        assert!(landscape.should_render);
        // Landscape selects horizontal PL slot 4 + 3 = 7.
        assert_eq!(landscape.params.logo_slot, 7);

        let mut default_engine = SwirlEngine::new_headless("").expect("default config");
        default_engine.resize(1080, 2400);
        assert_eq!(
            default_engine
                .step_logic(0.016, PowerSource::Ac)
                .params
                .logo_slot,
            0
        );
        default_engine.resize(2400, 1080);
        assert_eq!(
            default_engine
                .step_logic(0.016, PowerSource::Ac)
                .params
                .logo_slot,
            4
        );

        let err = engine.update_config("palette_preset = \"webdev\"\npixel_size = [broken");
        assert!(err.is_err(), "malformed TOML should return Err");

        let err_hex = engine.update_config("color_from = \"#zzzzzz\"");
        assert!(err_hex.is_err(), "invalid hex color should return Err");

        let after_err = engine.step_logic(0.016, PowerSource::Ac);
        assert_eq!(after_err.params.logo_slot, 7);
        assert!((after_err.params.pixel_size - 6.0).abs() < 1e-6);
    }

    #[test]
    fn test_engine_zero_size() {
        let mut engine = SwirlEngine::new_headless("").expect("default config");
        engine.resize(0, 0);
        let zero = engine.step_logic(0.016, PowerSource::Ac);
        assert!(!zero.should_render);
        assert_eq!(zero.target_fps, 0);

        engine.resize(1080, 0);
        assert!(!engine.step_logic(0.016, PowerSource::Ac).should_render);

        engine.resize(0, 2400);
        assert!(!engine.step_logic(0.016, PowerSource::Ac).should_render);
    }

    #[test]
    fn test_android_config_store_toml_parity() {
        #[allow(clippy::too_many_arguments)]
        let format_android_toml = |preset: &str,
                                   shape: &str,
                                   brand: &str,
                                   lang: &str,
                                   layout: &str,
                                   position: &str,
                                   scale: &str,
                                   opacity: &str,
                                   pixelated: bool,
                                   pixel_size: u32,
                                   max_dim: u32,
                                   orb_enabled: bool,
                                   speed: &str,
                                   fps_mode: &str| {
            format!(
                concat!(
                    "palette_preset = \"{preset}\"\n",
                    "shape = \"{shape}\"\n",
                    "color_from = \"#9f64a6\"\n",
                    "color_to = \"#2e64ae\"\n",
                    "logo_brand = \"{brand}\"\n",
                    "logo_language = \"{lang}\"\n",
                    "logo_layout = \"{layout}\"\n",
                    "logo_position = \"{position}\"\n",
                    "logo_scale = {scale}\n",
                    "logo_opacity = {opacity}\n",
                    "logo_pixelated = {pixelated}\n",
                    "pixel_size = {pixel_size}\n",
                    "max_dim = {max_dim}\n",
                    "orb_enabled = {orb_enabled}\n",
                    "speed = {speed}\n",
                    "fps_mode = \"{fps_mode}\"\n",
                ),
                preset = preset,
                shape = shape,
                brand = brand,
                lang = lang,
                layout = layout,
                position = position,
                scale = scale,
                opacity = opacity,
                pixelated = pixelated,
                pixel_size = pixel_size,
                max_dim = max_dim,
                orb_enabled = orb_enabled,
                speed = speed,
                fps_mode = fps_mode,
            )
        };

        let mut engine = SwirlEngine::new_headless("").expect("default config should succeed");
        engine.resize(1080, 2400);

        let presets = ["knpimi", "webdev", "data_ai", "cybersec", "oled_dark", "custom"];
        let shapes = ["swirl", "spiral", "warped", "moire", "metaballs", "aurora"];
        let brands = ["auto", "knpimi", "webdev", "data_ai", "cybersec", "none"];
        let langs = ["pl", "en"];
        let layouts = ["auto", "horizontal", "sygnet"];
        let positions = ["center", "bottom_right", "bottom_left", "top_right", "top_left"];
        let fps_modes = ["auto", "15", "30", "60"];
        let bounds = [
            ("0.15", "0.1", false, 1, 160, false, "0.25"),
            ("0.75", "1.0", true, 12, 1080, true, "2.0"),
        ];

        let max_len = [
            presets.len(),
            shapes.len(),
            brands.len(),
            langs.len(),
            layouts.len(),
            positions.len(),
            fps_modes.len(),
        ]
        .into_iter()
        .max()
        .unwrap();

        for i in 0..max_len {
            let (scale, opacity, pixelated, pixel_size, max_dim, orb_enabled, speed) =
                bounds[i % bounds.len()];
            let toml = format_android_toml(
                presets[i % presets.len()],
                shapes[i % shapes.len()],
                brands[i % brands.len()],
                langs[i % langs.len()],
                layouts[i % layouts.len()],
                positions[i % positions.len()],
                scale,
                opacity,
                pixelated,
                pixel_size,
                max_dim,
                orb_enabled,
                speed,
                fps_modes[i % fps_modes.len()],
            );
            let (_cfg, warnings) = CoreConfig::from_toml_str(&toml)
                .unwrap_or_else(|e| panic!("CoreConfig failed to parse Android TOML:\n{toml}\n{e}"));
            assert!(
                warnings.is_empty(),
                "unexpected clamp warnings for Android TOML:\n{toml}\nwarnings={warnings:?}"
            );
            engine
                .update_config(&toml)
                .unwrap_or_else(|e| panic!("SwirlEngine::update_config failed:\n{toml}\n{e}"));
            let outcome = engine.step_logic(0.016, PowerSource::Ac);
            assert_eq!(outcome.params.shape, (i % shapes.len()) as i32);
        }
    }
}
