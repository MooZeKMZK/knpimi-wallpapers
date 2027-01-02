use std::f64::consts::TAU;
use swirl_core::config::{
    BackgroundShape, CoreConfig, LogoBrandSetting, LogoLanguage, PalettePreset,
};
use swirl_linux::headless::{render_frame_to_file, render_offscreen_rgba};
use tempfile::TempDir;

const BAYER_4X4: [u32; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];

fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = if x <= e0 {
        0.0
    } else if x >= e1 {
        1.0
    } else {
        (x - e0) / (e1 - e0)
    };
    t * t * (3.0 - 2.0 * t)
}

fn conic_phase(px: f64, py: f64, from_turns: f64) -> f64 {
    if px.abs() + py.abs() < 1e-6 {
        return 0.0;
    }
    let u = px.atan2(-py) / TAU - from_turns;
    u - u.floor()
}

fn palette_bands(from_rgb: [u8; 3], to_rgb: [u8; 3]) -> [[u8; 3]; 4] {
    let mut bands = [[0u8; 3]; 4];
    for (i, band) in bands.iter_mut().enumerate() {
        let t = i as f64 / 3.0;
        for c in 0..3 {
            let v = to_rgb[c] as f64 + (from_rgb[c] as f64 - to_rgb[c] as f64) * t;
            band[c] = v.round() as u8;
        }
    }
    bands
}

