use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use swirl_core::config::{
    BackgroundShape, CoreConfig, FpsMode, LogoBrandSetting, LogoLanguage, LogoLayout,
    LogoPosition, PalettePreset,
};
use swirl_linux::config::{BackendChoice, LinuxConfig};
use swirl_linux::pid::{
    reload_running_daemon, send_sighup_if_matching, DaemonLock, PidFile, ReloadStatus,
};
use tempfile::TempDir;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_swirl-wallpaper")
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("crates/swirl-linux should live two levels under repo root")
        .to_path_buf()
}

#[test]
fn test_cli_render_frame_generates_png_and_jpg() {
    let dir = TempDir::new().expect("tempdir");
    let png_path = dir.path().join("out.png");
    let jpg_path = dir.path().join("preview.jpg");

    let out_png = Command::new(bin())
        .args([
            "--render-frame",
            png_path.to_str().expect("utf8 path"),
            "--size",
            "640x360",
            "--preset",
            "cybersec",
            "--shape",
            "spiral",
            "--lang",
            "en",
            "--time",
            "5.0",
        ])
        .output()
        .expect("run swirl-wallpaper png");
    assert!(
        out_png.status.success(),
        "PNG render failed: stderr={}",
        String::from_utf8_lossy(&out_png.stderr)
    );
    assert!(png_path.exists());
    assert!(fs::metadata(&png_path).expect("meta").len() > 1024);
    assert_eq!(image::image_dimensions(&png_path).expect("dims"), (640, 360));

    let out_jpg = Command::new(bin())
        .args([
            "--render-frame",
            jpg_path.to_str().expect("utf8 path"),
            "--size",
            "1280x720",
            "--preset",
            "knpimi",
            "--lang",
            "pl",
            "--time",
            "8.0",
        ])
        .output()
        .expect("run swirl-wallpaper jpg");
    assert!(
        out_jpg.status.success(),
        "JPG render failed: stderr={}",
        String::from_utf8_lossy(&out_jpg.stderr)
    );
    assert!(jpg_path.exists());
    assert!(fs::metadata(&jpg_path).expect("meta").len() > 1024);
    assert_eq!(
        image::image_dimensions(&jpg_path).expect("dims"),
        (1280, 720)
    );
}

#[test]
fn test_cli_invalid_config_exits_gracefully_with_fallback_or_clear_error() {
    let dir = TempDir::new().expect("tempdir");
    let missing_cfg = dir.path().join("does_not_exist.toml");
    let broken_cfg = dir.path().join("broken.toml");
    fs::write(&broken_cfg, "palette_preset = \"cybersec\"\npixel_size = [broken").expect("write");

    let out1_path = dir.path().join("fallback_missing.png");
    let out1 = Command::new(bin())
        .args([
            "--config",
            missing_cfg.to_str().expect("utf8"),
            "--render-frame",
            out1_path.to_str().expect("utf8"),
            "--size",
            "320x180",
        ])
        .output()
        .expect("run missing config");
    let stderr1 = String::from_utf8_lossy(&out1.stderr);
    assert!(!stderr1.contains("panicked"), "must never panic: {stderr1}");
    assert!(
        !stderr1.trim().is_empty(),
        "expected clear warning/message on stderr for nonexistent --config"
    );
    assert!(out1.status.success(), "should fall back cleanly: {stderr1}");
    assert!(out1_path.exists());

    let out2_path = dir.path().join("fallback_broken.png");
    let out2 = Command::new(bin())
        .args([
            "--config",
            broken_cfg.to_str().expect("utf8"),
            "--render-frame",
            out2_path.to_str().expect("utf8"),
            "--size",
            "320x180",
        ])
        .output()
        .expect("run broken config");
    let stderr2 = String::from_utf8_lossy(&out2.stderr);
    assert!(!stderr2.contains("panicked"), "must never panic: {stderr2}");
    assert!(
        !stderr2.trim().is_empty(),
        "expected clear warning/message on stderr for malformed --config"
    );
    assert!(out2.status.success(), "should fall back cleanly: {stderr2}");
    assert!(out2_path.exists());
}

#[test]
fn test_cli_help_lists_all_flags() {
    let output = Command::new(bin())
        .arg("--help")
        .output()
        .expect("run --help");
    assert!(output.status.success(), "--help must exit 0");
    let stdout = String::from_utf8_lossy(&output.stdout);
    for flag in [
        "--config",
        "--backend",
        "--fps",
        "--preset",
        "--shape",
        "--brand",
        "--lang",
        "--layout",
        "--position",
        "--scale",
        "--opacity",
        "--pixelated",
        "--pixel-size",
        "--max-dim",
        "--speed",
        "--no-orb",
        "--preview",
        "--size",
        "--render-frame",
        "--time",
    ] {
        assert!(
            stdout.contains(flag),
            "--help output missing expected flag `{flag}`:\n{stdout}"
        );
    }
}

#[test]
fn test_cli_help_lists_settings_subcommand_and_no_tray_flag() {
    let output = Command::new(bin())
        .arg("--help")
        .output()
        .expect("run --help");
    assert!(output.status.success(), "--help must exit 0");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("settings"),
        "--help output missing `settings` subcommand:\n{stdout}"
    );
    assert!(
        stdout.contains("--no-tray"),
        "--help output missing `--no-tray` flag:\n{stdout}"
    );

    let settings_help = Command::new(bin())
        .args(["settings", "--help"])
        .output()
        .expect("run settings --help");
    assert!(
        settings_help.status.success(),
        "settings --help must exit 0: stderr={}",
        String::from_utf8_lossy(&settings_help.stderr)
    );
    let settings_stdout = String::from_utf8_lossy(&settings_help.stdout);
    assert!(
        settings_stdout.contains("--config"),
        "settings --help output missing `--config` flag:\n{settings_stdout}"
    );
}

