use crate::startup;
use std::ffi::c_void;
use std::mem::size_of;
use swirl_core::config::{
    BackgroundShape, CoreConfig, FpsMode, LogoBrandSetting, LogoLanguage, PalettePreset,
};
use swirl_core::icon::tray_icon_rgba32;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, TRUE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos,
    PostMessageW, SetForegroundWindow, TrackPopupMenu, HICON, HMENU, ICONINFO, MF_CHECKED,
    MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP,
};

pub const WM_TRAY_ICON: u32 = WM_APP + 2;
const TRAY_ICON_ID: u32 = 1;

const ID_SETTINGS: u32 = 1001;
const ID_PRESET_BASE: u32 = 1100;
const ID_SHAPE_BASE: u32 = 1150;
const ID_BRAND_BASE: u32 = 1200;
const ID_LANG_BASE: u32 = 1300;
const ID_FPS_BASE: u32 = 1400;
const ID_STARTUP: u32 = 1500;
const ID_QUIT: u32 = 1600;

const PRESET_OPTIONS: &[(PalettePreset, &str)] = &[
    (PalettePreset::Knpimi, "KNPiMI"),
    (PalettePreset::Webdev, "WebDev"),
    (PalettePreset::DataAi, "Data&AI"),
    (PalettePreset::Cybersec, "CyberSec"),
    (PalettePreset::OledDark, "OLED Dark"),
    (PalettePreset::Custom, "Custom"),
];

const SHAPE_OPTIONS: &[(BackgroundShape, &str)] = &[
    (BackgroundShape::Swirl, "Swirl"),
    (BackgroundShape::Spiral, "Spiral"),
    (BackgroundShape::Warped, "Warped"),
    (BackgroundShape::Moire, "Moire"),
    (BackgroundShape::Metaballs, "Metaballs"),
    (BackgroundShape::Aurora, "Aurora"),
];

const BRAND_OPTIONS: &[(LogoBrandSetting, &str)] = &[
    (LogoBrandSetting::Auto, "Auto"),
    (LogoBrandSetting::Knpimi, "KNPiMI"),
    (LogoBrandSetting::Webdev, "WebDev"),
    (LogoBrandSetting::DataAi, "Data&AI"),
    (LogoBrandSetting::Cybersec, "CyberSec"),
    (LogoBrandSetting::None, "None"),
];

const LANGUAGE_OPTIONS: &[(LogoLanguage, &str)] = &[
    (LogoLanguage::Pl, "PL"),
    (LogoLanguage::En, "EN"),
];

const FPS_OPTIONS: &[(FpsMode, &str)] = &[
    (FpsMode::Auto, "Auto"),
    (FpsMode::Fps15, "15 FPS"),
    (FpsMode::Fps30, "30 FPS"),
    (FpsMode::Fps60, "60 FPS"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    OpenSettings,
    SetPreset(PalettePreset),
    SetShape(BackgroundShape),
    SetBrand(LogoBrandSetting),
    SetLanguage(LogoLanguage),
    SetFps(FpsMode),
    ToggleStartup,
    Quit,
}

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn create_hicon_from_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<HICON, String> {
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32), // top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits_ptr: *mut c_void = std::ptr::null_mut();
    let hbm_color = unsafe { CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0) }
        .map_err(|e| format!("CreateDIBSection failed for tray icon: {e}"))?;
    if bits_ptr.is_null() {
        unsafe {
            let _ = DeleteObject(HGDIOBJ::from(hbm_color));
        }
        return Err("CreateDIBSection returned null pixel buffer".to_string());
    }

    let pixel_count = (width as usize) * (height as usize);
    let dst = unsafe { std::slice::from_raw_parts_mut(bits_ptr as *mut u8, pixel_count * 4) };
    for (src_px, dst_px) in rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(dst.as_chunks_mut::<4>().0.iter_mut())
    {
        // Win32 32-bpp DIB expects BGRA byte order.
        dst_px[0] = src_px[2];
        dst_px[1] = src_px[1];
        dst_px[2] = src_px[0];
        dst_px[3] = src_px[3];
    }

    let mask_stride = width.div_ceil(16) * 2;
    let mask_bytes = vec![0u8; (mask_stride * height) as usize];
    let hbm_mask = unsafe {
        CreateBitmap(
            width as i32,
            height as i32,
            1,
            1,
            Some(mask_bytes.as_ptr().cast()),
        )
    };
    if hbm_mask.is_invalid() {
        unsafe {
            let _ = DeleteObject(HGDIOBJ::from(hbm_color));
        }
        return Err("CreateBitmap failed for tray icon mask".to_string());
    }

    let icon_info = ICONINFO {
        fIcon: TRUE,
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: hbm_mask,
        hbmColor: hbm_color,
    };
    let hicon_res = unsafe { CreateIconIndirect(&icon_info) };
    unsafe {
        let _ = DeleteObject(HGDIOBJ::from(hbm_mask));
        let _ = DeleteObject(HGDIOBJ::from(hbm_color));
    }
    hicon_res.map_err(|e| format!("CreateIconIndirect failed for tray icon: {e}"))
}

