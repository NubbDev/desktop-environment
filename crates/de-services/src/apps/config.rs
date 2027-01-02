use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// A user-created folder grouping pinned apps inside the App Launcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppFolder {
    pub name: String,
    pub apps: Vec<String>,
}

/// Persisted App Launcher pins, folders, and App Dock pins (`~/.config/de/launcher.json`).
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LauncherConfig {
    #[serde(default)]
    pub pinned: Vec<String>,
    #[serde(default)]
    pub dock_pinned: Vec<String>,
    #[serde(default)]
    pub folders: Vec<AppFolder>,
}

impl LauncherConfig {
    pub fn config_path() -> PathBuf {
        if let Ok(xdg) = env::var("XDG_CONFIG_HOME")
            && !xdg.is_empty()
        {
            return PathBuf::from(xdg).join("de/launcher.json");
        }
        let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        PathBuf::from(home).join(".config/de/launcher.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self) -> io::Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        fs::write(path, json)
    }

    pub fn is_pinned(&self, app_id: &str) -> bool {
        self.pinned.iter().any(|id| id == app_id)
    }

    pub fn toggle_pin(&mut self, app_id: &str) -> bool {
        if let Some(pos) = self.pinned.iter().position(|id| id == app_id) {
            self.pinned.remove(pos);
            false
        } else {
            self.pinned.push(app_id.to_string());
            true
        }
    }

    pub fn is_dock_pinned(&self, app_id: &str) -> bool {
        self.dock_pinned.iter().any(|id| id == app_id)
    }

    pub fn toggle_dock_pin(&mut self, app_id: &str) -> bool {
        if let Some(pos) = self.dock_pinned.iter().position(|id| id == app_id) {
            self.dock_pinned.remove(pos);
            false
        } else {
            self.dock_pinned.push(app_id.to_string());
            true
        }
    }

    pub fn create_folder(&mut self, name: impl Into<String>) -> bool {
        let name = name.into().trim().to_string();
        if name.is_empty()
            || self
                .folders
                .iter()
                .any(|f| f.name.eq_ignore_ascii_case(&name))
        {
            return false;
        }
        self.folders.push(AppFolder {
            name,
            apps: Vec::new(),
        });
        true
    }

    pub fn delete_folder(&mut self, name: &str) {
        self.folders.retain(|f| f.name != name);
    }

    pub fn add_to_folder(&mut self, folder_name: &str, app_id: &str) {
        if let Some(folder) = self.folders.iter_mut().find(|f| f.name == folder_name)
            && !folder.apps.iter().any(|id| id == app_id)
        {
            folder.apps.push(app_id.to_string());
        }
    }

    pub fn remove_from_folder(&mut self, folder_name: &str, app_id: &str) {
        if let Some(folder) = self.folders.iter_mut().find(|f| f.name == folder_name) {
            folder.apps.retain(|id| id != app_id);
        }
    }
}
