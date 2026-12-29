//! Zero-dependency Direct2D 1.0 + DirectWrite 5 hardware/vector 2D rendering engine.
//!
//! Replaces legacy GDI+ widget & Control Center painting with:
//! - DirectWrite (`IDWriteFactory5`) in-memory SIL OFL font loading (`Plus Jakarta Sans`,
//!   `Outfit`, `Figtree`, `JetBrains Mono`) directly from `BUNDLED_FONT_BYTES`
//! - `IDWriteTextLayout1` grayscale antialiased typography with optical letter-spacing,
//!   pair kerning, ellipsis trimming, and color emoji support
//! - Direct2D antialiased rounded-rect geometry, linear gradients, vector paths (`AddArc`,
//!   rounded caps/joins), rounded geometric layer clipping, and aspect-preserving bitmap blits
//! - Real frosted glass blurred wallpaper backdrop sampling & 3-pass Gaussian blur helper

#![allow(non_snake_case, non_camel_case_types, dead_code, clippy::upper_case_acronyms)]

use crate::media::MediaCover;
use crate::skin::{Align, Color, FontWeight};
use crate::styles::{ThumbImage, BUNDLED_FONT_BYTES};
use crate::win32::*;
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::ptr;
use std::sync::Arc;

// --- COM GUIDs (verified against Windows SDK 10.0.26100.0 headers) ---

const IID_ID2D1_FACTORY: GUID = GUID {
    data1: 0x0615_2247,
    data2: 0x6f50,
    data3: 0x465a,
    data4: [0x92, 0x45, 0x11, 0x8b, 0xfd, 0x3b, 0x60, 0x07],
};

const IID_IDWRITE_FACTORY: GUID = GUID {
    data1: 0xb859_ee5a,
    data2: 0xd838,
    data3: 0x4b5b,
    data4: [0xa2, 0xe8, 0x1a, 0xdc, 0x7d, 0x93, 0xdb, 0x48],
};

const IID_IDWRITE_FACTORY5: GUID = GUID {
    data1: 0x958d_b99a,
    data2: 0xbe2a,
    data3: 0x4f09,
    data4: [0xaf, 0x7d, 0x65, 0x18, 0x98, 0x03, 0xd1, 0xd3],
};

const IID_IDWRITE_TEXT_LAYOUT1: GUID = GUID {
    data1: 0x9064_d822,
    data2: 0x80a7,
    data3: 0x465c,
    data4: [0xa9, 0x86, 0xdf, 0x65, 0xf7, 0x8b, 0x8f, 0xeb],
};

// --- Direct2D / DirectWrite Enums & Structs ---

const D2D1_FACTORY_TYPE_SINGLE_THREADED: u32 = 0;
const D2D1_RENDER_TARGET_TYPE_DEFAULT: u32 = 0;
const D2D1_RENDER_TARGET_USAGE_NONE: u32 = 0;
const D2D1_FEATURE_LEVEL_DEFAULT: u32 = 0;
const DXGI_FORMAT_B8G8R8A8_UNORM: u32 = 87;
const D2D1_ALPHA_MODE_PREMULTIPLIED: u32 = 1;
const D2D1_ANTIALIAS_MODE_PER_PRIMITIVE: u32 = 0;
const D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE: u32 = 2;
const D2D1_GAMMA_2_2: u32 = 0;
const D2D1_EXTEND_MODE_CLAMP: u32 = 0;
const D2D1_CAP_STYLE_FLAT: u32 = 0;
const D2D1_CAP_STYLE_ROUND: u32 = 2;
const D2D1_LINE_JOIN_MITER: u32 = 0;
const D2D1_LINE_JOIN_ROUND: u32 = 2;
const D2D1_DASH_STYLE_SOLID: u32 = 0;
const D2D1_FILL_MODE_ALTERNATE: u32 = 0;
const D2D1_FIGURE_BEGIN_FILLED: u32 = 0;
const D2D1_FIGURE_BEGIN_HOLLOW: u32 = 1;
const D2D1_FIGURE_END_OPEN: u32 = 0;
const D2D1_FIGURE_END_CLOSED: u32 = 1;
const D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE: u32 = 0;
const D2D1_SWEEP_DIRECTION_CLOCKWISE: u32 = 1;
const D2D1_ARC_SIZE_SMALL: u32 = 0;
const D2D1_ARC_SIZE_LARGE: u32 = 1;
const D2D1_BITMAP_INTERPOLATION_MODE_LINEAR: u32 = 1;
const D2D1_DRAW_TEXT_OPTIONS_CLIP: u32 = 0x0000_0002;
const D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT: u32 = 0x0000_0004;
const D2D1_LAYER_OPTIONS_NONE: u32 = 0;
const D2DERR_RECREATE_TARGET: i32 = 0x8899_000Cu32 as i32;

