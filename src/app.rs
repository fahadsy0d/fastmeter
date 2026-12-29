//! Widget window manager, system tray, context menus, drag persistence, and autostart.

use crate::audio::{AudioBands, AudioWatcher};
use crate::control_center::{
    render_control_center, CcAction, CcTab, CcViewModel, ControlCenterWindow, CC_CLASS, CC_HEIGHT,
    CC_WIDTH,
};
use crate::d2d::{load_windows_desktop_wallpaper_thumb, GlassBackdrop};
use crate::devices::DeviceWatcher;
use crate::grid::{
    compute_auto_arrange, compute_snap, query_monitor_rects_for_point, query_work_area_for_hwnd,
    query_work_area_for_point, GridOverlay, SnapRect, GRID_OVERLAY_CLASS,
};
use crate::ini::{load_skins_from_dir, update_widget_keys_in_ini};
use crate::media::{send_media_action, MediaAction, MediaWatcher};
use crate::metrics::{evaluate_measures, MeasureSample, SnapshotContext, SystemSampler};
use crate::presets::{
    apply_user_preset, delete_user_preset, load_user_presets, save_user_preset, UserPreset,
};
use crate::renderer::{render_skin_with_backdrop, RenderCache};
use crate::skin::{ButtonAction, Color, MeasureKind, MeterKind, PositionMode, SkinConfig};
use crate::studio::{json_escape, StudioCommand, StudioServer};
use crate::styles::{
    apply_custom_color_to_ini, apply_palette_to_ini, apply_widget_color_slot_to_ini,
    build_look_skins, build_widget_variant_ini, extract_wallpaper_palette, is_builtin_shader,
    pick_wallpaper_file, read_widget_colors_from_ini, render_color_wheel_thumb,
    render_shader_thumb, render_widget_variant_preview, sample_color_wheel, StyleTag, ThumbCache,
    ThumbImage, WallpaperPalette, WidgetCategory, WidgetSize, DESKTOP_LOOKS, FONT_CHOICES,
    WIDGET_VARIANTS,
};
use crate::updater::{UpdateController, UpdateStatus};
use crate::wallpaper::{list_wallpapers, WallpaperManager};
use crate::win32::*;
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr;
use std::sync::Arc;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const TASK_NAME: &str = "FastMeter";

const WIDGET_CLASS: &str = "FastMeterWidgetClass";
pub const TRAY_CLASS: &str = "FastMeterTrayClass";
const TRAY_ICON_ID: UINT = 1;
const TIMER_WIDGET_UPDATE: usize = 1;
const TIMER_POST_BOOT_REFRESH: usize = 2;
const TIMER_MEDIA_NUDGE: usize = 3;
const TIMER_AUTO_UPDATE_INIT: usize = 4;
const TIMER_AUTO_UPDATE_PERIODIC: usize = 5;
const TIMER_POST_BOOT_TRIM: usize = 6;
const TIMER_STUDIO_IDLE_CHECK: usize = 7;

const HOTKEY_PEEK: i32 = 1;
const HOTKEY_TOGGLE_HIDE: i32 = 2;
const HOTKEY_PEEK_ALT: i32 = 3;
const HOTKEY_WP_PAUSE: i32 = 4;
const HOTKEY_CONTROL_CENTER: i32 = 5;
const HOTKEY_NEXT_PRESET: i32 = 6;

// Menu command IDs
const CMD_RELOAD: usize = 1001;
const CMD_LOCK_ALL: usize = 1002;
const CMD_OPEN_SKINS: usize = 1003;
const CMD_AUTOSTART: usize = 1004;
const CMD_LOGON_TASK: usize = 1008;
const CMD_PEEK: usize = 1009;
const CMD_TOGGLE_HIDE: usize = 1010;
const CMD_SCALE_85: usize = 1011;
const CMD_SCALE_100: usize = 1012;
const CMD_SCALE_115: usize = 1013;
const CMD_SCALE_130: usize = 1014;
const CMD_WP_TOGGLE: usize = 1020;
const CMD_WP_PAUSE: usize = 1021;
const CMD_WP_FULLSCREEN: usize = 1022;
const CMD_WP_BATTERY_THROTTLE: usize = 1023;
const CMD_WP_BATTERY_PAUSE: usize = 1024;
const CMD_WP_OPEN_DIR: usize = 1025;
const CMD_CONTROL_CENTER: usize = 1026;
const CMD_INSTALL_UPDATE: usize = 1027;
const CMD_GRID_TOGGLE: usize = 1028;
const CMD_AUTO_ALIGN: usize = 1029;
const CMD_NEXT_PRESET: usize = 1030;
const CMD_EXIT: usize = 1005;
const CMD_WIDGET_CLICKTHROUGH: usize = 1006;
const CMD_WIDGET_HIDE: usize = 1007;
const CMD_SKIN_BASE: usize = 2000;
const CMD_WP_ITEM_BASE: usize = 3000;
const CMD_PRESET_BASE: usize = 4000;

const RUN_REG_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE_NAME: &str = "FastMeter";

pub struct WidgetInstance {
    pub skin: SkinConfig,
    pub hwnd: HWND,
    pub surface: LayeredSurface,
    pub samples: HashMap<String, MeasureSample>,
    pub max_history: usize,
    pub dpi_scale: f32,
    pub render_scale: f32,
    pub screen_x: i32,
    pub screen_y: i32,
    pub drag_pending: bool,
    pub drag_start_cursor: POINT,
    pub dragging: bool,
    pub drag_offset: POINT,
    pub hovered_meter: Option<usize>,
    pub tracking_leave: bool,
    pub has_audio_bands: bool,
    pub active_timer_ms: u32,
}

#[derive(Clone, Copy, Default)]
pub struct BootTimings {
    pub parse_ms: f64,
    pub windows_ms: f64,
    pub measure_ms: f64,
    pub render_ms: f64,
    pub present_ms: f64,
}

pub struct AppState {
    pub hinstance: HINSTANCE,
    pub skins_dir: PathBuf,
    pub wallpapers_dir: PathBuf,
    pub presets_dir: PathBuf,
    pub all_skins: Vec<SkinConfig>,
    pub wallpaper_files: Vec<String>,
    pub user_presets: Vec<UserPreset>,
    pub thumb_cache: ThumbCache,
    pub active_look: Option<String>,
    pub active_user_preset: Option<String>,
    pub widget_category: WidgetCategory,
    pub widget_size: WidgetSize,
    pub widget_tag: StyleTag,
    pub active_variants: HashMap<String, String>,
    pub widget_sizes: HashMap<String, WidgetSize>,
    pub widget_previews: HashMap<String, Arc<ThumbImage>>,
    pub color_wheel_thumb: Option<Arc<ThumbImage>>,
    pub selected_widget_color: Color,
    pub eyedropper_active: bool,
    pub match_wallpaper_colors: bool,
    pub widgets: Vec<Box<WidgetInstance>>,
    pub sampler: SystemSampler,
    pub need_cpu: bool,
    pub need_net: bool,
    pub need_devices: bool,
    pub need_media: bool,
    pub need_audio: bool,
    pub media_watcher: Option<MediaWatcher>,
    pub device_watcher: Option<DeviceWatcher>,
    pub audio_watcher: Option<AudioWatcher>,
    pub audio_bands: AudioBands,
    pub wp_no_wallpaper: bool,
    pub wp_override: Option<String>,
    pub wallpaper: Option<WallpaperManager>,
    pub control_center: Option<ControlCenterWindow>,
    pub studio: Option<StudioServer>,
    pub selected_widget_name: String,
    pub studio_arrange_mode: bool,
    pub global_scale: f32,
    pub studio_revision: u64,
    pub updater: UpdateController,
    pub last_notified_update: Option<String>,
    pub cached_logon_task: bool,
    pub cached_reg_autostart: bool,
    pub grid_snap_px: u32,
    pub grid_overlay: Option<GridOverlay>,
    pub hotkey_failures: Vec<&'static str>,
    pub peeking: bool,
    pub panel_visible: bool,
    pub last_shared_tick_ms: u64,
    pub occlusion: crate::desktop_host::OcclusionState,
    pub last_occlusion_check_ms: u64,
    pub all_widgets_occluded: bool,
    pub occluded_since_ms: u64,
    pub trimmed_for_occlusion: bool,
    pub tray_hwnd: HWND,
    pub global_locked: bool,
    pub boot_start_qpc: i64,
    pub qpc_freq: i64,
    pub boot_ms: f64,
    pub timings: BootTimings,
    pub render_cache: RenderCache,
    pub glass_backdrop: Option<GlassBackdrop>,
    pub glass_backdrop_key: String,
    pub widget_class_wide: Vec<u16>,
    pub tray_class_wide: Vec<u16>,
    pub cc_class_wide: Vec<u16>,
    pub grid_class_wide: Vec<u16>,
}

impl AppState {
    pub fn new(
        hinstance: HINSTANCE,
        skins_dir: PathBuf,
        wallpapers_dir: PathBuf,
        boot_start_qpc: i64,
        qpc_freq: i64,
    ) -> Self {
        let now_ms = unsafe { GetTickCount64() };
        let presets_dir = skins_dir
            .parent()
            .unwrap_or(&skins_dir)
            .join("presets");
        let user_presets = load_user_presets(&presets_dir);
        Self {
            hinstance,
            skins_dir,
            wallpapers_dir,
            presets_dir,
            all_skins: Vec::new(),
            wallpaper_files: Vec::new(),
            user_presets,
            thumb_cache: ThumbCache::new(),
            active_look: None,
            active_user_preset: None,
            widget_category: WidgetCategory::Clock,
            widget_size: WidgetSize::Medium,
            widget_tag: StyleTag::All,
            active_variants: HashMap::new(),
            widget_sizes: HashMap::new(),
            widget_previews: HashMap::new(),
            color_wheel_thumb: None,
            selected_widget_color: Color::from_rgba(125, 211, 252, 255),
            eyedropper_active: false,
            match_wallpaper_colors: false,
            widgets: Vec::new(),
            sampler: SystemSampler::new(0.0),
            need_cpu: false,
            need_net: false,
            need_devices: false,
            need_media: false,
            need_audio: false,
            media_watcher: None,
            device_watcher: None,
            audio_watcher: None,
            audio_bands: AudioBands::default(),
            wp_no_wallpaper: false,
            wp_override: None,
            wallpaper: None,
            control_center: None,
            studio: None,
            selected_widget_name: "Clock".to_string(),
            studio_arrange_mode: false,
            global_scale: 1.0,
            studio_revision: 0,
            updater: UpdateController::new(),
            last_notified_update: None,
            cached_logon_task: false,
            cached_reg_autostart: false,
            grid_snap_px: 24,
            grid_overlay: None,
            hotkey_failures: Vec::new(),
            peeking: false,
            panel_visible: true,
            last_shared_tick_ms: now_ms,
            occlusion: crate::desktop_host::OcclusionState::default(),
            last_occlusion_check_ms: 0,
            all_widgets_occluded: false,
            occluded_since_ms: 0,
            trimmed_for_occlusion: false,
            tray_hwnd: 0,
            global_locked: false,
            boot_start_qpc,
            qpc_freq,
            boot_ms: 0.0,
            timings: BootTimings::default(),
            render_cache: RenderCache::default(),
            glass_backdrop: None,
            glass_backdrop_key: String::new(),
            widget_class_wide: to_wide(WIDGET_CLASS),
            tray_class_wide: to_wide(TRAY_CLASS),
            cc_class_wide: to_wide(CC_CLASS),
            grid_class_wide: to_wide(GRID_OVERLAY_CLASS),
        }
    }

    pub fn register_classes(&self) {
        let arrow = unsafe { LoadCursorW(0, IDC_ARROW as *const u16) };
        let wc_widget = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as UINT,
            style: 0,
            lpfnWndProc: widget_wnd_proc,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: self.hinstance,
            hIcon: 0,
            hCursor: arrow,
            hbrBackground: 0,
            lpszMenuName: ptr::null(),
            lpszClassName: self.widget_class_wide.as_ptr(),
            hIconSm: 0,
        };
        unsafe { RegisterClassExW(&wc_widget) };

