use crate::draft::{PlatformExtra, SettingsDraft, SLIDER_DEBOUNCE};
use eframe::egui::{self, CentralPanel, Color32, ComboBox, Grid, RichText, ScrollArea, Slider, TextEdit, ViewportBuilder};
use std::time::Instant;
use swirl_core::config::{
    BackgroundShape, CoreConfig, FpsMode, LogoBrandSetting, LogoLanguage, LogoLayout, LogoPosition,
    PalettePreset, MAX_LOGO_OPACITY, MAX_LOGO_SCALE, MAX_MAX_DIM, MAX_PIXEL_SIZE, MAX_SPEED,
    MIN_LOGO_OPACITY, MIN_LOGO_SCALE, MIN_MAX_DIM, MIN_PIXEL_SIZE, MIN_SPEED,
};
use swirl_core::icon::tray_icon_rgba32;

const DEFAULT_WIDTH: f32 = 460.0;
const DEFAULT_HEIGHT: f32 = 680.0;
const MIN_WIDTH: f32 = 380.0;
const MIN_HEIGHT: f32 = 480.0;
const ERROR_COLOR: Color32 = Color32::from_rgb(230, 85, 85);

const PALETTE_PRESETS: &[(PalettePreset, &str)] = &[
    (PalettePreset::Knpimi, "KNPiMI"),
    (PalettePreset::Webdev, "WebDev"),
    (PalettePreset::DataAi, "Data&AI"),
    (PalettePreset::Cybersec, "CyberSec"),
    (PalettePreset::OledDark, "OLED Dark"),
    (PalettePreset::Custom, "Custom"),
];

const BACKGROUND_SHAPES: &[(BackgroundShape, &str)] = &[
    (BackgroundShape::Swirl, "Swirl"),
    (BackgroundShape::Spiral, "Spiral"),
    (BackgroundShape::Warped, "Warped"),
    (BackgroundShape::Moire, "Moire"),
    (BackgroundShape::Metaballs, "Metaballs"),
    (BackgroundShape::Aurora, "Aurora"),
];

const LOGO_BRANDS: &[(LogoBrandSetting, &str)] = &[
    (LogoBrandSetting::Auto, "Auto"),
    (LogoBrandSetting::Knpimi, "KNPiMI"),
    (LogoBrandSetting::Webdev, "WebDev"),
    (LogoBrandSetting::DataAi, "Data&AI"),
    (LogoBrandSetting::Cybersec, "CyberSec"),
    (LogoBrandSetting::None, "None"),
];

const LOGO_LANGUAGES: &[(LogoLanguage, &str)] = &[
    (LogoLanguage::Pl, "PL"),
    (LogoLanguage::En, "EN"),
];

const LOGO_LAYOUTS: &[(LogoLayout, &str)] = &[
    (LogoLayout::Auto, "Auto"),
    (LogoLayout::Horizontal, "Horizontal"),
    (LogoLayout::Sygnet, "Sygnet"),
];

const LOGO_POSITIONS: &[(LogoPosition, &str)] = &[
    (LogoPosition::Center, "Center"),
    (LogoPosition::BottomRight, "Bottom-Right"),
    (LogoPosition::BottomLeft, "Bottom-Left"),
    (LogoPosition::TopRight, "Top-Right"),
    (LogoPosition::TopLeft, "Top-Left"),
];

const FPS_MODES: &[(FpsMode, &str)] = &[
    (FpsMode::Auto, "Auto"),
    (FpsMode::Fps15, "15 FPS"),
    (FpsMode::Fps30, "30 FPS"),
    (FpsMode::Fps60, "60 FPS"),
];