const DWRITE_FACTORY_TYPE_SHARED: u32 = 0;
const DWRITE_FONT_WEIGHT_NORMAL: u32 = 400;
const DWRITE_FONT_WEIGHT_SEMI_BOLD: u32 = 600;
const DWRITE_FONT_WEIGHT_BOLD: u32 = 700;
const DWRITE_FONT_STYLE_NORMAL: u32 = 0;
const DWRITE_FONT_STYLE_ITALIC: u32 = 2;
const DWRITE_FONT_STRETCH_NORMAL: u32 = 5;
const DWRITE_TEXT_ALIGNMENT_LEADING: u32 = 0;
const DWRITE_TEXT_ALIGNMENT_TRAILING: u32 = 1;
const DWRITE_TEXT_ALIGNMENT_CENTER: u32 = 2;
const DWRITE_PARAGRAPH_ALIGNMENT_NEAR: u32 = 0;
const DWRITE_PARAGRAPH_ALIGNMENT_FAR: u32 = 1;
const DWRITE_PARAGRAPH_ALIGNMENT_CENTER: u32 = 2;
const DWRITE_WORD_WRAPPING_WRAP: u32 = 0;
const DWRITE_WORD_WRAPPING_NO_WRAP: u32 = 1;
const DWRITE_TRIMMING_GRANULARITY_CHARACTER: u32 = 1;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct D2D1_COLOR_F {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl D2D1_COLOR_F {
    #[inline]
    pub fn from_color(c: Color) -> Self {
        let v = c.argb();
        Self {
            r: (((v >> 16) & 0xFF) as f32) / 255.0,
            g: (((v >> 8) & 0xFF) as f32) / 255.0,
            b: ((v & 0xFF) as f32) / 255.0,
            a: (((v >> 24) & 0xFF) as f32) / 255.0,
        }
    }

    pub const TRANSPARENT: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct D2D1_POINT_2F {
    pub x: f32,
    pub y: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct D2D1_SIZE_F {
    pub width: f32,
    pub height: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct D2D1_SIZE_U {
    pub width: u32,
    pub height: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct D2D1_RECT_F {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct D2D1_ROUNDED_RECT {
    pub rect: D2D1_RECT_F,
    pub radiusX: f32,
    pub radiusY: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct D2D1_ELLIPSE {
    pub point: D2D1_POINT_2F,
    pub radiusX: f32,
    pub radiusY: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct D2D1_ARC_SEGMENT {
    pub point: D2D1_POINT_2F,
    pub size: D2D1_SIZE_F,
    pub rotationAngle: f32,
    pub sweepDirection: u32,
    pub arcSize: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct D2D1_MATRIX_3X2_F {
    pub m11: f32,
    pub m12: f32,
    pub m21: f32,
    pub m22: f32,
    pub dx: f32,
    pub dy: f32,
}

impl D2D1_MATRIX_3X2_F {
    pub const IDENTITY: Self = Self {
        m11: 1.0,
        m12: 0.0,
        m21: 0.0,
        m22: 1.0,
        dx: 0.0,
        dy: 0.0,
    };
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct D2D1_PIXEL_FORMAT {
    pub format: u32,
    pub alphaMode: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct D2D1_RENDER_TARGET_PROPERTIES {
    pub r#type: u32,
    pub pixelFormat: D2D1_PIXEL_FORMAT,
    pub dpiX: f32,
    pub dpiY: f32,
    pub usage: u32,
    pub minLevel: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct D2D1_BITMAP_PROPERTIES {
    pub pixelFormat: D2D1_PIXEL_FORMAT,
    pub dpiX: f32,
    pub dpiY: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct D2D1_FACTORY_OPTIONS {
    pub debugLevel: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct D2D1_GRADIENT_STOP {
    pub position: f32,
    pub color: D2D1_COLOR_F,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
    pub startPoint: D2D1_POINT_2F,
    pub endPoint: D2D1_POINT_2F,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct D2D1_STROKE_STYLE_PROPERTIES {
    pub startCap: u32,
    pub endCap: u32,
    pub dashCap: u32,
    pub lineJoin: u32,
    pub miterLimit: f32,
    pub dashStyle: u32,
    pub dashOffset: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct D2D1_LAYER_PARAMETERS {
    pub contentBounds: D2D1_RECT_F,
    pub geometricMask: *mut c_void,
    pub maskAntialiasMode: u32,
    pub maskTransform: D2D1_MATRIX_3X2_F,
    pub opacity: f32,
    pub opacityBrush: *mut c_void,
    pub layerOptions: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DWRITE_TRIMMING {
    pub granularity: u32,
    pub delimiter: u32,
    pub delimiterCount: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DWRITE_TEXT_RANGE {
    pub startPosition: u32,
    pub length: u32,
}

#[link(name = "d2d1")]
unsafe extern "system" {
    fn D2D1CreateFactory(
        factoryType: u32,
        riid: *const GUID,
        pFactoryOptions: *const D2D1_FACTORY_OPTIONS,
        ppIFactory: *mut *mut c_void,
    ) -> i32;
}

#[link(name = "dwrite")]
unsafe extern "system" {
    fn DWriteCreateFactory(
        factoryType: u32,
        iid: *const GUID,
        factory: *mut *mut c_void,
    ) -> i32;
}

// --- Minimal RAII COM pointer wrapper ---

pub struct ComObj(*mut c_void);

impl ComObj {
    #[inline]
    pub fn as_ptr(&self) -> *mut c_void {
        self.0
    }

    #[inline]
    pub fn is_null(&self) -> bool {
        self.0.is_null()
    }
}

impl Drop for ComObj {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { com_release(self.0) };
            self.0 = ptr::null_mut();
        }
    }
}

#[inline]
unsafe fn vtbl(obj: *mut c_void) -> *const *const c_void {
    unsafe { *(obj as *const *const *const c_void) }
}

#[inline]
unsafe fn com_release(obj: *mut c_void) -> u32 {
    type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
    let f: ReleaseFn = unsafe { std::mem::transmute(*vtbl(obj).add(2)) };
    unsafe { f(obj) }
}

#[inline]
unsafe fn com_query_interface(obj: *mut c_void, iid: *const GUID) -> Option<ComObj> {
    type QiFn = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32;
    let f: QiFn = unsafe { std::mem::transmute(*vtbl(obj)) };
    let mut out = ptr::null_mut();
    if unsafe { f(obj, iid, &mut out) } == 0 && !out.is_null() {
        Some(ComObj(out))
    } else {
        None
    }
}

// --- Direct2D / DirectWrite COM Method Wrappers ---

unsafe fn d2d_factory_create_dc_render_target(
    factory: *mut c_void,
    props: &D2D1_RENDER_TARGET_PROPERTIES,
) -> Option<ComObj> {
    type FnTy = unsafe extern "system" fn(
        *mut c_void,
        *const D2D1_RENDER_TARGET_PROPERTIES,
        *mut *mut c_void,
    ) -> i32;
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(factory).add(16)) };
    let mut out = ptr::null_mut();
    if unsafe { f(factory, props, &mut out) } == 0 && !out.is_null() {
        Some(ComObj(out))
    } else {
        None
    }
}

unsafe fn d2d_factory_create_rounded_rect_geometry(
    factory: *mut c_void,
    rr: &D2D1_ROUNDED_RECT,
) -> Option<ComObj> {
    type FnTy =
        unsafe extern "system" fn(*mut c_void, *const D2D1_ROUNDED_RECT, *mut *mut c_void) -> i32;
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(factory).add(6)) };
    let mut out = ptr::null_mut();
    if unsafe { f(factory, rr, &mut out) } == 0 && !out.is_null() {
        Some(ComObj(out))
    } else {
        None
    }
}

unsafe fn d2d_factory_create_path_geometry(factory: *mut c_void) -> Option<ComObj> {
    type FnTy = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(factory).add(10)) };
    let mut out = ptr::null_mut();
    if unsafe { f(factory, &mut out) } == 0 && !out.is_null() {
        Some(ComObj(out))
    } else {
        None
    }
}

unsafe fn d2d_factory_create_stroke_style(
    factory: *mut c_void,
    props: &D2D1_STROKE_STYLE_PROPERTIES,
) -> Option<ComObj> {
    type FnTy = unsafe extern "system" fn(
        *mut c_void,
        *const D2D1_STROKE_STYLE_PROPERTIES,
        *const f32,
        u32,
        *mut *mut c_void,
    ) -> i32;
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(factory).add(11)) };
    let mut out = ptr::null_mut();
    if unsafe { f(factory, props, ptr::null(), 0, &mut out) } == 0 && !out.is_null() {
        Some(ComObj(out))
    } else {
        None
    }
}

unsafe fn d2d_path_open(path: *mut c_void) -> Option<ComObj> {
    type FnTy = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(path).add(17)) };
    let mut out = ptr::null_mut();
    if unsafe { f(path, &mut out) } == 0 && !out.is_null() {
        Some(ComObj(out))
    } else {
        None
    }
}

unsafe fn d2d_sink_set_fill_mode(sink: *mut c_void, mode: u32) {
    type FnTy = unsafe extern "system" fn(*mut c_void, u32);
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(sink).add(3)) };
    unsafe { f(sink, mode) };
}

unsafe fn d2d_sink_begin_figure(sink: *mut c_void, pt: D2D1_POINT_2F, begin: u32) {
    type FnTy = unsafe extern "system" fn(*mut c_void, D2D1_POINT_2F, u32);
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(sink).add(5)) };
    unsafe { f(sink, pt, begin) };
}

unsafe fn d2d_sink_add_lines(sink: *mut c_void, pts: &[D2D1_POINT_2F]) {
    if pts.is_empty() {
        return;
    }
    type FnTy = unsafe extern "system" fn(*mut c_void, *const D2D1_POINT_2F, u32);
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(sink).add(6)) };
    unsafe { f(sink, pts.as_ptr(), pts.len() as u32) };
}

unsafe fn d2d_sink_end_figure(sink: *mut c_void, end: u32) {
    type FnTy = unsafe extern "system" fn(*mut c_void, u32);
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(sink).add(8)) };
    unsafe { f(sink, end) };
}

unsafe fn d2d_sink_close(sink: *mut c_void) -> i32 {
    type FnTy = unsafe extern "system" fn(*mut c_void) -> i32;
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(sink).add(9)) };
    unsafe { f(sink) }
}

unsafe fn d2d_sink_add_arc(sink: *mut c_void, arc: &D2D1_ARC_SEGMENT) {
    type FnTy = unsafe extern "system" fn(*mut c_void, *const D2D1_ARC_SEGMENT);
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(sink).add(14)) };
    unsafe { f(sink, arc) };
}

unsafe fn d2d_rt_create_bitmap(
    rt: *mut c_void,
    w: u32,
    h: u32,
    pbgra: &[u8],
) -> Option<ComObj> {
    let expected = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    if w == 0 || h == 0 || pbgra.len() < expected {
        return None;
    }
    type FnTy = unsafe extern "system" fn(
        *mut c_void,
        D2D1_SIZE_U,
        *const c_void,
        u32,
        *const D2D1_BITMAP_PROPERTIES,
        *mut *mut c_void,
    ) -> i32;
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(rt).add(4)) };
    let props = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };
    let mut out = ptr::null_mut();
    if unsafe {
        f(
            rt,
            D2D1_SIZE_U {
                width: w,
                height: h,
            },
            pbgra.as_ptr() as *const c_void,
            w * 4,
            &props,
            &mut out,
        )
    } == 0
        && !out.is_null()
    {
        Some(ComObj(out))
    } else {
        None
    }
}

unsafe fn d2d_rt_create_solid_brush(rt: *mut c_void, color: &D2D1_COLOR_F) -> Option<ComObj> {
    type FnTy = unsafe extern "system" fn(
        *mut c_void,
        *const D2D1_COLOR_F,
        *const c_void,
        *mut *mut c_void,
    ) -> i32;
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(rt).add(8)) };
    let mut out = ptr::null_mut();
    if unsafe { f(rt, color, ptr::null(), &mut out) } == 0 && !out.is_null() {
        Some(ComObj(out))
    } else {
        None
    }
}

unsafe fn d2d_solid_brush_set_color(brush: *mut c_void, color: &D2D1_COLOR_F) {
    type FnTy = unsafe extern "system" fn(*mut c_void, *const D2D1_COLOR_F);
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(brush).add(8)) };
    unsafe { f(brush, color) };
}

unsafe fn d2d_rt_create_linear_gradient_brush(
    rt: *mut c_void,
    p0: D2D1_POINT_2F,
    p1: D2D1_POINT_2F,
    stops: &[D2D1_GRADIENT_STOP],
) -> Option<ComObj> {
    if stops.is_empty() {
        return None;
    }
    type StopsFn = unsafe extern "system" fn(
        *mut c_void,
        *const D2D1_GRADIENT_STOP,
        u32,
        u32,
        u32,
        *mut *mut c_void,
    ) -> i32;
    let f_stops: StopsFn = unsafe { std::mem::transmute(*vtbl(rt).add(9)) };
    let mut sc_raw = ptr::null_mut();
    if unsafe {
        f_stops(
            rt,
            stops.as_ptr(),
            stops.len() as u32,
            D2D1_GAMMA_2_2,
            D2D1_EXTEND_MODE_CLAMP,
            &mut sc_raw,
        )
    } != 0
        || sc_raw.is_null()
    {
        return None;
    }
    let sc = ComObj(sc_raw);

    type BrushFn = unsafe extern "system" fn(
        *mut c_void,
        *const D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
        *const c_void,
        *mut c_void,
        *mut *mut c_void,
    ) -> i32;
    let f_brush: BrushFn = unsafe { std::mem::transmute(*vtbl(rt).add(10)) };
    let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
        startPoint: p0,
        endPoint: p1,
    };
    let mut out = ptr::null_mut();
    if unsafe { f_brush(rt, &props, ptr::null(), sc.as_ptr(), &mut out) } == 0 && !out.is_null() {
        Some(ComObj(out))
    } else {
        None
    }
}

