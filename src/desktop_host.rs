//! Desktop wallpaper window hosting (Windows 11 24H2/26300+ RaisedDesktop & classic WorkerW)
//! plus fullscreen/maximized & battery auto-pause detection.

use crate::win32::*;
use std::ptr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopHostMode {
    RaisedDesktop,
    ClassicWorkerW,
    FallbackBottom,
}

#[derive(Clone, Debug)]
pub struct DesktopHostInfo {
    pub mode: DesktopHostMode,
    pub progman: HWND,
    pub parent_hwnd: HWND,
    pub def_view: HWND,
    pub worker_w: HWND,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseReason {
    None,
    UserPaused,
    FullscreenApp,
    OnBattery,
}

/// Fraction of the primary monitor work area that must be covered by non-FastMeter
/// opaque windows before the desktop wallpaper automatically pauses and suspends.
const DESKTOP_COVER_THRESHOLD: f32 = 0.80;

/// Fraction of a desktop-layer widget that must be covered by opaque windows
/// before its background painting/polling suspends.
const WIDGET_COVER_THRESHOLD: f32 = 0.90;

/// Snapshot of desktop & per-widget occlusion from non-FastMeter windows.
#[derive(Clone, Debug, Default)]
pub struct OcclusionState {
    #[allow(dead_code)]
    pub work_rect: RECT,
    #[allow(dead_code)]
    pub desktop_coverage: f32,
    pub desktop_covered: bool,
    pub occluders: Vec<RECT>,
}

impl OcclusionState {
    /// Returns true if `rect` is substantially covered (>= 90%) by other apps' windows.
    pub fn is_rect_covered(&self, rect: RECT) -> bool {
        if self.occluders.is_empty() {
            return false;
        }
        rect_coverage_ratio(rect, &self.occluders) >= WIDGET_COVER_THRESHOLD
    }
}

/// Compute the exact union fraction (0.0..=1.0) of `target` covered by `occluders`
/// using a zero-allocation 16x16 cell bitmask so overlapping windows are never double-counted
/// while split-screen / tiled windows accurately combine.
pub fn rect_coverage_ratio(target: RECT, occluders: &[RECT]) -> f32 {
    let tw = target.right - target.left;
    let th = target.bottom - target.top;
    if tw <= 0 || th <= 0 || occluders.is_empty() {
        return 0.0;
    }

    const GRID: i32 = 16;
    let mut bits = [0u64; 4]; // 256 cells

    for r in occluders {
        let il = r.left.max(target.left);
        let it = r.top.max(target.top);
        let ir = r.right.min(target.right);
        let ib = r.bottom.min(target.bottom);
        if ir <= il || ib <= it {
            continue;
        }
        // Fast path: single occluder covers virtually the entire target.
        if il <= target.left + 2
            && it <= target.top + 2
            && ir >= target.right - 2
            && ib >= target.bottom - 2
        {
            return 1.0;
        }

        // Map [il, ir) and [it, ib) onto the 16x16 cell centers.
        // Cell cx has center at target.left + ((2*cx + 1) * tw) / (2 * GRID).
        let mut mark_any = false;
        for cy in 0..GRID {
            let py = target.top + ((2 * cy + 1) * th) / (2 * GRID);
            if py < it || py >= ib {
                continue;
            }
            let row_base = (cy * GRID) as usize;
            for cx in 0..GRID {
                let px = target.left + ((2 * cx + 1) * tw) / (2 * GRID);
                if px >= il && px < ir {
                    let idx = row_base + (cx as usize);
                    bits[idx >> 6] |= 1u64 << (idx & 63);
                    mark_any = true;
                }
            }
        }
        if mark_any && bits == [u64::MAX; 4] {
            return 1.0;
        }
    }

    let covered: u32 = bits.iter().map(|w| w.count_ones()).sum();
    (covered as f32) / 256.0
}

pub fn probe_desktop_host() -> DesktopHostInfo {
    probe_desktop_host_inner(true)
}

/// Read-only probe for CLI `--probe-desktop` that does not send `0x052C` to Explorer.
pub fn probe_desktop_host_readonly() -> DesktopHostInfo {
    probe_desktop_host_inner(false)
}

fn probe_desktop_host_inner(allow_split_msg: bool) -> DesktopHostInfo {
    let progman = find_progman();
    if allow_split_msg && progman != 0 {
        let mut res = 0usize;
        unsafe {
            SendMessageTimeoutW(
                progman,
                0x052C,
                0x0D,
                0x01,
                SMTO_NORMAL,
                1000,
                &mut res,
            );
        }
    }

    let width = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(800);
    let height = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(600);

    if progman == 0 {
        return DesktopHostInfo {
            mode: DesktopHostMode::FallbackBottom,
            progman: 0,
            parent_hwnd: 0,
            def_view: 0,
            worker_w: 0,
            width,
            height,
        };
    }

    let ex_style = unsafe { GetWindowLongPtrW(progman, GWL_EXSTYLE) } as DWORD;
    let is_raised = (ex_style & WS_EX_NOREDIRECTIONBITMAP) != 0;

    let def_view_cls = to_wide("SHELLDLL_DefView");
    let worker_cls = to_wide("WorkerW");

    if is_raised {
        let def_view = unsafe { FindWindowExW(progman, 0, def_view_cls.as_ptr(), ptr::null()) };
        let worker_w = unsafe { FindWindowExW(progman, 0, worker_cls.as_ptr(), ptr::null()) };
        return DesktopHostInfo {
            mode: DesktopHostMode::RaisedDesktop,
            progman,
            parent_hwnd: progman,
            def_view,
            worker_w,
            width,
            height,
        };
    }

    // Classic Windows 10 / pre-24H2 path: find top-level window owning SHELLDLL_DefView, then sibling WorkerW.
    let mut ctx = ClassicSearch {
        def_view_cls,
        def_view: 0,
        worker_w: 0,
    };
    unsafe {
        EnumWindows(enum_classic_desktop, &mut ctx as *mut ClassicSearch as LPARAM);
    }

    if ctx.worker_w != 0 {
        DesktopHostInfo {
            mode: DesktopHostMode::ClassicWorkerW,
            progman,
            parent_hwnd: ctx.worker_w,
            def_view: ctx.def_view,
            worker_w: ctx.worker_w,
            width,
            height,
        }
    } else {
        DesktopHostInfo {
            mode: DesktopHostMode::FallbackBottom,
            progman,
            parent_hwnd: 0,
            def_view: ctx.def_view,
            worker_w: 0,
            width,
            height,
        }
    }
}

pub fn attach_wallpaper_window(hwnd: HWND, info: &DesktopHostInfo) {
    unsafe {
        match info.mode {
            DesktopHostMode::RaisedDesktop => {
                // Child of Progman layered directly beneath SHELLDLL_DefView
                SetParent(hwnd, info.parent_hwnd);
                let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as DWORD;
                let new_style = (style & !WS_POPUP) | WS_CHILD | WS_VISIBLE;
                SetWindowLongPtrW(hwnd, GWL_STYLE, new_style as isize);
                SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);

                let insert_after = if info.def_view != 0 {
                    info.def_view
                } else {
                    HWND_BOTTOM
                };
                SetWindowPos(
                    hwnd,
                    insert_after,
                    0,
                    0,
                    info.width,
                    info.height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            DesktopHostMode::ClassicWorkerW => {
                SetParent(hwnd, info.parent_hwnd);
                let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as DWORD;
                let new_style = (style & !WS_POPUP) | WS_CHILD | WS_VISIBLE;
                SetWindowLongPtrW(hwnd, GWL_STYLE, new_style as isize);
                SetWindowPos(
                    hwnd,
                    HWND_TOP,
                    0,
                    0,
                    info.width,
                    info.height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            DesktopHostMode::FallbackBottom => {
                SetWindowPos(
                    hwnd,
                    HWND_BOTTOM,
                    0,
                    0,
                    info.width,
                    info.height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
    }
}

pub fn restore_desktop_wallpaper() {
    let owner = find_desktop_owner();
    if owner != 0 {
        unsafe {
            RedrawWindow(owner, ptr::null(), 0, RDW_INVALIDATE | RDW_ALLCHILDREN);
        }
    }
}

/// Find the top-level shell window hosting desktop icons (`Progman` on Win11 RaisedDesktop,
/// or `WorkerW` containing `SHELLDLL_DefView` on classic Windows 10) so desktop widgets
/// owned by it survive `Win + D` (Show Desktop).
pub fn find_desktop_owner() -> HWND {
    struct OwnerSearch {
        def_view_cls: Vec<u16>,
        owner: HWND,
    }
    unsafe extern "system" fn enum_owner(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let s = unsafe { &mut *(lparam as *mut OwnerSearch) };
        let dv = unsafe { FindWindowExW(hwnd, 0, s.def_view_cls.as_ptr(), ptr::null()) };
        if dv != 0 {
            s.owner = hwnd;
            return FALSE;
        }
        TRUE
    }
    let mut search = OwnerSearch {
        def_view_cls: to_wide("SHELLDLL_DefView"),
        owner: 0,
    };
    unsafe {
        EnumWindows(enum_owner, &mut search as *mut OwnerSearch as LPARAM);
    }
    if search.owner != 0 {
        return search.owner;
    }
    let shell = unsafe { GetShellWindow() };
    if shell != 0 {
        return shell;
    }
    find_progman()
}

pub fn check_pause_reason(
    user_paused: bool,
    pause_on_fullscreen: bool,
    pause_on_battery: bool,
) -> PauseReason {
    if user_paused {
        return PauseReason::UserPaused;
    }

    if pause_on_battery {
        let mut power = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut power) } != 0
            && (power.BatteryFlag & 128) == 0
            && power.ACLineStatus == 0
        {
            return PauseReason::OnBattery;
        }
    }

    if pause_on_fullscreen && is_desktop_covered() {
        return PauseReason::FullscreenApp;
    }

    PauseReason::None
}

/// Fast zero-allocation check for whether other apps cover the primary desktop screen.
pub fn is_desktop_covered() -> bool {
    scan_desktop_occlusion(false).desktop_covered
}

/// Full desktop + per-widget occlusion snapshot for suspending background work behind covered screens.
pub fn query_occlusion_state() -> OcclusionState {
    scan_desktop_occlusion(true)
}

fn primary_monitor_info() -> (isize, RECT, RECT) {
    let mon = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTONEAREST) };
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as DWORD,
        ..Default::default()
    };
    if mon != 0 && unsafe { GetMonitorInfoW(mon, &mut mi) } != 0 {
        return (mon, mi.rcMonitor, mi.rcWork);
    }
    let w = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(800);
    let h = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(600);
    let rc = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    (mon, rc, rc)
}

fn is_ignored_shell_or_overlay_class(cls: &str) -> bool {
    matches!(
        cls,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "TaskListThumbnailWnd"
            | "Windows.UI.Core.CoreWindow"
            | "CEF-OSC-WIDGET"
            | "EdgeUiInputTopWndClass"
            | "DummyDWMListenerWindow"
            | "ForegroundStaging"
            | "MultitaskingViewFrame"
            | "Xaml_WindowedPopupClass"
            | "Shell_InputSwitchTopLevelWindow"
            | "FastMeterWidgetClass"
            | "FastMeterWallpaperClass"
            | "FastMeterControlCenterClass"
            | "FastMeterGridOverlayClass"
            | "FastMeterTrayClass"
    )
}

fn get_visual_window_rect(hwnd: HWND) -> Option<RECT> {
    let mut rc = RECT::default();
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rc as *mut RECT as *mut std::ffi::c_void,
            std::mem::size_of::<RECT>() as DWORD,
        )
    };
    if hr == 0 && rc.right > rc.left && rc.bottom > rc.top {
        return Some(rc);
    }
    if unsafe { GetWindowRect(hwnd, &mut rc) } != 0 && rc.right > rc.left && rc.bottom > rc.top {
        Some(rc)
    } else {
        None
    }
}

