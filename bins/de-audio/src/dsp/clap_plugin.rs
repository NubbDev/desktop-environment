use std::ffi::{CString, c_void};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};

use clap_sys::audio_buffer::clap_audio_buffer;
use clap_sys::entry::clap_plugin_entry;
use clap_sys::events::{clap_event_header, clap_input_events, clap_output_events};
use clap_sys::ext::gui::{
    CLAP_EXT_GUI, CLAP_WINDOW_API_X11, clap_plugin_gui, clap_window, clap_window_handle,
};
use clap_sys::ext::state::{CLAP_EXT_STATE, clap_plugin_state};
use clap_sys::factory::plugin_factory::{CLAP_PLUGIN_FACTORY_ID, clap_plugin_factory};
use clap_sys::host::clap_host;
use clap_sys::plugin::clap_plugin;
use clap_sys::process::{CLAP_PROCESS_CONTINUE, clap_process};
use clap_sys::stream::{clap_istream, clap_ostream};
use clap_sys::version::CLAP_VERSION;
use libloading::Library;

use super::clap_ext::{ClapHostState, host_get_extension, host_request_callback};
use super::x11_window::X11EditorWindow;

/// Live loaded CLAP plugin instance supporting lock-free RT audio processing and on-demand X11 GUI.
pub(crate) struct ClapInstance {
    _lib: Library,
    entry: *const clap_plugin_entry,
    plugin: *const clap_plugin,
    _host: Box<clap_host>,
    host_state: Box<ClapHostState>,
    bypassed: AtomicBool,
    active_window: Option<X11EditorWindow>,
    steady_time: i64,
}

// SAFETY: `ClapInstance` is owned by a single PipeWire channel thread; only `bypassed` is atomic.
unsafe impl Send for ClapInstance {}

impl ClapInstance {
    pub(crate) fn load(
        bundle_path: &str,
        plugin_id: &str,
        sample_rate: f64,
        max_frames: u32,
        bypassed: bool,
    ) -> Result<Self, String> {
        let c_path = CString::new(bundle_path).map_err(|_| "invalid bundle path")?;
        let c_id = CString::new(plugin_id).map_err(|_| "invalid plugin id")?;

        // SAFETY: Standard CLAP 1.2 C ABI lifecycle.
        unsafe {
            let lib = Library::new(bundle_path)
                .map_err(|err| format!("failed to load `{bundle_path}`: {err}"))?;
            let entry_sym = lib
                .get::<*const clap_plugin_entry>(b"clap_entry\0")
                .map_err(|err| format!("missing clap_entry in `{bundle_path}`: {err}"))?;
            let entry_ptr = *entry_sym;
            let entry = &*entry_ptr;

            let init_fn = entry.init.ok_or("clap_entry missing init")?;
            if !init_fn(c_path.as_ptr()) {
                return Err(format!("clap_entry.init failed for `{bundle_path}`"));
            }

            let get_factory = entry.get_factory.ok_or("clap_entry missing get_factory")?;
            let factory_ptr =
                get_factory(CLAP_PLUGIN_FACTORY_ID.as_ptr()) as *const clap_plugin_factory;
            if factory_ptr.is_null() {
                return Err("CLAP plugin factory is null".into());
            }
            let factory = &*factory_ptr;
            let create_fn = factory
                .create_plugin
                .ok_or("CLAP factory missing create_plugin")?;

            let mut host_state = Box::new(ClapHostState::new());
            let host = Box::new(clap_host {
                clap_version: CLAP_VERSION,
                host_data: (&mut *host_state as *mut ClapHostState).cast::<c_void>(),
                name: c"de-audio".as_ptr(),
                vendor: c"de-audio".as_ptr(),
                url: c"https://localhost".as_ptr(),
                version: c"0.1.0".as_ptr(),
                get_extension: Some(host_get_extension),
                request_restart: Some(host_noop),
                request_process: Some(host_noop),
                request_callback: Some(host_request_callback),
            });

            let plugin_ptr = create_fn(factory_ptr, &*host, c_id.as_ptr());
            if plugin_ptr.is_null() {
                return Err(format!("create_plugin failed for `{plugin_id}`"));
            }
            let plugin = &*plugin_ptr;
            if !plugin.init.is_some_and(|f| f(plugin_ptr)) {
                if let Some(destroy) = plugin.destroy {
                    destroy(plugin_ptr);
                }
                return Err(format!("plugin.init failed for `{plugin_id}`"));
            }
            if !plugin
                .activate
                .is_some_and(|f| f(plugin_ptr, sample_rate, 1, max_frames))
            {
                if let Some(destroy) = plugin.destroy {
                    destroy(plugin_ptr);
                }
                return Err(format!("plugin.activate failed for `{plugin_id}`"));
            }
            if let Some(start) = plugin.start_processing {
                let _ = start(plugin_ptr);
            }

            Ok(Self {
                _lib: lib,
                entry: entry_ptr,
                plugin: plugin_ptr,
                _host: host,
                host_state,
                bypassed: AtomicBool::new(bypassed),
                active_window: None,
                steady_time: 0,
            })
        }
    }