/// Direct analytical port of `swirlRenderer.ts` evaluated per virtual pixel cell.
#[allow(clippy::too_many_arguments)]
fn reference_swirl_rgba(
    width: u32,
    height: u32,
    elapsed: f64,
    pixel_size: u32,
    max_dim: u32,
    from_rgb: [u8; 3],
    to_rgb: [u8; 3],
    pointer: Option<(f64, f64, f64)>,
    squish_orb_to_uv: bool,
) -> Vec<u8> {
    let w = width as f64;
    let h = height as f64;
    let scale = (1.0 / pixel_size as f64).min(max_dim as f64 / w.max(h));
    let vw = (w * scale + 0.5).floor().max(96.0);
    let vh = (h * scale + 0.5).floor().max(96.0);
    let vmax = vw.max(vh);
    let ax = vw / vmax;
    let ay = vh / vmax;

    let t = elapsed.rem_euclid(360.0);
    let (c1, s1) = ((t * TAU / 24.0).cos(), (t * TAU / 24.0).sin());
    let (c2, s2) = ((-t * TAU / 18.0).cos(), (-t * TAU / 18.0).sin());
    let (c3, s3) = ((t * TAU / 30.0).cos(), (t * TAU / 30.0).sin());
    let bands = palette_bands(from_rgb, to_rgb);

    let (mpx, mpy, mouse_strength) = match pointer {
        Some((mx, my, alpha)) => ((mx - 0.5) * ax, (my - 0.5) * ay, 0.65 * alpha.clamp(0.0, 1.0)),
        None => (0.0, 0.0, 0.0),
    };

    let mut out = vec![0u8; (width * height * 4) as usize];
    for y in 0..height {
        let uv_y = (y as f64 + 0.5) / h;
        let cy = (uv_y * vh).floor().clamp(0.0, vh - 1.0);
        let py = ((cy + 0.5) / vh - 0.5) * ay;
        let by = (cy as usize) & 3;
        for x in 0..width {
            let uv_x = (x as f64 + 0.5) / w;
            let cx = (uv_x * vw).floor().clamp(0.0, vw - 1.0);
            let px = ((cx + 0.5) / vw - 0.5) * ax;
            let bx = (cx as usize) & 3;

            let p1x = px * c1 + py * s1;
            let p1y = -px * s1 + py * c1;
            let r1 = (p1x * p1x + p1y * p1y).sqrt();
            let u1 = conic_phase(p1x, p1y, 0.0);
            let mut g1 = smoothstep(0.0, 0.4, u1) * (1.0 - smoothstep(0.6, 1.0, u1));
            g1 = 0.6 + (g1 - 0.6) * smoothstep(0.0, 0.24, r1);
            let l1 = g1 * (1.0 - smoothstep(0.62, 0.86, r1)) * 0.62;

            let p2x = px * c2 + py * s2;
            let p2y = -px * s2 + py * c2;
            let c2x = p2x + 0.13;
            let c2y = p2y - 0.13;
            let u2 = conic_phase(c2x, c2y, 0.25);
            let mut g2 = smoothstep(0.0, 0.3, u2) * (1.0 - smoothstep(0.3, 0.6, u2));
            g2 = 0.3 + (g2 - 0.3) * smoothstep(0.0, 0.24, (c2x * c2x + c2y * c2y).sqrt());
            let l2 = g2 * (1.0 - smoothstep(0.52, 0.76, (p2x * p2x + p2y * p2y).sqrt())) * 0.52;

            let p3x = px * c3 + py * s3;
            let p3y = -px * s3 + py * c3;
            let c3x = p3x - 0.11;
            let c3y = p3y + 0.11;
            let u3 = conic_phase(c3x, c3y, 0.5);
            let mut g3 = smoothstep(0.0, 0.2, u3) * (1.0 - smoothstep(0.2, 0.4, u3))
                + smoothstep(0.4, 0.6, u3) * (1.0 - smoothstep(0.6, 0.8, u3));
            g3 = 0.4 + (g3 - 0.4) * smoothstep(0.0, 0.24, (c3x * c3x + c3y * c3y).sqrt());
            let l3 = g3 * (1.0 - smoothstep(0.42, 0.66, (p3x * p3x + p3y * p3y).sqrt())) * 0.48;

            let l4 = if mouse_strength > 0.002 {
                let (dmx, dmy) = if squish_orb_to_uv {
                    let (mx, my, _) = pointer.unwrap_or((0.5, 0.5, 0.0));
                    (((cx + 0.5) / vw) - mx, ((cy + 0.5) / vh) - my)
                } else {
                    (px - mpx, py - mpy)
                };
                (-(dmx * dmx + dmy * dmy) * 32.0).exp() * mouse_strength
            } else {
                0.0
            };

            let raw = 1.0 - (1.0 - l1) * (1.0 - l2) * (1.0 - l3) * (1.0 - l4);
            let norm = ((raw - 0.12) / 0.76).clamp(0.0, 1.0);
            let bayer = BAYER_4X4[by * 4 + bx] as f64;
            let offset = ((bayer + 0.5) / 16.0 - 0.5) * 0.55;
            let band = (norm * 3.0 + 0.5 + offset).floor().clamp(0.0, 3.0) as usize;
            let rgb = bands[band];

            let idx = ((y * width + x) * 4) as usize;
            out[idx] = rgb[0];
            out[idx + 1] = rgb[1];
            out[idx + 2] = rgb[2];
            out[idx + 3] = 255;
        }
    }
    out
}

