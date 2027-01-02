mod clap_scan;
pub(crate) mod paths;
pub(crate) mod vst2_abi;
mod vst2_scan;
mod vst3_scan;

use std::collections::HashSet;

use de_ipc::{PluginDescriptor, PluginPathsConfig};

/// Cached catalog of all discovered CLAP and VST3 plugins across default + custom directories.
#[derive(Debug, Default, Clone)]
pub(crate) struct PluginCatalog {
    pub plugins: Vec<PluginDescriptor>,
}

impl PluginCatalog {
    /// Scans all default Linux/NixOS directories plus user-configured extra folders.
    pub(crate) fn scan(paths_cfg: &PluginPathsConfig) -> Self {
        let clap_dirs = paths::clap_search_dirs(paths_cfg);
        let vst2_dirs = paths::vst2_search_dirs(paths_cfg);
        let vst3_dirs = paths::vst3_search_dirs(paths_cfg);

        let mut all = Vec::new();
        for clap_file in paths::discover_clap_files(&clap_dirs) {
            all.extend(clap_scan::scan_clap_file(&clap_file));
        }
        for vst2_file in paths::discover_vst2_files(&vst2_dirs) {
            if let Some(desc) = vst2_scan::scan_vst2_file(&vst2_file) {
                all.push(desc);
            }
        }
        for vst3_bundle in paths::discover_vst3_bundles(&vst3_dirs) {
            all.extend(vst3_scan::scan_vst3_bundle(&vst3_bundle));
        }

        let mut seen = HashSet::new();
        all.retain(|p| seen.insert((p.format, p.id.clone())));
        all.sort_by(|a, b| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
                .then_with(|| a.format.as_str().cmp(b.format.as_str()))
        });

        tracing::info!(
            total = all.len(),
            clap_dirs = clap_dirs.len(),
            vst2_dirs = vst2_dirs.len(),
            vst3_dirs = vst3_dirs.len(),
            "plugin scan complete"
        );

        Self { plugins: all }
    }
}