#[test]
fn test_cli_invalid_size_reports_clear_error() {
    let dir = TempDir::new().expect("tempdir");
    let out_path = dir.path().join("bad.png");
    for bad_size in ["0x0", "bogus", "640x"] {
        let output = Command::new(bin())
            .args([
                "--render-frame",
                out_path.to_str().expect("utf8"),
                "--size",
                bad_size,
            ])
            .output()
            .expect("run invalid size");
        assert!(
            !output.status.success(),
            "--size {bad_size} should fail cleanly"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!stderr.contains("panicked"), "must not panic: {stderr}");
        assert!(!stderr.trim().is_empty(), "must print clear error");
    }
}

#[test]
fn test_cli_set_creates_new_config_and_show_prints_it() {
    let dir = TempDir::new().expect("tempdir");
    let cfg_path = dir.path().join("nested").join("swirl").join("config.toml");

    let out = Command::new(bin())
        .env("XDG_RUNTIME_DIR", dir.path())
        .args([
            "set",
            "--config",
            cfg_path.to_str().expect("utf8"),
            "--preset",
            "custom",
            "--shape",
            "aurora",
            "--color-from",
            "#112233",
            "--color-to",
            "#445566",
            "--brand",
            "cybersec",
            "--lang",
            "en",
            "--layout",
            "horizontal",
            "--position",
            "bottom_right",
            "--scale",
            "0.5",
            "--opacity",
            "0.8",
            "--pixelated",
            "--pixel-size",
            "6",
            "--max-dim",
            "800",
            "--speed",
            "1.5",
            "--no-orb",
            "--fps",
            "30",
            "--backend",
            "wayland",
        ])
        .output()
        .expect("run swirl-wallpaper set");

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "set failed: stdout={stdout} stderr={stderr}"
    );
    assert!(cfg_path.exists(), "config file should be created");
    assert_eq!(
        stdout.lines().count(),
        1,
        "set should print a concise 1-line summary: {stdout}"
    );
    assert!(
        stdout.contains(cfg_path.to_str().expect("utf8")),
        "summary should mention config path: {stdout}"
    );

    let saved_raw = fs::read_to_string(&cfg_path).expect("read saved config");
    let (saved, warns) = LinuxConfig::from_toml_str(&saved_raw).expect("parse saved config");
    assert!(warns.is_empty(), "unexpected warnings: {warns:?}");
    assert_eq!(saved.core.palette_preset, PalettePreset::Custom);
    assert_eq!(saved.core.shape, BackgroundShape::Aurora);
    assert_eq!(saved.core.color_from, "#112233");
    assert_eq!(saved.core.color_to, "#445566");
    assert_eq!(saved.core.logo_brand, LogoBrandSetting::Cybersec);
    assert_eq!(saved.core.logo_language, LogoLanguage::En);
    assert_eq!(saved.core.logo_layout, LogoLayout::Horizontal);
    assert_eq!(saved.core.logo_position, LogoPosition::BottomRight);
    assert!((saved.core.logo_scale - 0.5).abs() < 1e-6);
    assert!((saved.core.logo_opacity - 0.8).abs() < 1e-6);
    assert!(saved.core.logo_pixelated);
    assert_eq!(saved.core.pixel_size, 6);
    assert_eq!(saved.core.max_dim, 800);
    assert!((saved.core.speed - 1.5).abs() < 1e-6);
    assert!(!saved.core.orb_enabled);
    assert_eq!(saved.core.fps_mode, FpsMode::Fps30);
    assert_eq!(saved.backend, BackendChoice::Wayland);

    // `show` must print clean TOML that parses back to the exact effective config.
    let show_out = Command::new(bin())
        .args(["show", "--config", cfg_path.to_str().expect("utf8")])
        .output()
        .expect("run swirl-wallpaper show");
    assert!(
        show_out.status.success(),
        "show failed: stderr={}",
        String::from_utf8_lossy(&show_out.stderr)
    );
    let show_stdout = String::from_utf8_lossy(&show_out.stdout);
    let (shown, show_warns) =
        LinuxConfig::from_toml_str(&show_stdout).expect("show output should be valid TOML");
    assert!(show_warns.is_empty());
    assert_eq!(shown, saved);
}

#[test]
fn test_cli_set_partial_update_preserves_untouched_keys_and_clamps() {
    let dir = TempDir::new().expect("tempdir");
    let cfg_path = dir.path().join("config.toml");

    // Seed initial config.
    let init = Command::new(bin())
        .env("XDG_RUNTIME_DIR", dir.path())
        .args([
            "set",
            "--config",
            cfg_path.to_str().expect("utf8"),
            "--preset",
            "data_ai",
            "--brand",
            "webdev",
            "--lang",
            "en",
            "--pixel-size",
            "8",
            "--speed",
            "1.25",
            "--fps",
            "60",
            "--no-reload",
        ])
        .output()
        .expect("run initial set");
    assert!(init.status.success());

    // Partial update with out-of-range numeric flags -> clamps with stderr warnings,
    // preserves all untouched keys.
    let upd = Command::new(bin())
        .env("XDG_RUNTIME_DIR", dir.path())
        .args([
            "set",
            "--config",
            cfg_path.to_str().expect("utf8"),
            "--position",
            "top_left",
            "--scale",
            "9.0",
            "--pixel-size",
            "99",
            "--no-reload",
        ])
        .output()
        .expect("run partial set");
    let upd_stderr = String::from_utf8_lossy(&upd.stderr);
    assert!(upd.status.success(), "partial set failed: {upd_stderr}");
    assert!(
        upd_stderr.contains("logo_scale") && upd_stderr.contains("pixel_size"),
        "expected clamping warnings on stderr: {upd_stderr}"
    );

    let (cfg, warns) = LinuxConfig::load_or_default(&cfg_path);
    assert!(warns.is_empty());
    assert_eq!(cfg.core.palette_preset, PalettePreset::DataAi);
    assert_eq!(cfg.core.logo_brand, LogoBrandSetting::Webdev);
    assert_eq!(cfg.core.logo_language, LogoLanguage::En);
    assert_eq!(cfg.core.fps_mode, FpsMode::Fps60);
    assert!((cfg.core.speed - 1.25).abs() < 1e-6);
    assert_eq!(cfg.core.logo_position, LogoPosition::TopLeft);
    assert!((cfg.core.logo_scale - 0.75).abs() < 1e-6);
    assert_eq!(cfg.core.pixel_size, 12);
}

