use std::ffi::c_void;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT,
    WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowExW, GetWindowLongPtrW,
    PostMessageW, RegisterClassExW, SetWindowLongPtrW, UnregisterClassW, CREATESTRUCTW,
    GWLP_USERDATA, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_NCCREATE, WNDCLASSEXW,
};

pub const SETTINGS_LOCK_NAME: &str = "swirl-wallpaper-settings";
pub const IPC_WINDOW_CLASS: PCWSTR = w!("SwirlWallpaperIpcClass");
pub const WM_SWIRL_RELOAD: u32 = WM_APP + 1;

pub struct DaemonMutexGuard(HANDLE);

impl Drop for DaemonMutexGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` is owned by this guard and closed exactly once.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// Acquires the single-instance daemon mutex. Returns `Ok(None)` if another instance already holds it.
pub fn acquire_daemon_mutex() -> Result<Option<DaemonMutexGuard>, String> {
    // SAFETY: Constant null-terminated wide string name; no security attributes needed.
    let handle = unsafe { CreateMutexW(None, false, w!("Local\\SwirlWallpaperDaemon")) }
        .map_err(|e| format!("CreateMutexW failed: {e}"))?;
    // SAFETY: Read immediately on the same thread after `CreateMutexW`.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            let _ = CloseHandle(handle);
        }
        return Ok(None);
    }
    Ok(Some(DaemonMutexGuard(handle)))
}

/// Finds the daemon's hidden message-only IPC window.
pub fn find_ipc_window() -> Option<HWND> {
    // SAFETY: `FindWindowExW` with `HWND_MESSAGE` explicitly searches message-only windows
    // (unlike `FindWindowW`, which skips them).
    let hwnd = unsafe { FindWindowExW(Some(HWND_MESSAGE), None, IPC_WINDOW_CLASS, PCWSTR::null()) }
        .ok()?;
    if hwnd.is_invalid() {
        None
    } else {
        Some(hwnd)
    }
}

/// Notifies a running wallpaper daemon to reload configuration from disk.
pub fn notify_reload() -> bool {
    let Some(hwnd) = find_ipc_window() else {
        return false;
    };
    unsafe { PostMessageW(Some(hwnd), WM_SWIRL_RELOAD, WPARAM(0), LPARAM(0)).is_ok() }
}

unsafe extern "system" fn ipc_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCCREATE => {
            let cs = unsafe { &*(lparam.0 as *const CREATESTRUCTW) };
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_SWIRL_RELOAD => {
            let target_raw = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
            if target_raw != 0 {
                let target = HWND(target_raw as *mut c_void);
                let _ = unsafe { PostMessageW(Some(target), WM_SWIRL_RELOAD, wparam, lparam) };
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

pub struct IpcWindow {
    hwnd: HWND,
    hinstance: HINSTANCE,
}

impl IpcWindow {
    pub fn create(target_hwnd: HWND) -> Result<Self, String> {
        let hmodule = unsafe { GetModuleHandleW(PCWSTR::null()) }
            .map_err(|e| format!("GetModuleHandleW failed: {e}"))?;
        let hinstance = HINSTANCE::from(hmodule);

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(ipc_wnd_proc),
            hInstance: hinstance,
            lpszClassName: IPC_WINDOW_CLASS,
            ..Default::default()
        };
        let atom = unsafe { RegisterClassExW(&wc) };
        if atom == 0 {
            return Err("RegisterClassExW failed for IPC window".to_string());
        }

        let hwnd = match unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                IPC_WINDOW_CLASS,
                w!("SwirlWallpaperIpc"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(hinstance),
                Some(target_hwnd.0 as *const c_void),
            )
        } {
            Ok(h) => h,
            Err(err) => {
                unsafe {
                    let _ = UnregisterClassW(IPC_WINDOW_CLASS, Some(hinstance));
                }
                return Err(format!("CreateWindowExW failed for IPC window: {err}"));
            }
        };

        Ok(Self { hwnd, hinstance })
    }
}

impl Drop for IpcWindow {
    fn drop(&mut self) {
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.hwnd);
            let _ = UnregisterClassW(IPC_WINDOW_CLASS, Some(self.hinstance));
        }
    }
}