        let wc_tray = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as UINT,
            style: 0,
            lpfnWndProc: tray_wnd_proc,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: self.hinstance,
            hIcon: 0,
            hCursor: arrow,
            hbrBackground: 0,
            lpszMenuName: ptr::null(),
            lpszClassName: self.tray_class_wide.as_ptr(),
            hIconSm: 0,
        };
        unsafe { RegisterClassExW(&wc_tray) };

        let wc_cc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as UINT,
            style: 0,
            lpfnWndProc: cc_wnd_proc,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: self.hinstance,
            hIcon: 0,
            hCursor: arrow,
            hbrBackground: 0,
            lpszMenuName: ptr::null(),
            lpszClassName: self.cc_class_wide.as_ptr(),
            hIconSm: 0,
        };
        unsafe { RegisterClassExW(&wc_cc) };

        let wc_grid = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as UINT,
            style: 0,
            lpfnWndProc: DefWindowProcW,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: self.hinstance,
            hIcon: 0,
            hCursor: arrow,
            hbrBackground: 0,
            lpszMenuName: ptr::null(),
            lpszClassName: self.grid_class_wide.as_ptr(),
            hIconSm: 0,
        };
        unsafe { RegisterClassExW(&wc_grid) };
    }

    pub fn create_tray_window(&mut self) {
        let title = to_wide("FastMeter Tray");
        let state_ptr = self as *mut AppState as *const std::ffi::c_void;
        self.tray_hwnd = unsafe {
            CreateWindowExW(
                0,
                self.tray_class_wide.as_ptr(),
                title.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                self.hinstance,
                state_ptr,
            )
        };
        if self.tray_hwnd != 0 {
            unsafe {
                SetWindowLongPtrW(self.tray_hwnd, GWLP_USERDATA, self as *mut AppState as isize);
            }
            const HOTKEYS: &[(i32, UINT, UINT, &str)] = &[
                (HOTKEY_PEEK, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 0x57, "Ctrl+Alt+W (Peek)"),
                (
                    HOTKEY_TOGGLE_HIDE,
                    MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                    0x48,
                    "Ctrl+Alt+H (Hide)",
                ),
                (HOTKEY_PEEK_ALT, MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, 0x57, "Alt+Shift+W (Peek)"),
                (HOTKEY_WP_PAUSE, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 0x50, "Ctrl+Alt+P (Pause)"),
                (
                    HOTKEY_CONTROL_CENTER,
                    MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                    0x4F,
                    "Ctrl+Alt+O (Control Center)",
                ),
                (
                    HOTKEY_NEXT_PRESET,
                    MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                    0x4E,
                    "Ctrl+Alt+N (Next Preset)",
                ),
            ];
            self.hotkey_failures.clear();
            for &(id, mods, vk, label) in HOTKEYS {
                let ok = unsafe { RegisterHotKey(self.tray_hwnd, id, mods, vk) };
                if ok == 0 {
                    self.hotkey_failures.push(label);
                }
            }
        }
    }

    pub fn add_tray_icon(&self) {
        let icon = unsafe { LoadIconW(0, IDI_APPLICATION as *const u16) };
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as DWORD,
            hWnd: self.tray_hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAYICON,
            hIcon: icon,
            szTip: [0; 128],
            dwState: 0,
            dwStateMask: 0,
            szInfo: [0; 256],
            uVersion: 0,
            szInfoTitle: [0; 64],
            dwInfoFlags: 0,
            guidItem: [0; 16],
            hBalloonIcon: 0,
        };
        let tip = format!("FastMeter (Boot {:.1} ms)", self.boot_ms);
        for (dst, src) in nid.szTip.iter_mut().zip(tip.encode_utf16()) {
            *dst = src;
        }
        unsafe { Shell_NotifyIconW(NIM_ADD, &nid) };
    }

    fn update_tray_tooltip(&self) {
        let icon = unsafe { LoadIconW(0, IDI_APPLICATION as *const u16) };
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as DWORD,
            hWnd: self.tray_hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_TIP,
            uCallbackMessage: WM_TRAYICON,
            hIcon: icon,
            szTip: [0; 128],
            dwState: 0,
            dwStateMask: 0,
            szInfo: [0; 256],
            uVersion: 0,
            szInfoTitle: [0; 64],
            dwInfoFlags: 0,
            guidItem: [0; 16],
            hBalloonIcon: 0,
        };
        let tip = format!(
            "FastMeter | {} widget(s) | Boot {:.1} ms",
            self.widgets.len(),
            self.boot_ms
        );
        for (dst, src) in nid.szTip.iter_mut().zip(tip.encode_utf16()) {
            *dst = src;
        }
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
    }

    pub fn remove_tray_icon(&self) {
        if self.tray_hwnd == 0 {
            return;
        }
        unsafe {
            UnregisterHotKey(self.tray_hwnd, HOTKEY_PEEK);
            UnregisterHotKey(self.tray_hwnd, HOTKEY_TOGGLE_HIDE);
            UnregisterHotKey(self.tray_hwnd, HOTKEY_PEEK_ALT);
            UnregisterHotKey(self.tray_hwnd, HOTKEY_WP_PAUSE);
            UnregisterHotKey(self.tray_hwnd, HOTKEY_CONTROL_CENTER);
            UnregisterHotKey(self.tray_hwnd, HOTKEY_NEXT_PRESET);
        }
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as DWORD,
            hWnd: self.tray_hwnd,
            uID: TRAY_ICON_ID,
            uFlags: 0,
            uCallbackMessage: 0,
            hIcon: 0,
            szTip: [0; 128],
            dwState: 0,
            dwStateMask: 0,
            szInfo: [0; 256],
            uVersion: 0,
            szInfoTitle: [0; 64],
            dwInfoFlags: 0,
            guidItem: [0; 16],
            hBalloonIcon: 0,
        };
        unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
    }

    fn widget_index_by_hwnd(&self, hwnd: HWND) -> Option<usize> {
        self.widgets.iter().position(|w| w.hwnd == hwnd)
    }

    pub fn reload_skins(&mut self, is_initial_boot: bool) {
        if self.widgets.iter().any(|w| w.dragging) {
            unsafe { ReleaseCapture() };
        }
        self.grid_overlay = None;
        for w in self.widgets.drain(..) {
            if w.hwnd != 0 {
                unsafe {
                    KillTimer(w.hwnd, TIMER_WIDGET_UPDATE);
                    SetWindowLongPtrW(w.hwnd, GWLP_USERDATA, 0);
                    DestroyWindow(w.hwnd);
                }
            }
        }

        let t0 = qpc_now();
        self.all_skins = load_skins_from_dir(&self.skins_dir);
        let enabled_skins: Vec<SkinConfig> =
            self.all_skins.iter().filter(|s| s.enabled).cloned().collect();
        self.need_cpu = enabled_skins.iter().any(|s| {
            s.measures
                .iter()
                .any(|m| matches!(m.kind, MeasureKind::Cpu))
        });
        self.need_net = enabled_skins.iter().any(|s| {
            s.measures.iter().any(|m| {
                matches!(
                    m.kind,
                    MeasureKind::NetIn { .. }
                        | MeasureKind::NetOut { .. }
                        | MeasureKind::NetType
                        | MeasureKind::NetName
                )
            })
        });
        self.need_devices = enabled_skins.iter().any(|s| {
            s.meters
                .iter()
                .any(|m| matches!(m.kind, MeterKind::DeviceBatteries { .. }))
        });
        self.need_media = enabled_skins.iter().any(|s| {
            s.measures.iter().any(|m| {
                matches!(
                    m.kind,
                    MeasureKind::MediaTitle | MeasureKind::MediaArtist | MeasureKind::MediaStatus
                )
            }) || s.meters.iter().any(|m| {
                matches!(
                    m.kind,
                    MeterKind::Button { .. }
                        | MeterKind::CoverArt { .. }
                        | MeterKind::AudioBands { .. }
                )
            })
        });
        self.need_audio = enabled_skins.iter().any(|s| {
            s.meters
                .iter()
                .any(|m| matches!(m.kind, MeterKind::AudioBands { .. }))
        });
        if !is_initial_boot {
            if self.need_media && self.media_watcher.is_none() {
                self.media_watcher = Some(MediaWatcher::start());
            } else if !self.need_media {
                self.media_watcher = None;
                self.sampler.media = crate::media::MediaState::default();
            }
            if self.need_devices && self.device_watcher.is_none() {
                self.device_watcher = Some(DeviceWatcher::start());
            } else if !self.need_devices {
                self.device_watcher = None;
                self.sampler.devices.clear();
            }
            if self.need_audio && self.audio_watcher.is_none() {
                self.audio_watcher = Some(AudioWatcher::start());
            } else if !self.need_audio {
                self.audio_watcher = None;
                self.audio_bands = AudioBands::default();
            }
        }
        let t1 = qpc_now();

        let (primary_mon, _) = query_monitor_rects_for_point(POINT { x: 0, y: 0 });
        let desktop_owner = crate::desktop_host::find_desktop_owner();

        // Create HWNDs for enabled skins
        for skin in enabled_skins {
            let max_history = skin
                .meters
                .iter()
                .filter_map(|m| match &m.kind {
                    MeterKind::Graph { history_size, .. } => Some(*history_size),
                    _ => None,
                })
                .max()
                .unwrap_or(0);

            let mut ex_style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            if skin.position == PositionMode::Topmost {
                ex_style |= WS_EX_TOPMOST;
            }
            if skin.click_through {
                ex_style |= WS_EX_TRANSPARENT;
            }
            let owner_hwnd = if skin.position == PositionMode::Desktop {
                desktop_owner
            } else {
                0
            };

            let guess_x = if skin.x < 0 {
                primary_mon.right + skin.x
            } else {
                primary_mon.left + skin.x
            };
            let guess_y = if skin.y < 0 {
                primary_mon.bottom + skin.y
            } else {
                primary_mon.top + skin.y
            };

            let title = to_wide(&format!("FastMeter - {}", skin.name));
            let hwnd = unsafe {
                CreateWindowExW(
                    ex_style,
                    self.widget_class_wide.as_ptr(),
                    title.as_ptr(),
                    WS_POPUP,
                    guess_x,
                    guess_y,
                    skin.width,
                    skin.height,
                    owner_hwnd,
                    0,
                    self.hinstance,
                    ptr::null(),
                )
            };
            if hwnd == 0 {
                continue;
            }

            let dpi = unsafe { GetDpiForWindow(hwnd) };
            let dpi_scale = if dpi > 0 { (dpi as f32) / 96.0 } else { 1.0 };
            let render_scale = dpi_scale * skin.scale;
            let phys_w = ((skin.width as f32) * render_scale).round().max(1.0) as i32;
            let phys_h = ((skin.height as f32) * render_scale).round().max(1.0) as i32;

            let Some(surface) = LayeredSurface::new(phys_w, phys_h) else {
                unsafe { DestroyWindow(hwnd) };
                continue;
            };

            let (mon_rc, _) = query_monitor_rects_for_point(POINT {
                x: guess_x,
                y: guess_y,
            });
            let sx = resolve_clamped_coord_in_rect(
                skin.x,
                mon_rc.left,
                mon_rc.right,
                phys_w,
                dpi_scale,
            );
            let sy = resolve_clamped_coord_in_rect(
                skin.y,
                mon_rc.top,
                mon_rc.bottom,
                phys_h,
                dpi_scale,
            );
            let has_audio_bands = skin
                .meters
                .iter()
                .any(|m| matches!(m.kind, MeterKind::AudioBands { .. }));
            let initial_timer = skin.update_ms;

            let widget = Box::new(WidgetInstance {
                skin,
                hwnd,
                surface,
                samples: HashMap::new(),
                max_history,
                dpi_scale,
                render_scale,
                screen_x: sx,
                screen_y: sy,
                drag_pending: false,
                drag_start_cursor: POINT::default(),
                dragging: false,
                drag_offset: POINT::default(),
                hovered_meter: None,
                tracking_leave: false,
                has_audio_bands,
                active_timer_ms: initial_timer,
            });

            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, self as *mut AppState as isize);
            }

            let insert_after = match widget.skin.position {
                PositionMode::Topmost => HWND_TOPMOST,
                PositionMode::Normal => HWND_TOP,
                PositionMode::Desktop => HWND_BOTTOM,
            };
            unsafe {
                SetWindowPos(
                    hwnd,
                    insert_after,
                    sx,
                    sy,
                    phys_w,
                    phys_h,
                    SWP_NOACTIVATE,
                );
                SetTimer(hwnd, TIMER_WIDGET_UPDATE, widget.skin.update_ms, ptr::null());
            }

            self.widgets.push(widget);
        }

        let t2 = qpc_now();
        if is_initial_boot {
            self.boot_ms = qpc_elapsed_ms(self.boot_start_qpc, t2, self.qpc_freq);
            self.sampler.boot_ms = self.boot_ms;
        }

        if !is_initial_boot {
            self.refresh_glass_backdrop();
        }

        // First immediate paint so widgets appear right away!
        let mut measure_ticks = 0i64;
        let mut render_ticks = 0i64;
        let mut present_ticks = 0i64;
        let mut snap = SnapshotContext::capture();
        for w in &mut self.widgets {
            let tm0 = qpc_now();
            evaluate_measures(
                &w.skin.measures,
                &self.sampler,
                &mut snap,
                &mut w.samples,
                w.max_history,
            );
            let tm1 = qpc_now();
            let wnd_rc = RECT {
                left: w.screen_x,
                top: w.screen_y,
                right: w.screen_x + w.surface.width,
                bottom: w.screen_y + w.surface.height,
            };
            render_skin_with_backdrop(
                &mut w.surface,
                &w.skin,
                &w.samples,
                &self.sampler.devices,
                &self.sampler.media,
                &self.audio_bands,
                w.hovered_meter,
                w.render_scale,
                self.glass_backdrop.as_ref().map(|b| (b, wnd_rc)),
                &mut self.render_cache,
            );
            let tm2 = qpc_now();
            w.surface.present(w.hwnd, w.screen_x, w.screen_y);
            unsafe { ShowWindow(w.hwnd, SW_SHOWNA) };
            let tm3 = qpc_now();
            measure_ticks += tm1 - tm0;
            render_ticks += tm2 - tm1;
            present_ticks += tm3 - tm2;
        }
        let t3 = qpc_now();

        if is_initial_boot {
            self.timings = BootTimings {
                parse_ms: qpc_elapsed_ms(t0, t1, self.qpc_freq),
                windows_ms: qpc_elapsed_ms(t1, t2, self.qpc_freq),
                measure_ms: qpc_elapsed_ms(0, measure_ticks, self.qpc_freq),
                render_ms: qpc_elapsed_ms(0, render_ticks, self.qpc_freq),
                present_ms: qpc_elapsed_ms(0, present_ticks, self.qpc_freq),
            };
            self.boot_ms = qpc_elapsed_ms(self.boot_start_qpc, t3, self.qpc_freq);
            self.sampler.boot_ms = self.boot_ms;
        } else {
            self.update_tray_tooltip();
        }
    }

    pub fn post_boot_init(&mut self) {
        self.refresh_startup_cache();
        if self.need_net {
            self.sampler.ensure_net_baseline();
        }
        if self.need_devices && self.device_watcher.is_none() {
            let dw = DeviceWatcher::start();
            dw.nudge();
            self.device_watcher = Some(dw);
        }
        if self.need_media && self.media_watcher.is_none() {
            self.media_watcher = Some(MediaWatcher::start());
        }
        if self.need_audio && self.audio_watcher.is_none() {
            let aw = AudioWatcher::start();
            aw.set_active(self.panel_visible);
            self.audio_watcher = Some(aw);
        }
        if self.wallpaper.is_none() {
            self.wallpaper = Some(WallpaperManager::start_with_override(
                self.wallpapers_dir.clone(),
                self.hinstance,
                self.wp_no_wallpaper,
                self.wp_override.clone(),
            ));
            self.wallpaper_files = list_wallpapers(&self.wallpapers_dir);
        }
        self.refresh_glass_backdrop();
        if self.widgets.iter().any(|w| {
            let a = w.skin.background_color.alpha();
            a > 0 && a <= 218
        }) {
            self.refresh_all_widgets_now();
        }
        if self.tray_hwnd != 0 && (self.need_net || self.need_devices || self.need_media) {
            unsafe { SetTimer(self.tray_hwnd, TIMER_POST_BOOT_REFRESH, 180, ptr::null()) };
        }
        // Delay first silent auto-update check 5.5s after boot so cold boot stays instant.
        if self.tray_hwnd != 0 {
            unsafe {
                SetTimer(self.tray_hwnd, TIMER_AUTO_UPDATE_INIT, 5500, ptr::null());
                SetTimer(self.tray_hwnd, TIMER_AUTO_UPDATE_PERIODIC, 14_400_000, ptr::null());
                SetTimer(self.tray_hwnd, TIMER_POST_BOOT_TRIM, 2500, ptr::null());
            }
        }
    }

    fn exe_dir(&self) -> PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| {
                self.skins_dir
                    .parent()
                    .unwrap_or(&self.skins_dir)
                    .to_path_buf()
            })
    }

    fn refresh_startup_cache(&mut self) {
        self.cached_logon_task = is_logon_task_enabled();
        self.cached_reg_autostart = is_autostart_enabled();
    }

    fn trigger_background_update_check(&self) {
        self.updater.check_async(self.exe_dir(), self.tray_hwnd);
    }

    fn show_update_toast(&mut self, version: &str) {
        if self.tray_hwnd == 0 {
            return;
        }
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as DWORD,
            hWnd: self.tray_hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_INFO | NIF_TIP,
            uCallbackMessage: WM_TRAYICON,
            hIcon: 0,
            szTip: [0; 128],
            dwState: 0,
            dwStateMask: 0,
            szInfo: [0; 256],
            uVersion: 0,
            szInfoTitle: [0; 64],
            dwInfoFlags: NIIF_INFO,
            guidItem: [0; 16],
            hBalloonIcon: 0,
        };
        let tip = format!("FastMeter | Update v{version} ready");
        for (dst, src) in nid.szTip.iter_mut().zip(tip.encode_utf16()) {
            *dst = src;
        }
        let title = format!("FastMeter v{version} available");
        for (dst, src) in nid.szInfoTitle.iter_mut().zip(title.encode_utf16()) {
            *dst = src;
        }
        let body = "Right-click tray or press Ctrl+Alt+O -> System & Keys to install automatically.";
        for (dst, src) in nid.szInfo.iter_mut().zip(body.encode_utf16()) {
            *dst = src;
        }
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
    }

    fn has_translucent_widgets(&self) -> bool {
        self.widgets.iter().any(|w| {
            let a = w.skin.background_color.alpha();
            a > 0 && a <= 218
        })
    }

    /// Release transient Studio / Control Center caches & trim unused OS working-set pages.
    pub fn trim_memory_caches(&mut self) {
        self.widget_previews.clear();
        self.widget_previews.shrink_to_fit();
        self.color_wheel_thumb = None;
        let studio_active = self.studio.as_ref().is_some_and(|s| s.is_open());
        if !studio_active && self.control_center.is_none() {
            self.thumb_cache.clear();
            if let Some(ref s) = self.studio {
                s.clear_preview_caches();
            }
        }
        let need_glass = self.has_translucent_widgets();
        if !need_glass {
            self.glass_backdrop = None;
            self.glass_backdrop_key.clear();
        }
        self.render_cache.trim_caches(!need_glass);
        trim_process_working_set();
    }

    /// Refresh the compact blurred wallpaper backdrop used for real Frosted Glass refraction.
    pub fn refresh_glass_backdrop(&mut self) {
        if !self.has_translucent_widgets() {
            self.glass_backdrop = None;
            self.glass_backdrop_key.clear();
            self.render_cache.trim_caches(true);
            return;
        }
        let (mon_rc, _) = query_monitor_rects_for_point(POINT { x: 0, y: 0 });
        let wp_enabled = self.wallpaper.as_ref().is_some_and(|w| w.config.enabled);
        if wp_enabled {
            let active = self
                .wallpaper
                .as_ref()
                .map(|w| w.config.active.clone())
                .unwrap_or_default();
            if active.to_ascii_lowercase().ends_with(".hlsl") {
                let key = format!("shader:{active}");
                if self.glass_backdrop_key != key {
                    let raw = render_shader_thumb(&active, 160, 90);
                    self.glass_backdrop = Some(GlassBackdrop::from_image(&key, &raw, mon_rc));
                    self.glass_backdrop_key = key;
                }
                return;
            }
            if !active.is_empty() {
                let key = format!("video:{active}");
                if self.glass_backdrop_key == key {
                    return;
                }
                if let Some(t) = self.thumb_cache.snapshot().get(&active) {
                    self.glass_backdrop = Some(GlassBackdrop::from_image(&key, t, mon_rc));
                    self.glass_backdrop_key = key;
                    return;
                }
                self.thumb_cache.ensure_for_files(
                    &self.wallpapers_dir,
                    std::slice::from_ref(&active),
                    self.tray_hwnd,
                    WM_THUMB_READY,
                );
            }
        }
        let static_key = "win:static";
        if self.glass_backdrop_key != static_key {
            if let Some(raw) = load_windows_desktop_wallpaper_thumb(160, 90) {
                self.glass_backdrop = Some(GlassBackdrop::from_image(static_key, &raw, mon_rc));
                self.glass_backdrop_key = static_key.to_string();
            }
        }
    }

    pub fn refresh_all_widgets_now(&mut self) {
        self.sampler.tick_shared(self.need_cpu, self.need_net);
        if let Some(ref dw) = self.device_watcher {
            self.sampler.devices = dw.snapshot();
        }
        if let Some(ref watcher) = self.media_watcher {
            self.sampler.media = watcher.snapshot();
        }
        if let Some(ref aw) = self.audio_watcher {
            aw.set_active(self.panel_visible && self.need_audio);
            self.audio_bands = aw.snapshot();
        }
        let mut snap = SnapshotContext::capture();
        for w in &mut self.widgets {
            if w.has_audio_bands {
                let want_ms = if self.sampler.media.is_playing || self.audio_bands.active {
                    33
                } else {
                    w.skin.update_ms
                };
                if want_ms != w.active_timer_ms {
                    w.active_timer_ms = want_ms;
                    unsafe { SetTimer(w.hwnd, TIMER_WIDGET_UPDATE, want_ms, ptr::null()) };
                }
            }
            evaluate_measures(
                &w.skin.measures,
                &self.sampler,
                &mut snap,
                &mut w.samples,
                w.max_history,
            );
            let wnd_rc = RECT {
                left: w.screen_x,
                top: w.screen_y,
                right: w.screen_x + w.surface.width,
                bottom: w.screen_y + w.surface.height,
            };
            render_skin_with_backdrop(
                &mut w.surface,
                &w.skin,
                &w.samples,
                &self.sampler.devices,
                &self.sampler.media,
                &self.audio_bands,
                w.hovered_meter,
                w.render_scale,
                self.glass_backdrop.as_ref().map(|b| (b, wnd_rc)),
                &mut self.render_cache,
            );
            w.surface.present(w.hwnd, w.screen_x, w.screen_y);
        }
    }

    pub fn repaint_single_widget(&mut self, widget_idx: usize) {
        let Self {
            widgets,
            sampler,
            audio_bands,
            render_cache,
            glass_backdrop,
            ..
        } = self;
        let Some(w) = widgets.get_mut(widget_idx) else {
            return;
        };
        let wnd_rc = RECT {
            left: w.screen_x,
            top: w.screen_y,
            right: w.screen_x + w.surface.width,
            bottom: w.screen_y + w.surface.height,
        };
        render_skin_with_backdrop(
            &mut w.surface,
            &w.skin,
            &w.samples,
            &sampler.devices,
            &sampler.media,
            audio_bands,
            w.hovered_meter,
            w.render_scale,
            glass_backdrop.as_ref().map(|b| (b, wnd_rc)),
            render_cache,
        );
        w.surface.present(w.hwnd, w.screen_x, w.screen_y);
    }

    fn is_widget_visible(&self, w: &WidgetInstance) -> bool {
        if !self.panel_visible {
            return false;
        }
        if self.peeking || w.skin.position != PositionMode::Desktop {
            return true;
        }
        if self.control_center.is_some() || self.studio.as_ref().is_some_and(|s| s.is_open()) {
            return true;
        }
        let rc = RECT {
            left: w.screen_x,
            top: w.screen_y,
            right: w.screen_x + w.surface.width,
            bottom: w.screen_y + w.surface.height,
        };
        !self.occlusion.is_rect_covered(rc)
    }

    fn sync_watcher_activity(&self, any_visible: bool, any_audio_visible: bool) {
        if let Some(ref aw) = self.audio_watcher {
            aw.set_active(self.panel_visible && self.need_audio && any_audio_visible);
        }
        if let Some(ref mw) = self.media_watcher {
            mw.set_active(self.panel_visible && self.need_media && any_visible);
        }
        if let Some(ref dw) = self.device_watcher {
            dw.set_active(self.panel_visible && self.need_devices && any_visible);
        }
    }

    pub fn tick_widget(&mut self, widget_idx: usize) {
        let now_ms = unsafe { GetTickCount64() };
        if self.last_occlusion_check_ms == 0
            || now_ms.saturating_sub(self.last_occlusion_check_ms) >= 450
        {
            self.occlusion = crate::desktop_host::query_occlusion_state();
            self.last_occlusion_check_ms = now_ms;
        }

        let any_visible = self.widgets.iter().any(|w| self.is_widget_visible(w));
        let any_audio_visible = self
            .widgets
            .iter()
            .any(|w| w.has_audio_bands && self.is_widget_visible(w));
        self.sync_watcher_activity(any_visible, any_audio_visible);

        if !any_visible {
            if !self.all_widgets_occluded {
                self.all_widgets_occluded = true;
                self.occluded_since_ms = now_ms;
                self.trimmed_for_occlusion = false;
            }
            // Drop any 33 ms (30 FPS) audio visualizer timers down to 1 s idle while covered.
            for w in &mut self.widgets {
                let idle_ms = w.skin.update_ms.max(1000);
                if w.active_timer_ms < idle_ms {
                    w.active_timer_ms = idle_ms;
                    unsafe { SetTimer(w.hwnd, TIMER_WIDGET_UPDATE, idle_ms, ptr::null()) };
                }
            }
            if !self.trimmed_for_occlusion && now_ms.saturating_sub(self.occluded_since_ms) >= 2000
            {
                self.trimmed_for_occlusion = true;
                self.trim_memory_caches();
            }
            return;
        }

        if self.all_widgets_occluded {
            self.all_widgets_occluded = false;
            self.trimmed_for_occlusion = false;
            self.refresh_all_widgets_now();
            return;
        }

        // Keep uncovered widgets live even on a partially covered screen, while skipping
        // wasted D2D repaints on individual widgets hidden behind another window.
        let this_visible = self
            .widgets
            .get(widget_idx)
            .is_some_and(|w| self.is_widget_visible(w));
        if !this_visible {
            if let Some(w) = self.widgets.get_mut(widget_idx) {
                let idle_ms = w.skin.update_ms.max(1000);
                if w.active_timer_ms < idle_ms {
                    w.active_timer_ms = idle_ms;
                    unsafe { SetTimer(w.hwnd, TIMER_WIDGET_UPDATE, idle_ms, ptr::null()) };
                }
            }
            return;
        }

        if now_ms.saturating_sub(self.last_shared_tick_ms) >= 200 {
            self.sampler.tick_shared(self.need_cpu, self.need_net);
            if let Some(ref dw) = self.device_watcher {
                self.sampler.devices = dw.snapshot();
            }
            if let Some(ref watcher) = self.media_watcher {
                self.sampler.media = watcher.snapshot();
            }
            if let Some(ref wp) = self.wallpaper {
                wp.update_telemetry(self.sampler.cpu_pct, self.sampler.media.is_playing);
            }
            for w in &self.widgets {
                if w.skin.position == PositionMode::Desktop {
                    let cur_owner = unsafe { GetWindowLongPtrW(w.hwnd, GWLP_HWNDPARENT) };
                    if cur_owner == 0 || unsafe { IsWindow(cur_owner) } == 0 {
                        let new_owner = crate::desktop_host::find_desktop_owner();
                        if new_owner != 0 {
                            unsafe { SetWindowLongPtrW(w.hwnd, GWLP_HWNDPARENT, new_owner) };
                        }
                    }
                }
            }
            self.last_shared_tick_ms = now_ms;
        }
        let Self {
            widgets,
            sampler,
            audio_watcher,
            audio_bands,
            render_cache,
            glass_backdrop,
            ..
        } = self;
        let Some(w) = widgets.get_mut(widget_idx) else {
            return;
        };
        if w.has_audio_bands {
            if let Some(aw) = audio_watcher.as_ref() {
                *audio_bands = aw.snapshot();
            }
            let want_ms = if audio_bands.active || sampler.media.is_playing {
                33
            } else {
                w.skin.update_ms
            };
            if want_ms != w.active_timer_ms {
                w.active_timer_ms = want_ms;
                unsafe { SetTimer(w.hwnd, TIMER_WIDGET_UPDATE, want_ms, ptr::null()) };
            }
        }
        let mut snap = SnapshotContext::capture();
        evaluate_measures(
            &w.skin.measures,
            sampler,
            &mut snap,
            &mut w.samples,
            w.max_history,
        );
        let wnd_rc = RECT {
            left: w.screen_x,
            top: w.screen_y,
            right: w.screen_x + w.surface.width,
            bottom: w.screen_y + w.surface.height,
        };
        render_skin_with_backdrop(
            &mut w.surface,
            &w.skin,
            &w.samples,
            &sampler.devices,
            &sampler.media,
            audio_bands,
            w.hovered_meter,
            w.render_scale,
            glass_backdrop.as_ref().map(|b| (b, wnd_rc)),
            render_cache,
        );
        w.surface.present(w.hwnd, w.screen_x, w.screen_y);
    }

    pub fn toggle_peek(&mut self) {
        if !self.panel_visible {
            self.panel_visible = true;
            self.peeking = true;
        } else {
            self.peeking = !self.peeking;
        }
        for w in &self.widgets {
            let insert_after = if self.peeking {
                HWND_TOPMOST
            } else {
                match w.skin.position {
                    PositionMode::Topmost => HWND_TOPMOST,
                    PositionMode::Normal => HWND_TOP,
                    PositionMode::Desktop => HWND_BOTTOM,
                }
            };
            unsafe {
                if !self.peeking && w.skin.position != PositionMode::Topmost {
                    SetWindowPos(
                        w.hwnd,
                        HWND_NOTOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                    );
                }
                SetWindowPos(
                    w.hwnd,
                    insert_after,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
                );
            }
        }
        if self.peeking {
            self.all_widgets_occluded = false;
            self.trimmed_for_occlusion = false;
            let any_audio = self.widgets.iter().any(|w| w.has_audio_bands);
            self.sync_watcher_activity(true, any_audio);
            self.refresh_all_widgets_now();
        } else {
            self.last_occlusion_check_ms = 0;
        }
    }

    pub fn toggle_panel_visibility(&mut self) {
        self.panel_visible = !self.panel_visible;
        if !self.panel_visible {
            self.peeking = false;
        }
        for w in &self.widgets {
            unsafe {
                ShowWindow(w.hwnd, if self.panel_visible { SW_SHOWNA } else { SW_HIDE });
                if self.panel_visible {
                    let insert_after = match w.skin.position {
                        PositionMode::Topmost => HWND_TOPMOST,
                        PositionMode::Normal => HWND_TOP,
                        PositionMode::Desktop => HWND_BOTTOM,
                    };
                    SetWindowPos(
                        w.hwnd,
                        insert_after,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                    );
                }
            }
        }
        if self.panel_visible {
            self.all_widgets_occluded = false;
            self.trimmed_for_occlusion = false;
            self.last_occlusion_check_ms = 0;
            let any_audio = self.widgets.iter().any(|w| w.has_audio_bands);
            self.sync_watcher_activity(true, any_audio);
            self.refresh_all_widgets_now();
        } else {
            self.sync_watcher_activity(false, false);
            self.trim_memory_caches();
        }
    }

    /// Returns true if the caller may still repaint the originating widget.
    pub fn execute_button_action(&mut self, action: ButtonAction) -> bool {
        match action {
            ButtonAction::Prev => {
                send_media_action(MediaAction::Prev);
                self.nudge_media();
                true
            }
            ButtonAction::PlayPause => {
                send_media_action(MediaAction::PlayPause);
                self.sampler.media.is_playing = !self.sampler.media.is_playing;
                self.nudge_media();
                true
            }
            ButtonAction::Next => {
                send_media_action(MediaAction::Next);
                self.nudge_media();
                true
            }
            ButtonAction::Peek => {
                self.toggle_peek();
                true
            }
            ButtonAction::Reload => {
                if self.tray_hwnd != 0 {
                    unsafe { PostMessageW(self.tray_hwnd, WM_RELOAD_SKINS, 0, 0) };
                } else {
                    self.reload_skins(false);
                }
                false
            }
        }
    }

    fn nudge_media(&mut self) {
        if let Some(ref watcher) = self.media_watcher {
            watcher.nudge();
        }
        if self.tray_hwnd != 0 {
            unsafe { SetTimer(self.tray_hwnd, TIMER_MEDIA_NUDGE, 160, ptr::null()) };
        }
    }

    pub fn show_tray_menu(&mut self) {
        let mut pt = POINT::default();
        unsafe { GetCursorPos(&mut pt) };
        let menu = unsafe { CreatePopupMenu() };
        if menu == 0 {
            return;
        }

        if let UpdateStatus::Available(m) = self.updater.snapshot() {
            append_menu_item(
                menu,
                MF_STRING | MF_CHECKED,
                CMD_INSTALL_UPDATE,
                &format!("Install Update (v{})", m.version),
            );
            unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null()) };
        }
        append_menu_item(
            menu,
            MF_STRING,
            CMD_CONTROL_CENTER,
            "Open FastMeter Studio (Ctrl+Alt+O)",
        );
        self.user_presets = load_user_presets(&self.presets_dir);
        if !self.user_presets.is_empty() {
            let sub = unsafe { CreatePopupMenu() };
            if sub != 0 {
                for (i, p) in self.user_presets.iter().enumerate() {
                    let checked = self.active_user_preset.as_deref() == Some(p.id.as_str());
                    append_menu_item(
                        sub,
                        MF_STRING | if checked { MF_CHECKED } else { 0 },
                        CMD_PRESET_BASE + i,
                        &p.name,
                    );
                }
                unsafe { AppendMenuW(sub, MF_SEPARATOR, 0, ptr::null()) };
                append_menu_item(sub, MF_STRING, CMD_NEXT_PRESET, "Next Preset (Ctrl+Alt+N)");
                let label = to_wide("My Presets");
                unsafe { AppendMenuW(menu, MF_POPUP, sub as usize, label.as_ptr()) };
            }
        }
        unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null()) };
        append_menu_item(
            menu,
            MF_STRING | if self.peeking { MF_CHECKED } else { 0 },
            CMD_PEEK,
            "Peek Widgets (Ctrl+Alt+W)",
        );
        append_menu_item(
            menu,
            MF_STRING | if !self.panel_visible { MF_CHECKED } else { 0 },
            CMD_TOGGLE_HIDE,
            "Hide Widgets (Ctrl+Alt+H)",
        );
        if let Some(ref wp) = self.wallpaper {
            append_menu_item(
                menu,
                MF_STRING | if wp.user_paused { MF_CHECKED } else { 0 },
                CMD_WP_PAUSE,
                if wp.user_paused {
                    "Resume Wallpaper (Ctrl+Alt+P)"
                } else {
                    "Pause Wallpaper (Ctrl+Alt+P)"
                },
            );
        }
        append_menu_item(menu, MF_STRING, CMD_AUTO_ALIGN, "Auto-Align Widgets");
        append_menu_item(
            menu,
            MF_STRING | if self.global_locked { MF_CHECKED } else { 0 },
            CMD_LOCK_ALL,
            "Lock Positions",
        );
        unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null()) };
        append_menu_item(menu, MF_STRING, CMD_EXIT, "Exit FastMeter");

        unsafe { SetForegroundWindow(self.tray_hwnd) };
        let cmd = unsafe {
            TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
                pt.x,
                pt.y,
                0,
                self.tray_hwnd,
                ptr::null(),
            )
        } as usize;
        unsafe {
            PostMessageW(self.tray_hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);
        }

        self.handle_menu_command(cmd, None);
    }

    pub fn show_widget_menu(&mut self, widget_idx: usize) {
        let Some((skin_name, hwnd)) = self
            .widgets
            .get(widget_idx)
            .map(|w| (w.skin.name.clone(), w.hwnd))
        else {
            return;
        };
        let mut pt = POINT::default();
        unsafe { GetCursorPos(&mut pt) };
        let menu = unsafe { CreatePopupMenu() };
        if menu == 0 {
            return;
        }

        append_menu_item(
            menu,
            MF_STRING,
            CMD_CONTROL_CENTER,
            "Open FastMeter Studio (Ctrl+Alt+O)",
        );
        self.user_presets = load_user_presets(&self.presets_dir);
        if !self.user_presets.is_empty() {
            let sub = unsafe { CreatePopupMenu() };
            if sub != 0 {
                for (i, p) in self.user_presets.iter().enumerate() {
                    let checked = self.active_user_preset.as_deref() == Some(p.id.as_str());
                    append_menu_item(
                        sub,
                        MF_STRING | if checked { MF_CHECKED } else { 0 },
                        CMD_PRESET_BASE + i,
                        &p.name,
                    );
                }
                unsafe { AppendMenuW(sub, MF_SEPARATOR, 0, ptr::null()) };
                append_menu_item(sub, MF_STRING, CMD_NEXT_PRESET, "Next Preset (Ctrl+Alt+N)");
                let label = to_wide("My Presets");
                unsafe { AppendMenuW(menu, MF_POPUP, sub as usize, label.as_ptr()) };
            }
        }
        unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null()) };
        append_menu_item(menu, MF_STRING, CMD_AUTO_ALIGN, "Auto-Align Widgets");
        append_menu_item(
            menu,
            MF_STRING | if self.global_locked { MF_CHECKED } else { 0 },
            CMD_LOCK_ALL,
            "Lock Positions",
        );
        append_menu_item(
            menu,
            MF_STRING,
            CMD_WIDGET_HIDE,
            &format!("Hide {skin_name}"),
        );
        unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null()) };
        append_menu_item(menu, MF_STRING, CMD_EXIT, "Exit FastMeter");

        unsafe { SetForegroundWindow(hwnd) };
        let cmd = unsafe {
            TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
                pt.x,
                pt.y,
                0,
                hwnd,
                ptr::null(),
            )
        } as usize;
        unsafe {
            PostMessageW(hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);
        }

        self.handle_menu_command(cmd, Some(widget_idx));
    }

    fn queue_or_reload_skins(&mut self) {
        if self.tray_hwnd != 0 {
            unsafe { PostMessageW(self.tray_hwnd, WM_RELOAD_SKINS, 0, 0) };
        } else {
            self.reload_skins(false);
        }
    }

    fn handle_menu_command(&mut self, cmd: usize, widget_idx: Option<usize>) {
        match cmd {
            0 => return,
            CMD_INSTALL_UPDATE => {
                if let UpdateStatus::Available(m) = self.updater.snapshot() {
                    self.updater.download_and_install_async(m, self.tray_hwnd);
                }
                if self.control_center.is_some() {
                    self.repaint_control_center();
                }
                return;
            }
            CMD_CONTROL_CENTER => {
                if let Some(idx) = widget_idx {
                    if let Some(w) = self.widgets.get(idx) {
                        self.selected_widget_name = w.skin.name.clone();
                    }
                }
                self.open_control_center();
                return;
            }
            CMD_PEEK => self.toggle_peek(),
            CMD_TOGGLE_HIDE => self.toggle_panel_visibility(),
            CMD_RELOAD => self.queue_or_reload_skins(),
            CMD_LOCK_ALL => self.global_locked = !self.global_locked,
            CMD_GRID_TOGGLE => self.cycle_grid_snap(),
            CMD_AUTO_ALIGN => self.auto_align_widgets(),
            CMD_OPEN_SKINS => open_folder_in_explorer(&self.skins_dir),
            CMD_AUTOSTART => {
                toggle_autostart();
                self.cached_reg_autostart = is_autostart_enabled();
            }
            CMD_LOGON_TASK => {
                toggle_logon_task();
                self.cached_logon_task = is_logon_task_enabled();
            }
            CMD_SCALE_85 | CMD_SCALE_100 | CMD_SCALE_115 | CMD_SCALE_130 => {
                if let Some(w) = widget_idx.and_then(|i| self.widgets.get(i)) {
                    let new_scale = match cmd {
                        CMD_SCALE_85 => "0.85",
                        CMD_SCALE_115 => "1.15",
                        CMD_SCALE_130 => "1.30",
                        _ => "1.0",
                    };
                    let path = w.skin.path.clone();
                    let _ = update_widget_keys_in_ini(&path, &[("Scale", new_scale.to_string())]);
                    self.queue_or_reload_skins();
                }
            }
            CMD_WP_TOGGLE => {
                if let Some(ref mut wp) = self.wallpaper {
                    wp.toggle_enabled();
                }
            }
            CMD_WP_PAUSE => {
                if let Some(ref mut wp) = self.wallpaper {
                    wp.toggle_pause();
                }
            }
            CMD_WP_FULLSCREEN => {
                if let Some(ref mut wp) = self.wallpaper {
                    wp.config.pause_on_fullscreen = !wp.config.pause_on_fullscreen;
                    wp.sync_config();
                }
            }
            CMD_WP_BATTERY_THROTTLE => {
                if let Some(ref mut wp) = self.wallpaper {
                    wp.config.throttle_on_battery = !wp.config.throttle_on_battery;
                    wp.sync_config();
                }
            }
            CMD_WP_BATTERY_PAUSE => {
                if let Some(ref mut wp) = self.wallpaper {
                    wp.config.pause_on_battery = !wp.config.pause_on_battery;
                    wp.sync_config();
                }
            }
            CMD_WP_OPEN_DIR => open_folder_in_explorer(&self.wallpapers_dir),
            CMD_NEXT_PRESET => {
                self.cycle_next_preset();
                self.sync_studio_state();
            }
            c if c >= CMD_PRESET_BASE && c < CMD_PRESET_BASE + self.user_presets.len() => {
                let id = self.user_presets[c - CMD_PRESET_BASE].id.clone();
                self.apply_saved_preset(&id);
                self.sync_studio_state();
            }
            c if c >= CMD_WP_ITEM_BASE && c < CMD_WP_ITEM_BASE + self.wallpaper_files.len() => {
                let name = self.wallpaper_files[c - CMD_WP_ITEM_BASE].clone();
                if let Some(ref mut wp) = self.wallpaper {
                    wp.set_active(&name);
                }
            }
            CMD_EXIT => unsafe { PostQuitMessage(0) },
            CMD_WIDGET_CLICKTHROUGH => {
                if let Some(w) = widget_idx.and_then(|i| self.widgets.get_mut(i)) {
                    w.skin.click_through = !w.skin.click_through;
                    let _ = update_widget_keys_in_ini(
                        &w.skin.path,
                        &[("ClickThrough", if w.skin.click_through { "1" } else { "0" }.to_string())],
                    );
                    let ex = unsafe { GetWindowLongPtrW(w.hwnd, GWL_EXSTYLE) } as DWORD;
                    let new_ex = if w.skin.click_through {
                        ex | WS_EX_TRANSPARENT
                    } else {
                        ex & !WS_EX_TRANSPARENT
                    };
                    unsafe {
                        SetWindowLongPtrW(w.hwnd, GWL_EXSTYLE, new_ex as isize);
                        SetWindowPos(
                            w.hwnd,
                            0,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE
                                | SWP_NOSIZE
                                | SWP_NOZORDER
                                | SWP_NOACTIVATE
                                | SWP_FRAMECHANGED,
                        );
                    }
                }
            }
            CMD_WIDGET_HIDE => {
                if let Some(w) = widget_idx.and_then(|i| self.widgets.get(i)) {
                    let path = w.skin.path.clone();
                    let _ = update_widget_keys_in_ini(&path, &[("Enabled", "0".to_string())]);
                    self.queue_or_reload_skins();
                }
            }
            c if c >= CMD_SKIN_BASE && c < CMD_SKIN_BASE + self.all_skins.len() => {
                let idx = c - CMD_SKIN_BASE;
                let skin = &self.all_skins[idx];
                let new_val = if skin.enabled { "0" } else { "1" };
                let _ = update_widget_keys_in_ini(&skin.path, &[("Enabled", new_val.to_string())]);
                self.queue_or_reload_skins();
            }
            _ => {}
        }
        if self.control_center.is_some() {
            self.repaint_control_center();
        }
    }

    pub fn open_or_toggle_control_center(&mut self) {
        if self.control_center.is_some() {
            self.close_control_center();
        } else {
            self.open_control_center();
        }
    }

    pub fn open_control_center(&mut self) {
        self.refresh_startup_cache();
        self.wallpaper_files = list_wallpapers(&self.wallpapers_dir);

        // Prefer the on-demand Edge App Mode FastMeter Studio UI (0 MB RAM when closed).
        // Widget thumbnails are rendered lazily on demand by StudioServer — zero upfront RAM spike!
        if self.studio.is_none() {
            self.studio = StudioServer::start(self.tray_hwnd);
        }
        if self.studio.is_some() {
            self.thumb_cache.ensure_for_files(
                &self.wallpapers_dir,
                &self.wallpaper_files,
                self.tray_hwnd,
                WM_THUMB_READY,
            );
            self.sync_studio_state();
            if let Some(ref studio) = self.studio {
                if studio.launch_edge_app() {
                    if self.tray_hwnd != 0 {
                        unsafe {
                            SetTimer(self.tray_hwnd, TIMER_STUDIO_IDLE_CHECK, 10_000, ptr::null());
                        }
                    }
                    return;
                }
            }
        }

        if let Some(ref cc) = self.control_center {
            let hwnd = cc.hwnd;
            self.repaint_control_center();
            unsafe {
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                );
                SetWindowPos(hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
                ShowWindow(hwnd, SW_SHOW);
                SetForegroundWindow(hwnd);
            }
            return;
        }

        let mut cursor_pt = POINT::default();
        unsafe { GetCursorPos(&mut cursor_pt) };
        let work_rc = query_work_area_for_point(cursor_pt);
        let init_x = work_rc.left + ((work_rc.right - work_rc.left) - CC_WIDTH) / 2;
        let init_y = work_rc.top + ((work_rc.bottom - work_rc.top) - CC_HEIGHT) / 2;

        let title = to_wide("FastMeter Control Center");
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW,
                self.cc_class_wide.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                init_x,
                init_y,
                CC_WIDTH,
                CC_HEIGHT,
                0,
                0,
                self.hinstance,
                ptr::null(),
            )
        };
        if hwnd == 0 {
            return;
        }

        let dpi = unsafe { GetDpiForWindow(hwnd) };
        let dpi_scale = if dpi > 0 { (dpi as f32) / 96.0 } else { 1.0 };
        let phys_w = ((CC_WIDTH as f32) * dpi_scale).round().max(1.0) as i32;
        let phys_h = ((CC_HEIGHT as f32) * dpi_scale).round().max(1.0) as i32;

        let Some(surface) = LayeredSurface::new(phys_w, phys_h) else {
            unsafe { DestroyWindow(hwnd) };
            return;
        };

        let sx = work_rc.left + ((work_rc.right - work_rc.left) - phys_w).max(0) / 2;
        let sy = work_rc.top + ((work_rc.bottom - work_rc.top) - phys_h).max(0) / 2;

        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, self as *mut AppState as isize);
        }

        self.control_center = Some(ControlCenterWindow {
            hwnd,
            surface,
            dpi_scale,
            screen_x: sx,
            screen_y: sy,
            tab: CcTab::Looks,
            scroll_y: 0.0,
            max_scroll: 0.0,
            hovered_idx: None,
            hit_boxes: Vec::new(),
            dragging: false,
            drag_offset: POINT::default(),
            tracking_leave: false,
            clip_y: None,
            color_wheel_rect: None,
        });

        self.thumb_cache.ensure_for_files(
            &self.wallpapers_dir,
            &self.wallpaper_files,
            hwnd,
            WM_THUMB_READY,
        );
        self.repaint_control_center();
        unsafe {
            SetWindowPos(hwnd, HWND_TOPMOST, sx, sy, phys_w, phys_h, SWP_SHOWWINDOW);
            SetWindowPos(hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
        }
    }

    /// Push the latest FastMeter state snapshot & thumbnails into the loopback Studio server.
    pub fn sync_studio_state(&mut self) {
        let Some(ref studio) = self.studio else {
            return;
        };
        let wp_thumbs = self.thumb_cache.snapshot();
        studio.sync_wp_thumbs(&wp_thumbs);

        self.studio_revision = self.studio_revision.wrapping_add(1);
        let app_mem_mb = SnapshotContext::capture().get_app_mem_mb();

        let mut j = String::with_capacity(8192);
        j.push_str(&format!(
            "{{\"revision\":{},\"selected_widget\":{},\"widgets\":[",
            self.studio_revision,
            json_escape(&self.selected_widget_name)
        ));
        for (i, skin) in self.all_skins.iter().enumerate() {
            if i > 0 {
                j.push(',');
            }
            let raw = crate::ini::read_text_with_bom(&skin.path).unwrap_or_default();
            let c = read_widget_colors_from_ini(&raw);
            let act_var = self
                .active_variants
                .get(&skin.name)
                .map(|s| s.as_str())
                .unwrap_or("");
            let act_sz = self
                .widget_sizes
                .get(&skin.name)
                .copied()
                .unwrap_or(WidgetSize::Medium);
            j.push_str(&format!(
                "{{\"name\":{},\"enabled\":{},\"click_through\":{},\"scale\":{:.2},\"size\":{},\"active_variant\":{},\"colors\":{{\"primary\":[{},{},{},{}],\"secondary\":[{},{},{},{}],\"accent\":[{},{},{},{}],\"background\":[{},{},{},{}],\"border\":[{},{},{},{}],\"corner_radius\":{:.1},\"font_face\":{}}}}}",
                json_escape(&skin.name),
                skin.enabled,
                skin.click_through,
                skin.scale,
                json_escape(act_sz.label()),
                json_escape(act_var),
                c.primary[0], c.primary[1], c.primary[2], c.primary[3],
                c.secondary[0], c.secondary[1], c.secondary[2], c.secondary[3],
                c.accent[0], c.accent[1], c.accent[2], c.accent[3],
                c.background[0], c.background[1], c.background[2], c.background[3],
                c.border[0], c.border[1], c.border[2], c.border[3],
                c.corner_radius,
                json_escape(&c.font_face),
            ));
        }
        j.push_str("],\"variants\":[");
        for (i, v) in WIDGET_VARIANTS.iter().enumerate() {
            if i > 0 {
                j.push(',');
            }
            let cat = v.category.skin_name().unwrap_or("Clock");
            j.push_str(&format!(
                "{{\"id\":{},\"category\":{},\"tag\":{},\"name\":{},\"subtitle\":{}}}",
                json_escape(v.id),
                json_escape(cat),
                json_escape(v.tag.label()),
                json_escape(v.name),
                json_escape(v.subtitle),
            ));
        }
        j.push_str("],\"looks\":[");
        for (i, l) in DESKTOP_LOOKS.iter().enumerate() {
            if i > 0 {
                j.push(',');
            }
            let av = l.preview_a.argb();
            let bv = l.preview_b.argb();
            let pa = format!("rgb({},{},{})", (av >> 16) & 0xFF, (av >> 8) & 0xFF, av & 0xFF);
            let pb = format!("rgb({},{},{})", (bv >> 16) & 0xFF, (bv >> 8) & 0xFF, bv & 0xFF);
            j.push_str(&format!(
                "{{\"id\":{},\"name\":{},\"tagline\":{},\"font_face\":{},\"preview_a\":{},\"preview_b\":{}}}",
                json_escape(l.id),
                json_escape(l.name),
                json_escape(l.tagline),
                json_escape(l.font_face),
                json_escape(&pa),
                json_escape(&pb),
            ));
        }
        self.user_presets = load_user_presets(&self.presets_dir);
        j.push_str("],\"user_presets\":[");
        for (i, p) in self.user_presets.iter().enumerate() {
            if i > 0 {
                j.push(',');
            }
            j.push_str(&format!(
                "{{\"id\":{},\"name\":{},\"wallpaper\":{},\"wallpaper_enabled\":{},\"font_face\":{},\"accent_hex\":{},\"global_scale\":{:.2},\"widget_summary\":{}}}",
                json_escape(&p.id),
                json_escape(&p.name),
                json_escape(&p.wallpaper),
                p.wallpaper_enabled,
                json_escape(&p.font_face),
                json_escape(&p.accent_hex),
                p.global_scale,
                json_escape(&p.widget_summary),
            ));
        }
        j.push_str("],\"fonts\":[");
        for (i, (face, short)) in FONT_CHOICES.iter().enumerate() {
            if i > 0 {
                j.push(',');
            }
            j.push_str(&format!(
                "{{\"face\":{},\"short\":{}}}",
                json_escape(face),
                json_escape(short),
            ));
        }
        let wp_enabled = self.wallpaper.as_ref().is_some_and(|w| w.config.enabled);
        let wp_active = self
            .wallpaper
            .as_ref()
            .map(|w| w.config.active.as_str())
            .unwrap_or("");
        let wp_paused = self.wallpaper.as_ref().is_some_and(|w| w.user_paused);
        let wp_full = self
            .wallpaper
            .as_ref()
            .is_some_and(|w| w.config.pause_on_fullscreen);
        let wp_bat_th = self
            .wallpaper
            .as_ref()
            .is_some_and(|w| w.config.throttle_on_battery);
        let wp_bat_pa = self
            .wallpaper
            .as_ref()
            .is_some_and(|w| w.config.pause_on_battery);
        let wp_status = if !wp_enabled {
            "Disabled"
        } else if wp_paused {
            "Paused"
        } else {
            "Running Smooth"
        };
        j.push_str(&format!(
            "],\"wallpapers\":{{\"enabled\":{},\"active\":{},\"paused\":{},\"status_text\":{},\"pause_on_fullscreen\":{},\"throttle_on_battery\":{},\"pause_on_battery\":{},\"files\":[",
            wp_enabled,
            json_escape(wp_active),
            wp_paused,
            json_escape(wp_status),
            wp_full,
            wp_bat_th,
            wp_bat_pa,
        ));
        for (i, f) in self.wallpaper_files.iter().enumerate() {
            if i > 0 {
                j.push(',');
            }
            let is_shader = f.to_ascii_lowercase().ends_with(".hlsl");
            let is_builtin = is_builtin_shader(f);
            j.push_str(&format!(
                "{{\"name\":{},\"is_shader\":{},\"is_builtin\":{}}}",
                json_escape(f),
                is_shader,
                is_builtin,
            ));
        }
        let active_font = self
            .all_skins
            .iter()
            .find_map(|s| s.font_face.as_deref())
            .unwrap_or("Plus Jakarta Sans");
        let active_accent_hex = self
            .all_skins
            .iter()
            .find_map(|s| s.accent_color)
            .map(|c| {
                let v = c.argb();
                format!("#{:02X}{:02X}{:02X}", (v >> 16) & 0xFF, (v >> 8) & 0xFF, v & 0xFF)
            })
            .unwrap_or_else(|| "#38BDF8".to_string());
        let active_radius = self
            .all_skins
            .iter()
            .find(|s| s.enabled && s.background_color.alpha() > 0)
            .map(|s| s.corner_radius)
            .unwrap_or(14.0);
        j.push_str(&format!(
            "]}},\"system\":{{\"boot_ms\":{:.1},\"app_mem_mb\":{:.1},\"logon_task\":{},\"reg_startup\":{},\"grid_snap_on\":{},\"locked\":{},\"arrange_mode\":{},\"global_scale\":{:.2},\"active_look\":{},\"active_user_preset\":{},\"active_font\":{},\"active_accent\":{},\"active_radius\":{:.0}}}}}",
            self.boot_ms,
            app_mem_mb,
            self.cached_logon_task,
            self.cached_reg_autostart,
            self.grid_snap_px > 0,
            self.global_locked,
            self.studio_arrange_mode,
            self.global_scale,
            json_escape(self.active_look.as_deref().unwrap_or("")),
            json_escape(self.active_user_preset.as_deref().unwrap_or("")),
            json_escape(active_font),
            json_escape(&active_accent_hex),
            active_radius,
        ));
        studio.update_state_json(j);
    }

    /// Execute any pending commands sent from the loopback FastMeter Studio UI.
    pub fn process_studio_commands(&mut self) {
        let cmds = match self.studio {
            Some(ref s) => s.drain_commands(),
            None => return,
        };
        if cmds.is_empty() {
            return;
        }
        for cmd in cmds {
            match cmd {
                StudioCommand::SelectWidget(name) => {
                    self.selected_widget_name = name;
                }
                StudioCommand::ApplyVariant { variant_id, size } => {
                    if let Some(v) = WIDGET_VARIANTS.iter().find(|v| v.id == variant_id) {
                        if let Some(sn) = v.category.skin_name() {
                            self.selected_widget_name = sn.to_string();
                            self.widget_sizes.insert(sn.to_string(), size);
                        }
                        self.widget_size = size;
                        self.handle_cc_action(CcAction::ApplyWidgetVariant(v.id));
                    }
                }
                StudioCommand::SetWidgetSize { name, size } => {
                    self.selected_widget_name = name.clone();
                    self.widget_sizes.insert(name.clone(), size);
                    self.widget_size = size;
                    // Rebuild the widget using its active style (or Glass default for that category)
                    let variant_id = self
                        .active_variants
                        .get(&name)
                        .cloned()
                        .unwrap_or_else(|| format!("{}-glass", name.to_ascii_lowercase()));
                    if let Some(v) = WIDGET_VARIANTS.iter().find(|v| v.id == variant_id) {
                        self.handle_cc_action(CcAction::ApplyWidgetVariant(v.id));
                    }
                }
                StudioCommand::SetWidgetEnabled { name, enabled } => {
                    if let Some(skin) = self
                        .all_skins
                        .iter()
                        .find(|s| s.name.eq_ignore_ascii_case(&name))
                    {
                        let _ = update_widget_keys_in_ini(
                            &skin.path,
                            &[("Enabled", if enabled { "1" } else { "0" }.to_string())],
                        );
                        self.reload_skins(false);
                    }
                }
                StudioCommand::SetWidgetClickThrough {
                    name,
                    click_through,
                } => {
                    if let Some(skin) = self
                        .all_skins
                        .iter()
                        .find(|s| s.name.eq_ignore_ascii_case(&name))
                    {
                        let _ = update_widget_keys_in_ini(
                            &skin.path,
                            &[(
                                "ClickThrough",
                                if click_through { "1" } else { "0" }.to_string(),
                            )],
                        );
                        self.reload_skins(false);
                    }
                }
                StudioCommand::SetWidgetScale { name, scale } => {
                    if let Some(skin) = self
                        .all_skins
                        .iter()
                        .find(|s| s.name.eq_ignore_ascii_case(&name))
                    {
                        let _ = update_widget_keys_in_ini(
                            &skin.path,
                            &[("Scale", format!("{:.2}", scale.clamp(0.5, 2.0)))],
                        );
                        self.reload_skins(false);
                    }
                }
                StudioCommand::SetGlobalScale(scale) => {
                    let clamped = scale.clamp(0.75, 1.75);
                    self.global_scale = clamped;
                    let scale_str = format!("{clamped:.2}");
                    for skin in &self.all_skins {
                        let _ = update_widget_keys_in_ini(
                            &skin.path,
                            &[("Scale", scale_str.clone())],
                        );
                    }
                    self.reload_skins(false);
                }
                StudioCommand::SetWidgetFont { name, font } => {
                    if let Some(skin) = self
                        .all_skins
                        .iter()
                        .find(|s| s.name.eq_ignore_ascii_case(&name))
                    {
                        let _ = update_widget_keys_in_ini(&skin.path, &[("FontFace", font)]);
                        self.reload_skins(false);
                    }
                }
                StudioCommand::SetWidgetCornerRadius { name, radius } => {
                    if let Some(skin) = self
                        .all_skins
                        .iter()
                        .find(|s| s.name.eq_ignore_ascii_case(&name))
                    {
                        let _ = update_widget_keys_in_ini(
                            &skin.path,
                            &[("CornerRadius", format!("{:.0}", radius.clamp(0.0, 48.0)))],
                        );
                        self.reload_skins(false);
                    }
                }
                StudioCommand::SetWidgetColor { name, slot, rgba } => {
                    if let Some(skin) = self
                        .all_skins
                        .iter()
                        .find(|s| s.name.eq_ignore_ascii_case(&name))
                    {
                        if let Ok(raw) = crate::ini::read_text_with_bom(&skin.path) {
                            let updated = apply_widget_color_slot_to_ini(&raw, slot, rgba);
                            let _ = crate::ini::write_text_atomic(&skin.path, &updated);
                            self.reload_skins(false);
                        }
                    }
                }
                StudioCommand::MatchWallpaperForWidget { name } => {
                    if let Some(pal) = self.current_wallpaper_palette() {
                        if let Some(skin) = self
                            .all_skins
                            .iter()
                            .find(|s| s.name.eq_ignore_ascii_case(&name))
                        {
                            if let Ok(raw) = crate::ini::read_text_with_bom(&skin.path) {
                                let updated = apply_palette_to_ini(&raw, &pal);
                                let _ = crate::ini::write_text_atomic(&skin.path, &updated);
                                self.reload_skins(false);
                            }
                        }
                    }
                }
                StudioCommand::MatchWallpaperAll => {
                    self.apply_wallpaper_palette_to_all_skins();
                }
                StudioCommand::ApplyLook { look_id } => {
                    if let Some(idx) = DESKTOP_LOOKS.iter().position(|l| l.id == look_id) {
                        self.handle_cc_action(CcAction::ApplyLook(idx));
                    }
                }
                StudioCommand::SaveUserPreset {
                    name,
                    wallpaper,
                    wallpaper_enabled,
                    match_wallpaper,
                    overwrite_id,
                } => {
                    let wp_name = if wallpaper.is_empty() {
                        self.wallpaper
                            .as_ref()
                            .map(|w| w.config.active.clone())
                            .unwrap_or_default()
                    } else {
                        wallpaper
                    };
                    let pal = if match_wallpaper && !wp_name.is_empty() {
                        self.palette_for_wallpaper(&wp_name)
                    } else {
                        None
                    };
                    if let Ok(saved) = save_user_preset(
                        &self.presets_dir,
                        &self.all_skins,
                        &name,
                        &wp_name,
                        wallpaper_enabled,
                        self.global_scale,
                        pal.as_ref(),
                        overwrite_id.as_deref(),
                    ) {
                        self.user_presets = load_user_presets(&self.presets_dir);
                        self.active_user_preset = Some(saved.id.clone());
                        self.active_look = None;
                        if !saved.wallpaper.is_empty() {
                            self.thumb_cache.ensure_for_files(
                                &self.wallpapers_dir,
                                std::slice::from_ref(&saved.wallpaper),
                                self.tray_hwnd,
                                WM_THUMB_READY,
                            );
                        }
                    }
                }
                StudioCommand::ApplyUserPreset { id } => {
                    self.apply_saved_preset(&id);
                }
                StudioCommand::DeleteUserPreset { id } => {
                    if delete_user_preset(&self.presets_dir, &id).is_ok() {
                        if self.active_user_preset.as_deref() == Some(id.as_str()) {
                            self.active_user_preset = None;
                        }
                        self.user_presets = load_user_presets(&self.presets_dir);
                    }
                }
                StudioCommand::CycleUserPreset => {
                    self.cycle_next_preset();
                }
                StudioCommand::ApplyGlobalFont { font } => {
                    self.handle_cc_action(CcAction::ApplyFont(font));
                }
                StudioCommand::SelectWallpaper { name } => {
                    self.handle_cc_action(CcAction::SelectWallpaper(name));
                }
                StudioCommand::AddWallpaper => {
                    self.handle_cc_action(CcAction::AddWallpaperFile);
                    self.thumb_cache.ensure_for_files(
                        &self.wallpapers_dir,
                        &self.wallpaper_files,
                        self.tray_hwnd,
                        WM_THUMB_READY,
                    );
                }
                StudioCommand::DeleteWallpaper { name } => {
                    if !name.is_empty() && !is_builtin_shader(&name) {
                        if let Some(ref mut wp) = self.wallpaper {
                            if wp.config.active.eq_ignore_ascii_case(&name) {
                                let fallback = self
                                    .wallpaper_files
                                    .iter()
                                    .find(|f| !f.eq_ignore_ascii_case(&name))
                                    .cloned()
                                    .unwrap_or_else(|| "SilkMesh.hlsl".to_string());
                                wp.set_active(&fallback);
                            }
                        }
                        let _ = std::fs::remove_file(self.wallpapers_dir.join(&name));
                        crate::wallpaper::remove_poster_cache(&self.wallpapers_dir, &name);
                        self.wallpaper_files = list_wallpapers(&self.wallpapers_dir);
                    }
                }
                StudioCommand::ToggleWpEnabled => self.handle_cc_action(CcAction::ToggleWpEnabled),
                StudioCommand::ToggleWpPause => self.handle_cc_action(CcAction::ToggleWpPause),
                StudioCommand::ToggleWpFullscreen => {
                    self.handle_cc_action(CcAction::ToggleWpFullscreen)
                }
                StudioCommand::ToggleWpBatteryThrottle => {
                    self.handle_cc_action(CcAction::ToggleWpBatteryThrottle)
                }
                StudioCommand::ToggleWpBatteryPause => {
                    self.handle_cc_action(CcAction::ToggleWpBatteryPause)
                }
                StudioCommand::OpenWallpapersDir => open_folder_in_explorer(&self.wallpapers_dir),
                StudioCommand::OpenSkinsDir => open_folder_in_explorer(&self.skins_dir),
                StudioCommand::AutoAlignWidgets => self.auto_align_widgets(),
                StudioCommand::ToggleGridSnap => self.cycle_grid_snap(),
                StudioCommand::SetArrangeMode(en) => {
                    self.studio_arrange_mode = en;
                }
                StudioCommand::ToggleLockAll => {
                    self.global_locked = !self.global_locked;
                }
                StudioCommand::ToggleLogonTask => self.handle_cc_action(CcAction::ToggleLogonTask),
                StudioCommand::ToggleRegistryStartup => {
                    self.handle_cc_action(CcAction::ToggleRegistryStartup)
                }
                StudioCommand::CheckUpdates => self.handle_cc_action(CcAction::CheckUpdates),
                StudioCommand::InstallUpdate => self.handle_cc_action(CcAction::InstallUpdate),
                StudioCommand::StudioClosed => {
                    self.studio_arrange_mode = false;
                    if let Some(ref s) = self.studio {
                        s.set_open(false);
                    }
                    if self.tray_hwnd != 0 {
                        unsafe { KillTimer(self.tray_hwnd, TIMER_STUDIO_IDLE_CHECK) };
                    }
                    self.trim_memory_caches();
                }
            }
        }
        self.sync_studio_state();
    }

    pub fn close_control_center(&mut self) {
        self.eyedropper_active = false;
        if let Some(cc) = self.control_center.take() {
            unsafe {
                ReleaseCapture();
                SetWindowLongPtrW(cc.hwnd, GWLP_USERDATA, 0);
                DestroyWindow(cc.hwnd);
            }
        }
        self.trim_memory_caches();
    }

    fn palette_for_wallpaper(&self, name: &str) -> Option<WallpaperPalette> {
        let thumbs = self.thumb_cache.snapshot();
        if let Some(t) = thumbs.get(name) {
            return Some(extract_wallpaper_palette(t));
        }
        if name.to_ascii_lowercase().ends_with(".hlsl") {
            let t = render_shader_thumb(name, 96, 60);
            return Some(extract_wallpaper_palette(&t));
        }
        None
    }

    fn current_wallpaper_palette(&self) -> Option<WallpaperPalette> {
        let active = self.wallpaper.as_ref().map(|w| w.config.active.as_str())?;
        self.palette_for_wallpaper(active)
    }

    pub fn apply_saved_preset(&mut self, id: &str) {
        let Ok(preset) = apply_user_preset(&self.presets_dir, id, &self.skins_dir) else {
            return;
        };
        self.global_scale = preset.global_scale;
        self.active_user_preset = Some(preset.id.clone());
        self.active_look = None;
        if let Some(ref mut wp) = self.wallpaper {
            if !preset.wallpaper.is_empty() {
                wp.config.active = preset.wallpaper.clone();
            }
            wp.config.enabled = preset.wallpaper_enabled;
            wp.sync_config();
        }
        self.reload_skins(false);
        self.trim_memory_caches();
    }

    pub fn cycle_next_preset(&mut self) {
        self.user_presets = load_user_presets(&self.presets_dir);
        if !self.user_presets.is_empty() {
            let cur_idx = self
                .active_user_preset
                .as_deref()
                .and_then(|cur| self.user_presets.iter().position(|p| p.id == cur));
            let next_idx = match cur_idx {
                Some(i) => (i + 1) % self.user_presets.len(),
                None => 0,
            };
            let next_id = self.user_presets[next_idx].id.clone();
            self.apply_saved_preset(&next_id);
            return;
        }
        let cur_look = self
            .active_look
            .as_deref()
            .and_then(|cur| DESKTOP_LOOKS.iter().position(|l| l.id == cur));
        let next_look = match cur_look {
            Some(i) => (i + 1) % DESKTOP_LOOKS.len(),
            None => 0,
        };
        self.handle_cc_action(CcAction::ApplyLook(next_look));
    }

    fn apply_wallpaper_palette_to_all_skins(&mut self) {
        let Some(pal) = self.current_wallpaper_palette() else {
            return;
        };
        for skin in &self.all_skins {
            if let Ok(raw) = crate::ini::read_text_with_bom(&skin.path) {
                let updated = apply_palette_to_ini(&raw, &pal);
                let _ = crate::ini::write_text_atomic(&skin.path, &updated);
            }
        }
        self.reload_skins(false);
    }

    pub fn repaint_control_center(&mut self) {
        if self.control_center.is_none() {
            return;
        }
        let need_previews = self
            .control_center
            .as_ref()
            .is_some_and(|c| c.tab == CcTab::Widgets)
            && self.widget_previews.is_empty();
        if need_previews {
            let pal = if self.match_wallpaper_colors {
                self.current_wallpaper_palette()
            } else {
                None
            };
            for v in WIDGET_VARIANTS {
                if let Some(img) = render_widget_variant_preview(
                    v,
                    self.widget_size,
                    pal.as_ref(),
                    &mut self.render_cache,
                ) {
                    self.widget_previews.insert(v.id.to_string(), img);
                }
            }
        }
        if self.color_wheel_thumb.is_none() {
            self.color_wheel_thumb = Some(Arc::new(render_color_wheel_thumb(136)));
        }
        let app_mem_mb = SnapshotContext::capture().get_app_mem_mb();
        let update_status = self.updater.snapshot();

        let Some(ref mut cc) = self.control_center else {
            return;
        };
        let wp_cfg = self.wallpaper.as_ref().map(|w| &w.config);
        let wp_user_paused = self.wallpaper.as_ref().map(|w| w.user_paused).unwrap_or(false);
        let wp_pause_reason = self
            .wallpaper
            .as_ref()
            .map(|w| w.current_pause_reason())
            .unwrap_or(crate::desktop_host::PauseReason::None);
        let wp_error = self.wallpaper.as_ref().and_then(|w| w.last_error());
        let wp_thumbs = self.thumb_cache.snapshot();
        let active_font = self
            .all_skins
            .iter()
            .find_map(|s| s.font_face.as_deref())
            .unwrap_or("Segoe UI");

        let vm = CcViewModel {
            tab: cc.tab,
            scroll_y: cc.scroll_y,
            hovered_idx: cc.hovered_idx,
            peeking: self.peeking,
            panel_visible: self.panel_visible,
            global_locked: self.global_locked,
            grid_snap_px: self.grid_snap_px,
            boot_ms: self.boot_ms,
            app_mem_mb,
            skins: &self.all_skins,
            wp_cfg,
            wp_user_paused,
            wp_pause_reason,
            wp_error: wp_error.as_deref(),
            wp_files: &self.wallpaper_files,
            wp_thumbs: &wp_thumbs,
            active_look: self.active_look.as_deref(),
            active_font,
            widget_category: self.widget_category,
            widget_size: self.widget_size,
            widget_tag: self.widget_tag,
            active_variants: &self.active_variants,
            widget_previews: &self.widget_previews,
            color_wheel: self.color_wheel_thumb.as_ref(),
            selected_widget_color: self.selected_widget_color,
            eyedropper_active: self.eyedropper_active,
            match_wallpaper_colors: self.match_wallpaper_colors,
            logon_task_enabled: self.cached_logon_task,
            reg_startup_enabled: self.cached_reg_autostart,
            hotkey_failures: &self.hotkey_failures,
            update_status: &update_status,
        };
        render_control_center(cc, &vm, &mut self.render_cache);
    }

    pub fn handle_cc_action(&mut self, action: CcAction) {
        match action {
            CcAction::Close => {
                self.close_control_center();
                return;
            }
            CcAction::SwitchTab(tab) => {
                if matches!(tab, CcTab::Wallpapers) {
                    self.wallpaper_files = list_wallpapers(&self.wallpapers_dir);
                    if let Some(ref cc) = self.control_center {
                        self.thumb_cache.ensure_for_files(
                            &self.wallpapers_dir,
                            &self.wallpaper_files,
                            cc.hwnd,
                            WM_THUMB_READY,
                        );
                    }
                }
                if let Some(ref mut cc) = self.control_center {
                    cc.tab = tab;
                    cc.scroll_y = 0.0;
                    cc.hovered_idx = None;
                }
            }
            CcAction::ApplyLook(idx) => {
                if let Some(look) = DESKTOP_LOOKS.get(idx) {
                    self.active_look = Some(look.id.to_string());
                    self.active_user_preset = None;
                    let work = query_work_area_for_hwnd(self.tray_hwnd);
                    let dpi = if self.tray_hwnd != 0 {
                        let d = unsafe { GetDpiForWindow(self.tray_hwnd) };
                        if d > 0 { (d as f32) / 96.0 } else { 1.0 }
                    } else {
                        1.0
                    };
                    let templates = build_look_skins(look, work, dpi);
                    for (skin_name, content) in templates {
                        let skin_dir = self.skins_dir.join(skin_name);
                        let _ = std::fs::create_dir_all(&skin_dir);
                        let ini_path = skin_dir.join(format!("{skin_name}.ini"));
                        let tmp_path = skin_dir.join(format!("{skin_name}.ini.tmp"));
                        if std::fs::write(&tmp_path, content.as_bytes()).is_ok() {
                            if std::fs::rename(&tmp_path, &ini_path).is_err() {
                                let _ = std::fs::write(&ini_path, content.as_bytes());
                                let _ = std::fs::remove_file(&tmp_path);
                            }
                        }
                    }
                    if let Some(ref mut wp) = self.wallpaper {
                        wp.set_active(look.wallpaper);
                    }
                    self.reload_skins(false);
                    self.trim_memory_caches();
                }
            }
            CcAction::ApplyFont(face) => {
                let paths: Vec<PathBuf> = self.all_skins.iter().map(|s| s.path.clone()).collect();
                for path in paths {
                    let _ = update_widget_keys_in_ini(&path, &[("FontFace", face.clone())]);
                }
                self.reload_skins(false);
            }
            CcAction::AddWallpaperFile => {
                let owner = self.control_center.as_ref().map(|c| c.hwnd).unwrap_or(0);
                if let Some(src) = pick_wallpaper_file(owner) {
                    if let Some(fname) = src.file_name().and_then(|n| n.to_str()) {
                        let _ = std::fs::create_dir_all(&self.wallpapers_dir);
                        let dst = self.wallpapers_dir.join(fname);
                        let ok = src == dst || std::fs::copy(&src, &dst).is_ok();
                        if ok {
                            self.wallpaper_files = list_wallpapers(&self.wallpapers_dir);
                            if let Some(ref cc) = self.control_center {
                                self.thumb_cache.ensure_for_files(
                                    &self.wallpapers_dir,
                                    &self.wallpaper_files,
                                    cc.hwnd,
                                    WM_THUMB_READY,
                                );
                            }
                            if let Some(ref mut wp) = self.wallpaper {
                                wp.set_active(fname);
                            }
                        }
                    }
                }
            }
            CcAction::TogglePeek => self.toggle_peek(),
            CcAction::TogglePanelHide => self.toggle_panel_visibility(),
            CcAction::ToggleWpEnabled => {
                if let Some(ref mut wp) = self.wallpaper {
                    wp.toggle_enabled();
                }
                self.refresh_glass_backdrop();
                self.refresh_all_widgets_now();
            }
            CcAction::ToggleWpPause => {
                if let Some(ref mut wp) = self.wallpaper {
                    wp.toggle_pause();
                }
            }
            CcAction::ToggleWpFullscreen => {
                if let Some(ref mut wp) = self.wallpaper {
                    wp.config.pause_on_fullscreen = !wp.config.pause_on_fullscreen;
                    wp.sync_config();
                }
            }
            CcAction::ToggleWpBatteryThrottle => {
                if let Some(ref mut wp) = self.wallpaper {
                    wp.config.throttle_on_battery = !wp.config.throttle_on_battery;
                    wp.sync_config();
                }
            }
            CcAction::ToggleWpBatteryPause => {
                if let Some(ref mut wp) = self.wallpaper {
                    wp.config.pause_on_battery = !wp.config.pause_on_battery;
                    wp.sync_config();
                }
            }
            CcAction::DeleteActiveWallpaper => {
                if let Some(ref mut wp) = self.wallpaper {
                    let active = wp.config.active.clone();
                    if !active.is_empty() && !is_builtin_shader(&active) {
                        let target_path = self.wallpapers_dir.join(&active);
                        // Switch away first so file handle is released before removal
                        let fallback = self
                            .wallpaper_files
                            .iter()
                            .find(|f| !f.eq_ignore_ascii_case(&active))
                            .cloned()
                            .unwrap_or_else(|| "SilkMesh.hlsl".to_string());
                        wp.set_active(&fallback);
                        let _ = std::fs::remove_file(&target_path);
                        crate::wallpaper::remove_poster_cache(&self.wallpapers_dir, &active);
                        self.wallpaper_files = list_wallpapers(&self.wallpapers_dir);
                    }
                }
            }
            CcAction::OpenWallpapersDir => open_folder_in_explorer(&self.wallpapers_dir),
            CcAction::SelectWallpaper(name) => {
                if let Some(ref mut wp) = self.wallpaper {
                    wp.set_active(&name);
                }
                self.refresh_glass_backdrop();
                if self.match_wallpaper_colors {
                    self.widget_previews.clear();
                    self.apply_wallpaper_palette_to_all_skins();
                } else {
                    self.refresh_all_widgets_now();
                }
            }
            CcAction::SelectWidgetCategory(cat) => {
                self.widget_category = cat;
                if let Some(ref mut cc) = self.control_center {
                    cc.scroll_y = 0.0;
                    cc.hovered_idx = None;
                }
            }
            CcAction::SelectWidgetSize(sz) => {
                self.widget_size = sz;
                self.widget_previews.clear();
                // Rebuild the active category's widget in the new true form-factor layout!
                if let Some(target_skin) = self.widget_category.skin_name() {
                    self.widget_sizes.insert(target_skin.to_string(), sz);
                    let vid = self
                        .active_variants
                        .get(target_skin)
                        .cloned()
                        .unwrap_or_else(|| format!("{}-glass", target_skin.to_ascii_lowercase()));
                    if let Some(v) = WIDGET_VARIANTS.iter().find(|v| v.id == vid) {
                        self.handle_cc_action(CcAction::ApplyWidgetVariant(v.id));
                        return;
                    }
                }
            }
            CcAction::SelectWidgetTag(tag) => {
                self.widget_tag = tag;
                if let Some(ref mut cc) = self.control_center {
                    cc.scroll_y = 0.0;
                    cc.hovered_idx = None;
                }
            }
            CcAction::ApplyWidgetVariant(variant_id) => {
                if let Some(variant) = WIDGET_VARIANTS.iter().find(|v| v.id == variant_id) {
                    let target_name = variant.category.skin_name().unwrap_or("Clock");
                    let (cur_x, cur_y) = self
                        .all_skins
                        .iter()
                        .find(|s| s.name.eq_ignore_ascii_case(target_name))
                        .map(|s| (s.x, s.y))
                        .unwrap_or((40, 40));
                    let pal = if self.match_wallpaper_colors {
                        self.current_wallpaper_palette()
                    } else {
                        None
                    };
                    if let Some((skin_name, content)) = build_widget_variant_ini(
                        variant,
                        self.widget_size,
                        cur_x,
                        cur_y,
                        self.global_scale,
                        pal.as_ref(),
                    ) {
                        let skin_dir = self.skins_dir.join(skin_name);
                        let _ = std::fs::create_dir_all(&skin_dir);
                        let ini_path = skin_dir.join(format!("{skin_name}.ini"));
                        let tmp_path = skin_dir.join(format!("{skin_name}.ini.tmp"));
                        if std::fs::write(&tmp_path, content.as_bytes()).is_ok() {
                            if std::fs::rename(&tmp_path, &ini_path).is_err() {
                                let _ = std::fs::write(&ini_path, content.as_bytes());
                                let _ = std::fs::remove_file(&tmp_path);
                            }
                        }
                        self.active_variants
                            .insert(skin_name.to_string(), variant.id.to_string());
                        if self.widget_category == WidgetCategory::All {
                            self.widget_category = variant.category;
                        }
                        self.active_look = None;
                        self.reload_skins(false);
                    }
                }
            }
            CcAction::PickWidgetColorWheel(r, g, b) => {
                self.selected_widget_color = Color::from_rgba(r, g, b, 255);
                self.match_wallpaper_colors = false;
                let target_skin = self.widget_category.skin_name().unwrap_or("Clock");
                if let Some(skin) = self
                    .all_skins
                    .iter()
                    .find(|s| s.name.eq_ignore_ascii_case(target_skin))
                {
                    if let Ok(raw) = crate::ini::read_text_with_bom(&skin.path) {
                        let updated = apply_custom_color_to_ini(&raw, r, g, b);
                        let _ = crate::ini::write_text_atomic(&skin.path, &updated);
                        self.reload_skins(false);
                    }
                }
            }
            CcAction::StartEyedropper => {
                if let Some(ref cc) = self.control_center {
                    self.eyedropper_active = !self.eyedropper_active;
                    if self.eyedropper_active {
                        unsafe {
                            SetCapture(cc.hwnd);
                            SetCursor(LoadCursorW(0, IDC_CROSS as *const u16));
                        }
                    } else {
                        unsafe { ReleaseCapture() };
                    }
                }
            }
            CcAction::ToggleMatchWallpaper => {
                self.match_wallpaper_colors = !self.match_wallpaper_colors;
                self.widget_previews.clear();
                if self.match_wallpaper_colors {
                    self.apply_wallpaper_palette_to_all_skins();
                }
            }
            CcAction::ToggleLockAll => self.global_locked = !self.global_locked,
            CcAction::CycleGridSnap => self.cycle_grid_snap(),
            CcAction::AutoAlignWidgets => self.auto_align_widgets(),
            CcAction::ToggleSkinEnabled(idx) => {
                if let Some(skin) = self.all_skins.get(idx) {
                    let new_val = if skin.enabled { "0" } else { "1" };
                    let _ = update_widget_keys_in_ini(&skin.path, &[("Enabled", new_val.to_string())]);
                    self.reload_skins(false);
                }
            }
            CcAction::ToggleSkinClickThrough(idx) => {
                if let Some(skin) = self.all_skins.get(idx) {
                    let new_val = if skin.click_through { "0" } else { "1" };
                    let _ = update_widget_keys_in_ini(
                        &skin.path,
                        &[("ClickThrough", new_val.to_string())],
                    );
                    self.reload_skins(false);
                }
            }
            CcAction::ToggleLogonTask => {
                toggle_logon_task();
                self.cached_logon_task = is_logon_task_enabled();
            }
            CcAction::ToggleRegistryStartup => {
                toggle_autostart();
                self.cached_reg_autostart = is_autostart_enabled();
            }
            CcAction::CheckUpdates => {
                self.updater.check_async(self.exe_dir(), self.tray_hwnd);
            }
            CcAction::InstallUpdate => {
                if let UpdateStatus::Available(m) = self.updater.snapshot() {
                    self.updater.download_and_install_async(m, self.tray_hwnd);
                }
            }
        }
        self.repaint_control_center();
    }

    pub fn cycle_grid_snap(&mut self) {
        self.grid_snap_px = if self.grid_snap_px > 0 { 0 } else { 24 };
    }

    pub fn auto_align_widgets(&mut self) {
        if self.widgets.is_empty() {
            return;
        }
        // Group widgets by monitor handle so multi-monitor layouts stay on their respective display.
        let mut by_mon: Vec<(isize, RECT, f32, Vec<usize>)> = Vec::new();
        for (idx, w) in self.widgets.iter().enumerate() {
            let mon = unsafe { MonitorFromWindow(w.hwnd, MONITOR_DEFAULTTONEAREST) };
            let work = query_work_area_for_hwnd(w.hwnd);
            if let Some(group) = by_mon.iter_mut().find(|g| g.0 == mon) {
                group.3.push(idx);
            } else {
                by_mon.push((mon, work, w.dpi_scale, vec![idx]));
            }
        }
        for (_, work, dpi_scale, indices) in by_mon {
            let sizes: Vec<(i32, i32)> = indices
                .iter()
                .map(|&i| (self.widgets[i].surface.width, self.widgets[i].surface.height))
                .collect();
            let positions = compute_auto_arrange(&sizes, work, dpi_scale);
            for (&i, (nx, ny)) in indices.iter().zip(positions) {
                let w = &mut self.widgets[i];
                w.screen_x = nx;
                w.screen_y = ny;
                unsafe {
                    SetWindowPos(
                        w.hwnd,
                        0,
                        nx,
                        ny,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                let lx = to_logical_coord(nx, w.dpi_scale);
                let ly = to_logical_coord(ny, w.dpi_scale);
                w.skin.x = lx;
                w.skin.y = ly;
                let _ = update_widget_keys_in_ini(
                    &w.skin.path,
                    &[("X", lx.to_string()), ("Y", ly.to_string())],
                );
            }
        }
    }
    fn finish_widget_drag(&mut self, widget_idx: usize, release_capture: bool) {
        self.grid_overlay = None;
        let Some(w) = self.widgets.get_mut(widget_idx) else {
            return;
        };
        let was_dragging = w.dragging;
        let was_pending = w.drag_pending;
        w.dragging = false;
        w.drag_pending = false;
        if release_capture && (was_dragging || was_pending) {
            unsafe { ReleaseCapture() };
        }
        if !was_dragging {
            return;
        }
        let lx = to_logical_coord(w.screen_x, w.dpi_scale);
        let ly = to_logical_coord(w.screen_y, w.dpi_scale);
        w.skin.x = lx;
        w.skin.y = ly;
        let _ = update_widget_keys_in_ini(
            &w.skin.path,
            &[("X", lx.to_string()), ("Y", ly.to_string())],
        );
    }
}

#[inline]
fn resolve_clamped_coord_in_rect(
    val: i32,
    range_start: i32,
    range_end: i32,
    widget_dim: i32,
    dpi_scale: f32,
) -> i32 {
    let scaled = ((val as f32) * dpi_scale).round() as i32;
    let raw = if val < 0 {
        range_end + scaled
    } else if val >= range_start {
        scaled
    } else {
        range_start + scaled
    };
    let max_pos = (range_end - widget_dim).max(range_start);
    raw.clamp(range_start, max_pos)
}

#[inline]
fn to_logical_coord(screen_pos: i32, dpi_scale: f32) -> i32 {
    ((screen_pos as f32) / dpi_scale).round() as i32
}

fn append_menu_item(menu: HMENU, flags: UINT, id: usize, label: &str) {
    let wide = to_wide(label);
    unsafe { AppendMenuW(menu, flags, id, wide.as_ptr()) };
}

fn open_folder_in_explorer(dir: &Path) {
    let op = to_wide("open");
    let path = to_wide(&dir.to_string_lossy());
    unsafe {
        ShellExecuteW(0, op.as_ptr(), path.as_ptr(), ptr::null(), ptr::null(), SW_SHOW);
    }
}

pub fn is_autostart_enabled() -> bool {
    let subkey = to_wide(RUN_REG_KEY);
    let val_name = to_wide(RUN_VALUE_NAME);
    let mut hkey: HKEY = 0;
    let res = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
    if res != 0 {
        return false;
    }
    let mut ty: DWORD = 0;
    let mut size: DWORD = 0;
    let exists = unsafe {
        RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            ptr::null_mut(),
            &mut ty,
            ptr::null_mut(),
            &mut size,
        )
    } == 0;
    unsafe { RegCloseKey(hkey) };
    exists
}

