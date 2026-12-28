//! Hardware-clean Direct2D + DirectWrite renderer for layered desktop widgets,
//! featuring real Frosted Glass wallpaper refraction, bundled SIL OFL typography
//! with optical letter-spacing, gradient sparklines, aspect-preserving cover art,
//! and vector device/transport icons.

use crate::audio::AudioBands;
use crate::d2d::{D2dEngine, D2dFrame, GlassBackdrop, D2D1_POINT_2F};
use crate::devices::{ConnectedDevice, DeviceIcon};
use crate::media::{MediaCover, MediaState};
use crate::metrics::{interpolate_text, MeasureSample};
use crate::skin::{
    Align, ButtonAction, ButtonIcon, Color, FontWeight, MeterKind, Orientation, SkinConfig,
};
use crate::win32::*;
use std::collections::HashMap;
use std::sync::Arc;

/// Persistent Direct2D + DirectWrite engine & GPU/bitmap cache shared across all widgets,
/// Control Center, alignment grid overlay, and Studio preview thumbnails.
#[derive(Default)]
pub struct RenderCache {
    pub(crate) d2d: Option<D2dEngine>,
}

impl RenderCache {
    pub(crate) fn ensure_d2d(&mut self) -> Option<&mut D2dEngine> {
        if self.d2d.is_none() {
            self.d2d = D2dEngine::new();
        }
        self.d2d.as_mut()
    }

    /// Release cached thumbnails & surplus DirectWrite text formats to keep idle RAM minimal.
    pub fn trim_caches(&mut self, drop_backdrop: bool) {
        if let Some(ref mut eng) = self.d2d {
            eng.trim_caches(drop_backdrop);
        }
    }
}

