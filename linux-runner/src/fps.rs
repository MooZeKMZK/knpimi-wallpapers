use crate::config::FpsMode;
use crate::power::PowerSource;
use std::time::Duration;

pub const IDLE_FPS: u32 = 15;
pub const ACTIVE_BATTERY_FPS: u32 = 30;
pub const ACTIVE_AC_FPS: u32 = 60;
pub const ACTIVE_HOLD_SEC: f64 = 1.5;

pub const LOOP_PERIOD_SEC: f64 = 360.0;
pub const MAX_STEP_DT_SEC: f64 = 0.1;
pub const ORB_POS_RATE: f64 = 14.0;
pub const ORB_ALPHA_RATE: f64 = 10.0;

#[derive(Debug, Clone)]
pub struct FpsController {
    mode: FpsMode,
    occluded: bool,
    last_motion_sec: Option<f64>,
}

impl FpsController {
    pub fn new(mode: FpsMode) -> Self {
        Self {
            mode,
            occluded: false,
            last_motion_sec: None,
        }
    }

    pub fn mode(&self) -> FpsMode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: FpsMode) {
        self.mode = mode;
    }

    pub fn on_pointer_motion(&mut self, now_sec: f64) {
        if now_sec.is_finite() {
            self.last_motion_sec = Some(now_sec);
        }
    }

    /// Handles pointer leave notifications. Intentionally preserves the remaining
    /// `ACTIVE_HOLD_SEC` window from the last motion timestamp so the pointer orb fades out
    /// smoothly while still guaranteeing decay back to `IDLE_FPS` even when `pointer_leave`
    /// is never delivered or arrives spuriously.
    pub fn on_pointer_leave(&mut self) {}

    pub fn set_occluded(&mut self, occluded: bool) {
        self.occluded = occluded;
    }

    pub fn is_occluded(&self) -> bool {
        self.occluded
    }

    pub fn is_active(&self, now_sec: f64) -> bool {
        if !now_sec.is_finite() {
            return false;
        }
        match self.last_motion_sec {
            Some(last) => {
                let dt = now_sec - last;
                (0.0..ACTIVE_HOLD_SEC).contains(&dt)
            }
            None => false,
        }
    }

    pub fn target_fps(&self, now_sec: f64, power: PowerSource) -> u32 {
        if self.occluded {
            return 0;
        }
        match self.mode {
            FpsMode::Fps15 => 15,
            FpsMode::Fps30 => 30,
            FpsMode::Fps60 => 60,
            FpsMode::Auto => {
                if self.is_active(now_sec) {
                    match power {
                        PowerSource::Ac => ACTIVE_AC_FPS,
                        PowerSource::Battery => ACTIVE_BATTERY_FPS,
                    }
                } else {
                    IDLE_FPS
                }
            }
        }
    }

    pub fn frame_interval(&self, now_sec: f64, power: PowerSource) -> Option<Duration> {
        let fps = self.target_fps(now_sec, power);
        if fps == 0 {
            None
        } else {
            Some(Duration::from_nanos(1_000_000_000 / u64::from(fps)))
        }
    }

    /// Returns the remaining active hold duration when in `Auto` active state.
    pub fn time_until_idle(&self, now_sec: f64) -> Option<Duration> {
        if self.occluded || self.mode != FpsMode::Auto || !now_sec.is_finite() {
            return None;
        }
        let last = self.last_motion_sec?;
        let dt = now_sec - last;
        if (0.0..ACTIVE_HOLD_SEC).contains(&dt) {
            Some(Duration::from_secs_f64(ACTIVE_HOLD_SEC - dt))
        } else {
            None
        }
    }
}

#[derive(Debug, Clone)]
pub struct PointerState {
    elapsed: f64,
    has_pointer: bool,
    target_x: f64,
    target_y: f64,
    current_x: f64,
    current_y: f64,
    target_alpha: f64,
    current_alpha: f64,
    since_motion_sec: f64,
}

impl Default for PointerState {
    fn default() -> Self {
        Self::new()
    }
}

impl PointerState {
    pub fn new() -> Self {
        Self {
            elapsed: 0.0,
            has_pointer: false,
            target_x: 0.5,
            target_y: 0.5,
            current_x: 0.5,
            current_y: 0.5,
            target_alpha: 0.0,
            current_alpha: 0.0,
            since_motion_sec: 0.0,
        }
    }

    pub fn set_pointer(&mut self, nx: f64, ny: f64) {
        if !nx.is_finite() || !ny.is_finite() {
            return;
        }
        let nx = nx.clamp(0.0, 1.0);
        let ny = ny.clamp(0.0, 1.0);
        self.target_x = nx;
        self.target_y = ny;
        self.target_alpha = 1.0;
        self.since_motion_sec = 0.0;
        if !self.has_pointer {
            self.has_pointer = true;
            self.current_x = nx;
            self.current_y = ny;
        }
    }