#[test]
fn test_cli_set_boolean_toggles_orb_and_pixelated() {
    let dir = TempDir::new().expect("tempdir");
    let cfg_path = dir.path().join("config.toml");

    // Flip defaults: orb true -> false, pixelated false -> true.
    let out1 = Command::new(bin())
        .env("XDG_RUNTIME_DIR", dir.path())
        .args([
            "set",
            "--config",
            cfg_path.to_str().expect("utf8"),
            "--no-orb",
            "--pixelated",
            "--no-reload",
        ])
        .output()
        .expect("run toggle 1");
    assert!(out1.status.success());
    let (cfg1, _) = LinuxConfig::load_or_default(&cfg_path);
    assert!(!cfg1.core.orb_enabled);
    assert!(cfg1.core.logo_pixelated);

    // Unrelated update must preserve both booleans.
    let out2 = Command::new(bin())
        .env("XDG_RUNTIME_DIR", dir.path())
        .args([
            "set",
            "--config",
            cfg_path.to_str().expect("utf8"),
            "--preset",
            "webdev",
            "--no-reload",
        ])
        .output()
        .expect("run unrelated set");
    assert!(out2.status.success());
    let (cfg2, _) = LinuxConfig::load_or_default(&cfg_path);
    assert_eq!(cfg2.core.palette_preset, PalettePreset::Webdev);
    assert!(!cfg2.core.orb_enabled);
    assert!(cfg2.core.logo_pixelated);

    // Toggle both back with --orb and --no-pixelated.
    let out3 = Command::new(bin())
        .env("XDG_RUNTIME_DIR", dir.path())
        .args([
            "set",
            "--config",
            cfg_path.to_str().expect("utf8"),
            "--orb",
            "--no-pixelated",
            "--no-reload",
        ])
        .output()
        .expect("run toggle 3");
    assert!(out3.status.success());
    let (cfg3, _) = LinuxConfig::load_or_default(&cfg_path);
    assert!(cfg3.core.orb_enabled);
    assert!(!cfg3.core.logo_pixelated);

    // Conflicting toggles must fail cleanly.
    let conflict1 = Command::new(bin())
        .args(["set", "--orb", "--no-orb"])
        .output()
        .expect("run orb conflict");
    assert!(!conflict1.status.success());
    let conflict2 = Command::new(bin())
        .args(["set", "--pixelated", "--no-pixelated"])
        .output()
        .expect("run pixelated conflict");
    assert!(!conflict2.status.success());
}

