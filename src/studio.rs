//! On-demand FastMeter Studio bridge: loopback-only HTTP+JSON API (`127.0.0.1:0` + per-session
//! token) driving a chromeless Windows Edge App Mode (`--app=`) UI. Zero external crates,
//! zero DLLs, and 0 MB browser RAM when the Studio window is closed.

use crate::renderer::RenderCache;
use crate::styles::{
    encode_thumb_as_bmp, render_widget_variant_preview_scaled, ThumbImage, WidgetColorSlot,
    WidgetSize, BUNDLED_FONT_BYTES, WIDGET_VARIANTS,
};
use crate::win32::*;
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const STUDIO_HTML: &str = include_str!("../assets/studio.html");

#[derive(Debug)]
pub enum StudioCommand {
    SelectWidget(String),
    ApplyVariant {
        variant_id: String,
        size: WidgetSize,
    },
    SetWidgetSize {
        name: String,
        size: WidgetSize,
    },
    SetWidgetEnabled {
        name: String,
        enabled: bool,
    },
    SetWidgetClickThrough {
        name: String,
        click_through: bool,
    },
    SetWidgetScale {
        name: String,
        scale: f32,
    },
    SetGlobalScale(f32),
    SetWidgetFont {
        name: String,
        font: String,
    },
    SetWidgetCornerRadius {
        name: String,
        radius: f32,
    },
    SetWidgetColor {
        name: String,
        slot: WidgetColorSlot,
        rgba: [u8; 4],
    },
    MatchWallpaperForWidget {
        name: String,
    },
    MatchWallpaperAll,
    ApplyLook {
        look_id: String,
    },
    SaveUserPreset {
        name: String,
        wallpaper: String,
        wallpaper_enabled: bool,
        match_wallpaper: bool,
        overwrite_id: Option<String>,
    },
    ApplyUserPreset {
        id: String,
    },
    DeleteUserPreset {
        id: String,
    },
    CycleUserPreset,
    ApplyGlobalFont {
        font: String,
    },
    SelectWallpaper {
        name: String,
    },
    AddWallpaper,
    DeleteWallpaper {
        name: String,
    },
    ToggleWpEnabled,
    ToggleWpPause,
    ToggleWpFullscreen,
    ToggleWpBatteryThrottle,
    ToggleWpBatteryPause,
    OpenWallpapersDir,
    OpenSkinsDir,
    AutoAlignWidgets,
    ToggleGridSnap,
    SetArrangeMode(bool),
    ToggleLockAll,
    ToggleLogonTask,
    ToggleRegistryStartup,
    CheckUpdates,
    InstallUpdate,
    StudioClosed,
}

pub struct StudioServer {
    pub port: u16,
    pub token: String,
    state_json: Arc<Mutex<String>>,
    wp_bmps: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    widget_bmps: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    widget_bmp_order: Arc<Mutex<VecDeque<String>>>,
    cmd_rx: Receiver<StudioCommand>,
    studio_open: Arc<AtomicBool>,
    last_activity_ms: Arc<AtomicU64>,
    drop_d2d_req: Arc<AtomicBool>,
    has_thread_d2d: Arc<AtomicBool>,
}

impl StudioServer {
    pub fn start(tray_hwnd: HWND) -> Option<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").ok()?;
        let port = listener.local_addr().ok()?.port();

