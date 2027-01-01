use clap::{Args, Parser, Subcommand, ValueEnum};
use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use swirl_core::config::{
    parse_hex_color, BackgroundShape, CoreConfig, FpsMode, LogoBrandSetting, LogoLanguage,
    LogoLayout, LogoPosition, PalettePreset,
};
use swirl_desktop_ui::{run_settings_window, PlatformExtra, SingleInstanceGuard};
use swirl_linux::config::{BackendChoice, LinuxConfig};
use swirl_linux::pid::{self, DaemonLock, ReloadAllStatus};
use swirl_linux::{headless, preview, wayland, x11};

const LINUX_BACKENDS: &[&str] = &["auto", "wayland", "x11"];

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliBackend {
    Auto,
    Wayland,
    X11,
}

impl From<CliBackend> for BackendChoice {
    fn from(v: CliBackend) -> Self {
        match v {
            CliBackend::Auto => BackendChoice::Auto,
            CliBackend::Wayland => BackendChoice::Wayland,
            CliBackend::X11 => BackendChoice::X11,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliFps {
    Auto,
    #[value(name = "15")]
    Fps15,
    #[value(name = "30")]
    Fps30,
    #[value(name = "60")]
    Fps60,
}

impl From<CliFps> for FpsMode {
    fn from(v: CliFps) -> Self {
        match v {
            CliFps::Auto => FpsMode::Auto,
            CliFps::Fps15 => FpsMode::Fps15,
            CliFps::Fps30 => FpsMode::Fps30,
            CliFps::Fps60 => FpsMode::Fps60,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliPreset {
    #[value(alias = "KNPiMI")]
    Knpimi,
    #[value(alias = "WebDev")]
    Webdev,
    #[value(name = "data_ai", alias = "data-ai", alias = "Data&AI")]
    DataAi,
    #[value(alias = "CyberSec")]
    Cybersec,
    #[value(name = "oled_dark", alias = "oled-dark")]
    OledDark,
    Custom,
}

impl From<CliPreset> for PalettePreset {
    fn from(v: CliPreset) -> Self {
        match v {
            CliPreset::Knpimi => PalettePreset::Knpimi,
            CliPreset::Webdev => PalettePreset::Webdev,
            CliPreset::DataAi => PalettePreset::DataAi,
            CliPreset::Cybersec => PalettePreset::Cybersec,
            CliPreset::OledDark => PalettePreset::OledDark,
            CliPreset::Custom => PalettePreset::Custom,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliShape {
    #[value(alias = "conic")]
    Swirl,
    Spiral,
    Warped,
    Moire,
    Metaballs,
    Aurora,
}

impl From<CliShape> for BackgroundShape {
    fn from(v: CliShape) -> Self {
        match v {
            CliShape::Swirl => BackgroundShape::Swirl,
            CliShape::Spiral => BackgroundShape::Spiral,
            CliShape::Warped => BackgroundShape::Warped,
            CliShape::Moire => BackgroundShape::Moire,
            CliShape::Metaballs => BackgroundShape::Metaballs,
            CliShape::Aurora => BackgroundShape::Aurora,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliBrand {
    Auto,
    #[value(alias = "KNPiMI")]
    Knpimi,
    #[value(alias = "WebDev")]
    Webdev,
    #[value(name = "data_ai", alias = "data-ai", alias = "Data&AI")]
    DataAi,
    #[value(alias = "CyberSec")]
    Cybersec,
    None,
}

impl From<CliBrand> for LogoBrandSetting {
    fn from(v: CliBrand) -> Self {
        match v {
            CliBrand::Auto => LogoBrandSetting::Auto,
            CliBrand::Knpimi => LogoBrandSetting::Knpimi,
            CliBrand::Webdev => LogoBrandSetting::Webdev,
            CliBrand::DataAi => LogoBrandSetting::DataAi,
            CliBrand::Cybersec => LogoBrandSetting::Cybersec,
            CliBrand::None => LogoBrandSetting::None,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliLang {
    Pl,
    En,
}

impl From<CliLang> for LogoLanguage {
    fn from(v: CliLang) -> Self {
        match v {
            CliLang::Pl => LogoLanguage::Pl,
            CliLang::En => LogoLanguage::En,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliLayout {
    Auto,
    Horizontal,
    Sygnet,
}

impl From<CliLayout> for LogoLayout {
    fn from(v: CliLayout) -> Self {
        match v {
            CliLayout::Auto => LogoLayout::Auto,
            CliLayout::Horizontal => LogoLayout::Horizontal,
            CliLayout::Sygnet => LogoLayout::Sygnet,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliPosition {
    Center,
    #[value(name = "bottom_right", alias = "bottom-right")]
    BottomRight,
    #[value(name = "bottom_left", alias = "bottom-left")]
    BottomLeft,
    #[value(name = "top_right", alias = "top-right")]
    TopRight,
    #[value(name = "top_left", alias = "top-left")]
    TopLeft,
}

impl From<CliPosition> for LogoPosition {
    fn from(v: CliPosition) -> Self {
        match v {
            CliPosition::Center => LogoPosition::Center,
            CliPosition::BottomRight => LogoPosition::BottomRight,
            CliPosition::BottomLeft => LogoPosition::BottomLeft,
            CliPosition::TopRight => LogoPosition::TopRight,
            CliPosition::TopLeft => LogoPosition::TopLeft,
        }
    }
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Update saved configuration and live-reload a running swirl-wallpaper daemon
    Set(SetArgs),
    /// Print the current effective TOML configuration
    Show(ShowArgs),
    /// Open the graphical settings window
    Settings(SettingsArgs),
}

#[derive(Debug, Args)]
struct SetArgs {
    /// Path to TOML configuration file (defaults to $XDG_CONFIG_HOME/swirl-wallpaper/config.toml)
    #[arg(long)]
    config: Option<PathBuf>,

    /// Color palette preset
    #[arg(long, value_enum)]
    preset: Option<CliPreset>,

    /// Background procedural shape (swirl, spiral, warped, moire, metaballs, aurora)
    #[arg(long, value_enum)]
    shape: Option<CliShape>,

    /// Custom swirl highlight hex color (#rrggbb) when --preset custom
    #[arg(long)]
    color_from: Option<String>,

    /// Custom base background hex color (#rrggbb) when --preset custom
    #[arg(long)]
    color_to: Option<String>,

    /// Club / section logo branding (auto matches preset, KNPiMI fallback on oled_dark/custom)
    #[arg(long, value_enum)]
    brand: Option<CliBrand>,

    /// Horizontal logo language (pl or en)
    #[arg(long, value_enum)]
    lang: Option<CliLang>,

    /// Responsive logo layout override (auto, horizontal, sygnet)
    #[arg(long, value_enum)]
    layout: Option<CliLayout>,

    /// Logo anchor position
    #[arg(long, value_enum)]
    position: Option<CliPosition>,

    /// Logo size scale (0.15..=0.75)
    #[arg(long, allow_negative_numbers = true)]
    scale: Option<f32>,

    /// Logo opacity (0.1..=1.0)
    #[arg(long, allow_negative_numbers = true)]
    opacity: Option<f32>,

    /// Snap logo sampling to the swirl virtual pixel grid
    #[arg(long, conflicts_with = "no_pixelated")]
    pixelated: bool,

    /// Disable pixelated logo sampling (use crisp anti-aliased logo)
    #[arg(long, conflicts_with = "pixelated")]
    no_pixelated: bool,

    /// Virtual pixel block size (1..=12)
    #[arg(long)]
    pixel_size: Option<u32>,

    /// Maximum virtual resolution dimension (160..=1080)
    #[arg(long)]
    max_dim: Option<u32>,

    /// Animation speed multiplier (0.25..=2.0)
    #[arg(long, allow_negative_numbers = true)]
    speed: Option<f32>,

    /// Enable pointer-following Gaussian orb
    #[arg(long, conflicts_with = "no_orb")]
    orb: bool,

    /// Disable pointer-following Gaussian orb
    #[arg(long, conflicts_with = "orb")]
    no_orb: bool,

    /// Frame rate mode (auto, 15, 30, 60)
    #[arg(long, value_enum)]
    fps: Option<CliFps>,

    /// Display backend (auto, wayland, x11)
    #[arg(long, value_enum)]
    backend: Option<CliBackend>,

    /// Reset all settings to defaults before applying flags
    #[arg(long)]
    reset: bool,

    /// Save config without sending SIGHUP to a running wallpaper daemon
    #[arg(long)]
    no_reload: bool,
}

#[derive(Debug, Args)]
struct ShowArgs {
    /// Path to TOML configuration file (defaults to $XDG_CONFIG_HOME/swirl-wallpaper/config.toml)
    #[arg(long)]
    config: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct SettingsArgs {
    /// Path to TOML configuration file (defaults to $XDG_CONFIG_HOME/swirl-wallpaper/config.toml)
    #[arg(long)]
    config: Option<PathBuf>,
}

#[derive(Debug, Parser)]
#[command(
    name = "swirl-wallpaper",
    version,
    about = "Universal dithered swirl animated wallpaper native Linux runner"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    /// Path to TOML configuration file (defaults to $XDG_CONFIG_HOME/swirl-wallpaper/config.toml)
    #[arg(long)]
    config: Option<PathBuf>,

    /// Display backend (auto, wayland, x11)
    #[arg(long, value_enum)]
    backend: Option<CliBackend>,

    /// Frame rate mode (auto: 15 idle -> 60 AC / 30 Battery -> 0 occluded; or static 15/30/60)
    #[arg(long, value_enum)]
    fps: Option<CliFps>,

    /// Color palette preset
    #[arg(long, value_enum)]
    preset: Option<CliPreset>,

    /// Background procedural shape (swirl, spiral, warped, moire, metaballs, aurora)
    #[arg(long, value_enum)]
    shape: Option<CliShape>,

    /// Custom swirl highlight hex color (#rrggbb) when --preset custom
    #[arg(long)]
    color_from: Option<String>,

    /// Custom base background hex color (#rrggbb) when --preset custom
    #[arg(long)]
    color_to: Option<String>,

    /// Club / section logo branding (auto matches preset, KNPiMI fallback on oled_dark/custom)
    #[arg(long, value_enum)]
    brand: Option<CliBrand>,

    /// Horizontal logo language (pl or en)
    #[arg(long, value_enum)]
    lang: Option<CliLang>,

    /// Responsive logo layout override (auto, horizontal, sygnet)
    #[arg(long, value_enum)]
    layout: Option<CliLayout>,

    /// Logo anchor position
    #[arg(long, value_enum)]
    position: Option<CliPosition>,

    /// Logo size scale (0.15..=0.75)
    #[arg(long)]
    scale: Option<f32>,

    /// Logo opacity (0.1..=1.0)
    #[arg(long)]
    opacity: Option<f32>,

    /// Snap logo sampling to the swirl virtual pixel grid
    #[arg(long)]
    pixelated: bool,

    /// Virtual pixel block size (1..=12)
    #[arg(long)]
    pixel_size: Option<u32>,

    /// Maximum virtual resolution dimension (160..=1080)
    #[arg(long)]
    max_dim: Option<u32>,

    /// Animation speed multiplier (0.25..=2.0)
    #[arg(long)]
    speed: Option<f32>,

    /// Disable pointer-following Gaussian orb
    #[arg(long)]
    no_orb: bool,

    /// Open a resizable preview window instead of attaching to the desktop background
    #[arg(long)]
    preview: bool,

    /// Output size WxH for --preview and --render-frame (e.g. 1280x720 or 450x960)
    #[arg(long, default_value = "1280x720")]
    size: String,

    /// Render a single frame headlessly to a PNG or JPEG file and exit
    #[arg(long)]
    render_frame: Option<PathBuf>,

    /// Elapsed time in seconds for --render-frame (loops every 360s)
    #[arg(long, default_value_t = 0.0)]
    time: f32,

    /// Disable the StatusNotifierItem system tray icon
    #[arg(long)]
    no_tray: bool,
}

fn parse_size(s: &str) -> Result<(u32, u32), String> {
    let trimmed = s.trim();
    let (w_str, h_str) = trimmed
        .split_once('x')
        .or_else(|| trimmed.split_once('X'))
        .ok_or_else(|| format!("invalid --size `{s}` (expected WxH, e.g. 1280x720)"))?;
    let width: u32 = w_str
        .parse()
        .map_err(|_| format!("invalid width in --size `{s}`"))?;
    let height: u32 = h_str
        .parse()
        .map_err(|_| format!("invalid height in --size `{s}`"))?;
    if width == 0 || height == 0 {
        return Err(format!(
            "invalid --size `{s}`: width and height must be greater than zero"
        ));
    }
    Ok((width, height))
}

fn load_effective_config(explicit_path: Option<PathBuf>) -> (Option<PathBuf>, LinuxConfig) {
    match explicit_path {
        Some(path) => {
            if !path.exists() {
                eprintln!(
                    "swirl-wallpaper: warning: config file `{}` not found; using defaults",
                    path.display()
                );
                (Some(path), LinuxConfig::default())
            } else {
                let (cfg, warnings) = LinuxConfig::load_or_default(&path);
                for w in warnings {
                    eprintln!("swirl-wallpaper: warning: {w}");
                }
                (Some(path), cfg)
            }
        }
        None => match LinuxConfig::default_config_path() {
            Some(path) => {
                let (cfg, warnings) = LinuxConfig::load_or_default(&path);
                for w in warnings {
                    eprintln!("swirl-wallpaper: warning: {w}");
                }
                (Some(path), cfg)
            }
            None => (None, LinuxConfig::default()),
        },
    }
}

fn run_set(args: SetArgs, fallback_config: Option<PathBuf>) -> Result<(), String> {
    // Validate hex colors up front so invalid input never mutates or creates the config file.
    if let Some(ref hex) = args.color_from {
        parse_hex_color(hex, "color_from").map_err(|e| e.to_string())?;
    }
    if let Some(ref hex) = args.color_to {
        parse_hex_color(hex, "color_to").map_err(|e| e.to_string())?;
    }

    let config_path = args
        .config
        .or(fallback_config)
        .or_else(LinuxConfig::default_config_path)
        .ok_or_else(|| {
            "could not determine config path (set --config, XDG_CONFIG_HOME, or HOME)".to_string()
        })?;

    let mut config = if args.reset {
        LinuxConfig::default()
    } else {
        match fs::read_to_string(&config_path) {
            Ok(contents) => {
                let (cfg, warnings) = LinuxConfig::from_toml_str(&contents).map_err(|err| {
                    format!(
                        "existing config `{}` is invalid: {err} (fix the file or pass --reset to overwrite with defaults)",
                        config_path.display()
                    )
                })?;
                for w in warnings {
                    eprintln!("swirl-wallpaper: warning: {w}");
                }
                cfg
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => LinuxConfig::default(),
            Err(err) => {
                return Err(format!(
                    "failed to read config `{}`: {err}",
                    config_path.display()
                ));
            }
        }
    };

    if let Some(preset) = args.preset {
        config.core.palette_preset = preset.into();
    }
    if let Some(shape) = args.shape {
        config.core.shape = shape.into();
    }
    if let Some(hex) = args.color_from {
        config.core.color_from = hex;
    }
    if let Some(hex) = args.color_to {
        config.core.color_to = hex;
    }
    if let Some(brand) = args.brand {
        config.core.logo_brand = brand.into();
    }
    if let Some(lang) = args.lang {
        config.core.logo_language = lang.into();
    }
    if let Some(layout) = args.layout {
        config.core.logo_layout = layout.into();
    }
    if let Some(pos) = args.position {
        config.core.logo_position = pos.into();
    }
    if let Some(scale) = args.scale {
        config.core.logo_scale = scale;
    }
    if let Some(opacity) = args.opacity {
        config.core.logo_opacity = opacity;
    }
    if args.pixelated {
        config.core.logo_pixelated = true;
    } else if args.no_pixelated {
        config.core.logo_pixelated = false;
    }
    if let Some(ps) = args.pixel_size {
        config.core.pixel_size = ps;
    }
    if let Some(md) = args.max_dim {
        config.core.max_dim = md;
    }
    if let Some(speed) = args.speed {
        config.core.speed = speed;
    }
    if args.orb {
        config.core.orb_enabled = true;
    } else if args.no_orb {
        config.core.orb_enabled = false;
    }
    if let Some(fps) = args.fps {
        config.core.fps_mode = fps.into();
    }
    if let Some(backend) = args.backend {
        config.backend = backend.into();
    }

    for warn in config.clamp_and_warn() {
        eprintln!("swirl-wallpaper: warning: {warn}");
    }

    config.save_atomic(&config_path).map_err(|err| {
        format!(
            "failed to save config `{}`: {err}",
            config_path.display()
        )
    })?;

    if args.no_reload {
        println!(
            "Saved config to {}; reload skipped (--no-reload).",
            config_path.display()
        );
    } else {
        let pid_path = pid::default_pid_path();
        match pid::reload_running_daemons(&pid_path) {
            ReloadAllStatus::Reloaded(pids) if pids.len() == 1 => {
                println!(
                    "Saved config to {}; reloaded running swirl-wallpaper (pid {}).",
                    config_path.display(),
                    pids[0]
                );
            }
            ReloadAllStatus::Reloaded(pids) => {
                let joined = pids
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
                println!(
                    "Saved config to {}; reloaded {} running swirl-wallpaper instances (pids {}).",
                    config_path.display(),
                    pids.len(),
                    joined
                );
            }
            ReloadAllStatus::NotRunning => {
                println!(
                    "Saved config to {}; swirl-wallpaper is not running.",
                    config_path.display()
                );
            }
        }
    }

    Ok(())
}

fn run_show(args: ShowArgs, fallback_config: Option<PathBuf>) -> Result<(), String> {
    let (_, config) = load_effective_config(args.config.or(fallback_config));
    print!("{}", config.to_toml_string());
    Ok(())
}

fn run_settings(args: SettingsArgs, fallback_config: Option<PathBuf>) -> Result<(), String> {
    let _guard = match SingleInstanceGuard::acquire("swirl-wallpaper-settings")? {
        Some(guard) => guard,
        None => return Ok(()),
    };

    let (config_path, config) = load_effective_config(args.config.or(fallback_config));
    let save_path = config_path
        .or_else(LinuxConfig::default_config_path)
        .ok_or_else(|| {
            "could not determine config path (set --config, XDG_CONFIG_HOME, or HOME)".to_string()
        })?;

    let backend_idx = match config.backend {
        BackendChoice::Auto => 0,
        BackendChoice::Wayland => 1,
        BackendChoice::X11 => 2,
    };
    let extra = PlatformExtra::Linux {
        backend_label: "Backend",
        backend_idx,
        backends: LINUX_BACKENDS,
    };

    run_settings_window(
        "Swirl Wallpaper Settings",
        config.core,
        extra,
        move |core: &CoreConfig, extra: &PlatformExtra| -> Result<(), String> {
            let backend = match extra {
                PlatformExtra::Linux { backend_idx, .. } => match backend_idx {
                    1 => BackendChoice::Wayland,
                    2 => BackendChoice::X11,
                    _ => BackendChoice::Auto,
                },
                _ => BackendChoice::Auto,
            };
            let next = LinuxConfig {
                core: core.clone(),
                backend,
            };
            next.save_atomic(&save_path).map_err(|err| {
                format!(
                    "failed to save config `{}`: {err}",
                    save_path.display()
                )
            })?;
            let _ = pid::reload_running_daemons(&pid::default_pid_path());
            Ok(())
        },
    )
}

fn run(cli: Cli) -> Result<(), String> {
    if let Some(cmd) = cli.command {
        return match cmd {
            Commands::Set(args) => run_set(args, cli.config),
            Commands::Show(args) => run_show(args, cli.config),
            Commands::Settings(args) => run_settings(args, cli.config),
        };
    }

    let (width, height) = parse_size(&cli.size)?;
    let (config_path, mut config) = load_effective_config(cli.config);

    // Apply CLI overrides on top of loaded config.
    if let Some(backend) = cli.backend {
        config.backend = backend.into();
    }
    if let Some(fps) = cli.fps {
        config.core.fps_mode = fps.into();
    }
    if let Some(preset) = cli.preset {
        config.core.palette_preset = preset.into();
    }
    if let Some(shape) = cli.shape {
        config.core.shape = shape.into();
    }
    if let Some(hex) = cli.color_from {
        parse_hex_color(&hex, "color_from").map_err(|e| e.to_string())?;
        config.core.color_from = hex;
    }
    if let Some(hex) = cli.color_to {
        parse_hex_color(&hex, "color_to").map_err(|e| e.to_string())?;
        config.core.color_to = hex;
    }
    if let Some(brand) = cli.brand {
        config.core.logo_brand = brand.into();
    }
    if let Some(lang) = cli.lang {
        config.core.logo_language = lang.into();
    }
    if let Some(layout) = cli.layout {
        config.core.logo_layout = layout.into();
    }
    if let Some(pos) = cli.position {
        config.core.logo_position = pos.into();
    }
    if let Some(scale) = cli.scale {
        config.core.logo_scale = scale;
    }
    if let Some(opacity) = cli.opacity {
        config.core.logo_opacity = opacity;
    }
    if cli.pixelated {
        config.core.logo_pixelated = true;
    }
    if let Some(ps) = cli.pixel_size {
        config.core.pixel_size = ps;
    }
    if let Some(md) = cli.max_dim {
        config.core.max_dim = md;
    }
    if let Some(speed) = cli.speed {
        config.core.speed = speed;
    }
    if cli.no_orb {
        config.core.orb_enabled = false;
    }

    for warn in config.clamp_and_warn() {
        eprintln!("swirl-wallpaper: warning: {warn}");
    }

    if let Some(out_path) = cli.render_frame {
        return headless::render_frame_to_file(&config.core, width, height, cli.time, &out_path);
    }

    if cli.preview {
        return preview::run_preview(config, width, height);
    }

    let mut daemon_lock = DaemonLock::acquire_default().map_err(|e| e.to_string())?;

    let has_wayland = env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let has_x11 = env::var_os("DISPLAY").is_some_and(|v| !v.is_empty());

    match config.backend {
        BackendChoice::Wayland => {
            wayland::run_wayland_with_lock(config_path, config, cli.no_tray, &mut daemon_lock)
        }
        BackendChoice::X11 => {
            x11::run_x11_with_lock(config_path, config, cli.no_tray, &mut daemon_lock)
        }
        BackendChoice::Auto => {
            if has_wayland {
                match wayland::run_wayland_with_lock(
                    config_path.clone(),
                    config.clone(),
                    cli.no_tray,
                    &mut daemon_lock,
                ) {
                    Ok(()) => Ok(()),
                    Err(wl_err) if has_x11 => {
                        eprintln!(
                            "swirl-wallpaper: warning: Wayland backend failed ({wl_err}); falling back to X11"
                        );
                        x11::run_x11_with_lock(config_path, config, cli.no_tray, &mut daemon_lock)
                    }
                    Err(wl_err) => Err(wl_err),
                }
            } else if has_x11 {
                x11::run_x11_with_lock(config_path, config, cli.no_tray, &mut daemon_lock)
            } else {
                Err(
                    "no Wayland (WAYLAND_DISPLAY) or X11 (DISPLAY) session detected; use --render-frame for headless output"
                        .to_string(),
                )
            }
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    if let Err(err) = run(cli) {
        eprintln!("swirl-wallpaper: error: {err}");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
