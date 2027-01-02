use std::env;
use std::path::{Path, PathBuf};

/// Converts a D-Bus `IconPixmap` list (`(width, height, argb32_bytes)`) into the best
/// RGBA8 bitmap (`(width, height, rgba_bytes)`), preferring the size closest to `48px`.
pub(crate) fn best_pixmap_to_rgba(
    pixmaps: Vec<(i32, i32, Vec<u8>)>,
) -> Option<(u32, u32, Vec<u8>)> {
    let best = pixmaps
        .into_iter()
        .filter(|(w, h, data)| *w > 0 && *h > 0 && data.len() == (*w as usize) * (*h as usize) * 4)
        .min_by_key(|(w, h, _)| {
            let max_dim = (*w).max(*h);
            // Prefer icons >= 32px closest to 48px, falling back to largest available.
            if max_dim >= 32 {
                (0, (max_dim - 48).abs())
            } else {
                (1, 48 - max_dim)
            }
        })?;

    let (w, h, mut bytes) = best;
    // SNI IconPixmap is network-byte-order ARGB32 -> convert in-place to RGBA8.
    for px in bytes.chunks_exact_mut(4) {
        let a = px[0];
        let r = px[1];
        let g = px[2];
        let b = px[3];
        px[0] = r;
        px[1] = g;
        px[2] = b;
        px[3] = a;
    }

    Some((w as u32, h as u32, bytes))
}

/// Resolves a Freedesktop icon name (or direct file path) to a `.png` or `.svg` path on disk.
///
/// Checks `custom_theme_path` first (used by Steam, Electron, and AppImages), then standard
/// XDG and NixOS icon directories.
pub fn resolve_icon_path(name: &str, custom_theme_path: Option<&str>) -> Option<PathBuf> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }

    let direct = Path::new(name);
    if direct.is_absolute() && direct.is_file() {
        return Some(direct.to_path_buf());
    }

    if let Some(theme_dir) = custom_theme_path.map(str::trim).filter(|s| !s.is_empty())
        && let Some(found) = search_icon_dir(Path::new(theme_dir), name)
    {
        return Some(found);
    }

    for root in icon_search_roots() {
        if let Some(found) = search_icon_dir(&root, name) {
            return Some(found);
        }
    }

    None
}

fn search_icon_dir(root: &Path, name: &str) -> Option<PathBuf> {
    if !root.is_dir() {
        return None;
    }

    // Direct file in root (e.g. pixmaps/discord.png or custom IconThemePath/icon.png).
    for ext in ["png", "svg"] {
        let candidate = root.join(format!("{name}.{ext}"));
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    // Standard Freedesktop theme layout: <root>/<theme>/<size>/<category>/<name>.<ext>
    let themes = ["hicolor", "Papirus", "Papirus-Dark", "Adwaita", "breeze"];
    let sizes = [
        "48x48",
        "64x64",
        "32x32",
        "128x128",
        "128x128@2",
        "256x256",
        "256x256@2",
        "512x512",
        "512x512@2",
        "1024x1024",
        "24x24",
        "22x22",
        "16x16",
        "scalable",
        "symbolic",
    ];
    let categories = ["apps", "status", "panel", "devices", "actions", "places"];

    for theme in themes {
        let theme_dir = root.join(theme);
        if !theme_dir.is_dir() {
            continue;
        }
        for size in sizes {
            let size_dir = theme_dir.join(size);
            if !size_dir.is_dir() {
                continue;
            }
            for cat in categories {
                let cat_dir = size_dir.join(cat);
                if !cat_dir.is_dir() {
                    continue;
                }
                for ext in ["png", "svg"] {
                    let candidate = cat_dir.join(format!("{name}.{ext}"));
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }
    }

    None
}

fn icon_search_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();

    if let Ok(home) = env::var("HOME") {
        let home = PathBuf::from(home);
        roots.push(home.join(".local/share/icons"));
        roots.push(home.join(".icons"));
    }

    if let Ok(user) = env::var("USER") {
        roots.push(PathBuf::from(format!(
            "/etc/profiles/per-user/{user}/share/icons"
        )));
        roots.push(PathBuf::from(format!(
            "/etc/profiles/per-user/{user}/share/pixmaps"
        )));
    }

    if let Ok(xdg_dirs) = env::var("XDG_DATA_DIRS") {
        for dir in xdg_dirs.split(':').filter(|s| !s.is_empty()) {
            let p = PathBuf::from(dir);
            roots.push(p.join("icons"));
            roots.push(p.join("pixmaps"));
        }
    }

    roots.push(PathBuf::from("/run/current-system/sw/share/icons"));
    roots.push(PathBuf::from("/run/current-system/sw/share/pixmaps"));
    roots.push(PathBuf::from("/usr/share/icons"));
    roots.push(PathBuf::from("/usr/share/pixmaps"));

    roots
}