        // Generate a per-session random hex token from QPC + PID + timestamp
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seed = (nanos as u64)
            ^ ((std::process::id() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
            ^ ((port as u64).wrapping_shl(16));
        let token = format!("{:016x}", seed.wrapping_mul(0xBF58_476D_1CE4_E5B9));

        let state_json = Arc::new(Mutex::new("{}".to_string()));
        let wp_bmps: Arc<Mutex<HashMap<String, Vec<u8>>>> = Arc::new(Mutex::new(HashMap::new()));
        let widget_bmps: Arc<Mutex<HashMap<String, Vec<u8>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let widget_bmp_order: Arc<Mutex<VecDeque<String>>> =
            Arc::new(Mutex::new(VecDeque::new()));
        let studio_open = Arc::new(AtomicBool::new(false));
        let last_activity_ms = Arc::new(AtomicU64::new(unsafe { GetTickCount64() }));
        let drop_d2d_req = Arc::new(AtomicBool::new(false));
        let has_thread_d2d = Arc::new(AtomicBool::new(false));
        let (cmd_tx, cmd_rx) = mpsc::channel::<StudioCommand>();

        let t_token = token.clone();
        let t_state = Arc::clone(&state_json);
        let t_wp = Arc::clone(&wp_bmps);
        let t_wd = Arc::clone(&widget_bmps);
        let t_wdo = Arc::clone(&widget_bmp_order);
        let t_open = Arc::clone(&studio_open);
        let t_act = Arc::clone(&last_activity_ms);
        let t_drop = Arc::clone(&drop_d2d_req);
        let t_has = Arc::clone(&has_thread_d2d);

        let _ = std::thread::Builder::new()
            .name("FastMeterStudio".to_string())
            .spawn(move || {
                let mut local_render: Option<RenderCache> = None;
                for stream in listener.incoming().flatten() {
                    if t_drop.swap(false, Ordering::AcqRel) {
                        local_render = None;
                        t_has.store(false, Ordering::Relaxed);
                    }
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
                    handle_connection(
                        stream,
                        &t_token,
                        &t_state,
                        &t_wp,
                        &t_wd,
                        &t_wdo,
                        &t_open,
                        &t_act,
                        &mut local_render,
                        &t_has,
                        &cmd_tx,
                        tray_hwnd,
                    );
                }
            });

        Some(Self {
            port,
            token,
            state_json,
            wp_bmps,
            widget_bmps,
            widget_bmp_order,
            cmd_rx,
            studio_open,
            last_activity_ms,
            drop_d2d_req,
            has_thread_d2d,
        })
    }

    pub fn is_open(&self) -> bool {
        self.studio_open.load(Ordering::Relaxed)
    }

    pub fn set_open(&self, open: bool) {
        self.studio_open.store(open, Ordering::Relaxed);
        if open {
            self.last_activity_ms
                .store(unsafe { GetTickCount64() }, Ordering::Relaxed);
        }
    }

    /// Returns true if Studio was marked open but has stopped polling for more than `threshold_ms`.
    pub fn is_idle_past(&self, threshold_ms: u64) -> bool {
        if !self.studio_open.load(Ordering::Relaxed) {
            return false;
        }
        let now = unsafe { GetTickCount64() };
        let last = self.last_activity_ms.load(Ordering::Relaxed);
        now.saturating_sub(last) >= threshold_ms
    }

    pub fn update_state_json(&self, json: String) {
        if let Ok(mut g) = self.state_json.lock() {
            *g = json;
        }
    }

    pub fn sync_wp_thumbs(&self, thumbs: &HashMap<String, Arc<ThumbImage>>) {
        let Ok(mut cache) = self.wp_bmps.lock() else {
            return;
        };
        for (name, img) in thumbs {
            if !cache.contains_key(name) {
                cache.insert(name.clone(), encode_thumb_as_bmp(img));
            }
        }
    }

    /// Release all Studio BMP preview caches and ask the worker thread to drop its temporary D2D engine.
    pub fn clear_preview_caches(&self) {
        if let Ok(mut cache) = self.widget_bmps.lock() {
            cache.clear();
            cache.shrink_to_fit();
        }
        if let Ok(mut order) = self.widget_bmp_order.lock() {
            order.clear();
            order.shrink_to_fit();
        }
        if let Ok(mut wp) = self.wp_bmps.lock() {
            wp.clear();
            wp.shrink_to_fit();
        }
        if self.has_thread_d2d.load(Ordering::Relaxed) {
            self.drop_d2d_req.store(true, Ordering::Release);
            // Send a single zero-byte loopback nudge so the Studio thread wakes once and drops its D2D engine.
            let _ = TcpStream::connect(("127.0.0.1", self.port));
        }
    }

    pub fn drain_commands(&self) -> Vec<StudioCommand> {
        let mut out = Vec::new();
        while let Ok(cmd) = self.cmd_rx.try_recv() {
            out.push(cmd);
        }
        out
    }

    /// Launch FastMeter Studio in a clean chromeless Edge App Mode window.
    /// Returns `true` if `msedge.exe` was found and launched.
    pub fn launch_edge_app(&self) -> bool {
        let Some(edge) = find_edge_exe() else {
            return false;
        };
        let url = format!("http://127.0.0.1:{}/?token={}", self.port, self.token);
        let profile_dir = std::env::var_os("LOCALAPPDATA")
            .map(|p| PathBuf::from(p).join("FastMeter").join("studio-profile"))
            .unwrap_or_else(|| PathBuf::from("studio-profile"));
        let _ = std::fs::create_dir_all(&profile_dir);

        let ok = Command::new(edge)
            .arg(format!("--app={url}"))
            .arg("--window-size=1140,700")
            .arg(format!("--user-data-dir={}", profile_dir.display()))
            .arg("--disable-extensions")
            .arg("--no-first-run")
            .spawn()
            .is_ok();
        if ok {
            self.set_open(true);
        }
        ok
    }
}

fn find_edge_exe() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(pf86) = std::env::var_os("ProgramFiles(x86)") {
        candidates.push(
            PathBuf::from(pf86)
                .join("Microsoft")
                .join("Edge")
                .join("Application")
                .join("msedge.exe"),
        );
    }
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        candidates.push(
            PathBuf::from(pf)
                .join("Microsoft")
                .join("Edge")
                .join("Application")
                .join("msedge.exe"),
        );
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(local)
                .join("Microsoft")
                .join("Edge")
                .join("Application")
                .join("msedge.exe"),
        );
    }
    candidates.into_iter().find(|p| p.exists())
}

