//! Persistent user-saved Desktop Presets (wallpaper + exact widget layouts, sizes, positions,
//! fonts, 5-slot colors, and global scale) for instant 1-click switching between setups.

use crate::ini::{read_text_with_bom, write_text_atomic};
use crate::skin::SkinConfig;
use crate::styles::{apply_palette_to_ini, read_widget_colors_from_ini, WallpaperPalette};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq)]
pub struct UserPreset {
    pub id: String,
    pub name: String,
    pub wallpaper: String,
    pub wallpaper_enabled: bool,
    pub font_face: String,
    pub accent_hex: String,
    pub global_scale: f32,
    pub widget_summary: String,
    pub created_at: u64,
}

/// Strictly validate a preset directory ID to prevent path traversal.
pub fn is_valid_preset_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// Convert any user-entered preset name into a clean, filesystem-safe slug.
pub fn slugify_preset_name(name: &str) -> String {
    let mut out = String::with_capacity(40);
    let mut prev_dash = false;
    for ch in name.trim().chars() {
        let low = ch.to_ascii_lowercase();
        if low.is_ascii_lowercase() || low.is_ascii_digit() {
            out.push(low);
            prev_dash = false;
        } else if (ch.is_whitespace() || ch == '-' || ch == '_' || ch == '.')
            && !out.is_empty()
            && !prev_dash
        {
            out.push('-');
            prev_dash = true;
        }
        if out.len() >= 40 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "preset".to_string()
    } else {
        trimmed
    }
}

fn unique_preset_id(presets_dir: &Path, base_slug: &str) -> String {
    if !presets_dir.join(base_slug).exists() {
        return base_slug.to_string();
    }
    for n in 2..=999 {
        let candidate = format!("{base_slug}-{n}");
        if !presets_dir.join(&candidate).exists() {
            return candidate;
        }
    }
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{base_slug}-{ts}")
}

fn parse_preset_ini(id_fallback: &str, raw: &str) -> UserPreset {
    let mut p = UserPreset {
        id: id_fallback.to_string(),
        name: id_fallback.to_string(),
        wallpaper: String::new(),
        wallpaper_enabled: true,
        font_face: "Plus Jakarta Sans".to_string(),
        accent_hex: "#38BDF8".to_string(),
        global_scale: 1.0,
        widget_summary: String::new(),
        created_at: 0,
    };
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('[') || t.starts_with(';') {
            continue;
        }
        let Some((k, v)) = t.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim();
        match key.as_str() {
            "id" if is_valid_preset_id(val) => p.id = val.to_string(),
            "name" if !val.is_empty() => p.name = val.to_string(),
            "wallpaper" => p.wallpaper = val.to_string(),
            "wallpaperenabled" => {
                p.wallpaper_enabled = matches!(val.to_ascii_lowercase().as_str(), "1" | "true");
            }
            "fontface" if !val.is_empty() => p.font_face = val.to_string(),
            "accentcolor" if !val.is_empty() => p.accent_hex = val.to_string(),
            "globalscale" => {
                if let Ok(sc) = val.parse::<f32>() {
                    p.global_scale = sc.clamp(0.75, 1.75);
                }
            }
            "widgetsummary" => p.widget_summary = val.to_string(),
            "createdat" => {
                if let Ok(ts) = val.parse::<u64>() {
                    p.created_at = ts;
                }
            }
            _ => {}
        }
    }
    p
}

/// Load all user-saved presets from `<presets_dir>`, ordered newest-first.
pub fn load_user_presets(presets_dir: &Path) -> Vec<UserPreset> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(presets_dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let Some(dir_name) = dir.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !is_valid_preset_id(dir_name) {
            continue;
        }
        let meta_path = dir.join("preset.ini");
        if let Ok(raw) = read_text_with_bom(&meta_path) {
            let mut preset = parse_preset_ini(dir_name, &raw);
            // Directory name is authoritative for lookup/delete
            preset.id = dir_name.to_string();
            out.push(preset);
        }
    }
    out.sort_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    out
}