fn label_for<T: Copy + PartialEq>(items: &[(T, &'static str)], value: T) -> &'static str {
    items
        .iter()
        .find_map(|(item, label)| (*item == value).then_some(*label))
        .unwrap_or("")
}

fn enum_combo<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id_salt: &str,
    current: &mut T,
    items: &[(T, &'static str)],
) -> bool {
    let mut changed = false;
    ComboBox::from_id_salt(id_salt)
        .selected_text(label_for(items, *current))
        .width(180.0)
        .show_ui(ui, |ui| {
            for &(value, label) in items {
                if ui.selectable_value(current, value, label).changed() {
                    changed = true;
                }
            }
        });
    changed
}

struct SettingsApp<F> {
    draft: SettingsDraft,
    on_apply: F,
    status_message: Option<String>,
    apply_error: Option<String>,
    pending_status: &'static str,
}

impl<F> SettingsApp<F>
where
    F: FnMut(&CoreConfig, &PlatformExtra) -> Result<(), String> + 'static,
{
    fn new(initial: CoreConfig, extra: PlatformExtra, on_apply: F) -> Self {
        Self {
            draft: SettingsDraft::new(initial, extra),
            on_apply,
            status_message: None,
            apply_error: None,
            pending_status: "Saved",
        }
    }

    fn apply_commit(&mut self, cfg: &CoreConfig) {
        let status_label = self.pending_status;
        self.pending_status = "Saved";
        match (self.on_apply)(cfg, self.draft.extra()) {
            Ok(()) => {
                self.apply_error = None;
                self.status_message = Some(status_label.to_string());
            }
            Err(err) => {
                self.apply_error = Some(err);
                self.status_message = None;
            }
        }
    }

    fn flush_commit(&mut self, ctx: &egui::Context, now: Instant) {
        if let Some(cfg) = self.draft.take_ready_commit(now) {
            self.apply_commit(&cfg);
        } else if let Some(delay) = self.draft.next_commit_delay(now) {
            ctx.request_repaint_after(delay);
        }
    }

    fn render_palette_section(&mut self, ui: &mut egui::Ui, now: Instant) {
        ui.heading("Palette & Shape");
        ui.add_space(4.0);
        Grid::new("palette_grid")
            .num_columns(2)
            .spacing([16.0, 8.0])
            .show(ui, |ui| {
                ui.label("Preset");
                let mut preset = self.draft.config().palette_preset;
                if enum_combo(ui, "palette_preset", &mut preset, PALETTE_PRESETS) {
                    self.draft.set_palette_preset(preset);
                }
                ui.end_row();

                ui.label("Shape");
                if enum_combo(
                    ui,
                    "background_shape",
                    &mut self.draft.config_mut().shape,
                    BACKGROUND_SHAPES,
                ) {
                    self.draft.mark_immediate_change();
                }
                ui.end_row();

                if self.draft.config().palette_preset == PalettePreset::Custom {
                    ui.label("Color From");
                    ui.horizontal(|ui| {
                        let mut rgb = self.draft.color_from_rgb();
                        if egui::color_picker::color_edit_button_srgb(ui, &mut rgb).changed() {
                            self.draft.set_color_from_rgb(rgb, now);
                        }
                        let mut text = self.draft.color_from_text().to_owned();
                        if ui
                            .add(TextEdit::singleline(&mut text).desired_width(96.0))
                            .changed()
                        {
                            self.draft.set_color_from_text(text);
                        }
                    });
                    ui.end_row();

                    ui.label("Color To");
                    ui.horizontal(|ui| {
                        let mut rgb = self.draft.color_to_rgb();
                        if egui::color_picker::color_edit_button_srgb(ui, &mut rgb).changed() {
                            self.draft.set_color_to_rgb(rgb, now);
                        }
                        let mut text = self.draft.color_to_text().to_owned();
                        if ui
                            .add(TextEdit::singleline(&mut text).desired_width(96.0))
                            .changed()
                        {
                            self.draft.set_color_to_text(text);
                        }
                    });
                    ui.end_row();
                }
            });
    }

    fn render_logo_section(&mut self, ui: &mut egui::Ui, now: Instant) {
        ui.heading("Logo");
        ui.add_space(4.0);
        Grid::new("logo_grid")
            .num_columns(2)
            .spacing([16.0, 8.0])
            .show(ui, |ui| {
                ui.label("Brand");
                if enum_combo(
                    ui,
                    "logo_brand",
                    &mut self.draft.config_mut().logo_brand,
                    LOGO_BRANDS,
                ) {
                    self.draft.mark_immediate_change();
                }
                ui.end_row();

                if self.draft.config().logo_brand != LogoBrandSetting::None {
                    ui.label("Language");
                    if enum_combo(
                        ui,
                        "logo_language",
                        &mut self.draft.config_mut().logo_language,
                        LOGO_LANGUAGES,
                    ) {
                        self.draft.mark_immediate_change();
                    }
                    ui.end_row();

                    ui.label("Layout");
                    if enum_combo(
                        ui,
                        "logo_layout",
                        &mut self.draft.config_mut().logo_layout,
                        LOGO_LAYOUTS,
                    ) {
                        self.draft.mark_immediate_change();
                    }
                    ui.end_row();

                    ui.label("Position");
                    if enum_combo(
                        ui,
                        "logo_position",
                        &mut self.draft.config_mut().logo_position,
                        LOGO_POSITIONS,
                    ) {
                        self.draft.mark_immediate_change();
                    }
                    ui.end_row();

                    ui.label("Scale");
                    if ui
                        .add(
                            Slider::new(
                                &mut self.draft.config_mut().logo_scale,
                                MIN_LOGO_SCALE..=MAX_LOGO_SCALE,
                            )
                            .fixed_decimals(2),
                        )
                        .changed()
                    {
                        self.draft.mark_slider_changed(now);
                    }
                    ui.end_row();

                    ui.label("Opacity");
                    if ui
                        .add(
                            Slider::new(
                                &mut self.draft.config_mut().logo_opacity,
                                MIN_LOGO_OPACITY..=MAX_LOGO_OPACITY,
                            )
                            .fixed_decimals(2),
                        )
                        .changed()
                    {
                        self.draft.mark_slider_changed(now);
                    }
                    ui.end_row();

                    ui.label("Pixelated");
                    if ui
                        .checkbox(&mut self.draft.config_mut().logo_pixelated, "Match pixel grid")
                        .changed()
                    {
                        self.draft.mark_immediate_change();
                    }
                    ui.end_row();
                }
            });
    }

    fn render_effect_section(&mut self, ui: &mut egui::Ui, now: Instant) {
        ui.heading("Effect");
        ui.add_space(4.0);
        Grid::new("effect_grid")
            .num_columns(2)
            .spacing([16.0, 8.0])
            .show(ui, |ui| {
                ui.label("Pixel Size");
                if ui
                    .add(Slider::new(
                        &mut self.draft.config_mut().pixel_size,
                        MIN_PIXEL_SIZE..=MAX_PIXEL_SIZE,
                    ))
                    .changed()
                {
                    self.draft.mark_slider_changed(now);
                }
                ui.end_row();

                ui.label("Max Dimension");
                if ui
                    .add(Slider::new(
                        &mut self.draft.config_mut().max_dim,
                        MIN_MAX_DIM..=MAX_MAX_DIM,
                    ))
                    .changed()
                {
                    self.draft.mark_slider_changed(now);
                }
                ui.end_row();

                ui.label("Orb");
                if ui
                    .checkbox(&mut self.draft.config_mut().orb_enabled, "Enabled")
                    .changed()
                {
                    self.draft.mark_immediate_change();
                }
                ui.end_row();

                ui.label("Speed");
                if ui
                    .add(
                        Slider::new(&mut self.draft.config_mut().speed, MIN_SPEED..=MAX_SPEED)
                            .fixed_decimals(2),
                    )
                    .changed()
                {
                    self.draft.mark_slider_changed(now);
                }
                ui.end_row();
            });
    }

    fn render_performance_and_system_section(&mut self, ui: &mut egui::Ui) {
        ui.heading("Performance");
        ui.add_space(4.0);
        Grid::new("perf_grid")
            .num_columns(2)
            .spacing([16.0, 8.0])
            .show(ui, |ui| {
                ui.label("FPS Mode");
                if enum_combo(
                    ui,
                    "fps_mode",
                    &mut self.draft.config_mut().fps_mode,
                    FPS_MODES,
                ) {
                    self.draft.mark_immediate_change();
                }
                ui.end_row();
            });

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);
        ui.heading("System");
        ui.add_space(4.0);
        let mut extra_changed = false;
        Grid::new("system_grid")
            .num_columns(2)
            .spacing([16.0, 8.0])
            .show(ui, |ui| match self.draft.extra_mut() {
                PlatformExtra::Linux {
                    backend_label,
                    backend_idx,
                    backends,
                } => {
                    ui.label(*backend_label);
                    let selected = backends.get(*backend_idx).copied().unwrap_or("");
                    ComboBox::from_id_salt("linux_backend")
                        .selected_text(selected)
                        .width(180.0)
                        .show_ui(ui, |ui| {
                            for (idx, &name) in backends.iter().enumerate() {
                                if ui.selectable_value(backend_idx, idx, name).changed() {
                                    extra_changed = true;
                                }
                            }
                        });
                    ui.end_row();
                }
                PlatformExtra::Windows { start_with_windows } => {
                    ui.label("Startup");
                    if ui
                        .checkbox(start_with_windows, "Start with Windows")
                        .changed()
                    {
                        extra_changed = true;
                    }
                    ui.end_row();
                }
            });
        if extra_changed {
            self.draft.mark_immediate_change();
        }
    }

    fn render_footer(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Reset to Defaults").clicked() {
                self.draft.reset_defaults();
                self.pending_status = "Defaults restored";
            }
            ui.add_space(12.0);
            if let Some(err) = self.draft.color_error() {
                ui.label(RichText::new(err).color(ERROR_COLOR));
            } else if let Some(err) = self.apply_error.as_deref() {
                ui.label(RichText::new(err).color(ERROR_COLOR));
            } else if let Some(status) = self.status_message.as_deref() {
                ui.label(RichText::new(status).weak());
            }
        });
    }
}

