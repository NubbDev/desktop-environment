use std::path::Path;
use std::ptr;

use de_ipc::{PluginDescriptor, PluginFormat};
use libloading::Library;

use super::vst2_abi::{
    EFF_CLOSE, EFF_FLAGS_HAS_EDITOR, EFF_GET_EFFECT_NAME, EFF_GET_VENDOR_STRING, EFF_OPEN,
    VST_MAGIC, VstEntryFn, default_host_callback, dispatch, dispatch_string,
};

/// Probes a single Linux VST2 `.so` library and returns its descriptor with exact
/// Mono/Stereo bus compatibility and X11 editor flag.
pub(crate) fn scan_vst2_file(path: &Path) -> Option<PluginDescriptor> {
    let path_str = path.to_str()?;

    // SAFETY: Standard VST2 C ABI (`VSTPluginMain` / `main` entry point).
    unsafe {
        let lib = Library::new(path).ok()?;
        let entry: VstEntryFn = if let Ok(sym) = lib.get::<VstEntryFn>(b"VSTPluginMain\0") {
            *sym
        } else if let Ok(sym) = lib.get::<VstEntryFn>(b"main\0") {
            *sym
        } else {
            return None;
        };

        let effect = entry(default_host_callback);
        if effect.is_null() || (*effect).magic != VST_MAGIC {
            return None;
        }

        let _ = dispatch(effect, EFF_OPEN, 0, 0, ptr::null_mut(), 0.0);

        let raw_name = dispatch_string(effect, EFF_GET_EFFECT_NAME);
        let vendor = dispatch_string(effect, EFF_GET_VENDOR_STRING);
        let num_inputs = (*effect).num_inputs;
        let num_outputs = (*effect).num_outputs;
        let has_gui = ((*effect).flags & EFF_FLAGS_HAS_EDITOR) != 0;
        let unique_id = (*effect).unique_id;

        let _ = dispatch(effect, EFF_CLOSE, 0, 0, ptr::null_mut(), 0.0);

        let fallback_name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Unknown VST2")
            .to_string();
        let name = if raw_name.is_empty() {
            fallback_name
        } else {
            raw_name
        };

        let supports_mono = num_inputs == 1 && (num_outputs == 1 || num_outputs == 2);
        let supports_stereo =
            (num_inputs >= 2 && num_outputs >= 2) || (num_inputs == 1 && num_outputs == 2);

        let id = if unique_id != 0 {
            format!("vst2.{unique_id:08x}")
        } else {
            format!("vst2.{}", name.to_ascii_lowercase().replace(' ', "_"))
        };

        Some(PluginDescriptor {
            id,
            name,
            vendor,
            format: PluginFormat::Vst2,
            bundle_path: path_str.to_string(),
            supports_mono,
            supports_stereo,
            has_gui,
        })
    }
}