/// Snapshot the user's current widgets + chosen wallpaper into a reusable custom preset on disk.
#[allow(clippy::too_many_arguments)]
pub fn save_user_preset(
    presets_dir: &Path,
    skins: &[SkinConfig],
    name: &str,
    wallpaper: &str,
    wallpaper_enabled: bool,
    global_scale: f32,
    adapt_palette: Option<&WallpaperPalette>,
    overwrite_id: Option<&str>,
) -> std::io::Result<UserPreset> {
    std::fs::create_dir_all(presets_dir)?;
    let clean_name = name.trim();
    let display_name = if clean_name.is_empty() {
        "My Preset"
    } else {
        clean_name
    };
    let id = match overwrite_id.filter(|s| is_valid_preset_id(s)) {
        Some(existing) => existing.to_string(),
        None => unique_preset_id(presets_dir, &slugify_preset_name(display_name)),
    };

    let preset_dir = presets_dir.join(&id);
    let skins_snap_dir = preset_dir.join("skins");
    std::fs::create_dir_all(&skins_snap_dir)?;

    let mut active_names: Vec<String> = Vec::new();
    let mut font_face = String::new();
    let mut accent_hex = String::new();

    for skin in skins {
        let Ok(raw) = read_text_with_bom(&skin.path) else {
            continue;
        };
        let final_ini = if let Some(pal) = adapt_palette {
            apply_palette_to_ini(&raw, pal)
        } else {
            raw
        };
        if skin.enabled {
            active_names.push(skin.name.clone());
        }
        if font_face.is_empty() || accent_hex.is_empty() {
            let colors = read_widget_colors_from_ini(&final_ini);
            if font_face.is_empty() && !colors.font_face.is_empty() {
                font_face = colors.font_face;
            }
            if accent_hex.is_empty() {
                accent_hex = format!(
                    "#{:02X}{:02X}{:02X}",
                    colors.accent[0], colors.accent[1], colors.accent[2]
                );
            }
        }
        let safe_skin = skin
            .name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect::<String>();
        if !safe_skin.is_empty() {
            write_text_atomic(&skins_snap_dir.join(format!("{safe_skin}.ini")), &final_ini)?;
        }
    }

    if font_face.is_empty() {
        font_face = "Plus Jakarta Sans".to_string();
    }
    if accent_hex.is_empty() {
        accent_hex = "#38BDF8".to_string();
    }
    let widget_summary = if active_names.is_empty() {
        "No active widgets".to_string()
    } else {
        active_names.join(" • ")
    };
    let created_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let preset = UserPreset {
        id: id.clone(),
        name: display_name.to_string(),
        wallpaper: wallpaper.trim().to_string(),
        wallpaper_enabled,
        font_face,
        accent_hex,
        global_scale: global_scale.clamp(0.75, 1.75),
        widget_summary,
        created_at,
    };

    let meta_ini = format!(
        "[Preset]\r\nId={}\r\nName={}\r\nWallpaper={}\r\nWallpaperEnabled={}\r\nFontFace={}\r\nAccentColor={}\r\nGlobalScale={:.2}\r\nWidgetSummary={}\r\nCreatedAt={}\r\n",
        preset.id,
        preset.name.replace(['\r', '\n'], " "),
        preset.wallpaper.replace(['\r', '\n'], ""),
        if preset.wallpaper_enabled { 1 } else { 0 },
        preset.font_face.replace(['\r', '\n'], ""),
        preset.accent_hex,
        preset.global_scale,
        preset.widget_summary.replace(['\r', '\n'], " "),
        preset.created_at,
    );
    write_text_atomic(&preset_dir.join("preset.ini"), &meta_ini)?;

    Ok(preset)
}

