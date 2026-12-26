//! Built-in 1-click Desktop Looks (styles), bundled SIL OFL fonts, background wallpaper
//! thumbnail generation (via Windows Shell `IShellItemImageFactory` + procedural shader
//! previews), and native file picker for adding wallpapers without touching folders.

use crate::skin::Color;
use crate::win32::*;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Arc, Mutex};

/// Embedded SIL OFL 1.1 UI fonts (Regular + Bold static `.ttf` files).
pub const BUNDLED_FONT_BYTES: &[&[u8]] = &[
    include_bytes!("../assets/fonts/PlusJakartaSans-Regular.ttf"),
    include_bytes!("../assets/fonts/PlusJakartaSans-Bold.ttf"),
    include_bytes!("../assets/fonts/Outfit-Regular.ttf"),
    include_bytes!("../assets/fonts/Outfit-Bold.ttf"),
    include_bytes!("../assets/fonts/Figtree-Regular.ttf"),
    include_bytes!("../assets/fonts/Figtree-Bold.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"),
];

/// User-facing font choices in the Control Center.
pub const FONT_CHOICES: &[(&str, &str)] = &[
    ("Plus Jakarta Sans", "Jakarta"),
    ("Outfit", "Outfit"),
    ("Figtree", "Figtree"),
    ("JetBrains Mono", "JetBrains"),
    ("Segoe UI", "Segoe UI"),
];

#[derive(Clone, Copy, Debug)]
pub struct DesktopLook {
    pub id: &'static str,
    pub name: &'static str,
    pub tagline: &'static str,
    pub font_face: &'static str,
    pub bg_color: &'static str,
    pub border_color: &'static str,
    pub corner_radius: &'static str,
    pub wallpaper: &'static str,
    pub preview_a: Color,
    pub preview_b: Color,
    pub accent: Color,
}

/// Curated 1-click desktop styles covering the most popular modern desktop aesthetics.
pub const DESKTOP_LOOKS: &[DesktopLook] = &[
    DesktopLook {
        id: "frosted-glass",
        name: "Frosted Glass",
        tagline: "Translucent glass cards + soft aurora",
        font_face: "Plus Jakarta Sans",
        bg_color: "24,30,48,148",
        border_color: "255,255,255,82",
        corner_radius: "20",
        wallpaper: "Aurora.hlsl",
        preview_a: Color::from_rgba(56, 189, 248, 255),
        preview_b: Color::from_rgba(167, 139, 250, 255),
        accent: Color::from_rgba(125, 211, 252, 255),
    },
    DesktopLook {
        id: "zen-minimal",
        name: "Zen Minimal",
        tagline: "Airy dark veil + calm typography",
        font_face: "Outfit",
        bg_color: "14,16,22,126",
        border_color: "255,255,255,38",
        corner_radius: "18",
        wallpaper: "Starfield.hlsl",
        preview_a: Color::from_rgba(30, 41, 59, 255),
        preview_b: Color::from_rgba(15, 23, 42, 255),
        accent: Color::from_rgba(226, 232, 240, 255),
    },
    DesktopLook {
        id: "stealth-noir",
        name: "Stealth Noir",
        tagline: "OLED matte black + monochrome focus",
        font_face: "Segoe UI",
        bg_color: "8,9,13,230",
        border_color: "255,255,255,32",
        corner_radius: "16",
        wallpaper: "Nebula.hlsl",
        preview_a: Color::from_rgba(15, 17, 23, 255),
        preview_b: Color::from_rgba(51, 65, 85, 255),
        accent: Color::from_rgba(248, 250, 252, 255),
    },
    DesktopLook {
        id: "cozy-lofi",
        name: "Cozy Lo-Fi",
        tagline: "Warm espresso glass + soft amber glow",
        font_face: "Figtree",
        bg_color: "32,23,28,188",
        border_color: "251,191,36,72",
        corner_radius: "20",
        wallpaper: "Aurora.hlsl",
        preview_a: Color::from_rgba(180, 83, 9, 255),
        preview_b: Color::from_rgba(109, 40, 217, 255),
        accent: Color::from_rgba(251, 191, 36, 255),
    },
    DesktopLook {
        id: "cyberpunk-hud",
        name: "Cyberpunk HUD",
        tagline: "Sharp monospace cockpit + neon grid",
        font_face: "JetBrains Mono",
        bg_color: "7,11,22,216",
        border_color: "34,211,238,118",
        corner_radius: "10",
        wallpaper: "CyberGrid.hlsl",
        preview_a: Color::from_rgba(6, 182, 212, 255),
        preview_b: Color::from_rgba(217, 70, 239, 255),
        accent: Color::from_rgba(34, 211, 238, 255),
    },
];

