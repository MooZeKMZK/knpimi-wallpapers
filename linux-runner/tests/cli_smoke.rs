use std::fs;
use std::process::Command;
use tempfile::TempDir;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_swirl-wallpaper")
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