fn white_bbox(rgba: &[u8], width: u32, height: u32) -> Option<(u32, u32, u32, u32)> {
    let mut min_x = width;
    let mut min_y = height;
    let mut max_x = 0;
    let mut max_y = 0;
    let mut found = false;

    for y in 0..height {
        for x in 0..width {
            let idx = ((y * width + x) * 4) as usize;
            if rgba[idx] >= 245 && rgba[idx + 1] >= 245 && rgba[idx + 2] >= 245 {
                found = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }

    if found {
        Some((min_x, min_y, max_x, max_y))
    } else {
        None
    }
}

fn matches_any_band(px: &[u8], bands: &[[u8; 3]; 4], tol: u8) -> bool {
    bands.iter().any(|b| {
        px[0].abs_diff(b[0]) <= tol && px[1].abs_diff(b[1]) <= tol && px[2].abs_diff(b[2]) <= tol
    })
}

#[test]
fn test_swirl_only_matches_reference_palette_and_pixels() {
    let cfg = CoreConfig {
        logo_brand: LogoBrandSetting::None,
        ..Default::default()
    };
    let width = 640;
    let height = 360;
    let elapsed = 12.5_f32;

    let gpu = render_offscreen_rgba(&cfg, width, height, elapsed, None).expect("GPU render");
    assert_eq!(gpu.len(), (width * height * 4) as usize);

    let bands = palette_bands([0x9f, 0x64, 0xa6], [0x2e, 0x64, 0xae]);
    let reference = reference_swirl_rgba(
        width,
        height,
        f64::from(elapsed),
        cfg.pixel_size,
        cfg.max_dim,
        [0x9f, 0x64, 0xa6],
        [0x2e, 0x64, 0xae],
        None,
        false,
    );

    let total_pixels = (width * height) as usize;
    let mut matching_pixels = 0usize;
    for i in 0..total_pixels {
        let g = &gpu[i * 4..i * 4 + 4];
        let r = &reference[i * 4..i * 4 + 4];
        assert_eq!(g[3], 255, "alpha must be opaque");
        assert!(
            matches_any_band(g, &bands, 1),
            "pixel {i} ({:?}) outside 4-band KNPiMI palette {bands:?}",
            &g[..3]
        );
        if g[0].abs_diff(r[0]) <= 1 && g[1].abs_diff(r[1]) <= 1 && g[2].abs_diff(r[2]) <= 1 {
            matching_pixels += 1;
        }
    }

    let match_ratio = matching_pixels as f64 / total_pixels as f64;
    assert!(
        match_ratio >= 0.995,
        "GPU vs reference parity too low: {:.4}% ({matching_pixels}/{total_pixels})",
        match_ratio * 100.0
    );

    // Zero dimensions must not panic (Review Focus #2)
    let empty = render_offscreen_rgba(&cfg, 0, 0, elapsed, None).expect("0x0 safe empty render");
    assert!(empty.is_empty());
}

#[test]
fn test_loop_seam_0s_equals_360s() {
    let cfg = CoreConfig {
        logo_brand: LogoBrandSetting::None,
        ..Default::default()
    };
    let frame_0 = render_offscreen_rgba(&cfg, 640, 360, 0.0, None).expect("t=0");
    let frame_360 = render_offscreen_rgba(&cfg, 640, 360, 360.0, None).expect("t=360");
    assert_eq!(
        frame_0, frame_360,
        "frames at t=0.0 and t=360.0 must be bit-identical (Review Focus #3)"
    );
}

#[test]
fn test_portrait_mobile_auto_selects_sygnet_and_preserves_orb_circularity() {
    let width = 540;
    let height = 1200;

    // 1) Portrait 9:20 phone with Auto layout must select 1:1 sygnet centered on screen
    let logo_cfg = CoreConfig::default();
    let frame = render_offscreen_rgba(&logo_cfg, width, height, 4.0, None).expect("portrait logo");
    let (min_x, min_y, max_x, max_y) =
        white_bbox(&frame, width, height).expect("portrait sygnet must be visible");
    let logo_w = (max_x - min_x + 1) as f64;
    let logo_h = (max_y - min_y + 1) as f64;
    let aspect = logo_w / logo_h;
    assert!(
        (0.9..=1.1).contains(&aspect),
        "expected ~1:1 sygnet on 9:20 portrait, got {logo_w}x{logo_h} (aspect={aspect:.3})"
    );
    let cx = (min_x + max_x) as f64 * 0.5;
    let cy = (min_y + max_y) as f64 * 0.5;
    assert!(
        (cx - width as f64 * 0.5).abs() <= width as f64 * 0.03,
        "sygnet X center {cx} off from {}",
        width as f64 * 0.5
    );
    assert!(
        (cy - height as f64 * 0.5).abs() <= height as f64 * 0.03,
        "sygnet Y center {cy} off from {}",
        height as f64 * 0.5
    );

    // 2) Pointer Gaussian orb circularity on tall 9:20 viewport (must not squish to 0.45 aspect)
    // Place orb at (0.5, 0.18) where swirl layers are dark at t=0.0 so the orb's circular
    // core stands out cleanly with >= 216px margin to every edge, AND verify exact pixel
    // parity against the circular reference vs a UV-squished counter-example.
    let orb_cfg = CoreConfig {
        palette_preset: PalettePreset::OledDark,
        logo_brand: LogoBrandSetting::None,
        ..Default::default()
    };
    let no_orb = render_offscreen_rgba(&orb_cfg, width, height, 0.0, Some((0.5, 0.18, 0.0)))
        .expect("no orb");
    let with_orb = render_offscreen_rgba(&orb_cfg, width, height, 0.0, Some((0.5, 0.18, 1.0)))
        .expect("with orb");

    let circular_ref = reference_swirl_rgba(
        width,
        height,
        0.0,
        orb_cfg.pixel_size,
        orb_cfg.max_dim,
        [0x5c, 0x3a, 0x66],
        [0x00, 0x00, 0x00],
        Some((0.5, 0.18, 1.0)),
        false,
    );
    let squished_ref = reference_swirl_rgba(
        width,
        height,
        0.0,
        orb_cfg.pixel_size,
        orb_cfg.max_dim,
        [0x5c, 0x3a, 0x66],
        [0x00, 0x00, 0x00],
        Some((0.5, 0.18, 1.0)),
        true,
    );

    let total_px = (width * height) as usize;
    let circular_matches = (0..total_px)
        .filter(|&i| {
            let g = &with_orb[i * 4..i * 4 + 3];
            let r = &circular_ref[i * 4..i * 4 + 3];
            g[0].abs_diff(r[0]) <= 1 && g[1].abs_diff(r[1]) <= 1 && g[2].abs_diff(r[2]) <= 1
        })
        .count();
    let squished_matches = (0..total_px)
        .filter(|&i| {
            let g = &with_orb[i * 4..i * 4 + 3];
            let r = &squished_ref[i * 4..i * 4 + 3];
            g[0].abs_diff(r[0]) <= 1 && g[1].abs_diff(r[1]) <= 1 && g[2].abs_diff(r[2]) <= 1
        })
        .count();
    let circular_ratio = circular_matches as f64 / total_px as f64;
    let squished_ratio = squished_matches as f64 / total_px as f64;
    assert!(
        circular_ratio >= 0.995,
        "GPU orb must match isotropic circular reference (>=99.5%), got {:.3}%",
        circular_ratio * 100.0
    );
    assert!(
        squished_ratio < 0.92,
        "squished UV orb counter-example unexpectedly matched too closely: {:.3}%",
        squished_ratio * 100.0
    );

    // Direct geometric check: core pixels boosted by >= 2 palette bands stay circular (~1:1)
    let mut min_ox = width;
    let mut max_ox = 0;
    let mut min_oy = height;
    let mut max_oy = 0;
    let mut orb_pixels = 0usize;
    for y in 0..height {
        for x in 0..width {
            let idx = ((y * width + x) * 4) as usize;
            let lum_with = with_orb[idx] as i32 + with_orb[idx + 1] as i32 + with_orb[idx + 2] as i32;
            let lum_no = no_orb[idx] as i32 + no_orb[idx + 1] as i32 + no_orb[idx + 2] as i32;
            if lum_with - lum_no >= 150 {
                orb_pixels += 1;
                min_ox = min_ox.min(x);
                max_ox = max_ox.max(x);
                min_oy = min_oy.min(y);
                max_oy = max_oy.max(y);
            }
        }
    }
    assert!(orb_pixels > 500, "orb core should brighten a clear region");
    assert!(
        min_ox > 10 && max_ox < width - 10,
        "orb core should not clip against horizontal viewport edges: [{min_ox}, {max_ox}]"
    );
    let orb_w = (max_ox - min_ox + 1) as f64;
    let orb_h = (max_oy - min_oy + 1) as f64;
    let orb_aspect = orb_w / orb_h;
    assert!(
        (0.85..=1.18).contains(&orb_aspect),
        "orb on 9:20 portrait should stay circular, got {orb_w}x{orb_h} (aspect={orb_aspect:.3})"
    );
}

#[test]
fn test_widescreen_auto_selects_horizontal_pl_and_en_and_ultrawide_bounds() {
    // 16:9 PL vs EN horizontal logos
    let pl_cfg = CoreConfig {
        logo_language: LogoLanguage::Pl,
        ..Default::default()
    };
    let en_cfg = CoreConfig {
        logo_language: LogoLanguage::En,
        ..Default::default()
    };

    let pl_frame = render_offscreen_rgba(&pl_cfg, 1280, 720, 8.0, None).expect("16:9 PL");
    let en_frame = render_offscreen_rgba(&en_cfg, 1280, 720, 8.0, None).expect("16:9 EN");

    let (px0, py0, px1, py1) =
        white_bbox(&pl_frame, 1280, 720).expect("16:9 PL horizontal logo visible");
    let pl_aspect = (px1 - px0 + 1) as f64 / (py1 - py0 + 1) as f64;
    assert!(
        pl_aspect > 2.5,
        "expected wide horizontal PL logo on 16:9, got aspect={pl_aspect:.3}"
    );

    let (ex0, ey0, ex1, ey1) =
        white_bbox(&en_frame, 1280, 720).expect("16:9 EN horizontal logo visible");
    let en_aspect = (ex1 - ex0 + 1) as f64 / (ey1 - ey0 + 1) as f64;
    assert!(
        en_aspect > 2.5,
        "expected wide horizontal EN logo on 16:9, got aspect={en_aspect:.3}"
    );
    assert_ne!(
        pl_frame, en_frame,
        "PL and EN horizontal logos must sample distinct atlas slots"
    );

    // 32:9 super-ultrawide bounds clamping at maximum scale (Review Focus #2)
    let ultrawide_cfg = CoreConfig {
        logo_scale: 0.75,
        ..Default::default()
    };
    let uw_frame =
        render_offscreen_rgba(&ultrawide_cfg, 2560, 720, 8.0, None).expect("32:9 ultrawide");
    let (_ux0, uy0, _ux1, uy1) =
        white_bbox(&uw_frame, 2560, 720).expect("32:9 horizontal logo visible");
    let min_allowed_y = (0.05 * 720.0) as u32;
    let max_allowed_y = (0.95 * 720.0) as u32;
    assert!(
        uy0 >= min_allowed_y && uy1 <= max_allowed_y,
        "ultrawide logo vertical bounds [{uy0}, {uy1}] escaped safe margin [{min_allowed_y}, {max_allowed_y}]"
    );
}

#[test]
fn test_oled_dark_has_pure_black_band_and_pixelated_logo_mode() {
    // Pure black band present in OLED Dark swirl-only render
    let swirl_cfg = CoreConfig {
        palette_preset: PalettePreset::OledDark,
        logo_brand: LogoBrandSetting::None,
        ..Default::default()
    };
    let oled = render_offscreen_rgba(&swirl_cfg, 640, 360, 6.0, None).expect("OLED swirl");
    let oled_bands = palette_bands([0x5c, 0x3a, 0x66], [0x00, 0x00, 0x00]);
    let mut black_count = 0usize;
    for chunk in oled.as_chunks::<4>().0 {
        assert!(
            matches_any_band(chunk, &oled_bands, 1),
            "pixel {:?} outside OLED Dark palette {oled_bands:?}",
            &chunk[..3]
        );
        if chunk[0] == 0 && chunk[1] == 0 && chunk[2] == 0 {
            black_count += 1;
        }
    }
    assert!(
        black_count > 1000,
        "OLED Dark must render pure #000000 pixels, found {black_count}"
    );

    // Logo pixelated mode vs crisp mode (OLED Dark Auto resolves to KNPiMI logo).
    // At 1280x720 with pixel_size=4, vRes=320x180 so every virtual cell is an exact 4x4 block.
    let crisp_cfg = CoreConfig {
        palette_preset: PalettePreset::OledDark,
        logo_brand: LogoBrandSetting::Auto,
        logo_pixelated: false,
        ..Default::default()
    };
    let pix_cfg = CoreConfig {
        logo_pixelated: true,
        ..crisp_cfg.clone()
    };

    let (lw, lh) = (1280u32, 720u32);
    let crisp = render_offscreen_rgba(&crisp_cfg, lw, lh, 6.0, None).expect("crisp logo");
    let pix = render_offscreen_rgba(&pix_cfg, lw, lh, 6.0, None).expect("pixelated logo");
    assert!(white_bbox(&crisp, lw, lh).is_some(), "crisp OLED logo visible");

    // OLED Dark background never exceeds RGB (92, 58, 102); verify pixelated logo renders bright strokes.
    let bright_pix_count = pix
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0] >= 160 && px[1] >= 160 && px[2] >= 160)
        .count();
    assert!(
        bright_pix_count > 500,
        "pixelated OLED logo must be clearly visible, found {bright_pix_count} bright pixels"
    );
    assert_ne!(
        crisp, pix,
        "logo_pixelated=true should lock logo sampling to the virtual pixel grid"
    );

    // Every 4x4 virtual pixel cell in pixelated mode must be completely uniform (zero mip-seam artifacts).
    for cy in 0..(lh / 4) {
        for cx in 0..(lw / 4) {
            let base = (((cy * 4) * lw + (cx * 4)) * 4) as usize;
            let ref_px = &pix[base..base + 4];
            for dy in 0..4 {
                for dx in 0..4 {
                    let idx = (((cy * 4 + dy) * lw + (cx * 4 + dx)) * 4) as usize;
                    assert_eq!(
                        &pix[idx..idx + 4],
                        ref_px,
                        "non-uniform pixel inside 4x4 virtual cell ({cx}, {cy}) at offset ({dx}, {dy})"
                    );
                }
            }
        }
    }

    // Also verify render_frame_to_file writes both PNG and JPEG cleanly
    let tmp = TempDir::new().expect("tempdir");
    let png_path = tmp.path().join("frame.png");
    let jpg_path = tmp.path().join("frame.jpg");
    render_frame_to_file(&crisp_cfg, 320, 180, 6.0, &png_path).expect("save png");
    render_frame_to_file(&crisp_cfg, 320, 180, 6.0, &jpg_path).expect("save jpg");
    assert_eq!(image::image_dimensions(&png_path).expect("png dims"), (320, 180));
    assert_eq!(image::image_dimensions(&jpg_path).expect("jpg dims"), (320, 180));
}