#[allow(clippy::too_many_arguments)]
fn handle_connection(
    mut stream: TcpStream,
    expected_token: &str,
    state_json: &Arc<Mutex<String>>,
    wp_bmps: &Arc<Mutex<HashMap<String, Vec<u8>>>>,
    widget_bmps: &Arc<Mutex<HashMap<String, Vec<u8>>>>,
    widget_bmp_order: &Arc<Mutex<VecDeque<String>>>,
    studio_open: &Arc<AtomicBool>,
    last_activity_ms: &Arc<AtomicU64>,
    local_render: &mut Option<RenderCache>,
    has_thread_d2d: &Arc<AtomicBool>,
    cmd_tx: &Sender<StudioCommand>,
    tray_hwnd: HWND,
) {
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0];
    let target = parts[1];

    let mut content_len: usize = 0;
    let mut header_token = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.eq_ignore_ascii_case("Content-Length") {
                content_len = v.trim().parse().unwrap_or(0).min(65536);
            } else if k.eq_ignore_ascii_case("X-Studio-Token") {
                header_token = v.trim().to_string();
            }
        }
    }

    let mut body = vec![0u8; content_len];
    if content_len > 0 && reader.read_exact(&mut body).is_err() {
        return;
    }

    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let query_params = parse_query(query);
    let tok = if !header_token.is_empty() {
        header_token.as_str()
    } else {
        query_params.get("token").map(|s| s.as_str()).unwrap_or("")
    };

    if tok != expected_token {
        write_response(&mut stream, "403 Forbidden", "text/plain", b"forbidden");
        return;
    }

    if path != "/api/close" {
        last_activity_ms.store(unsafe { GetTickCount64() }, Ordering::Relaxed);
    }

    match (method, path) {
        ("GET", "/") => {
            studio_open.store(true, Ordering::Relaxed);
            write_response(
                &mut stream,
                "200 OK",
                "text/html; charset=utf-8",
                STUDIO_HTML.as_bytes(),
            );
        }
        ("GET", "/api/state") => {
            studio_open.store(true, Ordering::Relaxed);
            let json = state_json
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| "{}".to_string());
            write_response(&mut stream, "200 OK", "application/json", json.as_bytes());
        }
        ("GET", "/api/font") => {
            let name = query_params.get("file").map(|s| s.as_str()).unwrap_or("");
            let idx = match name {
                "PlusJakartaSans-Regular.ttf" => Some(0),
                "PlusJakartaSans-Bold.ttf" => Some(1),
                "Outfit-Regular.ttf" => Some(2),
                "Outfit-Bold.ttf" => Some(3),
                "Figtree-Regular.ttf" => Some(4),
                "Figtree-Bold.ttf" => Some(5),
                "JetBrainsMono-Regular.ttf" => Some(6),
                "JetBrainsMono-Bold.ttf" => Some(7),
                _ => None,
            };
            if let Some(bytes) = idx.and_then(|i| BUNDLED_FONT_BYTES.get(i)) {
                write_response(&mut stream, "200 OK", "font/ttf", bytes);
            } else {
                write_response(&mut stream, "404 Not Found", "text/plain", b"missing");
            }
        }
        ("GET", "/api/thumb/wp") => {
            let name = query_params.get("name").cloned().unwrap_or_default();
            let bytes = wp_bmps.lock().ok().and_then(|g| g.get(&name).cloned());
            if let Some(b) = bytes {
                write_response(&mut stream, "200 OK", "image/bmp", &b);
            } else {
                write_response(&mut stream, "404 Not Found", "text/plain", b"missing");
            }
        }
        ("GET", "/api/thumb/widget") => {
            let id = query_params.get("id").cloned().unwrap_or_default();
            let sz = query_params
                .get("size")
                .and_then(|s| WidgetSize::from_code(s))
                .unwrap_or(WidgetSize::Medium);
            let key = format!("{id}:{}", sz.label());
            let cached = widget_bmps.lock().ok().and_then(|g| g.get(&key).cloned());
            let bytes = if let Some(b) = cached {
                Some(b)
            } else if let Some(v) = WIDGET_VARIANTS.iter().find(|v| v.id == id) {
                let rc = local_render.get_or_insert_with(RenderCache::default);
                has_thread_d2d.store(true, Ordering::Relaxed);
                let img = render_widget_variant_preview_scaled(v, sz, 0.72, None, rc);
                img.map(|im| {
                    let bmp = encode_thumb_as_bmp(&im);
                    if let (Ok(mut map), Ok(mut order)) =
                        (widget_bmps.lock(), widget_bmp_order.lock())
                    {
                        while map.len() >= 32 {
                            if let Some(old) = order.pop_front() {
                                map.remove(&old);
                            } else {
                                break;
                            }
                        }
                        map.insert(key.clone(), bmp.clone());
                        order.push_back(key);
                    }
                    bmp
                })
            } else {
                None
            };
            if let Some(b) = bytes {
                write_response(&mut stream, "200 OK", "image/bmp", &b);
            } else {
                write_response(&mut stream, "404 Not Found", "text/plain", b"missing");
            }
        }
        ("POST", "/api/close") => {
            studio_open.store(false, Ordering::Relaxed);
            *local_render = None;
            has_thread_d2d.store(false, Ordering::Relaxed);
            let _ = cmd_tx.send(StudioCommand::StudioClosed);
            if tray_hwnd != 0 {
                unsafe { PostMessageW(tray_hwnd, WM_STUDIO_CMD, 0, 0) };
            }
            write_response(&mut stream, "200 OK", "application/json", b"{\"ok\":true}");
        }
        ("POST", "/api/action") => {
            let text = String::from_utf8_lossy(&body);
            let fields = parse_flat_json_strings(&text);
            if let Some(cmd) = parse_studio_command(&fields) {
                let _ = cmd_tx.send(cmd);
                if tray_hwnd != 0 {
                    unsafe { PostMessageW(tray_hwnd, WM_STUDIO_CMD, 0, 0) };
                }
                write_response(&mut stream, "200 OK", "application/json", b"{\"ok\":true}");
            } else {
                write_response(
                    &mut stream,
                    "400 Bad Request",
                    "application/json",
                    b"{\"ok\":false}",
                );
            }
        }
        _ => {
            write_response(&mut stream, "404 Not Found", "text/plain", b"not found");
        }
    }
}