unsafe fn d2d_dc_rt_bind_dc(rt: *mut c_void, hdc: HDC, rect: &RECT) -> i32 {
    type FnTy = unsafe extern "system" fn(*mut c_void, HDC, *const RECT) -> i32;
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(rt).add(57)) };
    unsafe { f(rt, hdc, rect) }
}

unsafe fn d2d_rt_begin_draw(rt: *mut c_void) {
    type FnTy = unsafe extern "system" fn(*mut c_void);
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(rt).add(48)) };
    unsafe { f(rt) };
}

unsafe fn d2d_rt_end_draw(rt: *mut c_void) -> i32 {
    type FnTy = unsafe extern "system" fn(*mut c_void, *mut u64, *mut u64) -> i32;
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(rt).add(49)) };
    unsafe { f(rt, ptr::null_mut(), ptr::null_mut()) }
}

unsafe fn d2d_rt_clear(rt: *mut c_void, color: &D2D1_COLOR_F) {
    type FnTy = unsafe extern "system" fn(*mut c_void, *const D2D1_COLOR_F);
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(rt).add(47)) };
    unsafe { f(rt, color) };
}

unsafe fn d2d_rt_set_transform(rt: *mut c_void, m: &D2D1_MATRIX_3X2_F) {
    type FnTy = unsafe extern "system" fn(*mut c_void, *const D2D1_MATRIX_3X2_F);
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(rt).add(30)) };
    unsafe { f(rt, m) };
}

unsafe fn d2d_rt_set_aa(rt: *mut c_void, mode: u32) {
    type FnTy = unsafe extern "system" fn(*mut c_void, u32);
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(rt).add(32)) };
    unsafe { f(rt, mode) };
}

unsafe fn d2d_rt_set_text_aa(rt: *mut c_void, mode: u32) {
    type FnTy = unsafe extern "system" fn(*mut c_void, u32);
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(rt).add(34)) };
    unsafe { f(rt, mode) };
}

// --- DirectWrite COM Method Wrappers ---

unsafe fn dwrite_find_family(collection: *mut c_void, name: &[u16]) -> bool {
    type FnTy = unsafe extern "system" fn(*mut c_void, *const u16, *mut u32, *mut BOOL) -> i32;
    let f: FnTy = unsafe { std::mem::transmute(*vtbl(collection).add(5)) };
    let mut idx = 0u32;
    let mut exists = 0i32;
    unsafe { f(collection, name.as_ptr(), &mut idx, &mut exists) == 0 && exists != 0 }
}

unsafe fn dwrite_load_bundled_fonts(factory5: *mut c_void) -> Option<(ComObj, ComObj)> {
    // [44] IDWriteFactory5::CreateInMemoryFontFileLoader
    type CreateLoaderFn = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
    let f_loader: CreateLoaderFn = unsafe { std::mem::transmute(*vtbl(factory5).add(44)) };
    let mut loader_raw = ptr::null_mut();
    if unsafe { f_loader(factory5, &mut loader_raw) } != 0 || loader_raw.is_null() {
        return None;
    }
    let loader = ComObj(loader_raw);

    // [13] IDWriteFactory::RegisterFontFileLoader
    type RegFn = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
    let f_reg: RegFn = unsafe { std::mem::transmute(*vtbl(factory5).add(13)) };
    if unsafe { f_reg(factory5, loader.as_ptr()) } != 0 {
        return None;
    }

    // [43] IDWriteFactory5::CreateFontSetBuilder -> IDWriteFontSetBuilder1
    type CreateBuilderFn = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
    let f_builder: CreateBuilderFn = unsafe { std::mem::transmute(*vtbl(factory5).add(43)) };
    let mut builder_raw = ptr::null_mut();
    if unsafe { f_builder(factory5, &mut builder_raw) } != 0 || builder_raw.is_null() {
        return None;
    }
    let builder = ComObj(builder_raw);

    // [4] IDWriteInMemoryFontFileLoader::CreateInMemoryFontFileReference
    type CreateRefFn = unsafe extern "system" fn(
        *mut c_void,
        *mut c_void,
        *const c_void,
        u32,
        *mut c_void,
        *mut *mut c_void,
    ) -> i32;
    let f_ref: CreateRefFn = unsafe { std::mem::transmute(*vtbl(loader.as_ptr()).add(4)) };

    // [7] IDWriteFontSetBuilder1::AddFontFile
    type AddFileFn = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
    let f_add: AddFileFn = unsafe { std::mem::transmute(*vtbl(builder.as_ptr()).add(7)) };

    for &bytes in BUNDLED_FONT_BYTES {
        let mut ff_raw = ptr::null_mut();
        if unsafe {
            f_ref(
                loader.as_ptr(),
                factory5,
                bytes.as_ptr() as *const c_void,
                bytes.len() as u32,
                ptr::null_mut(),
                &mut ff_raw,
            )
        } == 0
            && !ff_raw.is_null()
        {
            let ff = ComObj(ff_raw);
            let _ = unsafe { f_add(builder.as_ptr(), ff.as_ptr()) };
        }
    }

    // [6] IDWriteFontSetBuilder::CreateFontSet
    type CreateSetFn = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
    let f_set: CreateSetFn = unsafe { std::mem::transmute(*vtbl(builder.as_ptr()).add(6)) };
    let mut font_set_raw = ptr::null_mut();
    if unsafe { f_set(builder.as_ptr(), &mut font_set_raw) } != 0 || font_set_raw.is_null() {
        return None;
    }
    let font_set = ComObj(font_set_raw);

    // [37] IDWriteFactory3::CreateFontCollectionFromFontSet
    type CreateCollFn =
        unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> i32;
    let f_coll: CreateCollFn = unsafe { std::mem::transmute(*vtbl(factory5).add(37)) };
    let mut coll_raw = ptr::null_mut();
    if unsafe { f_coll(factory5, font_set.as_ptr(), &mut coll_raw) } != 0 || coll_raw.is_null() {
        return None;
    }

    Some((loader, ComObj(coll_raw)))
}

struct CachedTextFormat {
    format: ComObj,
    _trimming_sign: Option<ComObj>,
}

/// Persistent Direct2D + DirectWrite engine & resource cache shared across all widgets,
/// Control Center, dot grid overlay, and Studio preview thumbnails.
pub struct D2dEngine {
    d2d_factory: ComObj,
    dc_rt: ComObj,
    solid_brush: ComObj,
    round_stroke: Option<ComObj>,
    flat_stroke: Option<ComObj>,
    dwrite_factory: ComObj,
    mem_loader: Option<ComObj>,
    custom_fonts: Option<ComObj>,
    text_formats: HashMap<(String, u32, u16, u8, u8, u8), CachedTextFormat>,
    format_order: VecDeque<(String, u32, u16, u8, u8, u8)>,
    cover_bmp: Option<(u64, u32, u32, ComObj)>,
    backdrop_bmp: Option<(u64, u32, u32, ComObj)>,
    thumb_bmps: HashMap<String, (Arc<ThumbImage>, ComObj)>,
    needs_recreate: bool,
}

impl D2dEngine {
    pub fn new() -> Option<Self> {
        let mut d2d_raw = ptr::null_mut();
        let opts = D2D1_FACTORY_OPTIONS { debugLevel: 0 };
        let hr = unsafe {
            D2D1CreateFactory(
                D2D1_FACTORY_TYPE_SINGLE_THREADED,
                &IID_ID2D1_FACTORY,
                &opts,
                &mut d2d_raw,
            )
        };
        if hr != 0 || d2d_raw.is_null() {
            return None;
        }
        let d2d_factory = ComObj(d2d_raw);

        let (dc_rt, solid_brush) = Self::create_dc_target(&d2d_factory)?;

        let round_props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 10.0,
            dashStyle: D2D1_DASH_STYLE_SOLID,
            dashOffset: 0.0,
        };
        let round_stroke = unsafe { d2d_factory_create_stroke_style(d2d_factory.as_ptr(), &round_props) };