pub fn enable_registry_startup() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let subkey = to_wide(RUN_REG_KEY);
    let val_name = to_wide(RUN_VALUE_NAME);
    let mut hkey: HKEY = 0;
    let res = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_WRITE, &mut hkey) };
    if res != 0 {
        return false;
    }
    let cmd = format!("\"{}\"", exe.display());
    let wide = to_wide(&cmd);
    let byte_len = (wide.len() * 2) as DWORD;
    let ok = unsafe {
        RegSetValueExW(
            hkey,
            val_name.as_ptr(),
            0,
            REG_SZ,
            wide.as_ptr() as *const u8,
            byte_len,
        )
    } == 0;
    unsafe { RegCloseKey(hkey) };
    ok
}

pub fn disable_registry_startup() -> bool {
    let subkey = to_wide(RUN_REG_KEY);
    let val_name = to_wide(RUN_VALUE_NAME);
    let mut hkey: HKEY = 0;
    let res = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_WRITE, &mut hkey) };
    if res != 0 {
        return false;
    }
    let ok = unsafe { RegDeleteValueW(hkey, val_name.as_ptr()) } == 0;
    unsafe { RegCloseKey(hkey) };
    ok
}

fn toggle_autostart() {
    if is_autostart_enabled() {
        disable_registry_startup();
    } else {
        enable_registry_startup();
    }
}