/// Decoded premultiplied BGRA thumbnail image safe to send across threads.
#[derive(Clone)]
pub struct ThumbImage {
    pub width: u32,
    pub height: u32,
    pub pbgra: Vec<u8>,
}

/// Asynchronous thumbnail cache for wallpaper cards (never blocks the UI thread).
pub struct ThumbCache {
    thumbs: Arc<Mutex<HashMap<String, Arc<ThumbImage>>>>,
    pending: Arc<Mutex<HashSet<String>>>,
}

impl Default for ThumbCache {
    fn default() -> Self {
        Self::new()
    }
}

impl ThumbCache {
    pub fn new() -> Self {
        Self {
            thumbs: Arc::new(Mutex::new(HashMap::new())),
            pending: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    /// Snapshot all currently available thumbnails for rendering.
    pub fn snapshot(&self) -> HashMap<String, Arc<ThumbImage>> {
        self.thumbs
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    /// Queue background thumbnail generation for any wallpaper filenames not yet cached.
    pub fn ensure_for_files(
        &self,
        wallpapers_dir: &Path,
        files: &[String],
        notify_hwnd: HWND,
        notify_msg: UINT,
    ) {
        let mut to_load: Vec<(String, PathBuf)> = Vec::new();
        {
            let Ok(cache) = self.thumbs.lock() else {
                return;
            };
            let Ok(mut pend) = self.pending.lock() else {
                return;
            };
            for name in files {
                if !cache.contains_key(name) && !pend.contains(name) {
                    pend.insert(name.clone());
                    to_load.push((name.clone(), wallpapers_dir.join(name)));
                }
            }
        }
        if to_load.is_empty() {
            return;
        }

        let thumbs = Arc::clone(&self.thumbs);
        let pending = Arc::clone(&self.pending);
        let _ = std::thread::Builder::new()
            .name("FastMeterThumbs".to_string())
            .spawn(move || {
                let hr = unsafe { CoInitializeEx(ptr::null_mut(), 0x2 /* COINIT_APARTMENTTHREADED */) };
                let co_ok = hr == 0 || hr == 1;
                for (name, path) in to_load {
                    let img = if name.to_ascii_lowercase().ends_with(".hlsl") {
                        Some(render_shader_thumb(&name, 160, 100))
                    } else {
                        extract_shell_thumbnail(&path, 160, 100)
                    };
                    if let Some(t) = img {
                        if let Ok(mut g) = thumbs.lock() {
                            g.insert(name.clone(), Arc::new(t));
                        }
                        if notify_hwnd != 0 {
                            unsafe { PostMessageW(notify_hwnd, notify_msg, 0, 0) };
                        }
                    }
                    if let Ok(mut p) = pending.lock() {
                        p.remove(&name);
                    }
                }
                if co_ok {
                    unsafe { CoUninitialize() };
                }
            });
    }
}

const IID_ISHELL_ITEM_IMAGE_FACTORY: GUID = GUID {
    data1: 0xBCC1_8B79,
    data2: 0xBA16,
    data3: 0x442F,
    data4: [0x80, 0xC4, 0x8A, 0x59, 0xC3, 0x0C, 0x46, 0x3B],
};
const SIIGBF_RESIZETOFIT: i32 = 0x00;
const SIIGBF_BIGGERSIZEOK: i32 = 0x01;
const SIIGBF_THUMBNAILONLY: i32 = 0x08;

/// Extract a real frame/image thumbnail via Windows Shell (`IShellItemImageFactory::GetImage`).
pub fn extract_shell_thumbnail(path: &Path, target_w: i32, target_h: i32) -> Option<ThumbImage> {
    let wide = to_wide(&path.to_string_lossy());
    let mut factory_raw: *mut c_void = ptr::null_mut();
    let hr = unsafe {
        SHCreateItemFromParsingName(
            wide.as_ptr(),
            ptr::null_mut(),
            &IID_ISHELL_ITEM_IMAGE_FACTORY,
            &mut factory_raw,
        )
    };
    if hr != 0 || factory_raw.is_null() {
        return None;
    }

    unsafe {
        let vptr = *(factory_raw as *mut *const *const c_void);
        type GetImageFn =
            unsafe extern "system" fn(*mut c_void, SIZE, i32, *mut HBITMAP) -> i32;
        type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
        let get_image: GetImageFn = std::mem::transmute(*vptr.add(3));
        let release: ReleaseFn = std::mem::transmute(*vptr.add(2));

        let mut hbm: HBITMAP = 0;
        let sz = SIZE {
            cx: target_w,
            cy: target_h,
        };
        let mut hr_img = get_image(
            factory_raw,
            sz,
            SIIGBF_THUMBNAILONLY | SIIGBF_RESIZETOFIT | SIIGBF_BIGGERSIZEOK,
            &mut hbm,
        );
        if hr_img != 0 || hbm == 0 {
            hr_img = get_image(factory_raw, sz, SIIGBF_RESIZETOFIT | SIIGBF_BIGGERSIZEOK, &mut hbm);
        }
        release(factory_raw);

        if hr_img != 0 || hbm == 0 {
            None
        } else {
            let img = hbitmap_to_thumb(hbm);
            DeleteObject(hbm);
            img
        }
    }
}

unsafe fn hbitmap_to_thumb(hbm: HBITMAP) -> Option<ThumbImage> {
    let mut bm = BITMAP::default();
    let got = unsafe {
        GetObjectW(
            hbm,
            std::mem::size_of::<BITMAP>() as i32,
            &mut bm as *mut BITMAP as *mut c_void,
        )
    };
    if got == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
        return None;
    }
    let w = bm.bmWidth as u32;
    let h = bm.bmHeight as u32;
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as DWORD,
            biWidth: bm.bmWidth,
            biHeight: -bm.bmHeight, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: 0, // BI_RGB
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [0; 1],
    };
    let mut buf = vec![0u8; (w as usize) * (h as usize) * 4];
    let hdc = unsafe { CreateCompatibleDC(0) };
    if hdc == 0 {
        return None;
    }
    let lines = unsafe {
        GetDIBits(
            hdc,
            hbm,
            0,
            h,
            buf.as_mut_ptr() as *mut c_void,
            &mut bmi,
            0, // DIB_RGB_COLORS
        )
    };
    unsafe { DeleteDC(hdc) };
    if lines == 0 {
        return None;
    }
    // Force full opacity for clean opaque card thumbnails.
    for px in buf.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    Some(ThumbImage {
        width: w,
        height: h,
        pbgra: buf,
    })
}

/// Render a rich procedural preview bitmap for built-in `.hlsl` shader wallpapers.
pub fn render_shader_thumb(name: &str, w: u32, h: u32) -> ThumbImage {
    let lower = name.to_ascii_lowercase();
    let mut pbgra = vec![0u8; (w as usize) * (h as usize) * 4];
    let wf = w.max(1) as f32;
    let hf = h.max(1) as f32;

    for y in 0..h {
        let ny = y as f32 / hf;
        for x in 0..w {
            let nx = x as f32 / wf;
            let (r, g, b) = if lower.contains("aurora") {
                let wave = ((nx * 4.5 + ny * 1.4).sin() * 0.5 + 0.5).powf(2.0);
                let ribbon = (1.0 - ((ny - 0.42 - (nx * 3.1).sin() * 0.14).abs() * 3.2)).clamp(0.0, 1.0);
                (
                    12.0 + 44.0 * ribbon + 70.0 * wave * (1.0 - ny),
                    24.0 + 185.0 * ribbon + 60.0 * wave,
                    58.0 + 150.0 * ribbon + 110.0 * (1.0 - ny),
                )
            } else if lower.contains("nebula") {
                let dx = nx - 0.52;
                let dy = ny - 0.48;
                let d = (dx * dx + dy * dy).sqrt();
                let glow = (1.0 - d * 1.7).clamp(0.0, 1.0);
                let swirl = ((nx * 6.0 - ny * 4.0).cos() * 0.5 + 0.5) * glow;
                (
                    18.0 + 175.0 * glow + 55.0 * swirl,
                    12.0 + 55.0 * glow + 40.0 * swirl,
                    48.0 + 165.0 * glow + 40.0 * (1.0 - nx),
                )
            } else if lower.contains("cyber") {
                let horiz = ny.clamp(0.0, 1.0);
                if horiz < 0.48 {
                    let sun_d = ((nx - 0.5).powi(2) + (horiz - 0.42).powi(2)).sqrt();
                    let sun = (1.0 - sun_d * 5.2).clamp(0.0, 1.0);
                    (
                        18.0 + 225.0 * sun,
                        10.0 + 90.0 * sun + 20.0 * horiz,
                        46.0 + 130.0 * sun + 70.0 * horiz,
                    )
                } else {
                    let py = (horiz - 0.48) / 0.52;
                    let gx = ((nx - 0.5) / (py + 0.12) * 2.5).fract().abs();
                    let gy = (py * 8.0).fract();
                    let line = if gx < 0.08 || gy < 0.1 { 1.0 } else { 0.0 };
                    (
                        10.0 + 20.0 * line,
                        14.0 + 205.0 * line * (0.4 + 0.6 * py),
                        34.0 + 220.0 * line * (0.4 + 0.6 * py),
                    )
                }
            } else {
                // Starfield / default night sky
                let hash = ((x.wrapping_mul(374_761_393)) ^ (y.wrapping_mul(668_265_263)))
                    .wrapping_mul(1_274_126_177);
                let star = if (hash & 0x1FF) == 0 { 220.0 } else if (hash & 0x7F) == 0 { 95.0 } else { 0.0 };
                (
                    10.0 + 14.0 * (1.0 - ny) + star,
                    14.0 + 26.0 * (1.0 - ny) + star,
                    30.0 + 48.0 * (1.0 - ny) + star,
                )
            };

            let idx = ((y * w + x) * 4) as usize;
            pbgra[idx] = b.clamp(0.0, 255.0) as u8;
            pbgra[idx + 1] = g.clamp(0.0, 255.0) as u8;
            pbgra[idx + 2] = r.clamp(0.0, 255.0) as u8;
            pbgra[idx + 3] = 255;
        }
    }

    ThumbImage {
        width: w,
        height: h,
        pbgra,
    }
}

/// Open a native Windows file picker (`comdlg32::GetOpenFileNameW`) for adding a wallpaper.
pub fn pick_wallpaper_file(owner: HWND) -> Option<PathBuf> {
    let mut filter: Vec<u16> = Vec::new();
    for s in [
        "Wallpapers (*.mp4;*.webm;*.mkv;*.mov;*.hlsl)",
        "*.mp4;*.webm;*.mkv;*.mov;*.avi;*.hlsl",
        "All Files (*.*)",
        "*.*",
    ] {
        filter.extend(s.encode_utf16());
        filter.push(0);
    }
    filter.push(0);

    let title = to_wide("Add Wallpaper to FastMeter");
    let mut file_buf = vec![0u16; 1024];

    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as DWORD,
        hwndOwner: owner,
        hInstance: 0,
        lpstrFilter: filter.as_ptr(),
        lpstrCustomFilter: ptr::null_mut(),
        nMaxCustFilter: 0,
        nFilterIndex: 1,
        lpstrFile: file_buf.as_mut_ptr(),
        nMaxFile: file_buf.len() as DWORD,
        lpstrFileTitle: ptr::null_mut(),
        nMaxFileTitle: 0,
        lpstrInitialDir: ptr::null(),
        lpstrTitle: title.as_ptr(),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        nFileOffset: 0,
        nFileExtension: 0,
        lpstrDefExt: ptr::null(),
        lCustData: 0,
        lpfnHook: ptr::null(),
        lpTemplateName: ptr::null(),
        pvReserved: ptr::null_mut(),
        dwReserved: 0,
        FlagsEx: 0,
    };

    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let len = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
    if len == 0 {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(&file_buf[..len])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_fonts_have_valid_ttf_headers() {
        assert_eq!(BUNDLED_FONT_BYTES.len(), 8);
        for font in BUNDLED_FONT_BYTES {
            assert!(font.len() > 10_000, "bundled font unexpectedly small");
            let magic = &font[0..4];
            assert!(
                magic == [0x00, 0x01, 0x00, 0x00] || magic == b"OTTO",
                "unexpected font header: {:?}",
                magic
            );
        }
    }

    #[test]
    fn desktop_looks_have_valid_colors() {
        assert!(DESKTOP_LOOKS.len() >= 5);
        for look in DESKTOP_LOOKS {
            assert!(Color::parse(look.bg_color).is_some(), "invalid bg_color on {}", look.id);
            assert!(Color::parse(look.border_color).is_some(), "invalid border_color on {}", look.id);
            assert!(look.corner_radius.parse::<f32>().is_ok());
        }
    }

    #[test]
    fn shader_thumbnails_generate_opaque_buffers() {
        for name in ["Aurora.hlsl", "Nebula.hlsl", "Starfield.hlsl", "CyberGrid.hlsl"] {
            let t = render_shader_thumb(name, 80, 50);
            assert_eq!(t.width, 80);
            assert_eq!(t.height, 50);
            assert_eq!(t.pbgra.len(), 80 * 50 * 4);
            assert_eq!(t.pbgra[3], 255);
        }
    }
}