    pub(crate) fn set_bypassed(&self, bypassed: bool) {
        self.bypassed.store(bypassed, Ordering::Relaxed);
    }

    pub(crate) fn is_gui_open(&self) -> bool {
        self.active_window.is_some()
    }

    /// Serializes the plugin's internal parameters/preset via `CLAP_EXT_STATE`.
    pub(crate) fn save_state(&self) -> Option<Vec<u8>> {
        // SAFETY: Standard CLAP_EXT_STATE save call with a valid `clap_ostream`.
        unsafe {
            let plugin = &*self.plugin;
            let get_ext = plugin.get_extension?;
            let state_ptr =
                get_ext(self.plugin, CLAP_EXT_STATE.as_ptr()) as *const clap_plugin_state;
            if state_ptr.is_null() {
                return None;
            }
            let save_fn = (*state_ptr).save?;
            let mut buffer: Vec<u8> = Vec::new();
            let ostream = clap_ostream {
                ctx: (&mut buffer as *mut Vec<u8>).cast::<c_void>(),
                write: Some(clap_ostream_write),
            };
            if save_fn(self.plugin, &ostream) && !buffer.is_empty() {
                Some(buffer)
            } else {
                None
            }
        }
    }

    /// Restores the plugin's internal parameters/preset via `CLAP_EXT_STATE`.
    pub(crate) fn load_state(&self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        // SAFETY: Standard CLAP_EXT_STATE load call with a valid `clap_istream`.
        unsafe {
            let plugin = &*self.plugin;
            let Some(get_ext) = plugin.get_extension else {
                return;
            };
            let state_ptr =
                get_ext(self.plugin, CLAP_EXT_STATE.as_ptr()) as *const clap_plugin_state;
            if state_ptr.is_null() {
                return;
            }
            let Some(load_fn) = (*state_ptr).load else {
                return;
            };
            let mut cursor: (&[u8], usize) = (data, 0);
            let istream = clap_istream {
                ctx: (&mut cursor as *mut (&[u8], usize)).cast::<c_void>(),
                read: Some(clap_istream_read),
            };
            let _ = load_fn(self.plugin, &istream);
        }
    }

    /// Lock-free real-time audio processing callback (0 heap allocations).
    pub(crate) fn process(
        &mut self,
        in_ptrs: &mut [*mut f32],
        out_ptrs: &mut [*mut f32],
        frames: u32,
    ) {
        let ch_count = in_ptrs.len().min(out_ptrs.len());
        if ch_count == 0 || frames == 0 {
            return;
        }

        if self.bypassed.load(Ordering::Relaxed) {
            for ch in 0..ch_count {
                // SAFETY: Caller guarantees valid slices of length `frames`.
                unsafe {
                    ptr::copy_nonoverlapping(in_ptrs[ch], out_ptrs[ch], frames as usize);
                }
            }
            return;
        }

        let in_buf = clap_audio_buffer {
            data32: in_ptrs.as_mut_ptr(),
            data64: ptr::null_mut(),
            channel_count: ch_count as u32,
            latency: 0,
            constant_mask: 0,
        };
        let mut out_buf = clap_audio_buffer {
            data32: out_ptrs.as_mut_ptr(),
            data64: ptr::null_mut(),
            channel_count: ch_count as u32,
            latency: 0,
            constant_mask: 0,
        };
        let empty_in = clap_input_events {
            ctx: ptr::null_mut(),
            size: Some(empty_events_size),
            get: Some(empty_events_get),
        };
        let empty_out = clap_output_events {
            ctx: ptr::null_mut(),
            try_push: Some(empty_events_push),
        };

        let proc_ctx = clap_process {
            steady_time: self.steady_time,
            frames_count: frames,
            transport: ptr::null(),
            audio_inputs: &in_buf,
            audio_outputs: &mut out_buf,
            audio_inputs_count: 1,
            audio_outputs_count: 1,
            in_events: &empty_in,
            out_events: &empty_out,
        };

        // SAFETY: Valid CLAP plugin handle & buffers for `frames` samples.
        unsafe {
            let plugin = &*self.plugin;
            if let Some(process_fn) = plugin.process {
                let _ = process_fn(self.plugin, &proc_ctx);
            } else {
                for ch in 0..ch_count {
                    ptr::copy_nonoverlapping(in_ptrs[ch], out_ptrs[ch], frames as usize);
                }
            }
        }
        self.steady_time += i64::from(frames);
    }

