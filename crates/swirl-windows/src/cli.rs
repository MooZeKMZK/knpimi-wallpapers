use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::PathBuf;
use swirl_core::config::{
    parse_hex_color, BackgroundShape, CoreConfig, FpsMode, LogoBrandSetting, LogoLanguage,
    LogoLayout, LogoPosition, PalettePreset,
};

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum CliFps {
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
pub enum CliPreset {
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
pub enum CliShape {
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
pub enum CliBrand {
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
pub enum CliLang {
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
pub enum CliLayout {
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
pub enum CliPosition {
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
pub enum Commands {
    /// Update saved configuration and live-reload a running swirl-wallpaper daemon
    Set(SetArgs),
    /// Print the current effective TOML configuration
    Show(ShowArgs),
    /// Open the graphical settings window
    Settings(SettingsArgs),
}

#[derive(Debug, Args)]
pub struct SetArgs {
    /// Path to TOML configuration file (defaults to %APPDATA%\swirl-wallpaper\config.toml)
    #[arg(long)]
    pub config: Option<PathBuf>,

    /// Color palette preset
    #[arg(long, value_enum)]
    pub preset: Option<CliPreset>,

    /// Background procedural shape (swirl, spiral, warped, moire, metaballs, aurora)
    #[arg(long, value_enum)]
    pub shape: Option<CliShape>,

    /// Custom swirl highlight hex color (#rrggbb) when --preset custom
    #[arg(long)]
    pub color_from: Option<String>,

    /// Custom base background hex color (#rrggbb) when --preset custom
    #[arg(long)]
    pub color_to: Option<String>,

    /// Club / section logo branding (auto matches preset, KNPiMI fallback on oled_dark/custom)
    #[arg(long, value_enum)]
    pub brand: Option<CliBrand>,

    /// Horizontal logo language (pl or en)
    #[arg(long, value_enum)]
    pub lang: Option<CliLang>,

    /// Responsive logo layout override (auto, horizontal, sygnet)
    #[arg(long, value_enum)]
    pub layout: Option<CliLayout>,

    /// Logo anchor position
    #[arg(long, value_enum)]
    pub position: Option<CliPosition>,

    /// Logo size scale (0.15..=0.75)
    #[arg(long, allow_negative_numbers = true)]
    pub scale: Option<f32>,

    /// Logo opacity (0.1..=1.0)
    #[arg(long, allow_negative_numbers = true)]
    pub opacity: Option<f32>,

    /// Snap logo sampling to the swirl virtual pixel grid
    #[arg(long, conflicts_with = "no_pixelated")]
    pub pixelated: bool,

    /// Disable pixelated logo sampling (use crisp anti-aliased logo)
    #[arg(long, conflicts_with = "pixelated")]
    pub no_pixelated: bool,

    /// Virtual pixel block size (1..=12)
    #[arg(long)]
    pub pixel_size: Option<u32>,

    /// Maximum virtual resolution dimension (160..=1080)
    #[arg(long)]
    pub max_dim: Option<u32>,

    /// Animation speed multiplier (0.25..=2.0)
    #[arg(long, allow_negative_numbers = true)]
    pub speed: Option<f32>,

    /// Enable pointer-following Gaussian orb
    #[arg(long, conflicts_with = "no_orb")]
    pub orb: bool,

    /// Disable pointer-following Gaussian orb
    #[arg(long, conflicts_with = "orb")]
    pub no_orb: bool,

    /// Frame rate mode (auto, 15, 30, 60)
    #[arg(long, value_enum)]
    pub fps: Option<CliFps>,

    /// Reset all settings to defaults before applying flags
    #[arg(long)]
    pub reset: bool,

    /// Save config without notifying a running wallpaper daemon
    #[arg(long)]
    pub no_reload: bool,
}

#[derive(Debug, Args)]
pub struct ShowArgs {
    /// Path to TOML configuration file (defaults to %APPDATA%\swirl-wallpaper\config.toml)
    #[arg(long)]
    pub config: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct SettingsArgs {
    /// Path to TOML configuration file (defaults to %APPDATA%\swirl-wallpaper\config.toml)
    #[arg(long)]
    pub config: Option<PathBuf>,
}

#[derive(Debug, Parser)]
#[command(
    name = "swirl-wallpaper",
    version,
    about = "Universal dithered swirl animated wallpaper native Windows runner"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,

    /// Path to TOML configuration file (defaults to %APPDATA%\swirl-wallpaper\config.toml)
    #[arg(long)]
    pub config: Option<PathBuf>,

    /// Frame rate mode (auto: 15 idle -> 60 AC / 30 Battery -> 0 occluded; or static 15/30/60)
    #[arg(long, value_enum)]
    pub fps: Option<CliFps>,

    /// Color palette preset
    #[arg(long, value_enum)]
    pub preset: Option<CliPreset>,

    /// Background procedural shape (swirl, spiral, warped, moire, metaballs, aurora)
    #[arg(long, value_enum)]
    pub shape: Option<CliShape>,

    /// Custom swirl highlight hex color (#rrggbb) when --preset custom
    #[arg(long)]
    pub color_from: Option<String>,

    /// Custom base background hex color (#rrggbb) when --preset custom
    #[arg(long)]
    pub color_to: Option<String>,

    /// Club / section logo branding (auto matches preset, KNPiMI fallback on oled_dark/custom)
    #[arg(long, value_enum)]
    pub brand: Option<CliBrand>,

    /// Horizontal logo language (pl or en)
    #[arg(long, value_enum)]
    pub lang: Option<CliLang>,

    /// Responsive logo layout override (auto, horizontal, sygnet)
    #[arg(long, value_enum)]
    pub layout: Option<CliLayout>,

    /// Logo anchor position
    #[arg(long, value_enum)]
    pub position: Option<CliPosition>,

    /// Logo size scale (0.15..=0.75)
    #[arg(long)]
    pub scale: Option<f32>,

    /// Logo opacity (0.1..=1.0)
    #[arg(long)]
    pub opacity: Option<f32>,

    /// Snap logo sampling to the swirl virtual pixel grid
    #[arg(long)]
    pub pixelated: bool,

    /// Virtual pixel block size (1..=12)
    #[arg(long)]
    pub pixel_size: Option<u32>,

    /// Maximum virtual resolution dimension (160..=1080)
    #[arg(long)]
    pub max_dim: Option<u32>,

    /// Animation speed multiplier (0.25..=2.0)
    #[arg(long)]
    pub speed: Option<f32>,

    /// Disable pointer-following Gaussian orb
    #[arg(long)]
    pub no_orb: bool,

    /// Open a resizable preview window instead of attaching to the desktop background
    #[arg(long)]
    pub preview: bool,

    /// Output size WxH for --preview (e.g. 1280x720 or 450x960)
    #[arg(long, default_value = "1280x720")]
    pub size: String,

    /// Disable the system tray icon
    #[arg(long)]
    pub no_tray: bool,
}

/// Resolves `%APPDATA%\swirl-wallpaper\config.toml`.
pub fn default_windows_config_path(appdata: Option<&str>) -> Option<PathBuf> {
    let dir = appdata?.trim();
    if dir.is_empty() {
        return None;
    }
    Some(PathBuf::from(dir).join("swirl-wallpaper").join("config.toml"))
}

pub fn resolve_default_config_path() -> Option<PathBuf> {
    let appdata = std::env::var("APPDATA").ok();
    default_windows_config_path(appdata.as_deref())
}

pub fn parse_size(s: &str) -> Result<(u32, u32), String> {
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

pub fn apply_set_args(config: &mut CoreConfig, args: &SetArgs) -> Result<(), String> {
    if let Some(ref hex) = args.color_from {
        parse_hex_color(hex, "color_from").map_err(|e| e.to_string())?;
    }
    if let Some(ref hex) = args.color_to {
        parse_hex_color(hex, "color_to").map_err(|e| e.to_string())?;
    }

    if let Some(preset) = args.preset {
        config.palette_preset = preset.into();
    }
    if let Some(shape) = args.shape {
        config.shape = shape.into();
    }
    if let Some(ref hex) = args.color_from {
        config.color_from = hex.clone();
    }
    if let Some(ref hex) = args.color_to {
        config.color_to = hex.clone();
    }
    if let Some(brand) = args.brand {
        config.logo_brand = brand.into();
    }
    if let Some(lang) = args.lang {
        config.logo_language = lang.into();
    }
    if let Some(layout) = args.layout {
        config.logo_layout = layout.into();
    }
    if let Some(pos) = args.position {
        config.logo_position = pos.into();
    }
    if let Some(scale) = args.scale {
        config.logo_scale = scale;
    }
    if let Some(opacity) = args.opacity {
        config.logo_opacity = opacity;
    }
    if args.pixelated {
        config.logo_pixelated = true;
    } else if args.no_pixelated {
        config.logo_pixelated = false;
    }
    if let Some(ps) = args.pixel_size {
        config.pixel_size = ps;
    }
    if let Some(md) = args.max_dim {
        config.max_dim = md;
    }
    if let Some(speed) = args.speed {
        config.speed = speed;
    }
    if args.orb {
        config.orb_enabled = true;
    } else if args.no_orb {
        config.orb_enabled = false;
    }
    if let Some(fps) = args.fps {
        config.fps_mode = fps.into();
    }
    Ok(())
}

pub fn apply_run_overrides(config: &mut CoreConfig, cli: &Cli) -> Result<(), String> {
    if let Some(fps) = cli.fps {
        config.fps_mode = fps.into();
    }
    if let Some(preset) = cli.preset {
        config.palette_preset = preset.into();
    }
    if let Some(shape) = cli.shape {
        config.shape = shape.into();
    }
    if let Some(ref hex) = cli.color_from {
        parse_hex_color(hex, "color_from").map_err(|e| e.to_string())?;
        config.color_from = hex.clone();
    }
    if let Some(ref hex) = cli.color_to {
        parse_hex_color(hex, "color_to").map_err(|e| e.to_string())?;
        config.color_to = hex.clone();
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
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_windows_appdata_config_path() {
        let path = default_windows_config_path(Some(r"C:\Users\Peer\AppData\Roaming"))
            .expect("should resolve APPDATA config path");
        let normalized = path.to_string_lossy().replace('\\', "/");
        assert!(
            normalized.ends_with("swirl-wallpaper/config.toml"),
            "unexpected config path: {normalized}"
        );
        assert_eq!(default_windows_config_path(None), None);
        assert_eq!(default_windows_config_path(Some("   ")), None);
    }

    #[test]
    fn test_cli_parses_subcommands_and_preview_flags() {
        let set_cli = Cli::try_parse_from([
            "swirl-wallpaper",
            "set",
            "--preset",
            "cybersec",
            "--shape",
            "aurora",
            "--lang",
            "en",
            "--fps",
            "30",
            "--no-orb",
            "--no-reload",
        ])
        .expect("set subcommand should parse");
        let mut cfg = CoreConfig::default();
        match set_cli.command {
            Some(Commands::Set(args)) => {
                assert!(args.no_reload);
                apply_set_args(&mut cfg, &args).expect("apply_set_args should succeed");
            }
            other => panic!("expected Set command, got {other:?}"),
        }
        assert_eq!(cfg.palette_preset, PalettePreset::Cybersec);
        assert_eq!(cfg.shape, BackgroundShape::Aurora);
        assert_eq!(cfg.logo_language, LogoLanguage::En);
        assert_eq!(cfg.fps_mode, FpsMode::Fps30);
        assert!(!cfg.orb_enabled);

        let preview_cli = Cli::try_parse_from([
            "swirl-wallpaper",
            "--preview",
            "--shape",
            "spiral",
            "--size",
            "450x960",
            "--no-tray",
        ])
        .expect("preview flags should parse");
        assert!(preview_cli.preview);
        assert!(preview_cli.no_tray);
        assert_eq!(parse_size(&preview_cli.size), Ok((450, 960)));
        let mut preview_cfg = CoreConfig::default();
        apply_run_overrides(&mut preview_cfg, &preview_cli)
            .expect("apply_run_overrides should succeed");
        assert_eq!(preview_cfg.shape, BackgroundShape::Spiral);
    }
}
