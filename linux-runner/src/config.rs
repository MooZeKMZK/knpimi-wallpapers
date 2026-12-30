use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::env;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static SAVE_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub const DEFAULT_COLOR_FROM: &str = "#9f64a6";
pub const DEFAULT_COLOR_TO: &str = "#2e64ae";

pub const MIN_PIXEL_SIZE: u32 = 1;
pub const MAX_PIXEL_SIZE: u32 = 12;
pub const DEFAULT_PIXEL_SIZE: u32 = 4;

pub const MIN_MAX_DIM: u32 = 160;
pub const MAX_MAX_DIM: u32 = 1080;
pub const DEFAULT_MAX_DIM: u32 = 640;

pub const MIN_LOGO_SCALE: f32 = 0.15;
pub const MAX_LOGO_SCALE: f32 = 0.75;
pub const DEFAULT_LOGO_SCALE: f32 = 0.38;

pub const MIN_LOGO_OPACITY: f32 = 0.1;
pub const MAX_LOGO_OPACITY: f32 = 1.0;
pub const DEFAULT_LOGO_OPACITY: f32 = 1.0;

pub const MIN_SPEED: f32 = 0.25;
pub const MAX_SPEED: f32 = 2.0;
pub const DEFAULT_SPEED: f32 = 1.0;

const RGB_KNPIMI_FROM: [f32; 3] = [159.0 / 255.0, 100.0 / 255.0, 166.0 / 255.0];
const RGB_KNPIMI_TO: [f32; 3] = [46.0 / 255.0, 100.0 / 255.0, 174.0 / 255.0];

const RGB_WEBDEV_FROM: [f32; 3] = [46.0 / 255.0, 100.0 / 255.0, 174.0 / 255.0];
const RGB_WEBDEV_TO: [f32; 3] = [16.0 / 255.0, 42.0 / 255.0, 76.0 / 255.0];

const RGB_DATA_AI_FROM: [f32; 3] = [159.0 / 255.0, 100.0 / 255.0, 166.0 / 255.0];
const RGB_DATA_AI_TO: [f32; 3] = [43.0 / 255.0, 24.0 / 255.0, 48.0 / 255.0];

const RGB_CYBERSEC_FROM: [f32; 3] = [46.0 / 255.0, 133.0 / 255.0, 85.0 / 255.0];
const RGB_CYBERSEC_TO: [f32; 3] = [11.0 / 255.0, 36.0 / 255.0, 24.0 / 255.0];

const RGB_OLED_DARK_FROM: [f32; 3] = [92.0 / 255.0, 58.0 / 255.0, 102.0 / 255.0];
const RGB_OLED_DARK_TO: [f32; 3] = [0.0, 0.0, 0.0];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    Parse(String),
    InvalidColor { field: &'static str, value: String },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::Parse(msg) => write!(f, "failed to parse config TOML: {msg}"),
            ConfigError::InvalidColor { field, value } => {
                write!(
                    f,
                    "invalid hex color for `{field}`: `{value}` (expected #rrggbb)"
                )
            }
        }
    }
}

impl std::error::Error for ConfigError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PalettePreset {
    #[default]
    #[serde(alias = "KNPiMI", alias = "KNPIMI")]
    Knpimi,
    #[serde(alias = "WebDev", alias = "WEBDEV")]
    Webdev,
    #[serde(alias = "Data&AI", alias = "data-ai", alias = "DATA&AI")]
    DataAi,
    #[serde(alias = "CyberSec", alias = "CYBERSEC")]
    Cybersec,
    #[serde(alias = "OLED Dark", alias = "oled-dark", alias = "OLED_DARK")]
    OledDark,
    #[serde(alias = "Custom", alias = "CUSTOM")]
    Custom,
}

