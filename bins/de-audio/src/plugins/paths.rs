use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use de_ipc::PluginPathsConfig;

const MAX_SCAN_DEPTH: usize = 4;

/// Returns all CLAP search directories: standard Linux + NixOS paths + `$CLAP_PATH` + user paths.
pub(crate) fn clap_search_dirs(extra: &PluginPathsConfig) -> Vec<PathBuf> {
    let mut dirs = default_dirs("clap", "CLAP_PATH");
    for raw in &extra.extra_clap_dirs {
        push_expanded(&mut dirs, raw);
    }
    dedup_paths(dirs)
}

/// Returns all VST2 search directories: standard Linux + NixOS paths + `$VST_PATH`/`$LXVST_PATH` + user paths.
pub(crate) fn vst2_search_dirs(extra: &PluginPathsConfig) -> Vec<PathBuf> {
    let mut dirs = default_dirs("vst", "VST_PATH");
    dirs.extend(default_dirs("lxvst", "LXVST_PATH"));
    for raw in &extra.extra_vst2_dirs {
        push_expanded(&mut dirs, raw);
    }
    dedup_paths(dirs)
}

/// Returns all VST3 search directories: standard Linux + NixOS paths + `$VST3_PATH` + user paths.
pub(crate) fn vst3_search_dirs(extra: &PluginPathsConfig) -> Vec<PathBuf> {
    let mut dirs = default_dirs("vst3", "VST3_PATH");
    for raw in &extra.extra_vst3_dirs {
        push_expanded(&mut dirs, raw);
    }
    dedup_paths(dirs)
}

/// Recursively discovers `.clap` binaries/bundles in `dirs`.
pub(crate) fn discover_clap_files(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for dir in dirs {
        walk_bundles(dir, "clap", false, 0, &mut seen, &mut found);
    }
    found.sort();
    found
}

/// Recursively discovers VST2 `.so` plugin libraries in `dirs`.
pub(crate) fn discover_vst2_files(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for dir in dirs {
        walk_bundles(dir, "so", false, 0, &mut seen, &mut found);
    }
    found.sort();
    found
}

/// Recursively discovers `.vst3` bundles in `dirs`.
pub(crate) fn discover_vst3_bundles(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for dir in dirs {
        walk_bundles(dir, "vst3", true, 0, &mut seen, &mut found);
    }
    found.sort();
    found
}

fn default_dirs(subdir: &str, env_var: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(home) = env::var("HOME")
        && !home.is_empty()
    {
        dirs.push(PathBuf::from(&home).join(format!(".{subdir}")));
        dirs.push(PathBuf::from(&home).join(format!(".nix-profile/lib/{subdir}")));
    }
    if let Ok(user) = env::var("USER")
        && !user.is_empty()
    {
        dirs.push(PathBuf::from(format!("/etc/profiles/per-user/{user}/lib/{subdir}")));
    }
    dirs.push(PathBuf::from(format!("/run/current-system/sw/lib/{subdir}")));
    dirs.push(PathBuf::from(format!("/usr/lib/{subdir}")));
    dirs.push(PathBuf::from(format!("/usr/local/lib/{subdir}")));

    if let Ok(env_paths) = env::var(env_var) {
        for part in env_paths.split(':') {
            push_expanded(&mut dirs, part);
        }
    }
    dirs
}

fn push_expanded(out: &mut Vec<PathBuf>, raw: &str) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Some(rest) = trimmed.strip_prefix("~/")
        && let Ok(home) = env::var("HOME")
    {
        out.push(PathBuf::from(home).join(rest));
    } else {
        out.push(PathBuf::from(trimmed));
    }
}

fn dedup_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for p in paths {
        let key = fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
        if seen.insert(key) {
            out.push(p);
        }
    }
    out
}

fn walk_bundles(
    dir: &Path,
    ext: &str,
    match_dirs_only: bool,
    depth: usize,
    seen: &mut HashSet<PathBuf>,
    out: &mut Vec<PathBuf>,
) {
    if depth > MAX_SCAN_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        let has_ext = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case(ext));

        if has_ext && (!match_dirs_only || meta.is_dir()) {
            let canon = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if seen.insert(canon) {
                out.push(path);
            }
            continue;
        }

        if meta.is_dir() {
            walk_bundles(&path, ext, match_dirs_only, depth + 1, seen, out);
        }
    }
}