        let flat_props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_FLAT,
            endCap: D2D1_CAP_STYLE_FLAT,
            dashCap: D2D1_CAP_STYLE_FLAT,
            lineJoin: D2D1_LINE_JOIN_MITER,
            miterLimit: 10.0,
            dashStyle: D2D1_DASH_STYLE_SOLID,
            dashOffset: 0.0,
        };
        let flat_stroke = unsafe { d2d_factory_create_stroke_style(d2d_factory.as_ptr(), &flat_props) };

        // Prefer IDWriteFactory5 for zero-disk-IO in-memory bundled SIL OFL fonts; fall back cleanly.
        let mut dw_raw = ptr::null_mut();
        let mut is_v5 = true;
        let hr_dw = unsafe {
            DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED, &IID_IDWRITE_FACTORY5, &mut dw_raw)
        };
        if hr_dw != 0 || dw_raw.is_null() {
            is_v5 = false;
            let hr_fb = unsafe {
                DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED, &IID_IDWRITE_FACTORY, &mut dw_raw)
            };
            if hr_fb != 0 || dw_raw.is_null() {
                return None;
            }
        }
        let dwrite_factory = ComObj(dw_raw);

        let (mem_loader, custom_fonts) = if is_v5 {
            match unsafe { dwrite_load_bundled_fonts(dwrite_factory.as_ptr()) } {
                Some((loader, coll)) => (Some(loader), Some(coll)),
                None => (None, None),
            }
        } else {
            (None, None)
        };

        Some(Self {
            d2d_factory,
            dc_rt,
            solid_brush,
            round_stroke,
            flat_stroke,
            dwrite_factory,
            mem_loader,
            custom_fonts,
            text_formats: HashMap::new(),
            format_order: VecDeque::new(),
            cover_bmp: None,
            backdrop_bmp: None,
            thumb_bmps: HashMap::new(),
            needs_recreate: false,
        })
    }

    fn create_dc_target(d2d_factory: &ComObj) -> Option<(ComObj, ComObj)> {
        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        let dc_rt = unsafe { d2d_factory_create_dc_render_target(d2d_factory.as_ptr(), &rt_props)? };
        unsafe {
            d2d_rt_set_aa(dc_rt.as_ptr(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            d2d_rt_set_text_aa(dc_rt.as_ptr(), D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }
        let white = D2D1_COLOR_F {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        let solid_brush = unsafe { d2d_rt_create_solid_brush(dc_rt.as_ptr(), &white)? };
        Some((dc_rt, solid_brush))
    }

    fn ensure_target(&mut self) -> bool {
        if !self.needs_recreate {
            return true;
        }
        self.cover_bmp = None;
        self.backdrop_bmp = None;
        self.thumb_bmps.clear();
        if let Some((rt, brush)) = Self::create_dc_target(&self.d2d_factory) {
            self.dc_rt = rt;
            self.solid_brush = brush;
            self.needs_recreate = false;
            true
        } else {
            false
        }
    }

    /// Returns `true` if our 4 embedded SIL OFL fonts were loaded into DirectWrite's custom collection.
    pub fn has_custom_fonts(&self) -> bool {
        self.custom_fonts.is_some()
    }

    /// Free transient Control Center / Studio thumbnail bitmaps and trim cached text formats.
    pub fn trim_caches(&mut self, drop_backdrop: bool) {
        self.thumb_bmps.clear();
        self.thumb_bmps.shrink_to_fit();
        if drop_backdrop {
            self.backdrop_bmp = None;
        }
        while self.text_formats.len() > 32 {
            if let Some(oldest) = self.format_order.pop_front() {
                self.text_formats.remove(&oldest);
            } else {
                break;
            }
        }
        self.text_formats.shrink_to_fit();
        self.format_order.shrink_to_fit();
    }

    /// Upload/retrieve cached `ID2D1Bitmap` for a live blurred wallpaper backdrop.
    pub fn get_backdrop_bitmap(
        &mut self,
        hash: u64,
        backdrop: &ThumbImage,
    ) -> Option<(*mut c_void, u32, u32)> {
        if let Some((h, w, hh, ref bmp)) = self.backdrop_bmp {
            if h == hash {
                return Some((bmp.as_ptr(), w, hh));
            }
        }
        let bmp = unsafe {
            d2d_rt_create_bitmap(
                self.dc_rt.as_ptr(),
                backdrop.width,
                backdrop.height,
                &backdrop.pbgra,
            )?
        };
        let ptr = bmp.as_ptr();
        let (w, hh) = (backdrop.width, backdrop.height);
        self.backdrop_bmp = Some((hash, w, hh, bmp));
        Some((ptr, w, hh))
    }

    /// Upload/retrieve cached `ID2D1Bitmap` for the active media cover art.
    pub fn get_cover_bitmap(&mut self, cover: &Arc<MediaCover>) -> Option<(*mut c_void, u32, u32)> {
        if let Some((h, w, hh, ref bmp)) = self.cover_bmp {
            if h == cover.hash {
                return Some((bmp.as_ptr(), w, hh));
            }
        }
        let bmp = unsafe {
            d2d_rt_create_bitmap(self.dc_rt.as_ptr(), cover.width, cover.height, &cover.pbgra)?
        };
        let ptr = bmp.as_ptr();
        let (w, hh) = (cover.width, cover.height);
        self.cover_bmp = Some((cover.hash, w, hh, bmp));
        Some((ptr, w, hh))
    }

    /// Upload/retrieve cached `ID2D1Bitmap` for a Control Center thumbnail.
    pub fn get_thumb_bitmap(
        &mut self,
        key: &str,
        thumb: &Arc<ThumbImage>,
    ) -> Option<(*mut c_void, u32, u32)> {
        if let Some((cached_arc, bmp)) = self.thumb_bmps.get(key) {
            if Arc::ptr_eq(cached_arc, thumb) {
                return Some((bmp.as_ptr(), thumb.width, thumb.height));
            }
        }
        if self.thumb_bmps.len() >= 48 {
            self.thumb_bmps.clear();
        }
        let bmp = unsafe {
            d2d_rt_create_bitmap(self.dc_rt.as_ptr(), thumb.width, thumb.height, &thumb.pbgra)?
        };
        let ptr = bmp.as_ptr();
        self.thumb_bmps
            .insert(key.to_string(), (Arc::clone(thumb), bmp));
        Some((ptr, thumb.width, thumb.height))
    }

    /// Retrieve or create a cached `IDWriteTextFormat` (routing bundled fonts to our custom
    /// in-memory DirectWrite collection and system fonts to the Windows system collection).
    fn get_text_format(
        &mut self,
        face: &str,
        px_size: f32,
        weight: FontWeight,
        h_align: Align,
        v_align: Align,
        wrap: bool,
    ) -> Option<*mut c_void> {
        let size = px_size.max(4.0);
        let (dw_weight, dw_style): (u32, u32) = match weight {
            FontWeight::Regular => (DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL),
            FontWeight::Bold => (DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_STYLE_NORMAL),
            FontWeight::Italic => (DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_ITALIC),
        };
        let w_key = (dw_weight as u16) ^ ((dw_style as u16) << 12);
        let key = (
            face.to_string(),
            size.to_bits(),
            w_key,
            h_align as u8,
            v_align as u8,
            wrap as u8,
        );
        if let Some(cached) = self.text_formats.get(&key) {
            return Some(cached.format.as_ptr());
        }

        let wide_face = to_wide(face);
        let font_collection = match self.custom_fonts.as_ref() {
            Some(coll) if unsafe { dwrite_find_family(coll.as_ptr(), &wide_face) } => coll.as_ptr(),
            _ => ptr::null_mut(),
        };
        let locale = to_wide("en-us");

        // [15] IDWriteFactory::CreateTextFormat
        type CreateFmtFn = unsafe extern "system" fn(
            *mut c_void,
            *const u16,
            *mut c_void,
            u32,
            u32,
            u32,
            f32,
            *const u16,
            *mut *mut c_void,
        ) -> i32;
        let f_create: CreateFmtFn =
            unsafe { std::mem::transmute(*vtbl(self.dwrite_factory.as_ptr()).add(15)) };
        let mut fmt_raw = ptr::null_mut();
        if unsafe {
            f_create(
                self.dwrite_factory.as_ptr(),
                wide_face.as_ptr(),
                font_collection,
                dw_weight,
                dw_style,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                locale.as_ptr(),
                &mut fmt_raw,
            )
        } != 0
            || fmt_raw.is_null()
        {
            return None;
        }
        let fmt = ComObj(fmt_raw);

        // Configure alignment, wrapping, and ellipsis trimming
        let ta = match h_align {
            Align::Near => DWRITE_TEXT_ALIGNMENT_LEADING,
            Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            Align::Far => DWRITE_TEXT_ALIGNMENT_TRAILING,
        };
        let pa = match v_align {
            Align::Near => DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            Align::Center => DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            Align::Far => DWRITE_PARAGRAPH_ALIGNMENT_FAR,
        };
        let ww = if wrap {
            DWRITE_WORD_WRAPPING_WRAP
        } else {
            DWRITE_WORD_WRAPPING_NO_WRAP
        };

        type SetU32Fn = unsafe extern "system" fn(*mut c_void, u32) -> i32;
        unsafe {
            let f_ta: SetU32Fn = std::mem::transmute(*vtbl(fmt.as_ptr()).add(3));
            let f_pa: SetU32Fn = std::mem::transmute(*vtbl(fmt.as_ptr()).add(4));
            let f_ww: SetU32Fn = std::mem::transmute(*vtbl(fmt.as_ptr()).add(5));
            let _ = f_ta(fmt.as_ptr(), ta);
            let _ = f_pa(fmt.as_ptr(), pa);
            let _ = f_ww(fmt.as_ptr(), ww);
        }

        // [20] IDWriteFactory::CreateEllipsisTrimmingSign + [9] IDWriteTextFormat::SetTrimming
        type CreateEllipsisFn =
            unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> i32;
        let f_ell: CreateEllipsisFn =
            unsafe { std::mem::transmute(*vtbl(self.dwrite_factory.as_ptr()).add(20)) };
        let mut sign_raw = ptr::null_mut();
        let trimming_sign = if unsafe { f_ell(self.dwrite_factory.as_ptr(), fmt.as_ptr(), &mut sign_raw) }
            == 0
            && !sign_raw.is_null()
        {
            let sign = ComObj(sign_raw);
            let trim = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                delimiter: 0,
                delimiterCount: 0,
            };
            type SetTrimFn =
                unsafe extern "system" fn(*mut c_void, *const DWRITE_TRIMMING, *mut c_void) -> i32;
            let f_trim: SetTrimFn = unsafe { std::mem::transmute(*vtbl(fmt.as_ptr()).add(9)) };
            let _ = unsafe { f_trim(fmt.as_ptr(), &trim, sign.as_ptr()) };
            Some(sign)
        } else {
            None
        };

        if self.text_formats.len() >= 64 {
            if let Some(oldest) = self.format_order.pop_front() {
                self.text_formats.remove(&oldest);
            }
        }
        let ptr = fmt.as_ptr();
        self.text_formats.insert(
            key.clone(),
            CachedTextFormat {
                format: fmt,
                _trimming_sign: trimming_sign,
            },
        );
        self.format_order.push_back(key);
        Some(ptr)
    }

    /// Begin a Direct2D drawing frame bound to a `LayeredSurface`.
    pub fn begin_frame<'a>(&'a mut self, surface: &mut LayeredSurface) -> Option<D2dFrame<'a>> {
        if !self.ensure_target() {
            return None;
        }
        let rc = RECT {
            left: 0,
            top: 0,
            right: surface.width.max(1),
            bottom: surface.height.max(1),
        };
        if unsafe { d2d_dc_rt_bind_dc(self.dc_rt.as_ptr(), surface.hdc, &rc) } != 0 {
            self.needs_recreate = true;
            if !self.ensure_target() {
                return None;
            }
            if unsafe { d2d_dc_rt_bind_dc(self.dc_rt.as_ptr(), surface.hdc, &rc) } != 0 {
                return None;
            }
        }
        unsafe {
            d2d_rt_begin_draw(self.dc_rt.as_ptr());
            d2d_rt_set_transform(self.dc_rt.as_ptr(), &D2D1_MATRIX_3X2_F::IDENTITY);
            d2d_rt_clear(self.dc_rt.as_ptr(), &D2D1_COLOR_F::TRANSPARENT);
        }
        Some(D2dFrame {
            engine: self,
            width: surface.width as f32,
            height: surface.height as f32,
        })
    }
}

