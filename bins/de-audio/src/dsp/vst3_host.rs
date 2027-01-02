use std::ffi::c_void;
use std::ptr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use vst3::Steinberg::Linux::{
    FileDescriptor, IEventHandler, IEventHandlerTrait, IRunLoop, IRunLoopTrait, ITimerHandler,
    ITimerHandlerTrait, TimerInterval,
};
use vst3::Steinberg::Vst::{IHostApplication, IHostApplicationTrait, String128};
use vst3::Steinberg::{
    IBStream, IBStreamTrait, IPlugFrame, IPlugFrameTrait, IPlugView, IPlugViewTrait, ViewRect,
    kInvalidArgument, kNotImplemented, kResultFalse, kResultOk, tresult, uint32,
};
use vst3::{Class, ComPtr, ComRef};

use super::x11_window::X11EditorWindow;

/// In-memory COM `IBStream` backed by `Vec<u8>` for VST3 `getState`/`setState` serialization.
pub(crate) struct Vst3MemStream {
    inner: Mutex<(Vec<u8>, usize)>,
}

impl Vst3MemStream {
    pub(crate) fn new(initial: Vec<u8>) -> Self {
        Self {
            inner: Mutex::new((initial, 0)),
        }
    }

    pub(crate) fn take_bytes(&self) -> Vec<u8> {
        self.inner
            .lock()
            .map(|g| g.0.clone())
            .unwrap_or_default()
    }
}

impl Class for Vst3MemStream {
    type Interfaces = (IBStream,);
}

impl IBStreamTrait for Vst3MemStream {
    unsafe fn read(&self, buffer: *mut c_void, num_bytes: i32, num_bytes_read: *mut i32) -> tresult {
        if buffer.is_null() || num_bytes < 0 {
            return kInvalidArgument;
        }
        let Ok(mut guard) = self.inner.lock() else {
            return kResultFalse;
        };
        let (data, pos) = &mut *guard;
        let remaining = data.len().saturating_sub(*pos);
        let to_read = remaining.min(num_bytes as usize);
        if to_read > 0 {
            unsafe { ptr::copy_nonoverlapping(data.as_ptr().add(*pos), buffer.cast::<u8>(), to_read) };
            *pos += to_read;
        }
        if !num_bytes_read.is_null() {
            unsafe { *num_bytes_read = to_read as i32 };
        }
        kResultOk
    }

    unsafe fn write(
        &self,
        buffer: *mut c_void,
        num_bytes: i32,
        num_bytes_written: *mut i32,
    ) -> tresult {
        if buffer.is_null() || num_bytes < 0 {
            return kInvalidArgument;
        }
        let Ok(mut guard) = self.inner.lock() else {
            return kResultFalse;
        };
        let (data, pos) = &mut *guard;
        let slice = unsafe { std::slice::from_raw_parts(buffer.cast::<u8>(), num_bytes as usize) };
        let end = *pos + slice.len();
        if end > data.len() {
            data.resize(end, 0);
        }
        data[*pos..end].copy_from_slice(slice);
        *pos = end;
        if !num_bytes_written.is_null() {
            unsafe { *num_bytes_written = slice.len() as i32 };
        }
        kResultOk
    }

    unsafe fn seek(&self, pos: i64, mode: i32, result: *mut i64) -> tresult {
        let Ok(mut guard) = self.inner.lock() else {
            return kResultFalse;
        };
        let (data, cursor) = &mut *guard;
        let new_pos: i64 = match mode {
            0 => pos,                       // kIBSeekSet
            1 => *cursor as i64 + pos,      // kIBSeekCur
            2 => data.len() as i64 + pos,   // kIBSeekEnd
            _ => return kInvalidArgument,
        };
        if new_pos < 0 {
            return kInvalidArgument;
        }
        *cursor = new_pos as usize;
        if !result.is_null() {
            unsafe { *result = new_pos };
        }
        kResultOk
    }

    unsafe fn tell(&self, pos: *mut i64) -> tresult {
        if pos.is_null() {
            return kInvalidArgument;
        }
        let Ok(guard) = self.inner.lock() else {
            return kResultFalse;
        };
        unsafe { *pos = guard.1 as i64 };
        kResultOk
    }
}

/// Combined COM host object implementing `IHostApplication`, `IPlugFrame`, and `Linux::IRunLoop`
/// so VST3 plugins can run X11 timers, poll X11 display FDs, and resize their floating window.
pub(crate) struct Vst3HostFrame {
    fds: Mutex<Vec<(FileDescriptor, ComPtr<IEventHandler>)>>,
    timers: Mutex<Vec<(TimerInterval, Instant, ComPtr<ITimerHandler>)>>,
    pending_resize: Mutex<Option<(u32, u32)>>,
}

// SAFETY: `Vst3HostFrame` is only polled on the single PipeWire channel MainLoop thread.
unsafe impl Send for Vst3HostFrame {}
unsafe impl Sync for Vst3HostFrame {}

impl Vst3HostFrame {
    pub(crate) fn new() -> Self {
        Self {
            fds: Mutex::new(Vec::new()),
            timers: Mutex::new(Vec::new()),
            pending_resize: Mutex::new(None),
        }
    }

