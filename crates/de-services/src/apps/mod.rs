mod config;
mod entry;
mod scanner;

pub use config::{AppFolder, LauncherConfig};
pub use entry::{AppEntry, DesktopAction};
pub use scanner::scan_applications;

/// High-level category tabs for browsing applications in the App Launcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppCategory {
    Pinned,
    All,
    Internet,
    Development,
    Games,
    Media,
    System,
    Utilities,
}

impl AppCategory {
    pub const ALL_TABS: &[Self] = &[
        Self::Pinned,
        Self::All,
        Self::Internet,
        Self::Development,
        Self::Games,
        Self::Media,
        Self::System,
        Self::Utilities,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Pinned => "Pinned",
            Self::All => "All",
            Self::Internet => "Internet",
            Self::Development => "Dev",
            Self::Games => "Games",
            Self::Media => "Media",
            Self::System => "System",
            Self::Utilities => "Utils",
        }
    }

    pub fn matches(self, entry: &AppEntry) -> bool {
        match self {
            Self::Pinned | Self::All => true,
            Self::Internet => has_any(&entry.categories, &["Network", "WebBrowser", "Email", "Chat"]),
            Self::Development => has_any(&entry.categories, &["Development", "IDE", "Building"]),
            Self::Games => has_any(&entry.categories, &["Game"]),
            Self::Media => has_any(&entry.categories, &["AudioVideo", "Audio", "Video", "Graphics"]),
            Self::System => has_any(&entry.categories, &["System", "Settings", "Monitor", "PackageManager"]),
            Self::Utilities => has_any(&entry.categories, &["Utility", "Office", "Accessories", "FileManager"]),
        }
    }
}

/// Shared application catalog + persisted launcher pins/folders stored in `de_core::SharedStore`.
#[derive(Debug, Default, Clone)]
pub struct AppCatalog {
    pub entries: Vec<AppEntry>,
    pub config: LauncherConfig,
}

impl AppCatalog {
    /// Scans installed `.desktop` entries and loads persisted launcher pins & folders.
    pub fn load() -> Self {
        Self {
            entries: scan_applications(),
            config: LauncherConfig::load(),
        }
    }

    pub fn get(&self, id: &str) -> Option<&AppEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// Matches a running Wayland/Hyprland window `class` to its installed `.desktop` entry.
    pub fn find_by_wm_class(&self, class: &str) -> Option<&AppEntry> {
        let lower = class.to_lowercase();
        self.entries.iter().find(|entry| {
            entry
                .startup_wm_class
                .as_deref()
                .is_some_and(|wm| wm.eq_ignore_ascii_case(class))
                || entry.id.eq_ignore_ascii_case(class)
                || entry.id.to_lowercase().ends_with(&format!(".{lower}"))
                || entry.name.eq_ignore_ascii_case(class)
        })
    }

    pub fn filtered(&self, category: AppCategory, query: &str) -> Vec<&AppEntry> {
        let q = query.trim().to_lowercase();
        if !q.is_empty() {
            return self
                .entries
                .iter()
                .filter(|e| {
                    e.name.to_lowercase().contains(&q) || e.id.to_lowercase().contains(&q)
                })
                .collect();
        }

        if category == AppCategory::Pinned {
            return self
                .config
                .pinned
                .iter()
                .filter_map(|id| self.get(id))
                .collect();
        }

        self.entries
            .iter()
            .filter(|e| category.matches(e))
            .collect()
    }
}

fn has_any(categories: &[String], targets: &[&str]) -> bool {
    categories
        .iter()
        .any(|c| targets.iter().any(|t| c.eq_ignore_ascii_case(t)))
}

#[cfg(test)]
mod tests {
    use super::entry::strip_field_codes;
    use super::scanner::parse_desktop_file;

    #[test]
    fn parses_desktop_entry_and_actions() {
        let raw = "\
[Desktop Entry]
Type=Application
Name=Firefox
Exec=firefox %u
Icon=firefox
Categories=Network;WebBrowser;
StartupWMClass=firefox
Actions=new-window;new-private-window;

[Desktop Action new-window]
Name=Open a New Window
Exec=firefox --new-window

[Desktop Action new-private-window]
Name=Open a New Private Window
Exec=firefox --private-window
";
        let entry = parse_desktop_file("firefox", raw).expect("parsed entry");
        assert_eq!(entry.name, "Firefox");
        assert_eq!(entry.startup_wm_class.as_deref(), Some("firefox"));
        assert_eq!(entry.actions.len(), 2);
        assert_eq!(entry.actions[1].name, "Open a New Private Window");
        assert_eq!(strip_field_codes(&entry.exec), "firefox");
    }

    #[test]
    fn skips_hidden_and_no_display_entries() {
        let raw = "[Desktop Entry]\nType=Application\nName=Hidden\nExec=true\nNoDisplay=true\n";
        assert!(parse_desktop_file("hidden", raw).is_none());
    }
}