fn scan_desktop_occlusion(collect_rects: bool) -> OcclusionState {
    let (primary_mon, mon_rc, work_rc) = primary_monitor_info();

    // Exclusive fullscreen / D3D presentation / busy mode fast path.
    let mut quns = 0i32;
    if unsafe { SHQueryUserNotificationState(&mut quns) } == 0
        && (quns == 2 || quns == 3 || quns == 4)
    {
        return OcclusionState {
            work_rect: work_rc,
            desktop_coverage: 1.0,
            desktop_covered: true,
            occluders: if collect_rects { vec![mon_rc] } else { Vec::new() },
        };
    }

    struct ScanCtx {
        our_pid: DWORD,
        desktop_owner: HWND,
        primary_mon: isize,
        work_rect: RECT,
        work_w: i32,
        work_h: i32,
        collect_rects: bool,
        any_zoomed: bool,
        bits: [u64; 4],
        occluders: Vec<RECT>,
    }

    unsafe extern "system" fn enum_occluders(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = unsafe { &mut *(lparam as *mut ScanCtx) };
        if hwnd == 0 {
            return TRUE;
        }
        // Reached the desktop shell layer in top-to-bottom Z-order: nothing below can cover it.
        if ctx.desktop_owner != 0 && hwnd == ctx.desktop_owner {
            return FALSE;
        }

        if unsafe { IsWindowVisible(hwnd) } == 0 || unsafe { IsIconic(hwnd) } != 0 {
            return TRUE;
        }

        let mut pid: DWORD = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid == ctx.our_pid {
            return TRUE;
        }

        // Skip cloaked UWP/virtual-desktop windows that report IsWindowVisible == TRUE.
        let mut cloaked: DWORD = 0;
        let hr_cloak = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                &mut cloaked as *mut DWORD as *mut std::ffi::c_void,
                std::mem::size_of::<DWORD>() as DWORD,
            )
        };
        if hr_cloak == 0 && cloaked != 0 {
            return TRUE;
        }

        // Ignore transparent click-through overlays, non-activating overlays (e.g. GeForce Overlay),
        // and floating tool windows unless explicitly marked WS_EX_APPWINDOW.
        let ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as DWORD;
        if (ex & (WS_EX_TRANSPARENT | WS_EX_NOACTIVATE)) != 0 {
            return TRUE;
        }
        if (ex & WS_EX_TOOLWINDOW) != 0 && (ex & WS_EX_APPWINDOW) == 0 {
            return TRUE;
        }
        if (ex & WS_EX_LAYERED) != 0 {
            let mut alpha: BYTE = 0;
            let mut flags: DWORD = 0;
            let ok = unsafe {
                GetLayeredWindowAttributes(hwnd, ptr::null_mut(), &mut alpha, &mut flags)
            };
            // Per-pixel alpha layered overlays (UpdateLayeredWindow) or translucent windows
            // do not solidly occlude the desktop.
            if ok == 0 || (flags & LWA_ALPHA) == 0 || alpha < 220 {
                return TRUE;
            }
        }

        let cls = window_class_name(hwnd);
        if is_ignored_shell_or_overlay_class(&cls) {
            return TRUE;
        }

        let Some(rc) = get_visual_window_rect(hwnd) else {
            return TRUE;
        };
        let w = rc.right - rc.left;
        let h = rc.bottom - rc.top;
        if w < 48 || h < 48 {
            return TRUE;
        }

        // Only evaluate windows overlapping the primary monitor's work area.
        let il = rc.left.max(ctx.work_rect.left);
        let it = rc.top.max(ctx.work_rect.top);
        let ir = rc.right.min(ctx.work_rect.right);
        let ib = rc.bottom.min(ctx.work_rect.bottom);
        if ir <= il || ib <= it {
            return TRUE;
        }

        if ctx.collect_rects {
            ctx.occluders.push(rc);
        }

        if unsafe { IsZoomed(hwnd) } != 0 {
            let wmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
            if ctx.primary_mon == 0 || wmon == ctx.primary_mon {
                ctx.any_zoomed = true;
                ctx.bits = [u64::MAX; 4];
                if !ctx.collect_rects {
                    return FALSE;
                }
                return TRUE;
            }
        }

        if ctx.bits != [u64::MAX; 4] {
            if il <= ctx.work_rect.left + 4
                && it <= ctx.work_rect.top + 4
                && ir >= ctx.work_rect.right - 4
                && ib >= ctx.work_rect.bottom - 4
            {
                ctx.bits = [u64::MAX; 4];
                if !ctx.collect_rects {
                    return FALSE;
                }
            } else {
                const GRID: i32 = 16;
                for cy in 0..GRID {
                    let py = ctx.work_rect.top + ((2 * cy + 1) * ctx.work_h) / (2 * GRID);
                    if py < it || py >= ib {
                        continue;
                    }
                    let row_base = (cy * GRID) as usize;
                    for cx in 0..GRID {
                        let px = ctx.work_rect.left + ((2 * cx + 1) * ctx.work_w) / (2 * GRID);
                        if px >= il && px < ir {
                            let idx = row_base + (cx as usize);
                            ctx.bits[idx >> 6] |= 1u64 << (idx & 63);
                        }
                    }
                }
            }
        }

        TRUE
    }

    let mut ctx = ScanCtx {
        our_pid: unsafe { GetCurrentProcessId() },
        desktop_owner: find_desktop_owner(),
        primary_mon,
        work_rect: work_rc,
        work_w: (work_rc.right - work_rc.left).max(1),
        work_h: (work_rc.bottom - work_rc.top).max(1),
        collect_rects,
        any_zoomed: false,
        bits: [0u64; 4],
        occluders: Vec::new(),
    };

    unsafe {
        EnumWindows(enum_occluders, &mut ctx as *mut ScanCtx as LPARAM);
    }

    let covered_cells: u32 = ctx.bits.iter().map(|w| w.count_ones()).sum();
    let coverage = (covered_cells as f32) / 256.0;
    let desktop_covered = ctx.any_zoomed || coverage >= DESKTOP_COVER_THRESHOLD;

    OcclusionState {
        work_rect: work_rc,
        desktop_coverage: coverage,
        desktop_covered,
        occluders: ctx.occluders,
    }
}