fn write_response(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
}

fn parse_query(q: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(percent_decode(k), percent_decode(v));
        }
    }
    map
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Minimal flat JSON object parser supporting string, number, and boolean values (no external crate).
fn parse_flat_json_strings(input: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let bytes = input.as_bytes();
    let mut i = 0;
    let len = bytes.len();

    let skip_ws = |idx: &mut usize| {
        while *idx < len && bytes[*idx].is_ascii_whitespace() {
            *idx += 1;
        }
    };
    let read_str = |idx: &mut usize| -> Option<String> {
        if *idx >= len || bytes[*idx] != b'"' {
            return None;
        }
        *idx += 1;
        let mut s = String::new();
        while *idx < len {
            let c = bytes[*idx];
            *idx += 1;
            if c == b'"' {
                return Some(s);
            }
            if c == b'\\' && *idx < len {
                let esc = bytes[*idx];
                *idx += 1;
                match esc {
                    b'"' => s.push('"'),
                    b'\\' => s.push('\\'),
                    b'/' => s.push('/'),
                    b'n' => s.push('\n'),
                    b'r' => s.push('\r'),
                    b't' => s.push('\t'),
                    _ => s.push(esc as char),
                }
            } else {
                s.push(c as char);
            }
        }
        None
    };

    skip_ws(&mut i);
    if i >= len || bytes[i] != b'{' {
        return map;
    }
    i += 1;

    while i < len {
        skip_ws(&mut i);
        if i >= len || bytes[i] == b'}' {
            break;
        }
        let Some(key) = read_str(&mut i) else {
            break;
        };
        skip_ws(&mut i);
        if i >= len || bytes[i] != b':' {
            break;
        }
        i += 1;
        skip_ws(&mut i);
        let val = if i < len && bytes[i] == b'"' {
            read_str(&mut i).unwrap_or_default()
        } else {
            let start = i;
            while i < len && bytes[i] != b',' && bytes[i] != b'}' {
                i += 1;
            }
            input[start..i].trim().to_string()
        };
        map.insert(key, val);
        skip_ws(&mut i);
        if i < len && bytes[i] == b',' {
            i += 1;
        }
    }
    map
}

