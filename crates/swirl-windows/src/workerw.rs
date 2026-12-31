#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowNode {
    pub hwnd: usize,
    pub parent: Option<usize>,
    pub class_name: String,
    pub has_shelldll_defview_child: bool,
}

/// Resolves the window handle that should host the wallpaper child window across both
/// legacy Windows 10 / early Windows 11 and Windows 11 24H2+ `Progman`/`WorkerW` topologies.
pub fn resolve_wallpaper_parent(progman: usize, nodes: &[WindowNode]) -> Option<usize> {
    if progman == 0 {
        return None;
    }

    // Case B: Windows 11 24H2+ — SHELLDLL_DefView stays a direct child of Progman, and a
    // sibling WorkerW is created as a direct child of Progman below SHELLDLL_DefView.
    let progman_has_defview = nodes.iter().any(|n| {
        (n.hwnd == progman && n.has_shelldll_defview_child)
            || (n.parent == Some(progman) && n.class_name == "SHELLDLL_DefView")
    });
    if progman_has_defview {
        let mut seen_defview = false;
        let mut first_child_workerw = None;
        for node in nodes.iter().filter(|n| n.parent == Some(progman)) {
            if node.class_name == "SHELLDLL_DefView" {
                seen_defview = true;
                continue;
            }
            if node.class_name == "WorkerW" && !node.has_shelldll_defview_child && node.hwnd != 0 {
                if seen_defview {
                    return Some(node.hwnd);
                }
                if first_child_workerw.is_none() {
                    first_child_workerw = Some(node.hwnd);
                }
            }
        }
        if let Some(hwnd) = first_child_workerw {
            return Some(hwnd);
        }
    }

    // Case A: Legacy Windows 10 / early Windows 11 — top-level WorkerW #1 owns
    // SHELLDLL_DefView, and the next top-level empty WorkerW sibling receives the wallpaper.
    let mut seen_defview_workerw = false;
    for node in nodes.iter().filter(|n| n.parent.is_none()) {
        if node.class_name != "WorkerW" {
            continue;
        }
        if node.has_shelldll_defview_child {
            seen_defview_workerw = true;
            continue;
        }
        if seen_defview_workerw && node.hwnd != 0 {
            return Some(node.hwnd);
        }
    }

    // Case C: Missing WorkerW — fall back cleanly to Progman.
    Some(progman)
}

#[cfg(windows)]
mod win32 {
    use super::{resolve_wallpaper_parent, WindowNode};
    use windows::core::{w, BOOL, PCWSTR};
    use windows::Win32::Foundation::{HWND, LPARAM, TRUE, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, EnumWindows, FindWindowExW, FindWindowW, GetAncestor, GetClassNameW,
        SendMessageTimeoutW, GA_PARENT, SMTO_NORMAL,
    };

    const PROGMAN_SPAWN_WORKERW_MSG: u32 = 0x052C;

    pub fn window_class_name(hwnd: HWND) -> String {
        if hwnd.is_invalid() {
            return String::new();
        }
        let mut buf = [0u16; 256];
        // SAFETY: `buf` is valid writable memory of length 256 UTF-16 code units.
        let len = unsafe { GetClassNameW(hwnd, &mut buf) };
        if len <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..len as usize])
    }

    fn has_defview_child(hwnd: HWND) -> bool {
        // SAFETY: `hwnd` is a window handle discovered via Win32 enumeration.
        unsafe { FindWindowExW(Some(hwnd), None, w!("SHELLDLL_DefView"), PCWSTR::null()).is_ok() }
    }

    unsafe extern "system" fn enum_top_level_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let nodes = unsafe { &mut *(lparam.0 as *mut Vec<WindowNode>) };
        let class_name = window_class_name(hwnd);
        if class_name == "Progman" || class_name == "WorkerW" {
            nodes.push(WindowNode {
                hwnd: hwnd.0 as usize,
                parent: None,
                class_name,
                has_shelldll_defview_child: has_defview_child(hwnd),
            });
        }
        TRUE
    }

    struct ChildEnumCtx {
        progman: HWND,
        nodes: Vec<WindowNode>,
    }

    unsafe extern "system" fn enum_progman_children_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = unsafe { &mut *(lparam.0 as *mut ChildEnumCtx) };
        let parent = unsafe { GetAncestor(hwnd, GA_PARENT) };
        if parent == ctx.progman {
            let class_name = window_class_name(hwnd);
            if class_name == "SHELLDLL_DefView" || class_name == "WorkerW" {
                ctx.nodes.push(WindowNode {
                    hwnd: hwnd.0 as usize,
                    parent: Some(ctx.progman.0 as usize),
                    class_name,
                    has_shelldll_defview_child: has_defview_child(hwnd),
                });
            }
        }
        TRUE
    }

    fn collect_nodes(progman: HWND) -> Vec<WindowNode> {
        let mut nodes = Vec::new();
        // SAFETY: `nodes` outlives the synchronous `EnumWindows` call.
        let _ = unsafe {
            EnumWindows(
                Some(enum_top_level_proc),
                LPARAM(&mut nodes as *mut Vec<WindowNode> as isize),
            )
        };

        let mut child_ctx = ChildEnumCtx {
            progman,
            nodes: Vec::new(),
        };
        // SAFETY: `child_ctx` outlives the synchronous `EnumChildWindows` call.
        let _ = unsafe {
            EnumChildWindows(
                Some(progman),
                Some(enum_progman_children_proc),
                LPARAM(&mut child_ctx as *mut ChildEnumCtx as isize),
            )
        };
        nodes.extend(child_ctx.nodes);
        nodes
    }

    /// Sends the undocumented `0x052C` trigger to `Progman` and resolves the wallpaper host HWND.
    pub fn spawn_and_resolve_wallpaper_parent() -> Option<usize> {
        // SAFETY: Passing constant class name literal and null window title.
        let progman = unsafe { FindWindowW(w!("Progman"), PCWSTR::null()) }.ok()?;
        let progman_id = progman.0 as usize;

        let mut result: usize = 0;
        // SAFETY: `progman` is valid and `result` outlives the synchronous timeout call.
        unsafe {
            SendMessageTimeoutW(
                progman,
                PROGMAN_SPAWN_WORKERW_MSG,
                WPARAM(0xD),
                LPARAM(0x1),
                SMTO_NORMAL,
                1000,
                Some(&mut result),
            );
        }

        let nodes = collect_nodes(progman);
        let resolved = resolve_wallpaper_parent(progman_id, &nodes);
        if resolved.is_some_and(|hwnd| hwnd != progman_id) {
            return resolved;
        }

        // Some Windows 10 builds only split WorkerW after receiving (0, 0).
        unsafe {
            SendMessageTimeoutW(
                progman,
                PROGMAN_SPAWN_WORKERW_MSG,
                WPARAM(0),
                LPARAM(0),
                SMTO_NORMAL,
                1000,
                Some(&mut result),
            );
        }
        let nodes = collect_nodes(progman);
        resolve_wallpaper_parent(progman_id, &nodes)
    }
}