impl Drop for D2dEngine {
    fn drop(&mut self) {
        self.text_formats.clear();
        self.cover_bmp = None;
        self.backdrop_bmp = None;
        self.thumb_bmps.clear();
        self.custom_fonts = None;
        if let Some(loader) = self.mem_loader.take() {
            // [14] IDWriteFactory::UnregisterFontFileLoader
            type UnregFn = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
            let f_unreg: UnregFn =
                unsafe { std::mem::transmute(*vtbl(self.dwrite_factory.as_ptr()).add(14)) };
            let _ = unsafe { f_unreg(self.dwrite_factory.as_ptr(), loader.as_ptr()) };
        }
    }
}

/// Active Direct2D drawing frame bound to a `LayeredSurface`. Ends draw cleanly on `Drop`.
pub struct D2dFrame<'a> {
    pub engine: &'a mut D2dEngine,
    pub width: f32,
    pub height: f32,
}

impl<'a> Drop for D2dFrame<'a> {
    fn drop(&mut self) {
        let hr = unsafe { d2d_rt_end_draw(self.engine.dc_rt.as_ptr()) };
        if hr == D2DERR_RECREATE_TARGET {
            self.engine.needs_recreate = true;
        }
    }
}

impl<'a> D2dFrame<'a> {
    #[inline]
    fn set_solid(&self, color: Color) -> *mut c_void {
        let c = D2D1_COLOR_F::from_color(color);
        unsafe { d2d_solid_brush_set_color(self.engine.solid_brush.as_ptr(), &c) };
        self.engine.solid_brush.as_ptr()
    }

    #[inline]
    fn stroke_ptr(&self, round_cap: bool) -> *mut c_void {
        if round_cap {
            self.engine
                .round_stroke
                .as_ref()
                .map(|s| s.as_ptr())
                .unwrap_or(ptr::null_mut())
        } else {
            self.engine
                .flat_stroke
                .as_ref()
                .map(|s| s.as_ptr())
                .unwrap_or(ptr::null_mut())
        }
    }