fn parse_studio_command(m: &HashMap<String, String>) -> Option<StudioCommand> {
    let op = m.get("op")?.as_str();
    match op {
        "select_widget" => Some(StudioCommand::SelectWidget(m.get("name")?.clone())),
        "apply_variant" => Some(StudioCommand::ApplyVariant {
            variant_id: m.get("variant_id")?.clone(),
            size: m
                .get("size")
                .and_then(|s| WidgetSize::from_code(s))
                .unwrap_or(WidgetSize::Medium),
        }),
        "set_widget_size" => Some(StudioCommand::SetWidgetSize {
            name: m.get("name")?.clone(),
            size: WidgetSize::from_code(m.get("size")?)?,
        }),
        "set_widget_enabled" => Some(StudioCommand::SetWidgetEnabled {
            name: m.get("name")?.clone(),
            enabled: m.get("enabled").is_some_and(|v| v == "true" || v == "1"),
        }),
        "set_widget_click_through" => Some(StudioCommand::SetWidgetClickThrough {
            name: m.get("name")?.clone(),
            click_through: m
                .get("click_through")
                .is_some_and(|v| v == "true" || v == "1"),
        }),
        "set_widget_scale" => Some(StudioCommand::SetWidgetScale {
            name: m.get("name")?.clone(),
            scale: m.get("scale")?.parse().ok()?,
        }),
        "set_global_scale" => Some(StudioCommand::SetGlobalScale(m.get("scale")?.parse().ok()?)),
        "set_widget_font" => Some(StudioCommand::SetWidgetFont {
            name: m.get("name")?.clone(),
            font: m.get("font")?.clone(),
        }),
        "set_widget_radius" => Some(StudioCommand::SetWidgetCornerRadius {
            name: m.get("name")?.clone(),
            radius: m.get("radius")?.parse().ok()?,
        }),
        "set_widget_color" => {
            let slot = match m.get("slot")?.as_str() {
                "primary" => WidgetColorSlot::Primary,
                "secondary" => WidgetColorSlot::Secondary,
                "accent" => WidgetColorSlot::Accent,
                "background" => WidgetColorSlot::Background,
                "border" => WidgetColorSlot::Border,
                _ => return None,
            };
            let r: u8 = m.get("r")?.parse().ok()?;
            let g: u8 = m.get("g")?.parse().ok()?;
            let b: u8 = m.get("b")?.parse().ok()?;
            let a: u8 = m.get("a").and_then(|v| v.parse().ok()).unwrap_or(255);
            Some(StudioCommand::SetWidgetColor {
                name: m.get("name")?.clone(),
                slot,
                rgba: [r, g, b, a],
            })
        }
        "match_wallpaper_widget" => Some(StudioCommand::MatchWallpaperForWidget {
            name: m.get("name")?.clone(),
        }),
        "match_wallpaper_all" => Some(StudioCommand::MatchWallpaperAll),
        "apply_look" => Some(StudioCommand::ApplyLook {
            look_id: m.get("look_id")?.clone(),
        }),
        "save_user_preset" => Some(StudioCommand::SaveUserPreset {
            name: m.get("name").cloned().unwrap_or_default(),
            wallpaper: m.get("wallpaper").cloned().unwrap_or_default(),
            wallpaper_enabled: m
                .get("wallpaper_enabled")
                .map(|v| v == "true" || v == "1")
                .unwrap_or(true),
            match_wallpaper: m
                .get("match_wallpaper")
                .is_some_and(|v| v == "true" || v == "1"),
            overwrite_id: m
                .get("overwrite_id")
                .filter(|s| !s.is_empty())
                .cloned(),
        }),
        "apply_user_preset" => Some(StudioCommand::ApplyUserPreset {
            id: m.get("id")?.clone(),
        }),
        "delete_user_preset" => Some(StudioCommand::DeleteUserPreset {
            id: m.get("id")?.clone(),
        }),
        "cycle_user_preset" => Some(StudioCommand::CycleUserPreset),
        "apply_global_font" => Some(StudioCommand::ApplyGlobalFont {
            font: m.get("font")?.clone(),
        }),
        "select_wallpaper" => Some(StudioCommand::SelectWallpaper {
            name: m.get("name")?.clone(),
        }),
        "add_wallpaper" => Some(StudioCommand::AddWallpaper),
        "delete_wallpaper" => Some(StudioCommand::DeleteWallpaper {
            name: m.get("name")?.clone(),
        }),
        "toggle_wp_enabled" => Some(StudioCommand::ToggleWpEnabled),
        "toggle_wp_pause" => Some(StudioCommand::ToggleWpPause),
        "toggle_wp_fullscreen" => Some(StudioCommand::ToggleWpFullscreen),
        "toggle_wp_battery_throttle" => Some(StudioCommand::ToggleWpBatteryThrottle),
        "toggle_wp_battery_pause" => Some(StudioCommand::ToggleWpBatteryPause),
        "open_wallpapers_dir" => Some(StudioCommand::OpenWallpapersDir),
        "open_skins_dir" => Some(StudioCommand::OpenSkinsDir),
        "auto_align" => Some(StudioCommand::AutoAlignWidgets),
        "toggle_grid_snap" => Some(StudioCommand::ToggleGridSnap),
        "set_arrange_mode" => Some(StudioCommand::SetArrangeMode(
            m.get("enabled").is_some_and(|v| v == "true" || v == "1"),
        )),
        "toggle_lock_all" => Some(StudioCommand::ToggleLockAll),
        "toggle_logon_task" => Some(StudioCommand::ToggleLogonTask),
        "toggle_reg_startup" => Some(StudioCommand::ToggleRegistryStartup),
        "check_updates" => Some(StudioCommand::CheckUpdates),
        "install_update" => Some(StudioCommand::InstallUpdate),
        _ => None,
    }
}

