use std::ffi::{CStr, CString, c_char, c_void};
use std::path::Path;
use std::ptr;

use clap_sys::entry::clap_plugin_entry;
use clap_sys::ext::audio_ports::{CLAP_EXT_AUDIO_PORTS, clap_audio_port_info, clap_plugin_audio_ports};
use clap_sys::ext::gui::{CLAP_EXT_GUI, CLAP_WINDOW_API_X11, clap_plugin_gui};
use clap_sys::factory::plugin_factory::{CLAP_PLUGIN_FACTORY_ID, clap_plugin_factory};
use clap_sys::host::clap_host;
use clap_sys::version::CLAP_VERSION;
use de_ipc::{PluginDescriptor, PluginFormat};
use libloading::Library;

/// Probes a single `.clap` shared library and returns all discovered plugin descriptors
/// with exact Mono/Stereo bus compatibility and X11 GUI support.
pub(crate) fn scan_clap_file(path: &Path) -> Vec<PluginDescriptor> {
    let mut results = Vec::new();
    let Some(path_str) = path.to_str() else {
        return results;
    };
    let Ok(c_path) = CString::new(path_str) else {
        return results;
    };

    // SAFETY: Loading a CLAP shared library follows the CLAP C ABI (`clap_entry` symbol).
    unsafe {
        let Ok(lib) = Library::new(path) else {
            tracing::warn!(path = %path.display(), "failed to dlopen CLAP plugin");
            return results;
        };

        let Ok(entry_sym) = lib.get::<*const clap_plugin_entry>(b"clap_entry\0") else {
            tracing::warn!(path = %path.display(), "missing clap_entry symbol");
            return results;
        };
        let entry = &**entry_sym;

        let Some(init_fn) = entry.init else {
            return results;
        };
        if !init_fn(c_path.as_ptr()) {
            tracing::warn!(path = %path.display(), "clap_entry.init() returned false");
            return results;
        }

        if let Some(get_factory) = entry.get_factory {
            let factory_ptr = get_factory(CLAP_PLUGIN_FACTORY_ID.as_ptr()) as *const clap_plugin_factory;
            if !factory_ptr.is_null() {
                let factory = &*factory_ptr;
                let count = factory.get_plugin_count.map_or(0, |f| f(factory_ptr));
                for idx in 0..count {
                    if let Some(desc) = probe_factory_index(factory_ptr, idx, path_str) {
                        results.push(desc);
                    }
                }
            }
        }

        if let Some(deinit_fn) = entry.deinit {
            deinit_fn();
        }
    }

    results
}

unsafe fn probe_factory_index(
    factory_ptr: *const clap_plugin_factory,
    index: u32,
    bundle_path: &str,
) -> Option<PluginDescriptor> {
    let factory = unsafe { &*factory_ptr };
    let desc_ptr = unsafe { factory.get_plugin_descriptor?(factory_ptr, index) };
    if desc_ptr.is_null() {
        return None;
    }
    let desc = unsafe { &*desc_ptr };
    let id = unsafe { cstr_to_string(desc.id) };
    let name = unsafe { cstr_to_string(desc.name) };
    let vendor = unsafe { cstr_to_string(desc.vendor) };
    if id.is_empty() || name.is_empty() {
        return None;
    }

    let (supports_mono, supports_stereo, has_gui) =
        unsafe { probe_plugin_caps(factory_ptr, desc.id, &name) };

    Some(PluginDescriptor {
        id,
        name,
        vendor,
        format: PluginFormat::Clap,
        bundle_path: bundle_path.to_string(),
        supports_mono,
        supports_stereo,
        has_gui,
    })
}

