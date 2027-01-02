use std::mem::size_of;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE,
    REG_SZ, REG_VALUE_TYPE,
};

const RUN_KEY_PATH: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE_NAME: PCWSTR = w!("SwirlWallpaper");

struct RegKeyGuard(HKEY);

impl Drop for RegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` was opened/created successfully and is closed exactly once.
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

pub fn is_enabled() -> bool {
    let mut hkey = HKEY::default();
    // SAFETY: Reading `HKCU\...\Run` into an initialized `HKEY` out-parameter.
    let err = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY_PATH, None, KEY_READ, &mut hkey) };
    if err != ERROR_SUCCESS {
        return false;
    }
    let _guard = RegKeyGuard(hkey);

    let mut value_type = REG_VALUE_TYPE::default();
    let mut byte_len: u32 = 0;
    let err = unsafe {
        RegQueryValueExW(
            hkey,
            VALUE_NAME,
            None,
            Some(&mut value_type),
            None,
            Some(&mut byte_len),
        )
    };
    if err != ERROR_SUCCESS || value_type != REG_SZ || byte_len < size_of::<u16>() as u32 {
        return false;
    }

    let mut buf = vec![0u8; byte_len as usize];
    let err = unsafe {
        RegQueryValueExW(
            hkey,
            VALUE_NAME,
            None,
            Some(&mut value_type),
            Some(buf.as_mut_ptr()),
            Some(&mut byte_len),
        )
    };
    if err != ERROR_SUCCESS || value_type != REG_SZ {
        return false;
    }

    let u16_count = (byte_len as usize) / 2;
    let wide: Vec<u16> = buf[..u16_count * 2]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    let text = String::from_utf16_lossy(&wide);
    !text.trim_matches('\0').trim().is_empty()
}

pub fn set_enabled(enabled: bool) -> Result<(), String> {
    if !enabled {
        let mut hkey = HKEY::default();
        let err =
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY_PATH, None, KEY_WRITE, &mut hkey) };
        if err == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        if err != ERROR_SUCCESS {
            return Err(format!("RegOpenKeyExW failed with error {}", err.0));
        }
        let _guard = RegKeyGuard(hkey);

        let del_err = unsafe { RegDeleteValueW(hkey, VALUE_NAME) };
        if del_err == ERROR_SUCCESS || del_err == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        return Err(format!("RegDeleteValueW failed with error {}", del_err.0));
    }

    let exe = std::env::current_exe()
        .map_err(|e| format!("failed to resolve current executable path: {e}"))?;
    let command = format!("\"{}\"", exe.display());
    let wide: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
    let mut bytes = Vec::with_capacity(wide.len() * 2);
    for unit in wide {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }

    let mut hkey = HKEY::default();
    let err = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            RUN_KEY_PATH,
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
    };
    if err != ERROR_SUCCESS {
        return Err(format!("RegCreateKeyExW failed with error {}", err.0));
    }
    let _guard = RegKeyGuard(hkey);

    let set_err = unsafe { RegSetValueExW(hkey, VALUE_NAME, None, REG_SZ, Some(&bytes)) };
    if set_err != ERROR_SUCCESS {
        return Err(format!("RegSetValueExW failed with error {}", set_err.0));
    }
    Ok(())
}