impl<F> eframe::App for SettingsApp<F>
where
    F: FnMut(&CoreConfig, &PlatformExtra) -> Result<(), String> + 'static,
{
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        CentralPanel::default_margins().show(ui, |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                self.render_palette_section(ui, now);
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);

                self.render_logo_section(ui, now);
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);

                self.render_effect_section(ui, now);
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);

                self.render_performance_and_system_section(ui);
                ui.add_space(16.0);
                ui.separator();
                ui.add_space(10.0);

                self.render_footer(ui);
            });
        });

        self.flush_commit(ui.ctx(), now);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(cfg) = self.draft.take_ready_commit(Instant::now() + SLIDER_DEBOUNCE) {
            self.apply_commit(&cfg);
        }
    }
}

pub fn run_settings_window<F>(
    title: &str,
    initial: CoreConfig,
    extra: PlatformExtra,
    on_apply: F,
) -> Result<(), String>
where
    F: FnMut(&CoreConfig, &PlatformExtra) -> Result<(), String> + 'static,
{
    let mut viewport = ViewportBuilder::default()
        .with_title(title)
        .with_app_id("swirl-wallpaper-settings")
        .with_inner_size([DEFAULT_WIDTH, DEFAULT_HEIGHT])
        .with_min_inner_size([MIN_WIDTH, MIN_HEIGHT]);

    match tray_icon_rgba32() {
        Ok((width, height, rgba)) => {
            viewport = viewport.with_icon(egui::IconData {
                rgba,
                width,
                height,
            });
        }
        Err(err) => {
            eprintln!("swirl-desktop-ui: failed to load window icon: {err}");
        }
    }

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        title,
        options,
        Box::new(move |_cc| Ok(Box::new(SettingsApp::new(initial, extra, on_apply)))),
    )
    .map_err(|e| format!("failed to run settings window: {e}"))
}
