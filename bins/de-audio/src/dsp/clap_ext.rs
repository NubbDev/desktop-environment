use std::ffi::{CStr, c_char, c_void};
use std::ptr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use clap_sys::ext::gui::{CLAP_EXT_GUI, clap_host_gui};
use clap_sys::ext::posix_fd_support::{
    CLAP_EXT_POSIX_FD_SUPPORT, CLAP_POSIX_FD_ERROR, CLAP_POSIX_FD_READ, CLAP_POSIX_FD_WRITE,
    clap_host_posix_fd_support, clap_plugin_posix_fd_support, clap_posix_fd_flags,
};
use clap_sys::ext::timer_support::{
    CLAP_EXT_TIMER_SUPPORT, clap_host_timer_support, clap_plugin_timer_support,
};
use clap_sys::host::clap_host;
use clap_sys::id::clap_id;
use clap_sys::plugin::clap_plugin;

use super::x11_window::X11EditorWindow;

pub(crate) struct RegisteredTimer {
    id: clap_id,
    period_ms: u32,
    last_fired: Instant,
}

/// Shared host callback state backing `CLAP_EXT_TIMER_SUPPORT`, `CLAP_EXT_POSIX_FD_SUPPORT`,
/// and `CLAP_EXT_GUI` for a loaded CLAP plugin instance.
pub(crate) struct ClapHostState {
    pub(crate) needs_main_callback: AtomicBool,
    timers: Mutex<Vec<RegisteredTimer>>,
    next_timer_id: Mutex<clap_id>,
    fds: Mutex<Vec<(i32, clap_posix_fd_flags)>>,
    pending_resize: Mutex<Option<(u32, u32)>>,
}

impl ClapHostState {
    pub(crate) fn new() -> Self {
        Self {
            needs_main_callback: AtomicBool::new(false),
            timers: Mutex::new(Vec::new()),
            next_timer_id: Mutex::new(1),
            fds: Mutex::new(Vec::new()),
            pending_resize: Mutex::new(None),
        }
    }