    pub fn fill_rect(&self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        if w <= 0.0 || h <= 0.0 || color.alpha() == 0 {
            return;
        }
        let rect = D2D1_RECT_F {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        let brush = self.set_solid(color);
        type FnTy = unsafe extern "system" fn(*mut c_void, *const D2D1_RECT_F, *mut c_void);
        let f: FnTy = unsafe { std::mem::transmute(*vtbl(self.engine.dc_rt.as_ptr()).add(17)) };
        unsafe { f(self.engine.dc_rt.as_ptr(), &rect, brush) };
    }

    pub fn draw_rect(&self, x: f32, y: f32, w: f32, h: f32, color: Color, stroke_w: f32) {
        if w <= 0.0 || h <= 0.0 || stroke_w <= 0.0 || color.alpha() == 0 {
            return;
        }
        let rect = D2D1_RECT_F {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        let brush = self.set_solid(color);
        type FnTy = unsafe extern "system" fn(
            *mut c_void,
            *const D2D1_RECT_F,
            *mut c_void,
            f32,
            *mut c_void,
        );
        let f: FnTy = unsafe { std::mem::transmute(*vtbl(self.engine.dc_rt.as_ptr()).add(16)) };
        unsafe { f(self.engine.dc_rt.as_ptr(), &rect, brush, stroke_w, self.stroke_ptr(false)) };
    }

    pub fn fill_rounded_rect(&self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
        if w <= 0.0 || h <= 0.0 || color.alpha() == 0 {
            return;
        }
        if radius <= 0.5 {
            self.fill_rect(x, y, w, h, color);
            return;
        }
        let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D1_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: r,
            radiusY: r,
        };
        let brush = self.set_solid(color);
        type FnTy = unsafe extern "system" fn(*mut c_void, *const D2D1_ROUNDED_RECT, *mut c_void);
        let f: FnTy = unsafe { std::mem::transmute(*vtbl(self.engine.dc_rt.as_ptr()).add(19)) };
        unsafe { f(self.engine.dc_rt.as_ptr(), &rr, brush) };
    }

    pub fn draw_rounded_rect(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        color: Color,
        stroke_w: f32,
    ) {
        if w <= 0.0 || h <= 0.0 || stroke_w <= 0.0 || color.alpha() == 0 {
            return;
        }
        if radius <= 0.5 {
            self.draw_rect(x, y, w, h, color, stroke_w);
            return;
        }
        let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D1_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: r,
            radiusY: r,
        };
        let brush = self.set_solid(color);
        type FnTy = unsafe extern "system" fn(
            *mut c_void,
            *const D2D1_ROUNDED_RECT,
            *mut c_void,
            f32,
            *mut c_void,
        );
        let f: FnTy = unsafe { std::mem::transmute(*vtbl(self.engine.dc_rt.as_ptr()).add(18)) };
        unsafe { f(self.engine.dc_rt.as_ptr(), &rr, brush, stroke_w, self.stroke_ptr(false)) };
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_rounded_box(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        fill: Color,
        stroke: Color,
        stroke_w: f32,
    ) {
        if fill.alpha() > 0 {
            self.fill_rounded_rect(x, y, w, h, radius, fill);
        }
        if stroke_w > 0.0 && stroke.alpha() > 0 {
            self.draw_rounded_rect(x, y, w, h, radius, stroke, stroke_w);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn fill_rounded_rect_gradient(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        p0: D2D1_POINT_2F,
        p1: D2D1_POINT_2F,
        c0: Color,
        c1: Color,
    ) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: D2D1_COLOR_F::from_color(c0),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: D2D1_COLOR_F::from_color(c1),
            },
        ];
        let Some(brush) =
            (unsafe { d2d_rt_create_linear_gradient_brush(self.engine.dc_rt.as_ptr(), p0, p1, &stops) })
        else {
            return;
        };
        let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D1_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: r,
            radiusY: r,
        };
        type FnTy = unsafe extern "system" fn(*mut c_void, *const D2D1_ROUNDED_RECT, *mut c_void);
        let f: FnTy = unsafe { std::mem::transmute(*vtbl(self.engine.dc_rt.as_ptr()).add(19)) };
        unsafe { f(self.engine.dc_rt.as_ptr(), &rr, brush.as_ptr()) };
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_rounded_rect_gradient(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        p0: D2D1_POINT_2F,
        p1: D2D1_POINT_2F,
        c0: Color,
        c1: Color,
        stroke_w: f32,
    ) {
        if w <= 0.0 || h <= 0.0 || stroke_w <= 0.0 {
            return;
        }
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: D2D1_COLOR_F::from_color(c0),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: D2D1_COLOR_F::from_color(c1),
            },
        ];
        let Some(brush) =
            (unsafe { d2d_rt_create_linear_gradient_brush(self.engine.dc_rt.as_ptr(), p0, p1, &stops) })
        else {
            return;
        };
        let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D1_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: r,
            radiusY: r,
        };
        type FnTy = unsafe extern "system" fn(
            *mut c_void,
            *const D2D1_ROUNDED_RECT,
            *mut c_void,
            f32,
            *mut c_void,
        );
        let f: FnTy = unsafe { std::mem::transmute(*vtbl(self.engine.dc_rt.as_ptr()).add(18)) };
        unsafe { f(self.engine.dc_rt.as_ptr(), &rr, brush.as_ptr(), stroke_w, self.stroke_ptr(false)) };
    }

    pub fn fill_ellipse(&self, cx: f32, cy: f32, rx: f32, ry: f32, color: Color) {
        if rx <= 0.0 || ry <= 0.0 || color.alpha() == 0 {
            return;
        }
        let el = D2D1_ELLIPSE {
            point: D2D1_POINT_2F { x: cx, y: cy },
            radiusX: rx,
            radiusY: ry,
        };
        let brush = self.set_solid(color);
        type FnTy = unsafe extern "system" fn(*mut c_void, *const D2D1_ELLIPSE, *mut c_void);
        let f: FnTy = unsafe { std::mem::transmute(*vtbl(self.engine.dc_rt.as_ptr()).add(21)) };
        unsafe { f(self.engine.dc_rt.as_ptr(), &el, brush) };
    }

    pub fn draw_ellipse(&self, cx: f32, cy: f32, rx: f32, ry: f32, color: Color, stroke_w: f32) {
        if rx <= 0.0 || ry <= 0.0 || stroke_w <= 0.0 || color.alpha() == 0 {
            return;
        }
        let el = D2D1_ELLIPSE {
            point: D2D1_POINT_2F { x: cx, y: cy },
            radiusX: rx,
            radiusY: ry,
        };
        let brush = self.set_solid(color);
        type FnTy = unsafe extern "system" fn(
            *mut c_void,
            *const D2D1_ELLIPSE,
            *mut c_void,
            f32,
            *mut c_void,
        );
        let f: FnTy = unsafe { std::mem::transmute(*vtbl(self.engine.dc_rt.as_ptr()).add(20)) };
        unsafe { f(self.engine.dc_rt.as_ptr(), &el, brush, stroke_w, self.stroke_ptr(true)) };
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_line(
        &self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        color: Color,
        stroke_w: f32,
        round_cap: bool,
    ) {
        if stroke_w <= 0.0 || color.alpha() == 0 {
            return;
        }
        let brush = self.set_solid(color);
        type FnTy = unsafe extern "system" fn(
            *mut c_void,
            D2D1_POINT_2F,
            D2D1_POINT_2F,
            *mut c_void,
            f32,
            *mut c_void,
        );
        let f: FnTy = unsafe { std::mem::transmute(*vtbl(self.engine.dc_rt.as_ptr()).add(15)) };
        unsafe {
            f(
                self.engine.dc_rt.as_ptr(),
                D2D1_POINT_2F { x: x0, y: y0 },
                D2D1_POINT_2F { x: x1, y: y1 },
                brush,
                stroke_w,
                self.stroke_ptr(round_cap),
            );
        }
    }

    pub fn draw_polyline(
        &self,
        pts: &[D2D1_POINT_2F],
        color: Color,
        stroke_w: f32,
        round_cap: bool,
    ) {
        if pts.len() < 2 || stroke_w <= 0.0 || color.alpha() == 0 {
            return;
        }
        let Some(path) = (unsafe { d2d_factory_create_path_geometry(self.engine.d2d_factory.as_ptr()) })
        else {
            return;
        };
        let Some(sink) = (unsafe { d2d_path_open(path.as_ptr()) }) else {
            return;
        };
        unsafe {
            d2d_sink_begin_figure(sink.as_ptr(), pts[0], D2D1_FIGURE_BEGIN_HOLLOW);
            d2d_sink_add_lines(sink.as_ptr(), &pts[1..]);
            d2d_sink_end_figure(sink.as_ptr(), D2D1_FIGURE_END_OPEN);
            let _ = d2d_sink_close(sink.as_ptr());
        }
        let brush = self.set_solid(color);
        type DrawGeoFn = unsafe extern "system" fn(
            *mut c_void,
            *mut c_void,
            *mut c_void,
            f32,
            *mut c_void,
        );
        let f: DrawGeoFn = unsafe { std::mem::transmute(*vtbl(self.engine.dc_rt.as_ptr()).add(22)) };
        unsafe { f(self.engine.dc_rt.as_ptr(), path.as_ptr(), brush, stroke_w, self.stroke_ptr(round_cap)) };
    }

    pub fn fill_polygon(&self, pts: &[D2D1_POINT_2F], color: Color) {
        if pts.len() < 3 || color.alpha() == 0 {
            return;
        }
        let Some(path) = (unsafe { d2d_factory_create_path_geometry(self.engine.d2d_factory.as_ptr()) })
        else {
            return;
        };
        let Some(sink) = (unsafe { d2d_path_open(path.as_ptr()) }) else {
            return;
        };
        unsafe {
            d2d_sink_set_fill_mode(sink.as_ptr(), D2D1_FILL_MODE_ALTERNATE);
            d2d_sink_begin_figure(sink.as_ptr(), pts[0], D2D1_FIGURE_BEGIN_FILLED);
            d2d_sink_add_lines(sink.as_ptr(), &pts[1..]);
            d2d_sink_end_figure(sink.as_ptr(), D2D1_FIGURE_END_CLOSED);
            let _ = d2d_sink_close(sink.as_ptr());
        }
        let brush = self.set_solid(color);
        type FillGeoFn =
            unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void);
        let f: FillGeoFn = unsafe { std::mem::transmute(*vtbl(self.engine.dc_rt.as_ptr()).add(23)) };
        unsafe { f(self.engine.dc_rt.as_ptr(), path.as_ptr(), brush, ptr::null_mut()) };
    }

    pub fn fill_polygon_gradient(
        &self,
        pts: &[D2D1_POINT_2F],
        p0: D2D1_POINT_2F,
        p1: D2D1_POINT_2F,
        c0: Color,
        c1: Color,
    ) {
        if pts.len() < 3 {
            return;
        }
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: D2D1_COLOR_F::from_color(c0),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: D2D1_COLOR_F::from_color(c1),
            },
        ];
        let Some(brush) =
            (unsafe { d2d_rt_create_linear_gradient_brush(self.engine.dc_rt.as_ptr(), p0, p1, &stops) })
        else {
            return;
        };
        let Some(path) = (unsafe { d2d_factory_create_path_geometry(self.engine.d2d_factory.as_ptr()) })
        else {
            return;
        };
        let Some(sink) = (unsafe { d2d_path_open(path.as_ptr()) }) else {
            return;
        };
        unsafe {
            d2d_sink_set_fill_mode(sink.as_ptr(), D2D1_FILL_MODE_ALTERNATE);
            d2d_sink_begin_figure(sink.as_ptr(), pts[0], D2D1_FIGURE_BEGIN_FILLED);
            d2d_sink_add_lines(sink.as_ptr(), &pts[1..]);
            d2d_sink_end_figure(sink.as_ptr(), D2D1_FIGURE_END_CLOSED);
            let _ = d2d_sink_close(sink.as_ptr());
        }
        type FillGeoFn =
            unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void);
        let f: FillGeoFn = unsafe { std::mem::transmute(*vtbl(self.engine.dc_rt.as_ptr()).add(23)) };
        unsafe { f(self.engine.dc_rt.as_ptr(), path.as_ptr(), brush.as_ptr(), ptr::null_mut()) };
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_arc(
        &self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        start_deg: f32,
        sweep_deg: f32,
        color: Color,
        stroke_w: f32,
        round_cap: bool,
    ) {
        if rx <= 0.5 || ry <= 0.5 || stroke_w <= 0.0 || color.alpha() == 0 || sweep_deg.abs() < 0.1 {
            return;
        }
        if sweep_deg.abs() >= 359.5 {
            self.draw_ellipse(cx, cy, rx, ry, color, stroke_w);
            return;
        }
        let start_rad = start_deg.to_radians();
        let end_rad = (start_deg + sweep_deg).to_radians();
        let p0 = D2D1_POINT_2F {
            x: cx + rx * start_rad.cos(),
            y: cy + ry * start_rad.sin(),
        };
        let p1 = D2D1_POINT_2F {
            x: cx + rx * end_rad.cos(),
            y: cy + ry * end_rad.sin(),
        };
        let arc = D2D1_ARC_SEGMENT {
            point: p1,
            size: D2D1_SIZE_F {
                width: rx,
                height: ry,
            },
            rotationAngle: 0.0,
            sweepDirection: if sweep_deg >= 0.0 {
                D2D1_SWEEP_DIRECTION_CLOCKWISE
            } else {
                D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
            },
            arcSize: if sweep_deg.abs() > 180.0 {
                D2D1_ARC_SIZE_LARGE
            } else {
                D2D1_ARC_SIZE_SMALL
            },
        };
        let Some(path) = (unsafe { d2d_factory_create_path_geometry(self.engine.d2d_factory.as_ptr()) })
        else {
            return;
        };
        let Some(sink) = (unsafe { d2d_path_open(path.as_ptr()) }) else {
            return;
        };
        unsafe {
            d2d_sink_begin_figure(sink.as_ptr(), p0, D2D1_FIGURE_BEGIN_HOLLOW);
            d2d_sink_add_arc(sink.as_ptr(), &arc);
            d2d_sink_end_figure(sink.as_ptr(), D2D1_FIGURE_END_OPEN);
            let _ = d2d_sink_close(sink.as_ptr());
        }
        let brush = self.set_solid(color);
        type DrawGeoFn = unsafe extern "system" fn(
            *mut c_void,
            *mut c_void,
            *mut c_void,
            f32,
            *mut c_void,
        );
        let f: DrawGeoFn = unsafe { std::mem::transmute(*vtbl(self.engine.dc_rt.as_ptr()).add(22)) };
        unsafe { f(self.engine.dc_rt.as_ptr(), path.as_ptr(), brush, stroke_w, self.stroke_ptr(round_cap)) };
    }

    pub fn push_clip_rect(&self, x: f32, y: f32, w: f32, h: f32) {
        let rc = D2D1_RECT_F {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        type FnTy = unsafe extern "system" fn(*mut c_void, *const D2D1_RECT_F, u32);
        let f: FnTy = unsafe { std::mem::transmute(*vtbl(self.engine.dc_rt.as_ptr()).add(45)) };
        unsafe { f(self.engine.dc_rt.as_ptr(), &rc, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
    }

    pub fn pop_clip_rect(&self) {
        type FnTy = unsafe extern "system" fn(*mut c_void);
        let f: FnTy = unsafe { std::mem::transmute(*vtbl(self.engine.dc_rt.as_ptr()).add(46)) };
        unsafe { f(self.engine.dc_rt.as_ptr()) };
    }

    /// Push a smooth antialiased rounded-rectangle clip layer. Must be paired with `pop_layer()`.
    /// Returns `true` if the layer was pushed.
    pub fn push_rounded_clip(&self, x: f32, y: f32, w: f32, h: f32, radius: f32) -> bool {
        let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D1_RECT_F {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            radiusX: r,
            radiusY: r,
        };
        let Some(geo) =
            (unsafe { d2d_factory_create_rounded_rect_geometry(self.engine.d2d_factory.as_ptr(), &rr) })
        else {
            return false;
        };
        let params = D2D1_LAYER_PARAMETERS {
            contentBounds: rr.rect,
            geometricMask: geo.as_ptr(),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: D2D1_MATRIX_3X2_F::IDENTITY,
            opacity: 1.0,
            opacityBrush: ptr::null_mut(),
            layerOptions: D2D1_LAYER_OPTIONS_NONE,
        };
        type PushFn =
            unsafe extern "system" fn(*mut c_void, *const D2D1_LAYER_PARAMETERS, *mut c_void);
        let f: PushFn = unsafe { std::mem::transmute(*vtbl(self.engine.dc_rt.as_ptr()).add(40)) };
        unsafe { f(self.engine.dc_rt.as_ptr(), &params, ptr::null_mut()) };
        // Direct2D retains geometricMask until PopLayer (AddRef'd internally).
        true
    }

    pub fn pop_layer(&self) {
        type PopFn = unsafe extern "system" fn(*mut c_void);
        let f: PopFn = unsafe { std::mem::transmute(*vtbl(self.engine.dc_rt.as_ptr()).add(41)) };
        unsafe { f(self.engine.dc_rt.as_ptr()) };
    }

    /// Draw a Direct2D bitmap with aspect-ratio-preserving center-crop (`object-fit: cover`)
    /// so album covers & thumbnails NEVER stretch regardless of container aspect ratio.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_bitmap_cover(
        &self,
        bmp: *mut c_void,
        dst_x: f32,
        dst_y: f32,
        dst_w: f32,
        dst_h: f32,
        bmp_w: u32,
        bmp_h: u32,
        opacity: f32,
    ) {
        if bmp.is_null() || dst_w <= 0.0 || dst_h <= 0.0 || bmp_w == 0 || bmp_h == 0 {
            return;
        }
        let sw = bmp_w as f32;
        let sh = bmp_h as f32;
        let src_aspect = sw / sh;
        let dst_aspect = dst_w / dst_h;
        let (sx, sy, cw, ch) = if src_aspect > dst_aspect {
            let crop_w = sh * dst_aspect;
            ((sw - crop_w) * 0.5, 0.0, crop_w, sh)
        } else {
            let crop_h = sw / dst_aspect;
            (0.0, (sh - crop_h) * 0.5, sw, crop_h)
        };
        self.draw_bitmap_region(bmp, dst_x, dst_y, dst_w, dst_h, sx, sy, cw, ch, opacity);
    }

    /// Draw a specific source sub-rectangle of a Direct2D bitmap into a destination rectangle.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_bitmap_region(
        &self,
        bmp: *mut c_void,
        dst_x: f32,
        dst_y: f32,
        dst_w: f32,
        dst_h: f32,
        src_x: f32,
        src_y: f32,
        src_w: f32,
        src_h: f32,
        opacity: f32,
    ) {
        if bmp.is_null() || dst_w <= 0.0 || dst_h <= 0.0 || src_w <= 0.0 || src_h <= 0.0 {
            return;
        }
        let dst = D2D1_RECT_F {
            left: dst_x,
            top: dst_y,
            right: dst_x + dst_w,
            bottom: dst_y + dst_h,
        };
        let src = D2D1_RECT_F {
            left: src_x,
            top: src_y,
            right: src_x + src_w,
            bottom: src_y + src_h,
        };
        type DrawBmpFn = unsafe extern "system" fn(
            *mut c_void,
            *mut c_void,
            *const D2D1_RECT_F,
            f32,
            u32,
            *const D2D1_RECT_F,
        );
        let f: DrawBmpFn = unsafe { std::mem::transmute(*vtbl(self.engine.dc_rt.as_ptr()).add(26)) };
        unsafe {
            f(
                self.engine.dc_rt.as_ptr(),
                bmp,
                &dst,
                opacity.clamp(0.0, 1.0),
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                &src,
            );
        }
    }

    /// Draw crisp DirectWrite text using `IDWriteTextLayout1` with optical letter-spacing,
    /// pair kerning, ellipsis trimming, grayscale AA, and color emoji support.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        face: &str,
        px_size: f32,
        weight: FontWeight,
        color: Color,
        h_align: Align,
        v_align: Align,
        letter_spacing_px: f32,
        wrap: bool,
    ) {
        if text.is_empty() || w <= 0.5 || h <= 0.5 || color.alpha() == 0 {
            return;
        }
        let Some(fmt) = self
            .engine
            .get_text_format(face, px_size, weight, h_align, v_align, wrap)
        else {
            return;
        };
        let utf16: Vec<u16> = text.encode_utf16().collect();
        if utf16.is_empty() {
            return;
        }

        // [18] IDWriteFactory::CreateTextLayout
        type CreateLayoutFn = unsafe extern "system" fn(
            *mut c_void,
            *const u16,
            u32,
            *mut c_void,
            f32,
            f32,
            *mut *mut c_void,
        ) -> i32;
        let f_layout: CreateLayoutFn =
            unsafe { std::mem::transmute(*vtbl(self.engine.dwrite_factory.as_ptr()).add(18)) };
        let mut layout_raw = ptr::null_mut();
        if unsafe {
            f_layout(
                self.engine.dwrite_factory.as_ptr(),
                utf16.as_ptr(),
                utf16.len() as u32,
                fmt,
                w,
                h,
                &mut layout_raw,
            )
        } != 0
            || layout_raw.is_null()
        {
            return;
        }
        let layout = ComObj(layout_raw);

        // Apply Figma-matched character spacing & pair kerning via IDWriteTextLayout1
        if let Some(layout1) =
            unsafe { com_query_interface(layout.as_ptr(), &IID_IDWRITE_TEXT_LAYOUT1) }
        {
            let range = DWRITE_TEXT_RANGE {
                startPosition: 0,
                length: utf16.len() as u32,
            };
            // [67] SetPairKerning
            type KerningFn = unsafe extern "system" fn(*mut c_void, BOOL, DWRITE_TEXT_RANGE) -> i32;
            let f_kern: KerningFn =
                unsafe { std::mem::transmute(*vtbl(layout1.as_ptr()).add(67)) };
            let _ = unsafe { f_kern(layout1.as_ptr(), TRUE, range) };

            if letter_spacing_px.abs() > 0.01 {
                // [69] SetCharacterSpacing(leading, trailing, minAdvance, range)
                type SpacingFn =
                    unsafe extern "system" fn(*mut c_void, f32, f32, f32, DWRITE_TEXT_RANGE) -> i32;
                let f_sp: SpacingFn =
                    unsafe { std::mem::transmute(*vtbl(layout1.as_ptr()).add(69)) };
                let _ = unsafe { f_sp(layout1.as_ptr(), 0.0, letter_spacing_px, 0.0, range) };
            }
        }

        let brush = self.set_solid(color);
        // [28] ID2D1RenderTarget::DrawTextLayout
        type DrawLayoutFn =
            unsafe extern "system" fn(*mut c_void, D2D1_POINT_2F, *mut c_void, *mut c_void, u32);
        let f_draw: DrawLayoutFn =
            unsafe { std::mem::transmute(*vtbl(self.engine.dc_rt.as_ptr()).add(28)) };
        unsafe {
            f_draw(
                self.engine.dc_rt.as_ptr(),
                D2D1_POINT_2F { x, y },
                layout.as_ptr(),
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
        }
    }
}