    pub(crate) fn clear_gui_handlers(&self) {
        if let Ok(mut fds) = self.fds.lock() {
            fds.clear();
        }
        if let Ok(mut timers) = self.timers.lock() {
            timers.clear();
        }
    }

    /// Pumps registered VST3 `IRunLoop` timers, POSIX FDs, and pending editor window resizes.
    pub(crate) fn poll_events(&self, window: Option<&X11EditorWindow>) {
        if let Ok(mut guard) = self.pending_resize.lock()
            && let Some((w, h)) = guard.take()
            && let Some(win) = window
        {
            win.resize(w.max(200), h.max(120));
        }

        // 1. Fire due VST3 timers.
        let due_timers: Vec<ComPtr<ITimerHandler>> = {
            let mut out = Vec::new();
            if let Ok(mut timers) = self.timers.lock() {
                let now = Instant::now();
                for (interval, last_fired, handler) in timers.iter_mut() {
                    let ms = (*interval).max(10);
                    if now.duration_since(*last_fired) >= Duration::from_millis(ms) {
                        *last_fired = now;
                        out.push(handler.clone());
                    }
                }
            }
            out
        };
        for handler in due_timers {
            unsafe { handler.onTimer() };
        }

        // 2. Non-blocking poll on registered POSIX FDs (e.g. X11 socket).
        let registered: Vec<(FileDescriptor, ComPtr<IEventHandler>)> = self
            .fds
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        if registered.is_empty() {
            return;
        }

        let mut pollfds: Vec<libc::pollfd> = registered
            .iter()
            .map(|(fd, _)| libc::pollfd {
                fd: *fd,
                events: libc::POLLIN,
                revents: 0,
            })
            .collect();

        let ready = unsafe { libc::poll(pollfds.as_mut_ptr(), pollfds.len() as libc::nfds_t, 0) };
        if ready > 0 {
            for (pfd, (fd, handler)) in pollfds.iter().zip(registered.iter()) {
                if pfd.revents != 0 {
                    unsafe { handler.onFDIsSet(*fd) };
                }
            }
        }
    }
}

impl Class for Vst3HostFrame {
    type Interfaces = (IHostApplication, IPlugFrame, IRunLoop);
}

impl IHostApplicationTrait for Vst3HostFrame {
    unsafe fn getName(&self, name: *mut String128) -> tresult {
        if name.is_null() {
            return kInvalidArgument;
        }
        let host_name: Vec<u16> = "de-audio\0".encode_utf16().collect();
        unsafe {
            let dst = &mut *name;
            dst.fill(0);
            for (i, &ch) in host_name.iter().enumerate().take(dst.len()) {
                dst[i] = ch;
            }
        }
        kResultOk
    }

    unsafe fn createInstance(
        &self,
        _cid: *mut vst3::Steinberg::TUID,
        _iid: *mut vst3::Steinberg::TUID,
        obj: *mut *mut c_void,
    ) -> tresult {
        if !obj.is_null() {
            unsafe { *obj = ptr::null_mut() };
        }
        kNotImplemented
    }
}

impl IPlugFrameTrait for Vst3HostFrame {
    unsafe fn resizeView(&self, view: *mut IPlugView, new_size: *mut ViewRect) -> tresult {
        if new_size.is_null() {
            return kInvalidArgument;
        }
        let rect = unsafe { *new_size };
        let w = (rect.right - rect.left).max(200) as u32;
        let h = (rect.bottom - rect.top).max(120) as u32;
        if let Ok(mut guard) = self.pending_resize.lock() {
            *guard = Some((w, h));
        }
        if let Some(view_ref) = unsafe { ComRef::from_raw(view) } {
            unsafe { view_ref.onSize(new_size) };
        }
        kResultOk
    }
}

impl IRunLoopTrait for Vst3HostFrame {
    unsafe fn registerEventHandler(
        &self,
        handler: *mut IEventHandler,
        fd: FileDescriptor,
    ) -> tresult {
        let Some(h) = (unsafe { ComRef::from_raw(handler) }) else {
            return kInvalidArgument;
        };
        if let Ok(mut fds) = self.fds.lock() {
            fds.push((fd, h.to_com_ptr()));
            return kResultOk;
        }
        kResultFalse
    }

    unsafe fn unregisterEventHandler(&self, handler: *mut IEventHandler) -> tresult {
        if let Ok(mut fds) = self.fds.lock() {
            fds.retain(|(_, h)| h.as_ptr() != handler);
            return kResultOk;
        }
        kResultFalse
    }

    unsafe fn registerTimer(
        &self,
        handler: *mut ITimerHandler,
        milliseconds: TimerInterval,
    ) -> tresult {
        let Some(h) = (unsafe { ComRef::from_raw(handler) }) else {
            return kInvalidArgument;
        };
        if let Ok(mut timers) = self.timers.lock() {
            timers.push((milliseconds, Instant::now(), h.to_com_ptr()));
            return kResultOk;
        }
        kResultFalse
    }

    unsafe fn unregisterTimer(&self, handler: *mut ITimerHandler) -> tresult {
        if let Ok(mut timers) = self.timers.lock() {
            timers.retain(|(_, _, h)| h.as_ptr() != handler);
            return kResultOk;
        }
        kResultFalse
    }
}

pub(crate) fn _unused_uint32(_: uint32) {}
