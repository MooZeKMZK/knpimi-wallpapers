use crate::monitors::MonitorRect;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OcclusionSnapshot {
    pub session_locked: bool,
    pub quns_fullscreen_or_busy: bool,
    pub all_monitors_covered_by_foreground: bool,
}

pub fn should_pause(snapshot: &OcclusionSnapshot) -> bool {
    snapshot.session_locked
        || snapshot.quns_fullscreen_or_busy
        || snapshot.all_monitors_covered_by_foreground
}

pub fn is_desktop_window_class(class_name: &str) -> bool {
    matches!(
        class_name,
        "Progman" | "WorkerW" | "SHELLDLL_DefView" | "SysListView32"
    )
}

pub fn rects_cover_all_monitors(window: MonitorRect, monitors: &[MonitorRect]) -> bool {
    !monitors.is_empty()
        && monitors.iter().all(|m| {
            window.left <= m.left
                && window.top <= m.top
                && window.right >= m.right
                && window.bottom >= m.bottom
        })
}

#[cfg(windows)]
mod win32 {
    use super::{is_desktop_window_class, rects_cover_all_monitors, OcclusionSnapshot};
    use crate::monitors::{MonitorRect, VirtualDesktopLayout};
    use crate::workerw::window_class_name;
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::UI::Shell::{
        SHQueryUserNotificationState, QUNS_BUSY, QUNS_NOT_PRESENT, QUNS_PRESENTATION_MODE,
        QUNS_RUNNING_D3D_FULL_SCREEN,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, IsIconic, IsWindowVisible,
        WindowFromPoint, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
    };

    pub fn is_cursor_over_desktop(pt: POINT) -> bool {
        // SAFETY: `WindowFromPoint` takes a screen coordinate by value.
        let hwnd = unsafe { WindowFromPoint(pt) };
        if hwnd.is_invalid() {
            return false;
        }
        is_desktop_window_class(&window_class_name(hwnd))
    }

    pub fn probe_occlusion(
        layout: &VirtualDesktopLayout,
        session_locked_event: bool,
    ) -> OcclusionSnapshot {
        let mut session_locked = session_locked_event;
        let mut quns_fullscreen_or_busy = false;

        if let Ok(state) = unsafe { SHQueryUserNotificationState() } {
            if state == QUNS_NOT_PRESENT {
                session_locked = true;
            } else if state == QUNS_BUSY
                || state == QUNS_RUNNING_D3D_FULL_SCREEN
                || state == QUNS_PRESENTATION_MODE
            {
                quns_fullscreen_or_busy = true;
            }
        }

        let mut all_monitors_covered_by_foreground = false;
        let fg = unsafe { GetForegroundWindow() };
        if !fg.is_invalid()
            && unsafe { IsWindowVisible(fg) }.as_bool()
            && !unsafe { IsIconic(fg) }.as_bool()
        {
            let ex_style = unsafe { GetWindowLongPtrW(fg, GWL_EXSTYLE) } as u32;
            let is_tool_window = (ex_style & WS_EX_TOOLWINDOW.0) != 0;
            if !is_tool_window && !is_desktop_window_class(&window_class_name(fg)) {
                let mut rect = RECT::default();
                if unsafe { GetWindowRect(fg, &mut rect) }.is_ok() {
                    let fg_rect = MonitorRect {
                        left: rect.left,
                        top: rect.top,
                        right: rect.right,
                        bottom: rect.bottom,
                    };
                    all_monitors_covered_by_foreground =
                        rects_cover_all_monitors(fg_rect, &layout.monitors);
                }
            }
        }

        OcclusionSnapshot {
            session_locked,
            quns_fullscreen_or_busy,
            all_monitors_covered_by_foreground,
        }
    }
}

#[cfg(windows)]
pub use win32::{is_cursor_over_desktop, probe_occlusion};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fullscreen_lock_and_desktop_class_detection() {
        assert!(!should_pause(&OcclusionSnapshot::default()));
        assert!(should_pause(&OcclusionSnapshot {
            session_locked: true,
            ..Default::default()
        }));
        assert!(should_pause(&OcclusionSnapshot {
            quns_fullscreen_or_busy: true,
            ..Default::default()
        }));
        assert!(should_pause(&OcclusionSnapshot {
            all_monitors_covered_by_foreground: true,
            ..Default::default()
        }));

        assert!(is_desktop_window_class("Progman"));
        assert!(is_desktop_window_class("WorkerW"));
        assert!(is_desktop_window_class("SHELLDLL_DefView"));
        assert!(is_desktop_window_class("SysListView32"));
        assert!(!is_desktop_window_class("Chrome_WidgetWin_1"));
    }

    #[test]
    fn test_rects_cover_all_monitors() {
        let m1 = MonitorRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let m2 = MonitorRect {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1080,
        };
        assert!(!rects_cover_all_monitors(m1, &[]));
        assert!(rects_cover_all_monitors(m1, &[m1]));
        assert!(!rects_cover_all_monitors(m1, &[m1, m2]));
        assert!(rects_cover_all_monitors(
            MonitorRect {
                left: 0,
                top: 0,
                right: 3840,
                bottom: 1080,
            },
            &[m1, m2]
        ));
    }
}
