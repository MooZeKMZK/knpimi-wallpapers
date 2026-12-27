use clap::{Parser, ValueEnum};
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use swirl_wallpaper::config::{
    parse_hex_color, BackendChoice, Config, FpsMode, LogoBrandSetting, LogoLanguage, LogoLayout,
    LogoPosition, PalettePreset,
};
use swirl_wallpaper::{headless, preview, wayland, x11};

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

#[derive(Debug, Parser)]
#[command(
    name = "swirl-wallpaper",
    version,
    about = "Universal dithered swirl animated wallpaper native Linux runner"
)]
struct Cli {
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

fn run(cli: Cli) -> Result<(), String> {
    let (width, height) = parse_size(&cli.size)?;

    let (config_path, mut config) = match cli.config {
        Some(path) => {
            if !path.exists() {
                eprintln!(
                    "swirl-wallpaper: warning: config file `{}` not found; using defaults",
                    path.display()
                );
                (Some(path), Config::default())
            } else {
                let (cfg, warnings) = Config::load_or_default(&path);
                for w in warnings {
                    eprintln!("swirl-wallpaper: warning: {w}");
                }
                (Some(path), cfg)
            }
        }
        None => match Config::default_config_path() {
            Some(path) => {
                let (cfg, warnings) = Config::load_or_default(&path);
                for w in warnings {
                    eprintln!("swirl-wallpaper: warning: {w}");
                }
                (Some(path), cfg)
            }
            None => (None, Config::default()),
        },
    };

    // Apply CLI overrides on top of loaded config.
    if let Some(backend) = cli.backend {
        config.backend = backend.into();
    }
    if let Some(fps) = cli.fps {
        config.fps_mode = fps.into();
    }
    if let Some(preset) = cli.preset {
        config.palette_preset = preset.into();
    }
    if let Some(hex) = cli.color_from {
        parse_hex_color(&hex, "color_from").map_err(|e| e.to_string())?;
        config.color_from = hex;
    }
    if let Some(hex) = cli.color_to {
        parse_hex_color(&hex, "color_to").map_err(|e| e.to_string())?;
        config.color_to = hex;
    }
    if let Some(brand) = cli.brand {
        config.logo_brand = brand.into();
    }
    if let Some(lang) = cli.lang {
        config.logo_language = lang.into();
    }
    if let Some(layout) = cli.layout {
        config.logo_layout = layout.into();
    }
    if let Some(pos) = cli.position {
        config.logo_position = pos.into();
    }
    if let Some(scale) = cli.scale {
        config.logo_scale = scale;
    }
    if let Some(opacity) = cli.opacity {
        config.logo_opacity = opacity;
    }
    if cli.pixelated {
        config.logo_pixelated = true;
    }
    if let Some(ps) = cli.pixel_size {
        config.pixel_size = ps;
    }
    if let Some(md) = cli.max_dim {
        config.max_dim = md;
    }
    if let Some(speed) = cli.speed {
        config.speed = speed;
    }
    if cli.no_orb {
        config.orb_enabled = false;
    }

    for warn in config.clamp_and_warn() {
        eprintln!("swirl-wallpaper: warning: {warn}");
    }

    if let Some(out_path) = cli.render_frame {
        return headless::render_frame_to_file(&config, width, height, cli.time, &out_path);
    }

    if cli.preview {
        return preview::run_preview(config, width, height);
    }

    let has_wayland = env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let has_x11 = env::var_os("DISPLAY").is_some_and(|v| !v.is_empty());

    match config.backend {
        BackendChoice::Wayland => wayland::run_wayland(config_path, config),
        BackendChoice::X11 => x11::run_x11(config_path, config),
        BackendChoice::Auto => {
            if has_wayland {
                match wayland::run_wayland(config_path.clone(), config.clone()) {
                    Ok(()) => Ok(()),
                    Err(wl_err) if has_x11 => {
                        eprintln!(
                            "swirl-wallpaper: warning: Wayland backend failed ({wl_err}); falling back to X11"
                        );
                        x11::run_x11(config_path, config)
                    }
                    Err(wl_err) => Err(wl_err),
                }
            } else if has_x11 {
                x11::run_x11(config_path, config)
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