pub fn is_logon_task_enabled() -> bool {
    Command::new("schtasks")
        .args(["/Query", "/TN", TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .is_ok_and(|o| o.status.success())
}

pub fn enable_logon_task() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let tr = format!("\"{}\"", exe.display());
    let out = Command::new("schtasks")
        .args(["/Create", "/TN", TASK_NAME, "/TR", &tr, "/SC", "ONLOGON", "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        Err(format!("{}{}", err.trim(), stdout.trim()))
    }
}

pub fn disable_logon_task() -> Result<(), String> {
    let out = Command::new("schtasks")
        .args(["/Delete", "/TN", TASK_NAME, "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(err.trim().to_string())
    }
}

fn toggle_logon_task() {
    if is_logon_task_enabled() {
        let _ = disable_logon_task();
    } else {
        let _ = enable_logon_task();
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let app_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut AppState;
    if !app_ptr.is_null() {
        if msg == WM_TRAYICON {
            let ev = (lparam as u32) & 0xFFFF;
            if ev == WM_LBUTTONUP {
                unsafe { (*app_ptr).open_control_center() };
                return 0;
            } else if ev == WM_RBUTTONUP || ev == WM_CONTEXTMENU {
                unsafe { (*app_ptr).show_tray_menu() };
                return 0;
            }
        } else if msg == WM_OPEN_CONTROL_CENTER {
            unsafe { (*app_ptr).open_control_center() };
            return 0;
        } else if msg == WM_RELOAD_SKINS {
            unsafe { (*app_ptr).reload_skins(false) };
            return 0;
        } else if msg == WM_STUDIO_CMD {
            unsafe { (*app_ptr).process_studio_commands() };
            return 0;
        } else if msg == WM_THUMB_READY {
            unsafe {
                let app = &mut *app_ptr;
                let prev_key = app.glass_backdrop_key.clone();
                app.refresh_glass_backdrop();
                if app.glass_backdrop_key != prev_key {
                    app.refresh_all_widgets_now();
                }
                app.sync_studio_state();
            }
            return 0;
        } else if msg == WM_UPDATE_NOTIFY {
            if wparam == 1 {
                unsafe { PostQuitMessage(0) };
            } else {
                unsafe {
                    let app = &mut *app_ptr;
                    if let UpdateStatus::Available(m) = app.updater.snapshot() {
                        if app.last_notified_update.as_deref() != Some(m.version.as_str()) {
                            app.last_notified_update = Some(m.version.clone());
                            app.show_update_toast(&m.version);
                        }
                    }
                    if app.control_center.is_some() {
                        app.repaint_control_center();
                    }
                }
            }
            return 0;
        } else if msg == WM_TIMER && wparam == TIMER_AUTO_UPDATE_INIT {
            unsafe {
                KillTimer(hwnd, TIMER_AUTO_UPDATE_INIT);
                (*app_ptr).trigger_background_update_check();
            }
            return 0;
        } else if msg == WM_TIMER && wparam == TIMER_AUTO_UPDATE_PERIODIC {
            unsafe { (*app_ptr).trigger_background_update_check() };
            return 0;
        } else if msg == WM_TIMER && wparam == TIMER_POST_BOOT_TRIM {
            unsafe {
                KillTimer(hwnd, TIMER_POST_BOOT_TRIM);
                (*app_ptr).trim_memory_caches();
            }
            return 0;
        } else if msg == WM_TIMER && wparam == TIMER_STUDIO_IDLE_CHECK {
            unsafe {
                let app = &mut *app_ptr;
                if app
                    .studio
                    .as_ref()
                    .is_some_and(|s| s.is_idle_past(12_000))
                {
                    if let Some(ref s) = app.studio {
                        s.set_open(false);
                    }
                    app.studio_arrange_mode = false;
                    KillTimer(hwnd, TIMER_STUDIO_IDLE_CHECK);
                    app.trim_memory_caches();
                }
            }
            return 0;
        } else if msg == WM_TIMER && wparam == TIMER_POST_BOOT_REFRESH {
            unsafe {
                KillTimer(hwnd, TIMER_POST_BOOT_REFRESH);
                (*app_ptr).refresh_all_widgets_now();
            }
            return 0;
        } else if msg == WM_TIMER && wparam == TIMER_MEDIA_NUDGE {
            unsafe {
                KillTimer(hwnd, TIMER_MEDIA_NUDGE);
                (*app_ptr).refresh_all_widgets_now();
            }
            return 0;
        } else if msg == WM_HOTKEY {
            match wparam as i32 {
                HOTKEY_PEEK | HOTKEY_PEEK_ALT => unsafe { (*app_ptr).toggle_peek() },
                HOTKEY_TOGGLE_HIDE => unsafe { (*app_ptr).toggle_panel_visibility() },
                HOTKEY_WP_PAUSE => unsafe {
                    if let Some(ref mut wp) = (*app_ptr).wallpaper {
                        wp.toggle_pause();
                    }
                },
                HOTKEY_CONTROL_CENTER => unsafe {
                    (*app_ptr).open_or_toggle_control_center();
                },
                HOTKEY_NEXT_PRESET => unsafe {
                    let app = &mut *app_ptr;
                    app.cycle_next_preset();
                    app.sync_studio_state();
                },
                _ => {}
            }
            unsafe {
                if (*app_ptr).control_center.is_some() && wparam as i32 != HOTKEY_CONTROL_CENTER {
                    (*app_ptr).repaint_control_center();
                }
            }
            return 0;
        }
    }
    if msg == WM_DESTROY {
        unsafe { PostQuitMessage(0) };
        return 0;
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn hit_test_button(w: &WidgetInstance, client_x: i32, client_y: i32) -> Option<(usize, ButtonAction)> {
    let lx = (client_x as f32) / w.render_scale;
    let ly = (client_y as f32) / w.render_scale;
    for (idx, meter) in w.skin.meters.iter().enumerate() {
        if let MeterKind::Button { action, .. } = meter.kind {
            if lx >= meter.x && lx <= meter.x + meter.w && ly >= meter.y && ly <= meter.y + meter.h
            {
                return Some((idx, action));
            }
        }
    }
    None
}

unsafe extern "system" fn widget_wnd_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let app_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut AppState;
    if app_ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    if msg == WM_DESTROY {
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) };
        return 0;
    }

    let app = unsafe { &mut *app_ptr };
    let Some(widget_idx) = app.widget_index_by_hwnd(hwnd) else {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };

    match msg {
        WM_TIMER if wparam == TIMER_WIDGET_UPDATE => {
            app.tick_widget(widget_idx);
            0
        }
        WM_SYSCOMMAND => {
            if app.widgets[widget_idx].skin.position == PositionMode::Desktop
                && (wparam & 0xFFF0) == SC_MINIMIZE
            {
                return 0;
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_WINDOWPOSCHANGING => {
            if !app.peeking && app.widgets[widget_idx].skin.position == PositionMode::Desktop {
                let wp = lparam as *mut WINDOWPOS;
                if !wp.is_null() && unsafe { ((*wp).flags & SWP_NOZORDER) == 0 } {
                    unsafe {
                        (*wp).hwndInsertAfter = HWND_BOTTOM;
                    }
                }
            }
            0
        }
        WM_SETCURSOR => {
            let w = &app.widgets[widget_idx];
            let mut pt = POINT::default();
            unsafe { GetCursorPos(&mut pt) };
            let cx = pt.x - w.screen_x;
            let cy = pt.y - w.screen_y;
            let cursor_id = if hit_test_button(w, cx, cy).is_some() {
                IDC_HAND
            } else {
                IDC_ARROW
            };
            unsafe {
                let hcur = LoadCursorW(0, cursor_id as *const u16);
                SetCursor(hcur);
            }
            1
        }
        WM_LBUTTONDOWN => {
            let cx = (lparam & 0xFFFF) as i16 as i32;
            let cy = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            if let Some((_, action)) = hit_test_button(&app.widgets[widget_idx], cx, cy) {
                if app.execute_button_action(action) {
                    app.repaint_single_widget(widget_idx);
                }
                return 0;
            }
            let studio_open = app.studio.as_ref().is_some_and(|s| s.is_open());
            if studio_open && !app.studio_arrange_mode {
                // Direct desktop click-to-select: select this widget in Studio without moving it!
                app.selected_widget_name = app.widgets[widget_idx].skin.name.clone();
                app.sync_studio_state();
                return 0;
            }
            let can_drag = app.widgets[widget_idx].skin.draggable
                && !app.global_locked
                && app.control_center.is_none();
            if can_drag {
                let mut pt = POINT::default();
                unsafe {
                    GetCursorPos(&mut pt);
                    SetCapture(hwnd);
                }
                let w = &mut app.widgets[widget_idx];
                w.drag_pending = true;
                w.drag_start_cursor = pt;
                w.dragging = false;
                w.drag_offset = POINT {
                    x: pt.x - w.screen_x,
                    y: pt.y - w.screen_y,
                };
            }
            0
        }
        WM_MOUSEMOVE => {
            if app.widgets[widget_idx].drag_pending && !app.widgets[widget_idx].dragging {
                let mut pt = POINT::default();
                unsafe { GetCursorPos(&mut pt) };
                let dx = (pt.x - app.widgets[widget_idx].drag_start_cursor.x).abs();
                let dy = (pt.y - app.widgets[widget_idx].drag_start_cursor.y).abs();
                let deadzone = (10.0 * app.widgets[widget_idx].dpi_scale).round().max(8.0) as i32;
                if dx >= deadzone || dy >= deadzone {
                    let (wx, wy, ww, wh, dpi_scale) = {
                        let w = &mut app.widgets[widget_idx];
                        w.drag_pending = false;
                        w.dragging = true;
                        (w.screen_x, w.screen_y, w.surface.width, w.surface.height, w.dpi_scale)
                    };
                    if app.grid_overlay.is_none() {
                        if let Some(mut ov) = GridOverlay::create(
                            app.hinstance,
                            &app.grid_class_wide,
                            pt,
                            dpi_scale,
                        ) {
                            let drag_rect = SnapRect { x: wx, y: wy, w: ww, h: wh };
                            let alt_bypass = unsafe { GetKeyState(VK_MENU) } < 0;
                            let snap = crate::grid::SnapResult {
                                x: wx,
                                y: wy,
                                guides: Vec::new(),
                                snapped_kind: None,
                            };
                            ov.render(
                                app.grid_snap_px,
                                drag_rect,
                                &snap,
                                alt_bypass,
                                &mut app.render_cache,
                            );
                            app.grid_overlay = Some(ov);
                        }
                    }
                }
            }
            if app.widgets[widget_idx].dragging {
                let mut pt = POINT::default();
                unsafe { GetCursorPos(&mut pt) };
                let raw_x = pt.x - app.widgets[widget_idx].drag_offset.x;
                let raw_y = pt.y - app.widgets[widget_idx].drag_offset.y;

                let mut others = Vec::with_capacity(app.widgets.len());
                for other in &app.widgets {
                    if other.hwnd != hwnd {
                        others.push(SnapRect {
                            x: other.screen_x,
                            y: other.screen_y,
                            w: other.surface.width,
                            h: other.surface.height,
                        });
                    }
                }
                let cur_work = query_work_area_for_point(pt);
                if let Some(ref ov) = app.grid_overlay {
                    if ov.work_rect != cur_work {
                        let dpi_scale = app.widgets[widget_idx].dpi_scale;
                        app.grid_overlay =
                            GridOverlay::create(app.hinstance, &app.grid_class_wide, pt, dpi_scale);
                    }
                }
                let work_rect = app
                    .grid_overlay
                    .as_ref()
                    .map(|ov| ov.work_rect)
                    .unwrap_or(cur_work);
                let alt_bypass = unsafe { GetKeyState(VK_MENU) } < 0;
                let snap = {
                    let w = &app.widgets[widget_idx];
                    compute_snap(
                        raw_x,
                        raw_y,
                        w.surface.width,
                        w.surface.height,
                        work_rect,
                        w.dpi_scale,
                        app.grid_snap_px,
                        &others,
                        alt_bypass,
                    )
                };
                let (drag_rect, is_glass) = {
                    let w = &mut app.widgets[widget_idx];
                    w.screen_x = snap.x;
                    w.screen_y = snap.y;
                    unsafe {
                        SetWindowPos(
                            hwnd,
                            0,
                            w.screen_x,
                            w.screen_y,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                    let a = w.skin.background_color.alpha();
                    (
                        SnapRect {
                            x: w.screen_x,
                            y: w.screen_y,
                            w: w.surface.width,
                            h: w.surface.height,
                        },
                        a > 0 && a <= 218,
                    )
                };
                if is_glass {
                    app.repaint_single_widget(widget_idx);
                }
                if let Some(ref mut ov) = app.grid_overlay {
                    ov.render(
                        app.grid_snap_px,
                        drag_rect,
                        &snap,
                        alt_bypass,
                        &mut app.render_cache,
                    );
                }
            } else {
                let need_repaint = {
                    let w = &mut app.widgets[widget_idx];
                    if !w.tracking_leave {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as DWORD,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        unsafe { TrackMouseEvent(&mut tme) };
                        w.tracking_leave = true;
                    }
                    let cx = (lparam & 0xFFFF) as i16 as i32;
                    let cy = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                    let hit = hit_test_button(w, cx, cy).map(|(idx, _)| idx);
                    if hit != w.hovered_meter {
                        w.hovered_meter = hit;
                        true
                    } else {
                        false
                    }
                };
                if need_repaint {
                    app.repaint_single_widget(widget_idx);
                }
            }
            0
        }
        WM_MOUSELEAVE => {
            let need_repaint = {
                let w = &mut app.widgets[widget_idx];
                w.tracking_leave = false;
                if w.hovered_meter.is_some() {
                    w.hovered_meter = None;
                    true
                } else {
                    false
                }
            };
            if need_repaint {
                app.repaint_single_widget(widget_idx);
            }
            0
        }
        WM_LBUTTONUP => {
            app.finish_widget_drag(widget_idx, true);
            0
        }
        WM_CAPTURECHANGED => {
            app.finish_widget_drag(widget_idx, false);
            0
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam & 0xFFFF) as u32;
            let dpi_scale = if new_dpi > 0 { (new_dpi as f32) / 96.0 } else { 1.0 };
            let suggested = lparam as *const RECT;
            let resized = {
                let w = &mut app.widgets[widget_idx];
                w.dpi_scale = dpi_scale;
                w.render_scale = dpi_scale * w.skin.scale;
                let phys_w = ((w.skin.width as f32) * w.render_scale).round().max(1.0) as i32;
                let phys_h = ((w.skin.height as f32) * w.render_scale).round().max(1.0) as i32;
                if let Some(surface) = LayeredSurface::new(phys_w, phys_h) {
                    w.surface = surface;
                    if !suggested.is_null() {
                        w.screen_x = unsafe { (*suggested).left };
                        w.screen_y = unsafe { (*suggested).top };
                    }
                    unsafe {
                        SetWindowPos(
                            hwnd,
                            0,
                            w.screen_x,
                            w.screen_y,
                            phys_w,
                            phys_h,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                    true
                } else {
                    false
                }
            };
            if resized {
                app.repaint_single_widget(widget_idx);
            }
            0
        }
        WM_RBUTTONUP => {
            app.show_widget_menu(widget_idx);
            0
        }
        WM_ERASEBKGND => 1,
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe extern "system" fn cc_wnd_proc(
    hwnd: HWND,
    msg: UINT,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let app_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut AppState;
    if app_ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }

    match msg {
        WM_SETCURSOR => {
            let app = unsafe { &*app_ptr };
            let cur_id = if app.eyedropper_active {
                IDC_CROSS
            } else if app
                .control_center
                .as_ref()
                .and_then(|cc| cc.hovered_idx)
                .is_some()
            {
                IDC_HAND
            } else {
                IDC_ARROW
            };
            unsafe {
                SetCursor(LoadCursorW(0, cur_id as *const u16));
            }
            1
        }
        WM_MOUSEWHEEL => {
            let app = unsafe { &mut *app_ptr };
            if let Some(ref mut cc) = app.control_center {
                let delta = ((wparam >> 16) & 0xFFFF) as i16 as f32;
                cc.scroll_y = (cc.scroll_y - (delta / 120.0) * 42.0).clamp(0.0, cc.max_scroll);
            }
            app.repaint_control_center();
            if let Some(ref mut cc) = app.control_center {
                let mut pt = POINT::default();
                unsafe { GetCursorPos(&mut pt) };
                let hit = cc.hit_test(pt.x - cc.screen_x, pt.y - cc.screen_y).map(|(i, _)| i);
                if hit != cc.hovered_idx {
                    cc.hovered_idx = hit;
                    app.repaint_control_center();
                }
            }
            0
        }
        WM_DPICHANGED => {
            let app = unsafe { &mut *app_ptr };
            let new_dpi = (wparam & 0xFFFF) as u32;
            let dpi_scale = if new_dpi > 0 { (new_dpi as f32) / 96.0 } else { 1.0 };
            let phys_w = ((CC_WIDTH as f32) * dpi_scale).round().max(1.0) as i32;
            let phys_h = ((CC_HEIGHT as f32) * dpi_scale).round().max(1.0) as i32;
            let suggested = lparam as *const RECT;
            let mut changed = false;
            if let Some(ref mut cc) = app.control_center {
                if let Some(surface) = LayeredSurface::new(phys_w, phys_h) {
                    cc.surface = surface;
                    cc.dpi_scale = dpi_scale;
                    if !suggested.is_null() {
                        cc.screen_x = unsafe { (*suggested).left };
                        cc.screen_y = unsafe { (*suggested).top };
                    }
                    unsafe {
                        SetWindowPos(
                            hwnd,
                            0,
                            cc.screen_x,
                            cc.screen_y,
                            phys_w,
                            phys_h,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                    changed = true;
                }
            }
            if changed {
                app.repaint_control_center();
            }
            0
        }
        WM_KEYDOWN => {
            if wparam == VK_ESCAPE {
                unsafe { (*app_ptr).close_control_center() };
                return 0;
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_LBUTTONDOWN => {
            let app = unsafe { &mut *app_ptr };
            // Eyedropper mode: sample the exact screen pixel under the cursor anywhere on desktop
            if app.eyedropper_active {
                app.eyedropper_active = false;
                let mut pt = POINT::default();
                unsafe {
                    GetCursorPos(&mut pt);
                    ReleaseCapture();
                    let hdc = GetDC(0);
                    if hdc != 0 {
                        let px = GetPixel(hdc, pt.x, pt.y);
                        ReleaseDC(0, hdc);
                        if px != 0xFFFF_FFFF {
                            let r = (px & 0xFF) as u8;
                            let g = ((px >> 8) & 0xFF) as u8;
                            let b = ((px >> 16) & 0xFF) as u8;
                            app.handle_cc_action(CcAction::PickWidgetColorWheel(r, g, b));
                            return 0;
                        }
                    }
                }
                app.repaint_control_center();
                return 0;
            }
            let cx = (lparam & 0xFFFF) as i16 as i32;
            let cy = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            // Check HSV Color Wheel hit first
            let wheel_color = app.control_center.as_ref().and_then(|cc| {
                let (wx, wy, ww, wh) = cc.color_wheel_rect?;
                let lx = (cx as f32) / cc.dpi_scale.max(0.5);
                let ly = (cy as f32) / cc.dpi_scale.max(0.5);
                if lx >= wx && lx <= wx + ww && ly >= wy && ly <= wy + wh {
                    let nx = ((lx - wx) / (ww * 0.5)) - 1.0;
                    let ny = ((ly - wy) / (wh * 0.5)) - 1.0;
                    sample_color_wheel(nx, ny)
                } else {
                    None
                }
            });
            if let Some((r, g, b)) = wheel_color {
                app.handle_cc_action(CcAction::PickWidgetColorWheel(r, g, b));
                return 0;
            }
            let hit = app
                .control_center
                .as_ref()
                .and_then(|cc| cc.hit_test(cx, cy));
            if let Some((_, action)) = hit {
                app.handle_cc_action(action);
                return 0;
            }
            if let Some(ref mut cc) = app.control_center {
                let logical_y = (cy as f32) / cc.dpi_scale.max(0.5);
                if logical_y < 54.0 {
                    let mut pt = POINT::default();
                    unsafe {
                        GetCursorPos(&mut pt);
                        SetCapture(hwnd);
                    }
                    cc.dragging = true;
                    cc.drag_offset = POINT {
                        x: pt.x - cc.screen_x,
                        y: pt.y - cc.screen_y,
                    };
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            let app = unsafe { &mut *app_ptr };
            let mut need_repaint = false;
            if let Some(ref mut cc) = app.control_center {
                if cc.dragging {
                    let mut pt = POINT::default();
                    unsafe { GetCursorPos(&mut pt) };
                    cc.screen_x = pt.x - cc.drag_offset.x;
                    cc.screen_y = pt.y - cc.drag_offset.y;
                    unsafe {
                        SetWindowPos(
                            hwnd,
                            0,
                            cc.screen_x,
                            cc.screen_y,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                    return 0;
                }
                if !cc.tracking_leave {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as DWORD,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    unsafe { TrackMouseEvent(&mut tme) };
                    cc.tracking_leave = true;
                }
                let cx = (lparam & 0xFFFF) as i16 as i32;
                let cy = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                let hit = cc.hit_test(cx, cy).map(|(idx, _)| idx);
                if hit != cc.hovered_idx {
                    cc.hovered_idx = hit;
                    need_repaint = true;
                }
            }
            if need_repaint {
                app.repaint_control_center();
            }
            0
        }
        WM_MOUSELEAVE => {
            let app = unsafe { &mut *app_ptr };
            let mut need_repaint = false;
            if let Some(ref mut cc) = app.control_center {
                cc.tracking_leave = false;
                if cc.hovered_idx.is_some() {
                    cc.hovered_idx = None;
                    need_repaint = true;
                }
            }
            if need_repaint {
                app.repaint_control_center();
            }
            0
        }
        WM_LBUTTONUP | 0x0215 /* WM_CAPTURECHANGED */ => {
            let app = unsafe { &mut *app_ptr };
            if let Some(ref mut cc) = app.control_center {
                if cc.dragging {
                    cc.dragging = false;
                    unsafe { ReleaseCapture() };
                }
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_THUMB_READY => {
            unsafe { (*app_ptr).repaint_control_center() };
            0
        }
        WM_CLOSE => {
            unsafe { (*app_ptr).close_control_center() };
            0
        }
        WM_DESTROY => {
            unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