/// Escape a string for safe JSON emission.
pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_color_slot_studio_command() {
        let m = parse_flat_json_strings(
            r#"{"op":"set_widget_color","name":"Clock","slot":"secondary","r":120,"g":210,"b":255,"a":220}"#,
        );
        let cmd = parse_studio_command(&m).expect("parsed");
        match cmd {
            StudioCommand::SetWidgetColor { name, slot, rgba } => {
                assert_eq!(name, "Clock");
                assert_eq!(slot, WidgetColorSlot::Secondary);
                assert_eq!(rgba, [120, 210, 255, 220]);
            }
            _ => panic!("unexpected command"),
        }
    }

    #[test]
    fn parse_save_and_apply_user_preset_commands() {
        let m = parse_flat_json_strings(
            r#"{"op":"save_user_preset","name":"Dark Blade","wallpaper":"NoirGeo.hlsl","wallpaper_enabled":true,"match_wallpaper":false}"#,
        );
        match parse_studio_command(&m).expect("save cmd") {
            StudioCommand::SaveUserPreset {
                name,
                wallpaper,
                wallpaper_enabled,
                match_wallpaper,
                overwrite_id,
            } => {
                assert_eq!(name, "Dark Blade");
                assert_eq!(wallpaper, "NoirGeo.hlsl");
                assert!(wallpaper_enabled);
                assert!(!match_wallpaper);
                assert!(overwrite_id.is_none());
            }
            _ => panic!("unexpected command"),
        }
        let m2 = parse_flat_json_strings(r#"{"op":"apply_user_preset","id":"dark-blade"}"#);
        match parse_studio_command(&m2).expect("apply cmd") {
            StudioCommand::ApplyUserPreset { id } => assert_eq!(id, "dark-blade"),
            _ => panic!("unexpected command"),
        }
    }
}