fn band_index(px: &[u8], bands: &[[u8; 3]; 4], tol: u8) -> Option<usize> {
    bands.iter().position(|b| {
        px[0].abs_diff(b[0]) <= tol && px[1].abs_diff(b[1]) <= tol && px[2].abs_diff(b[2]) <= tol
    })
}

#[test]
fn test_all_background_shapes_palette_loop_oled_orb_and_distinctness() {
    let shapes = [
        BackgroundShape::Swirl,
        BackgroundShape::Spiral,
        BackgroundShape::Warped,
        BackgroundShape::Moire,
        BackgroundShape::Metaballs,
        BackgroundShape::Aurora,
    ];
    let knpimi_bands = palette_bands([0x9f, 0x64, 0xa6], [0x2e, 0x64, 0xae]);
    let oled_bands = palette_bands([0x5c, 0x3a, 0x66], [0x00, 0x00, 0x00]);

    let mut desktop_frames: Vec<(BackgroundShape, Vec<u8>)> = Vec::with_capacity(shapes.len());

    for &shape in &shapes {
        let cfg = CoreConfig {
            shape,
            logo_brand: LogoBrandSetting::None,
            ..Default::default()
        };

        // 1. Desktop 16:9 and Portrait 9:20: strictly 4-band KNPiMI palette + all 4 bands hit
        for (label, w, h) in [("desktop_16x9", 640u32, 360u32), ("portrait_9x20", 360u32, 800u32)] {
            let rgba = render_offscreen_rgba(&cfg, w, h, 12.5, None)
                .unwrap_or_else(|e| panic!("{shape:?} {label} render failed: {e}"));
            let mut counts = [0usize; 4];
            for (idx, px) in rgba.as_chunks::<4>().0.iter().enumerate() {
                assert_eq!(px[3], 255, "{shape:?} {label} pixel {idx} must be opaque");
                let b = band_index(px, &knpimi_bands, 1).unwrap_or_else(|| {
                    panic!(
                        "{shape:?} {label} pixel {idx} ({:?}) outside 4-band palette {knpimi_bands:?}",
                        &px[..3]
                    )
                });
                counts[b] += 1;
            }
            for (band_id, &count) in counts.iter().enumerate() {
                assert!(
                    count >= 100,
                    "{shape:?} {label} band {band_id} underrepresented: counts={counts:?}"
                );
            }
            if w == 640 {
                desktop_frames.push((shape, rgba));
            }
        }

        // 2. Seamless 360s loop: t=0.0 is bit-identical to t=360.0
        let f0 = render_offscreen_rgba(&cfg, 320, 180, 0.0, None).expect("t=0");
        let f360 = render_offscreen_rgba(&cfg, 320, 180, 360.0, None).expect("t=360");
        assert_eq!(
            f0, f360,
            "{shape:?}: frames at t=0.0 and t=360.0 must be bit-identical"
        );

        // 3. OLED Dark renders strictly within OLED Dark palette with substantial pure #000000
        let oled_cfg = CoreConfig {
            palette_preset: PalettePreset::OledDark,
            shape,
            logo_brand: LogoBrandSetting::None,
            ..Default::default()
        };
        let oled = render_offscreen_rgba(&oled_cfg, 320, 180, 6.0, None).expect("oled render");
        let mut pure_black = 0usize;
        for px in oled.as_chunks::<4>().0 {
            assert!(
                matches_any_band(px, &oled_bands, 1),
                "{shape:?} OLED pixel {:?} outside {oled_bands:?}",
                &px[..3]
            );
            if px[0] == 0 && px[1] == 0 && px[2] == 0 {
                pure_black += 1;
            }
        }
        assert!(
            pure_black > 500,
            "{shape:?} OLED Dark must render >500 pure #000000 pixels, found {pure_black}"
        );

        // 4. Interactive pointer orb visibly affects rendered output
        let no_orb = render_offscreen_rgba(&oled_cfg, 320, 180, 6.0, Some((0.2, 0.2, 0.0)))
            .expect("no orb");
        let with_orb = render_offscreen_rgba(&oled_cfg, 320, 180, 6.0, Some((0.2, 0.2, 1.0)))
            .expect("with orb");
        assert_ne!(
            no_orb, with_orb,
            "{shape:?}: pointer orb must visibly brighten frame"
        );
    }

    // 5. All 6 shapes are visually distinct from every other shape (>5% differing pixels)
    let total_pixels = (640 * 360) as usize;
    for i in 0..desktop_frames.len() {
        for j in (i + 1)..desktop_frames.len() {
            let (s_a, ref buf_a) = desktop_frames[i];
            let (s_b, ref buf_b) = desktop_frames[j];
            let diff_px = buf_a
                .as_chunks::<4>()
                .0
                .iter()
                .zip(buf_b.as_chunks::<4>().0.iter())
                .filter(|(a, b)| a != b)
                .count();
            let diff_ratio = diff_px as f64 / total_pixels as f64;
            assert!(
                diff_ratio > 0.05,
                "{s_a:?} and {s_b:?} are too similar: only {:.2}% pixels differ",
                diff_ratio * 100.0
            );
        }
    }
}