unsafe fn probe_plugin_caps(
    factory_ptr: *const clap_plugin_factory,
    plugin_id: *const c_char,
    name: &str,
) -> (bool, bool, bool) {
    let factory = unsafe { &*factory_ptr };
    let Some(create_fn) = factory.create_plugin else {
        return infer_bus_from_name(name);
    };

    let host = scan_host();
    let plugin_ptr = unsafe { create_fn(factory_ptr, &host, plugin_id) };
    if plugin_ptr.is_null() {
        return infer_bus_from_name(name);
    }

    let plugin = unsafe { &*plugin_ptr };
    let inited = plugin.init.is_some_and(|f| unsafe { f(plugin_ptr) });
    if !inited {
        if let Some(destroy) = plugin.destroy {
            unsafe { destroy(plugin_ptr) };
        }
        return infer_bus_from_name(name);
    }

    let mut mono = false;
    let mut stereo = false;
    let mut has_gui = false;

    if let Some(get_ext) = plugin.get_extension {
        let ports_ptr =
            unsafe { get_ext(plugin_ptr, CLAP_EXT_AUDIO_PORTS.as_ptr()) } as *const clap_plugin_audio_ports;
        if !ports_ptr.is_null() {
            let ports = unsafe { &*ports_ptr };
            let in_count = ports.count.map_or(0, |f| unsafe { f(plugin_ptr, true) });
            let out_count = ports.count.map_or(0, |f| unsafe { f(plugin_ptr, false) });

            let mut in_ch = 0u32;
            let mut out_ch = 0u32;
            if in_count > 0
                && let Some(get_fn) = ports.get
            {
                let mut info: clap_audio_port_info = unsafe { std::mem::zeroed() };
                if unsafe { get_fn(plugin_ptr, 0, true, &mut info) } {
                    in_ch = info.channel_count;
                }
            }
            if out_count > 0
                && let Some(get_fn) = ports.get
            {
                let mut info: clap_audio_port_info = unsafe { std::mem::zeroed() };
                if unsafe { get_fn(plugin_ptr, 0, false, &mut info) } {
                    out_ch = info.channel_count;
                }
            }

            if in_ch == 1 && out_ch == 1 {
                mono = true;
            } else if in_ch == 2 && out_ch == 2 {
                stereo = true;
            } else if in_ch == 1 && out_ch == 2 {
                mono = true;
                stereo = true;
            }
        }

        let gui_ptr =
            unsafe { get_ext(plugin_ptr, CLAP_EXT_GUI.as_ptr()) } as *const clap_plugin_gui;
        if !gui_ptr.is_null() {
            let gui = unsafe { &*gui_ptr };
            has_gui = gui
                .is_api_supported
                .is_some_and(|f| unsafe { f(plugin_ptr, CLAP_WINDOW_API_X11.as_ptr(), false) });
        }
    }

    if let Some(destroy) = plugin.destroy {
        unsafe { destroy(plugin_ptr) };
    }

    if !mono && !stereo {
        let (m, s, _) = infer_bus_from_name(name);
        return (m, s, has_gui);
    }

    (mono, stereo, has_gui)
}

fn infer_bus_from_name(name: &str) -> (bool, bool, bool) {
    let lower = name.to_ascii_lowercase();
    if lower.contains("mono") && !lower.contains("stereo") {
        (true, false, true)
    } else if lower.contains("stereo") && !lower.contains("mono") {
        (false, true, true)
    } else {
        (true, true, true)
    }
}

unsafe fn cstr_to_string(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned()
}

fn scan_host() -> clap_host {
    clap_host {
        clap_version: CLAP_VERSION,
        host_data: ptr::null_mut(),
        name: c"de-audio".as_ptr(),
        vendor: c"de-audio".as_ptr(),
        url: c"https://localhost".as_ptr(),
        version: c"0.1.0".as_ptr(),
        get_extension: Some(noop_get_extension),
        request_restart: Some(noop_host_cb),
        request_process: Some(noop_host_cb),
        request_callback: Some(noop_host_cb),
    }
}

unsafe extern "C" fn noop_get_extension(
    _host: *const clap_host,
    _ext_id: *const c_char,
) -> *const c_void {
    ptr::null()
}

unsafe extern "C" fn noop_host_cb(_host: *const clap_host) {}