    pub fn clear_pointer(&mut self) {
        self.target_alpha = 0.0;
    }

    pub fn reset_pointer(&mut self) {
        self.has_pointer = false;
        self.current_alpha = 0.0;
        self.target_alpha = 0.0;
        self.since_motion_sec = 0.0;
    }

    pub fn step(&mut self, dt_sec: f64) {
        self.step_with_speed(dt_sec, 1.0);
    }

    pub fn step_with_speed(&mut self, dt_sec: f64, speed: f64) {
        let clamped_dt = if dt_sec.is_finite() {
            dt_sec.clamp(0.0, MAX_STEP_DT_SEC)
        } else {
            0.0
        };
        let safe_speed = if speed.is_finite() {
            speed.max(0.0)
        } else {
            1.0
        };

        self.elapsed = (self.elapsed + clamped_dt * safe_speed).rem_euclid(LOOP_PERIOD_SEC);

        if self.target_alpha > 0.0 {
            self.since_motion_sec += clamped_dt;
            if self.since_motion_sec >= ACTIVE_HOLD_SEC {
                self.target_alpha = 0.0;
            }
        }

        let pos_factor = 1.0 - (-clamped_dt * ORB_POS_RATE).exp();
        let alpha_factor = 1.0 - (-clamped_dt * ORB_ALPHA_RATE).exp();
        self.current_x += (self.target_x - self.current_x) * pos_factor;
        self.current_y += (self.target_y - self.current_y) * pos_factor;
        self.current_alpha += (self.target_alpha - self.current_alpha) * alpha_factor;
    }

    pub fn elapsed(&self) -> f64 {
        self.elapsed
    }

    pub fn position(&self) -> (f32, f32) {
        (self.current_x as f32, self.current_y as f32)
    }

    pub fn orb_alpha(&self) -> f32 {
        self.current_alpha as f32
    }

