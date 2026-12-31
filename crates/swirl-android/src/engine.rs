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

/// Safely destroys a boxed `SwirlEngine` handle; `handle == 0` is a no-op.
///
/// # Safety
/// `handle` must be `0` or a live pointer previously returned by `Box::into_raw` for `SwirlEngine`
/// that has not yet been destroyed.
pub unsafe fn destroy_handle(handle: i64) {
    if handle == 0 {
        return;
    }
    let ptr = handle as usize as *mut SwirlEngine;
    drop(Box::from_raw(ptr));
}

/// Safely borrows a boxed `SwirlEngine` handle mutably; `handle == 0` returns `None`.
///
/// # Safety
/// `handle` must be `0` or a live, uniquely accessed pointer previously returned by
/// `Box::into_raw` for `SwirlEngine`.
pub unsafe fn with_engine_mut<R>(handle: i64, f: impl FnOnce(&mut SwirlEngine) -> R) -> Option<R> {
    if handle == 0 {
        return None;
    }
    let ptr = handle as usize as *mut SwirlEngine;
    Some(f(&mut *ptr))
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
    fn test_engine_zero_size_and_null_handle_safety() {
        let mut engine = SwirlEngine::new_headless("").expect("default config");
        engine.resize(0, 0);
        let zero = engine.step_logic(0.016, PowerSource::Ac);
        assert!(!zero.should_render);
        assert_eq!(zero.target_fps, 0);

        engine.resize(1080, 0);
        assert!(!engine.step_logic(0.016, PowerSource::Ac).should_render);

        engine.resize(0, 2400);
        assert!(!engine.step_logic(0.016, PowerSource::Ac).should_render);

        unsafe {
            destroy_handle(0);
            let res = with_engine_mut(0, |e| e.resize(100, 100));
            assert!(res.is_none());
        }
    }
}
