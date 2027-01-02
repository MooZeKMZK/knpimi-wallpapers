use std::time::{Duration, Instant};
use swirl_core::config::{parse_hex_color, CoreConfig, PalettePreset};

pub const SLIDER_DEBOUNCE: Duration = Duration::from_millis(150);

const FALLBACK_FROM_RGB: [u8; 3] = [0x9f, 0x64, 0xa6];
const FALLBACK_TO_RGB: [u8; 3] = [0x2e, 0x64, 0xae];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlatformExtra {
    Linux {
        backend_label: &'static str,
        backend_idx: usize,
        backends: &'static [&'static str],
    },
    Windows {
        start_with_windows: bool,
    },
}

pub struct SettingsDraft {
    config: CoreConfig,
    last_valid: CoreConfig,
    extra: PlatformExtra,
    color_from_text: String,
    color_to_text: String,
    color_from_error: Option<String>,
    color_to_error: Option<String>,
    pending_since: Option<Instant>,
    immediate_dirty: bool,
}

impl SettingsDraft {
    pub fn new(mut initial: CoreConfig, extra: PlatformExtra) -> Self {
        let _ = initial.clamp_and_warn();
        let color_from_text = initial.color_from.clone();
        let color_to_text = initial.color_to.clone();
        let color_from_error = parse_hex_color(&color_from_text, "color_from")
            .err()
            .map(|e| e.to_string());
        let color_to_error = parse_hex_color(&color_to_text, "color_to")
            .err()
            .map(|e| e.to_string());
        let last_valid = initial.clone();

        Self {
            config: initial,
            last_valid,
            extra,
            color_from_text,
            color_to_text,
            color_from_error,
            color_to_error,
            pending_since: None,
            immediate_dirty: false,
        }
    }

    pub fn config(&self) -> &CoreConfig {
        &self.config
    }

    pub fn config_mut(&mut self) -> &mut CoreConfig {
        &mut self.config
    }

    pub fn extra(&self) -> &PlatformExtra {
        &self.extra
    }

    pub fn extra_mut(&mut self) -> &mut PlatformExtra {
        &mut self.extra
    }

    pub fn last_valid(&self) -> &CoreConfig {
        &self.last_valid
    }

    pub fn color_from_text(&self) -> &str {
        &self.color_from_text
    }

    pub fn color_to_text(&self) -> &str {
        &self.color_to_text
    }

    pub fn color_from_rgb(&self) -> [u8; 3] {
        hex_to_rgb(&self.config.color_from, "color_from", FALLBACK_FROM_RGB)
    }

    pub fn color_to_rgb(&self) -> [u8; 3] {
        hex_to_rgb(&self.config.color_to, "color_to", FALLBACK_TO_RGB)
    }

    pub fn set_palette_preset(&mut self, preset: PalettePreset) {
        if self.config.palette_preset == preset {
            return;
        }
        self.config.palette_preset = preset;
        if preset != PalettePreset::Custom {
            if self.color_from_error.take().is_some() {
                self.color_from_text = self.config.color_from.clone();
            }
            if self.color_to_error.take().is_some() {
                self.color_to_text = self.config.color_to.clone();
            }
        }
        self.mark_immediate_change();
    }

    pub fn set_color_from_text(&mut self, text: String) {
        if text == self.color_from_text {
            return;
        }
        self.color_from_text = text;
        match parse_hex_color(&self.color_from_text, "color_from") {
            Ok(_) => {
                self.config.color_from = self.color_from_text.clone();
                self.color_from_error = None;
                self.immediate_dirty = true;
            }
            Err(err) => {
                self.color_from_error = Some(err.to_string());
            }
        }
    }

    pub fn set_color_to_text(&mut self, text: String) {
        if text == self.color_to_text {
            return;
        }
        self.color_to_text = text;
        match parse_hex_color(&self.color_to_text, "color_to") {
            Ok(_) => {
                self.config.color_to = self.color_to_text.clone();
                self.color_to_error = None;
                self.immediate_dirty = true;
            }
            Err(err) => {
                self.color_to_error = Some(err.to_string());
            }
        }
    }