#[test]
fn test_cli_set_reset_restores_defaults_before_applying_flags() {
    let dir = TempDir::new().expect("tempdir");
    let cfg_path = dir.path().join("config.toml");

    // Seed non-default settings.
    let seed = Command::new(bin())
        .env("XDG_RUNTIME_DIR", dir.path())
        .args([
            "set",
            "--config",
            cfg_path.to_str().expect("utf8"),
            "--preset",
            "cybersec",
            "--shape",
            "spiral",
            "--lang",
            "en",
            "--layout",
            "sygnet",
            "--position",
            "top_right",
            "--pixel-size",
            "10",
            "--pixelated",
            "--no-orb",
            "--fps",
            "60",
            "--no-reload",
        ])
        .output()
        .expect("seed config");
    assert!(seed.status.success());

    // Reset and apply only --preset oled_dark.
    let reset = Command::new(bin())
        .env("XDG_RUNTIME_DIR", dir.path())
        .args([
            "set",
            "--config",
            cfg_path.to_str().expect("utf8"),
            "--reset",
            "--preset",
            "oled_dark",
            "--no-reload",
        ])
        .output()
        .expect("reset config");
    assert!(
        reset.status.success(),
        "reset failed: stderr={}",
        String::from_utf8_lossy(&reset.stderr)
    );

    let (cfg, warns) = LinuxConfig::load_or_default(&cfg_path);
    assert!(warns.is_empty());
    let expected = LinuxConfig {
        core: CoreConfig {
            palette_preset: PalettePreset::OledDark,
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(cfg, expected);

    // --reset also recovers cleanly from a malformed existing file.
    fs::write(&cfg_path, "pixel_size = [broken").expect("write broken");
    let recover = Command::new(bin())
        .env("XDG_RUNTIME_DIR", dir.path())
        .args([
            "set",
            "--config",
            cfg_path.to_str().expect("utf8"),
            "--reset",
            "--no-reload",
        ])
        .output()
        .expect("reset broken config");
    assert!(recover.status.success());
    let (recovered, rec_warns) = LinuxConfig::load_or_default(&cfg_path);
    assert!(rec_warns.is_empty());
    assert_eq!(recovered, LinuxConfig::default());
}

#[test]
fn test_cli_set_invalid_hex_leaves_existing_config_untouched() {
    let dir = TempDir::new().expect("tempdir");
    let cfg_path = dir.path().join("config.toml");

    let initial = LinuxConfig {
        core: CoreConfig {
            palette_preset: PalettePreset::Cybersec,
            logo_language: LogoLanguage::En,
            ..Default::default()
        },
        ..Default::default()
    };
    initial.save_atomic(&cfg_path).expect("save initial");
    let before = fs::read(&cfg_path).expect("read initial bytes");

    for bad_args in [
        vec!["--preset", "webdev", "--color-from", "not-a-hex"],
        vec!["--color-to", "#12345"],
        vec!["--color-from", "#gggggg"],
        vec!["--reset", "--color-to", "112233"],
    ] {
        let mut cmd = Command::new(bin());
        cmd.env("XDG_RUNTIME_DIR", dir.path())
            .args(["set", "--config", cfg_path.to_str().expect("utf8")])
            .args(&bad_args);
        let out = cmd.output().expect("run invalid hex set");
        assert!(
            !out.status.success(),
            "invalid hex {bad_args:?} must fail with non-zero exit"
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!stderr.contains("panicked"), "must not panic: {stderr}");
        assert!(
            stderr.contains("invalid hex color"),
            "expected invalid hex error message, got: {stderr}"
        );
        let after = fs::read(&cfg_path).expect("read after bytes");
        assert_eq!(
            after, before,
            "existing config must remain byte-for-byte untouched on {bad_args:?}"
        );
    }

    // Malformed existing config without --reset also exits non-zero without clobbering file.
    let broken_path = dir.path().join("broken.toml");
    let broken_bytes = b"palette_preset = \"webdev\"\npixel_size = [broken";
    fs::write(&broken_path, broken_bytes).expect("write broken");
    let broken_out = Command::new(bin())
        .env("XDG_RUNTIME_DIR", dir.path())
        .args([
            "set",
            "--config",
            broken_path.to_str().expect("utf8"),
            "--preset",
            "cybersec",
        ])
        .output()
        .expect("run set on broken config");
    assert!(!broken_out.status.success());
    assert_eq!(
        fs::read(&broken_path).expect("read broken after"),
        broken_bytes,
        "broken config must remain untouched without --reset"
    );
}

#[test]
fn test_cli_set_and_show_default_xdg_config_path() {
    let dir = TempDir::new().expect("tempdir");
    let xdg_cfg = dir.path().join("xdg-config");
    let xdg_run = dir.path().join("xdg-runtime");
    fs::create_dir_all(&xdg_run).expect("mkdir runtime");

    let set_out = Command::new(bin())
        .env("XDG_CONFIG_HOME", &xdg_cfg)
        .env("XDG_RUNTIME_DIR", &xdg_run)
        .args(["set", "--preset", "webdev", "--lang", "en"])
        .output()
        .expect("run default-path set");
    assert!(
        set_out.status.success(),
        "default-path set failed: stderr={}",
        String::from_utf8_lossy(&set_out.stderr)
    );

    let expected_path = xdg_cfg.join("swirl-wallpaper").join("config.toml");
    assert!(expected_path.exists());

    let show_out = Command::new(bin())
        .env("XDG_CONFIG_HOME", &xdg_cfg)
        .arg("show")
        .output()
        .expect("run default-path show");
    assert!(show_out.status.success());
    let (shown, warns) =
        LinuxConfig::from_toml_str(&String::from_utf8_lossy(&show_out.stdout)).expect("parse show");
    assert!(warns.is_empty());
    assert_eq!(shown.core.palette_preset, PalettePreset::Webdev);
    assert_eq!(shown.core.logo_language, LogoLanguage::En);
}

#[test]
fn test_cli_pid_validation_and_safe_sighup_helper() {
    let dir = TempDir::new().expect("tempdir");
    let pid_path = dir.path().join("swirl-wallpaper.pid");
    let cfg_path = dir.path().join("config.toml");

    // 1. PidFile RAII guard writes current PID and cleans up only when still owning the file.
    {
        let guard = PidFile::create(pid_path.clone()).expect("create PidFile");
        assert_eq!(
            fs::read_to_string(&pid_path).expect("read pid").trim(),
            std::process::id().to_string()
        );
        // Must never signal our own process.
        assert_eq!(reload_running_daemon(&pid_path), ReloadStatus::NotRunning);
        drop(guard);
    }
    assert!(!pid_path.exists());

    // 2. Real child process trapping SIGHUP (via python3 so SIGHUP is handled even if the
    //    parent test harness ignores SIGHUP via SIG_IGN):
    //    - `reload_running_daemon` (expects "swirl-wallpaper") MUST refuse to signal it.
    //    - `swirl-wallpaper set` CLI MUST also refuse to signal it and leave it alive.
    //    - `send_sighup_if_matching` with the child's actual comm MUST deliver SIGHUP cleanly.
    let ready_path = dir.path().join("ready");
    let marker_path = dir.path().join("got_hup");
    let py_script = r#"
import os, signal, sys, time
def on_hup(_sig, _frame):
    with open(os.environ["MARKER"], "w") as f:
        f.write("hup\n")
    sys.exit(0)
signal.signal(signal.SIGHUP, on_hup)
with open(os.environ["READY"], "w") as f:
    f.write("ready\n")
while True:
    time.sleep(0.05)
"#;
    let mut child = Command::new("python3")
        .env("READY", &ready_path)
        .env("MARKER", &marker_path)
        .args(["-c", py_script])
        .spawn()
        .expect("spawn trapping python3 child");
    let child_pid = child.id();

    let wait_ready_start = Instant::now();
    while !ready_path.exists() {
        if wait_ready_start.elapsed() > Duration::from_secs(3) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("trapping child did not become ready in time");
        }
        thread::sleep(Duration::from_millis(15));
    }

    fs::write(&pid_path, format!("{child_pid}\n")).expect("write child pid");

    // Wrong process name -> refused by helper AND by `swirl-wallpaper set` CLI!
    assert_eq!(
        reload_running_daemon(&pid_path),
        ReloadStatus::SkippedUnrelated(child_pid)
    );
    let cli_set = Command::new(bin())
        .env("XDG_RUNTIME_DIR", dir.path())
        .args([
            "set",
            "--config",
            cfg_path.to_str().expect("utf8"),
            "--preset",
            "cybersec",
        ])
        .output()
        .expect("run set with unrelated pid");
    assert!(cli_set.status.success());
    let cli_stdout = String::from_utf8_lossy(&cli_set.stdout);
    assert!(
        cli_stdout.contains("not running"),
        "CLI must report not running when PID is unrelated: {cli_stdout}"
    );
    thread::sleep(Duration::from_millis(100));
    assert!(
        !marker_path.exists(),
        "unrelated process must NEVER receive SIGHUP"
    );
    assert!(
        child.try_wait().expect("try_wait").is_none(),
        "unrelated process must remain alive"
    );

    // Matching process name -> delivers SIGHUP cleanly!
    let child_comm = fs::read_to_string(format!("/proc/{child_pid}/comm"))
        .expect("read child /proc/<pid>/comm")
        .trim()
        .to_string();
    assert_eq!(
        send_sighup_if_matching(&pid_path, &child_comm),
        ReloadStatus::Reloaded(child_pid)
    );

    let wait_exit_start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().expect("try_wait exit") {
            assert!(status.success(), "child should exit 0 after SIGHUP trap");
            break;
        }
        if wait_exit_start.elapsed() > Duration::from_secs(3) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("child did not handle SIGHUP in time");
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert!(
        marker_path.exists(),
        "SIGHUP handler should have created marker file"
    );
}

#[test]
fn test_install_sh_install_reinstall_and_uninstall_preserves_config() {
    let dir = TempDir::new().expect("tempdir");
    let prefix = dir.path().join("prefix");
    let cfg_dir = dir.path().join("config");
    let sysd_dir = dir.path().join("systemd");
    let installer = repo_root().join("install.sh");

    assert!(
        installer.exists(),
        "install.sh must exist at repo root: {}",
        installer.display()
    );

    // 1. Fresh install with --no-build.
    let install_out = Command::new(&installer)
        .args([
            "--no-build",
            "--prefix",
            prefix.to_str().expect("utf8"),
            "--config-dir",
            cfg_dir.to_str().expect("utf8"),
            "--systemd-dir",
            sysd_dir.to_str().expect("utf8"),
        ])
        .output()
        .expect("run install.sh");
    let install_stdout = String::from_utf8_lossy(&install_out.stdout);
    let install_stderr = String::from_utf8_lossy(&install_out.stderr);
    assert!(
        install_out.status.success(),
        "install.sh failed:\nstdout={install_stdout}\nstderr={install_stderr}"
    );
    assert!(
        install_stdout.contains("swirl-wallpaper set"),
        "install.sh next steps should mention `swirl-wallpaper set`:\n{install_stdout}"
    );

    let installed_bin = prefix.join("bin").join("swirl-wallpaper");
    let installed_service = sysd_dir.join("swirl-wallpaper.service");
    let installed_cfg = cfg_dir.join("config.toml");

    assert!(installed_bin.exists(), "installed binary missing");
    assert!(
        fs::metadata(&installed_bin)
            .expect("bin meta")
            .permissions()
            .mode()
            & 0o111
            != 0,
        "installed binary must be executable"
    );
    assert!(installed_service.exists(), "installed systemd unit missing");
    assert!(installed_cfg.exists(), "default config.toml missing");

    // Installed binary runs cleanly.
    let bin_help = Command::new(&installed_bin)
        .arg("--help")
        .output()
        .expect("run installed binary --help");
    assert!(bin_help.status.success());

    // Service unit ExecStart points to installed binary.
    let service_text = fs::read_to_string(&installed_service).expect("read service");
    let expected_exec = format!("ExecStart={}", installed_bin.display());
    assert!(
        service_text.lines().any(|l| l == expected_exec),
        "expected `{expected_exec}` in service file:\n{service_text}"
    );

    // Default config parses cleanly.
    let (default_cfg, warns) =
        LinuxConfig::from_toml_str(&fs::read_to_string(&installed_cfg).expect("read cfg"))
            .expect("parse installed config");
    assert!(warns.is_empty());
    assert_eq!(default_cfg, LinuxConfig::default());

    // 2. Customize config, then re-run install.sh -> existing user config MUST NOT be overwritten.
    let custom_toml = "# user customized\npalette_preset = \"cybersec\"\nlogo_language = \"en\"\n";
    fs::write(&installed_cfg, custom_toml).expect("write custom config");

    let reinstall_out = Command::new(&installer)
        .args([
            "--no-build",
            "--prefix",
            prefix.to_str().expect("utf8"),
            "--config-dir",
            cfg_dir.to_str().expect("utf8"),
            "--systemd-dir",
            sysd_dir.to_str().expect("utf8"),
        ])
        .output()
        .expect("re-run install.sh");
    assert!(reinstall_out.status.success());
    assert_eq!(
        fs::read_to_string(&installed_cfg).expect("read cfg after reinstall"),
        custom_toml,
        "re-running install.sh must preserve existing user config"
    );

    // 3. Uninstall removes binary + systemd unit while preserving user config.
    let uninstall_out = Command::new(&installer)
        .args([
            "--uninstall",
            "--prefix",
            prefix.to_str().expect("utf8"),
            "--config-dir",
            cfg_dir.to_str().expect("utf8"),
            "--systemd-dir",
            sysd_dir.to_str().expect("utf8"),
        ])
        .output()
        .expect("run install.sh --uninstall");
    assert!(
        uninstall_out.status.success(),
        "uninstall failed: stderr={}",
        String::from_utf8_lossy(&uninstall_out.stderr)
    );
    assert!(!installed_bin.exists(), "uninstall should remove binary");
    assert!(
        !installed_service.exists(),
        "uninstall should remove systemd service"
    );
    assert!(
        installed_cfg.exists(),
        "uninstall must preserve existing user config"
    );
    assert_eq!(
        fs::read_to_string(&installed_cfg).expect("read cfg after uninstall"),
        custom_toml
    );
}

#[test]
fn test_install_sh_supports_extracted_release_tarball_layout() {
    let dir = TempDir::new().expect("tempdir");
    let bundle = dir.path().join("release-bundle");
    let prefix = dir.path().join("prefix");
    let cfg_dir = dir.path().join("config");
    let sysd_dir = dir.path().join("systemd");
    fs::create_dir_all(&bundle).expect("mkdir bundle");

    let repo = repo_root();
    let bundle_installer = bundle.join("install.sh");
    fs::copy(repo.join("install.sh"), &bundle_installer).expect("copy install.sh");
    let mut perms = fs::metadata(&bundle_installer).expect("meta").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&bundle_installer, perms).expect("chmod install.sh");

    fs::copy(bin(), bundle.join("swirl-wallpaper")).expect("copy binary");
    fs::copy(
        repo.join("crates/swirl-linux/systemd/swirl-wallpaper.service"),
        bundle.join("swirl-wallpaper.service"),
    )
    .expect("copy service");
    fs::copy(
        repo.join("crates/swirl-linux/config.example.toml"),
        bundle.join("config.example.toml"),
    )
    .expect("copy example config");

    let out = Command::new(&bundle_installer)
        .args([
            "--no-build",
            "--prefix",
            prefix.to_str().expect("utf8"),
            "--config-dir",
            cfg_dir.to_str().expect("utf8"),
            "--systemd-dir",
            sysd_dir.to_str().expect("utf8"),
        ])
        .output()
        .expect("run tarball install.sh");
    assert!(
        out.status.success(),
        "tarball install.sh failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(prefix.join("bin").join("swirl-wallpaper").exists());
    assert!(sysd_dir.join("swirl-wallpaper.service").exists());
    assert!(cfg_dir.join("config.toml").exists());
}

#[test]
fn test_cli_daemon_refuses_second_instance_and_preserves_pid_file() {
    let dir = TempDir::new().expect("tempdir");
    let pid_path = dir.path().join("swirl-wallpaper.pid");

    let mut lock = DaemonLock::acquire(pid_path.clone()).expect("acquire active daemon lock");
    let active_pid = lock.write_pid().expect("write active daemon pid");

    let out = Command::new(bin())
        .env("XDG_RUNTIME_DIR", dir.path())
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .output()
        .expect("run second swirl-wallpaper instance");

    assert!(
        !out.status.success(),
        "second daemon instance must exit non-zero"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("already running"),
        "expected already-running error on stderr, got: {stderr}"
    );
    assert!(
        stderr.contains(&active_pid.to_string()),
        "expected active pid {active_pid} in stderr, got: {stderr}"
    );
    assert!(
        pid_path.exists(),
        "active daemon PID file must remain intact after second instance fails"
    );
    assert_eq!(
        fs::read_to_string(&pid_path).expect("read pid").trim(),
        active_pid.to_string()
    );

    // Non-daemon subcommands/modes (`set`, `show`, `--render-frame`) must NOT be blocked by the lock.
    let cfg_path = dir.path().join("config.toml");
    let set_out = Command::new(bin())
        .env("XDG_RUNTIME_DIR", dir.path())
        .args([
            "set",
            "--config",
            cfg_path.to_str().expect("utf8"),
            "--preset",
            "webdev",
            "--no-reload",
        ])
        .output()
        .expect("run set while daemon lock held");
    assert!(
        set_out.status.success(),
        "set must succeed while daemon lock is held: stderr={}",
        String::from_utf8_lossy(&set_out.stderr)
    );

    let frame_path = dir.path().join("frame.png");
    let render_out = Command::new(bin())
        .env("XDG_RUNTIME_DIR", dir.path())
        .args([
            "--render-frame",
            frame_path.to_str().expect("utf8"),
            "--size",
            "320x180",
        ])
        .output()
        .expect("run --render-frame while daemon lock held");
    assert!(
        render_out.status.success() && frame_path.exists(),
        "--render-frame must succeed while daemon lock is held: stderr={}",
        String::from_utf8_lossy(&render_out.stderr)
    );

    drop(lock);
    assert!(!pid_path.exists());
}

fn build_mock_release(dir: &Path, tag: &str, override_sha: Option<&str>) -> PathBuf {
    let mock_gh = dir.join("mock-gh");
    let stage = dir.join("stage");
    let tag_dir = mock_gh.join("releases").join("download").join(tag);
    let latest_dir = mock_gh.join("releases").join("latest").join("download");
    fs::create_dir_all(&stage).expect("mkdir stage");
    fs::create_dir_all(&tag_dir).expect("mkdir tag release dir");
    fs::create_dir_all(&latest_dir).expect("mkdir latest release dir");

    let repo = repo_root();
    fs::copy(bin(), stage.join("swirl-wallpaper")).expect("copy binary");
    let staged_installer = stage.join("install.sh");
    fs::copy(repo.join("install.sh"), &staged_installer).expect("copy install.sh");
    let mut perms = fs::metadata(&staged_installer).expect("meta").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&staged_installer, perms).expect("chmod install.sh");
    fs::copy(
        repo.join("crates/swirl-linux/systemd/swirl-wallpaper.service"),
        stage.join("swirl-wallpaper.service"),
    )
    .expect("copy service");
    fs::copy(
        repo.join("crates/swirl-linux/config.example.toml"),
        stage.join("config.example.toml"),
    )
    .expect("copy example config");

    let asset_name = format!("swirl-wallpaper-{tag}-linux-x86_64.tar.gz");
    let archive_path = tag_dir.join(&asset_name);
    let tar_out = Command::new("tar")
        .arg("-C")
        .arg(&stage)
        .arg("-czf")
        .arg(&archive_path)
        .args([
            "swirl-wallpaper",
            "install.sh",
            "swirl-wallpaper.service",
            "config.example.toml",
        ])
        .output()
        .expect("run tar");
    assert!(
        tar_out.status.success(),
        "tar failed: stderr={}",
        String::from_utf8_lossy(&tar_out.stderr)
    );

    let sha = match override_sha {
        Some(forced) => forced.to_string(),
        None => {
            let sum_out = Command::new("sha256sum")
                .arg(&archive_path)
                .output()
                .expect("run sha256sum");
            assert!(
                sum_out.status.success(),
                "sha256sum failed: stderr={}",
                String::from_utf8_lossy(&sum_out.stderr)
            );
            String::from_utf8_lossy(&sum_out.stdout)
                .split_whitespace()
                .next()
                .expect("sha256sum output hash")
                .to_string()
        }
    };

    let sums_content = format!("{sha}  {asset_name}\n");
    fs::write(tag_dir.join("SHA256SUMS.txt"), &sums_content).expect("write tag SHA256SUMS");
    fs::write(latest_dir.join("SHA256SUMS.txt"), &sums_content).expect("write latest SHA256SUMS");

    mock_gh
}