impl PalettePreset {
    pub fn as_str(self) -> &'static str {
        match self {
            PalettePreset::Knpimi => "knpimi",
            PalettePreset::Webdev => "webdev",
            PalettePreset::DataAi => "data_ai",
            PalettePreset::Cybersec => "cybersec",
            PalettePreset::OledDark => "oled_dark",
            PalettePreset::Custom => "custom",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundShape {
    #[default]
    #[serde(alias = "Swirl", alias = "SWIRL", alias = "conic", alias = "Conic")]
    Swirl,
    #[serde(alias = "Spiral", alias = "SPIRAL")]
    Spiral,
    #[serde(alias = "Warped", alias = "WARPED")]
    Warped,
    #[serde(alias = "Moire", alias = "MOIRE")]
    Moire,
    #[serde(alias = "Metaballs", alias = "METABALLS")]
    Metaballs,
    #[serde(alias = "Aurora", alias = "AURORA")]
    Aurora,
}

impl BackgroundShape {
    pub fn as_str(self) -> &'static str {
        match self {
            BackgroundShape::Swirl => "swirl",
            BackgroundShape::Spiral => "spiral",
            BackgroundShape::Warped => "warped",
            BackgroundShape::Moire => "moire",
            BackgroundShape::Metaballs => "metaballs",
            BackgroundShape::Aurora => "aurora",
        }
    }

    /// Maps background shape to shader uniform `u_shape` (`0..=5`).
    pub fn as_uniform(self) -> i32 {
        match self {
            BackgroundShape::Swirl => 0,
            BackgroundShape::Spiral => 1,
            BackgroundShape::Warped => 2,
            BackgroundShape::Moire => 3,
            BackgroundShape::Metaballs => 4,
            BackgroundShape::Aurora => 5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogoBrandSetting {
    #[default]
    #[serde(alias = "Auto", alias = "AUTO")]
    Auto,
    #[serde(alias = "KNPiMI", alias = "KNPIMI")]
    Knpimi,
    #[serde(alias = "WebDev", alias = "WEBDEV")]
    Webdev,
    #[serde(alias = "Data&AI", alias = "data-ai", alias = "DATA&AI")]
    DataAi,
    #[serde(alias = "CyberSec", alias = "CYBERSEC")]
    Cybersec,
    #[serde(alias = "None", alias = "NONE")]
    None,
}

impl LogoBrandSetting {
    pub fn as_str(self) -> &'static str {
        match self {
            LogoBrandSetting::Auto => "auto",
            LogoBrandSetting::Knpimi => "knpimi",
            LogoBrandSetting::Webdev => "webdev",
            LogoBrandSetting::DataAi => "data_ai",
            LogoBrandSetting::Cybersec => "cybersec",
            LogoBrandSetting::None => "none",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedBrand {
    Knpimi,
    Webdev,
    DataAi,
    Cybersec,
}

impl ResolvedBrand {
    /// Deterministic brand index matching `shaders/atlas_layout.json` (`0..=3`).
    pub fn index(self) -> i32 {
        match self {
            ResolvedBrand::Knpimi => 0,
            ResolvedBrand::Webdev => 1,
            ResolvedBrand::DataAi => 2,
            ResolvedBrand::Cybersec => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogoLanguage {
    #[default]
    #[serde(alias = "PL")]
    Pl,
    #[serde(alias = "EN")]
    En,
}

impl LogoLanguage {
    pub fn as_str(self) -> &'static str {
        match self {
            LogoLanguage::Pl => "pl",
            LogoLanguage::En => "en",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogoLayout {
    #[default]
    #[serde(alias = "Auto", alias = "AUTO")]
    Auto,
    #[serde(alias = "Horizontal", alias = "HORIZONTAL")]
    Horizontal,
    #[serde(alias = "Sygnet", alias = "SYGNET")]
    Sygnet,
}

impl LogoLayout {
    pub fn as_str(self) -> &'static str {
        match self {
            LogoLayout::Auto => "auto",
            LogoLayout::Horizontal => "horizontal",
            LogoLayout::Sygnet => "sygnet",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogoPosition {
    #[default]
    #[serde(alias = "Center", alias = "CENTER")]
    Center,
    #[serde(alias = "bottom-right", alias = "Bottom-Right", alias = "BottomRight")]
    BottomRight,
    #[serde(alias = "bottom-left", alias = "Bottom-Left", alias = "BottomLeft")]
    BottomLeft,
    #[serde(alias = "top-right", alias = "Top-Right", alias = "TopRight")]
    TopRight,
    #[serde(alias = "top-left", alias = "Top-Left", alias = "TopLeft")]
    TopLeft,
}

impl LogoPosition {
    pub fn as_str(self) -> &'static str {
        match self {
            LogoPosition::Center => "center",
            LogoPosition::BottomRight => "bottom_right",
            LogoPosition::BottomLeft => "bottom_left",
            LogoPosition::TopRight => "top_right",
            LogoPosition::TopLeft => "top_left",
        }
    }

    /// Maps position to shader uniform `u_logo_position` (`0..=4`).
    pub fn as_uniform(&self) -> i32 {
        match self {
            LogoPosition::Center => 0,
            LogoPosition::BottomRight => 1,
            LogoPosition::BottomLeft => 2,
            LogoPosition::TopRight => 3,
            LogoPosition::TopLeft => 4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FpsMode {
    #[default]
    Auto,
    Fps15,
    Fps30,
    Fps60,
}

impl FpsMode {
    pub fn as_str(self) -> &'static str {
        match self {
            FpsMode::Auto => "auto",
            FpsMode::Fps15 => "15",
            FpsMode::Fps30 => "30",
            FpsMode::Fps60 => "60",
        }
    }
}

impl Serialize for FpsMode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for FpsMode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct FpsModeVisitor;

        impl<'de> Visitor<'de> for FpsModeVisitor {
            type Value = FpsMode;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("one of \"auto\", \"15\", \"30\", \"60\", or integer 15/30/60")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                match value.trim().to_ascii_lowercase().as_str() {
                    "auto" => Ok(FpsMode::Auto),
                    "15" => Ok(FpsMode::Fps15),
                    "30" => Ok(FpsMode::Fps30),
                    "60" => Ok(FpsMode::Fps60),
                    _ => Err(E::invalid_value(de::Unexpected::Str(value), &self)),
                }
            }

            fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
                match value {
                    15 => Ok(FpsMode::Fps15),
                    30 => Ok(FpsMode::Fps30),
                    60 => Ok(FpsMode::Fps60),
                    _ => Err(E::invalid_value(de::Unexpected::Signed(value), &self)),
                }
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
                match value {
                    15 => Ok(FpsMode::Fps15),
                    30 => Ok(FpsMode::Fps30),
                    60 => Ok(FpsMode::Fps60),
                    _ => Err(E::invalid_value(de::Unexpected::Unsigned(value), &self)),
                }
            }
        }

        deserializer.deserialize_any(FpsModeVisitor)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackendChoice {
    #[default]
    #[serde(alias = "Auto", alias = "AUTO")]
    Auto,
    #[serde(alias = "Wayland", alias = "WAYLAND")]
    Wayland,
    #[serde(alias = "X11")]
    X11,
}

impl BackendChoice {
    pub fn as_str(self) -> &'static str {
        match self {
            BackendChoice::Auto => "auto",
            BackendChoice::Wayland => "wayland",
            BackendChoice::X11 => "x11",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub palette_preset: PalettePreset,
    pub shape: BackgroundShape,
    pub color_from: String,
    pub color_to: String,
    pub logo_brand: LogoBrandSetting,
    pub logo_language: LogoLanguage,
    pub logo_layout: LogoLayout,
    pub logo_position: LogoPosition,
    pub logo_scale: f32,
    pub logo_opacity: f32,
    pub logo_pixelated: bool,
    pub pixel_size: u32,
    pub max_dim: u32,
    pub orb_enabled: bool,
    pub speed: f32,
    pub fps_mode: FpsMode,
    pub backend: BackendChoice,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            palette_preset: PalettePreset::Knpimi,
            shape: BackgroundShape::Swirl,
            color_from: DEFAULT_COLOR_FROM.to_string(),
            color_to: DEFAULT_COLOR_TO.to_string(),
            logo_brand: LogoBrandSetting::Auto,
            logo_language: LogoLanguage::Pl,
            logo_layout: LogoLayout::Auto,
            logo_position: LogoPosition::Center,
            logo_scale: DEFAULT_LOGO_SCALE,
            logo_opacity: DEFAULT_LOGO_OPACITY,
            logo_pixelated: false,
            pixel_size: DEFAULT_PIXEL_SIZE,
            max_dim: DEFAULT_MAX_DIM,
            orb_enabled: true,
            speed: DEFAULT_SPEED,
            fps_mode: FpsMode::Auto,
            backend: BackendChoice::Auto,
        }
    }
}

/// Validates and parses an `#rrggbb` hex color string into normalized `[0.0..=1.0]` RGB.
pub fn parse_hex_color(s: &str, field: &'static str) -> Result<[f32; 3], ConfigError> {
    let bytes = s.as_bytes();
    if bytes.len() != 7
        || bytes[0] != b'#'
        || !bytes[1..].iter().all(|b| b.is_ascii_hexdigit())
    {
        return Err(ConfigError::InvalidColor {
            field,
            value: s.to_string(),
        });
    }

    let r = u8::from_str_radix(&s[1..3], 16).map_err(|_| ConfigError::InvalidColor {
        field,
        value: s.to_string(),
    })?;
    let g = u8::from_str_radix(&s[3..5], 16).map_err(|_| ConfigError::InvalidColor {
        field,
        value: s.to_string(),
    })?;
    let b = u8::from_str_radix(&s[5..7], 16).map_err(|_| ConfigError::InvalidColor {
        field,
        value: s.to_string(),
    })?;

    Ok([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0])
}

fn clamp_f32_with_warning(
    val: &mut f32,
    min: f32,
    max: f32,
    default: f32,
    field: &str,
    warnings: &mut Vec<String>,
) {
    if !val.is_finite() {
        let orig = *val;
        *val = default;
        warnings.push(format!(
            "`{field}` value {orig} is non-finite; reset to default {default}"
        ));
    } else if *val < min || *val > max {
        let orig = *val;
        *val = orig.clamp(min, max);
        warnings.push(format!(
            "`{field}` value {orig} out of range [{min}, {max}]; clamped to {}",
            *val
        ));
    }
}

fn clamp_u32_with_warning(
    val: &mut u32,
    min: u32,
    max: u32,
    field: &str,
    warnings: &mut Vec<String>,
) {
    if *val < min || *val > max {
        let orig = *val;
        *val = orig.clamp(min, max);
        warnings.push(format!(
            "`{field}` value {orig} out of range [{min}, {max}]; clamped to {}",
            *val
        ));
    }
}

fn format_toml_f32(v: f32) -> String {
    if v.is_nan() {
        return "nan".to_string();
    }
    if v.is_infinite() {
        return if v.is_sign_positive() {
            "inf".to_string()
        } else {
            "-inf".to_string()
        };
    }
    let s = format!("{v}");
    if s.contains('.') || s.contains('e') || s.contains('E') {
        s
    } else {
        format!("{s}.0")
    }
}

fn create_unique_temp_file(parent: &Path, file_name: &str) -> io::Result<(fs::File, PathBuf)> {
    let pid = std::process::id();
    for _ in 0..100 {
        let seq = SAVE_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp_path = parent.join(format!(".{file_name}.tmp.{pid}.{seq}"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)
        {
            Ok(file) => return Ok((file, tmp_path)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "failed to create unique temporary config file",
    ))
}

impl Config {
    pub fn from_toml_str(s: &str) -> Result<(Config, Vec<String>), ConfigError> {
        let mut cfg: Config =
            toml::from_str(s).map_err(|e| ConfigError::Parse(e.to_string()))?;

        parse_hex_color(&cfg.color_from, "color_from")?;
        parse_hex_color(&cfg.color_to, "color_to")?;

        let warnings = cfg.clamp_and_warn();
        Ok((cfg, warnings))
    }

    /// Serializes this configuration into clean, deterministic TOML that round-trips cleanly.
    pub fn to_toml_string(&self) -> String {
        let color_from = toml::Value::String(self.color_from.clone()).to_string();
        let color_to = toml::Value::String(self.color_to.clone()).to_string();
        format!(
            concat!(
                "palette_preset = \"{}\"\n",
                "shape = \"{}\"\n",
                "color_from = {}\n",
                "color_to = {}\n",
                "logo_brand = \"{}\"\n",
                "logo_language = \"{}\"\n",
                "logo_layout = \"{}\"\n",
                "logo_position = \"{}\"\n",
                "logo_scale = {}\n",
                "logo_opacity = {}\n",
                "logo_pixelated = {}\n",
                "pixel_size = {}\n",
                "max_dim = {}\n",
                "orb_enabled = {}\n",
                "speed = {}\n",
                "fps_mode = \"{}\"\n",
                "backend = \"{}\"\n",
            ),
            self.palette_preset.as_str(),
            self.shape.as_str(),
            color_from,
            color_to,
            self.logo_brand.as_str(),
            self.logo_language.as_str(),
            self.logo_layout.as_str(),
            self.logo_position.as_str(),
            format_toml_f32(self.logo_scale),
            format_toml_f32(self.logo_opacity),
            self.logo_pixelated,
            self.pixel_size,
            self.max_dim,
            self.orb_enabled,
            format_toml_f32(self.speed),
            self.fps_mode.as_str(),
            self.backend.as_str(),
        )
    }

    /// Atomically writes this configuration to `path`: creates parent directories, writes to a
    /// unique temp file in the same directory, fsyncs, and atomically renames into place so a
    /// running daemon never observes a partially written file.
    pub fn save_atomic(&self, path: &Path) -> io::Result<()> {
        let parent = match path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        fs::create_dir_all(parent)?;

        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("config.toml");
        let existing_perms = fs::metadata(path).ok().map(|m| m.permissions());
        let (mut file, tmp_path) = create_unique_temp_file(parent, file_name)?;

        let toml_text = self.to_toml_string();
        let write_res = (|| -> io::Result<()> {
            if let Some(perms) = existing_perms {
                let _ = fs::set_permissions(&tmp_path, perms);
            }
            file.write_all(toml_text.as_bytes())?;
            file.sync_all()?;
            Ok(())
        })();
        drop(file);

        if let Err(err) = write_res {
            let _ = fs::remove_file(&tmp_path);
            return Err(err);
        }

        if let Err(err) = fs::rename(&tmp_path, path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(err);
        }

        if let Ok(dir) = fs::File::open(parent) {
            let _ = dir.sync_all();
        }
        Ok(())
    }

    /// Clamps numeric fields to valid ranges and returns human-readable warnings.
    pub fn clamp_and_warn(&mut self) -> Vec<String> {
        let mut warnings = Vec::new();
        clamp_u32_with_warning(
            &mut self.pixel_size,
            MIN_PIXEL_SIZE,
            MAX_PIXEL_SIZE,
            "pixel_size",
            &mut warnings,
        );
        clamp_u32_with_warning(
            &mut self.max_dim,
            MIN_MAX_DIM,
            MAX_MAX_DIM,
            "max_dim",
            &mut warnings,
        );
        clamp_f32_with_warning(
            &mut self.logo_scale,
            MIN_LOGO_SCALE,
            MAX_LOGO_SCALE,
            DEFAULT_LOGO_SCALE,
            "logo_scale",
            &mut warnings,
        );
        clamp_f32_with_warning(
            &mut self.logo_opacity,
            MIN_LOGO_OPACITY,
            MAX_LOGO_OPACITY,
            DEFAULT_LOGO_OPACITY,
            "logo_opacity",
            &mut warnings,
        );
        clamp_f32_with_warning(
            &mut self.speed,
            MIN_SPEED,
            MAX_SPEED,
            DEFAULT_SPEED,
            "speed",
            &mut warnings,
        );
        warnings
    }

    /// Reloads config from `path`, preserving `current` if the file is unreadable or malformed.
    pub fn reload_or_keep(current: &Config, path: &Path) -> (Config, Option<String>) {
        let contents = match fs::read_to_string(path) {
            Ok(c) => c,
            Err(err) => {
                return (
                    current.clone(),
                    Some(format!(
                        "failed to read config `{}`: {err}; keeping previous config",
                        path.display()
                    )),
                );
            }
        };

        match Self::from_toml_str(&contents) {
            Ok((cfg, warnings)) => {
                let warn = if warnings.is_empty() {
                    None
                } else {
                    Some(warnings.join("; "))
                };
                (cfg, warn)
            }
            Err(err) => (
                current.clone(),
                Some(format!(
                    "failed to load config `{}`: {err}; keeping previous config",
                    path.display()
                )),
            ),
        }
    }

    /// Loads config for startup: missing file silently yields defaults, while malformed files
    /// fall back to defaults with clear warnings.
    pub fn load_or_default(path: &Path) -> (Config, Vec<String>) {
        let contents = match fs::read_to_string(path) {
            Ok(c) => c,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                return (Config::default(), Vec::new());
            }
            Err(err) => {
                return (
                    Config::default(),
                    vec![format!(
                        "failed to read config `{}`: {err}; using defaults",
                        path.display()
                    )],
                );
            }
        };

        match Self::from_toml_str(&contents) {
            Ok((cfg, warnings)) => (cfg, warnings),
            Err(err) => (
                Config::default(),
                vec![format!(
                    "failed to parse config `{}`: {err}; using defaults",
                    path.display()
                )],
            ),
        }
    }

    /// Resolves `$XDG_CONFIG_HOME/swirl-wallpaper/config.toml` or `~/.config/swirl-wallpaper/config.toml`.
    pub fn default_config_path() -> Option<PathBuf> {
        if let Some(xdg) = env::var_os("XDG_CONFIG_HOME") {
            if !xdg.is_empty() {
                return Some(PathBuf::from(xdg).join("swirl-wallpaper").join("config.toml"));
            }
        }
        env::var_os("HOME").filter(|h| !h.is_empty()).map(|home| {
            PathBuf::from(home)
                .join(".config")
                .join("swirl-wallpaper")
                .join("config.toml")
        })
    }

    /// Returns `(color_from_rgb, color_to_rgb)` in normalized `0.0..=1.0` sRGB.
    pub fn resolve_colors(&self) -> ([f32; 3], [f32; 3]) {
        match self.palette_preset {
            PalettePreset::Knpimi => (RGB_KNPIMI_FROM, RGB_KNPIMI_TO),
            PalettePreset::Webdev => (RGB_WEBDEV_FROM, RGB_WEBDEV_TO),
            PalettePreset::DataAi => (RGB_DATA_AI_FROM, RGB_DATA_AI_TO),
            PalettePreset::Cybersec => (RGB_CYBERSEC_FROM, RGB_CYBERSEC_TO),
            PalettePreset::OledDark => (RGB_OLED_DARK_FROM, RGB_OLED_DARK_TO),
            PalettePreset::Custom => {
                let from =
                    parse_hex_color(&self.color_from, "color_from").unwrap_or(RGB_KNPIMI_FROM);
                let to = parse_hex_color(&self.color_to, "color_to").unwrap_or(RGB_KNPIMI_TO);
                (from, to)
            }
        }
    }

    /// Resolves effective club brand, pairing `Auto` with section presets and falling back
    /// to `KNPiMI` on `OLED Dark` and `Custom`.
    pub fn resolve_brand(&self) -> Option<ResolvedBrand> {
        match self.logo_brand {
            LogoBrandSetting::Auto => match self.palette_preset {
                PalettePreset::Knpimi => Some(ResolvedBrand::Knpimi),
                PalettePreset::Webdev => Some(ResolvedBrand::Webdev),
                PalettePreset::DataAi => Some(ResolvedBrand::DataAi),
                PalettePreset::Cybersec => Some(ResolvedBrand::Cybersec),
                PalettePreset::OledDark | PalettePreset::Custom => Some(ResolvedBrand::Knpimi),
            },
            LogoBrandSetting::Knpimi => Some(ResolvedBrand::Knpimi),
            LogoBrandSetting::Webdev => Some(ResolvedBrand::Webdev),
            LogoBrandSetting::DataAi => Some(ResolvedBrand::DataAi),
            LogoBrandSetting::Cybersec => Some(ResolvedBrand::Cybersec),
            LogoBrandSetting::None => None,
        }
    }

    /// Resolves atlas slot index (`-1` when disabled or zero-sized output, `0..=3` sygnets,
    /// `4..=7` PL horizontal, `8..=11` EN horizontal). In `Auto` layout, `aspect >= 1.2`
    /// selects horizontal and `aspect < 1.2` selects sygnet.
    pub fn resolve_logo_slot(&self, width: u32, height: u32) -> i32 {
        if width == 0 || height == 0 {
            return -1;
        }
        let Some(brand) = self.resolve_brand() else {
            return -1;
        };

        let use_horizontal = match self.logo_layout {
            LogoLayout::Horizontal => true,
            LogoLayout::Sygnet => false,
            LogoLayout::Auto => u64::from(width) * 5 >= u64::from(height) * 6,
        };

        let brand_idx = brand.index();
        if !use_horizontal {
            brand_idx
        } else {
            match self.logo_language {
                LogoLanguage::Pl => 4 + brand_idx,
                LogoLanguage::En => 8 + brand_idx,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn assert_rgb_close(actual: [f32; 3], expected: [u8; 3]) {
        for i in 0..3 {
            let exp = expected[i] as f32 / 255.0;
            assert!(
                (actual[i] - exp).abs() < 1e-5,
                "channel {i}: actual={} expected={}",
                actual[i],
                exp
            );
        }
    }

    #[test]
    fn test_default_config_values() {
        let cfg = Config::default();
        assert_eq!(cfg.palette_preset, PalettePreset::Knpimi);
        assert_eq!(cfg.shape, BackgroundShape::Swirl);
        assert_eq!(cfg.color_from, "#9f64a6");
        assert_eq!(cfg.color_to, "#2e64ae");
        assert_eq!(cfg.logo_brand, LogoBrandSetting::Auto);
        assert_eq!(cfg.logo_language, LogoLanguage::Pl);
        assert_eq!(cfg.logo_layout, LogoLayout::Auto);
        assert_eq!(cfg.logo_position, LogoPosition::Center);
        assert!((cfg.logo_scale - 0.38).abs() < 1e-6);
        assert!((cfg.logo_opacity - 1.0).abs() < 1e-6);
        assert!(!cfg.logo_pixelated);
        assert_eq!(cfg.pixel_size, 4);
        assert_eq!(cfg.max_dim, 640);
        assert!(cfg.orb_enabled);
        assert!((cfg.speed - 1.0).abs() < 1e-6);
        assert_eq!(cfg.fps_mode, FpsMode::Auto);
        assert_eq!(cfg.backend, BackendChoice::Auto);

        let (from_rgb, to_rgb) = cfg.resolve_colors();
        assert_rgb_close(from_rgb, [0x9f, 0x64, 0xa6]);
        assert_rgb_close(to_rgb, [0x2e, 0x64, 0xae]);
    }

    #[test]
    fn test_all_preset_colors() {
        let cases = [
            (PalettePreset::Knpimi, [0x9f, 0x64, 0xa6], [0x2e, 0x64, 0xae]),
            (PalettePreset::Webdev, [0x2e, 0x64, 0xae], [0x10, 0x2a, 0x4c]),
            (PalettePreset::DataAi, [0x9f, 0x64, 0xa6], [0x2b, 0x18, 0x30]),
            (PalettePreset::Cybersec, [0x2e, 0x85, 0x55], [0x0b, 0x24, 0x18]),
            (PalettePreset::OledDark, [0x5c, 0x3a, 0x66], [0x00, 0x00, 0x00]),
        ];
        for (preset, exp_from, exp_to) in cases {
            let cfg = Config {
                palette_preset: preset,
                ..Default::default()
            };
            let (from_rgb, to_rgb) = cfg.resolve_colors();
            assert_rgb_close(from_rgb, exp_from);
            assert_rgb_close(to_rgb, exp_to);
        }

        let custom = Config {
            palette_preset: PalettePreset::Custom,
            color_from: "#112233".to_string(),
            color_to: "#aabbcc".to_string(),
            ..Default::default()
        };
        let (from_rgb, to_rgb) = custom.resolve_colors();
        assert_rgb_close(from_rgb, [0x11, 0x22, 0x33]);
        assert_rgb_close(to_rgb, [0xaa, 0xbb, 0xcc]);
    }

    #[test]
    fn test_auto_brand_matches_section_presets_and_falls_back_to_knpimi() {
        let auto_cases = [
            (PalettePreset::Knpimi, ResolvedBrand::Knpimi),
            (PalettePreset::Webdev, ResolvedBrand::Webdev),
            (PalettePreset::DataAi, ResolvedBrand::DataAi),
            (PalettePreset::Cybersec, ResolvedBrand::Cybersec),
            (PalettePreset::OledDark, ResolvedBrand::Knpimi),
            (PalettePreset::Custom, ResolvedBrand::Knpimi),
        ];
        for (preset, expected_brand) in auto_cases {
            let cfg = Config {
                palette_preset: preset,
                logo_brand: LogoBrandSetting::Auto,
                ..Default::default()
            };
            assert_eq!(cfg.resolve_brand(), Some(expected_brand));
        }

        // Explicit brand overrides preset cleanly
        let override_cfg = Config {
            palette_preset: PalettePreset::OledDark,
            logo_brand: LogoBrandSetting::Cybersec,
            ..Default::default()
        };
        assert_eq!(override_cfg.resolve_brand(), Some(ResolvedBrand::Cybersec));

        // Explicit None disables logo cleanly
        let none_cfg = Config {
            palette_preset: PalettePreset::Knpimi,
            logo_brand: LogoBrandSetting::None,
            ..Default::default()
        };
        assert_eq!(none_cfg.resolve_brand(), None);
        assert_eq!(none_cfg.resolve_logo_slot(1920, 1080), -1);
    }

    #[test]
    fn test_responsive_logo_slot_aspect_threshold() {
        let mut cfg = Config::default();

        // KNPiMI default: PL horizontal = 4, EN horizontal = 8, sygnet = 0
        assert_eq!(cfg.resolve_logo_slot(1920, 1080), 4);
        assert_eq!(cfg.resolve_logo_slot(1200, 1000), 4); // exact 1.20 -> horizontal
        assert_eq!(cfg.resolve_logo_slot(1199, 1000), 0); // 1.199 -> sygnet
        assert_eq!(cfg.resolve_logo_slot(1000, 1000), 0); // 1.00 -> sygnet
        assert_eq!(cfg.resolve_logo_slot(1080, 2400), 0); // 0.45 -> sygnet

        // Zero dimensions return -1 safely without division-by-zero (Review Focus #2)
        assert_eq!(cfg.resolve_logo_slot(0, 0), -1);
        assert_eq!(cfg.resolve_logo_slot(1920, 0), -1);
        assert_eq!(cfg.resolve_logo_slot(0, 1080), -1);

        // EN language selects slots 8..=11 on horizontal
        cfg.logo_language = LogoLanguage::En;
        assert_eq!(cfg.resolve_logo_slot(1920, 1080), 8);
        assert_eq!(cfg.resolve_logo_slot(1080, 2400), 0); // sygnet is language-neutral

        // Layout overrides ignore aspect ratio
        cfg.logo_layout = LogoLayout::Sygnet;
        assert_eq!(cfg.resolve_logo_slot(1920, 1080), 0);
        cfg.logo_layout = LogoLayout::Horizontal;
        assert_eq!(cfg.resolve_logo_slot(1080, 2400), 8);

        // Brand slot offsets across all 4 brands
        cfg.logo_layout = LogoLayout::Auto;
        let brands = [
            (LogoBrandSetting::Knpimi, 0),
            (LogoBrandSetting::Webdev, 1),
            (LogoBrandSetting::DataAi, 2),
            (LogoBrandSetting::Cybersec, 3),
        ];
        for (brand, idx) in brands {
            cfg.logo_brand = brand;
            cfg.logo_language = LogoLanguage::Pl;
            assert_eq!(cfg.resolve_logo_slot(1000, 1000), idx);
            assert_eq!(cfg.resolve_logo_slot(1920, 1080), 4 + idx);
            cfg.logo_language = LogoLanguage::En;
            assert_eq!(cfg.resolve_logo_slot(1920, 1080), 8 + idx);
        }
    }

    #[test]
    fn test_background_shape_parsing_uniforms_and_defaults() {
        let cases = [
            ("swirl", BackgroundShape::Swirl, 0),
            ("conic", BackgroundShape::Swirl, 0),
            ("Swirl", BackgroundShape::Swirl, 0),
            ("spiral", BackgroundShape::Spiral, 1),
            ("Spiral", BackgroundShape::Spiral, 1),
            ("warped", BackgroundShape::Warped, 2),
            ("Warped", BackgroundShape::Warped, 2),
            ("moire", BackgroundShape::Moire, 3),
            ("Moire", BackgroundShape::Moire, 3),
            ("metaballs", BackgroundShape::Metaballs, 4),
            ("Metaballs", BackgroundShape::Metaballs, 4),
            ("aurora", BackgroundShape::Aurora, 5),
            ("Aurora", BackgroundShape::Aurora, 5),
        ];
        for (raw, expected, uniform) in cases {
            let toml = format!("shape = \"{raw}\"");
            let (cfg, warnings) = Config::from_toml_str(&toml).expect("valid shape");
            assert!(warnings.is_empty(), "unexpected warnings for {raw}: {warnings:?}");
            assert_eq!(cfg.shape, expected);
            assert_eq!(cfg.shape.as_uniform(), uniform);
        }

        // Backwards compatibility: existing configs without `shape` default to Swirl.
        let (legacy, legacy_warns) =
            Config::from_toml_str("palette_preset = \"cybersec\"\n").expect("legacy config");
        assert!(legacy_warns.is_empty());
        assert_eq!(legacy.shape, BackgroundShape::Swirl);

        assert!(Config::from_toml_str("shape = \"unknown_shape\"").is_err());
    }

    #[test]
    fn test_logo_position_as_uniform() {
        assert_eq!(LogoPosition::Center.as_uniform(), 0);
        assert_eq!(LogoPosition::BottomRight.as_uniform(), 1);
        assert_eq!(LogoPosition::BottomLeft.as_uniform(), 2);
        assert_eq!(LogoPosition::TopRight.as_uniform(), 3);
        assert_eq!(LogoPosition::TopLeft.as_uniform(), 4);
    }

    #[test]
    fn test_invalid_hex_and_clamping_and_reload_preserves_previous() {
        // Invalid hex strings must error cleanly
        for bad in ["#zzzzzz", "9f64a6", "#fff", "#9f64a6ff", ""] {
            let toml = format!("color_from = \"{bad}\"");
            let err = Config::from_toml_str(&toml).expect_err("bad hex should error");
            assert!(matches!(
                err,
                ConfigError::InvalidColor {
                    field: "color_from",
                    ..
                }
            ));
        }
        let err_to =
            Config::from_toml_str("color_to = \"#12345g\"").expect_err("bad color_to should error");
        assert!(matches!(
            err_to,
            ConfigError::InvalidColor {
                field: "color_to",
                ..
            }
        ));

        // Out-of-range numeric values clamp with warnings (Review Focus #1)
        let clamped_toml = r#"
            pixel_size = 0
            max_dim = 5000
            logo_scale = 0.01
            logo_opacity = 2.5
            speed = 0.05
        "#;
        let (cfg, warnings) = Config::from_toml_str(clamped_toml).expect("should clamp cleanly");
        assert_eq!(cfg.pixel_size, MIN_PIXEL_SIZE);
        assert_eq!(cfg.max_dim, MAX_MAX_DIM);
        assert!((cfg.logo_scale - MIN_LOGO_SCALE).abs() < 1e-6);
        assert!((cfg.logo_opacity - MAX_LOGO_OPACITY).abs() < 1e-6);
        assert!((cfg.speed - MIN_SPEED).abs() < 1e-6);
        assert_eq!(warnings.len(), 5);

        // Non-finite TOML floats (nan / inf) do not poison config
        let non_finite_toml = r#"
            logo_scale = nan
            logo_opacity = inf
            speed = -inf
        "#;
        let (nf_cfg, nf_warnings) =
            Config::from_toml_str(non_finite_toml).expect("should sanitize non-finite floats");
        assert!((nf_cfg.logo_scale - DEFAULT_LOGO_SCALE).abs() < 1e-6);
        assert!((nf_cfg.logo_opacity - DEFAULT_LOGO_OPACITY).abs() < 1e-6);
        assert!((nf_cfg.speed - DEFAULT_SPEED).abs() < 1e-6);
        assert_eq!(nf_warnings.len(), 3);

        // reload_or_keep preserves previous valid config on malformed TOML (Review Focus #1)
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join("config.toml");

        let previous = Config {
            palette_preset: PalettePreset::Cybersec,
            fps_mode: FpsMode::Fps30,
            ..Default::default()
        };

        // 1) Half-written / broken TOML syntax -> keep previous
        fs::write(&path, "palette_preset = \"webdev\"\npixel_size = [broken").expect("write");
        let (kept, warn) = Config::reload_or_keep(&previous, &path);
        assert_eq!(kept, previous);
        assert!(warn.is_some());

        // 2) Invalid hex on reload -> keep previous
        fs::write(&path, "color_from = \"#zzzzzz\"\n").expect("write");
        let (kept_hex, warn_hex) = Config::reload_or_keep(&previous, &path);
        assert_eq!(kept_hex, previous);
        assert!(warn_hex.is_some());

        // 3) Valid TOML reload -> updates config cleanly
        fs::write(&path, "palette_preset = \"data_ai\"\nfps_mode = \"60\"\n").expect("write");
        let (updated, warn_ok) = Config::reload_or_keep(&previous, &path);
        assert_eq!(updated.palette_preset, PalettePreset::DataAi);
        assert_eq!(updated.fps_mode, FpsMode::Fps60);
        assert!(warn_ok.is_none());

        // 4) Missing file on SIGHUP -> keep previous
        let missing = dir.path().join("does_not_exist.toml");
        let (kept_missing, warn_missing) = Config::reload_or_keep(&updated, &missing);
        assert_eq!(kept_missing, updated);
        assert!(warn_missing.is_some());

        // 5) Startup load_or_default: missing file -> silent default; broken file -> default + warning
        let (def_missing, def_warnings) = Config::load_or_default(&missing);
        assert_eq!(def_missing, Config::default());
        assert!(def_warnings.is_empty());

        fs::write(&path, "pixel_size = [broken").expect("write");
        let (def_broken, broken_warnings) = Config::load_or_default(&path);
        assert_eq!(def_broken, Config::default());
        assert_eq!(broken_warnings.len(), 1);
    }

    #[test]
    fn test_fps_mode_parsing_strings_and_integers() {
        for (raw, expected) in [
            ("fps_mode = \"auto\"", FpsMode::Auto),
            ("fps_mode = \"15\"", FpsMode::Fps15),
            ("fps_mode = \"30\"", FpsMode::Fps30),
            ("fps_mode = \"60\"", FpsMode::Fps60),
            ("fps_mode = 15", FpsMode::Fps15),
            ("fps_mode = 30", FpsMode::Fps30),
            ("fps_mode = 60", FpsMode::Fps60),
        ] {
            let (cfg, warnings) = Config::from_toml_str(raw).expect("valid fps_mode");
            assert!(warnings.is_empty());
            assert_eq!(cfg.fps_mode, expected);
        }

        assert!(Config::from_toml_str("fps_mode = \"45\"").is_err());
        assert!(Config::from_toml_str("fps_mode = 120").is_err());
    }

    #[test]
    fn test_example_config_matches_defaults() {
        let example = include_str!("../config.example.toml");
        let (cfg, warnings) = Config::from_toml_str(example).expect("example TOML should parse");
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
        assert_eq!(cfg, Config::default());
    }

    #[test]
    fn test_to_toml_string_round_trip() {
        let def = Config::default();
        let def_toml = def.to_toml_string();
        assert!(
            def_toml.contains("logo_scale = 0.38\n"),
            "expected clean float formatting:\n{def_toml}"
        );
        assert!(
            def_toml.contains("logo_opacity = 1.0\n"),
            "expected clean float formatting:\n{def_toml}"
        );
        assert!(
            def_toml.contains("speed = 1.0\n"),
            "expected clean float formatting:\n{def_toml}"
        );
        let (parsed_def, def_warns) =
            Config::from_toml_str(&def_toml).expect("default to_toml_string should parse");
        assert!(def_warns.is_empty(), "unexpected warnings: {def_warns:?}");
        assert_eq!(parsed_def, def);

        let custom = Config {
            palette_preset: PalettePreset::Custom,
            shape: BackgroundShape::Metaballs,
            color_from: "#12ab34".to_string(),
            color_to: "#fedcba".to_string(),
            logo_brand: LogoBrandSetting::Cybersec,
            logo_language: LogoLanguage::En,
            logo_layout: LogoLayout::Sygnet,
            logo_position: LogoPosition::TopLeft,
            logo_scale: 0.55,
            logo_opacity: 0.75,
            logo_pixelated: true,
            pixel_size: 8,
            max_dim: 480,
            orb_enabled: false,
            speed: 1.5,
            fps_mode: FpsMode::Fps30,
            backend: BackendChoice::Wayland,
        };
        let custom_toml = custom.to_toml_string();
        let (parsed_custom, custom_warns) =
            Config::from_toml_str(&custom_toml).expect("custom to_toml_string should parse");
        assert!(
            custom_warns.is_empty(),
            "unexpected warnings: {custom_warns:?}"
        );
        assert_eq!(parsed_custom, custom);
    }

    #[test]
    fn test_save_atomic_creates_parents_and_leaves_no_temp_files() {
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join("nested").join("dir").join("config.toml");

        let first = Config {
            palette_preset: PalettePreset::Webdev,
            logo_language: LogoLanguage::En,
            pixel_size: 6,
            ..Default::default()
        };
        first.save_atomic(&path).expect("save_atomic initial");
        assert!(path.exists());

        let (loaded, warns) = Config::load_or_default(&path);
        assert!(warns.is_empty());
        assert_eq!(loaded, first);

        // Overwrite atomically and confirm no temporary files remain.
        let second = Config {
            palette_preset: PalettePreset::OledDark,
            orb_enabled: false,
            logo_pixelated: true,
            fps_mode: FpsMode::Fps60,
            ..Default::default()
        };
        second.save_atomic(&path).expect("save_atomic overwrite");
        let (loaded2, warns2) = Config::load_or_default(&path);
        assert!(warns2.is_empty());
        assert_eq!(loaded2, second);

        let entries: Vec<_> = fs::read_dir(path.parent().expect("parent"))
            .expect("read_dir")
            .map(|e| e.expect("entry").file_name())
            .collect();
        assert_eq!(entries.len(), 1, "no stray temp files allowed: {entries:?}");
        assert_eq!(entries[0], "config.toml");
    }
}