#[cfg(windows)]
pub use win32::{spawn_and_resolve_wallpaper_parent, window_class_name};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolves_legacy_win10_and_win11_24h2_topologies() {
        // Case A: legacy Win10 / early Win11 — top-level WorkerW #1 owns SHELLDLL_DefView,
        // next top-level sibling WorkerW #2 is empty.
        let legacy_nodes = vec![
            WindowNode {
                hwnd: 100,
                parent: None,
                class_name: "Progman".to_string(),
                has_shelldll_defview_child: false,
            },
            WindowNode {
                hwnd: 201,
                parent: None,
                class_name: "WorkerW".to_string(),
                has_shelldll_defview_child: true,
            },
            WindowNode {
                hwnd: 202,
                parent: None,
                class_name: "WorkerW".to_string(),
                has_shelldll_defview_child: false,
            },
        ];
        assert_eq!(resolve_wallpaper_parent(100, &legacy_nodes), Some(202));

        // Case B: Win11 24H2+ — SHELLDLL_DefView is a direct child of Progman,
        // and WorkerW #3 is a child of Progman below SHELLDLL_DefView.
        let win11_24h2_nodes = vec![
            WindowNode {
                hwnd: 100,
                parent: None,
                class_name: "Progman".to_string(),
                has_shelldll_defview_child: true,
            },
            WindowNode {
                hwnd: 300,
                parent: Some(100),
                class_name: "SHELLDLL_DefView".to_string(),
                has_shelldll_defview_child: false,
            },
            WindowNode {
                hwnd: 203,
                parent: Some(100),
                class_name: "WorkerW".to_string(),
                has_shelldll_defview_child: false,
            },
        ];
        assert_eq!(resolve_wallpaper_parent(100, &win11_24h2_nodes), Some(203));

        // Case C: missing WorkerW — fall back cleanly to Progman when valid, None when 0.
        let fallback_nodes = vec![WindowNode {
            hwnd: 100,
            parent: None,
            class_name: "Progman".to_string(),
            has_shelldll_defview_child: true,
        }];
        assert_eq!(resolve_wallpaper_parent(100, &fallback_nodes), Some(100));
        assert_eq!(resolve_wallpaper_parent(0, &fallback_nodes), None);
    }

    #[test]
    fn test_win11_24h2_prefers_workerw_after_shelldll_defview_and_ignores_unrelated() {
        let nodes = vec![
            WindowNode {
                hwnd: 100,
                parent: None,
                class_name: "Progman".to_string(),
                has_shelldll_defview_child: true,
            },
            WindowNode {
                hwnd: 200,
                parent: Some(100),
                class_name: "WorkerW".to_string(),
                has_shelldll_defview_child: false,
            },
            WindowNode {
                hwnd: 300,
                parent: Some(100),
                class_name: "SHELLDLL_DefView".to_string(),
                has_shelldll_defview_child: false,
            },
            WindowNode {
                hwnd: 204,
                parent: Some(100),
                class_name: "WorkerW".to_string(),
                has_shelldll_defview_child: false,
            },
        ];
        assert_eq!(resolve_wallpaper_parent(100, &nodes), Some(204));
    }
}
