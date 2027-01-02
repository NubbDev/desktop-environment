use std::fs;
use std::path::Path;

use de_ipc::{PluginDescriptor, PluginFormat};
use serde_json::Value;

/// Scans a `.vst3` bundle directory, reading `Contents/moduleinfo.json` when available
/// (standard VST3 3.7.5+ metadata) and falling back to bundle name metadata otherwise.
pub(crate) fn scan_vst3_bundle(bundle: &Path) -> Vec<PluginDescriptor> {
    let Some(bundle_str) = bundle.to_str() else {
        return Vec::new();
    };

    let moduleinfo_path = bundle.join("Contents/moduleinfo.json");
    if let Ok(raw) = fs::read_to_string(&moduleinfo_path)
        && let Ok(parsed) = serde_json::from_str::<Value>(&raw)
    {
        let from_json = parse_moduleinfo(&parsed, bundle_str);
        if !from_json.is_empty() {
            return from_json;
        }
    }

    // Fallback for VST3 bundles without `moduleinfo.json` (e.g. rnnoise.vst3).
    let stem = bundle
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown VST3")
        .to_string();
    let (supports_mono, supports_stereo) = infer_bus_support(&stem);

    vec![PluginDescriptor {
        id: format!("vst3.{}", stem.to_ascii_lowercase().replace(' ', "_")),
        name: stem,
        vendor: String::new(),
        format: PluginFormat::Vst3,
        bundle_path: bundle_str.to_string(),
        supports_mono,
        supports_stereo,
        has_gui: true,
    }]
}

fn parse_moduleinfo(root: &Value, bundle_path: &str) -> Vec<PluginDescriptor> {
    let vendor = root
        .get("Factory Info")
        .and_then(|f| f.get("Vendor"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let Some(classes) = root.get("Classes").and_then(Value::as_array) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for cls in classes {
        let category = cls.get("Category").and_then(Value::as_str).unwrap_or("");
        if category != "Audio Module Class" {
            continue;
        }
        let cid = cls.get("CID").and_then(Value::as_str).unwrap_or("");
        let name = cls.get("Name").and_then(Value::as_str).unwrap_or("");
        if cid.is_empty() || name.is_empty() {
            continue;
        }
        let (supports_mono, supports_stereo) = infer_bus_support(name);
        out.push(PluginDescriptor {
            id: cid.to_string(),
            name: name.to_string(),
            vendor: vendor.clone(),
            format: PluginFormat::Vst3,
            bundle_path: bundle_path.to_string(),
            supports_mono,
            supports_stereo,
            has_gui: true,
        });
    }
    out
}

fn infer_bus_support(name: &str) -> (bool, bool) {
    let lower = name.to_ascii_lowercase();
    if lower.contains("mono") && !lower.contains("stereo") {
        (true, false)
    } else if lower.contains("stereo") && !lower.contains("mono") {
        (false, true)
    } else {
        (true, true)
    }
}
