use serde::{Deserialize, Serialize};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use swirl_core::config::{parse_hex_color, ConfigError, CoreConfig};

static SAVE_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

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

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LinuxConfig {
    #[serde(flatten)]
    pub core: CoreConfig,
    pub backend: BackendChoice,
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

impl LinuxConfig {
    pub fn from_toml_str(s: &str) -> Result<(LinuxConfig, Vec<String>), ConfigError> {
        let mut cfg: LinuxConfig =
            toml::from_str(s).map_err(|e| ConfigError::Parse(e.to_string()))?;

        parse_hex_color(&cfg.core.color_from, "color_from")?;
        parse_hex_color(&cfg.core.color_to, "color_to")?;

        let warnings = cfg.core.clamp_and_warn();
        Ok((cfg, warnings))
    }

    /// Serializes this configuration into clean, deterministic TOML with all 16 shared keys
    /// followed by top-level `backend = "..."`.
    pub fn to_toml_string(&self) -> String {
        format!(
            "{}backend = \"{}\"\n",
            self.core.to_toml_string(),
            self.backend.as_str()
        )
    }

    /// Atomically writes this full Linux configuration (including `backend`) to `path`.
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
        self.core.clamp_and_warn()
    }

    /// Reloads config from `path`, preserving `current` if the file is unreadable or malformed.
    pub fn reload_or_keep(current: &LinuxConfig, path: &Path) -> (LinuxConfig, Option<String>) {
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
    pub fn load_or_default(path: &Path) -> (LinuxConfig, Vec<String>) {
        let contents = match fs::read_to_string(path) {
            Ok(c) => c,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                return (LinuxConfig::default(), Vec::new());
            }
            Err(err) => {
                return (
                    LinuxConfig::default(),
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
                LinuxConfig::default(),
                vec![format!(
                    "failed to parse config `{}`: {err}; using defaults",
                    path.display()
                )],
            ),
        }
    }

    /// Resolves `$XDG_CONFIG_HOME/swirl-wallpaper/config.toml` or `~/.config/swirl-wallpaper/config.toml`.
    pub fn default_config_path() -> Option<PathBuf> {
        default_config_path()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use swirl_core::config::{
        BackgroundShape, FpsMode, LogoBrandSetting, LogoLanguage, LogoLayout, LogoPosition,
        PalettePreset, DEFAULT_LOGO_OPACITY, DEFAULT_LOGO_SCALE, DEFAULT_SPEED, MAX_LOGO_OPACITY,
        MAX_MAX_DIM, MIN_LOGO_SCALE, MIN_PIXEL_SIZE, MIN_SPEED,
    };
    use tempfile::TempDir;

    #[test]
    fn test_legacy_linux_config_toml_deserializes_identically() {
        let example = include_str!("../config.example.toml")
            .replace("palette_preset = \"knpimi\"", "palette_preset = \"cybersec\"")
            .replace("backend = \"auto\"", "backend = \"x11\"");
        let (cfg, warnings) =
            LinuxConfig::from_toml_str(&example).expect("legacy config.example.toml should parse");
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
        assert_eq!(cfg.backend, BackendChoice::X11);
        assert_eq!(cfg.core.palette_preset, PalettePreset::Cybersec);

        let serialized = cfg.to_toml_string();
        assert!(
            serialized.lines().any(|l| l == "backend = \"x11\""),
            "serialized TOML must contain top-level `backend = \"x11\"`:\n{serialized}"
        );
        let (round_tripped, rt_warnings) =
            LinuxConfig::from_toml_str(&serialized).expect("round-trip TOML should parse");
        assert!(rt_warnings.is_empty(), "unexpected warnings: {rt_warnings:?}");
        assert_eq!(round_tripped, cfg);
    }

    #[test]
    fn test_example_config_matches_defaults() {
        let example = include_str!("../config.example.toml");
        let (cfg, warnings) =
            LinuxConfig::from_toml_str(example).expect("example TOML should parse");
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
        assert_eq!(cfg, LinuxConfig::default());
    }

    #[test]
    fn test_to_toml_string_emits_exact_17_keys_and_round_trips() {
        let def = LinuxConfig::default();
        let def_toml = def.to_toml_string();
        assert_eq!(def_toml.lines().count(), 17, "expected 17 lines:\n{def_toml}");
        assert!(def_toml.contains("shape = \"swirl\"\n"));
        assert!(def_toml.contains("logo_scale = 0.38\n"));
        assert!(def_toml.contains("logo_opacity = 1.0\n"));
        assert!(def_toml.contains("speed = 1.0\n"));
        assert!(def_toml.ends_with("backend = \"auto\"\n"));
        let (parsed_def, def_warns) =
            LinuxConfig::from_toml_str(&def_toml).expect("default to_toml_string should parse");
        assert!(def_warns.is_empty());
        assert_eq!(parsed_def, def);

        let custom = LinuxConfig {
            core: CoreConfig {
                palette_preset: PalettePreset::Custom,
                shape: BackgroundShape::Aurora,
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
            },
            backend: BackendChoice::Wayland,
        };
        let custom_toml = custom.to_toml_string();
        assert_eq!(
            custom_toml.lines().count(),
            17,
            "expected 17 lines:\n{custom_toml}"
        );
        assert!(custom_toml.contains("shape = \"aurora\"\n"));
        let (parsed_custom, custom_warns) =
            LinuxConfig::from_toml_str(&custom_toml).expect("custom to_toml_string should parse");
        assert!(custom_warns.is_empty());
        assert_eq!(parsed_custom, custom);
    }

    #[test]
    fn test_invalid_hex_clamping_partial_and_reload_preserves_previous() {
        // Invalid hex strings must error cleanly
        for bad in ["#zzzzzz", "9f64a6", "#fff", "#9f64a6ff", ""] {
            let toml = format!("color_from = \"{bad}\"");
            let err = LinuxConfig::from_toml_str(&toml).expect_err("bad hex should error");
            assert!(matches!(
                err,
                ConfigError::InvalidColor {
                    field: "color_from",
                    ..
                }
            ));
        }

        // Partial TOML with out-of-range numeric values clamps with warnings
        let clamped_toml = r#"
            pixel_size = 0
            max_dim = 5000
            logo_scale = 0.01
            logo_opacity = 2.5
            speed = 0.05
        "#;
        let (cfg, warnings) =
            LinuxConfig::from_toml_str(clamped_toml).expect("should clamp cleanly");
        assert_eq!(cfg.core.pixel_size, MIN_PIXEL_SIZE);
        assert_eq!(cfg.core.max_dim, MAX_MAX_DIM);
        assert!((cfg.core.logo_scale - MIN_LOGO_SCALE).abs() < 1e-6);
        assert!((cfg.core.logo_opacity - MAX_LOGO_OPACITY).abs() < 1e-6);
        assert!((cfg.core.speed - MIN_SPEED).abs() < 1e-6);
        assert_eq!(cfg.backend, BackendChoice::Auto);
        assert_eq!(warnings.len(), 5);

        // Partial TOML setting only backend keeps core defaults
        let (only_backend, backend_warns) =
            LinuxConfig::from_toml_str("backend = \"x11\"\n").expect("backend-only TOML");
        assert!(backend_warns.is_empty());
        assert_eq!(only_backend.backend, BackendChoice::X11);
        assert_eq!(only_backend.core, CoreConfig::default());

        // Non-finite TOML floats do not poison config
        let non_finite_toml = r#"
            logo_scale = nan
            logo_opacity = inf
            speed = -inf
        "#;
        let (nf_cfg, nf_warnings) =
            LinuxConfig::from_toml_str(non_finite_toml).expect("sanitize non-finite floats");
        assert!((nf_cfg.core.logo_scale - DEFAULT_LOGO_SCALE).abs() < 1e-6);
        assert!((nf_cfg.core.logo_opacity - DEFAULT_LOGO_OPACITY).abs() < 1e-6);
        assert!((nf_cfg.core.speed - DEFAULT_SPEED).abs() < 1e-6);
        assert_eq!(nf_warnings.len(), 3);

        // reload_or_keep preserves previous valid config on malformed TOML
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join("config.toml");

        let previous = LinuxConfig {
            core: CoreConfig {
                palette_preset: PalettePreset::Cybersec,
                fps_mode: FpsMode::Fps30,
                ..Default::default()
            },
            backend: BackendChoice::Wayland,
        };

        fs::write(&path, "palette_preset = \"webdev\"\npixel_size = [broken").expect("write");
        let (kept, warn) = LinuxConfig::reload_or_keep(&previous, &path);
        assert_eq!(kept, previous);
        assert!(warn.is_some());

        fs::write(&path, "color_from = \"#zzzzzz\"\n").expect("write");
        let (kept_hex, warn_hex) = LinuxConfig::reload_or_keep(&previous, &path);
        assert_eq!(kept_hex, previous);
        assert!(warn_hex.is_some());

        fs::write(
            &path,
            "palette_preset = \"data_ai\"\nfps_mode = 60\nbackend = \"x11\"\n",
        )
        .expect("write");
        let (updated, warn_ok) = LinuxConfig::reload_or_keep(&previous, &path);
        assert_eq!(updated.core.palette_preset, PalettePreset::DataAi);
        assert_eq!(updated.core.fps_mode, FpsMode::Fps60);
        assert_eq!(updated.backend, BackendChoice::X11);
        assert!(warn_ok.is_none());

        let missing = dir.path().join("does_not_exist.toml");
        let (def_missing, def_warnings) = LinuxConfig::load_or_default(&missing);
        assert_eq!(def_missing, LinuxConfig::default());
        assert!(def_warnings.is_empty());

        fs::write(&path, "pixel_size = [broken").expect("write");
        let (def_broken, broken_warnings) = LinuxConfig::load_or_default(&path);
        assert_eq!(def_broken, LinuxConfig::default());
        assert_eq!(broken_warnings.len(), 1);
    }

    #[test]
    fn test_save_atomic_preserves_backend_and_leaves_no_temp_files() {
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join("nested").join("dir").join("config.toml");

        let cfg = LinuxConfig {
            core: CoreConfig {
                palette_preset: PalettePreset::Webdev,
                logo_language: LogoLanguage::En,
                pixel_size: 6,
                ..Default::default()
            },
            backend: BackendChoice::X11,
        };
        cfg.save_atomic(&path).expect("save_atomic initial");
        assert!(path.exists());

        let (loaded, warns) = LinuxConfig::load_or_default(&path);
        assert!(warns.is_empty());
        assert_eq!(loaded, cfg);

        let entries: Vec<_> = fs::read_dir(path.parent().expect("parent"))
            .expect("read_dir")
            .map(|e| e.expect("entry").file_name())
            .collect();
        assert_eq!(entries.len(), 1, "no stray temp files allowed: {entries:?}");
        assert_eq!(entries[0], "config.toml");
    }
}
