use crate::config::LinuxConfig;
use ksni::blocking::{Handle as KsniHandle, TrayMethods};
use ksni::menu::{MenuItem, RadioGroup, RadioItem, StandardItem, SubMenu};
use ksni::{Icon, ToolTip, Tray};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use swirl_core::config::{BackgroundShape, FpsMode, LogoBrandSetting, LogoLanguage, PalettePreset};
use swirl_core::icon::tray_icon_argb32;

const PRESET_OPTIONS: &[(PalettePreset, &str)] = &[
    (PalettePreset::Knpimi, "KNPiMI"),
    (PalettePreset::Webdev, "WebDev"),
    (PalettePreset::DataAi, "Data&AI"),
    (PalettePreset::Cybersec, "CyberSec"),
    (PalettePreset::OledDark, "OLED Dark"),
    (PalettePreset::Custom, "Custom"),
];

const SHAPE_OPTIONS: &[(BackgroundShape, &str)] = &[
    (BackgroundShape::Swirl, "Swirl"),
    (BackgroundShape::Spiral, "Spiral"),
    (BackgroundShape::Warped, "Warped"),
    (BackgroundShape::Moire, "Moire"),
    (BackgroundShape::Metaballs, "Metaballs"),
    (BackgroundShape::Aurora, "Aurora"),
];

const BRAND_OPTIONS: &[(LogoBrandSetting, &str)] = &[
    (LogoBrandSetting::Auto, "Auto"),
    (LogoBrandSetting::Knpimi, "KNPiMI"),
    (LogoBrandSetting::Webdev, "WebDev"),
    (LogoBrandSetting::DataAi, "Data&AI"),
    (LogoBrandSetting::Cybersec, "CyberSec"),
    (LogoBrandSetting::None, "None"),
];

const LANGUAGE_OPTIONS: &[(LogoLanguage, &str)] = &[
    (LogoLanguage::Pl, "PL"),
    (LogoLanguage::En, "EN"),
];

const FPS_OPTIONS: &[(FpsMode, &str)] = &[
    (FpsMode::Auto, "Auto"),
    (FpsMode::Fps15, "15 FPS"),
    (FpsMode::Fps30, "30 FPS"),
    (FpsMode::Fps60, "60 FPS"),
];

/// Action triggered by selecting an item in the Linux StatusNotifierItem tray menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    SetPreset(PalettePreset),
    SetShape(BackgroundShape),
    SetBrand(LogoBrandSetting),
    SetLanguage(LogoLanguage),
    SetFps(FpsMode),
    OpenSettings,
    Quit,
}

/// Coalesced events drained from the tray self-pipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TrayEvents {
    pub reload: bool,
    pub quit: bool,
}

/// Applies a config-mutating [`TrayAction`] atomically to `config_path`, preserving `backend`
/// and all untouched fields of `current`. Returns `Ok(None)` for non-config actions.
pub fn apply_tray_action(
    action: TrayAction,
    config_path: &Path,
    current: &LinuxConfig,
) -> Result<Option<LinuxConfig>, String> {
    let mut next = current.clone();
    match action {
        TrayAction::SetPreset(preset) => next.core.palette_preset = preset,
        TrayAction::SetShape(shape) => next.core.shape = shape,
        TrayAction::SetBrand(brand) => next.core.logo_brand = brand,
        TrayAction::SetLanguage(lang) => next.core.logo_language = lang,
        TrayAction::SetFps(fps) => next.core.fps_mode = fps,
        TrayAction::OpenSettings | TrayAction::Quit => return Ok(None),
    }

    next.save_atomic(config_path).map_err(|err| {
        format!(
            "failed to save config `{}`: {err}",
            config_path.display()
        )
    })?;
    Ok(Some(next))
}

struct EventPipe {
    read_fd: i32,
    write_fd: i32,
    reload: AtomicBool,
    quit: AtomicBool,
}

