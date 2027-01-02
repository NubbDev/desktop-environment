use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::tray::resolve_icon_path;

use super::entry::{AppEntry, DesktopAction};

/// Scans standard XDG and NixOS `applications/` directories and returns deduplicated,
/// alphabetically sorted [`AppEntry`] items.
pub fn scan_applications() -> Vec<AppEntry> {
    let mut by_id: BTreeMap<String, AppEntry> = BTreeMap::new();

    // Scan from lowest priority (system) to highest priority (user) so user overrides win.
    for dir in application_dirs().into_iter().rev() {
        let Ok(read_dir) = fs::read_dir(&dir) else {
            continue;
        };

        for entry in read_dir.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };
            if let Some(app) = parse_desktop_file(stem, &content) {
                by_id.insert(app.id.clone(), app);
            }
        }
    }

    let mut apps: Vec<AppEntry> = by_id.into_values().collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

pub(crate) fn parse_desktop_file(id: &str, content: &str) -> Option<AppEntry> {
    let mut current_section = "";
    let mut main_fields: HashMap<&str, &str> = HashMap::new();
    let mut action_sections: HashMap<&str, HashMap<&str, &str>> = HashMap::new();

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            current_section = &line[1..line.len() - 1];
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();

        if current_section == "Desktop Entry" {
            main_fields.entry(key).or_insert(value);
        } else if let Some(action_id) = current_section.strip_prefix("Desktop Action ") {
            action_sections
                .entry(action_id.trim())
                .or_default()
                .entry(key)
                .or_insert(value);
        }
    }

    if main_fields.get("Type").copied() != Some("Application") {
        return None;
    }
    if main_fields.get("NoDisplay").copied() == Some("true")
        || main_fields.get("Hidden").copied() == Some("true")
    {
        return None;
    }

    let name = main_fields.get("Name")?.to_string();
    let exec = main_fields.get("Exec")?.to_string();
    if name.is_empty() || exec.is_empty() {
        return None;
    }

    let icon_path = main_fields
        .get("Icon")
        .and_then(|icon| resolve_icon_path(icon, None));

    let categories = main_fields
        .get("Categories")
        .map(|cats| {
            cats.split(';')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    let startup_wm_class = main_fields
        .get("StartupWMClass")
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty());

    let terminal = main_fields.get("Terminal").copied() == Some("true");

    let mut actions = Vec::new();
    if let Some(action_list) = main_fields.get("Actions") {
        for action_id in action_list
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if let Some(fields) = action_sections.get(action_id)
                && let Some(action_name) = fields.get("Name")
                && let Some(action_exec) = fields.get("Exec")
            {
                actions.push(DesktopAction {
                    id: action_id.to_string(),
                    name: (*action_name).to_string(),
                    exec: (*action_exec).to_string(),
                });
            }
        }
    }

    Some(AppEntry {
        id: id.to_string(),
        name,
        exec,
        icon_path,
        categories,
        startup_wm_class,
        actions,
        terminal,
    })
}

fn application_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    if let Ok(xdg_home) = env::var("XDG_DATA_HOME")
        && !xdg_home.is_empty()
    {
        dirs.push(Path::new(&xdg_home).join("applications"));
    } else if let Ok(home) = env::var("HOME") {
        dirs.push(Path::new(&home).join(".local/share/applications"));
    }

    if let Ok(user) = env::var("USER") {
        dirs.push(PathBuf::from(format!(
            "/etc/profiles/per-user/{user}/share/applications"
        )));
    }

    if let Ok(xdg_dirs) = env::var("XDG_DATA_DIRS") {
        for dir in xdg_dirs.split(':').filter(|s| !s.is_empty()) {
            dirs.push(Path::new(dir).join("applications"));
        }
    }

    dirs.push(PathBuf::from("/run/current-system/sw/share/applications"));
    dirs.push(PathBuf::from("/usr/share/applications"));
    dirs
}