    pub(crate) fn open_gui(&mut self, title: &str) -> Result<(), String> {
        if self.active_window.is_some() {
            return Ok(());
        }

        // SAFETY: CLAP_EXT_GUI X11 embedding lifecycle.
        unsafe {
            let plugin = &*self.plugin;
            let get_ext = plugin.get_extension.ok_or("plugin has no extensions")?;
            let gui_ptr = get_ext(self.plugin, CLAP_EXT_GUI.as_ptr()) as *const clap_plugin_gui;
            if gui_ptr.is_null() {
                return Err("plugin does not expose a native GUI".into());
            }
            let gui = &*gui_ptr;

            let supported = gui
                .is_api_supported
                .is_some_and(|f| f(self.plugin, CLAP_WINDOW_API_X11.as_ptr(), false));
            if !supported {
                return Err("plugin does not support X11 embedded GUI".into());
            }

            if !gui
                .create
                .is_some_and(|f| f(self.plugin, CLAP_WINDOW_API_X11.as_ptr(), false))
            {
                return Err("clap_plugin_gui.create failed".into());
            }

            let mut width = 640u32;
            let mut height = 420u32;
            if let Some(get_size) = gui.get_size {
                let _ = get_size(self.plugin, &mut width, &mut height);
            }

            let window = X11EditorWindow::open(title, width as u16, height as u16)?;
            let clap_win = clap_window {
                api: CLAP_WINDOW_API_X11.as_ptr(),
                specific: clap_window_handle { x11: window.xid() },
            };

            if !gui
                .set_parent
                .is_some_and(|f| f(self.plugin, &clap_win))
            {
                if let Some(destroy) = gui.destroy {
                    destroy(self.plugin);
                }
                return Err("clap_plugin_gui.set_parent failed".into());
            }

            window.resize(width.max(320), height.max(200));
            if let Some(show) = gui.show {
                let _ = show(self.plugin);
            }

            self.active_window = Some(window);
            Ok(())
        }
    }

    pub(crate) fn close_gui(&mut self) {
        if self.active_window.is_none() {
            return;
        }
        // SAFETY: Hide and destroy CLAP GUI before dropping the parent X11 window.
        unsafe {
            let plugin = &*self.plugin;
            if let Some(get_ext) = plugin.get_extension {
                let gui_ptr = get_ext(self.plugin, CLAP_EXT_GUI.as_ptr()) as *const clap_plugin_gui;
                if !gui_ptr.is_null() {
                    let gui = &*gui_ptr;
                    if let Some(hide) = gui.hide {
                        let _ = hide(self.plugin);
                    }
                    if let Some(destroy) = gui.destroy {
                        destroy(self.plugin);
                    }
                }
            }
        }
        self.active_window = None;
    }

    /// Pumps plugin main-thread callbacks, CLAP timers/POSIX FDs, and X11 close events.
    pub(crate) fn poll_main_thread(&mut self) {
        if self
            .host_state
            .needs_main_callback
            .swap(false, Ordering::AcqRel)
        {
            unsafe {
                let plugin = &*self.plugin;
                if let Some(cb) = plugin.on_main_thread {
                    cb(self.plugin);
                }
            }
        }

        self.host_state
            .poll_events(self.plugin, self.active_window.as_ref());

        if let Some(win) = &self.active_window
            && win.poll_closed()
        {
            self.close_gui();
        }
    }
}

impl Drop for ClapInstance {
    fn drop(&mut self) {
        self.close_gui();
        // SAFETY: Standard CLAP teardown order.
        unsafe {
            let plugin = &*self.plugin;
            if let Some(stop) = plugin.stop_processing {
                stop(self.plugin);
            }
            if let Some(deactivate) = plugin.deactivate {
                deactivate(self.plugin);
            }
            if let Some(destroy) = plugin.destroy {
                destroy(self.plugin);
            }
            let entry = &*self.entry;
            if let Some(deinit) = entry.deinit {
                deinit();
            }
        }
    }
}

unsafe extern "C" fn host_noop(_host: *const clap_host) {}

unsafe extern "C" fn empty_events_size(_list: *const clap_input_events) -> u32 {
    0
}

unsafe extern "C" fn empty_events_get(
    _list: *const clap_input_events,
    _index: u32,
) -> *const clap_event_header {
    ptr::null()
}

unsafe extern "C" fn empty_events_push(
    _list: *const clap_output_events,
    _event: *const clap_event_header,
) -> bool {
    let _ = CLAP_PROCESS_CONTINUE;
    true
}

unsafe extern "C" fn clap_ostream_write(
    stream: *const clap_ostream,
    buffer: *const c_void,
    size: u64,
) -> i64 {
    if stream.is_null() || buffer.is_null() {
        return -1;
    }
    unsafe {
        let out = &mut *((*stream).ctx.cast::<Vec<u8>>());
        let slice = std::slice::from_raw_parts(buffer.cast::<u8>(), size as usize);
        out.extend_from_slice(slice);
    }
    size as i64
}

unsafe extern "C" fn clap_istream_read(
    stream: *const clap_istream,
    buffer: *mut c_void,
    size: u64,
) -> i64 {
    if stream.is_null() || buffer.is_null() {
        return -1;
    }
    unsafe {
        let (data, pos) = &mut *((*stream).ctx.cast::<(&[u8], usize)>());
        let remaining = data.len().saturating_sub(*pos);
        let to_copy = remaining.min(size as usize);
        if to_copy > 0 {
            ptr::copy_nonoverlapping(data.as_ptr().add(*pos), buffer.cast::<u8>(), to_copy);
            *pos += to_copy;
        }
        to_copy as i64
    }
}
