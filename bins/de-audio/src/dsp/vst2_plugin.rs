use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};

use libloading::Library;

use crate::plugins::vst2_abi::{
    AEffect, EFF_CLOSE, EFF_EDIT_CLOSE, EFF_EDIT_GET_RECT, EFF_EDIT_IDLE, EFF_EDIT_OPEN,
    EFF_FLAGS_HAS_EDITOR, EFF_FLAGS_PROGRAM_CHUNKS, EFF_GET_CHUNK, EFF_MAINS_CHANGED, EFF_OPEN,
    EFF_SET_BLOCK_SIZE, EFF_SET_CHUNK, EFF_SET_SAMPLE_RATE, ERect, VST_MAGIC, VstEntryFn,
    default_host_callback, dispatch,
};

use super::x11_window::X11EditorWindow;

/// Live loaded VST2 plugin instance supporting lock-free RT audio processing and on-demand X11 GUI.
pub(crate) struct Vst2Instance {
    _lib: Library,
    effect: *mut AEffect,
    num_inputs: usize,
    num_outputs: usize,
    /// Pre-allocated silent input / discard output buffers for multi-channel plugins (e.g. SPARTA).
    pad_in: Vec<f32>,
    pad_out: Vec<f32>,
    in_ptr_scratch: Vec<*mut f32>,
    out_ptr_scratch: Vec<*mut f32>,
    bypassed: AtomicBool,
    active_window: Option<X11EditorWindow>,
}

// SAFETY: `Vst2Instance` is owned by a single PipeWire channel thread; only `bypassed` is atomic.
unsafe impl Send for Vst2Instance {}

impl Vst2Instance {
    pub(crate) fn load(
        bundle_path: &str,
        sample_rate: f64,
        max_frames: u32,
        bypassed: bool,
    ) -> Result<Self, String> {
        // SAFETY: Standard VST2 C ABI lifecycle.
        unsafe {
            let lib = Library::new(bundle_path)
                .map_err(|err| format!("failed to load VST2 `{bundle_path}`: {err}"))?;
            let entry: VstEntryFn = if let Ok(sym) = lib.get::<VstEntryFn>(b"VSTPluginMain\0") {
                *sym
            } else if let Ok(sym) = lib.get::<VstEntryFn>(b"main\0") {
                *sym
            } else {
                return Err(format!("missing VSTPluginMain in `{bundle_path}`"));
            };

            let effect = entry(default_host_callback);
            if effect.is_null() || (*effect).magic != VST_MAGIC {
                return Err(format!("invalid VST2 AEffect in `{bundle_path}`"));
            }

            let _ = dispatch(effect, EFF_OPEN, 0, 0, ptr::null_mut(), 0.0);
            let _ = dispatch(
                effect,
                EFF_SET_SAMPLE_RATE,
                0,
                0,
                ptr::null_mut(),
                sample_rate as f32,
            );
            let _ = dispatch(
                effect,
                EFF_SET_BLOCK_SIZE,
                0,
                max_frames as isize,
                ptr::null_mut(),
                0.0,
            );
            let _ = dispatch(effect, EFF_MAINS_CHANGED, 0, 1, ptr::null_mut(), 0.0);

            let num_inputs = (*effect).num_inputs.max(0) as usize;
            let num_outputs = (*effect).num_outputs.max(0) as usize;

            Ok(Self {
                _lib: lib,
                effect,
                num_inputs,
                num_outputs,
                pad_in: vec![0.0; max_frames as usize],
                pad_out: vec![0.0; max_frames as usize],
                in_ptr_scratch: vec![ptr::null_mut(); num_inputs.max(2)],
                out_ptr_scratch: vec![ptr::null_mut(); num_outputs.max(2)],
                bypassed: AtomicBool::new(bypassed),
                active_window: None,
            })
        }
    }

    pub(crate) fn set_bypassed(&self, bypassed: bool) {
        self.bypassed.store(bypassed, Ordering::Relaxed);
    }

    pub(crate) fn is_gui_open(&self) -> bool {
        self.active_window.is_some()
    }

    /// Serializes the VST2 plugin's preset state (`EFF_GET_CHUNK` if supported, else parameter floats).
    pub(crate) fn save_state(&self) -> Option<Vec<u8>> {
        // SAFETY: Standard VST2 chunk or parameter array serialization.
        unsafe {
            if ((*self.effect).flags & EFF_FLAGS_PROGRAM_CHUNKS) != 0 {
                let mut chunk_ptr: *mut c_void = ptr::null_mut();
                let len = dispatch(
                    self.effect,
                    EFF_GET_CHUNK,
                    0,
                    0,
                    (&mut chunk_ptr as *mut *mut c_void).cast::<c_void>(),
                    0.0,
                );
                if len > 0 && !chunk_ptr.is_null() {
                    let mut out = Vec::with_capacity(len as usize + 1);
                    out.push(b'C');
                    let slice = std::slice::from_raw_parts(chunk_ptr.cast::<u8>(), len as usize);
                    out.extend_from_slice(slice);
                    return Some(out);
                }
            }

            let num_params = (*self.effect).num_params.max(0) as usize;
            let get_param = (*self.effect).get_parameter?;
            if num_params == 0 {
                return None;
            }
            let mut out = Vec::with_capacity(1 + num_params * 4);
            out.push(b'P');
            for i in 0..num_params {
                let val = get_param(self.effect, i as i32);
                out.extend_from_slice(&val.to_le_bytes());
            }
            Some(out)
        }
    }