fn run_piped_install_sh(script: &[u8], args: &[&str], envs: &[(&str, &str)], remove_envs: &[&str]) -> Output {
    let mut cmd = Command::new("bash");
    cmd.arg("-s")
        .arg("--")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for key in remove_envs {
        cmd.env_remove(key);
    }
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().expect("spawn bash -s");
    {
        let stdin = child.stdin.as_mut().expect("piped stdin");
        stdin.write_all(script).expect("write install.sh to stdin");
    }
    child.wait_with_output().expect("wait for bash -s")
}

#[test]
fn test_install_sh_piped_stdin_remote_install_and_verify() {
    let dir = TempDir::new().expect("tempdir");
    let mock_gh = build_mock_release(dir.path(), "v9.9.9", None);
    let base_url = format!("file://{}", mock_gh.display());

    let prefix = dir.path().join("my prefix");
    let cfg_dir = dir.path().join("cfg");
    let sysd_dir = dir.path().join("sysd");
    let script = fs::read(repo_root().join("install.sh")).expect("read install.sh");

    let install_out = run_piped_install_sh(
        &script,
        &[
            "--prefix",
            prefix.to_str().expect("utf8"),
            "--config-dir",
            cfg_dir.to_str().expect("utf8"),
            "--systemd-dir",
            sysd_dir.to_str().expect("utf8"),
        ],
        &[("SWIRL_RELEASE_BASE_URL", base_url.as_str())],
        &[],
    );
    let stdout = String::from_utf8_lossy(&install_out.stdout);
    let stderr = String::from_utf8_lossy(&install_out.stderr);
    assert!(
        install_out.status.success(),
        "piped remote install failed:\nstdout={stdout}\nstderr={stderr}"
    );

    let installed_bin = prefix.join("bin").join("swirl-wallpaper");
    let installed_service = sysd_dir.join("swirl-wallpaper.service");
    let installed_cfg = cfg_dir.join("config.toml");

    assert!(installed_bin.exists(), "installed binary missing");
    let help_out = Command::new(&installed_bin)
        .arg("--help")
        .output()
        .expect("run installed binary --help");
    assert!(help_out.status.success(), "installed binary --help failed");

    let service_text = fs::read_to_string(&installed_service).expect("read service");
    let expected_exec = format!("ExecStart=\"{}\"", installed_bin.display());
    assert!(
        service_text.lines().any(|l| l == expected_exec),
        "expected `{expected_exec}` in service file:\n{service_text}"
    );
    assert!(installed_cfg.exists(), "default config.toml missing");

    // Re-run piped uninstall with broken release URL to prove it never touches the network.
    let uninstall_out = run_piped_install_sh(
        &script,
        &[
            "--uninstall",
            "--prefix",
            prefix.to_str().expect("utf8"),
            "--config-dir",
            cfg_dir.to_str().expect("utf8"),
            "--systemd-dir",
            sysd_dir.to_str().expect("utf8"),
        ],
        &[("SWIRL_RELEASE_BASE_URL", "file:///nonexistent")],
        &[],
    );
    assert!(
        uninstall_out.status.success(),
        "piped uninstall failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&uninstall_out.stdout),
        String::from_utf8_lossy(&uninstall_out.stderr)
    );
    assert!(!installed_bin.exists(), "uninstall should remove binary");
    assert!(
        !installed_service.exists(),
        "uninstall should remove systemd unit"
    );
    assert!(installed_cfg.exists(), "uninstall must preserve config.toml");
}