    pub fn effective_orb_alpha(&self, orb_enabled: bool) -> f32 {
        if orb_enabled {
            self.current_alpha as f32
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fps_auto_transitions_and_static_modes() {
        let mut ctrl = FpsController::new(FpsMode::Auto);

        // Auto starts at 15 FPS idle
        assert_eq!(ctrl.target_fps(0.0, PowerSource::Ac), 15);
        assert_eq!(ctrl.target_fps(0.0, PowerSource::Battery), 15);
        assert_eq!(
            ctrl.frame_interval(0.0, PowerSource::Ac),
            Some(Duration::from_nanos(1_000_000_000 / 15))
        );

        // Spurious pointer_leave before any motion keeps 15 FPS
        ctrl.on_pointer_leave();
        assert_eq!(ctrl.target_fps(1.0, PowerSource::Ac), 15);

        // Pointer motion ramps immediately to 60 on AC / 30 on Battery
        ctrl.on_pointer_motion(10.0);
        assert_eq!(ctrl.target_fps(10.0, PowerSource::Ac), 60);
        assert_eq!(ctrl.target_fps(10.0, PowerSource::Battery), 30);
        assert_eq!(
            ctrl.frame_interval(10.0, PowerSource::Ac),
            Some(Duration::from_nanos(1_000_000_000 / 60))
        );
        assert_eq!(
            ctrl.frame_interval(10.0, PowerSource::Battery),
            Some(Duration::from_nanos(1_000_000_000 / 30))
        );

        // Stays active through 1.49s hold
        assert_eq!(ctrl.target_fps(11.49, PowerSource::Ac), 60);
        assert_eq!(ctrl.target_fps(11.49, PowerSource::Battery), 30);
        assert!(ctrl.time_until_idle(11.49).is_some());

        // Drops back to 15 FPS at 1.51s EVEN WITHOUT on_pointer_leave (Review Focus #4)
        assert_eq!(ctrl.target_fps(11.51, PowerSource::Ac), 15);
        assert_eq!(ctrl.target_fps(11.51, PowerSource::Battery), 15);
        assert!(ctrl.time_until_idle(11.51).is_none());

        // Large suspend/resume time jump never wedges in 60 FPS (Review Focus #3)
        ctrl.on_pointer_motion(20.0);
        assert_eq!(ctrl.target_fps(320.0, PowerSource::Ac), 15);

        // Occlusion drops Auto to 0 FPS (frame_interval == None)
        ctrl.on_pointer_motion(325.0);
        assert_eq!(ctrl.target_fps(325.1, PowerSource::Ac), 60);
        ctrl.set_occluded(true);
        assert_eq!(ctrl.target_fps(325.1, PowerSource::Ac), 0);
        assert_eq!(ctrl.frame_interval(325.1, PowerSource::Ac), None);
        ctrl.set_occluded(false);
        assert_eq!(ctrl.target_fps(325.1, PowerSource::Ac), 60);

        // Static 15 / 30 / 60 stay locked and still drop to 0 when occluded
        for (mode, expected) in [
            (FpsMode::Fps15, 15),
            (FpsMode::Fps30, 30),
            (FpsMode::Fps60, 60),
        ] {
            let mut static_ctrl = FpsController::new(mode);
            assert_eq!(static_ctrl.target_fps(0.0, PowerSource::Ac), expected);
            assert_eq!(static_ctrl.target_fps(0.0, PowerSource::Battery), expected);
            static_ctrl.on_pointer_motion(5.0);
            assert_eq!(static_ctrl.target_fps(5.1, PowerSource::Ac), expected);
            assert_eq!(static_ctrl.target_fps(5.1, PowerSource::Battery), expected);
            static_ctrl.set_occluded(true);
            assert_eq!(static_ctrl.target_fps(5.1, PowerSource::Ac), 0);
            assert_eq!(static_ctrl.frame_interval(5.1, PowerSource::Ac), None);
        }
    }

    #[test]
    fn test_pointer_step_clamps_suspend_dt_and_wraps_360s() {
        // Stepping with dt = 300.0 (suspend/resume spike) matches clamped 0.1s step exactly (Review Focus #3)
        let mut spike = PointerState::new();
        let mut clamped = PointerState::new();

        spike.set_pointer(0.2, 0.3);
        clamped.set_pointer(0.2, 0.3);
        // First set_pointer snaps immediately to pointer coords
        assert!((spike.position().0 - 0.2).abs() < 1e-6);
        assert!((spike.position().1 - 0.3).abs() < 1e-6);

        // Move target and step with 300.0 vs 0.1
        spike.set_pointer(0.8, 0.9);
        clamped.set_pointer(0.8, 0.9);
        spike.step(300.0);
        clamped.step(0.1);

        assert!(spike.elapsed().is_finite());
        assert!(spike.position().0.is_finite());
        assert!(spike.position().1.is_finite());
        assert!(spike.orb_alpha().is_finite());
        assert!((spike.elapsed() - clamped.elapsed()).abs() < 1e-12);
        assert!((spike.position().0 - clamped.position().0).abs() < 1e-6);
        assert!((spike.position().1 - clamped.position().1).abs() < 1e-6);
        assert!((spike.orb_alpha() - clamped.orb_alpha()).abs() < 1e-6);

        // Verify exact exponential smoothing factors for dt = 0.1
        let expected_pos_factor = 1.0 - (-0.1_f64 * 14.0).exp();
        let expected_alpha_factor = 1.0 - (-0.1_f64 * 10.0).exp();
        let expected_x = 0.2 + (0.8 - 0.2) * expected_pos_factor;
        assert!((spike.position().0 as f64 - expected_x).abs() < 1e-6);
        assert!((spike.orb_alpha() as f64 - expected_alpha_factor).abs() < 1e-6);

        // Negative / NaN / Inf dt never produces NaN or negative elapsed
        spike.step(-5.0);
        spike.step(f64::NAN);
        spike.step(f64::INFINITY);
        spike.step(f64::NEG_INFINITY);
        assert!(spike.elapsed().is_finite() && spike.elapsed() >= 0.0);
        assert!(spike.position().0.is_finite() && spike.position().1.is_finite());
        assert!(spike.orb_alpha().is_finite());

        // Elapsed wraps cleanly modulo 360.0 into [0.0, 360.0)
        let mut wrap = PointerState::new();
        for _ in 0..3605 {
            wrap.step(0.1);
            assert!(
                wrap.elapsed() >= 0.0 && wrap.elapsed() < LOOP_PERIOD_SEC,
                "elapsed out of [0, 360): {}",
                wrap.elapsed()
            );
        }
        assert!((wrap.elapsed() - 0.5).abs() < 1e-9);

        // Without clear_pointer (unbalanced Wayland events), orb auto-fades after 1.5s hold
        let mut idle_fade = PointerState::new();
        idle_fade.set_pointer(0.5, 0.5);
        for _ in 0..10 {
            idle_fade.step(0.05); // 0.5s active -> alpha climbs near 1.0
        }
        assert!(idle_fade.orb_alpha() > 0.9);
        assert_eq!(idle_fade.effective_orb_alpha(false), 0.0);
        assert!(idle_fade.effective_orb_alpha(true) > 0.9);
        for _ in 0..40 {
            idle_fade.step(0.1); // 4.0s with no motion -> crosses 1.5s hold and fades out
        }
        assert!(idle_fade.orb_alpha() < 0.002);
    }
}