impl EventPipe {
    fn new() -> Result<Self, String> {
        let mut fds = [0i32; 2];
        let rc = unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_NONBLOCK | libc::O_CLOEXEC) };
        if rc != 0 {
            return Err(format!(
                "pipe2 failed for tray event pipe: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(Self {
            read_fd: fds[0],
            write_fd: fds[1],
            reload: AtomicBool::new(false),
            quit: AtomicBool::new(false),
        })
    }

    fn write_wake_byte(&self, byte: u8) {
        let buf = [byte];
        let _ = unsafe { libc::write(self.write_fd, buf.as_ptr().cast(), 1) };
    }

    fn notify_reload(&self) {
        self.reload.store(true, Ordering::Release);
        self.write_wake_byte(b'R');
    }

    fn notify_quit(&self) {
        self.quit.store(true, Ordering::Release);
        self.write_wake_byte(b'Q');
    }

    fn drain(&self) -> TrayEvents {
        let mut buf = [0u8; 64];
        loop {
            let n = unsafe { libc::read(self.read_fd, buf.as_mut_ptr().cast(), buf.len()) };
            if n <= 0 {
                break;
            }
        }
        TrayEvents {
            reload: self.reload.swap(false, Ordering::AcqRel),
            quit: self.quit.swap(false, Ordering::AcqRel),
        }
    }
}

impl Drop for EventPipe {
    fn drop(&mut self) {
        unsafe {
            libc::close(self.read_fd);
            libc::close(self.write_fd);
        }
    }
}

fn index_of<T: Copy + PartialEq>(items: &[(T, &str)], target: T) -> usize {
    items
        .iter()
        .position(|(item, _)| *item == target)
        .unwrap_or(0)
}

fn radio_options<T>(items: &[(T, &str)]) -> Vec<RadioItem> {
    items
        .iter()
        .map(|(_, label)| RadioItem {
            label: (*label).to_string(),
            ..Default::default()
        })
        .collect()
}

struct TrayService {
    config_path: Option<PathBuf>,
    config: LinuxConfig,
    icon: Vec<Icon>,
    pipe: Arc<EventPipe>,
}

impl TrayService {
    fn spawn_settings(&self) {
        let exe = match std::env::current_exe() {
            Ok(path) => path,
            Err(err) => {
                eprintln!("swirl-wallpaper: warning: failed to resolve current executable: {err}");
                return;
            }
        };
        let mut cmd = Command::new(exe);
        cmd.arg("settings");
        if let Some(ref path) = self.config_path {
            cmd.arg("--config").arg(path);
        }
        match cmd.spawn() {
            Ok(mut child) => {
                // Reap the settings child so it never lingers as a zombie while the daemon runs.
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
            Err(err) => {
                eprintln!("swirl-wallpaper: warning: failed to launch settings window: {err}");
            }
        }
    }

    fn handle_action(&mut self, action: TrayAction) {
        match action {
            TrayAction::OpenSettings => {
                self.spawn_settings();
            }
            TrayAction::Quit => {
                self.pipe.notify_quit();
            }
            config_action => {
                let Some(path) = self
                    .config_path
                    .clone()
                    .or_else(LinuxConfig::default_config_path)
                else {
                    eprintln!(
                        "swirl-wallpaper: warning: could not determine config path for tray update"
                    );
                    return;
                };
                let base = if let Some(ref cfg_path) = self.config_path {
                    let (loaded, _warnings) = LinuxConfig::load_or_default(cfg_path);
                    loaded
                } else {
                    self.config.clone()
                };
                match apply_tray_action(config_action, &path, &base) {
                    Ok(Some(updated)) => {
                        self.config = updated;
                        self.pipe.notify_reload();
                    }
                    Ok(None) => {}
                    Err(err) => {
                        eprintln!("swirl-wallpaper: warning: {err}");
                    }
                }
            }
        }
    }
}

impl Tray for TrayService {
    const MENU_ON_ACTIVATE: bool = true;

    fn id(&self) -> String {
        "swirl-wallpaper".to_string()
    }

    fn title(&self) -> String {
        "Swirl Wallpaper".to_string()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        self.icon.clone()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: "Swirl Wallpaper".to_string(),
            description: format!("Preset: {}", self.config.core.palette_preset.as_str()),
            ..Default::default()
        }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let preset_selected = index_of(PRESET_OPTIONS, self.config.core.palette_preset);
        let shape_selected = index_of(SHAPE_OPTIONS, self.config.core.shape);
        let brand_selected = index_of(BRAND_OPTIONS, self.config.core.logo_brand);
        let lang_selected = index_of(LANGUAGE_OPTIONS, self.config.core.logo_language);
        let fps_selected = index_of(FPS_OPTIONS, self.config.core.fps_mode);