/// Blurred wallpaper backdrop sampled by Direct2D behind translucent Frosted Glass widgets.
#[derive(Clone)]
pub struct GlassBackdrop {
    pub hash: u64,
    pub image: Arc<ThumbImage>,
    pub monitor_rect: RECT,
}

impl GlassBackdrop {
    pub fn from_image(tag: &str, raw: &ThumbImage, monitor_rect: RECT) -> Self {
        let blurred = blur_thumb_for_glass(raw, 6);
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in tag.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01B3);
        }
        for &b in blurred.pbgra.iter().step_by(97) {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01B3);
        }
        Self {
            hash: h,
            image: Arc::new(blurred),
            monitor_rect,
        }
    }
}

/// Load & downscale the user's static Windows desktop wallpaper (`SPI_GETDESKWALLPAPER`) to a
/// compact `240×135` BGRA image for Frosted Glass refraction when FastMeter's live wallpaper is off.
pub fn load_windows_desktop_wallpaper_thumb(target_w: i32, target_h: i32) -> Option<ThumbImage> {
    let mut path_buf = vec![0u16; 520];
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            path_buf.len() as UINT,
            path_buf.as_mut_ptr() as *mut c_void,
            0,
        )
    };
    if ok == 0 {
        return None;
    }
    let len = path_buf.iter().position(|&c| c == 0).unwrap_or(0);
    if len == 0 {
        return None;
    }
    let mut src_raw = ptr::null_mut();
    if unsafe { GdipCreateBitmapFromFile(path_buf.as_ptr(), &mut src_raw) } != 0
        || src_raw.is_null()
    {
        return None;
    }
    struct ImgGuard(*mut c_void);
    impl Drop for ImgGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { GdipDisposeImage(self.0) };
            }
        }
    }
    struct GfxGuard(*mut c_void);
    impl Drop for GfxGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { GdipDeleteGraphics(self.0) };
            }
        }
    }
    let src = ImgGuard(src_raw);
    let mut sw = 0u32;
    let mut sh = 0u32;
    unsafe {
        GdipGetImageWidth(src.0, &mut sw);
        GdipGetImageHeight(src.0, &mut sh);
    }
    if sw == 0 || sh == 0 {
        return None;
    }
    let tw = target_w.max(16);
    let th = target_h.max(16);
    let mut dst_raw = ptr::null_mut();
    if unsafe {
        GdipCreateBitmapFromScan0(
            tw,
            th,
            0,
            PIXEL_FORMAT_32BPP_PARGB,
            ptr::null_mut(),
            &mut dst_raw,
        )
    } != 0
        || dst_raw.is_null()
    {
        return None;
    }
    let dst = ImgGuard(dst_raw);
    {
        let mut gfx_raw = ptr::null_mut();
        if unsafe { GdipGetImageGraphicsContext(dst.0, &mut gfx_raw) } != 0 || gfx_raw.is_null() {
            return None;
        }
        let gfx = GfxGuard(gfx_raw);
        // Aspect-preserving center-crop to match Windows "Fill" wallpaper scaling
        let src_aspect = (sw as f32) / (sh as f32);
        let dst_aspect = (tw as f32) / (th as f32);
        let (sx, sy, cw, ch) = if src_aspect > dst_aspect {
            let crop_w = (sh as f32) * dst_aspect;
            (((sw as f32) - crop_w) * 0.5, 0.0, crop_w, sh as f32)
        } else {
            let crop_h = (sw as f32) / dst_aspect;
            (0.0, ((sh as f32) - crop_h) * 0.5, sw as f32, crop_h)
        };
        unsafe {
            GdipSetInterpolationMode(gfx.0, INTERPOLATION_HIGH_QUALITY_BICUBIC);
            GdipDrawImageRectRect(
                gfx.0,
                src.0,
                0.0,
                0.0,
                tw as f32,
                th as f32,
                sx,
                sy,
                cw,
                ch,
                UNIT_PIXEL,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
            );
        }
    }
    let lock_rect = GpRectI {
        X: 0,
        Y: 0,
        Width: tw,
        Height: th,
    };
    let mut bd: GpBitmapData = unsafe { std::mem::zeroed() };
    if unsafe {
        GdipBitmapLockBits(
            dst.0,
            &lock_rect,
            IMAGE_LOCK_MODE_READ,
            PIXEL_FORMAT_32BPP_PARGB,
            &mut bd,
        )
    } != 0
    {
        return None;
    }
    let mut pbgra = vec![0u8; (tw as usize) * (th as usize) * 4];
    for y in 0..(th as usize) {
        let src_row = unsafe {
            std::slice::from_raw_parts(
                (bd.Scan0 as *const u8).offset((y as isize) * (bd.Stride as isize)),
                (tw as usize) * 4,
            )
        };
        let dst_off = y * (tw as usize) * 4;
        pbgra[dst_off..dst_off + (tw as usize) * 4].copy_from_slice(src_row);
    }
    unsafe { GdipBitmapUnlockBits(dst.0, &mut bd) };
    Some(ThumbImage {
        width: tw as u32,
        height: th as u32,
        pbgra,
    })
}