    pub fn set_color_from_rgb(&mut self, rgb: [u8; 3], now: Instant) {
        let hex = rgb_to_hex(rgb);
        self.color_from_text = hex.clone();
        self.config.color_from = hex;
        self.color_from_error = None;
        self.mark_slider_changed(now);
    }

    pub fn set_color_to_rgb(&mut self, rgb: [u8; 3], now: Instant) {
        let hex = rgb_to_hex(rgb);
        self.color_to_text = hex.clone();
        self.config.color_to = hex;
        self.color_to_error = None;
        self.mark_slider_changed(now);
    }

    pub fn mark_slider_changed(&mut self, now: Instant) {
        self.pending_since = Some(now);
    }

    pub fn mark_immediate_change(&mut self) {
        self.immediate_dirty = true;
    }

    pub fn next_commit_delay(&self, now: Instant) -> Option<Duration> {
        if self.color_error().is_some() {
            return None;
        }
        if self.immediate_dirty {
            return Some(Duration::ZERO);
        }
        self.pending_since.map(|since| {
            let elapsed = now.saturating_duration_since(since);
            SLIDER_DEBOUNCE.saturating_sub(elapsed)
        })
    }

    pub fn take_ready_commit(&mut self, now: Instant) -> Option<CoreConfig> {
        if self.color_error().is_some() {
            return None;
        }
        let debounce_ready = self
            .pending_since
            .is_some_and(|since| now.saturating_duration_since(since) >= SLIDER_DEBOUNCE);
        if !self.immediate_dirty && !debounce_ready {
            return None;
        }

        self.immediate_dirty = false;
        self.pending_since = None;
        let _ = self.config.clamp_and_warn();
        self.last_valid = self.config.clone();
        Some(self.last_valid.clone())
    }

    pub fn reset_defaults(&mut self) {
        let defaults = CoreConfig::default();
        self.color_from_text = defaults.color_from.clone();
        self.color_to_text = defaults.color_to.clone();
        self.color_from_error = None;
        self.color_to_error = None;
        self.config = defaults;
        self.pending_since = None;
        self.immediate_dirty = true;
    }

    pub fn color_error(&self) -> Option<&str> {
        self.color_from_error
            .as_deref()
            .or(self.color_to_error.as_deref())
    }
}

fn hex_to_rgb(hex: &str, field: &'static str, fallback: [u8; 3]) -> [u8; 3] {
    match parse_hex_color(hex, field) {
        Ok([r, g, b]) => [
            (r * 255.0).round() as u8,
            (g * 255.0).round() as u8,
            (b * 255.0).round() as u8,
        ],
        Err(_) => fallback,
    }
}