fn find_progman() -> HWND {
    let cls = to_wide("Progman");
    let h = unsafe { FindWindowW(cls.as_ptr(), ptr::null()) };
    if h != 0 {
        return h;
    }
    let mut found: HWND = 0;
    unsafe {
        EnumWindows(enum_find_progman, &mut found as *mut HWND as LPARAM);
    }
    found
}

unsafe extern "system" fn enum_find_progman(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if window_class_name(hwnd) == "Progman" {
        unsafe { *(lparam as *mut HWND) = hwnd };
        return FALSE;
    }
    TRUE
}

struct ClassicSearch {
    def_view_cls: Vec<u16>,
    def_view: HWND,
    worker_w: HWND,
}

unsafe extern "system" fn enum_classic_desktop(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = unsafe { &mut *(lparam as *mut ClassicSearch) };
    let dv = unsafe { FindWindowExW(hwnd, 0, ctx.def_view_cls.as_ptr(), ptr::null()) };
    if dv != 0 {
        ctx.def_view = dv;
        let worker_cls = to_wide("WorkerW");
        ctx.worker_w = unsafe { FindWindowExW(0, hwnd, worker_cls.as_ptr(), ptr::null()) };
        return FALSE;
    }
    TRUE
}

fn window_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if len > 0 {
        String::from_utf16_lossy(&buf[..len as usize])
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_rect(l: i32, t: i32, r: i32, b: i32) -> RECT {
        RECT {
            left: l,
            top: t,
            right: r,
            bottom: b,
        }
    }

    #[test]
    fn test_occlusion_coverage_single_and_split_screen() {
        let work = mk_rect(0, 0, 1920, 1152);
        // Empty desktop
        assert_eq!(rect_coverage_ratio(work, &[]), 0.0);

        // Single small window (~25% area) does not trigger cover threshold
        let small = mk_rect(100, 100, 1060, 676);
        let small_cov = rect_coverage_ratio(work, &[small]);
        assert!(small_cov > 0.20 && small_cov < 0.35, "small_cov={small_cov}");

        // Overlapping duplicate small windows must NOT double-count
        let dup_cov = rect_coverage_ratio(work, &[small, small, small]);
        assert!((dup_cov - small_cov).abs() < 0.001, "dup_cov={dup_cov} vs {small_cov}");

        // Side-by-side 50/50 split screen covers 100% of the desktop
        let left_half = mk_rect(0, 0, 960, 1152);
        let right_half = mk_rect(960, 0, 1920, 1152);
        let split_cov = rect_coverage_ratio(work, &[left_half, right_half]);
        assert!(split_cov >= 0.99, "split_cov={split_cov}");
    }

    #[test]
    fn test_widget_occlusion_covered_vs_uncovered() {
        let work = mk_rect(0, 0, 1920, 1152);
        let left_window = mk_rect(0, 0, 1200, 1152);
        let occ = OcclusionState {
            work_rect: work,
            desktop_coverage: rect_coverage_ratio(work, &[left_window]),
            desktop_covered: false,
            occluders: vec![left_window],
        };

        // Widget on the left is hidden behind the window
        let left_widget = mk_rect(40, 40, 320, 180);
        assert!(occ.is_rect_covered(left_widget));

        // Widget on the right edge is still visible -> keeps ticking!
        let right_widget = mk_rect(1600, 40, 1880, 280);
        assert!(!occ.is_rect_covered(right_widget));
    }

    #[test]
    #[ignore = "requires interactive Windows Explorer desktop session"]
    fn test_desktop_owner_keeps_owned_popup_above_owner() {
        let owner = find_desktop_owner();
        if owner == 0 {
            return;
        }
        let hinst = unsafe { GetModuleHandleW(ptr::null()) };
        let cls = to_wide("Static");
        let title = to_wide("FastMeterOwnerTest");
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                cls.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                0,
                0,
                16,
                16,
                owner,
                0,
                hinst,
                ptr::null(),
            )
        };
        assert_ne!(hwnd, 0);
        unsafe {
            SetWindowPos(hwnd, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }

        // Verify HWND_BOTTOM on an owned WS_POPUP still stays strictly above `owner` in Z-order.
        let mut cur = unsafe { GetTopWindow(0) };
        let mut idx = 0usize;
        let mut widget_idx = None;
        let mut owner_idx = None;
        while cur != 0 && idx < 2000 {
            if cur == hwnd {
                widget_idx = Some(idx);
            } else if cur == owner {
                owner_idx = Some(idx);
            }
            cur = unsafe { GetWindow(cur, 2 /* GW_HWNDNEXT */) };
            idx += 1;
        }
        unsafe { DestroyWindow(hwnd) };
        if let (Some(wi), Some(oi)) = (widget_idx, owner_idx) {
            assert!(wi < oi, "owned widget Z-order ({wi}) must remain above desktop owner ({oi})");
        }
    }
}