/// Fast 3-pass separable box blur approximating a true Gaussian blur on a compact premultiplied
/// BGRA wallpaper backdrop (`~160×90`), powering real Frosted Glass refraction at `<0.1 ms` CPU.
pub fn blur_thumb_for_glass(src: &ThumbImage, radius: usize) -> ThumbImage {
    let w = src.width as usize;
    let h = src.height as usize;
    if w < 2 || h < 2 || src.pbgra.len() < w * h * 4 || radius == 0 {
        return src.clone();
    }
    let r = radius.min(w / 2).min(h / 2).max(1);
    let mut cur = src.pbgra.clone();
    let mut tmp = vec![0u8; w * h * 4];
    let window = (r * 2 + 1) as u32;

    for _ in 0..3 {
        // Horizontal pass
        for y in 0..h {
            let row = y * w;
            let mut sb = 0u32;
            let mut sg = 0u32;
            let mut sr = 0u32;
            for dx in -(r as isize)..=(r as isize) {
                let sx = dx.clamp(0, (w - 1) as isize) as usize;
                let idx = (row + sx) * 4;
                sb += cur[idx] as u32;
                sg += cur[idx + 1] as u32;
                sr += cur[idx + 2] as u32;
            }
            for x in 0..w {
                let dst = (row + x) * 4;
                tmp[dst] = (sb / window) as u8;
                tmp[dst + 1] = (sg / window) as u8;
                tmp[dst + 2] = (sr / window) as u8;
                tmp[dst + 3] = 255;

                let old_x = (x as isize - r as isize).clamp(0, (w - 1) as isize) as usize;
                let new_x = (x as isize + r as isize + 1).clamp(0, (w - 1) as isize) as usize;
                let oidx = (row + old_x) * 4;
                let nidx = (row + new_x) * 4;
                sb = sb + cur[nidx] as u32 - cur[oidx] as u32;
                sg = sg + cur[nidx + 1] as u32 - cur[oidx + 1] as u32;
                sr = sr + cur[nidx + 2] as u32 - cur[oidx + 2] as u32;
            }
        }
        // Vertical pass
        for x in 0..w {
            let mut sb = 0u32;
            let mut sg = 0u32;
            let mut sr = 0u32;
            for dy in -(r as isize)..=(r as isize) {
                let sy = dy.clamp(0, (h - 1) as isize) as usize;
                let idx = (sy * w + x) * 4;
                sb += tmp[idx] as u32;
                sg += tmp[idx + 1] as u32;
                sr += tmp[idx + 2] as u32;
            }
            for y in 0..h {
                let dst = (y * w + x) * 4;
                cur[dst] = (sb / window) as u8;
                cur[dst + 1] = (sg / window) as u8;
                cur[dst + 2] = (sr / window) as u8;
                cur[dst + 3] = 255;

                let old_y = (y as isize - r as isize).clamp(0, (h - 1) as isize) as usize;
                let new_y = (y as isize + r as isize + 1).clamp(0, (h - 1) as isize) as usize;
                let oidx = (old_y * w + x) * 4;
                let nidx = (new_y * w + x) * 4;
                sb = sb + tmp[nidx] as u32 - tmp[oidx] as u32;
                sg = sg + tmp[nidx + 1] as u32 - tmp[oidx + 1] as u32;
                sr = sr + tmp[nidx + 2] as u32 - tmp[oidx + 2] as u32;
            }
        }
    }

    ThumbImage {
        width: src.width,
        height: src.height,
        pbgra: cur,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn d2d_engine_initializes_loads_bundled_fonts_and_draws() {
        let mut eng = D2dEngine::new().expect("Direct2D + DirectWrite engine must initialize");
        assert!(
            eng.has_custom_fonts(),
            "bundled SIL OFL fonts should load via IDWriteFactory5 in-memory loader"
        );
        let mut surface = LayeredSurface::new(280, 116).expect("surface");
        {
            let mut frame = eng.begin_frame(&mut surface).expect("begin_frame");
            frame.fill_rounded_rect(
                1.0,
                1.0,
                278.0,
                114.0,
                20.0,
                Color::from_rgba(24, 28, 42, 230),
            );
            frame.draw_rounded_rect(
                1.0,
                1.0,
                278.0,
                114.0,
                20.0,
                Color::from_rgba(255, 255, 255, 90),
                1.0,
            );
            frame.draw_arc(
                220.0,
                58.0,
                24.0,
                24.0,
                -90.0,
                270.0,
                Color::from_rgba(56, 189, 248, 255),
                4.0,
                true,
            );
            frame.draw_text(
                "10:24",
                18.0,
                12.0,
                160.0,
                50.0,
                "Outfit",
                44.0,
                FontWeight::Bold,
                Color::from_rgba(255, 255, 255, 255),
                Align::Near,
                Align::Center,
                -0.6,
                false,
            );
        }
        let px = surface.copy_pbgra();
        assert!(
            px.as_chunks::<4>().0.iter().any(|p| p[3] > 200),
            "Direct2D frame should paint visible premultiplied BGRA pixels"
        );
    }

    #[test]
    fn blur_thumb_for_glass_preserves_size_and_smooths_edges() {
        let mut pbgra = vec![0u8; 32 * 18 * 4];
        for y in 0..18 {
            for x in 0..32 {
                let i = (y * 32 + x) * 4;
                if x < 16 {
                    pbgra[i] = 240;
                    pbgra[i + 1] = 80;
                    pbgra[i + 2] = 60;
                } else {
                    pbgra[i] = 40;
                    pbgra[i + 1] = 180;
                    pbgra[i + 2] = 240;
                }
                pbgra[i + 3] = 255;
            }
        }
        let src = ThumbImage {
            width: 32,
            height: 18,
            pbgra,
        };
        let blurred = blur_thumb_for_glass(&src, 3);
        assert_eq!(blurred.width, 32);
        assert_eq!(blurred.height, 18);
        // Boundary pixel should blend smoothly between left & right colors
        let mid = (9 * 32 + 16) * 4;
        assert!(blurred.pbgra[mid] > 70 && blurred.pbgra[mid] < 210);
        assert!(blurred.pbgra[mid + 2] > 90 && blurred.pbgra[mid + 2] < 210);
    }
}