    /// Restores the VST2 plugin's preset state (`EFF_SET_CHUNK` or parameter floats).
    pub(crate) fn load_state(&self, data: &[u8]) {
        let Some((&tag, payload)) = data.split_first() else {
            return;
        };
        // SAFETY: Standard VST2 chunk or parameter restoration.
        unsafe {
            match tag {
                b'C' if !payload.is_empty() => {
                    let _ = dispatch(
                        self.effect,
                        EFF_SET_CHUNK,
                        0,
                        payload.len() as isize,
                        payload.as_ptr() as *mut c_void,
                        0.0,
                    );
                }
                b'P' => {
                    let Some(set_param) = (*self.effect).set_parameter else {
                        return;
                    };
                    let num_params = (*self.effect).num_params.max(0) as usize;
                    for (i, chunk) in payload.chunks_exact(4).take(num_params).enumerate() {
                        let val = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                        set_param(self.effect, i as i32, val);
                    }
                }
                _ => {}
            }
        }
    }

    /// Lock-free real-time VST2 audio processing callback (0 heap allocations).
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

        let n_in = self.num_inputs.max(ch_count);
        let n_out = self.num_outputs.max(ch_count);
        let pad_in_ptr = self.pad_in.as_mut_ptr();
        let pad_out_ptr = self.pad_out.as_mut_ptr();

        for i in 0..n_in {
            self.in_ptr_scratch[i] = if i < ch_count { in_ptrs[i] } else { pad_in_ptr };
        }
        for i in 0..n_out {
            self.out_ptr_scratch[i] = if i < ch_count { out_ptrs[i] } else { pad_out_ptr };
        }

        // SAFETY: Valid `AEffect` and properly sized channel pointer arrays.
        unsafe {
            if let Some(proc_fn) = (*self.effect).process_replacing {
                proc_fn(
                    self.effect,
                    self.in_ptr_scratch.as_mut_ptr(),
                    self.out_ptr_scratch.as_mut_ptr(),
                    frames as i32,
                );
            } else {
                for ch in 0..ch_count {
                    ptr::copy_nonoverlapping(in_ptrs[ch], out_ptrs[ch], frames as usize);
                }
            }
        }
    }

    pub(crate) fn open_gui(&mut self, title: &str) -> Result<(), String> {
        if self.active_window.is_some() {
            return Ok(());
        }

        // SAFETY: VST2 `EFF_EDIT_GET_RECT` + `EFF_EDIT_OPEN(xid)` lifecycle.
        unsafe {
            if ((*self.effect).flags & EFF_FLAGS_HAS_EDITOR) == 0 {
                return Err("VST2 plugin does not have a native GUI".into());
            }

            let mut rect_ptr: *mut ERect = ptr::null_mut();
            let _ = dispatch(
                self.effect,
                EFF_EDIT_GET_RECT,
                0,
                0,
                (&mut rect_ptr as *mut *mut ERect).cast::<c_void>(),
                0.0,
            );
            let (mut width, mut height) = if !rect_ptr.is_null() {
                let r = *rect_ptr;
                (
                    (r.right - r.left).max(320) as u16,
                    (r.bottom - r.top).max(200) as u16,
                )
            } else {
                (640, 420)
            };

            let window = X11EditorWindow::open(title, width, height)?;
            let _ = dispatch(
                self.effect,
                EFF_EDIT_OPEN,
                0,
                0,
                window.xid() as usize as *mut c_void,
                0.0,
            );

            // Re-query rect after `EFF_EDIT_OPEN` (some VST2 plugins only compute size after open).
            rect_ptr = ptr::null_mut();
            let _ = dispatch(
                self.effect,
                EFF_EDIT_GET_RECT,
                0,
                0,
                (&mut rect_ptr as *mut *mut ERect).cast::<c_void>(),
                0.0,
            );
            if !rect_ptr.is_null() {
                let r = *rect_ptr;
                width = (r.right - r.left).max(320) as u16;
                height = (r.bottom - r.top).max(200) as u16;
                window.resize(u32::from(width), u32::from(height));
            }

            self.active_window = Some(window);
            Ok(())
        }
    }

    pub(crate) fn close_gui(&mut self) {
        if self.active_window.is_none() {
            return;
        }
        // SAFETY: Close VST2 editor before destroying parent X11 window.
        unsafe {
            let _ = dispatch(self.effect, EFF_EDIT_CLOSE, 0, 0, ptr::null_mut(), 0.0);
        }
        self.active_window = None;
    }

    /// Pumps `EFF_EDIT_IDLE` and closes the editor cleanly if the user closed the X11 window.
    pub(crate) fn poll_main_thread(&mut self) {
        if self.active_window.is_some() {
            unsafe {
                let _ = dispatch(self.effect, EFF_EDIT_IDLE, 0, 0, ptr::null_mut(), 0.0);
            }
        }
        if let Some(win) = &self.active_window
            && win.poll_closed()
        {
            self.close_gui();
        }
    }
}

impl Drop for Vst2Instance {
    fn drop(&mut self) {
        self.close_gui();
        // SAFETY: Standard VST2 teardown order.
        unsafe {
            let _ = dispatch(self.effect, EFF_MAINS_CHANGED, 0, 0, ptr::null_mut(), 0.0);
            let _ = dispatch(self.effect, EFF_CLOSE, 0, 0, ptr::null_mut(), 0.0);
        }
    }
}
