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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidgetCategory {
    All,
    Clock,
    Media,
    System,
    Devices,
}

impl WidgetCategory {
    pub fn skin_name(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Clock => Some("Clock"),
            Self::Media => Some("Media"),
            Self::System => Some("System"),
            Self::Devices => Some("Devices"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidgetSize {
    Small,
    Medium,
    Large,
    ExtraLarge,
}

impl WidgetSize {
    pub const ALL: [WidgetSize; 4] = [
        Self::Small,
        Self::Medium,
        Self::Large,
        Self::ExtraLarge,
    ];

    pub fn from_code(s: &str) -> Option<Self> {
        match s.trim().to_ascii_uppercase().as_str() {
            "S" | "SMALL" => Some(Self::Small),
            "M" | "MEDIUM" => Some(Self::Medium),
            "L" | "LARGE" => Some(Self::Large),
            "XL" | "EXTRALARGE" | "EXTRA_LARGE" => Some(Self::ExtraLarge),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Small => "S",
            Self::Medium => "M",
            Self::Large => "L",
            Self::ExtraLarge => "XL",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyleTag {
    All,
    Zen,
    Glass,
    Cozy,
    Noir,
    Space,
    Cyber,
    Work,
}

impl StyleTag {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Zen => "Zen",
            Self::Glass => "Glass",
            Self::Cozy => "Cozy",
            Self::Noir => "Noir",
            Self::Space => "Space",
            Self::Cyber => "Cyber",
            Self::Work => "Work",
        }
    }
}

#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
pub struct WidgetVariant {
    pub id: &'static str,
    pub category: WidgetCategory,
    pub tag: StyleTag,
    pub look_id: &'static str,
    pub name: &'static str,
    pub subtitle: &'static str,
    pub preview_bg: Color,
    pub preview_border: Color,
    pub preview_accent: Color,
}

/// Mix-and-match gallery of individual widget variants across categories and style tags.
pub const WIDGET_VARIANTS: &[WidgetVariant] = &[
    // --- CLOCKS ---
    WidgetVariant {
        id: "clock-zen",
        category: WidgetCategory::Clock,
        tag: StyleTag::Zen,
        look_id: "zen-minimal",
        name: "Zen Editorial",
        subtitle: "Borderless 50pt Outfit • Time + Date",
        preview_bg: Color::from_rgba(235, 230, 220, 255),
        preview_border: Color::from_rgba(145, 136, 124, 140),
        preview_accent: Color::from_rgba(38, 36, 34, 255),
    },
    WidgetVariant {
        id: "clock-glass",
        category: WidgetCategory::Clock,
        tag: StyleTag::Glass,
        look_id: "frosted-glass",
        name: "Frosted Glass",
        subtitle: "Translucent iOS card • Plus Jakarta",
        preview_bg: Color::from_rgba(99, 102, 241, 180),
        preview_border: Color::from_rgba(255, 255, 255, 180),
        preview_accent: Color::from_rgba(125, 211, 252, 255),
    },
    WidgetVariant {
        id: "clock-cozy",
        category: WidgetCategory::Clock,
        tag: StyleTag::Cozy,
        look_id: "cozy-lofi",
        name: "Cozy Cream",
        subtitle: "Warm parchment + battery • Figtree",
        preview_bg: Color::from_rgba(252, 243, 225, 255),
        preview_border: Color::from_rgba(180, 130, 85, 180),
        preview_accent: Color::from_rgba(194, 95, 46, 255),
    },
    WidgetVariant {
        id: "clock-noir",
        category: WidgetCategory::Clock,
        tag: StyleTag::Noir,
        look_id: "stealth-noir",
        name: "Stealth Mono",
        subtitle: "Borderless mono • JetBrains Mono",
        preview_bg: Color::from_rgba(16, 18, 22, 255),
        preview_border: Color::from_rgba(255, 255, 255, 90),
        preview_accent: Color::from_rgba(248, 250, 252, 255),
    },
    WidgetVariant {
        id: "clock-space",
        category: WidgetCategory::Clock,
        tag: StyleTag::Space,
        look_id: "ambient-space",
        name: "Ambient Sky",
        subtitle: "Right-aligned floating • Outfit",
        preview_bg: Color::from_rgba(22, 28, 52, 255),
        preview_border: Color::from_rgba(167, 139, 250, 130),
        preview_accent: Color::from_rgba(196, 181, 253, 255),
    },
    WidgetVariant {
        id: "clock-cyber",
        category: WidgetCategory::Clock,
        tag: StyleTag::Cyber,
        look_id: "cyberpunk-hud",
        name: "Cyber HUD",
        subtitle: "Seconds + uptime • JetBrains Mono",
        preview_bg: Color::from_rgba(6, 12, 24, 255),
        preview_border: Color::from_rgba(34, 211, 238, 200),
        preview_accent: Color::from_rgba(34, 211, 238, 255),
    },
    WidgetVariant {
        id: "clock-work",
        category: WidgetCategory::Clock,
        tag: StyleTag::Work,
        look_id: "clean-workspace",
        name: "Studio Slate",
        subtitle: "Clean slate + battery • Jakarta",
        preview_bg: Color::from_rgba(28, 34, 44, 255),
        preview_border: Color::from_rgba(255, 255, 255, 75),
        preview_accent: Color::from_rgba(52, 211, 153, 255),
    },
    // --- MEDIA ---
    WidgetVariant {
        id: "media-zen",
        category: WidgetCategory::Media,
        tag: StyleTag::Zen,
        look_id: "zen-minimal",
        name: "Ivory Micro Pill",
        subtitle: "Slim 1-line floating pill • Outfit",
        preview_bg: Color::from_rgba(245, 242, 236, 255),
        preview_border: Color::from_rgba(145, 136, 124, 140),
        preview_accent: Color::from_rgba(38, 36, 34, 255),
    },
    WidgetVariant {
        id: "media-glass",
        category: WidgetCategory::Media,
        tag: StyleTag::Glass,
        look_id: "frosted-glass",
        name: "Glass Player",
        subtitle: "Cover art + frosted controls • Jakarta",
        preview_bg: Color::from_rgba(99, 102, 241, 180),
        preview_border: Color::from_rgba(255, 255, 255, 180),
        preview_accent: Color::from_rgba(125, 211, 252, 255),
    },
    WidgetVariant {
        id: "media-cozy",
        category: WidgetCategory::Media,
        tag: StyleTag::Cozy,
        look_id: "cozy-lofi",
        name: "Cozy Cassette",
        subtitle: "Tall vertical art + wave • Figtree",
        preview_bg: Color::from_rgba(252, 243, 225, 255),
        preview_border: Color::from_rgba(180, 130, 85, 180),
        preview_accent: Color::from_rgba(194, 95, 46, 255),
    },
    WidgetVariant {
        id: "media-noir",
        category: WidgetCategory::Media,
        tag: StyleTag::Noir,
        look_id: "stealth-noir",
        name: "Noir Deck",
        subtitle: "Sharp matte black • JetBrains Mono",
        preview_bg: Color::from_rgba(12, 13, 17, 255),
        preview_border: Color::from_rgba(255, 255, 255, 95),
        preview_accent: Color::from_rgba(226, 232, 240, 255),
    },
    WidgetVariant {
        id: "media-space",
        category: WidgetCategory::Media,
        tag: StyleTag::Space,
        look_id: "ambient-space",
        name: "Nebula Pill",
        subtitle: "Translucent dark 1-line pill • Outfit",
        preview_bg: Color::from_rgba(16, 22, 40, 255),
        preview_border: Color::from_rgba(167, 139, 250, 140),
        preview_accent: Color::from_rgba(196, 181, 253, 255),
    },
    WidgetVariant {
        id: "media-cyber",
        category: WidgetCategory::Media,
        tag: StyleTag::Cyber,
        look_id: "cyberpunk-hud",
        name: "Cyber EQ Deck",
        subtitle: "BASS|VOICE|OTHERS wave • Mono",
        preview_bg: Color::from_rgba(6, 12, 24, 255),
        preview_border: Color::from_rgba(34, 211, 238, 200),
        preview_accent: Color::from_rgba(34, 211, 238, 255),
    },
    WidgetVariant {
        id: "media-work",
        category: WidgetCategory::Media,
        tag: StyleTag::Work,
        look_id: "clean-workspace",
        name: "Slate Player",
        subtitle: "Compact studio card • Jakarta",
        preview_bg: Color::from_rgba(28, 34, 44, 255),
        preview_border: Color::from_rgba(255, 255, 255, 75),
        preview_accent: Color::from_rgba(52, 211, 153, 255),
    },
    // --- SYSTEM ---
    WidgetVariant {
        id: "system-zen",
        category: WidgetCategory::System,
        tag: StyleTag::Zen,
        look_id: "zen-minimal",
        name: "Zen Telemetry",
        subtitle: "Warm ivory minimalism • Outfit",
        preview_bg: Color::from_rgba(245, 242, 236, 255),
        preview_border: Color::from_rgba(145, 136, 124, 140),
        preview_accent: Color::from_rgba(38, 36, 34, 255),
    },
    WidgetVariant {
        id: "system-glass",
        category: WidgetCategory::System,
        tag: StyleTag::Glass,
        look_id: "frosted-glass",
        name: "Frosted Stats",
        subtitle: "Translucent iOS glass • Jakarta",
        preview_bg: Color::from_rgba(99, 102, 241, 180),
        preview_border: Color::from_rgba(255, 255, 255, 180),
        preview_accent: Color::from_rgba(125, 211, 252, 255),
    },
    WidgetVariant {
        id: "system-cozy",
        category: WidgetCategory::System,
        tag: StyleTag::Cozy,
        look_id: "cozy-lofi",
        name: "Cozy Paper",
        subtitle: "Warm cream & amber • Figtree",
        preview_bg: Color::from_rgba(252, 243, 225, 255),
        preview_border: Color::from_rgba(180, 130, 85, 180),
        preview_accent: Color::from_rgba(194, 95, 46, 255),
    },
    WidgetVariant {
        id: "system-noir",
        category: WidgetCategory::System,
        tag: StyleTag::Noir,
        look_id: "stealth-noir",
        name: "Noir Telemetry",
        subtitle: "Sharp monochrome • JetBrains Mono",
        preview_bg: Color::from_rgba(12, 13, 17, 255),
        preview_border: Color::from_rgba(255, 255, 255, 95),
        preview_accent: Color::from_rgba(226, 232, 240, 255),
    },
    WidgetVariant {
        id: "system-space",
        category: WidgetCategory::System,
        tag: StyleTag::Space,
        look_id: "ambient-space",
        name: "Nebula Monitor",
        subtitle: "Deep space violet • Outfit",
        preview_bg: Color::from_rgba(16, 22, 40, 255),
        preview_border: Color::from_rgba(167, 139, 250, 140),
        preview_accent: Color::from_rgba(196, 181, 253, 255),
    },
    WidgetVariant {
        id: "system-cyber",
        category: WidgetCategory::System,
        tag: StyleTag::Cyber,
        look_id: "cyberpunk-hud",
        name: "Cyber HUD",
        subtitle: "Tactical cyan cockpit • Mono",
        preview_bg: Color::from_rgba(6, 12, 24, 255),
        preview_border: Color::from_rgba(34, 211, 238, 200),
        preview_accent: Color::from_rgba(34, 211, 238, 255),
    },
    WidgetVariant {
        id: "system-work",
        category: WidgetCategory::System,
        tag: StyleTag::Work,
        look_id: "clean-workspace",
        name: "Studio Slate",
        subtitle: "Calm matte slate • Jakarta",
        preview_bg: Color::from_rgba(28, 34, 44, 255),
        preview_border: Color::from_rgba(255, 255, 255, 75),
        preview_accent: Color::from_rgba(52, 211, 153, 255),
    },
    // --- DEVICES ---
    WidgetVariant {
        id: "devices-zen",
        category: WidgetCategory::Devices,
        tag: StyleTag::Zen,
        look_id: "zen-minimal",
        name: "Zen Dials",
        subtitle: "Ivory minimalist rings • Outfit",
        preview_bg: Color::from_rgba(245, 242, 236, 255),
        preview_border: Color::from_rgba(145, 136, 124, 140),
        preview_accent: Color::from_rgba(38, 36, 34, 255),
    },
    WidgetVariant {
        id: "devices-glass",
        category: WidgetCategory::Devices,
        tag: StyleTag::Glass,
        look_id: "frosted-glass",
        name: "Frosted Dials",
        subtitle: "iOS battery rings • Plus Jakarta",
        preview_bg: Color::from_rgba(99, 102, 241, 180),
        preview_border: Color::from_rgba(255, 255, 255, 180),
        preview_accent: Color::from_rgba(125, 211, 252, 255),
    },
    WidgetVariant {
        id: "devices-cozy",
        category: WidgetCategory::Devices,
        tag: StyleTag::Cozy,
        look_id: "cozy-lofi",
        name: "Cream Dials",
        subtitle: "Warm parchment rings • Figtree",
        preview_bg: Color::from_rgba(252, 243, 225, 255),
        preview_border: Color::from_rgba(180, 130, 85, 180),
        preview_accent: Color::from_rgba(194, 95, 46, 255),
    },
    WidgetVariant {
        id: "devices-noir",
        category: WidgetCategory::Devices,
        tag: StyleTag::Noir,
        look_id: "stealth-noir",
        name: "Stealth Rings",
        subtitle: "Matte black mono dials • Mono",
        preview_bg: Color::from_rgba(12, 13, 17, 255),
        preview_border: Color::from_rgba(255, 255, 255, 95),
        preview_accent: Color::from_rgba(226, 232, 240, 255),
    },
    WidgetVariant {
        id: "devices-space",
        category: WidgetCategory::Devices,
        tag: StyleTag::Space,
        look_id: "ambient-space",
        name: "Nebula Rings",
        subtitle: "Cosmic violet dials • Outfit",
        preview_bg: Color::from_rgba(16, 22, 40, 255),
        preview_border: Color::from_rgba(167, 139, 250, 140),
        preview_accent: Color::from_rgba(196, 181, 253, 255),
    },
    WidgetVariant {
        id: "devices-cyber",
        category: WidgetCategory::Devices,
        tag: StyleTag::Cyber,
        look_id: "cyberpunk-hud",
        name: "Cyber Hardware",
        subtitle: "Cyan tactical rings • Mono",
        preview_bg: Color::from_rgba(6, 12, 24, 255),
        preview_border: Color::from_rgba(34, 211, 238, 200),
        preview_accent: Color::from_rgba(34, 211, 238, 255),
    },
    WidgetVariant {
        id: "devices-work",
        category: WidgetCategory::Devices,
        tag: StyleTag::Work,
        look_id: "clean-workspace",
        name: "Studio Devices",
        subtitle: "Slate emerald rings • Jakarta",
        preview_bg: Color::from_rgba(28, 34, 44, 255),
        preview_border: Color::from_rgba(255, 255, 255, 75),
        preview_accent: Color::from_rgba(52, 211, 153, 255),
    },
];

/// Adaptive color palette extracted from the active wallpaper thumbnail so widgets automatically
/// harmonize with any dark or light wallpaper.
#[derive(Clone, Debug)]
pub struct WallpaperPalette {
    pub is_light: bool,
    pub bg_color: String,
    pub border_color: String,
    pub text_color: String,
    pub subtext_color: String,
    pub accent_color: String,
}

/// Extract a crisp, high-contrast widget color palette from a wallpaper thumbnail's BGRA pixels.
pub fn extract_wallpaper_palette(thumb: &ThumbImage) -> WallpaperPalette {
    let mut sum_r = 0.0f64;
    let mut sum_g = 0.0f64;
    let mut sum_b = 0.0f64;
    let mut count = 0u64;

    let mut best_score = -1.0f32;
    let mut best_rgb = (56u8, 189u8, 248u8);

    // Sample every 2nd pixel for speed
    for chunk in thumb.pbgra.as_chunks::<4>().0.iter().step_by(2) {
        let b = chunk[0];
        let g = chunk[1];
        let r = chunk[2];
        let a = chunk[3];
        if a < 128 {
            continue;
        }
        sum_r += r as f64;
        sum_g += g as f64;
        sum_b += b as f64;
        count += 1;

        let max_c = r.max(g).max(b) as f32;
        let min_c = r.min(g).min(b) as f32;
        let chroma = (max_c - min_c) / 255.0;
        let luma = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0;
        // Prefer vibrant mid-tone colors (avoid pure black/white)
        let luma_weight = 1.0 - (luma - 0.52).abs() * 1.6;
        let score = chroma * luma_weight.max(0.05);
        if score > best_score && chroma > 0.16 {
            best_score = score;
            best_rgb = (r, g, b);
        }
    }

    let (avg_r, avg_g, avg_b) = if count > 0 {
        (
            (sum_r / count as f64) as f32,
            (sum_g / count as f64) as f32,
            (sum_b / count as f64) as f32,
        )
    } else {
        (24.0, 30.0, 44.0)
    };
    let avg_luma = (0.299 * avg_r + 0.587 * avg_g + 0.114 * avg_b) / 255.0;
    let is_light = avg_luma > 0.56;

    // Tune accent for strong legibility against the card surface
    let (ar, ag, ab) = if best_score > 0.08 {
        if is_light {
            // Deepen accent on light wallpaper
            (
                (best_rgb.0 as f32 * 0.72).clamp(24.0, 210.0) as u8,
                (best_rgb.1 as f32 * 0.72).clamp(24.0, 210.0) as u8,
                (best_rgb.2 as f32 * 0.72).clamp(24.0, 210.0) as u8,
            )
        } else {
            // Brighten accent on dark wallpaper
            (
                (best_rgb.0 as f32 * 0.75 + 64.0).clamp(90.0, 255.0) as u8,
                (best_rgb.1 as f32 * 0.75 + 64.0).clamp(90.0, 255.0) as u8,
                (best_rgb.2 as f32 * 0.75 + 64.0).clamp(90.0, 255.0) as u8,
            )
        }
    } else if is_light {
        (52, 62, 78)
    } else {
        (125, 211, 252)
    };

    if is_light {
        let cr = (avg_r * 0.18 + 255.0 * 0.82).clamp(228.0, 255.0) as u8;
        let cg = (avg_g * 0.18 + 255.0 * 0.82).clamp(228.0, 255.0) as u8;
        let cb = (avg_b * 0.18 + 255.0 * 0.82).clamp(228.0, 255.0) as u8;
        WallpaperPalette {
            is_light: true,
            bg_color: format!("{cr},{cg},{cb},198"),
            border_color: format!("{ar},{ag},{ab},78"),
            text_color: "28,30,36,255".to_string(),
            subtext_color: "92,98,110,235".to_string(),
            accent_color: format!("{ar},{ag},{ab},255"),
        }
    } else {
        let cr = (avg_r * 0.28 + 10.0).clamp(10.0, 44.0) as u8;
        let cg = (avg_g * 0.28 + 12.0).clamp(12.0, 48.0) as u8;
        let cb = (avg_b * 0.28 + 18.0).clamp(16.0, 60.0) as u8;
        WallpaperPalette {
            is_light: false,
            bg_color: format!("{cr},{cg},{cb},206"),
            border_color: format!("{ar},{ag},{ab},110"),
            text_color: "245,248,255,255".to_string(),
            subtext_color: "168,180,202,225".to_string(),
            accent_color: format!("{ar},{ag},{ab},255"),
        }
    }
}

/// Apply an adaptive `WallpaperPalette` to any widget `.ini` text while preserving borderless
/// transparent backgrounds (`0,0,0,0`) and meter layout.
pub fn apply_palette_to_ini(raw_ini: &str, pal: &WallpaperPalette) -> String {
    let mut out = String::with_capacity(raw_ini.len() + 64);
    let mut section = String::new();
    let mut is_borderless = false;
    for line in raw_ini.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed[1..trimmed.len() - 1].to_ascii_lowercase();
            out.push_str(line);
            out.push_str("\r\n");
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim();
            let val = v.trim();
            let is_zero_rgba = val == "0,0,0,0";
            if section == "rainmeter" {
                match key {
                    "BackgroundColor" => {
                        if is_zero_rgba {
                            is_borderless = true;
                            out.push_str(line);
                        } else {
                            out.push_str(&format!("BackgroundColor={}", pal.bg_color));
                        }
                    }
                    "BorderColor" => {
                        if is_zero_rgba || is_borderless {
                            out.push_str(line);
                        } else {
                            out.push_str(&format!("BorderColor={}", pal.border_color));
                        }
                    }
                    "TextColor" => out.push_str(&format!("TextColor={}", pal.text_color)),
                    "SubTextColor" => out.push_str(&format!("SubTextColor={}", pal.subtext_color)),
                    "AccentColor" => out.push_str(&format!("AccentColor={}", pal.accent_color)),
                    _ => out.push_str(line),
                }
            } else {
                // Meter-level color harmonization
                match key {
                    "FontColor" => {
                        // Primary meters use text_color; date/artist/labels use subtext; tags/bat use accent
                        if section.contains("time")
                            || section.contains("title")
                            || section.contains("val")
                        {
                            out.push_str(&format!("FontColor={}", pal.text_color));
                        } else if section.contains("tag")
                            || section.contains("bat")
                            || section.contains("status")
                        {
                            out.push_str(&format!("FontColor={}", pal.accent_color));
                        } else {
                            out.push_str(&format!("FontColor={}", pal.subtext_color));
                        }
                    }
                    "BarColor" | "LineColor" | "BassColor" => {
                        out.push_str(&format!("{key}={}", pal.accent_color));
                    }
                    "VoiceColor" | "TextColor" => {
                        out.push_str(&format!("{key}={}", pal.text_color));
                    }
                    "OthersColor" | "LabelColor" | "SubColor" => {
                        out.push_str(&format!("{key}={}", pal.subtext_color));
                    }
                    "IconColor" => {
                        if section.contains("play") {
                            let icon = if pal.is_light {
                                "255,255,255,255"
                            } else {
                                "10,14,22,255"
                            };
                            out.push_str(&format!("IconColor={icon}"));
                        } else {
                            out.push_str(&format!("IconColor={}", pal.text_color));
                        }
                    }
                    "FillColor" if section.contains("play") => {
                        out.push_str(&format!("FillColor={}", pal.accent_color));
                    }
                    "HoverColor" if section.contains("play") => {
                        out.push_str(&format!("HoverColor={}", pal.accent_color));
                    }
                    "TrackColor" => {
                        let tr = if pal.is_light {
                            "30,36,48,36"
                        } else {
                            "255,255,255,34"
                        };
                        out.push_str(&format!("TrackColor={tr}"));
                    }
                    _ => out.push_str(line),
                }
            }
            out.push_str("\r\n");
        } else {
            out.push_str(line);
            out.push_str("\r\n");
        }
    }
    out
}

/// Convert HSV (h in 0..360, s in 0..1, v in 0..1) to RGB bytes.
fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let c = v * s;
    let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
    let m = v - c;
    let (r1, g1, b1) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    (
        ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

/// Sample an RGB color from normalized wheel coordinates `nx, ny` in `[-1.0, 1.0]`.
pub fn sample_color_wheel(nx: f32, ny: f32) -> Option<(u8, u8, u8)> {
    let r = (nx * nx + ny * ny).sqrt();
    if r > 1.02 {
        return None;
    }
    let sat = r.clamp(0.0, 1.0);
    let mut hue = ny.atan2(nx).to_degrees();
    if hue < 0.0 {
        hue += 360.0;
    }
    Some(hsv_to_rgb(hue, sat, 1.0))
}

/// Render a smooth, anti-aliased HSV Color Wheel image (`size × size` premultiplied BGRA).
pub fn render_color_wheel_thumb(size: u32) -> ThumbImage {
    let w = size.max(16);
    let h = w;
    let mut pbgra = vec![0u8; (w * h * 4) as usize];
    let center = (w as f32) * 0.5;
    let radius = center - 2.0;

    for y in 0..h {
        for x in 0..w {
            let dx = (x as f32 + 0.5 - center) / radius;
            let dy = (y as f32 + 0.5 - center) / radius;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= 1.03 {
                let edge_alpha = ((1.03 - dist) / 0.04).clamp(0.0, 1.0);
                let sat = dist.clamp(0.0, 1.0);
                let mut hue = dy.atan2(dx).to_degrees();
                if hue < 0.0 {
                    hue += 360.0;
                }
                let (r, g, b) = hsv_to_rgb(hue, sat, 1.0);
                let a = (edge_alpha * 255.0).round() as u8;
                let af = a as f32 / 255.0;
                let idx = ((y * w + x) * 4) as usize;
                pbgra[idx] = (b as f32 * af).round() as u8;
                pbgra[idx + 1] = (g as f32 * af).round() as u8;
                pbgra[idx + 2] = (r as f32 * af).round() as u8;
                pbgra[idx + 3] = a;
            }
        }
    }
    ThumbImage {
        width: w,
        height: h,
        pbgra,
    }
}

/// Apply a user-picked RGB color (from Color Wheel or Screen Eyedropper) to a widget's `.ini`.
pub fn apply_custom_color_to_ini(raw_ini: &str, r: u8, g: u8, b: u8) -> String {
    let main_rgba = format!("{r},{g},{b},255");
    let sub_rgba = format!("{r},{g},{b},195");
    let border_rgba = format!("{r},{g},{b},130");
    let mut out = String::with_capacity(raw_ini.len() + 64);
    let mut section = String::new();
    let mut is_borderless = false;
    for line in raw_ini.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed[1..trimmed.len() - 1].to_ascii_lowercase();
            out.push_str(line);
            out.push_str("\r\n");
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim();
            let val = v.trim();
            if section == "rainmeter" {
                match key {
                    "BackgroundColor" => {
                        if val == "0,0,0,0" {
                            is_borderless = true;
                        }
                        out.push_str(line);
                    }
                    "BorderColor" if val != "0,0,0,0" && !is_borderless => {
                        out.push_str(&format!("BorderColor={border_rgba}"));
                    }
                    "TextColor" | "AccentColor" => {
                        out.push_str(&format!("{key}={main_rgba}"));
                    }
                    "SubTextColor" => {
                        out.push_str(&format!("SubTextColor={sub_rgba}"));
                    }
                    _ => out.push_str(line),
                }
            } else {
                match key {
                    "FontColor" => {
                        if section.contains("time")
                            || section.contains("title")
                            || section.contains("val")
                            || section.contains("tag")
                            || section.contains("bat")
                        {
                            out.push_str(&format!("FontColor={main_rgba}"));
                        } else {
                            out.push_str(&format!("FontColor={sub_rgba}"));
                        }
                    }
                    "BarColor" | "LineColor" | "BassColor" | "VoiceColor" | "TextColor" => {
                        out.push_str(&format!("{key}={main_rgba}"));
                    }
                    "OthersColor" | "LabelColor" | "SubColor" => {
                        out.push_str(&format!("{key}={sub_rgba}"));
                    }
                    "FillColor" | "HoverColor" if section.contains("play") => {
                        out.push_str(&format!("{key}={main_rgba}"));
                    }
                    _ => out.push_str(line),
                }
            }
            out.push_str("\r\n");
        } else {
            out.push_str(line);
            out.push_str("\r\n");
        }
    }
    out
}

/// Per-element color & typography settings for an individual desktop widget.
#[derive(Clone, Debug, PartialEq)]
pub struct WidgetColors {
    pub primary: [u8; 4],
    pub secondary: [u8; 4],
    pub accent: [u8; 4],
    pub background: [u8; 4],
    pub border: [u8; 4],
    pub corner_radius: f32,
    pub font_face: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidgetColorSlot {
    Primary,
    Secondary,
    Accent,
    Background,
    Border,
}

fn parse_rgba_or(val: &str, fallback: [u8; 4]) -> [u8; 4] {
    Color::parse(val)
        .map(|c| {
            let v = c.argb();
            [
                ((v >> 16) & 0xFF) as u8,
                ((v >> 8) & 0xFF) as u8,
                (v & 0xFF) as u8,
                ((v >> 24) & 0xFF) as u8,
            ]
        })
        .unwrap_or(fallback)
}

/// Read the current per-element colors, corner radius, and font face from a widget `.ini`.
pub fn read_widget_colors_from_ini(raw_ini: &str) -> WidgetColors {
    let mut colors = WidgetColors {
        primary: [244, 247, 255, 255],
        secondary: [186, 196, 218, 225],
        accent: [56, 189, 248, 255],
        background: [15, 18, 27, 214],
        border: [255, 255, 255, 36],
        corner_radius: 14.0,
        font_face: "Segoe UI".to_string(),
    };
    let mut has_primary = false;
    let mut has_secondary = false;
    let mut has_accent = false;
    let mut section = String::new();

    for line in raw_ini.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed[1..trimmed.len() - 1].to_ascii_lowercase();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if section == "rainmeter" {
            match key {
                "BackgroundColor" => colors.background = parse_rgba_or(val, colors.background),
                "BorderColor" => colors.border = parse_rgba_or(val, colors.border),
                "CornerRadius" => {
                    if let Ok(r) = val.parse::<f32>() {
                        colors.corner_radius = r.clamp(0.0, 48.0);
                    }
                }
                "FontFace" if !val.is_empty() => colors.font_face = val.to_string(),
                "TextColor" => {
                    colors.primary = parse_rgba_or(val, colors.primary);
                    has_primary = true;
                }
                "SubTextColor" => {
                    colors.secondary = parse_rgba_or(val, colors.secondary);
                    has_secondary = true;
                }
                "AccentColor" => {
                    colors.accent = parse_rgba_or(val, colors.accent);
                    has_accent = true;
                }
                _ => {}
            }
        } else {
            if key == "FontColor" {
                if !has_primary
                    && (section.contains("time")
                        || section.contains("title")
                        || section.contains("val"))
                {
                    colors.primary = parse_rgba_or(val, colors.primary);
                    has_primary = true;
                } else if !has_secondary
                    && (section.contains("date")
                        || section.contains("artist")
                        || section.contains("label")
                        || section.contains("net"))
                {
                    colors.secondary = parse_rgba_or(val, colors.secondary);
                    has_secondary = true;
                } else if !has_accent
                    && (section.contains("bat")
                        || section.contains("tag")
                        || section.contains("sec")
                        || section.contains("status"))
                {
                    colors.accent = parse_rgba_or(val, colors.accent);
                    has_accent = true;
                }
            } else if key == "FontFace" && colors.font_face == "Segoe UI" && !val.is_empty() {
                colors.font_face = val.to_string();
            } else if !has_accent && matches!(key, "BarColor" | "LineColor" | "BassColor") {
                colors.accent = parse_rgba_or(val, colors.accent);
                has_accent = true;
            }
        }
    }
    colors
}

/// Update a single independent color slot (Primary Text, Secondary/Date Text, Accent, Background,
/// or Border) inside a widget `.ini` without clobbering the other slots.
pub fn apply_widget_color_slot_to_ini(
    raw_ini: &str,
    slot: WidgetColorSlot,
    rgba: [u8; 4],
) -> String {
    let val_str = format!("{},{},{},{}", rgba[0], rgba[1], rgba[2], rgba[3]);
    let mut out = String::with_capacity(raw_ini.len() + 64);
    let mut section = String::new();
    let mut saw_rainmeter_key = false;
    let mut saw_border_width = false;

    for line in raw_ini.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            // Before leaving [Rainmeter], inject missing key if needed
            if section == "rainmeter" {
                if !saw_rainmeter_key {
                    let key_name = match slot {
                        WidgetColorSlot::Primary => "TextColor",
                        WidgetColorSlot::Secondary => "SubTextColor",
                        WidgetColorSlot::Accent => "AccentColor",
                        WidgetColorSlot::Background => "BackgroundColor",
                        WidgetColorSlot::Border => "BorderColor",
                    };
                    out.push_str(&format!("{key_name}={val_str}\r\n"));
                }
                if slot == WidgetColorSlot::Border && !saw_border_width {
                    let bw = if rgba[3] > 0 { "1" } else { "0" };
                    out.push_str(&format!("BorderWidth={bw}\r\n"));
                }
            }
            section = trimmed[1..trimmed.len() - 1].to_ascii_lowercase();
            out.push_str(line);
            out.push_str("\r\n");
            continue;
        }
        if let Some((k, _)) = line.split_once('=') {
            let key = k.trim();
            if section == "rainmeter" {
                match (slot, key) {
                    (WidgetColorSlot::Primary, "TextColor")
                    | (WidgetColorSlot::Secondary, "SubTextColor")
                    | (WidgetColorSlot::Accent, "AccentColor")
                    | (WidgetColorSlot::Background, "BackgroundColor")
                    | (WidgetColorSlot::Border, "BorderColor") => {
                        saw_rainmeter_key = true;
                        out.push_str(&format!("{key}={val_str}\r\n"));
                    }
                    (WidgetColorSlot::Border, "BorderWidth") => {
                        saw_border_width = true;
                        let bw = if rgba[3] > 0 { "1" } else { "0" };
                        out.push_str(&format!("BorderWidth={bw}\r\n"));
                    }
                    _ => {
                        out.push_str(line);
                        out.push_str("\r\n");
                    }
                }
            } else {
                let replaced = match slot {
                    WidgetColorSlot::Primary => {
                        if key == "FontColor"
                            && (section.contains("time")
                                || section.contains("title")
                                || section.contains("val"))
                        {
                            Some(format!("FontColor={val_str}"))
                        } else if key == "TextColor" || key == "VoiceColor" {
                            Some(format!("{key}={val_str}"))
                        } else {
                            None
                        }
                    }
                    WidgetColorSlot::Secondary => {
                        if key == "FontColor"
                            && (section.contains("date")
                                || section.contains("artist")
                                || section.contains("header")
                                || section.contains("label")
                                || section.contains("net")
                                || section.contains("up"))
                        {
                            Some(format!("FontColor={val_str}"))
                        } else if matches!(key, "SubColor" | "LabelColor" | "OthersColor") {
                            Some(format!("{key}={val_str}"))
                        } else {
                            None
                        }
                    }
                    WidgetColorSlot::Accent => {
                        if key == "FontColor"
                            && (section.contains("bat")
                                || section.contains("tag")
                                || section.contains("sec")
                                || section.contains("status"))
                        {
                            Some(format!("FontColor={val_str}"))
                        } else if matches!(key, "BarColor" | "LineColor" | "BassColor")
                            || (matches!(key, "FillColor" | "HoverColor")
                                && section.contains("play"))
                        {
                            Some(format!("{key}={val_str}"))
                        } else {
                            None
                        }
                    }
                    WidgetColorSlot::Background | WidgetColorSlot::Border => None,
                };
                if let Some(new_line) = replaced {
                    out.push_str(&new_line);
                } else {
                    out.push_str(line);
                }
                out.push_str("\r\n");
            }
        } else {
            out.push_str(line);
            out.push_str("\r\n");
        }
    }
    out
}