#[test]
fn test_install_sh_remote_rejects_checksum_mismatch_without_touching_existing() {
    let dir = TempDir::new().expect("tempdir");
    let bad_sha = "0".repeat(64);
    let mock_gh = build_mock_release(dir.path(), "v9.9.9", Some(&bad_sha));
    let base_url = format!("file://{}", mock_gh.display());

    let prefix = dir.path().join("prefix");
    let bin_dir = prefix.join("bin");
    fs::create_dir_all(&bin_dir).expect("mkdir bin");
    let installed_bin = bin_dir.join("swirl-wallpaper");
    fs::write(&installed_bin, b"existing-binary").expect("write sentinel");

    let cfg_dir = dir.path().join("cfg");
    let sysd_dir = dir.path().join("sysd");
    let installer = repo_root().join("install.sh");

    let out = Command::new(&installer)
        .env("SWIRL_RELEASE_BASE_URL", &base_url)
        .args([
            "--remote",
            "--prefix",
            prefix.to_str().expect("utf8"),
            "--config-dir",
            cfg_dir.to_str().expect("utf8"),
            "--systemd-dir",
            sysd_dir.to_str().expect("utf8"),
        ])
        .output()
        .expect("run install.sh --remote");

    assert!(
        !out.status.success(),
        "checksum mismatch must exit non-zero:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr_lc = String::from_utf8_lossy(&out.stderr).to_lowercase();
    assert!(
        stderr_lc.contains("checksum") || stderr_lc.contains("sha-256"),
        "stderr must mention checksum/SHA-256 mismatch, got: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        fs::read(&installed_bin).expect("read sentinel"),
        b"existing-binary",
        "existing binary must remain untouched on checksum mismatch"
    );
    assert!(
        !cfg_dir.exists() && !sysd_dir.exists(),
        "config and systemd directories must not be created on checksum mismatch"
    );
}

#[test]
fn test_install_sh_remote_rejects_invalid_version_and_handles_missing_systemctl() {
    let dir = TempDir::new().expect("tempdir");
    let installer = repo_root().join("install.sh");

    for bad_tag in ["../evil", "..", "v1;id"] {
        let out = Command::new(&installer)
            .env("SWIRL_RELEASE_BASE_URL", "file:///nonexistent")
            .args(["--version", bad_tag])
            .output()
            .expect("run install.sh --version bad");
        assert!(
            !out.status.success(),
            "invalid version `{bad_tag}` must exit non-zero"
        );
        let stderr_lc = String::from_utf8_lossy(&out.stderr).to_lowercase();
        assert!(
            stderr_lc.contains("invalid") && stderr_lc.contains("version"),
            "stderr must mention invalid version for `{bad_tag}`, got: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let mock_gh = build_mock_release(dir.path(), "v9.9.9", None);
    let base_url = format!("file://{}", mock_gh.display());
    let fake_home = dir.path().join("home");
    let fake_xdg_cfg = dir.path().join("xdg-config");
    let fake_xdg_run = dir.path().join("xdg-runtime");
    fs::create_dir_all(&fake_home).expect("mkdir fake home");
    fs::create_dir_all(&fake_xdg_cfg).expect("mkdir fake xdg config");
    fs::create_dir_all(&fake_xdg_run).expect("mkdir fake xdg runtime");

    let script = fs::read(&installer).expect("read install.sh");
    let install_out = run_piped_install_sh(
        &script,
        &[],
        &[
            ("HOME", fake_home.to_str().expect("utf8")),
            ("XDG_CONFIG_HOME", fake_xdg_cfg.to_str().expect("utf8")),
            ("XDG_RUNTIME_DIR", fake_xdg_run.to_str().expect("utf8")),
            ("SWIRL_RELEASE_BASE_URL", base_url.as_str()),
        ],
        &["DBUS_SESSION_BUS_ADDRESS"],
    );
    let install_combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&install_out.stdout),
        String::from_utf8_lossy(&install_out.stderr)
    );
    assert!(
        install_out.status.success(),
        "piped install without systemctl failed:\n{install_combined}"
    );
    assert!(
        install_combined.contains("systemctl --user"),
        "expected manual systemctl --user guidance:\n{install_combined}"
    );

    let installed_bin = fake_home.join(".local/bin/swirl-wallpaper");
    let installed_service = fake_home.join(".config/systemd/user/swirl-wallpaper.service");
    let installed_cfg = fake_xdg_cfg.join("swirl-wallpaper/config.toml");
    assert!(installed_bin.exists(), "installed binary missing under fake HOME");
    assert!(
        installed_service.exists(),
        "installed systemd unit missing under fake HOME"
    );
    assert!(
        installed_cfg.exists(),
        "installed config.toml missing under fake XDG_CONFIG_HOME"
    );

    let uninstall_out = run_piped_install_sh(
        &script,
        &["--uninstall"],
        &[
            ("HOME", fake_home.to_str().expect("utf8")),
            ("XDG_CONFIG_HOME", fake_xdg_cfg.to_str().expect("utf8")),
            ("XDG_RUNTIME_DIR", fake_xdg_run.to_str().expect("utf8")),
            ("SWIRL_RELEASE_BASE_URL", "file:///nonexistent"),
        ],
        &["DBUS_SESSION_BUS_ADDRESS"],
    );
    assert!(
        uninstall_out.status.success(),
        "piped uninstall without systemctl failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&uninstall_out.stdout),
        String::from_utf8_lossy(&uninstall_out.stderr)
    );
    assert!(!installed_bin.exists(), "uninstall should remove binary");
    assert!(
        !installed_service.exists(),
        "uninstall should remove systemd unit"
    );
    assert!(installed_cfg.exists(), "uninstall must preserve config.toml");
}