    /// Pumps all registered CLAP timers, POSIX FDs (e.g. X11 display socket), and pending GUI resizes.
    pub(crate) fn poll_events(&self, plugin: *const clap_plugin, window: Option<&X11EditorWindow>) {
        // 1. Apply any plugin-requested GUI window resize.
        if let Ok(mut guard) = self.pending_resize.lock()
            && let Some((w, h)) = guard.take()
            && let Some(win) = window
        {
            win.resize(w.max(200), h.max(120));
        }

        // 2. Fire due CLAP timers.
        let due_ids: Vec<clap_id> = {
            let mut out = Vec::new();
            if let Ok(mut timers) = self.timers.lock() {
                let now = Instant::now();
                for t in timers.iter_mut() {
                    if now.duration_since(t.last_fired) >= Duration::from_millis(u64::from(t.period_ms)) {
                        t.last_fired = now;
                        out.push(t.id);
                    }
                }
            }
            out
        };

        if !due_ids.is_empty() {
            unsafe {
                if let Some(get_ext) = (*plugin).get_extension {
                    let ext = get_ext(plugin, CLAP_EXT_TIMER_SUPPORT.as_ptr())
                        as *const clap_plugin_timer_support;
                    if !ext.is_null()
                        && let Some(on_timer) = (*ext).on_timer
                    {
                        for id in due_ids {
                            on_timer(plugin, id);
                        }
                    }
                }
            }
        }

        // 3. Poll registered POSIX FDs non-blockingly (0ms timeout) so X11 plugin GUIs stay responsive.
        let registered_fds: Vec<(i32, clap_posix_fd_flags)> = self
            .fds
            .lock()
            .map(|f| f.clone())
            .unwrap_or_default();

        if !registered_fds.is_empty() {
            let mut pollfds: Vec<libc::pollfd> = registered_fds
                .iter()
                .map(|&(fd, flags)| {
                    let mut events = 0i16;
                    if (flags & CLAP_POSIX_FD_READ) != 0 {
                        events |= libc::POLLIN;
                    }
                    if (flags & CLAP_POSIX_FD_WRITE) != 0 {
                        events |= libc::POLLOUT;
                    }
                    libc::pollfd {
                        fd,
                        events,
                        revents: 0,
                    }
                })
                .collect();

            let ready = unsafe { libc::poll(pollfds.as_mut_ptr(), pollfds.len() as libc::nfds_t, 0) };
            if ready > 0 {
                unsafe {
                    if let Some(get_ext) = (*plugin).get_extension {
                        let ext = get_ext(plugin, CLAP_EXT_POSIX_FD_SUPPORT.as_ptr())
                            as *const clap_plugin_posix_fd_support;
                        if !ext.is_null()
                            && let Some(on_fd) = (*ext).on_fd
                        {
                            for pfd in &pollfds {
                                if pfd.revents == 0 {
                                    continue;
                                }
                                let mut out_flags: clap_posix_fd_flags = 0;
                                if (pfd.revents & libc::POLLIN) != 0 {
                                    out_flags |= CLAP_POSIX_FD_READ;
                                }
                                if (pfd.revents & libc::POLLOUT) != 0 {
                                    out_flags |= CLAP_POSIX_FD_WRITE;
                                }
                                if (pfd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL)) != 0 {
                                    out_flags |= CLAP_POSIX_FD_ERROR;
                                }
                                if out_flags != 0 {
                                    on_fd(plugin, pfd.fd, out_flags);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

static HOST_TIMER_EXT: clap_host_timer_support = clap_host_timer_support {
    register_timer: Some(host_register_timer),
    unregister_timer: Some(host_unregister_timer),
};

static HOST_POSIX_FD_EXT: clap_host_posix_fd_support = clap_host_posix_fd_support {
    register_fd: Some(host_register_fd),
    modify_fd: Some(host_modify_fd),
    unregister_fd: Some(host_unregister_fd),
};

static HOST_GUI_EXT: clap_host_gui = clap_host_gui {
    resize_hints_changed: Some(host_gui_noop),
    request_resize: Some(host_gui_request_resize),
    request_show: Some(host_gui_bool_true),
    request_hide: Some(host_gui_bool_true),
    closed: Some(host_gui_closed),
};

pub(crate) unsafe extern "C" fn host_get_extension(
    _host: *const clap_host,
    ext_id: *const c_char,
) -> *const c_void {
    if ext_id.is_null() {
        return ptr::null();
    }
    let id = unsafe { CStr::from_ptr(ext_id) };
    if id == CLAP_EXT_TIMER_SUPPORT {
        (&raw const HOST_TIMER_EXT).cast::<c_void>()
    } else if id == CLAP_EXT_POSIX_FD_SUPPORT {
        (&raw const HOST_POSIX_FD_EXT).cast::<c_void>()
    } else if id == CLAP_EXT_GUI {
        (&raw const HOST_GUI_EXT).cast::<c_void>()
    } else {
        ptr::null()
    }
}

pub(crate) unsafe extern "C" fn host_request_callback(host: *const clap_host) {
    if let Some(state) = unsafe { state_from_host(host) } {
        state.needs_main_callback.store(true, Ordering::Release);
    }
}

unsafe fn state_from_host<'a>(host: *const clap_host) -> Option<&'a ClapHostState> {
    if host.is_null() {
        return None;
    }
    let data = unsafe { (*host).host_data.cast::<ClapHostState>() };
    if data.is_null() {
        None
    } else {
        Some(unsafe { &*data })
    }
}

unsafe extern "C" fn host_register_timer(
    host: *const clap_host,
    period_ms: u32,
    timer_id: *mut clap_id,
) -> bool {
    let Some(state) = (unsafe { state_from_host(host) }) else {
        return false;
    };
    let Ok(mut next) = state.next_timer_id.lock() else {
        return false;
    };
    let id = *next;
    *next = next.wrapping_add(1).max(1);

    if let Ok(mut timers) = state.timers.lock() {
        timers.push(RegisteredTimer {
            id,
            period_ms: period_ms.max(10),
            last_fired: Instant::now(),
        });
    }
    if !timer_id.is_null() {
        unsafe { *timer_id = id };
    }
    true
}

unsafe extern "C" fn host_unregister_timer(host: *const clap_host, timer_id: clap_id) -> bool {
    let Some(state) = (unsafe { state_from_host(host) }) else {
        return false;
    };
    if let Ok(mut timers) = state.timers.lock() {
        timers.retain(|t| t.id != timer_id);
        return true;
    }
    false
}

unsafe extern "C" fn host_register_fd(
    host: *const clap_host,
    fd: i32,
    flags: clap_posix_fd_flags,
) -> bool {
    let Some(state) = (unsafe { state_from_host(host) }) else {
        return false;
    };
    if let Ok(mut fds) = state.fds.lock() {
        if let Some(existing) = fds.iter_mut().find(|(f, _)| *f == fd) {
            existing.1 = flags;
        } else {
            fds.push((fd, flags));
        }
        return true;
    }
    false
}

unsafe extern "C" fn host_modify_fd(
    host: *const clap_host,
    fd: i32,
    flags: clap_posix_fd_flags,
) -> bool {
    unsafe { host_register_fd(host, fd, flags) }
}

unsafe extern "C" fn host_unregister_fd(host: *const clap_host, fd: i32) -> bool {
    let Some(state) = (unsafe { state_from_host(host) }) else {
        return false;
    };
    if let Ok(mut fds) = state.fds.lock() {
        fds.retain(|(f, _)| *f != fd);
        return true;
    }
    false
}

unsafe extern "C" fn host_gui_request_resize(
    host: *const clap_host,
    width: u32,
    height: u32,
) -> bool {
    if let Some(state) = (unsafe { state_from_host(host) })
        && let Ok(mut guard) = state.pending_resize.lock()
    {
        *guard = Some((width, height));
        return true;
    }
    false
}

unsafe extern "C" fn host_gui_noop(_host: *const clap_host) {}

unsafe extern "C" fn host_gui_bool_true(_host: *const clap_host) -> bool {
    true
}

unsafe extern "C" fn host_gui_closed(_host: *const clap_host, _was_destroyed: bool) {}