fn append_radio_submenu<T: Copy + PartialEq>(
    parent: HMENU,
    title: &str,
    options: &[(T, &str)],
    current: T,
    base_id: u32,
) -> Result<(), String> {
    let sub = unsafe { CreatePopupMenu() }.map_err(|e| format!("CreatePopupMenu failed: {e}"))?;
    for (idx, &(value, label)) in options.iter().enumerate() {
        let wide = to_wide_null(label);
        let flags = MF_STRING | if value == current { MF_CHECKED } else { MF_UNCHECKED };
        unsafe {
            AppendMenuW(sub, flags, (base_id + idx as u32) as usize, PCWSTR::from_raw(wide.as_ptr()))
        }
        .map_err(|e| {
            unsafe {
                let _ = DestroyMenu(sub);
            }
            format!("AppendMenuW failed for `{label}`: {e}")
        })?;
    }
    let title_wide = to_wide_null(title);
    unsafe {
        AppendMenuW(
            parent,
            MF_POPUP,
            sub.0 as usize,
            PCWSTR::from_raw(title_wide.as_ptr()),
        )
    }
    .map_err(|e| {
        unsafe {
            let _ = DestroyMenu(sub);
        }
        format!("AppendMenuW failed for submenu `{title}`: {e}")
    })
}

fn action_from_command(cmd: u32) -> Option<TrayAction> {
    if cmd == ID_SETTINGS {
        return Some(TrayAction::OpenSettings);
    }
    if cmd == ID_STARTUP {
        return Some(TrayAction::ToggleStartup);
    }
    if cmd == ID_QUIT {
        return Some(TrayAction::Quit);
    }
    if (ID_PRESET_BASE..ID_PRESET_BASE + PRESET_OPTIONS.len() as u32).contains(&cmd) {
        return Some(TrayAction::SetPreset(
            PRESET_OPTIONS[(cmd - ID_PRESET_BASE) as usize].0,
        ));
    }
    if (ID_SHAPE_BASE..ID_SHAPE_BASE + SHAPE_OPTIONS.len() as u32).contains(&cmd) {
        return Some(TrayAction::SetShape(
            SHAPE_OPTIONS[(cmd - ID_SHAPE_BASE) as usize].0,
        ));
    }
    if (ID_BRAND_BASE..ID_BRAND_BASE + BRAND_OPTIONS.len() as u32).contains(&cmd) {
        return Some(TrayAction::SetBrand(
            BRAND_OPTIONS[(cmd - ID_BRAND_BASE) as usize].0,
        ));
    }
    if (ID_LANG_BASE..ID_LANG_BASE + LANGUAGE_OPTIONS.len() as u32).contains(&cmd) {
        return Some(TrayAction::SetLanguage(
            LANGUAGE_OPTIONS[(cmd - ID_LANG_BASE) as usize].0,
        ));
    }
    if (ID_FPS_BASE..ID_FPS_BASE + FPS_OPTIONS.len() as u32).contains(&cmd) {
        return Some(TrayAction::SetFps(
            FPS_OPTIONS[(cmd - ID_FPS_BASE) as usize].0,
        ));
    }
    None
}