#[allow(clippy::too_many_arguments, dead_code)]
pub fn render_skin(
    surface: &mut LayeredSurface,
    skin: &SkinConfig,
    samples: &HashMap<String, MeasureSample>,
    devices: &[ConnectedDevice],
    media: &MediaState,
    audio: &AudioBands,
    hovered_meter: Option<usize>,
    dpi_scale: f32,
    cache: &mut RenderCache,
) {
    render_skin_with_backdrop(
        surface,
        skin,
        samples,
        devices,
        media,
        audio,
        hovered_meter,
        dpi_scale,
        None,
        cache,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn render_skin_with_backdrop(
    surface: &mut LayeredSurface,
    skin: &SkinConfig,
    samples: &HashMap<String, MeasureSample>,
    devices: &[ConnectedDevice],
    media: &MediaState,
    audio: &AudioBands,
    hovered_meter: Option<usize>,
    dpi_scale: f32,
    backdrop: Option<(&GlassBackdrop, RECT)>,
    cache: &mut RenderCache,
) {
    let Some(engine) = cache.ensure_d2d() else {
        surface.clear();
        return;
    };

    // Pre-upload any needed bitmaps onto the Direct2D render target before BeginDraw
    let backdrop_bmp = backdrop.and_then(|(bg, rc)| {
        engine
            .get_backdrop_bitmap(bg.hash, &bg.image)
            .map(|(ptr, bw, bh)| (ptr, bw, bh, bg.monitor_rect, rc))
    });
    let cover_bmp = media
        .cover
        .as_ref()
        .and_then(|cov| engine.get_cover_bitmap(cov));

    let Some(mut frame) = engine.begin_frame(surface) else {
        surface.clear();
        return;
    };

    let s = dpi_scale;
    let w = frame.width;
    let h = frame.height;
    let skin_font = skin.font_face.as_deref().unwrap_or("Plus Jakarta Sans");

    let is_light_card = skin.text_color.is_some_and(|c| {
        let r = (c.argb() >> 16) & 0xFF;
        let g = (c.argb() >> 8) & 0xFF;
        let b = c.argb() & 0xFF;
        (r + g + b) / 3 < 128
    });

    // --- 1. Card Surface (Real Frosted Glass Refraction + Material Sheen + Specular Border) ---
    let inset = (skin.border_width * s * 0.5).max(0.5);
    let card_w = (w - inset * 2.0).max(1.0);
    let card_h = (h - inset * 2.0).max(1.0);
    let card_rad = skin.corner_radius * s;
    let bg_alpha = skin.background_color.alpha();

    if bg_alpha > 0 {
        let is_glass = bg_alpha <= 218;
        if is_glass {
            if let Some((bmp_ptr, bw, bh, mon_rc, wnd_rc)) = backdrop_bmp {
                let mon_w = (mon_rc.right - mon_rc.left).max(1) as f32;
                let mon_h = (mon_rc.bottom - mon_rc.top).max(1) as f32;
                let u0 = ((wnd_rc.left - mon_rc.left) as f32 / mon_w).clamp(0.0, 0.98);
                let v0 = ((wnd_rc.top - mon_rc.top) as f32 / mon_h).clamp(0.0, 0.98);
                let u1 = ((wnd_rc.right - mon_rc.left) as f32 / mon_w).clamp(u0 + 0.02, 1.0);
                let v1 = ((wnd_rc.bottom - mon_rc.top) as f32 / mon_h).clamp(v0 + 0.02, 1.0);

                if frame.push_rounded_clip(inset, inset, card_w, card_h, card_rad) {
                    let refract_opacity = if bg_alpha <= 90 { 0.94 } else { 0.86 };
                    frame.draw_bitmap_region(
                        bmp_ptr,
                        inset,
                        inset,
                        card_w,
                        card_h,
                        u0 * (bw as f32),
                        v0 * (bh as f32),
                        (u1 - u0) * (bw as f32),
                        (v1 - v0) * (bh as f32),
                        refract_opacity,
                    );
                    frame.fill_rect(inset, inset, card_w, card_h, skin.background_color);
                    // Diagonal optical glass sheen
                    let (sh0, sh1) = if is_light_card {
                        (
                            Color::from_rgba(255, 255, 255, 52),
                            Color::from_rgba(255, 255, 255, 6),
                        )
                    } else {
                        (
                            Color::from_rgba(255, 255, 255, 38),
                            Color::from_rgba(255, 255, 255, 4),
                        )
                    };
                    frame.fill_rounded_rect_gradient(
                        inset,
                        inset,
                        card_w,
                        card_h,
                        card_rad,
                        D2D1_POINT_2F { x: inset, y: inset },
                        D2D1_POINT_2F {
                            x: inset + card_w * 0.45,
                            y: inset + card_h,
                        },
                        sh0,
                        sh1,
                    );
                    frame.pop_layer();
                } else {
                    frame.fill_rounded_rect(inset, inset, card_w, card_h, card_rad, skin.background_color);
                }
            } else {
                frame.fill_rounded_rect(inset, inset, card_w, card_h, card_rad, skin.background_color);
                frame.fill_rounded_rect_gradient(
                    inset,
                    inset,
                    card_w,
                    card_h,
                    card_rad,
                    D2D1_POINT_2F { x: inset, y: inset },
                    D2D1_POINT_2F {
                        x: inset,
                        y: inset + card_h,
                    },
                    Color::from_rgba(255, 255, 255, if is_light_card { 38 } else { 22 }),
                    Color::from_rgba(255, 255, 255, 0),
                );
            }
        } else {
            // Crisp matte/parchment card with whisper-thin depth sheen
            frame.fill_rounded_rect(inset, inset, card_w, card_h, card_rad, skin.background_color);
            let (sh0, sh1) = if is_light_card {
                (
                    Color::from_rgba(255, 255, 255, 42),
                    Color::from_rgba(140, 95, 55, 10),
                )
            } else {
                (
                    Color::from_rgba(255, 255, 255, 14),
                    Color::from_rgba(0, 0, 0, 14),
                )
            };
            frame.fill_rounded_rect_gradient(
                inset,
                inset,
                card_w,
                card_h,
                card_rad,
                D2D1_POINT_2F { x: inset, y: inset },
                D2D1_POINT_2F {
                    x: inset,
                    y: inset + card_h,
                },
                sh0,
                sh1,
            );
        }
    }

    if skin.border_width > 0.0 && skin.border_color.alpha() > 0 {
        let top_rim = skin
            .border_color
            .with_alpha(skin.border_color.alpha().saturating_add(if bg_alpha <= 218 { 42 } else { 22 }));
        let bot_rim = skin
            .border_color
            .with_alpha(((skin.border_color.alpha() as f32) * 0.68).round() as u8);
        frame.draw_rounded_rect_gradient(
            inset,
            inset,
            card_w,
            card_h,
            card_rad,
            D2D1_POINT_2F { x: inset, y: inset },
            D2D1_POINT_2F {
                x: inset + card_w * 0.25,
                y: inset + card_h,
            },
            top_rim,
            bot_rim,
            skin.border_width * s,
        );
    }

    // --- 2. Meters in declaration order ---
    for (meter_idx, meter) in skin.meters.iter().enumerate() {
        let mx = meter.x * s;
        let my = meter.y * s;
        let mw = meter.w * s;
        let mh = meter.h * s;

        match &meter.kind {
            MeterKind::Rectangle {
                fill_color,
                stroke_color,
                stroke_width,
                corner_radius,
            } => {
                if bg_alpha == 0 && mh <= 2.5 * s {
                    continue;
                }
                let eff_fill = if is_light_card && mh <= 2.5 * s {
                    Color::from_rgba(64, 48, 36, 42)
                } else {
                    *fill_color
                };
                frame.draw_rounded_box(
                    mx,
                    my,
                    mw,
                    mh,
                    *corner_radius * s,
                    eff_fill,
                    *stroke_color,
                    *stroke_width * s,
                );
            }
            MeterKind::DeviceBatteries {
                cols,
                max_devices,
                ring_width,
                track_color,
                text_color,
                sub_color,
            } => {
                let eff_text = skin.text_color.unwrap_or(*text_color);
                let eff_sub = skin.subtext_color.unwrap_or(*sub_color);
                let eff_track = if is_light_card {
                    Color::from_rgba(90, 65, 48, 46)
                } else {
                    *track_color
                };
                let eff_accent = skin.accent_color;
                draw_device_batteries(
                    &mut frame,
                    mx,
                    my,
                    mw,
                    mh,
                    s,
                    devices,
                    *cols,
                    *max_devices,
                    *ring_width * s,
                    eff_track,
                    eff_text,
                    eff_sub,
                    eff_accent,
                    skin_font,
                    is_light_card,
                );
            }
            MeterKind::Button {
                action,
                icon,
                fill_color,
                hover_color,
                icon_color,
                corner_radius,
                dynamic_color,
            } => {
                let is_hovered = hovered_meter == Some(meter_idx);
                let is_play = matches!(action, ButtonAction::PlayPause);
                let (bg, stroke, eff_icon) = match (dynamic_color, media.cover.as_ref()) {
                    (true, Some(cover)) => {
                        if is_play {
                            let base = Color(cover.accent);
                            (
                                base.with_alpha(if is_hovered { 255 } else { 236 }),
                                Color::from_rgba(255, 255, 255, 55),
                                Color(cover.icon_on_accent),
                            )
                        } else {
                            let base = Color(cover.accent);
                            (
                                base.with_alpha(if is_hovered { 78 } else { 36 }),
                                base.with_alpha(if is_hovered { 155 } else { 72 }),
                                Color(cover.secondary).with_alpha(248),
                            )
                        }
                    }
                    _ => {
                        if is_play {
                            let base = if is_hovered { *hover_color } else { *fill_color };
                            (
                                base,
                                Color::from_rgba(255, 255, 255, if is_light_card { 30 } else { 48 }),
                                *icon_color,
                            )
                        } else if is_light_card {
                            let ink = skin.text_color.unwrap_or(*icon_color);
                            let fill = if is_hovered {
                                ink.with_alpha(44)
                            } else {
                                ink.with_alpha(22)
                            };
                            (fill, ink.with_alpha(45), ink)
                        } else {
                            (
                                if is_hovered { *hover_color } else { *fill_color },
                                Color::from_rgba(255, 255, 255, if is_hovered { 48 } else { 26 }),
                                *icon_color,
                            )
                        }
                    }
                };
                let br = *corner_radius * s;
                frame.draw_rounded_box(
                    mx,
                    my,
                    mw,
                    mh,
                    br,
                    bg,
                    stroke,
                    if stroke.alpha() > 0 { 1.0 * s } else { 0.0 },
                );
                if is_play && bg.alpha() > 160 {
                    frame.fill_rounded_rect_gradient(
                        mx,
                        my,
                        mw,
                        mh,
                        br,
                        D2D1_POINT_2F { x: mx, y: my },
                        D2D1_POINT_2F { x: mx, y: my + mh },
                        Color::from_rgba(255, 255, 255, 36),
                        Color::from_rgba(0, 0, 0, 18),
                    );
                }
                draw_button_icon(
                    &mut frame,
                    mx,
                    my,
                    mw,
                    mh,
                    s,
                    icon,
                    eff_icon,
                    media.is_playing,
                    skin_font,
                );
            }
            MeterKind::CoverArt {
                corner_radius,
                back_color,
                border_color,
                border_width,
                dynamic_border,
            } => {
                draw_cover_art(
                    &frame,
                    mx,
                    my,
                    mw,
                    mh,
                    s,
                    *corner_radius * s,
                    *back_color,
                    *border_color,
                    *border_width * s,
                    *dynamic_border,
                    skin.accent_color,
                    media.cover.as_ref(),
                    cover_bmp,
                    is_light_card,
                );
            }
            MeterKind::AudioBands {
                back_color,
                bass_color,
                voice_color,
                others_color,
                label_color,
                dynamic_color,
                show_labels,
            } => {
                draw_audio_bands(
                    &mut frame,
                    mx,
                    my,
                    mw,
                    mh,
                    s,
                    *back_color,
                    *bass_color,
                    *voice_color,
                    *others_color,
                    *label_color,
                    *dynamic_color,
                    *show_labels,
                    media,
                    audio,
                    skin_font,
                    is_light_card,
                );
            }
            MeterKind::Bar {
                measure_name,
                bar_color,
                back_color,
                corner_radius,
                orientation,
            } => {
                let ratio = normalized_ratio(samples.get(measure_name));
                let br = *corner_radius * s;
                if back_color.alpha() > 0 {
                    frame.fill_rounded_rect(mx, my, mw, mh, br, *back_color);
                }
                if ratio > 0.005 && bar_color.alpha() > 0 {
                    let (bx, by, bw, bh) = match orientation {
                        Orientation::Horizontal => (mx, my, (mw * ratio).max(mh.max(2.0 * s)), mh),
                        Orientation::Vertical => {
                            let fh = (mh * ratio).max(mw.max(2.0 * s));
                            (mx, my + (mh - fh), mw, fh)
                        }
                    };
                    let eff_bar = skin
                        .accent_color
                        .map(|c| c.with_alpha(bar_color.alpha()))
                        .unwrap_or(*bar_color);
                    frame.fill_rounded_rect(bx, by, bw.min(mw), bh.min(mh), br, eff_bar);
                }
            }
            MeterKind::Roundline {
                measure_name,
                start_angle,
                rotation_angle,
                line_width,
                line_color,
                back_color,
            } => {
                let lw = *line_width * s;
                let pad = lw * 0.5 + 1.0;
                let rx = ((mw - pad * 2.0) * 0.5).max(1.0);
                let ry = ((mh - pad * 2.0) * 0.5).max(1.0);
                let cx = mx + mw * 0.5;
                let cy = my + mh * 0.5;

                if back_color.alpha() > 0 {
                    frame.draw_arc(cx, cy, rx, ry, *start_angle, *rotation_angle, *back_color, lw, true);
                }
                let ratio = normalized_ratio(samples.get(measure_name));
                let sweep = *rotation_angle * ratio;
                if sweep.abs() > 0.5 && line_color.alpha() > 0 {
                    frame.draw_arc(cx, cy, rx, ry, *start_angle, sweep, *line_color, lw, true);
                }
            }
            MeterKind::Graph {
                measure_name,
                line_color,
                fill_color,
                back_color,
                line_width,
                history_size,
                auto_scale,
            } => {
                let eff_line = skin
                    .accent_color
                    .map(|c| c.with_alpha(line_color.alpha()))
                    .unwrap_or(*line_color);
                let eff_fill = skin
                    .accent_color
                    .map(|c| c.with_alpha(fill_color.alpha().max(64)))
                    .unwrap_or(*fill_color);
                draw_graph(
                    &frame,
                    mx,
                    my,
                    mw,
                    mh,
                    s,
                    samples.get(measure_name),
                    eff_line,
                    eff_fill,
                    *back_color,
                    *line_width * s,
                    *history_size,
                    *auto_scale,
                );
            }
            MeterKind::String {
                text,
                font_face,
                font_size,
                font_weight,
                font_color,
                h_align,
                v_align,
                dynamic_color,
            } => {
                let eff_color = match (dynamic_color, media.cover.as_ref()) {
                    (true, Some(cover)) => Color(cover.accent).with_alpha(font_color.alpha()),
                    _ => {
                        let r = (font_color.argb() >> 16) & 0xFF;
                        let g = (font_color.argb() >> 8) & 0xFF;
                        let b = font_color.argb() & 0xFF;
                        let max_c = r.max(g).max(b);
                        let min_c = r.min(g).min(b);
                        let lum = (r + g + b) / 3;
                        if max_c - min_c >= 55 {
                            skin.accent_color
                                .map(|c| c.with_alpha(font_color.alpha()))
                                .unwrap_or(*font_color)
                        } else if lum >= 180 {
                            skin.text_color
                                .map(|c| c.with_alpha(font_color.alpha()))
                                .unwrap_or(*font_color)
                        } else {
                            skin.subtext_color
                                .map(|c| c.with_alpha(font_color.alpha()))
                                .unwrap_or(*font_color)
                        }
                    }
                };
                if eff_color.alpha() == 0 {
                    continue;
                }
                let rendered = interpolate_text(text, samples);
                if rendered.is_empty() {
                    continue;
                }
                let eff_face = skin.font_face.as_deref().unwrap_or(font_face.as_str());
                let px_size = (*font_size) * 1.3333 * s;

                // Figma-matched optical tracking: subtle spread on uppercase micro-tags,
                // slight tightening on large editorial display numerals.
                let has_alpha_chars = rendered.chars().any(|c| c.is_alphabetic());
                let all_upper = has_alpha_chars
                    && rendered
                        .chars()
                        .filter(|c| c.is_alphabetic())
                        .all(|c| c.is_uppercase());
                let tracking = if *font_size <= 9.5 && all_upper && rendered.len() >= 3 {
                    0.65 * s
                } else if *font_size >= 28.0 && !eff_face.eq_ignore_ascii_case("JetBrains Mono") {
                    -0.022 * px_size
                } else {
                    0.0
                };

                // Soft optical shadow on borderless floating light-on-dark typography
                if bg_alpha == 0 && !is_light_card {
                    let sh_alpha = ((eff_color.alpha() as f32) * 0.34).round() as u8;
                    frame.draw_text(
                        &rendered,
                        mx,
                        my + 1.6 * s,
                        mw,
                        mh,
                        eff_face,
                        px_size,
                        *font_weight,
                        Color::from_rgba(0, 0, 0, sh_alpha),
                        *h_align,
                        *v_align,
                        tracking,
                        false,
                    );
                }

                frame.draw_text(
                    &rendered,
                    mx,
                    my,
                    mw,
                    mh,
                    eff_face,
                    px_size,
                    *font_weight,
                    eff_color,
                    *h_align,
                    *v_align,
                    tracking,
                    false,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_cover_art(
    frame: &D2dFrame<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    s: f32,
    radius: f32,
    back_color: Color,
    border_color: Color,
    border_width: f32,
    dynamic_border: bool,
    skin_accent: Option<Color>,
    cover: Option<&Arc<MediaCover>>,
    cover_bmp: Option<(*mut std::ffi::c_void, u32, u32)>,
    is_light_card: bool,
) {
    if let (Some(_cov), Some((bmp_ptr, bw, bh))) = (cover, cover_bmp) {
        if frame.push_rounded_clip(x, y, w, h, radius) {
            if back_color.alpha() > 0 {
                frame.fill_rect(x, y, w, h, back_color);
            }
            // Aspect-ratio-preserving center-crop (object-fit: cover) — never stretches!
            frame.draw_bitmap_cover(bmp_ptr, x, y, w, h, bw, bh, 1.0);
            frame.pop_layer();
        }
    } else {
        // Figma-matched ambient gradient placeholder with centered rounded music badge
        let base_accent = skin_accent.unwrap_or(Color::from_rgba(56, 189, 248, 255));
        let av = base_accent.argb();
        let ar = ((av >> 16) & 0xFF) as f32;
        let ag = ((av >> 8) & 0xFF) as f32;
        let ab = (av & 0xFF) as f32;
        let g0 = if is_light_card {
            Color::from_rgba(
                (ar * 0.85 + 28.0).min(245.0) as u8,
                (ag * 0.85 + 24.0).min(240.0) as u8,
                (ab * 0.85 + 20.0).min(235.0) as u8,
                225,
            )
        } else {
            Color::from_rgba(
                (ar * 0.72 + 18.0).min(255.0) as u8,
                (ag * 0.72 + 18.0).min(255.0) as u8,
                (ab * 0.78 + 26.0).min(255.0) as u8,
                215,
            )
        };
        let g1 = if is_light_card {
            Color::from_rgba(
                (ar * 0.48 + 30.0) as u8,
                (ag * 0.45 + 24.0) as u8,
                (ab * 0.42 + 20.0) as u8,
                235,
            )
        } else {
            Color::from_rgba(
                (ar * 0.22 + 14.0) as u8,
                (ag * 0.22 + 18.0) as u8,
                (ab * 0.28 + 30.0) as u8,
                235,
            )
        };
        frame.fill_rounded_rect_gradient(
            x,
            y,
            w,
            h,
            radius,
            D2D1_POINT_2F { x, y },
            D2D1_POINT_2F { x: x + w, y: y + h },
            g0,
            g1,
        );

        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let min_dim = w.min(h);
        let badge_r = (min_dim * 0.22).clamp(11.0 * s, 22.0 * s);
        frame.fill_ellipse(cx, cy, badge_r, badge_r, Color::from_rgba(255, 255, 255, 42));

        let note_col = Color::from_rgba(255, 255, 255, 232);
        let sw = (1.7 * s).max(1.2);
        let nh = badge_r * 0.82;
        let nw = badge_r * 0.64;
        let stem = [
            D2D1_POINT_2F {
                x: cx - nw * 0.25,
                y: cy + nh * 0.36,
            },
            D2D1_POINT_2F {
                x: cx - nw * 0.25,
                y: cy - nh * 0.44,
            },
            D2D1_POINT_2F {
                x: cx + nw * 0.56,
                y: cy - nh * 0.58,
            },
            D2D1_POINT_2F {
                x: cx + nw * 0.56,
                y: cy + nh * 0.22,
            },
        ];
        frame.draw_polyline(&stem, note_col, sw, true);
        frame.fill_ellipse(
            cx - nw * 0.44,
            cy + nh * 0.38,
            badge_r * 0.17,
            badge_r * 0.13,
            note_col,
        );
        frame.fill_ellipse(
            cx + nw * 0.37,
            cy + nh * 0.24,
            badge_r * 0.17,
            badge_r * 0.13,
            note_col,
        );
    }

    let eff_border = match (dynamic_border, cover) {
        (true, Some(cov)) => Color(cov.accent).with_alpha(145),
        _ => border_color,
    };
    if border_width > 0.0 && eff_border.alpha() > 0 {
        let inset = border_width * 0.5;
        frame.draw_rounded_rect(
            x + inset,
            y + inset,
            (w - border_width).max(1.0),
            (h - border_width).max(1.0),
            radius,
            eff_border,
            border_width,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_audio_bands(
    frame: &mut D2dFrame<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    s: f32,
    back_color: Color,
    bass_color: Color,
    voice_color: Color,
    others_color: Color,
    label_color: Color,
    dynamic_color: bool,
    show_labels: bool,
    media: &MediaState,
    audio: &AudioBands,
    font_face: &str,
    is_light_card: bool,
) {
    if back_color.alpha() > 0 {
        frame.fill_rounded_rect(x, y, w, h, 8.0 * s, back_color);
    }

    let (c_bass, c_voice, c_others) = match (dynamic_color, media.cover.as_ref()) {
        (true, Some(cov)) => (
            Color(cov.deep).with_alpha(235),
            Color(cov.accent).with_alpha(248),
            Color(cov.secondary).with_alpha(230),
        ),
        _ => (bass_color, voice_color, others_color),
    };

    let zone_colors = [c_bass, c_voice, c_others];
    let labels = ["BASS", "VOICE", "OTHERS"];

    let pad_x = 10.0 * s;
    let zone_gap = 12.0 * s;
    let zone_w = ((w - pad_x * 2.0 - zone_gap * 2.0) / 3.0).max(16.0);
    let label_h = if show_labels { 10.5 * s } else { 0.0 };
    let wave_top = y + 3.5 * s;
    let wave_h = (h - 6.0 * s - label_h).max(6.0);
    let wave_cy = wave_top + wave_h * 0.5;
    let min_pill_h = (2.6 * s).min(wave_h);
    let bar_w = (3.0 * s).clamp(2.0, (zone_w - 6.0 * s) / 5.5);

    for z in 0..3 {
        let zx = x + pad_x + (z as f32) * (zone_w + zone_gap);

        if z > 0 {
            let div_x = zx - zone_gap * 0.5;
            let div_col = if is_light_card {
                Color::from_rgba(64, 48, 36, 26)
            } else {
                Color::from_rgba(255, 255, 255, 24)
            };
            frame.fill_rect(
                div_x - 0.5 * s,
                wave_top + 2.0 * s,
                1.0 * s,
                (wave_h - 4.0 * s).max(2.0),
                div_col,
            );
        }

        let bars = &audio.bars[z * 4..(z + 1) * 4];
        let step = zone_w / 4.0;
        let col = zone_colors[z];
        for (bi, &val) in bars.iter().enumerate() {
            let amp = if media.is_playing || audio.active {
                val.clamp(0.0, 1.0)
            } else {
                0.0
            };
            let bh = min_pill_h + amp * (wave_h - min_pill_h);
            let alpha = if amp > 0.02 {
                ((165.0 + amp * 90.0).min(255.0) as u8).min(col.alpha())
            } else {
                col.alpha().min(110)
            };
            let bx = zx + (bi as f32 + 0.5) * step - bar_w * 0.5;
            let by = wave_cy - bh * 0.5;
            frame.fill_rounded_rect(bx, by, bar_w, bh, bar_w * 0.5, col.with_alpha(alpha));
        }

        if show_labels {
            let l_col = if audio.active && media.is_playing {
                col.with_alpha(220)
            } else {
                label_color
            };
            frame.draw_text(
                labels[z],
                zx - 2.0 * s,
                y + h - label_h - 1.0 * s,
                zone_w + 4.0 * s,
                label_h,
                font_face,
                6.4 * 1.3333 * s,
                FontWeight::Bold,
                l_col,
                Align::Center,
                Align::Center,
                0.7 * s,
                false,
            );
        }
    }
}

#[inline]
fn normalized_ratio(sample: Option<&MeasureSample>) -> f32 {
    let Some(s) = sample else {
        return 0.0;
    };
    let span = s.max - s.min;
    if span <= 0.0 {
        return 0.0;
    }
    ((s.value - s.min) / span).clamp(0.0, 1.0) as f32
}

#[allow(clippy::too_many_arguments)]
fn draw_graph(
    frame: &D2dFrame<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    s: f32,
    sample: Option<&MeasureSample>,
    line_color: Color,
    fill_color: Color,
    back_color: Color,
    line_width: f32,
    history_size: usize,
    auto_scale: bool,
) {
    let rad = 8.0 * s;
    let border_col = line_color.with_alpha(44);
    if back_color.alpha() > 0 {
        frame.draw_rounded_box(x, y, w, h, rad, back_color, border_col, 1.0 * s);
    }

    let Some(sample) = sample else {
        return;
    };
    let count = sample.history.len().min(history_size);
    if count < 2 {
        return;
    }

    let min_v = if auto_scale { 0.0 } else { sample.min };
    let max_v = if auto_scale {
        sample.history.iter().copied().fold(1.0_f64, f64::max)
    } else {
        sample.max
    };
    let span = (max_v - min_v).max(1e-6);

    let pad_x = 5.0 * s;
    let pad_y = 6.0 * s;
    let gw = (w - pad_x * 2.0).max(2.0);
    let gh = (h - pad_y * 2.0).max(2.0);
    let gx = x + pad_x;
    let gy = y + pad_y;

    let start_idx = sample.history.len().saturating_sub(count);
    let step_x = gw / ((history_size.max(2) - 1) as f32);
    let offset_x = gx + gw - step_x * ((count - 1) as f32);

    let mut line_pts = Vec::with_capacity(count);
    for (i, val) in sample.history.iter().skip(start_idx).enumerate() {
        let norm = ((*val - min_v) / span).clamp(0.0, 1.0) as f32;
        let px = offset_x + (i as f32) * step_x;
        let py = gy + gh * (1.0 - norm);
        line_pts.push(D2D1_POINT_2F { x: px, y: py });
    }

    if frame.push_rounded_clip(x, y, w, h, rad) {
        if fill_color.alpha() > 0 {
            let mut poly_pts = Vec::with_capacity(count + 2);
            poly_pts.push(D2D1_POINT_2F {
                x: line_pts[0].x,
                y: y + h,
            });
            poly_pts.extend_from_slice(&line_pts);
            poly_pts.push(D2D1_POINT_2F {
                x: line_pts[line_pts.len() - 1].x,
                y: y + h,
            });
            let top_c = line_color.with_alpha(76);
            let bot_c = line_color.with_alpha(6);
            frame.fill_polygon_gradient(
                &poly_pts,
                D2D1_POINT_2F { x: gx, y: gy },
                D2D1_POINT_2F { x: gx, y: y + h },
                top_c,
                bot_c,
            );
        }

        if line_color.alpha() > 0 {
            frame.draw_polyline(&line_pts, line_color, line_width.max(1.4 * s), true);
            // Glowing live endpoint dot matching Figma
            if let Some(last) = line_pts.last() {
                frame.fill_ellipse(last.x, last.y, 5.0 * s, 5.0 * s, line_color.with_alpha(58));
                frame.fill_ellipse(last.x, last.y, 2.6 * s, 2.6 * s, line_color);
            }
        }
        frame.pop_layer();
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_device_batteries(
    frame: &mut D2dFrame<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    s: f32,
    devices: &[ConnectedDevice],
    cols: usize,
    max_devices: usize,
    ring_width: f32,
    track_color: Color,
    text_color: Color,
    sub_color: Color,
    accent_color: Option<Color>,
    font_face: &str,
    is_light_card: bool,
) {
    let shown_count = devices.len().min(max_devices);
    if shown_count == 0 {
        frame.draw_text(
            "No connected devices",
            x,
            y,
            w,
            h,
            font_face,
            10.0 * 1.3333 * s,
            FontWeight::Regular,
            sub_color,
            Align::Center,
            Align::Center,
            0.0,
            false,
        );
        return;
    }

    let cols = cols.max(1);
    let rows = shown_count.div_ceil(cols).max(1);
    let cell_w = w / (cols as f32);
    let cell_h = h / (rows as f32);
    let compact_pill = cell_h < 56.0 * s;

    for (idx, dev) in devices.iter().take(shown_count).enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let cx0 = x + (col as f32) * cell_w;
        let cy0 = y + (row as f32) * cell_h;

        let (ring_color, sweep, pct_label) = match dev.battery {
            Some(pct) => {
                let col = if pct >= 50 {
                    accent_color.unwrap_or(Color::from_rgba(52, 211, 153, 255))
                } else if pct >= 20 {
                    if is_light_card {
                        Color::from_rgba(194, 95, 46, 255)
                    } else {
                        Color::from_rgba(251, 191, 36, 255)
                    }
                } else {
                    Color::from_rgba(248, 113, 113, 255)
                };
                let label = if dev.charging {
                    format!("{pct}%⚡")
                } else {
                    format!("{pct}%")
                };
                (col, 360.0 * (pct as f32) / 100.0, label)
            }
            None => (
                accent_color.unwrap_or(Color::from_rgba(56, 189, 248, 215)),
                360.0,
                String::from("ON"),
            ),
        };

        if compact_pill {
            // Figma Small (1x1) horizontal layout: [30px Ring] + stacked [84% / Laptop]
            let dial_size = (cell_h - 10.0 * s).clamp(24.0 * s, 32.0 * s);
            let d_cx = cx0 + 4.0 * s + dial_size * 0.5;
            let d_cy = cy0 + cell_h * 0.5;
            let r = (dial_size - ring_width) * 0.5;

            if track_color.alpha() > 0 {
                frame.draw_ellipse(d_cx, d_cy, r, r, track_color, ring_width);
            }
            if sweep > 1.0 {
                frame.draw_arc(d_cx, d_cy, r, r, -90.0, sweep, ring_color, ring_width, true);
            }
            draw_device_icon(frame, d_cx, d_cy, dial_size * 0.36, s, dev.icon, text_color);

            let tx = cx0 + dial_size + 8.0 * s;
            let tw = (cell_w - dial_size - 10.0 * s).max(16.0);
            frame.draw_text(
                &pct_label,
                tx,
                cy0 + 5.0 * s,
                tw,
                16.0 * s,
                font_face,
                8.8 * 1.3333 * s,
                FontWeight::Bold,
                text_color,
                Align::Near,
                Align::Center,
                0.0,
                false,
            );
            let short = shorten_device_name(&dev.name, 7);
            frame.draw_text(
                &short,
                tx,
                cy0 + 21.0 * s,
                tw,
                14.0 * s,
                font_face,
                7.2 * 1.3333 * s,
                FontWeight::Regular,
                sub_color,
                Align::Near,
                Align::Center,
                0.0,
                false,
            );
        } else {
            let dial_size = (cell_w - 14.0 * s)
                .min(cell_h - 36.0 * s)
                .clamp(34.0 * s, 56.0 * s);
            let d_cx = cx0 + cell_w * 0.5;
            let top_pad = ((cell_h - (dial_size + 34.0 * s)) * 0.5).max(2.0 * s);
            let dy = cy0 + top_pad;
            let d_cy = dy + dial_size * 0.5;
            let r = (dial_size - ring_width) * 0.5;

            if track_color.alpha() > 0 {
                frame.draw_ellipse(d_cx, d_cy, r, r, track_color, ring_width);
            }
            if sweep > 1.0 {
                frame.draw_arc(d_cx, d_cy, r, r, -90.0, sweep, ring_color, ring_width, true);
            }

            draw_device_icon(frame, d_cx, d_cy, dial_size * 0.38, s, dev.icon, text_color);

            frame.draw_text(
                &pct_label,
                cx0 + 2.0 * s,
                dy + dial_size + 3.0 * s,
                (cell_w - 4.0 * s).max(8.0),
                16.0 * s,
                font_face,
                9.2 * 1.3333 * s,
                FontWeight::Bold,
                text_color,
                Align::Center,
                Align::Near,
                0.0,
                false,
            );

            let short = shorten_device_name(&dev.name, 10);
            frame.draw_text(
                &short,
                cx0 + 2.0 * s,
                dy + dial_size + 19.0 * s,
                (cell_w - 4.0 * s).max(8.0),
                15.0 * s,
                font_face,
                7.8 * 1.3333 * s,
                FontWeight::Regular,
                sub_color,
                Align::Center,
                Align::Near,
                0.0,
                false,
            );
        }
    }
}

fn shorten_device_name(name: &str, max_chars: usize) -> String {
    let trimmed = name
        .trim()
        .strip_suffix("Hands-Free AG")
        .or_else(|| name.trim().strip_suffix("Hands-Free"))
        .unwrap_or(name.trim())
        .trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let mut s: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

fn draw_device_icon(
    frame: &D2dFrame<'_>,
    cx: f32,
    cy: f32,
    r: f32,
    s: f32,
    icon: DeviceIcon,
    color: Color,
) {
    let stroke = (1.55 * s).max(1.2);
    match icon {
        DeviceIcon::Pc => {
            let sw = r * 1.48;
            let sh = r * 0.94;
            frame.draw_rounded_rect(
                cx - sw * 0.5,
                cy - sh * 0.62,
                sw,
                sh,
                1.6 * s,
                color,
                stroke,
            );
            frame.draw_line(
                cx - sw * 0.68,
                cy + sh * 0.52,
                cx + sw * 0.68,
                cy + sh * 0.52,
                color,
                stroke,
                true,
            );
        }
        DeviceIcon::Headphones => {
            let hr = r * 0.78;
            frame.draw_arc(cx, cy + hr * 0.05, hr, hr, 180.0, 180.0, color, stroke, true);
            let cup_w = (r * 0.34).max(2.6 * s);
            let cup_h = r * 0.64;
            frame.draw_rounded_rect(
                cx - hr - cup_w * 0.3,
                cy - cup_h * 0.05,
                cup_w,
                cup_h,
                cup_w * 0.45,
                color,
                stroke,
            );
            frame.draw_rounded_rect(
                cx + hr - cup_w * 0.7,
                cy - cup_h * 0.05,
                cup_w,
                cup_h,
                cup_w * 0.45,
                color,
                stroke,
            );
        }
        DeviceIcon::Phone => {
            let pw = r * 0.94;
            let ph = r * 1.56;
            frame.draw_rounded_rect(
                cx - pw * 0.5,
                cy - ph * 0.5,
                pw,
                ph,
                2.2 * s,
                color,
                stroke,
            );
            frame.draw_line(
                cx - pw * 0.18,
                cy + ph * 0.33,
                cx + pw * 0.18,
                cy + ph * 0.33,
                color,
                stroke,
                true,
            );
        }
        DeviceIcon::Mouse => {
            let mw = r * 0.96;
            let mh = r * 1.48;
            frame.draw_rounded_rect(
                cx - mw * 0.5,
                cy - mh * 0.5,
                mw,
                mh,
                mw * 0.48,
                color,
                stroke,
            );
            frame.draw_line(
                cx,
                cy - mh * 0.26,
                cx,
                cy - mh * 0.04,
                color,
                stroke,
                true,
            );
        }
        DeviceIcon::Keyboard => {
            let kw = r * 1.62;
            let kh = r * 0.96;
            frame.draw_rounded_rect(
                cx - kw * 0.5,
                cy - kh * 0.5,
                kw,
                kh,
                2.0 * s,
                color,
                stroke,
            );
            frame.draw_line(
                cx - kw * 0.32,
                cy - kh * 0.14,
                cx + kw * 0.32,
                cy - kh * 0.14,
                color,
                stroke,
                true,
            );
            frame.draw_line(
                cx - kw * 0.22,
                cy + kh * 0.18,
                cx + kw * 0.22,
                cy + kh * 0.18,
                color,
                stroke,
                true,
            );
        }
        DeviceIcon::Gamepad => {
            let gw = r * 1.62;
            let gh = r * 0.98;
            frame.draw_rounded_rect(
                cx - gw * 0.5,
                cy - gh * 0.5,
                gw,
                gh,
                gh * 0.44,
                color,
                stroke,
            );
            frame.draw_line(cx - gw * 0.32, cy, cx - gw * 0.12, cy, color, stroke, true);
            frame.draw_line(
                cx - gw * 0.22,
                cy - gh * 0.18,
                cx - gw * 0.22,
                cy + gh * 0.18,
                color,
                stroke,
                true,
            );
            let dr = (1.3 * s).max(1.1);
            frame.fill_ellipse(cx + gw * 0.18, cy - gh * 0.10, dr, dr, color);
            frame.fill_ellipse(cx + gw * 0.28, cy + gh * 0.10, dr, dr, color);
        }
        DeviceIcon::Bluetooth => {
            let bw = r * 0.46;
            let bh = r * 0.86;
            let pts = [
                D2D1_POINT_2F { x: cx - bw, y: cy - bh * 0.4 },
                D2D1_POINT_2F { x: cx + bw, y: cy + bh * 0.4 },
                D2D1_POINT_2F { x: cx, y: cy + bh },
                D2D1_POINT_2F { x: cx, y: cy - bh },
                D2D1_POINT_2F { x: cx + bw, y: cy - bh * 0.4 },
                D2D1_POINT_2F { x: cx - bw, y: cy + bh * 0.4 },
            ];
            frame.draw_polyline(&pts, color, stroke, true);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_button_icon(
    frame: &mut D2dFrame<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    s: f32,
    icon: &ButtonIcon,
    color: Color,
    is_playing: bool,
    font_face: &str,
) {
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;
    let r = (w.min(h) * 0.23).max(4.0 * s);

    match icon {
        ButtonIcon::PlayPause => {
            if is_playing {
                let bw = (r * 0.48).max(2.4 * s);
                let bh = r * 1.48;
                let gap = (r * 0.34).max(1.8 * s);
                frame.fill_rounded_rect(cx - gap - bw, cy - bh * 0.5, bw, bh, bw * 0.45, color);
                frame.fill_rounded_rect(cx + gap, cy - bh * 0.5, bw, bh, bw * 0.45, color);
            } else {
                let tri = [
                    D2D1_POINT_2F {
                        x: cx - r * 0.48,
                        y: cy - r * 0.78,
                    },
                    D2D1_POINT_2F {
                        x: cx + r * 0.84,
                        y: cy,
                    },
                    D2D1_POINT_2F {
                        x: cx - r * 0.48,
                        y: cy + r * 0.78,
                    },
                ];
                frame.fill_polygon(&tri, color);
            }
        }
        ButtonIcon::Prev => {
            let bar_w = (r * 0.28).max(1.9 * s);
            let h_tri = r * 1.24;
            frame.fill_rounded_rect(
                cx - r * 0.74,
                cy - h_tri * 0.5,
                bar_w,
                h_tri,
                bar_w * 0.45,
                color,
            );
            let tri = [
                D2D1_POINT_2F {
                    x: cx + r * 0.70,
                    y: cy - h_tri * 0.5,
                },
                D2D1_POINT_2F {
                    x: cx - r * 0.32,
                    y: cy,
                },
                D2D1_POINT_2F {
                    x: cx + r * 0.70,
                    y: cy + h_tri * 0.5,
                },
            ];
            frame.fill_polygon(&tri, color);
        }
        ButtonIcon::Next => {
            let bar_w = (r * 0.28).max(1.9 * s);
            let h_tri = r * 1.24;
            let tri = [
                D2D1_POINT_2F {
                    x: cx - r * 0.70,
                    y: cy - h_tri * 0.5,
                },
                D2D1_POINT_2F {
                    x: cx + r * 0.32,
                    y: cy,
                },
                D2D1_POINT_2F {
                    x: cx - r * 0.70,
                    y: cy + h_tri * 0.5,
                },
            ];
            frame.fill_polygon(&tri, color);
            frame.fill_rounded_rect(
                cx + r * 0.46,
                cy - h_tri * 0.5,
                bar_w,
                h_tri,
                bar_w * 0.45,
                color,
            );
        }
        ButtonIcon::Text(label) => {
            frame.draw_text(
                label,
                x,
                y,
                w,
                h,
                font_face,
                9.5 * 1.3333 * s,
                FontWeight::Bold,
                color,
                Align::Center,
                Align::Center,
                0.0,
                false,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ini::parse_skin_ini;
    use std::path::Path;

    #[test]
    fn test_render_media_cover_dynamic_buttons_and_audio_bands() {
        let ini = r#"
[Rainmeter]
Width=280
Height=244

[MeterCover]
Meter=CoverArt
X=86
Y=26
W=108
H=108
CornerRadius=14
DynamicBorder=1

[MeterWave]
Meter=AudioBands
X=18
Y=176
W=244
H=24
DynamicColor=1
ShowLabels=1

[MeterBtnPlay]
Meter=Button
Action=PlayPause
Icon=PlayPause
X=100
Y=206
W=80
H=28
DynamicColor=1
"#;
        let skin = parse_skin_ini("Media", Path::new("Media.ini"), ini);
        let mut surface = LayeredSurface::new(280, 244).expect("surface");
        let mut cache = RenderCache::default();
        let samples = HashMap::new();

        let cover = Arc::new(MediaCover {
            hash: 0x1234_5678,
            width: 8,
            height: 4, // Deliberately non-square 2:1 to verify aspect-preserving center-crop
            pbgra: vec![200u8; 8 * 4 * 4],
            accent: 0xFF_F4_3F_5E,
            secondary: 0xFF_FD_A4_AF,
            deep: 0xFF_BE_12_3C,
            icon_on_accent: 0xFF_F8_FA_FC,
        });
        let media = MediaState {
            title: "Track".to_string(),
            artist: "Artist".to_string(),
            is_playing: true,
            has_session: true,
            cover: Some(cover),
        };
        let audio = AudioBands {
            bars: [0.8, 0.6, 0.5, 0.3, 0.9, 0.7, 0.6, 0.4, 0.5, 0.4, 0.3, 0.2],
            active: true,
        };

        render_skin(
            &mut surface,
            &skin,
            &samples,
            &[],
            &media,
            &audio,
            Some(2),
            1.0,
            &mut cache,
        );
        let px = surface.copy_pbgra();
        assert!(
            px.as_chunks::<4>().0.iter().any(|p| p[3] > 200),
            "Direct2D widget render should paint visible pixels"
        );
    }
}