        vec![
            StandardItem {
                label: "Settings…".to_string(),
                activate: Box::new(|tray: &mut Self| {
                    tray.handle_action(TrayAction::OpenSettings);
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            SubMenu {
                label: "Preset".to_string(),
                submenu: vec![RadioGroup {
                    selected: preset_selected,
                    select: Box::new(|tray: &mut Self, idx: usize| {
                        if let Some(&(preset, _)) = PRESET_OPTIONS.get(idx) {
                            tray.handle_action(TrayAction::SetPreset(preset));
                        }
                    }),
                    options: radio_options(PRESET_OPTIONS),
                }
                .into()],
                ..Default::default()
            }
            .into(),
            SubMenu {
                label: "Shape".to_string(),
                submenu: vec![RadioGroup {
                    selected: shape_selected,
                    select: Box::new(|tray: &mut Self, idx: usize| {
                        if let Some(&(shape, _)) = SHAPE_OPTIONS.get(idx) {
                            tray.handle_action(TrayAction::SetShape(shape));
                        }
                    }),
                    options: radio_options(SHAPE_OPTIONS),
                }
                .into()],
                ..Default::default()
            }
            .into(),
            SubMenu {
                label: "Club Logo".to_string(),
                submenu: vec![RadioGroup {
                    selected: brand_selected,
                    select: Box::new(|tray: &mut Self, idx: usize| {
                        if let Some(&(brand, _)) = BRAND_OPTIONS.get(idx) {
                            tray.handle_action(TrayAction::SetBrand(brand));
                        }
                    }),
                    options: radio_options(BRAND_OPTIONS),
                }
                .into()],
                ..Default::default()
            }
            .into(),
            SubMenu {
                label: "Language".to_string(),
                submenu: vec![RadioGroup {
                    selected: lang_selected,
                    select: Box::new(|tray: &mut Self, idx: usize| {
                        if let Some(&(lang, _)) = LANGUAGE_OPTIONS.get(idx) {
                            tray.handle_action(TrayAction::SetLanguage(lang));
                        }
                    }),
                    options: radio_options(LANGUAGE_OPTIONS),
                }
                .into()],
                ..Default::default()
            }
            .into(),
            SubMenu {
                label: "FPS Mode".to_string(),
                submenu: vec![RadioGroup {
                    selected: fps_selected,
                    select: Box::new(|tray: &mut Self, idx: usize| {
                        if let Some(&(fps, _)) = FPS_OPTIONS.get(idx) {
                            tray.handle_action(TrayAction::SetFps(fps));
                        }
                    }),
                    options: radio_options(FPS_OPTIONS),
                }
                .into()],
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quit".to_string(),
                activate: Box::new(|tray: &mut Self| {
                    tray.handle_action(TrayAction::Quit);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

/// Handle to the optional StatusNotifierItem (`ksni`) system tray icon backed by a non-blocking
/// self-pipe so menu actions wake `poll()` immediately.
pub struct TrayHandle {
    handle: Option<KsniHandle<TrayService>>,
    pipe: Arc<EventPipe>,
}

impl TrayHandle {
    /// Spawns the `ksni` tray service on a background thread. Logs one warning to stderr and
    /// returns `None` if D-Bus/SNI or the self-pipe is unavailable.
    pub fn spawn(config_path: Option<PathBuf>, initial: LinuxConfig) -> Option<Self> {
        let pipe = match EventPipe::new() {
            Ok(pipe) => Arc::new(pipe),
            Err(err) => {
                eprintln!("swirl-wallpaper: warning: system tray unavailable: {err}");
                return None;
            }
        };

        let icon = match tray_icon_argb32() {
            Ok((width, height, data)) => vec![Icon {
                width,
                height,
                data,
            }],
            Err(err) => {
                eprintln!("swirl-wallpaper: warning: failed to load tray icon: {err}");
                Vec::new()
            }
        };

        let service = TrayService {
            config_path,
            config: initial,
            icon,
            pipe: Arc::clone(&pipe),
        };

        match service.spawn() {
            Ok(handle) => Some(Self {
                handle: Some(handle),
                pipe,
            }),
            Err(err) => {
                eprintln!("swirl-wallpaper: warning: system tray unavailable: {err}");
                None
            }
        }
    }

    pub fn read_fd(&self) -> i32 {
        self.pipe.read_fd
    }

    pub fn drain_events(&self) -> TrayEvents {
        self.pipe.drain()
    }

    pub fn update_config(&self, config: &LinuxConfig) {
        if let Some(ref handle) = self.handle {
            let next = config.clone();
            let _ = handle.update(move |tray| {
                tray.config = next;
            });
        }
    }
}

impl Drop for TrayHandle {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            handle.shutdown().wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::BackendChoice;
    use tempfile::TempDir;

    #[test]
    fn test_apply_tray_action_updates_config_atomically() {
        let dir = TempDir::new().expect("tempdir");
        let cfg_path = dir.path().join("nested").join("config.toml");

        let mut current = LinuxConfig {
            backend: BackendChoice::X11,
            ..Default::default()
        };
        current.core.pixel_size = 7;
        current.core.orb_enabled = false;
        current.save_atomic(&cfg_path).expect("save initial config");

        let actions = [
            TrayAction::SetPreset(PalettePreset::Cybersec),
            TrayAction::SetShape(BackgroundShape::Aurora),
            TrayAction::SetBrand(LogoBrandSetting::Webdev),
            TrayAction::SetLanguage(LogoLanguage::En),
            TrayAction::SetFps(FpsMode::Fps30),
        ];
        for action in actions {
            let updated = apply_tray_action(action, &cfg_path, &current)
                .expect("apply_tray_action should succeed")
                .expect("config action should return updated config");
            current = updated;
        }

        let (loaded, warns) = LinuxConfig::load_or_default(&cfg_path);
        assert!(warns.is_empty(), "unexpected warnings: {warns:?}");
        assert_eq!(loaded, current);
        assert_eq!(loaded.core.palette_preset, PalettePreset::Cybersec);
        assert_eq!(loaded.core.shape, BackgroundShape::Aurora);
        assert_eq!(loaded.core.logo_brand, LogoBrandSetting::Webdev);
        assert_eq!(loaded.core.logo_language, LogoLanguage::En);
        assert_eq!(loaded.core.fps_mode, FpsMode::Fps30);
        assert_eq!(loaded.backend, BackendChoice::X11);
        assert_eq!(loaded.core.pixel_size, 7);
        assert!(!loaded.core.orb_enabled);

        let entries: Vec<_> = std::fs::read_dir(cfg_path.parent().expect("parent"))
            .expect("read_dir")
            .map(|e| e.expect("entry").file_name())
            .collect();
        assert_eq!(entries.len(), 1, "no stray temp files allowed: {entries:?}");
        assert_eq!(entries[0], "config.toml");
    }

    #[test]
    fn test_tray_handle_action_preserves_external_disk_edits() {
        let dir = TempDir::new().expect("tempdir");
        let cfg_path = dir.path().join("config.toml");

        let initial = LinuxConfig::default();
        initial.save_atomic(&cfg_path).expect("save initial config");

        let pipe = Arc::new(EventPipe::new().expect("event pipe"));
        let mut tray = TrayService {
            config_path: Some(cfg_path.clone()),
            config: initial.clone(),
            icon: Vec::new(),
            pipe: Arc::clone(&pipe),
        };

        // Simulate an external edit written by `swirl-wallpaper settings` or `swirl-wallpaper set`.
        let mut external = initial;
        external.core.logo_language = LogoLanguage::En;
        external.save_atomic(&cfg_path).expect("save external edit");

        tray.handle_action(TrayAction::SetPreset(PalettePreset::Cybersec));

        let (loaded, warns) = LinuxConfig::load_or_default(&cfg_path);
        assert!(warns.is_empty(), "unexpected warnings: {warns:?}");
        assert_eq!(loaded.core.logo_language, LogoLanguage::En);
        assert_eq!(loaded.core.palette_preset, PalettePreset::Cybersec);
        assert_eq!(tray.config, loaded);
        assert!(pipe.drain().reload);
    }

    #[test]
    fn test_tray_spawn_degrades_gracefully_without_dbus() {
        if std::env::var_os("SWIRL_TEST_NO_DBUS_CHILD").is_some() {
            let handle = TrayHandle::spawn(None, LinuxConfig::default());
            assert!(
                handle.is_none(),
                "TrayHandle::spawn must return None when D-Bus is unreachable"
            );
            return;
        }

        let exe = std::env::current_exe().expect("current_exe");
        let output = Command::new(exe)
            .args([
                "--exact",
                "tray::tests::test_tray_spawn_degrades_gracefully_without_dbus",
                "--nocapture",
            ])
            .env("SWIRL_TEST_NO_DBUS_CHILD", "1")
            .env(
                "DBUS_SESSION_BUS_ADDRESS",
                "unix:path=/nonexistent/swirl-test-dbus",
            )
            .output()
            .expect("spawn isolated child test");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "child test failed:\nstdout={stdout}\nstderr={stderr}"
        );
        assert!(!stderr.contains("panicked"), "must never panic: {stderr}");
        assert!(
            stderr.contains("warning"),
            "expected one stderr warning when D-Bus is unreachable: {stderr}"
        );
    }
}