/// Encode a `ThumbImage` (top-down premultiplied BGRA) into a standard 32-bit BMP byte buffer
/// suitable for serving over HTTP (`image/bmp`) with zero external crates.
pub fn encode_thumb_as_bmp(thumb: &ThumbImage) -> Vec<u8> {
    let w = thumb.width;
    let h = thumb.height;
    let pixel_bytes = (w as usize) * (h as usize) * 4;
    let file_size = 54u32 + pixel_bytes as u32;
    let mut buf = Vec::with_capacity(file_size as usize);
    // BITMAPFILEHEADER (14 bytes)
    buf.extend_from_slice(b"BM");
    buf.extend_from_slice(&file_size.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&54u32.to_le_bytes());
    // BITMAPINFOHEADER (40 bytes) — negative height = top-down BGRA
    buf.extend_from_slice(&40u32.to_le_bytes());
    buf.extend_from_slice(&(w as i32).to_le_bytes());
    buf.extend_from_slice(&(-(h as i32)).to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&32u16.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    buf.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
    buf.extend_from_slice(&2835i32.to_le_bytes());
    buf.extend_from_slice(&2835i32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    // Un-premultiply alpha for crisp browser <img> rendering
    for px in thumb.pbgra.as_chunks::<4>().0 {
        let a = px[3];
        if a == 0 {
            buf.extend_from_slice(&[0, 0, 0, 0]);
        } else if a == 255 {
            buf.extend_from_slice(px);
        } else {
            let af = 255.0 / (a as f32);
            buf.push(((px[0] as f32 * af).min(255.0)) as u8);
            buf.push(((px[1] as f32 * af).min(255.0)) as u8);
            buf.push(((px[2] as f32 * af).min(255.0)) as u8);
            buf.push(a);
        }
    }
    buf
}

/// Returns true if `filename` is one of the built-in bundled HLSL shaders.
pub fn is_builtin_shader(filename: &str) -> bool {
    matches!(
        filename.to_ascii_lowercase().as_str(),
        "aurora.hlsl"
            | "cybergrid.hlsl"
            | "nebula.hlsl"
            | "starfield.hlsl"
            | "zensand.hlsl"
            | "silkmesh.hlsl"
            | "noirgeo.hlsl"
            | "cozyrain.hlsl"
            | "studioslate.hlsl"
    )
}

/// Strict Modular Bento Grid geometry (A4 -> A3 -> A2 stackability across all widgets):
/// - Small  (1x1): 280 x 52
/// - Medium (1x2): 280 x 116 (= 2 * 52 + 12)
/// - Large  (1x4): 280 x 244 (= 2 * 116 + 12 = 4 * 52 + 3 * 12)
/// - XL     (2x3): 572 x 180 (W = 2 * 280 + 12, H = 116 + 12 + 52)
pub const BENTO_COL_W: i32 = 280;
pub const BENTO_GAP: i32 = 12;
pub const BENTO_H_SMALL: i32 = 52;
pub const BENTO_H_MEDIUM: i32 = 116;
pub const BENTO_H_LARGE: i32 = 244;
pub const BENTO_W_XL: i32 = BENTO_COL_W * 2 + BENTO_GAP; // 572
pub const BENTO_H_XL: i32 = BENTO_H_MEDIUM + BENTO_GAP + BENTO_H_SMALL; // 180

fn is_light_look(look: &DesktopLook) -> bool {
    matches!(look.id, "zen-minimal" | "cozy-lofi")
}

fn build_clock_sized_ini(look: &DesktopLook, size: WidgetSize, x: i32, y: i32, scale: f32) -> String {
    let f = look.font_face;
    let tc = look.text_color;
    let sc = look.subtext_color;
    let ac = look.accent_color;
    let bg = look.bg_color;
    let bd = look.border_color;
    let rad = look.corner_radius;
    let borderless = matches!(look.id, "zen-minimal" | "ambient-space" | "stealth-noir");
    let sc_str = format!("{:.2}", scale.clamp(0.75, 2.0));

    match size {
        // Small (1x1): 280 x 52 condensed 1-line floating pill
        WidgetSize::Small => format!(
            "[Rainmeter]\r\nUpdate=1000\r\nX={x}\r\nY={y}\r\nWidth={BENTO_COL_W}\r\nHeight={BENTO_H_SMALL}\r\nScale={sc_str}\r\nBackgroundColor={bg}\r\nCornerRadius=24\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeasureTime]\r\nMeasure=Time\r\nFormat=%H:%M\r\n\r\n[MeasureDate]\r\nMeasure=Time\r\nFormat=%a, %b %d\r\n\r\n[MeterTime]\r\nMeter=String\r\nX=18\r\nY=10\r\nW=112\r\nH=32\r\nText=%MeasureTime%\r\nFontFace={f}\r\nFontSize=21\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Left\r\n\r\n[MeterDate]\r\nMeter=String\r\nX=132\r\nY=17\r\nW=130\r\nH=18\r\nText=%MeasureDate%\r\nFontFace={f}\r\nFontSize=10\r\nFontWeight=Bold\r\nFontColor={sc}\r\nStringAlign=Right\r\n"
        ),
        // Medium (1x2): 280 x 116 (= 2 * Small + 12px gap)
        WidgetSize::Medium => {
            let (card_bg, card_bd, card_bw, card_rad) = if borderless {
                ("0,0,0,0", "0,0,0,0", 0, "0")
            } else {
                (bg, bd, 1, rad)
            };
            format!(
                "[Rainmeter]\r\nUpdate=1000\r\nX={x}\r\nY={y}\r\nWidth={BENTO_COL_W}\r\nHeight={BENTO_H_MEDIUM}\r\nScale={sc_str}\r\nBackgroundColor={card_bg}\r\nCornerRadius={card_rad}\r\nBorderColor={card_bd}\r\nBorderWidth={card_bw}\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeasureTime]\r\nMeasure=Time\r\nFormat=%H:%M\r\n\r\n[MeasureDate]\r\nMeasure=Time\r\nFormat=%A, %b %d, %Y\r\n\r\n[MeasureBat]\r\nMeasure=Battery\r\nType=Percent\r\n\r\n[MeasureUptime]\r\nMeasure=Uptime\r\n\r\n[MeterTime]\r\nMeter=String\r\nX=18\r\nY=10\r\nW=176\r\nH=50\r\nText=%MeasureTime%\r\nFontFace={f}\r\nFontSize=36\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Left\r\n\r\n[MeterBat]\r\nMeter=String\r\nX=196\r\nY=24\r\nW=66\r\nH=22\r\nText=%MeasureBat%%\r\nFontFace={f}\r\nFontSize=11\r\nFontWeight=Bold\r\nFontColor={ac}\r\nStringAlign=Right\r\n\r\n[MeterDate]\r\nMeter=String\r\nX=20\r\nY=64\r\nW=242\r\nH=20\r\nText=%MeasureDate%\r\nFontFace={f}\r\nFontSize=10.5\r\nFontWeight=Bold\r\nFontColor={sc}\r\nStringAlign=Left\r\n\r\n[MeterUp]\r\nMeter=String\r\nX=20\r\nY=88\r\nW=242\r\nH=16\r\nText=Uptime %MeasureUptime%\r\nFontFace={f}\r\nFontSize=8.5\r\nFontColor={sc}\r\nStringAlign=Left\r\n"
            )
        }
        // Large (1x4): 280 x 244 (= 2 * Medium + 12px gap) tall editorial clock
        WidgetSize::Large => format!(
            "[Rainmeter]\r\nUpdate=1000\r\nX={x}\r\nY={y}\r\nWidth={BENTO_COL_W}\r\nHeight={BENTO_H_LARGE}\r\nScale={sc_str}\r\nBackgroundColor={bg}\r\nCornerRadius={rad}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeasureTime]\r\nMeasure=Time\r\nFormat=%H:%M:%S\r\n\r\n[MeasureDate]\r\nMeasure=Time\r\nFormat=%A\r\n\r\n[MeasureYear]\r\nMeasure=Time\r\nFormat=%B %d, %Y\r\n\r\n[MeasureBat]\r\nMeasure=Battery\r\nType=Percent\r\n\r\n[MeasureUptime]\r\nMeasure=Uptime\r\n\r\n[MeterTag]\r\nMeter=String\r\nX=18\r\nY=16\r\nW=120\r\nH=16\r\nText=LOCAL TIME\r\nFontFace={f}\r\nFontSize=8.5\r\nFontWeight=Bold\r\nFontColor={ac}\r\nStringAlign=Left\r\n\r\n[MeterBat]\r\nMeter=String\r\nX=146\r\nY=16\r\nW=116\r\nH=16\r\nText=BAT %MeasureBat%%\r\nFontFace={f}\r\nFontSize=8.5\r\nFontWeight=Bold\r\nFontColor={ac}\r\nStringAlign=Right\r\n\r\n[MeterTime]\r\nMeter=String\r\nX=14\r\nY=56\r\nW=252\r\nH=58\r\nText=%MeasureTime%\r\nFontFace={f}\r\nFontSize=36\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Center\r\n\r\n[MeterDate]\r\nMeter=String\r\nX=16\r\nY=124\r\nW=248\r\nH=24\r\nText=%MeasureDate%\r\nFontFace={f}\r\nFontSize=14\r\nFontWeight=Bold\r\nFontColor={sc}\r\nStringAlign=Center\r\n\r\n[MeterDateSub]\r\nMeter=String\r\nX=16\r\nY=150\r\nW=248\r\nH=20\r\nText=%MeasureYear%\r\nFontFace={f}\r\nFontSize=10.5\r\nFontColor={sc}\r\nStringAlign=Center\r\n\r\n[MeterUp]\r\nMeter=String\r\nX=16\r\nY=206\r\nW=248\r\nH=18\r\nText=System Uptime  •  %MeasureUptime%\r\nFontFace={f}\r\nFontSize=9\r\nFontColor={sc}\r\nStringAlign=Center\r\n"
        ),
        // Extra Large (2x3): 572 x 180 (= 2 cols wide, Medium + Small tall) hero centerpiece
        WidgetSize::ExtraLarge => {
            let (card_bg, card_bd, card_bw, card_rad) = if borderless {
                ("0,0,0,0", "0,0,0,0", 0, "0")
            } else {
                (bg, bd, 1, rad)
            };
            format!(
                "[Rainmeter]\r\nUpdate=1000\r\nX={x}\r\nY={y}\r\nWidth={BENTO_W_XL}\r\nHeight={BENTO_H_XL}\r\nScale={sc_str}\r\nBackgroundColor={card_bg}\r\nCornerRadius={card_rad}\r\nBorderColor={card_bd}\r\nBorderWidth={card_bw}\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeasureTime]\r\nMeasure=Time\r\nFormat=%I:%M\r\n\r\n[MeasureDate]\r\nMeasure=Time\r\nFormat=%A, %B %d, %Y\r\n\r\n[MeasureBat]\r\nMeasure=Battery\r\nType=Percent\r\n\r\n[MeasureUptime]\r\nMeasure=Uptime\r\n\r\n[MeterTime]\r\nMeter=String\r\nX=0\r\nY=12\r\nW={BENTO_W_XL}\r\nH=92\r\nText=%MeasureTime%\r\nFontFace={f}\r\nFontSize=66\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Center\r\n\r\n[MeterDate]\r\nMeter=String\r\nX=0\r\nY=108\r\nW={BENTO_W_XL}\r\nH=26\r\nText=%MeasureDate%\r\nFontFace={f}\r\nFontSize=14\r\nFontWeight=Bold\r\nFontColor={sc}\r\nStringAlign=Center\r\n\r\n[MeterBat]\r\nMeter=String\r\nX=0\r\nY=142\r\nW={BENTO_W_XL}\r\nH=20\r\nText=Battery %MeasureBat%%   •   Uptime %MeasureUptime%\r\nFontFace={f}\r\nFontSize=10\r\nFontWeight=Bold\r\nFontColor={ac}\r\nStringAlign=Center\r\n"
            )
        }
    }
}

fn build_media_sized_ini(look: &DesktopLook, size: WidgetSize, x: i32, y: i32, scale: f32) -> String {
    let f = look.font_face;
    let tc = look.text_color;
    let sc = look.subtext_color;
    let ac = look.accent_color;
    let bg = look.bg_color;
    let bd = look.border_color;
    let rad = look.corner_radius;
    let light = is_light_look(look);
    let btn_fill = if light { "38,36,34,22" } else { "255,255,255,22" };
    let btn_hover = if light { "38,36,34,46" } else { "255,255,255,48" };
    let play_icon = if light { "255,250,242,255" } else { "10,14,24,255" };
    let wave_bg = if light { "38,36,34,16" } else { "255,255,255,12" };
    let sc_str = format!("{:.2}", scale.clamp(0.75, 2.0));

    match size {
        // Small (1x1): 280 x 52 condensed 1-line floating pill
        WidgetSize::Small => format!(
            "[Rainmeter]\r\nUpdate=1000\r\nX={x}\r\nY={y}\r\nWidth={BENTO_COL_W}\r\nHeight={BENTO_H_SMALL}\r\nScale={sc_str}\r\nBackgroundColor={bg}\r\nCornerRadius=24\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeasureTitle]\r\nMeasure=MediaTitle\r\n\r\n[MeasureArtist]\r\nMeasure=MediaArtist\r\n\r\n[MeterBtnPlay]\r\nMeter=Button\r\nX=10\r\nY=10\r\nW=32\r\nH=32\r\nAction=PlayPause\r\nIcon=PlayPause\r\nCornerRadius=16\r\nFillColor={ac}\r\nHoverColor={ac}\r\nIconColor={play_icon}\r\nDynamicColor=1\r\n\r\n[MeterTitle]\r\nMeter=String\r\nX=50\r\nY=9\r\nW=180\r\nH=18\r\nText=%MeasureTitle%\r\nFontFace={f}\r\nFontSize=10\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Left\r\n\r\n[MeterArtist]\r\nMeter=String\r\nX=50\r\nY=28\r\nW=180\r\nH=14\r\nText=%MeasureArtist%\r\nFontFace={f}\r\nFontSize=8.5\r\nFontColor={sc}\r\nStringAlign=Left\r\n\r\n[MeterBtnNext]\r\nMeter=Button\r\nX=238\r\nY=10\r\nW=32\r\nH=32\r\nAction=Next\r\nIcon=Next\r\nCornerRadius=16\r\nFillColor={btn_fill}\r\nHoverColor={btn_hover}\r\nIconColor={tc}\r\nDynamicColor=1\r\n"
        ),
        // Medium (1x2): 280 x 116 balanced cover card
        WidgetSize::Medium => format!(
            "[Rainmeter]\r\nUpdate=1000\r\nX={x}\r\nY={y}\r\nWidth={BENTO_COL_W}\r\nHeight={BENTO_H_MEDIUM}\r\nScale={sc_str}\r\nBackgroundColor={bg}\r\nCornerRadius={rad}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeasureTitle]\r\nMeasure=MediaTitle\r\n\r\n[MeasureArtist]\r\nMeasure=MediaArtist\r\n\r\n[MeterCover]\r\nMeter=CoverArt\r\nX=14\r\nY=14\r\nW=66\r\nH=66\r\nCornerRadius=12\r\nBackColor={wave_bg}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nDynamicBorder=1\r\n\r\n[MeterHeader]\r\nMeter=String\r\nX=90\r\nY=14\r\nW=176\r\nH=14\r\nText=Now Playing\r\nFontFace={f}\r\nFontSize=8\r\nFontWeight=Bold\r\nFontColor={sc}\r\nStringAlign=Left\r\n\r\n[MeterTitle]\r\nMeter=String\r\nX=90\r\nY=30\r\nW=176\r\nH=20\r\nText=%MeasureTitle%\r\nFontFace={f}\r\nFontSize=11\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Left\r\n\r\n[MeterArtist]\r\nMeter=String\r\nX=90\r\nY=52\r\nW=176\r\nH=16\r\nText=%MeasureArtist%\r\nFontFace={f}\r\nFontSize=9\r\nFontColor={sc}\r\nStringAlign=Left\r\n\r\n[MeterBtnPrev]\r\nMeter=Button\r\nX=90\r\nY=78\r\nW=50\r\nH=26\r\nAction=Prev\r\nIcon=Prev\r\nCornerRadius=8\r\nFillColor={btn_fill}\r\nHoverColor={btn_hover}\r\nIconColor={tc}\r\nDynamicColor=1\r\n\r\n[MeterBtnPlay]\r\nMeter=Button\r\nX=146\r\nY=78\r\nW=64\r\nH=26\r\nAction=PlayPause\r\nIcon=PlayPause\r\nCornerRadius=8\r\nFillColor={ac}\r\nHoverColor={ac}\r\nIconColor={play_icon}\r\nDynamicColor=1\r\n\r\n[MeterBtnNext]\r\nMeter=Button\r\nX=216\r\nY=78\r\nW=50\r\nH=26\r\nAction=Next\r\nIcon=Next\r\nCornerRadius=8\r\nFillColor={btn_fill}\r\nHoverColor={btn_hover}\r\nIconColor={tc}\r\nDynamicColor=1\r\n"
        ),
        // Large (1x4): 280 x 244 tall album-art cassette deck + live audio wave
        WidgetSize::Large => format!(
            "[Rainmeter]\r\nUpdate=1000\r\nX={x}\r\nY={y}\r\nWidth={BENTO_COL_W}\r\nHeight={BENTO_H_LARGE}\r\nScale={sc_str}\r\nBackgroundColor={bg}\r\nCornerRadius={rad}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeasureTitle]\r\nMeasure=MediaTitle\r\n\r\n[MeasureArtist]\r\nMeasure=MediaArtist\r\n\r\n[MeasureStatus]\r\nMeasure=MediaStatus\r\n\r\n[MeterHeader]\r\nMeter=String\r\nX=16\r\nY=10\r\nW=120\r\nH=16\r\nText=Now Playing\r\nFontFace={f}\r\nFontSize=8.5\r\nFontWeight=Bold\r\nFontColor={sc}\r\nStringAlign=Left\r\n\r\n[MeterStatus]\r\nMeter=String\r\nX=150\r\nY=10\r\nW=114\r\nH=16\r\nText=%MeasureStatus%\r\nFontFace={f}\r\nFontSize=8\r\nFontWeight=Bold\r\nFontColor={ac}\r\nStringAlign=Right\r\nDynamicColor=1\r\n\r\n[MeterCover]\r\nMeter=CoverArt\r\nX=74\r\nY=30\r\nW=132\r\nH=96\r\nCornerRadius=14\r\nBackColor={wave_bg}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nDynamicBorder=1\r\n\r\n[MeterTitle]\r\nMeter=String\r\nX=16\r\nY=132\r\nW=248\r\nH=20\r\nText=%MeasureTitle%\r\nFontFace={f}\r\nFontSize=11\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Center\r\n\r\n[MeterArtist]\r\nMeter=String\r\nX=16\r\nY=152\r\nW=248\r\nH=16\r\nText=%MeasureArtist%\r\nFontFace={f}\r\nFontSize=9\r\nFontColor={sc}\r\nStringAlign=Center\r\n\r\n[MeterWave]\r\nMeter=AudioBands\r\nX=18\r\nY=172\r\nW=244\r\nH=28\r\nBackColor={wave_bg}\r\nBassColor={ac}\r\nVoiceColor={tc}\r\nOthersColor={sc}\r\nLabelColor={sc}\r\nDynamicColor=1\r\nShowLabels=0\r\n\r\n[MeterBtnPrev]\r\nMeter=Button\r\nX=26\r\nY=206\r\nW=68\r\nH=28\r\nAction=Prev\r\nIcon=Prev\r\nCornerRadius=10\r\nFillColor={btn_fill}\r\nHoverColor={btn_hover}\r\nIconColor={tc}\r\nDynamicColor=1\r\n\r\n[MeterBtnPlay]\r\nMeter=Button\r\nX=102\r\nY=206\r\nW=76\r\nH=28\r\nAction=PlayPause\r\nIcon=PlayPause\r\nCornerRadius=10\r\nFillColor={ac}\r\nHoverColor={ac}\r\nIconColor={play_icon}\r\nDynamicColor=1\r\n\r\n[MeterBtnNext]\r\nMeter=Button\r\nX=186\r\nY=206\r\nW=68\r\nH=28\r\nAction=Next\r\nIcon=Next\r\nCornerRadius=10\r\nFillColor={btn_fill}\r\nHoverColor={btn_hover}\r\nIconColor={tc}\r\nDynamicColor=1\r\n"
        ),
        // Extra Large (2x3): 572 x 180 wide 2-column Studio EQ deck
        WidgetSize::ExtraLarge => format!(
            "[Rainmeter]\r\nUpdate=1000\r\nX={x}\r\nY={y}\r\nWidth={BENTO_W_XL}\r\nHeight={BENTO_H_XL}\r\nScale={sc_str}\r\nBackgroundColor={bg}\r\nCornerRadius={rad}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeasureTitle]\r\nMeasure=MediaTitle\r\n\r\n[MeasureArtist]\r\nMeasure=MediaArtist\r\n\r\n[MeasureStatus]\r\nMeasure=MediaStatus\r\n\r\n[MeterCover]\r\nMeter=CoverArt\r\nX=16\r\nY=16\r\nW=148\r\nH=148\r\nCornerRadius=14\r\nBackColor={wave_bg}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nDynamicBorder=1\r\n\r\n[MeterHeader]\r\nMeter=String\r\nX=180\r\nY=16\r\nW=200\r\nH=14\r\nText=NOW PLAYING\r\nFontFace={f}\r\nFontSize=8.5\r\nFontWeight=Bold\r\nFontColor={ac}\r\nStringAlign=Left\r\n\r\n[MeterStatus]\r\nMeter=String\r\nX=440\r\nY=16\r\nW=114\r\nH=14\r\nText=%MeasureStatus%\r\nFontFace={f}\r\nFontSize=8.5\r\nFontWeight=Bold\r\nFontColor={sc}\r\nStringAlign=Right\r\n\r\n[MeterTitle]\r\nMeter=String\r\nX=180\r\nY=34\r\nW=374\r\nH=24\r\nText=%MeasureTitle%\r\nFontFace={f}\r\nFontSize=14\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Left\r\n\r\n[MeterArtist]\r\nMeter=String\r\nX=180\r\nY=58\r\nW=374\r\nH=18\r\nText=%MeasureArtist%\r\nFontFace={f}\r\nFontSize=10\r\nFontColor={sc}\r\nStringAlign=Left\r\n\r\n[MeterWave]\r\nMeter=AudioBands\r\nX=180\r\nY=82\r\nW=374\r\nH=46\r\nBackColor={wave_bg}\r\nBassColor={ac}\r\nVoiceColor={tc}\r\nOthersColor={sc}\r\nLabelColor={sc}\r\nDynamicColor=1\r\nShowLabels=1\r\n\r\n[MeterBtnPrev]\r\nMeter=Button\r\nX=180\r\nY=136\r\nW=116\r\nH=28\r\nAction=Prev\r\nIcon=Prev\r\nCornerRadius=9\r\nFillColor={btn_fill}\r\nHoverColor={btn_hover}\r\nIconColor={tc}\r\nDynamicColor=1\r\n\r\n[MeterBtnPlay]\r\nMeter=Button\r\nX=306\r\nY=136\r\nW=122\r\nH=28\r\nAction=PlayPause\r\nIcon=PlayPause\r\nCornerRadius=9\r\nFillColor={ac}\r\nHoverColor={ac}\r\nIconColor={play_icon}\r\nDynamicColor=1\r\n\r\n[MeterBtnNext]\r\nMeter=Button\r\nX=438\r\nY=136\r\nW=116\r\nH=28\r\nAction=Next\r\nIcon=Next\r\nCornerRadius=9\r\nFillColor={btn_fill}\r\nHoverColor={btn_hover}\r\nIconColor={tc}\r\nDynamicColor=1\r\n"
        ),
    }
}

fn build_system_sized_ini(look: &DesktopLook, size: WidgetSize, x: i32, y: i32, scale: f32) -> String {
    let f = look.font_face;
    let tc = look.text_color;
    let sc = look.subtext_color;
    let ac = look.accent_color;
    let bg = look.bg_color;
    let bd = look.border_color;
    let rad = look.corner_radius;
    let bar_bg = if is_light_look(look) {
        "38,36,34,24"
    } else {
        "255,255,255,22"
    };
    let sc_str = format!("{:.2}", scale.clamp(0.75, 2.0));

    match size {
        // Small (1x1): 280 x 52 condensed 1-line pill
        WidgetSize::Small => format!(
            "[Rainmeter]\r\nUpdate=1000\r\nX={x}\r\nY={y}\r\nWidth={BENTO_COL_W}\r\nHeight={BENTO_H_SMALL}\r\nScale={sc_str}\r\nBackgroundColor={bg}\r\nCornerRadius=24\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeasureCpu]\r\nMeasure=CPU\r\n\r\n[MeasureRam]\r\nMeasure=RAM\r\nType=Percent\r\n\r\n[MeasureNetIn]\r\nMeasure=NetIn\r\nUnit=AutoBits\r\n\r\n[MeterCpuVal]\r\nMeter=String\r\nX=16\r\nY=17\r\nW=78\r\nH=18\r\nText=CPU %MeasureCpu%%\r\nFontFace={f}\r\nFontSize=9.5\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Left\r\n\r\n[MeterRamVal]\r\nMeter=String\r\nX=98\r\nY=17\r\nW=80\r\nH=18\r\nText=RAM %MeasureRam%%\r\nFontFace={f}\r\nFontSize=9.5\r\nFontWeight=Bold\r\nFontColor={ac}\r\nStringAlign=Center\r\n\r\n[MeterNet]\r\nMeter=String\r\nX=180\r\nY=17\r\nW=84\r\nH=18\r\nText=↓ %MeasureNetIn%\r\nFontFace={f}\r\nFontSize=9\r\nFontColor={sc}\r\nStringAlign=Right\r\n"
        ),
        // Medium (1x2): 280 x 116 balanced bars + Wi-Fi
        WidgetSize::Medium => format!(
            "[Rainmeter]\r\nUpdate=1000\r\nX={x}\r\nY={y}\r\nWidth={BENTO_COL_W}\r\nHeight={BENTO_H_MEDIUM}\r\nScale={sc_str}\r\nBackgroundColor={bg}\r\nCornerRadius={rad}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeasureCpu]\r\nMeasure=CPU\r\n\r\n[MeasureRam]\r\nMeasure=RAM\r\nType=Percent\r\n\r\n[MeasureNetIn]\r\nMeasure=NetIn\r\nUnit=AutoBits\r\n\r\n[MeasureNetOut]\r\nMeasure=NetOut\r\nUnit=AutoBits\r\n\r\n[MeasureNetName]\r\nMeasure=NetName\r\n\r\n[MeterTitle]\r\nMeter=String\r\nX=16\r\nY=8\r\nW=120\r\nH=15\r\nText=SYSTEM\r\nFontFace={f}\r\nFontSize=8.5\r\nFontWeight=Bold\r\nFontColor={sc}\r\nStringAlign=Left\r\n\r\n[MeterCpuLabel]\r\nMeter=String\r\nX=16\r\nY=26\r\nW=60\r\nH=16\r\nText=CPU\r\nFontFace={f}\r\nFontSize=9\r\nFontColor={sc}\r\n\r\n[MeterCpuVal]\r\nMeter=String\r\nX=196\r\nY=26\r\nW=68\r\nH=16\r\nText=%MeasureCpu%%\r\nFontFace={f}\r\nFontSize=9\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Right\r\n\r\n[MeterCpuBar]\r\nMeter=Bar\r\nMeasureName=MeasureCpu\r\nX=16\r\nY=44\r\nW=248\r\nH=5\r\nBarColor={ac}\r\nBackColor={bar_bg}\r\nCornerRadius=3\r\n\r\n[MeterRamLabel]\r\nMeter=String\r\nX=16\r\nY=56\r\nW=60\r\nH=16\r\nText=RAM\r\nFontFace={f}\r\nFontSize=9\r\nFontColor={sc}\r\n\r\n[MeterRamVal]\r\nMeter=String\r\nX=196\r\nY=56\r\nW=68\r\nH=16\r\nText=%MeasureRam%%\r\nFontFace={f}\r\nFontSize=9\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Right\r\n\r\n[MeterRamBar]\r\nMeter=Bar\r\nMeasureName=MeasureRam\r\nX=16\r\nY=74\r\nW=248\r\nH=5\r\nBarColor={ac}\r\nBackColor={bar_bg}\r\nCornerRadius=3\r\n\r\n[MeterNet]\r\nMeter=String\r\nX=16\r\nY=90\r\nW=248\r\nH=16\r\nText=%MeasureNetName%  ↓ %MeasureNetIn%  ↑ %MeasureNetOut%\r\nFontFace={f}\r\nFontSize=8.5\r\nFontColor={sc}\r\nStringAlign=Left\r\n"
        ),
        // Large (1x4): 280 x 244 tall live CPU Graph HUD + RAM + Net + Battery + Uptime
        WidgetSize::Large => format!(
            "[Rainmeter]\r\nUpdate=1000\r\nX={x}\r\nY={y}\r\nWidth={BENTO_COL_W}\r\nHeight={BENTO_H_LARGE}\r\nScale={sc_str}\r\nBackgroundColor={bg}\r\nCornerRadius={rad}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeasureCpu]\r\nMeasure=CPU\r\n\r\n[MeasureRam]\r\nMeasure=RAM\r\nType=Percent\r\n\r\n[MeasureNetIn]\r\nMeasure=NetIn\r\nUnit=AutoBits\r\n\r\n[MeasureNetOut]\r\nMeasure=NetOut\r\nUnit=AutoBits\r\n\r\n[MeasureNetName]\r\nMeasure=NetName\r\n\r\n[MeasureBat]\r\nMeasure=Battery\r\nType=Percent\r\n\r\n[MeasureUptime]\r\nMeasure=Uptime\r\n\r\n[MeterTitle]\r\nMeter=String\r\nX=16\r\nY=12\r\nW=160\r\nH=16\r\nText=SYSTEM TELEMETRY\r\nFontFace={f}\r\nFontSize=8.5\r\nFontWeight=Bold\r\nFontColor={ac}\r\n\r\n[MeterCpuVal]\r\nMeter=String\r\nX=184\r\nY=12\r\nW=80\r\nH=16\r\nText=CPU %MeasureCpu%%\r\nFontFace={f}\r\nFontSize=9\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Right\r\n\r\n[MeterCpuGraph]\r\nMeter=Graph\r\nMeasureName=MeasureCpu\r\nX=16\r\nY=34\r\nW=248\r\nH=72\r\nLineColor={ac}\r\nFillColor={bar_bg}\r\nBackColor={bar_bg}\r\nLineWidth=1.8\r\nHistorySize=48\r\nAutoScale=0\r\n\r\n[MeterRamLabel]\r\nMeter=String\r\nX=16\r\nY=116\r\nW=100\r\nH=16\r\nText=MEMORY\r\nFontFace={f}\r\nFontSize=9\r\nFontColor={sc}\r\n\r\n[MeterRamVal]\r\nMeter=String\r\nX=184\r\nY=116\r\nW=80\r\nH=16\r\nText=%MeasureRam%%\r\nFontFace={f}\r\nFontSize=9.5\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Right\r\n\r\n[MeterRamBar]\r\nMeter=Bar\r\nMeasureName=MeasureRam\r\nX=16\r\nY=136\r\nW=248\r\nH=7\r\nBarColor={ac}\r\nBackColor={bar_bg}\r\nCornerRadius=3\r\n\r\n[MeterNet]\r\nMeter=String\r\nX=16\r\nY=158\r\nW=248\r\nH=18\r\nText=%MeasureNetName%  ↓ %MeasureNetIn%  ↑ %MeasureNetOut%\r\nFontFace={f}\r\nFontSize=8.5\r\nFontColor={tc}\r\n\r\n[MeterBat]\r\nMeter=String\r\nX=16\r\nY=186\r\nW=120\r\nH=16\r\nText=Battery %MeasureBat%%\r\nFontFace={f}\r\nFontSize=8.5\r\nFontWeight=Bold\r\nFontColor={ac}\r\n\r\n[MeterUp]\r\nMeter=String\r\nX=140\r\nY=186\r\nW=124\r\nH=16\r\nText=UP %MeasureUptime%\r\nFontFace={f}\r\nFontSize=8.5\r\nFontColor={sc}\r\nStringAlign=Right\r\n\r\n[MeterStatus]\r\nMeter=String\r\nX=16\r\nY=214\r\nW=248\r\nH=14\r\nText=STATUS // ONLINE\r\nFontFace={f}\r\nFontSize=7.5\r\nFontWeight=Bold\r\nFontColor={ac}\r\n"
        ),
        // Extra Large (2x3): 572 x 180 wide 2-column Command Monitor
        WidgetSize::ExtraLarge => format!(
            "[Rainmeter]\r\nUpdate=1000\r\nX={x}\r\nY={y}\r\nWidth={BENTO_W_XL}\r\nHeight={BENTO_H_XL}\r\nScale={sc_str}\r\nBackgroundColor={bg}\r\nCornerRadius={rad}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeasureCpu]\r\nMeasure=CPU\r\n\r\n[MeasureRam]\r\nMeasure=RAM\r\nType=Percent\r\n\r\n[MeasureNetIn]\r\nMeasure=NetIn\r\nUnit=AutoBits\r\n\r\n[MeasureNetOut]\r\nMeasure=NetOut\r\nUnit=AutoBits\r\n\r\n[MeasureNetName]\r\nMeasure=NetName\r\n\r\n[MeasureBat]\r\nMeasure=Battery\r\nType=Percent\r\n\r\n[MeasureUptime]\r\nMeasure=Uptime\r\n\r\n[MeterTitle]\r\nMeter=String\r\nX=18\r\nY=14\r\nW=180\r\nH=16\r\nText=SYSTEM COMMAND\r\nFontFace={f}\r\nFontSize=9\r\nFontWeight=Bold\r\nFontColor={ac}\r\n\r\n[MeterCpuVal]\r\nMeter=String\r\nX=206\r\nY=14\r\nW=86\r\nH=16\r\nText=CPU %MeasureCpu%%\r\nFontFace={f}\r\nFontSize=9.5\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Right\r\n\r\n[MeterCpuGraph]\r\nMeter=Graph\r\nMeasureName=MeasureCpu\r\nX=18\r\nY=38\r\nW=274\r\nH=124\r\nLineColor={ac}\r\nFillColor={bar_bg}\r\nBackColor={bar_bg}\r\nLineWidth=2.0\r\nHistorySize=60\r\nAutoScale=0\r\n\r\n[MeterRamLabel]\r\nMeter=String\r\nX=312\r\nY=38\r\nW=120\r\nH=18\r\nText=MEMORY\r\nFontFace={f}\r\nFontSize=9.5\r\nFontColor={sc}\r\n\r\n[MeterRamVal]\r\nMeter=String\r\nX=464\r\nY=38\r\nW=90\r\nH=18\r\nText=%MeasureRam%%\r\nFontFace={f}\r\nFontSize=10\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Right\r\n\r\n[MeterRamBar]\r\nMeter=Bar\r\nMeasureName=MeasureRam\r\nX=312\r\nY=62\r\nW=242\r\nH=8\r\nBarColor={ac}\r\nBackColor={bar_bg}\r\nCornerRadius=4\r\n\r\n[MeterNet]\r\nMeter=String\r\nX=312\r\nY=88\r\nW=242\r\nH=20\r\nText=%MeasureNetName%  ↓ %MeasureNetIn%  ↑ %MeasureNetOut%\r\nFontFace={f}\r\nFontSize=9\r\nFontColor={tc}\r\n\r\n[MeterBat]\r\nMeter=String\r\nX=312\r\nY=120\r\nW=120\r\nH=18\r\nText=Battery %MeasureBat%%\r\nFontFace={f}\r\nFontSize=9\r\nFontWeight=Bold\r\nFontColor={ac}\r\n\r\n[MeterUp]\r\nMeter=String\r\nX=434\r\nY=120\r\nW=120\r\nH=18\r\nText=UP %MeasureUptime%\r\nFontFace={f}\r\nFontSize=9\r\nFontColor={sc}\r\nStringAlign=Right\r\n\r\n[MeterStatus]\r\nMeter=String\r\nX=312\r\nY=146\r\nW=242\r\nH=14\r\nText=STATUS // ONLINE\r\nFontFace={f}\r\nFontSize=8\r\nFontWeight=Bold\r\nFontColor={ac}\r\n"
        ),
    }
}

fn build_devices_sized_ini(look: &DesktopLook, size: WidgetSize, x: i32, y: i32, scale: f32) -> String {
    let f = look.font_face;
    let tc = look.text_color;
    let sc = look.subtext_color;
    let ac = look.accent_color;
    let bg = look.bg_color;
    let bd = look.border_color;
    let rad = look.corner_radius;
    let track = if is_light_look(look) {
        "38,36,34,34"
    } else {
        "255,255,255,34"
    };
    let sc_str = format!("{:.2}", scale.clamp(0.75, 2.0));

    match size {
        // Small (1x1): 280 x 52 condensed 3-device mini pill
        WidgetSize::Small => format!(
            "[Rainmeter]\r\nUpdate=2000\r\nX={x}\r\nY={y}\r\nWidth={BENTO_COL_W}\r\nHeight={BENTO_H_SMALL}\r\nScale={sc_str}\r\nBackgroundColor={bg}\r\nCornerRadius=24\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeterDevices]\r\nMeter=DeviceBatteries\r\nX=12\r\nY=4\r\nW=256\r\nH=44\r\nCols=3\r\nMaxDevices=3\r\nRingWidth=2.4\r\nTrackColor={track}\r\nTextColor={tc}\r\nSubColor={sc}\r\n"
        ),
        // Medium (1x2): 280 x 116 classic 3-dial card
        WidgetSize::Medium => format!(
            "[Rainmeter]\r\nUpdate=2000\r\nX={x}\r\nY={y}\r\nWidth={BENTO_COL_W}\r\nHeight={BENTO_H_MEDIUM}\r\nScale={sc_str}\r\nBackgroundColor={bg}\r\nCornerRadius={rad}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeterTitle]\r\nMeter=String\r\nX=16\r\nY=10\r\nW=248\r\nH=16\r\nText=Connected Devices\r\nFontFace={f}\r\nFontSize=9\r\nFontWeight=Bold\r\nFontColor={sc}\r\nStringAlign=Left\r\n\r\n[MeterDevices]\r\nMeter=DeviceBatteries\r\nX=12\r\nY=30\r\nW=256\r\nH=80\r\nCols=3\r\nMaxDevices=3\r\nRingWidth=3.5\r\nTrackColor={track}\r\nTextColor={tc}\r\nSubColor={sc}\r\n"
        ),
        // Large (1x4): 280 x 244 tall 2x2 (4 large dials) battery tower
        WidgetSize::Large => format!(
            "[Rainmeter]\r\nUpdate=2000\r\nX={x}\r\nY={y}\r\nWidth={BENTO_COL_W}\r\nHeight={BENTO_H_LARGE}\r\nScale={sc_str}\r\nBackgroundColor={bg}\r\nCornerRadius={rad}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeterTitle]\r\nMeter=String\r\nX=16\r\nY=12\r\nW=248\r\nH=18\r\nText=Connected Devices\r\nFontFace={f}\r\nFontSize=10\r\nFontWeight=Bold\r\nFontColor={ac}\r\nStringAlign=Left\r\n\r\n[MeterDevices]\r\nMeter=DeviceBatteries\r\nX=12\r\nY=36\r\nW=256\r\nH=196\r\nCols=2\r\nMaxDevices=4\r\nRingWidth=4.2\r\nTrackColor={track}\r\nTextColor={tc}\r\nSubColor={sc}\r\n"
        ),
        // Extra Large (2x3): 572 x 180 wide 2-column 6-device horizontal hub
        WidgetSize::ExtraLarge => format!(
            "[Rainmeter]\r\nUpdate=2000\r\nX={x}\r\nY={y}\r\nWidth={BENTO_W_XL}\r\nHeight={BENTO_H_XL}\r\nScale={sc_str}\r\nBackgroundColor={bg}\r\nCornerRadius={rad}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeterTitle]\r\nMeter=String\r\nX=18\r\nY=14\r\nW=536\r\nH=18\r\nText=Connected Devices Hub\r\nFontFace={f}\r\nFontSize=10.5\r\nFontWeight=Bold\r\nFontColor={ac}\r\nStringAlign=Left\r\n\r\n[MeterDevices]\r\nMeter=DeviceBatteries\r\nX=16\r\nY=40\r\nW=540\r\nH=128\r\nCols=6\r\nMaxDevices=6\r\nRingWidth=4.0\r\nTrackColor={track}\r\nTextColor={tc}\r\nSubColor={sc}\r\n"
        ),
    }
}

/// Build the bespoke `.ini` text for a single `WidgetVariant` using strict Bento Grid form-factor
/// dimensions (`280×52`, `280×116`, `280×244`, `572×180`) and the global display `scale`.
pub fn build_widget_variant_ini(
    variant: &WidgetVariant,
    size: WidgetSize,
    x: i32,
    y: i32,
    global_scale: f32,
    palette: Option<&WallpaperPalette>,
) -> Option<(&'static str, String)> {
    let skin_name = variant.category.skin_name()?;
    let look = DESKTOP_LOOKS.iter().find(|l| l.id == variant.look_id)?;
    let raw = match variant.category {
        WidgetCategory::Clock => build_clock_sized_ini(look, size, x, y, global_scale),
        WidgetCategory::Media => build_media_sized_ini(look, size, x, y, global_scale),
        WidgetCategory::System => build_system_sized_ini(look, size, x, y, global_scale),
        WidgetCategory::Devices => build_devices_sized_ini(look, size, x, y, global_scale),
        WidgetCategory::All => return None,
    };
    let final_ini = if let Some(pal) = palette {
        apply_palette_to_ini(&raw, pal)
    } else {
        raw
    };
    Some((skin_name, final_ini))
}

/// Render an authentic, live-GDI+ preview thumbnail of any `WidgetVariant` at any `WidgetSize`
/// using the exact same `renderer::render_skin` pipeline that paints widgets on the desktop.
pub fn render_widget_variant_preview(
    variant: &WidgetVariant,
    size: WidgetSize,
    palette: Option<&WallpaperPalette>,
    cache: &mut crate::renderer::RenderCache,
) -> Option<Arc<ThumbImage>> {
    use crate::audio::AudioBands;
    use crate::devices::{ConnectedDevice, DeviceIcon};
    use crate::media::MediaState;
    use crate::metrics::MeasureSample;

    let (skin_name, ini) = build_widget_variant_ini(variant, size, 0, 0, 1.0, palette)?;
    let skin = crate::ini::parse_skin_ini(skin_name, Path::new("preview.ini"), &ini);
    let w = skin.width.max(1);
    let h = skin.height.max(1);
    let mut surface = LayeredSurface::new(w, h)?;

    // Realistic sample values so every clock/media/system/device preview looks alive
    let mut samples: HashMap<String, MeasureSample> = HashMap::new();
    let time_str = if ini.contains("%H:%M:%S") {
        "10:24:08"
    } else if ini.contains("%p") {
        "10:24 AM"
    } else {
        "10:24"
    };
    let push_s = |map: &mut HashMap<String, MeasureSample>, k: &str, v: f64, t: &str| {
        map.insert(
            k.to_string(),
            MeasureSample {
                value: v,
                min: 0.0,
                max: 100.0,
                text: t.to_string(),
                history: vec![18.0, 24.0, 31.0, 27.0, 38.0, 33.0, 26.0, 34.0, 28.0, 24.0].into(),
            },
        );
    };
    push_s(&mut samples, "MeasureTime", 0.0, time_str);
    push_s(&mut samples, "MeasureDate", 0.0, "Sunday, Oct 12");
    push_s(&mut samples, "MeasureBat", 84.0, "84");
    push_s(&mut samples, "MeasureUptime", 0.0, "04:12");
    push_s(&mut samples, "MeasureCpu", 28.0, "28");
    push_s(&mut samples, "MeasureRam", 54.0, "54");
    push_s(&mut samples, "MeasureNetIn", 142.0, "142 Mbps");
    push_s(&mut samples, "MeasureNetOut", 24.0, "24 Mbps");
    push_s(&mut samples, "MeasureNetName", 0.0, "Wi-Fi");
    push_s(&mut samples, "MeasureTitle", 0.0, "Sunset Lover");
    push_s(&mut samples, "MeasureArtist", 0.0, "Petit Biscuit");
    push_s(&mut samples, "MeasureStatus", 0.0, "Playing");

    let devices = vec![
        ConnectedDevice {
            name: "Laptop".to_string(),
            battery: Some(84),
            icon: DeviceIcon::Pc,
            charging: false,
        },
        ConnectedDevice {
            name: "Buds".to_string(),
            battery: Some(92),
            icon: DeviceIcon::Headphones,
            charging: false,
        },
        ConnectedDevice {
            name: "Phone".to_string(),
            battery: Some(71),
            icon: DeviceIcon::Phone,
            charging: false,
        },
    ];
    let media = MediaState {
        title: "Sunset Lover".to_string(),
        artist: "Petit Biscuit".to_string(),
        is_playing: true,
        has_session: true,
        ..Default::default()
    };
    let audio = AudioBands {
        bars: [0.68, 0.82, 0.74, 0.56, 0.64, 0.78, 0.62, 0.48, 0.54, 0.42, 0.36, 0.28],
        active: true,
    };

    crate::renderer::render_skin(
        &mut surface,
        &skin,
        &samples,
        &devices,
        &media,
        &audio,
        None,
        1.0,
        cache,
    );

    Some(Arc::new(ThumbImage {
        width: w as u32,
        height: h as u32,
        pbgra: surface.copy_pbgra(),
    }))
}

#[derive(Clone, Copy, Debug)]
pub struct DesktopLook {
    pub id: &'static str,
    pub name: &'static str,
    pub tagline: &'static str,
    pub font_face: &'static str,
    pub bg_color: &'static str,
    pub border_color: &'static str,
    pub corner_radius: &'static str,
    pub text_color: &'static str,
    pub subtext_color: &'static str,
    pub accent_color: &'static str,
    pub wallpaper: &'static str,
    pub preview_a: Color,
    pub preview_b: Color,
    pub accent: Color,
}

/// Curated 1-click desktop styles that swap bespoke widget templates, layout, typography, colors, and wallpaper.
pub const DESKTOP_LOOKS: &[DesktopLook] = &[
    DesktopLook {
        id: "zen-minimal",
        name: "Zen Minimal",
        tagline: "Editorial center clock + micro media pill",
        font_face: "Outfit",
        bg_color: "255,252,246,192",
        border_color: "145,136,124,72",
        corner_radius: "18",
        text_color: "38,36,34,255",
        subtext_color: "105,100,92,235",
        accent_color: "72,68,62,255",
        wallpaper: "ZenSand.hlsl",
        preview_a: Color::from_rgba(240, 236, 228, 255),
        preview_b: Color::from_rgba(205, 198, 186, 255),
        accent: Color::from_rgba(226, 220, 210, 255),
    },
    DesktopLook {
        id: "frosted-glass",
        name: "Frosted Glass",
        tagline: "Right-edge iOS glass stack + pastel silk",
        font_face: "Plus Jakarta Sans",
        bg_color: "255,255,255,40",
        border_color: "255,255,255,122",
        corner_radius: "20",
        text_color: "255,255,255,255",
        subtext_color: "238,242,255,230",
        accent_color: "125,211,252,255",
        wallpaper: "SilkMesh.hlsl",
        preview_a: Color::from_rgba(99, 102, 241, 255),
        preview_b: Color::from_rgba(244, 114, 182, 255),
        accent: Color::from_rgba(125, 211, 252, 255),
    },
    DesktopLook {
        id: "stealth-noir",
        name: "Stealth Noir",
        tagline: "Floating mono clock + brutalist noir rail",
        font_face: "JetBrains Mono",
        bg_color: "10,11,14,234",
        border_color: "255,255,255,54",
        corner_radius: "6",
        text_color: "248,250,252,255",
        subtext_color: "148,163,184,225",
        accent_color: "226,232,240,255",
        wallpaper: "NoirGeo.hlsl",
        preview_a: Color::from_rgba(18, 19, 24, 255),
        preview_b: Color::from_rgba(62, 68, 78, 255),
        accent: Color::from_rgba(248, 250, 252, 255),
    },
    DesktopLook {
        id: "cozy-lofi",
        name: "Cozy Lo-Fi",
        tagline: "Cream corner clock + tall album-art player",
        font_face: "Figtree",
        bg_color: "252,243,225,240",
        border_color: "180,130,85,118",
        corner_radius: "18",
        text_color: "54,38,28,255",
        subtext_color: "120,86,62,235",
        accent_color: "194,95,46,255",
        wallpaper: "CozyRain.hlsl",
        preview_a: Color::from_rgba(217, 119, 6, 255),
        preview_b: Color::from_rgba(92, 42, 34, 255),
        accent: Color::from_rgba(251, 191, 36, 255),
    },
    DesktopLook {
        id: "ambient-space",
        name: "Ambient Space",
        tagline: "Right-aligned sky clock + slim media pill",
        font_face: "Outfit",
        bg_color: "16,22,40,145",
        border_color: "148,163,184,56",
        corner_radius: "18",
        text_color: "241,245,249,255",
        subtext_color: "148,163,184,220",
        accent_color: "167,139,250,255",
        wallpaper: "Starfield.hlsl",
        preview_a: Color::from_rgba(15, 23, 42, 255),
        preview_b: Color::from_rgba(88, 28, 135, 255),
        accent: Color::from_rgba(196, 181, 253, 255),
    },
    DesktopLook {
        id: "cyberpunk-hud",
        name: "Cyberpunk HUD",
        tagline: "Live CPU graph + full EQ cyan cockpit",
        font_face: "JetBrains Mono",
        bg_color: "6,12,24,214",
        border_color: "34,211,238,150",
        corner_radius: "4",
        text_color: "207,250,254,255",
        subtext_color: "103,232,249,215",
        accent_color: "34,211,238,255",
        wallpaper: "CyberGrid.hlsl",
        preview_a: Color::from_rgba(6, 182, 212, 255),
        preview_b: Color::from_rgba(217, 70, 239, 255),
        accent: Color::from_rgba(34, 211, 238, 255),
    },
    DesktopLook {
        id: "clean-workspace",
        name: "Clean Workspace",
        tagline: "Left-edge matte slate productivity rail",
        font_face: "Plus Jakarta Sans",
        bg_color: "28,34,44,224",
        border_color: "255,255,255,46",
        corner_radius: "12",
        text_color: "241,245,249,255",
        subtext_color: "148,163,184,225",
        accent_color: "52,211,153,255",
        wallpaper: "StudioSlate.hlsl",
        preview_a: Color::from_rgba(30, 41, 59, 255),
        preview_b: Color::from_rgba(51, 65, 85, 255),
        accent: Color::from_rgba(52, 211, 153, 255),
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
            let (r, g, b) = if lower.contains("zensand") {
                let sweep = (nx * 1.6 - ny * 0.8).sin() * 0.5 + 0.5;
                (
                    220.0 + 26.0 * (1.0 - ny) + 8.0 * sweep,
                    214.0 + 28.0 * (1.0 - ny) + 7.0 * sweep,
                    203.0 + 30.0 * (1.0 - ny) + 5.0 * sweep,
                )
            } else if lower.contains("silkmesh") {
                let wave = (nx * 3.8).sin() * 0.2 + 0.5;
                let d = (ny - wave).abs();
                let cyan = (1.0 - d * 3.2).clamp(0.0, 1.0);
                let peach = (1.0 - (ny - 0.72).abs() * 2.6).clamp(0.0, 1.0);
                (
                    72.0 + 175.0 * peach + 55.0 * (1.0 - nx),
                    78.0 + 125.0 * cyan + 88.0 * peach,
                    168.0 + 82.0 * cyan + 30.0 * (1.0 - ny),
                )
            } else if lower.contains("noirgeo") {
                let step = if ((nx * 3.2 + ny * 2.5).sin()) > 0.0 { 1.0 } else { 0.0 };
                let v = 14.0 + step * 36.0 * (1.0 - ny * 0.5);
                (v, v, v + 3.0)
            } else if lower.contains("cozyrain") {
                let glow = (1.0 - ((nx - 0.55).powi(2) + (ny - 0.52).powi(2)).sqrt() * 1.9).clamp(0.0, 1.0);
                (
                    46.0 + 185.0 * glow,
                    28.0 + 112.0 * glow,
                    36.0 + 48.0 * glow,
                )
            } else if lower.contains("studioslate") {
                let d = (nx * 0.65 + (1.0 - ny) * 0.35).clamp(0.0, 1.0);
                (20.0 + 24.0 * d, 27.0 + 28.0 * d, 37.0 + 34.0 * d)
            } else if lower.contains("aurora") {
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

/// Generate bespoke widget `.ini` skin definitions tailored to each Desktop Look's visual
/// identity (different widget layouts, shapes, typography, and complexity — not mere recolors).
pub fn build_look_skins(look: &DesktopLook, work: RECT, dpi: f32) -> [(&'static str, String); 4] {
    let margin = 28i32;
    let gap = 14i32;
    let d = dpi.max(0.5);
    let px = |logical: i32| ((logical as f32) * d).round() as i32;

    match look.id {
        "zen-minimal" => {
            // Editorial centered borderless clock + ultra-slim floating media pill bottom-right.
            let cw = 360;
            let ch = 108;
            let cx = work.left + (work.right - work.left - px(cw)) / 2;
            let cy = work.top + 48;
            let mw = 292;
            let mh = 46;
            let mx = work.right - px(mw) - margin;
            let my = work.bottom - px(mh) - margin;

            let clock = format!(
                "[Rainmeter]\r\nUpdate=1000\r\nX={cx}\r\nY={cy}\r\nWidth={cw}\r\nHeight={ch}\r\nScale=1.0\r\nBackgroundColor=0,0,0,0\r\nCornerRadius=0\r\nBorderColor=0,0,0,0\r\nBorderWidth=0\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeasureTime]\r\nMeasure=Time\r\nFormat=%I:%M\r\n\r\n[MeasureDate]\r\nMeasure=Time\r\nFormat=%A, %B %d\r\n\r\n[MeterTime]\r\nMeter=String\r\nX=0\r\nY=4\r\nW={cw}\r\nH=68\r\nText=%MeasureTime%\r\nFontFace={f}\r\nFontSize=50\r\nFontWeight=Regular\r\nFontColor={tc}\r\nStringAlign=Center\r\n\r\n[MeterDate]\r\nMeter=String\r\nX=0\r\nY=74\r\nW={cw}\r\nH=22\r\nText=%MeasureDate%\r\nFontFace={f}\r\nFontSize=11.5\r\nFontWeight=Bold\r\nFontColor={sc}\r\nStringAlign=Center\r\n",
                f = look.font_face, tc = look.text_color, sc = look.subtext_color, ac = look.accent_color
            );
            let media = build_micro_media_pill(look, mx, my, mw, mh, true);
            let system = build_compact_system(look, work.left + margin, work.top + margin, 268, false);
            let devices = build_devices_card(look, work.left + margin, work.top + 160, 268, false);
            [("Clock", clock), ("Media", media), ("System", system), ("Devices", devices)]
        }
        "cozy-lofi" => {
            // Warm cream corner clock top-left + tall vertical album-art cassette player top-right + devices bottom-right.
            let cw = 216;
            let ch = 96;
            let mw = 236;
            let mh = 324;
            let dw = 236;
            let dh = 114;
            let mx = work.right - px(mw) - margin;
            let my = work.top + margin;
            let dx = work.right - px(dw) - margin;
            let dy = (work.bottom - px(dh) - margin).max(my + px(mh) + gap);

            let clock = format!(
                "[Rainmeter]\r\nUpdate=1000\r\nX={x}\r\nY={y}\r\nWidth={cw}\r\nHeight={ch}\r\nScale=1.0\r\nBackgroundColor={bg}\r\nCornerRadius={rad}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeasureTime]\r\nMeasure=Time\r\nFormat=%H:%M\r\n\r\n[MeasureDate]\r\nMeasure=Time\r\nFormat=%A, %b %d\r\n\r\n[MeasureBat]\r\nMeasure=Battery\r\nType=Percent\r\n\r\n[MeterTime]\r\nMeter=String\r\nX=16\r\nY=10\r\nW=184\r\nH=46\r\nText=%MeasureTime%\r\nFontFace={f}\r\nFontSize=34\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Left\r\n\r\n[MeterDate]\r\nMeter=String\r\nX=18\r\nY=56\r\nW=180\r\nH=18\r\nText=%MeasureDate%\r\nFontFace={f}\r\nFontSize=10\r\nFontColor={sc}\r\nStringAlign=Left\r\n\r\n[MeterBat]\r\nMeter=String\r\nX=18\r\nY=74\r\nW=180\r\nH=15\r\nText=Battery  %MeasureBat%%\r\nFontFace={f}\r\nFontSize=8.5\r\nFontWeight=Bold\r\nFontColor={ac}\r\nStringAlign=Left\r\n",
                x = work.left + margin, y = work.top + margin,
                bg = look.bg_color, rad = look.corner_radius, bd = look.border_color,
                f = look.font_face, tc = look.text_color, sc = look.subtext_color, ac = look.accent_color
            );
            let media = format!(
                "[Rainmeter]\r\nUpdate=1000\r\nX={mx}\r\nY={my}\r\nWidth={mw}\r\nHeight={mh}\r\nScale=1.0\r\nBackgroundColor={bg}\r\nCornerRadius={rad}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeasureTitle]\r\nMeasure=MediaTitle\r\n\r\n[MeasureArtist]\r\nMeasure=MediaArtist\r\n\r\n[MeasureStatus]\r\nMeasure=MediaStatus\r\n\r\n[MeterHeader]\r\nMeter=String\r\nX=16\r\nY=10\r\nW=120\r\nH=16\r\nText=Now Playing\r\nFontFace={f}\r\nFontSize=8.5\r\nFontWeight=Bold\r\nFontColor={sc}\r\nStringAlign=Left\r\n\r\n[MeterStatus]\r\nMeter=String\r\nX=138\r\nY=10\r\nW=82\r\nH=16\r\nText=%MeasureStatus%\r\nFontFace={f}\r\nFontSize=8\r\nFontWeight=Bold\r\nFontColor={ac}\r\nStringAlign=Right\r\nDynamicColor=1\r\n\r\n[MeterCover]\r\nMeter=CoverArt\r\nX=20\r\nY=30\r\nW=196\r\nH=166\r\nCornerRadius=14\r\nBackColor=180,130,85,40\r\nBorderColor=180,130,85,95\r\nBorderWidth=1\r\nDynamicBorder=1\r\n\r\n[MeterTitle]\r\nMeter=String\r\nX=14\r\nY=204\r\nW=208\r\nH=20\r\nText=%MeasureTitle%\r\nFontFace={f}\r\nFontSize=11\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Center\r\n\r\n[MeterArtist]\r\nMeter=String\r\nX=14\r\nY=224\r\nW=208\r\nH=16\r\nText=%MeasureArtist%\r\nFontFace={f}\r\nFontSize=9\r\nFontColor={sc}\r\nStringAlign=Center\r\n\r\n[MeterWave]\r\nMeter=AudioBands\r\nX=18\r\nY=244\r\nW=200\r\nH=30\r\nBackColor=120,86,62,22\r\nBassColor={ac}\r\nVoiceColor={sc}\r\nOthersColor={ac}\r\nLabelColor={sc}\r\nDynamicColor=1\r\nShowLabels=0\r\n\r\n[MeterBtnPrev]\r\nMeter=Button\r\nX=36\r\nY=282\r\nW=48\r\nH=30\r\nAction=Prev\r\nIcon=Prev\r\nCornerRadius=10\r\nFillColor=120,86,62,28\r\nHoverColor=120,86,62,54\r\nIconColor={tc}\r\nDynamicColor=1\r\n\r\n[MeterBtnPlay]\r\nMeter=Button\r\nX=92\r\nY=282\r\nW=52\r\nH=30\r\nAction=PlayPause\r\nIcon=PlayPause\r\nCornerRadius=10\r\nFillColor={ac}\r\nHoverColor={ac}\r\nIconColor=255,250,242,255\r\nDynamicColor=1\r\n\r\n[MeterBtnNext]\r\nMeter=Button\r\nX=152\r\nY=282\r\nW=48\r\nH=30\r\nAction=Next\r\nIcon=Next\r\nCornerRadius=10\r\nFillColor=120,86,62,28\r\nHoverColor=120,86,62,54\r\nIconColor={tc}\r\nDynamicColor=1\r\n",
                bg = look.bg_color, rad = look.corner_radius, bd = look.border_color,
                f = look.font_face, tc = look.text_color, sc = look.subtext_color, ac = look.accent_color
            );
            let devices = build_devices_card(look, dx, dy, dw, true);
            let system = build_compact_system(look, work.left + margin, work.top + 140, 216, false);
            [("Clock", clock), ("Media", media), ("System", system), ("Devices", devices)]
        }
        "ambient-space" => {
            // Right-aligned borderless sky clock + sleek dark floating pill directly beneath.
            let cw = 280;
            let ch = 84;
            let cx = work.right - px(cw) - margin;
            let cy = work.top + margin;
            let mw = 280;
            let mh = 46;
            let mx = work.right - px(mw) - margin;
            let my = cy + px(ch) + 10;

            let clock = format!(
                "[Rainmeter]\r\nUpdate=1000\r\nX={cx}\r\nY={cy}\r\nWidth={cw}\r\nHeight={ch}\r\nScale=1.0\r\nBackgroundColor=0,0,0,0\r\nCornerRadius=0\r\nBorderColor=0,0,0,0\r\nBorderWidth=0\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeasureTime]\r\nMeasure=Time\r\nFormat=%I:%M %p\r\n\r\n[MeasureDate]\r\nMeasure=Time\r\nFormat=%A, %B %d\r\n\r\n[MeterTime]\r\nMeter=String\r\nX=0\r\nY=4\r\nW={cw}\r\nH=52\r\nText=%MeasureTime%\r\nFontFace={f}\r\nFontSize=36\r\nFontWeight=Regular\r\nFontColor={tc}\r\nStringAlign=Right\r\n\r\n[MeterDate]\r\nMeter=String\r\nX=0\r\nY=56\r\nW={cw}\r\nH=20\r\nText=%MeasureDate%\r\nFontFace={f}\r\nFontSize=10.5\r\nFontWeight=Bold\r\nFontColor={sc}\r\nStringAlign=Right\r\n",
                f = look.font_face, tc = look.text_color, sc = look.subtext_color, ac = look.accent_color
            );
            let media = build_micro_media_pill(look, mx, my, mw, mh, true);
            let system = build_compact_system(look, work.left + margin, work.top + margin, 268, false);
            let devices = build_devices_card(look, work.left + margin, work.top + 160, 268, false);
            [("Clock", clock), ("Media", media), ("System", system), ("Devices", devices)]
        }
        "stealth-noir" => {
            // Borderless monospace clock top-left + sharp matte-black monochrome cards on right rail.
            let rw = 272;
            let rx = work.right - px(rw) - margin;
            let mut ry = work.top + margin;
            let clock = format!(
                "[Rainmeter]\r\nUpdate=1000\r\nX={x}\r\nY={y}\r\nWidth=280\r\nHeight=82\r\nScale=1.0\r\nBackgroundColor=0,0,0,0\r\nCornerRadius=0\r\nBorderColor=0,0,0,0\r\nBorderWidth=0\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeasureTime]\r\nMeasure=Time\r\nFormat=%I:%M %p\r\n\r\n[MeasureDate]\r\nMeasure=Time\r\nFormat=%A  %d.%m\r\n\r\n[MeterTime]\r\nMeter=String\r\nX=4\r\nY=4\r\nW=272\r\nH=46\r\nText=%MeasureTime%\r\nFontFace={f}\r\nFontSize=32\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Left\r\n\r\n[MeterDate]\r\nMeter=String\r\nX=6\r\nY=54\r\nW=264\r\nH=18\r\nText=%MeasureDate%\r\nFontFace={f}\r\nFontSize=10\r\nFontColor={sc}\r\nStringAlign=Left\r\n",
                x = work.left + margin, y = work.top + margin,
                f = look.font_face, tc = look.text_color, sc = look.subtext_color, ac = look.accent_color
            );
            let system = build_compact_system(look, rx, ry, rw, true);
            ry += px(124) + gap;
            let media = build_sleek_media_card(look, rx, ry, rw, true);
            ry += px(112) + gap;
            let devices = build_devices_card(look, rx, ry, rw, true);
            [("Clock", clock), ("Media", media), ("System", system), ("Devices", devices)]
        }
        "cyberpunk-hud" => {
            // Full tactical cyan HUD on right rail: live CPU graph System + seconds Clock + full EQ Media + Devices.
            let rw = 280;
            let rx = work.right - px(rw) - margin;
            let mut ry = work.top + margin;
            let system = build_hud_system(look, rx, ry, rw, true);
            ry += px(164) + gap;
            let clock = format!(
                "[Rainmeter]\r\nUpdate=1000\r\nX={rx}\r\nY={ry}\r\nWidth={rw}\r\nHeight=96\r\nScale=1.0\r\nBackgroundColor={bg}\r\nCornerRadius={rad}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeasureTime]\r\nMeasure=Time\r\nFormat=%H:%M:%S\r\n\r\n[MeasureDate]\r\nMeasure=Time\r\nFormat=%A  %Y-%m-%d\r\n\r\n[MeasureUptime]\r\nMeasure=Uptime\r\n\r\n[MeterTag]\r\nMeter=String\r\nX=14\r\nY=8\r\nW=140\r\nH=14\r\nText=TIME // LOCAL\r\nFontFace={f}\r\nFontSize=8\r\nFontWeight=Bold\r\nFontColor={ac}\r\nStringAlign=Left\r\n\r\n[MeterUp]\r\nMeter=String\r\nX=154\r\nY=8\r\nW=112\r\nH=14\r\nText=UP %MeasureUptime%\r\nFontFace={f}\r\nFontSize=8\r\nFontColor={sc}\r\nStringAlign=Right\r\n\r\n[MeterTime]\r\nMeter=String\r\nX=14\r\nY=24\r\nW=252\r\nH=42\r\nText=%MeasureTime%\r\nFontFace={f}\r\nFontSize=29\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Left\r\n\r\n[MeterDate]\r\nMeter=String\r\nX=14\r\nY=68\r\nW=252\r\nH=18\r\nText=%MeasureDate%\r\nFontFace={f}\r\nFontSize=9.5\r\nFontColor={sc}\r\nStringAlign=Left\r\n",
                bg = look.bg_color, rad = look.corner_radius, bd = look.border_color,
                f = look.font_face, tc = look.text_color, sc = look.subtext_color, ac = look.accent_color
            );
            ry += px(96) + gap;
            let media = build_full_eq_media_card(look, rx, ry, rw, true);
            ry += px(146) + gap;
            let devices = build_devices_card(look, rx, ry, rw, true);
            [("Clock", clock), ("Media", media), ("System", system), ("Devices", devices)]
        }
        "clean-workspace" => {
            // Left-edge calm productivity rail: Clock, Devices, System, Media.
            let lw = 272;
            let lx = work.left + margin;
            let mut ly = work.top + margin;
            let clock = build_clean_clock_card(look, lx, ly, lw);
            ly += px(84) + gap;
            let devices = build_devices_card(look, lx, ly, lw, true);
            ly += px(114) + gap;
            let system = build_compact_system(look, lx, ly, lw, true);
            ly += px(124) + gap;
            let media = build_sleek_media_card(look, lx, ly, lw, true);
            [("Clock", clock), ("Media", media), ("System", system), ("Devices", devices)]
        }
        _ => {
            // Frosted Glass (default): uniform 280px right-edge iOS glass stack.
            let rw = 280;
            let rx = work.right - px(rw) - margin;
            let mut ry = work.top + margin;
            let clock = build_clean_clock_card(look, rx, ry, rw);
            ry += px(84) + gap;
            let devices = build_devices_card(look, rx, ry, rw, true);
            ry += px(114) + gap;
            let media = build_sleek_media_card(look, rx, ry, rw, true);
            ry += px(112) + gap;
            let system = build_compact_system(look, rx, ry, rw, true);
            [("Clock", clock), ("Media", media), ("System", system), ("Devices", devices)]
        }
    }
}

fn build_clean_clock_card(look: &DesktopLook, x: i32, y: i32, w: i32) -> String {
    format!(
        "[Rainmeter]\r\nUpdate=1000\r\nX={x}\r\nY={y}\r\nWidth={w}\r\nHeight=84\r\nScale=1.0\r\nBackgroundColor={bg}\r\nCornerRadius={rad}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled=1\r\n\r\n[MeasureTime]\r\nMeasure=Time\r\nFormat=%H:%M\r\n\r\n[MeasureDate]\r\nMeasure=Time\r\nFormat=%A, %b %d\r\n\r\n[MeasureBat]\r\nMeasure=Battery\r\nType=Percent\r\n\r\n[MeterTime]\r\nMeter=String\r\nX=18\r\nY=8\r\nW=172\r\nH=46\r\nText=%MeasureTime%\r\nFontFace={f}\r\nFontSize=34\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Left\r\n\r\n[MeterBat]\r\nMeter=String\r\nX={bx}\r\nY=20\r\nW=66\r\nH=22\r\nText=%MeasureBat%%\r\nFontFace={f}\r\nFontSize=11\r\nFontWeight=Bold\r\nFontColor={ac}\r\nStringAlign=Right\r\n\r\n[MeterDate]\r\nMeter=String\r\nX=20\r\nY=54\r\nW={dw}\r\nH=20\r\nText=%MeasureDate%\r\nFontFace={f}\r\nFontSize=10.5\r\nFontColor={sc}\r\nStringAlign=Left\r\n",
        bx = w - 84, dw = w - 36,
        bg = look.bg_color, rad = look.corner_radius, bd = look.border_color,
        f = look.font_face, tc = look.text_color, sc = look.subtext_color, ac = look.accent_color
    )
}

fn build_micro_media_pill(look: &DesktopLook, x: i32, y: i32, w: i32, h: i32, enabled: bool) -> String {
    let en = if enabled { 1 } else { 0 };
    format!(
        "[Rainmeter]\r\nUpdate=1000\r\nX={x}\r\nY={y}\r\nWidth={w}\r\nHeight={h}\r\nScale=1.0\r\nBackgroundColor={bg}\r\nCornerRadius=22\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled={en}\r\n\r\n[MeasureTitle]\r\nMeasure=MediaTitle\r\n\r\n[MeasureArtist]\r\nMeasure=MediaArtist\r\n\r\n[MeterBtnPlay]\r\nMeter=Button\r\nX=8\r\nY=8\r\nW=30\r\nH=30\r\nAction=PlayPause\r\nIcon=PlayPause\r\nCornerRadius=15\r\nFillColor=255,255,255,28\r\nHoverColor=255,255,255,54\r\nIconColor={tc}\r\nDynamicColor=1\r\n\r\n[MeterTitle]\r\nMeter=String\r\nX=46\r\nY=7\r\nW={tw}\r\nH=17\r\nText=%MeasureTitle%\r\nFontFace={f}\r\nFontSize=9.5\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Left\r\n\r\n[MeterArtist]\r\nMeter=String\r\nX=46\r\nY=24\r\nW={tw}\r\nH=14\r\nText=%MeasureArtist%\r\nFontFace={f}\r\nFontSize=8\r\nFontColor={sc}\r\nStringAlign=Left\r\n\r\n[MeterBtnNext]\r\nMeter=Button\r\nX={nx}\r\nY=8\r\nW=30\r\nH=30\r\nAction=Next\r\nIcon=Next\r\nCornerRadius=15\r\nFillColor=255,255,255,18\r\nHoverColor=255,255,255,44\r\nIconColor={tc}\r\nDynamicColor=0\r\n",
        tw = w - 92, nx = w - 38,
        bg = look.bg_color, bd = look.border_color,
        f = look.font_face, tc = look.text_color, sc = look.subtext_color, ac = look.accent_color
    )
}

fn build_sleek_media_card(look: &DesktopLook, x: i32, y: i32, w: i32, enabled: bool) -> String {
    let en = if enabled { 1 } else { 0 };
    format!(
        "[Rainmeter]\r\nUpdate=1000\r\nX={x}\r\nY={y}\r\nWidth={w}\r\nHeight=112\r\nScale=1.0\r\nBackgroundColor={bg}\r\nCornerRadius={rad}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled={en}\r\n\r\n[MeasureTitle]\r\nMeasure=MediaTitle\r\n\r\n[MeasureArtist]\r\nMeasure=MediaArtist\r\n\r\n[MeasureStatus]\r\nMeasure=MediaStatus\r\n\r\n[MeterCover]\r\nMeter=CoverArt\r\nX=14\r\nY=14\r\nW=62\r\nH=62\r\nCornerRadius=12\r\nBackColor=255,255,255,18\r\nBorderColor=255,255,255,46\r\nBorderWidth=1\r\nDynamicBorder=1\r\n\r\n[MeterHeader]\r\nMeter=String\r\nX=86\r\nY=14\r\nW={tw}\r\nH=14\r\nText=Now Playing\r\nFontFace={f}\r\nFontSize=8\r\nFontWeight=Bold\r\nFontColor={sc}\r\nStringAlign=Left\r\n\r\n[MeterTitle]\r\nMeter=String\r\nX=86\r\nY=30\r\nW={tw}\r\nH=20\r\nText=%MeasureTitle%\r\nFontFace={f}\r\nFontSize=11\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Left\r\n\r\n[MeterArtist]\r\nMeter=String\r\nX=86\r\nY=50\r\nW={tw}\r\nH=16\r\nText=%MeasureArtist%\r\nFontFace={f}\r\nFontSize=9\r\nFontColor={sc}\r\nStringAlign=Left\r\n\r\n[MeterBtnPrev]\r\nMeter=Button\r\nX=86\r\nY=74\r\nW=46\r\nH=26\r\nAction=Prev\r\nIcon=Prev\r\nCornerRadius=8\r\nFillColor=255,255,255,20\r\nHoverColor=255,255,255,44\r\nIconColor={tc}\r\nDynamicColor=1\r\n\r\n[MeterBtnPlay]\r\nMeter=Button\r\nX=138\r\nY=74\r\nW=58\r\nH=26\r\nAction=PlayPause\r\nIcon=PlayPause\r\nCornerRadius=8\r\nFillColor=56,189,248,215\r\nHoverColor=56,189,248,255\r\nIconColor=14,17,26,255\r\nDynamicColor=1\r\n\r\n[MeterBtnNext]\r\nMeter=Button\r\nX=202\r\nY=74\r\nW=46\r\nH=26\r\nAction=Next\r\nIcon=Next\r\nCornerRadius=8\r\nFillColor=255,255,255,20\r\nHoverColor=255,255,255,44\r\nIconColor={tc}\r\nDynamicColor=1\r\n",
        tw = w - 100,
        bg = look.bg_color, rad = look.corner_radius, bd = look.border_color,
        f = look.font_face, tc = look.text_color, sc = look.subtext_color, ac = look.accent_color
    )
}

fn build_full_eq_media_card(look: &DesktopLook, x: i32, y: i32, w: i32, enabled: bool) -> String {
    let en = if enabled { 1 } else { 0 };
    format!(
        "[Rainmeter]\r\nUpdate=1000\r\nX={x}\r\nY={y}\r\nWidth={w}\r\nHeight=146\r\nScale=1.0\r\nBackgroundColor={bg}\r\nCornerRadius={rad}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled={en}\r\n\r\n[MeasureTitle]\r\nMeasure=MediaTitle\r\n\r\n[MeasureArtist]\r\nMeasure=MediaArtist\r\n\r\n[MeterCover]\r\nMeter=CoverArt\r\nX=12\r\nY=12\r\nW=48\r\nH=48\r\nCornerRadius=4\r\nBackColor=255,255,255,14\r\nBorderColor={bd}\r\nBorderWidth=1\r\nDynamicBorder=1\r\n\r\n[MeterHeader]\r\nMeter=String\r\nX=68\r\nY=10\r\nW={tw}\r\nH=14\r\nText=AUDIO FREQUENCY\r\nFontFace={f}\r\nFontSize=8\r\nFontWeight=Bold\r\nFontColor={ac}\r\nStringAlign=Left\r\n\r\n[MeterTitle]\r\nMeter=String\r\nX=68\r\nY=24\r\nW={tw}\r\nH=18\r\nText=%MeasureTitle%\r\nFontFace={f}\r\nFontSize=10\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Left\r\n\r\n[MeterArtist]\r\nMeter=String\r\nX=68\r\nY=42\r\nW={tw}\r\nH=15\r\nText=%MeasureArtist%\r\nFontFace={f}\r\nFontSize=8.5\r\nFontColor={sc}\r\nStringAlign=Left\r\n\r\n[MeterWave]\r\nMeter=AudioBands\r\nX=12\r\nY=66\r\nW={ww}\r\nH=38\r\nBackColor=255,255,255,10\r\nBassColor={ac}\r\nVoiceColor={tc}\r\nOthersColor={sc}\r\nLabelColor={sc}\r\nDynamicColor=0\r\nShowLabels=1\r\n\r\n[MeterBtnPrev]\r\nMeter=Button\r\nX=12\r\nY=110\r\nW=76\r\nH=26\r\nAction=Prev\r\nIcon=Prev\r\nCornerRadius=4\r\nFillColor=34,211,238,24\r\nHoverColor=34,211,238,54\r\nIconColor={tc}\r\nDynamicColor=0\r\n\r\n[MeterBtnPlay]\r\nMeter=Button\r\nX=94\r\nY=110\r\nW=92\r\nH=26\r\nAction=PlayPause\r\nIcon=PlayPause\r\nCornerRadius=4\r\nFillColor={ac}\r\nHoverColor={ac}\r\nIconColor=6,12,24,255\r\nDynamicColor=0\r\n\r\n[MeterBtnNext]\r\nMeter=Button\r\nX=192\r\nY=110\r\nW=76\r\nH=26\r\nAction=Next\r\nIcon=Next\r\nCornerRadius=4\r\nFillColor=34,211,238,24\r\nHoverColor=34,211,238,54\r\nIconColor={tc}\r\nDynamicColor=0\r\n",
        tw = w - 80, ww = w - 24,
        bg = look.bg_color, rad = look.corner_radius, bd = look.border_color,
        f = look.font_face, tc = look.text_color, sc = look.subtext_color, ac = look.accent_color
    )
}

fn build_compact_system(look: &DesktopLook, x: i32, y: i32, w: i32, enabled: bool) -> String {
    let en = if enabled { 1 } else { 0 };
    format!(
        "[Rainmeter]\r\nUpdate=1000\r\nX={x}\r\nY={y}\r\nWidth={w}\r\nHeight=124\r\nScale=1.0\r\nBackgroundColor={bg}\r\nCornerRadius={rad}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled={en}\r\n\r\n[MeasureCpu]\r\nMeasure=CPU\r\n\r\n[MeasureRam]\r\nMeasure=RAM\r\nType=Percent\r\n\r\n[MeasureNetIn]\r\nMeasure=NetIn\r\nUnit=AutoBits\r\n\r\n[MeasureNetOut]\r\nMeasure=NetOut\r\nUnit=AutoBits\r\n\r\n[MeasureNetName]\r\nMeasure=NetName\r\n\r\n[MeterTitle]\r\nMeter=String\r\nX=16\r\nY=10\r\nW=120\r\nH=16\r\nText=SYSTEM\r\nFontFace={f}\r\nFontSize=8.5\r\nFontWeight=Bold\r\nFontColor={sc}\r\nStringAlign=Left\r\n\r\n[MeterCpuLabel]\r\nMeter=String\r\nX=16\r\nY=30\r\nW=60\r\nH=16\r\nText=CPU\r\nFontFace={f}\r\nFontSize=9\r\nFontColor={sc}\r\n\r\n[MeterCpuVal]\r\nMeter=String\r\nX={vx}\r\nY=30\r\nW=68\r\nH=16\r\nText=%MeasureCpu%%\r\nFontFace={f}\r\nFontSize=9\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Right\r\n\r\n[MeterCpuBar]\r\nMeter=Bar\r\nMeasureName=MeasureCpu\r\nX=16\r\nY=48\r\nW={bw}\r\nH=5\r\nBarColor={ac}\r\nBackColor=255,255,255,26\r\nCornerRadius=3\r\n\r\n[MeterRamLabel]\r\nMeter=String\r\nX=16\r\nY=60\r\nW=60\r\nH=16\r\nText=RAM\r\nFontFace={f}\r\nFontSize=9\r\nFontColor={sc}\r\n\r\n[MeterRamVal]\r\nMeter=String\r\nX={vx}\r\nY=60\r\nW=68\r\nH=16\r\nText=%MeasureRam%%\r\nFontFace={f}\r\nFontSize=9\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Right\r\n\r\n[MeterRamBar]\r\nMeter=Bar\r\nMeasureName=MeasureRam\r\nX=16\r\nY=78\r\nW={bw}\r\nH=5\r\nBarColor={ac}\r\nBackColor=255,255,255,26\r\nCornerRadius=3\r\n\r\n[MeterNet]\r\nMeter=String\r\nX=16\r\nY=94\r\nW={bw}\r\nH=18\r\nText=%MeasureNetName%  ↓ %MeasureNetIn%  ↑ %MeasureNetOut%\r\nFontFace={f}\r\nFontSize=8.5\r\nFontColor={sc}\r\nStringAlign=Left\r\n",
        vx = w - 84, bw = w - 32,
        bg = look.bg_color, rad = look.corner_radius, bd = look.border_color,
        f = look.font_face, tc = look.text_color, sc = look.subtext_color, ac = look.accent_color
    )
}

fn build_hud_system(look: &DesktopLook, x: i32, y: i32, w: i32, enabled: bool) -> String {
    let en = if enabled { 1 } else { 0 };
    format!(
        "[Rainmeter]\r\nUpdate=1000\r\nX={x}\r\nY={y}\r\nWidth={w}\r\nHeight=164\r\nScale=1.0\r\nBackgroundColor={bg}\r\nCornerRadius={rad}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled={en}\r\n\r\n[MeasureCpu]\r\nMeasure=CPU\r\n\r\n[MeasureRam]\r\nMeasure=RAM\r\nType=Percent\r\n\r\n[MeasureNetIn]\r\nMeasure=NetIn\r\nUnit=AutoBits\r\n\r\n[MeasureNetOut]\r\nMeasure=NetOut\r\nUnit=AutoBits\r\n\r\n[MeterTitle]\r\nMeter=String\r\nX=14\r\nY=8\r\nW=160\r\nH=15\r\nText=SYSTEM TELEMETRY\r\nFontFace={f}\r\nFontSize=8.5\r\nFontWeight=Bold\r\nFontColor={ac}\r\n\r\n[MeterCpuVal]\r\nMeter=String\r\nX={vx}\r\nY=8\r\nW=72\r\nH=15\r\nText=CPU %MeasureCpu%%\r\nFontFace={f}\r\nFontSize=8.5\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Right\r\n\r\n[MeterCpuGraph]\r\nMeter=Graph\r\nMeasureName=MeasureCpu\r\nX=14\r\nY=28\r\nW={bw}\r\nH=46\r\nLineColor={ac}\r\nFillColor=34,211,238,48\r\nBackColor=255,255,255,10\r\nLineWidth=1.5\r\nHistorySize=48\r\nAutoScale=0\r\n\r\n[MeterRamLabel]\r\nMeter=String\r\nX=14\r\nY=82\r\nW=80\r\nH=16\r\nText=MEMORY\r\nFontFace={f}\r\nFontSize=8.5\r\nFontColor={sc}\r\n\r\n[MeterRamVal]\r\nMeter=String\r\nX={vx}\r\nY=82\r\nW=72\r\nH=16\r\nText=%MeasureRam%%\r\nFontFace={f}\r\nFontSize=8.5\r\nFontWeight=Bold\r\nFontColor={tc}\r\nStringAlign=Right\r\n\r\n[MeterRamBar]\r\nMeter=Bar\r\nMeasureName=MeasureRam\r\nX=14\r\nY=100\r\nW={bw}\r\nH=6\r\nBarColor={ac}\r\nBackColor=255,255,255,20\r\nCornerRadius=2\r\n\r\n[MeterNet]\r\nMeter=String\r\nX=14\r\nY=118\r\nW={bw}\r\nH=16\r\nText=NET  ↓ %MeasureNetIn%   ↑ %MeasureNetOut%\r\nFontFace={f}\r\nFontSize=8.5\r\nFontColor={sc}\r\n\r\n[MeterStatus]\r\nMeter=String\r\nX=14\r\nY=138\r\nW={bw}\r\nH=14\r\nText=STATUS // ONLINE\r\nFontFace={f}\r\nFontSize=7.5\r\nFontWeight=Bold\r\nFontColor={ac}\r\n",
        vx = w - 86, bw = w - 28,
        bg = look.bg_color, rad = look.corner_radius, bd = look.border_color,
        f = look.font_face, tc = look.text_color, sc = look.subtext_color, ac = look.accent_color
    )
}

fn build_devices_card(look: &DesktopLook, x: i32, y: i32, w: i32, enabled: bool) -> String {
    let en = if enabled { 1 } else { 0 };
    format!(
        "[Rainmeter]\r\nUpdate=2000\r\nX={x}\r\nY={y}\r\nWidth={w}\r\nHeight=114\r\nScale=1.0\r\nBackgroundColor={bg}\r\nCornerRadius={rad}\r\nBorderColor={bd}\r\nBorderWidth=1\r\nFontFace={f}\r\nTextColor={tc}\r\nSubTextColor={sc}\r\nAccentColor={ac}\r\nPosition=Desktop\r\nDraggable=1\r\nClickThrough=0\r\nEnabled={en}\r\n\r\n[MeterTitle]\r\nMeter=String\r\nX=16\r\nY=10\r\nW={bw}\r\nH=16\r\nText=Connected Devices\r\nFontFace={f}\r\nFontSize=9\r\nFontWeight=Bold\r\nFontColor={sc}\r\nStringAlign=Left\r\n\r\n[MeterDevices]\r\nMeter=DeviceBatteries\r\nX=12\r\nY=30\r\nW={dw}\r\nH=78\r\nCols=3\r\nMaxDevices=3\r\nRingWidth=3.5\r\nTrackColor=255,255,255,34\r\nTextColor={tc}\r\nSubColor={sc}\r\n",
        bw = w - 32, dw = w - 24,
        bg = look.bg_color, rad = look.corner_radius, bd = look.border_color,
        f = look.font_face, tc = look.text_color, sc = look.subtext_color, ac = look.accent_color
    )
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
    fn all_widget_variants_parse_cleanly_at_all_sizes() {
        assert_eq!(WIDGET_VARIANTS.len(), 28);
        let expected = [
            (WidgetSize::Small, BENTO_COL_W, BENTO_H_SMALL),
            (WidgetSize::Medium, BENTO_COL_W, BENTO_H_MEDIUM),
            (WidgetSize::Large, BENTO_COL_W, BENTO_H_LARGE),
            (WidgetSize::ExtraLarge, BENTO_W_XL, BENTO_H_XL),
        ];
        // Verify A4->A3->A2 Bento stacking identities
        assert_eq!(BENTO_H_SMALL * 2 + BENTO_GAP, BENTO_H_MEDIUM);
        assert_eq!(BENTO_H_MEDIUM * 2 + BENTO_GAP, BENTO_H_LARGE);
        assert_eq!(BENTO_COL_W * 2 + BENTO_GAP, BENTO_W_XL);
        assert_eq!(BENTO_H_MEDIUM + BENTO_GAP + BENTO_H_SMALL, BENTO_H_XL);

        for v in WIDGET_VARIANTS {
            for (sz, exp_w, exp_h) in expected {
                let (skin_name, ini) =
                    build_widget_variant_ini(v, sz, 1200, 700, 1.25, None).expect("variant ini");
                let parsed = crate::ini::parse_skin_ini(skin_name, Path::new("v.ini"), &ini);
                assert!(parsed.enabled, "{} {:?} should be enabled", v.id, sz);
                assert_eq!(parsed.x, 1200);
                assert_eq!(parsed.y, 700);
                assert_eq!(parsed.width, exp_w, "{} {:?} width mismatch", v.id, sz);
                assert_eq!(parsed.height, exp_h, "{} {:?} height mismatch", v.id, sz);
                assert!((parsed.scale - 1.25).abs() < 0.01);
                assert!(!parsed.meters.is_empty(), "{} {:?} has no meters", v.id, sz);
                for (mi, m) in parsed.meters.iter().enumerate() {
                    assert!(
                        m.x < parsed.width as f32 && m.y < parsed.height as f32,
                        "{} {:?} meter #{mi} leaked outside canvas ({}, {}) vs ({}x{})",
                        v.id,
                        sz,
                        m.x,
                        m.y,
                        parsed.width,
                        parsed.height
                    );
                }
            }
        }
    }

    #[test]
    fn per_element_widget_color_slots_update_independently() {
        let v = WIDGET_VARIANTS.iter().find(|v| v.id == "clock-cozy").unwrap();
        let (_, ini) = build_widget_variant_ini(v, WidgetSize::Medium, 10, 20, 1.0, None).unwrap();
        let ini2 = apply_widget_color_slot_to_ini(&ini, WidgetColorSlot::Primary, [255, 80, 40, 255]);
        let ini3 = apply_widget_color_slot_to_ini(&ini2, WidgetColorSlot::Secondary, [40, 200, 255, 220]);
        let ini4 = apply_widget_color_slot_to_ini(&ini3, WidgetColorSlot::Background, [12, 16, 28, 180]);
        let ini5 = apply_widget_color_slot_to_ini(&ini4, WidgetColorSlot::Border, [255, 255, 255, 90]);
        let c = read_widget_colors_from_ini(&ini5);
        assert_eq!(c.primary, [255, 80, 40, 255]);
        assert_eq!(c.secondary, [40, 200, 255, 220]);
        assert_eq!(c.background, [12, 16, 28, 180]);
        assert_eq!(c.border, [255, 255, 255, 90]);
    }

    #[test]
    fn color_wheel_samples_center_white_and_outer_hues() {
        let w = render_color_wheel_thumb(64);
        assert_eq!(w.width, 64);
        assert_eq!(w.pbgra.len(), 64 * 64 * 4);
        assert_eq!(sample_color_wheel(0.0, 0.0), Some((255, 255, 255)));
        assert_eq!(sample_color_wheel(1.0, 0.0), Some((255, 0, 0)));
        assert_eq!(sample_color_wheel(1.5, 0.0), None);
    }

    #[test]
    fn wallpaper_palette_adapts_for_light_and_dark_thumbs() {
        let light = render_shader_thumb("ZenSand.hlsl", 64, 40);
        let dark = render_shader_thumb("CyberGrid.hlsl", 64, 40);
        let p_light = extract_wallpaper_palette(&light);
        let p_dark = extract_wallpaper_palette(&dark);
        assert!(p_light.is_light, "ZenSand should be detected as light");
        assert!(!p_dark.is_light, "CyberGrid should be detected as dark");
        assert_ne!(p_light.text_color, p_dark.text_color);
    }

    #[test]
    fn all_look_widget_variants_parse_cleanly() {
        let work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1152,
        };
        for look in DESKTOP_LOOKS {
            let skins = build_look_skins(look, work, 1.25);
            assert_eq!(skins.len(), 4);
            for (name, ini) in skins {
                let parsed = crate::ini::parse_skin_ini(name, Path::new("test.ini"), &ini);
                assert!(parsed.width >= 200, "{} {} width too small", look.id, name);
                assert!(parsed.height >= 40, "{} {} height too small", look.id, name);
                assert!(!parsed.meters.is_empty(), "{} {} has no meters", look.id, name);
            }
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
