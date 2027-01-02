#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::process::ExitCode;

#[cfg(windows)]
mod app {
    use clap::Parser;
    use std::fs;
    use std::io;
    use std::path::PathBuf;
    use swirl_core::config::CoreConfig;
    use swirl_desktop_ui::{run_settings_window, PlatformExtra, SingleInstanceGuard};
    use swirl_windows::cli::{
        apply_run_overrides, apply_set_args, parse_size, resolve_default_config_path, Cli,
        Commands, SetArgs, SettingsArgs, ShowArgs,
    };
    use swirl_windows::{ipc, preview, startup, win32_host};
    use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};

    fn should_attach_console() -> bool {
        let args: Vec<String> = std::env::args().skip(1).collect();
        args.iter().any(|arg| {
            matches!(
                arg.as_str(),
                "set" | "show" | "--help" | "-h" | "--version" | "-V"
            )
        })
    }

    fn load_effective_config(explicit_path: Option<PathBuf>) -> (Option<PathBuf>, CoreConfig) {
        match explicit_path {
            Some(path) => {
                if !path.exists() {
                    eprintln!(
                        "swirl-wallpaper: warning: config file `{}` not found; using defaults",
                        path.display()
                    );
                    (Some(path), CoreConfig::default())
                } else {
                    let (cfg, warnings) = CoreConfig::load_or_default(&path);
                    for w in warnings {
                        eprintln!("swirl-wallpaper: warning: {w}");
                    }
                    (Some(path), cfg)
                }
            }
            None => match resolve_default_config_path() {
                Some(path) => {
                    let (cfg, warnings) = CoreConfig::load_or_default(&path);
                    for w in warnings {
                        eprintln!("swirl-wallpaper: warning: {w}");
                    }
                    (Some(path), cfg)
                }
                None => (None, CoreConfig::default()),
            },
        }
    }

    fn run_set(args: SetArgs, fallback_config: Option<PathBuf>) -> Result<(), String> {
        let config_path = args
            .config
            .clone()
            .or(fallback_config)
            .or_else(resolve_default_config_path)
            .ok_or_else(|| "could not determine config path (set --config or APPDATA)".to_string())?;

        let mut config = if args.reset {
            CoreConfig::default()
        } else {
            match fs::read_to_string(&config_path) {
                Ok(contents) => {
                    let (cfg, warnings) = CoreConfig::from_toml_str(&contents).map_err(|err| {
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
                Err(err) if err.kind() == io::ErrorKind::NotFound => CoreConfig::default(),
                Err(err) => {
                    return Err(format!(
                        "failed to read config `{}`: {err}",
                        config_path.display()
                    ));
                }
            }
        };

        apply_set_args(&mut config, &args)?;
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
        } else if ipc::notify_reload() {
            println!(
                "Saved config to {}; notified running swirl-wallpaper.",
                config_path.display()
            );
        } else {
            println!(
                "Saved config to {}; swirl-wallpaper is not running.",
                config_path.display()
            );
        }
        Ok(())
    }

    fn run_show(args: ShowArgs, fallback_config: Option<PathBuf>) -> Result<(), String> {
        let (_, config) = load_effective_config(args.config.or(fallback_config));
        print!("{}", config.to_toml_string());
        Ok(())
    }

    fn run_settings(args: SettingsArgs, fallback_config: Option<PathBuf>) -> Result<(), String> {
        let _guard = match SingleInstanceGuard::acquire(ipc::SETTINGS_LOCK_NAME)? {
            Some(guard) => guard,
            None => return Ok(()),
        };

        let (config_path, config) = load_effective_config(args.config.or(fallback_config));
        let save_path = config_path
            .or_else(resolve_default_config_path)
            .ok_or_else(|| "could not determine config path (set --config or APPDATA)".to_string())?;

        let extra = PlatformExtra::Windows {
            start_with_windows: startup::is_enabled(),
        };

        run_settings_window(
            "Swirl Wallpaper Settings",
            config,
            extra,
            move |core: &CoreConfig, extra: &PlatformExtra| -> Result<(), String> {
                core.save_atomic(&save_path).map_err(|err| {
                    format!("failed to save config `{}`: {err}", save_path.display())
                })?;
                if let PlatformExtra::Windows { start_with_windows } = extra {
                    if *start_with_windows != startup::is_enabled() {
                        startup::set_enabled(*start_with_windows)?;
                    }
                }
                let _ = ipc::notify_reload();
                Ok(())
            },
        )
    }

    pub fn run() -> Result<(), String> {
        if should_attach_console() {
            // SAFETY: Best-effort attach to parent terminal for CLI output under GUI subsystem.
            unsafe {
                let _ = AttachConsole(ATTACH_PARENT_PROCESS);
            }
        }

        let cli = Cli::parse();
        if let Some(cmd) = cli.command {
            return match cmd {
                Commands::Set(args) => run_set(args, cli.config),
                Commands::Show(args) => run_show(args, cli.config),
                Commands::Settings(args) => run_settings(args, cli.config),
            };
        }

        let (width, height) = parse_size(&cli.size)?;
        let (config_path, mut config) = load_effective_config(cli.config.clone());
        apply_run_overrides(&mut config, &cli)?;
        for warn in config.clamp_and_warn() {
            eprintln!("swirl-wallpaper: warning: {warn}");
        }

        if cli.preview {
            return preview::run_preview(config, width, height);
        }

        win32_host::run_wallpaper(config_path, config, cli.no_tray)
    }
}

fn main() -> ExitCode {
    #[cfg(windows)]
    {
        if let Err(err) = app::run() {
            eprintln!("swirl-wallpaper: error: {err}");
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        }
    }
    #[cfg(not(windows))]
    {
        eprintln!("swirl-wallpaper-win is only supported on Windows targets.");
        ExitCode::FAILURE
    }
}
