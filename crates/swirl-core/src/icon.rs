use image::imageops::{resize, FilterType};
use image::ImageFormat;

const SYGNET_PNG: &[u8] = include_bytes!("../../../assets/logos/knpimi_sygnet.png");
const TRAY_ICON_SIZE: u32 = 32;

/// Decodes the embedded sygnet PNG and resizes it to a `32×32` RGBA8 buffer.
pub fn tray_icon_rgba32() -> Result<(u32, u32, Vec<u8>), String> {
    let img = image::load_from_memory_with_format(SYGNET_PNG, ImageFormat::Png)
        .map_err(|e| format!("failed to decode embedded knpimi_sygnet.png: {e}"))?
        .to_rgba8();
    let resized = resize(&img, TRAY_ICON_SIZE, TRAY_ICON_SIZE, FilterType::Lanczos3);
    Ok((TRAY_ICON_SIZE, TRAY_ICON_SIZE, resized.into_raw()))
}

/// Decodes the embedded sygnet PNG and returns a `32×32` network-byte-order ARGB32 buffer
/// suitable for D-Bus StatusNotifierItem (`IconPixmap`).
pub fn tray_icon_argb32() -> Result<(i32, i32, Vec<u8>), String> {
    let (w, h, rgba) = tray_icon_rgba32()?;
    let mut argb = Vec::with_capacity(rgba.len());
    for &[r, g, b, a] in rgba.as_chunks::<4>().0 {
        argb.extend_from_slice(&[a, r, g, b]);
    }
    Ok((w as i32, h as i32, argb))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tray_icon_rgba_and_argb_dimensions_and_non_empty() {
        let (rw, rh, rgba) = tray_icon_rgba32().expect("tray_icon_rgba32 should succeed");
        assert_eq!((rw, rh), (32, 32));
        assert_eq!(rgba.len(), 32 * 32 * 4);
        let non_transparent = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] > 0)
            .count();
        assert!(
            non_transparent > 50,
            "expected >50 non-transparent pixels, got {non_transparent}"
        );

        let (aw, ah, argb) = tray_icon_argb32().expect("tray_icon_argb32 should succeed");
        assert_eq!((aw, ah), (32, 32));
        assert_eq!(argb.len(), 32 * 32 * 4);
        for (i, (src, dst)) in rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(argb.as_chunks::<4>().0.iter())
            .enumerate()
        {
            assert_eq!(
                dst,
                &[src[3], src[0], src[1], src[2]],
                "pixel {i} ARGB mismatch"
            );
        }
    }
}