pub struct TrayIcon {
    hwnd: HWND,
    hicon: HICON,
    nid: NOTIFYICONDATAW,
}

impl TrayIcon {
    pub fn new(hwnd: HWND) -> Result<Self, String> {
        let (w, h, rgba) = tray_icon_rgba32()?;
        let hicon = create_hicon_from_rgba(w, h, &rgba)?;

        let mut nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY_ICON,
            hIcon: hicon,
            ..Default::default()
        };
        let tip = to_wide_null("Swirl Wallpaper");
        let len = tip.len().min(nid.szTip.len());
        nid.szTip[..len].copy_from_slice(&tip[..len]);

        if !unsafe { Shell_NotifyIconW(NIM_ADD, &nid) }.as_bool() {
            unsafe {
                let _ = DestroyIcon(hicon);
            }
            return Err("Shell_NotifyIconW(NIM_ADD) failed".to_string());
        }

        Ok(Self { hwnd, hicon, nid })
    }

    /// Re-registers the tray icon after Explorer restarts (`TaskbarCreated`).
    pub fn re_add(&self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &self.nid);
        }
    }

    /// Builds and displays the Win32 context menu at the cursor position.
    pub fn show_menu(&self, config: &CoreConfig) -> Result<Option<TrayAction>, String> {
        let menu = unsafe { CreatePopupMenu() }.map_err(|e| format!("CreatePopupMenu failed: {e}"))?;
        let build = (|| -> Result<(), String> {
            unsafe { AppendMenuW(menu, MF_STRING, ID_SETTINGS as usize, w!("Settings…")) }
                .map_err(|e| format!("AppendMenuW(Settings) failed: {e}"))?;
            unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) }
                .map_err(|e| format!("AppendMenuW(sep) failed: {e}"))?;

            append_radio_submenu(menu, "Preset", PRESET_OPTIONS, config.palette_preset, ID_PRESET_BASE)?;
            append_radio_submenu(menu, "Shape", SHAPE_OPTIONS, config.shape, ID_SHAPE_BASE)?;
            append_radio_submenu(menu, "Club Logo", BRAND_OPTIONS, config.logo_brand, ID_BRAND_BASE)?;
            append_radio_submenu(menu, "Language", LANGUAGE_OPTIONS, config.logo_language, ID_LANG_BASE)?;
            append_radio_submenu(menu, "FPS Mode", FPS_OPTIONS, config.fps_mode, ID_FPS_BASE)?;

            unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) }
                .map_err(|e| format!("AppendMenuW(sep) failed: {e}"))?;
            let startup_flags = MF_STRING
                | if startup::is_enabled() {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
            unsafe {
                AppendMenuW(menu, startup_flags, ID_STARTUP as usize, w!("Start with Windows"))
            }
            .map_err(|e| format!("AppendMenuW(Start with Windows) failed: {e}"))?;
            unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) }
                .map_err(|e| format!("AppendMenuW(sep) failed: {e}"))?;
            unsafe { AppendMenuW(menu, MF_STRING, ID_QUIT as usize, w!("Quit")) }
                .map_err(|e| format!("AppendMenuW(Quit) failed: {e}"))?;
            Ok(())
        })();

        if let Err(err) = build {
            unsafe {
                let _ = DestroyMenu(menu);
            }
            return Err(err);
        }

        let mut pt = POINT::default();
        let _ = unsafe { GetCursorPos(&mut pt) };
        unsafe {
            let _ = SetForegroundWindow(self.hwnd);
        }
        let cmd = unsafe {
            TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_LEFTALIGN | TPM_NONOTIFY | TPM_RETURNCMD,
                pt.x,
                pt.y,
                None,
                self.hwnd,
                None,
            )
        };
        unsafe {
            let _ = PostMessageW(Some(self.hwnd), 0, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
        }

        let cmd_id = cmd.0.max(0) as u32;
        Ok(action_from_command(cmd_id))
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.nid);
            let _ = DestroyIcon(self.hicon);
        }
    }
}
