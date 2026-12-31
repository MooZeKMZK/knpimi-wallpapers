#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl MonitorRect {
    pub fn width(&self) -> u32 {
        (i64::from(self.right) - i64::from(self.left)).max(0) as u32
    }

    pub fn height(&self) -> u32 {
        (i64::from(self.bottom) - i64::from(self.top)).max(0) as u32
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlViewport {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VirtualDesktopLayout {
    pub origin_x: i32,
    pub origin_y: i32,
    pub width: u32,
    pub height: u32,
    pub monitors: Vec<MonitorRect>,
}

impl VirtualDesktopLayout {
    pub fn from_monitors(monitors: Vec<MonitorRect>) -> Self {
        let valid: Vec<MonitorRect> = monitors
            .into_iter()
            .filter(|m| m.right > m.left && m.bottom > m.top)
            .collect();
        if valid.is_empty() {
            return Self {
                origin_x: 0,
                origin_y: 0,
                width: 0,
                height: 0,
                monitors: valid,
            };
        }

        let origin_x = valid.iter().map(|m| m.left).min().unwrap_or(0);
        let origin_y = valid.iter().map(|m| m.top).min().unwrap_or(0);
        let max_right = valid.iter().map(|m| m.right).max().unwrap_or(origin_x);
        let max_bottom = valid.iter().map(|m| m.bottom).max().unwrap_or(origin_y);
        let width = (i64::from(max_right) - i64::from(origin_x)).max(0) as u32;
        let height = (i64::from(max_bottom) - i64::from(origin_y)).max(0) as u32;

        Self {
            origin_x,
            origin_y,
            width,
            height,
            monitors: valid,
        }
    }

    /// Converts a top-down Win32 monitor rect into an OpenGL bottom-up viewport within the
    /// virtual desktop bounding box.
    pub fn gl_viewport_for(&self, idx: usize) -> GlViewport {
        let m = self.monitors[idx];
        let dx = i64::from(m.left) - i64::from(self.origin_x);
        let dy = i64::from(m.top) - i64::from(self.origin_y);
        let width = m.width();
        let height = m.height();
        let gl_y = i64::from(self.height) - (dy + i64::from(height));
        GlViewport {
            x: dx as i32,
            y: gl_y as i32,
            width,
            height,
        }
    }

    /// Maps a virtual-screen cursor position to `(monitor_index, u, v)` using top-down
    /// normalized `[0.0, 1.0]` coordinates matching `swirl.frag`'s `u_pointer`.
    pub fn cursor_to_monitor_uv(&self, cursor_x: i32, cursor_y: i32) -> Option<(usize, f32, f32)> {
        for (idx, m) in self.monitors.iter().enumerate() {
            if m.contains(cursor_x, cursor_y) {
                let u = (i64::from(cursor_x) - i64::from(m.left)) as f32 / m.width() as f32;
                let v = (i64::from(cursor_y) - i64::from(m.top)) as f32 / m.height() as f32;
                return Some((idx, u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)));
            }
        }
        None
    }
}

#[cfg(windows)]
mod win32 {
    use super::{MonitorRect, VirtualDesktopLayout};
    use std::mem::size_of;
    use windows::core::BOOL;
    use windows::Win32::Foundation::{LPARAM, RECT, TRUE};
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
    };

    unsafe extern "system" fn enum_monitor_proc(
        hmonitor: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let monitors = unsafe { &mut *(lparam.0 as *mut Vec<MonitorRect>) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(hmonitor, &mut info) }.as_bool() {
            let r = info.rcMonitor;
            monitors.push(MonitorRect {
                left: r.left,
                top: r.top,
                right: r.right,
                bottom: r.bottom,
            });
        }
        TRUE
    }

    /// Queries all active display monitors and computes their virtual desktop layout.
    pub fn query_monitors() -> VirtualDesktopLayout {
        let mut monitors = Vec::new();
        // SAFETY: `monitors` outlives the synchronous `EnumDisplayMonitors` call.
        let _ = unsafe {
            EnumDisplayMonitors(
                None,
                None,
                Some(enum_monitor_proc),
                LPARAM(&mut monitors as *mut Vec<MonitorRect> as isize),
            )
        };
        if monitors.is_empty() {
            let left = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
            let top = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
            let w = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
            let h = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };
            if w > 0 && h > 0 {
                monitors.push(MonitorRect {
                    left,
                    top,
                    right: left + w,
                    bottom: top + h,
                });
            }
        }
        VirtualDesktopLayout::from_monitors(monitors)
    }
}

#[cfg(windows)]
pub use win32::query_monitors;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_negative_origin_dual_monitor_gl_viewports_and_cursor_uv() {
        let portrait_left = MonitorRect {
            left: -1080,
            top: -200,
            right: 0,
            bottom: 1720,
        };
        let landscape_primary = MonitorRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let layout = VirtualDesktopLayout::from_monitors(vec![portrait_left, landscape_primary]);

        assert_eq!(layout.origin_x, -1080);
        assert_eq!(layout.origin_y, -200);
        assert_eq!(layout.width, 3000);
        assert_eq!(layout.height, 1920);

        assert_eq!(
            layout.gl_viewport_for(0),
            GlViewport {
                x: 0,
                y: 0,
                width: 1080,
                height: 1920,
            }
        );
        assert_eq!(
            layout.gl_viewport_for(1),
            GlViewport {
                x: 1080,
                y: 640,
                width: 1920,
                height: 1080,
            }
        );

        let (m0, u0, v0) = layout
            .cursor_to_monitor_uv(-540, 760)
            .expect("cursor (-540, 760) should hit portrait secondary");
        assert_eq!(m0, 0);
        assert!((u0 - 0.5).abs() < 1e-6);
        assert!((v0 - 0.5).abs() < 1e-6);

        let (m1, u1, v1) = layout
            .cursor_to_monitor_uv(960, 540)
            .expect("cursor (960, 540) should hit landscape primary");
        assert_eq!(m1, 1);
        assert!((u1 - 0.5).abs() < 1e-6);
        assert!((v1 - 0.5).abs() < 1e-6);

        // Outside the bounding region returns None.
        assert_eq!(layout.cursor_to_monitor_uv(1920, 540), None);
        assert_eq!(layout.cursor_to_monitor_uv(500, -100), None);
    }

    #[test]
    fn test_empty_monitors_layout_is_zeroed() {
        let layout = VirtualDesktopLayout::from_monitors(Vec::new());
        assert_eq!(layout.origin_x, 0);
        assert_eq!(layout.origin_y, 0);
        assert_eq!(layout.width, 0);
        assert_eq!(layout.height, 0);
        assert_eq!(layout.cursor_to_monitor_uv(0, 0), None);
    }
}