/// Restore all widget `.ini` files from a saved preset into `skins_dir` and return its metadata.
pub fn apply_user_preset(
    presets_dir: &Path,
    id: &str,
    skins_dir: &Path,
) -> std::io::Result<UserPreset> {
    if !is_valid_preset_id(id) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "invalid preset id",
        ));
    }
    let preset_dir = presets_dir.join(id);
    let raw_meta = read_text_with_bom(&preset_dir.join("preset.ini"))?;
    let mut preset = parse_preset_ini(id, &raw_meta);
    preset.id = id.to_string();

    let skins_snap_dir = preset_dir.join("skins");
    if let Ok(entries) = std::fs::read_dir(&skins_snap_dir) {
        for entry in entries.flatten() {
            let src = entry.path();
            if src
                .extension()
                .and_then(|e| e.to_str())
                .is_none_or(|e| !e.eq_ignore_ascii_case("ini"))
            {
                continue;
            }
            let Some(stem) = src.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let content = read_text_with_bom(&src)?;
            let target_dir = skins_dir.join(stem);
            std::fs::create_dir_all(&target_dir)?;
            let dst: PathBuf = target_dir.join(format!("{stem}.ini"));
            write_text_atomic(&dst, &content)?;
        }
    }

    Ok(preset)
}

/// Delete a saved preset directory safely.
pub fn delete_user_preset(presets_dir: &Path, id: &str) -> std::io::Result<()> {
    if !is_valid_preset_id(id) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "invalid preset id",
        ));
    }
    let target = presets_dir.join(id);
    if target.exists() {
        std::fs::remove_dir_all(target)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ini::load_skins_from_dir;
    use crate::skin::ensure_default_skins;

    #[test]
    fn slugify_and_validate_preset_ids() {
        assert_eq!(slugify_preset_name("Dark Blade Runner!"), "dark-blade-runner");
        assert_eq!(slugify_preset_name("   "), "preset");
        assert!(is_valid_preset_id("light-morning-2"));
        assert!(!is_valid_preset_id("../escape"));
        assert!(!is_valid_preset_id("bad/path"));
        assert!(!is_valid_preset_id(""));
    }

    #[test]
    fn save_load_apply_and_delete_user_preset_roundtrip() {
        let base = std::env::temp_dir().join(format!(
            "fastmeter_preset_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let skins_dir = base.join("skins");
        let presets_dir = base.join("presets");
        ensure_default_skins(&skins_dir).expect("default skins");

        // Customize Clock X/Y before saving
        let clock_ini = skins_dir.join("Clock").join("Clock.ini");
        crate::ini::update_widget_keys_in_ini(
            &clock_ini,
            &[("X", "320".to_string()), ("Y", "180".to_string())],
        )
        .expect("update clock");
        let skins = load_skins_from_dir(&skins_dir);

        let saved = save_user_preset(
            &presets_dir,
            &skins,
            "Dark Focus",
            "NoirGeo.hlsl",
            true,
            1.15,
            None,
            None,
        )
        .expect("save preset");
        assert_eq!(saved.id, "dark-focus");
        assert_eq!(saved.wallpaper, "NoirGeo.hlsl");
        assert!((saved.global_scale - 1.15).abs() < 0.01);

        // Mutate live Clock position to simulate switching away
        crate::ini::update_widget_keys_in_ini(
            &clock_ini,
            &[("X", "999".to_string()), ("Y", "555".to_string())],
        )
        .expect("mutate clock");

        // Load list and restore saved preset
        let list = load_user_presets(&presets_dir);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Dark Focus");

        let applied = apply_user_preset(&presets_dir, &saved.id, &skins_dir).expect("apply");
        assert_eq!(applied.wallpaper, "NoirGeo.hlsl");

        let restored = load_skins_from_dir(&skins_dir);
        let clock = restored.iter().find(|s| s.name == "Clock").expect("clock");
        assert_eq!(clock.x, 320);
        assert_eq!(clock.y, 180);

        delete_user_preset(&presets_dir, &saved.id).expect("delete");
        assert!(load_user_presets(&presets_dir).is_empty());

        let _ = std::fs::remove_dir_all(&base);
    }
}