fn rgb_to_hex(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use swirl_core::config::MAX_PIXEL_SIZE;

    fn sample_extra() -> PlatformExtra {
        PlatformExtra::Linux {
            backend_label: "Backend",
            backend_idx: 0,
            backends: &["auto", "wayland", "x11"],
        }
    }

    #[test]
    fn test_invalid_hex_blocks_commit_and_preserves_valid_config() {
        let mut draft = SettingsDraft::new(CoreConfig::default(), sample_extra());
        let t0 = Instant::now();

        draft.set_color_from_text("#12".to_string());
        assert!(
            draft.color_error().is_some_and(|e| !e.is_empty()),
            "expected non-empty color error for invalid hex"
        );
        assert_eq!(draft.take_ready_commit(t0), None);
        assert_eq!(draft.last_valid().color_from, "#9f64a6");

        draft.set_color_from_text("#112233".to_string());
        assert_eq!(draft.color_error(), None);
        let committed = draft
            .take_ready_commit(t0)
            .expect("fixing hex should produce a ready commit");
        assert_eq!(committed.color_from, "#112233");
        assert_eq!(draft.last_valid().color_from, "#112233");
    }

    #[test]
    fn test_slider_debounce_150ms_and_immediate_toggle() {
        let mut draft = SettingsDraft::new(CoreConfig::default(), sample_extra());
        let t0 = Instant::now();

        draft.config_mut().pixel_size = 8;
        draft.mark_slider_changed(t0);
        assert_eq!(draft.take_ready_commit(t0 + Duration::from_millis(100)), None);
        let debounced = draft
            .take_ready_commit(t0 + Duration::from_millis(160))
            .expect("slider change should commit after 150ms debounce");
        assert_eq!(debounced.pixel_size, 8);

        draft.config_mut().orb_enabled = false;
        draft.mark_immediate_change();
        let immediate = draft
            .take_ready_commit(t0)
            .expect("immediate change should commit without waiting");
        assert!(!immediate.orb_enabled);
    }

    #[test]
    fn test_reset_defaults_restores_all_fields_and_triggers_commit() {
        let mut draft = SettingsDraft::new(CoreConfig::default(), sample_extra());
        let t0 = Instant::now();

        draft.config_mut().palette_preset = PalettePreset::Cybersec;
        draft.config_mut().pixel_size = 10;
        draft.config_mut().orb_enabled = false;
        draft.set_color_from_text("#12".to_string());
        draft.reset_defaults();

        assert_eq!(draft.color_error(), None);
        assert_eq!(draft.config(), &CoreConfig::default());
        assert_eq!(draft.color_from_text(), CoreConfig::default().color_from);
        assert_eq!(draft.color_to_text(), CoreConfig::default().color_to);
        let committed = draft
            .take_ready_commit(t0)
            .expect("reset_defaults should trigger an immediate commit");
        assert_eq!(committed, CoreConfig::default());
    }

    #[test]
    fn test_clamp_on_commit_and_color_picker_sync() {
        let mut draft = SettingsDraft::new(CoreConfig::default(), sample_extra());
        let t0 = Instant::now();

        draft.set_color_to_rgb([0x12, 0xab, 0xef], t0);
        assert_eq!(draft.color_to_text(), "#12abef");
        assert_eq!(draft.color_to_rgb(), [0x12, 0xab, 0xef]);

        draft.config_mut().pixel_size = MAX_PIXEL_SIZE + 10;
        draft.mark_immediate_change();
        let committed = draft
            .take_ready_commit(t0)
            .expect("commit should succeed");
        assert_eq!(committed.pixel_size, MAX_PIXEL_SIZE);
        assert_eq!(committed.color_to, "#12abef");
    }

    #[test]
    fn test_leaving_custom_preset_clears_invalid_hex_and_unblocks_commit() {
        let mut draft = SettingsDraft::new(CoreConfig::default(), sample_extra());
        let t0 = Instant::now();

        draft.set_palette_preset(PalettePreset::Custom);
        assert_eq!(draft.take_ready_commit(t0).unwrap().palette_preset, PalettePreset::Custom);

        draft.set_color_from_text("#12".to_string());
        draft.set_color_to_text("#zz".to_string());
        assert!(draft.color_error().is_some());
        assert_eq!(draft.take_ready_commit(t0), None);

        draft.set_palette_preset(PalettePreset::Cybersec);
        assert_eq!(draft.color_error(), None);
        assert_eq!(draft.color_from_text(), "#9f64a6");
        assert_eq!(draft.color_to_text(), "#2e64ae");

        let committed = draft
            .take_ready_commit(t0)
            .expect("switching away from Custom must unblock and commit");
        assert_eq!(committed.palette_preset, PalettePreset::Cybersec);
        assert_eq!(committed.color_from, "#9f64a6");
        assert_eq!(committed.color_to, "#2e64ae");

        // Subsequent edits commit normally.
        draft.config_mut().orb_enabled = false;
        draft.mark_immediate_change();
        let next = draft
            .take_ready_commit(t0)
            .expect("subsequent edits should commit normally");
        assert!(!next.orb_enabled);

        // Re-entering Custom displays the last valid saved hex strings with no error.
        draft.set_palette_preset(PalettePreset::Custom);
        assert_eq!(draft.color_error(), None);
        assert_eq!(draft.color_from_text(), "#9f64a6");
        assert_eq!(draft.color_to_text(), "#2e64ae");
        assert_eq!(
            draft.take_ready_commit(t0).unwrap().palette_preset,
            PalettePreset::Custom
        );
    }
}
