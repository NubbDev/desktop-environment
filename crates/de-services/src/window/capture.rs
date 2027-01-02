use std::collections::HashMap;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom};
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use image::imageops::FilterType;
use image::{DynamicImage, RgbaImage};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_handle_v1::{
    self, ExtForeignToplevelHandleV1,
};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_list_v1::{
    self, ExtForeignToplevelListV1,
};
use wayland_protocols::ext::image_capture_source::v1::client::ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1;
use wayland_protocols::ext::image_capture_source::v1::client::ext_image_capture_source_v1::ExtImageCaptureSourceV1;
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_frame_v1::{
    self, ExtImageCopyCaptureFrameV1,
};
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_manager_v1::{
    ExtImageCopyCaptureManagerV1, Options,
};
use wayland_protocols::ext::image_copy_capture::v1::client::ext_image_copy_capture_session_v1::{
    self, ExtImageCopyCaptureSessionV1,
};

use super::WindowInfo;

static SHM_SEQ: AtomicU64 = AtomicU64::new(0);

/// Decoded RGBA8 thumbnail bitmap captured from a live Wayland toplevel window.
#[derive(Debug, Clone)]
pub struct WindowThumbnail {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Captures live graphical thumbnails for `windows` using standard Wayland
/// `ext-foreign-toplevel-list-v1` + `ext-image-copy-capture-v1`, downscaled to fit
/// within `max_w × max_h`. Returns a map keyed by `WindowInfo::address`.
pub async fn capture_thumbnails(
    windows: Vec<WindowInfo>,
    max_w: u32,
    max_h: u32,
) -> HashMap<String, WindowThumbnail> {
    if windows.is_empty() {
        return HashMap::new();
    }

    tokio::task::spawn_blocking(move || capture_blocking(&windows, max_w, max_h))
        .await
        .unwrap_or_default()
}

struct CaptureState {
    shm: Option<WlShm>,
    toplevel_list: Option<ExtForeignToplevelListV1>,
    source_mgr: Option<ExtForeignToplevelImageCaptureSourceManagerV1>,
    capture_mgr: Option<ExtImageCopyCaptureManagerV1>,
    toplevels: Vec<(ExtForeignToplevelHandleV1, String, String)>, // (handle, app_id, title)
    buffer_size: Option<(u32, u32)>,
    shm_formats: Vec<Format>,
    session_done: bool,
    frame_ready: bool,
    frame_failed: bool,
}

impl CaptureState {
    fn new() -> Self {
        Self {
            shm: None,
            toplevel_list: None,
            source_mgr: None,
            capture_mgr: None,
            toplevels: Vec::new(),
            buffer_size: None,
            shm_formats: Vec::new(),
            session_done: false,
            frame_ready: false,
            frame_failed: false,
        }
    }

    fn reset_capture(&mut self) {
        self.buffer_size = None;
        self.shm_formats.clear();
        self.session_done = false;
        self.frame_ready = false;
        self.frame_failed = false;
    }

    fn pick_format(&self) -> Option<Format> {
        const PREFERRED: &[Format] = &[
            Format::Argb8888,
            Format::Xrgb8888,
            Format::Abgr8888,
            Format::Xbgr8888,
        ];
        PREFERRED
            .iter()
            .copied()
            .find(|fmt| self.shm_formats.contains(fmt))
    }
}

fn capture_blocking(
    windows: &[WindowInfo],
    max_w: u32,
    max_h: u32,
) -> HashMap<String, WindowThumbnail> {
    let Ok(conn) = Connection::connect_to_env() else {
        return HashMap::new();
    };

    let mut queue = conn.new_event_queue::<CaptureState>();
    let qh = queue.handle();
    let mut state = CaptureState::new();

    let display = conn.display();
    let _registry = display.get_registry(&qh, ());

    // Roundtrip 1: bind globals; Roundtrip 2: receive ext_foreign_toplevel_handle_v1 metadata.
    if queue.roundtrip(&mut state).is_err() || queue.roundtrip(&mut state).is_err() {
        return HashMap::new();
    }

    let (Some(shm), Some(source_mgr), Some(capture_mgr)) = (
        state.shm.clone(),
        state.source_mgr.clone(),
        state.capture_mgr.clone(),
    ) else {
        tracing::debug!("compositor does not advertise ext-image-copy-capture-v1 globals");
        return HashMap::new();
    };

    let mut out = HashMap::new();
    let mut used_indices = vec![false; state.toplevels.len()];

    for win in windows {
        let Some(idx) = match_toplevel(&state.toplevels, &used_indices, win) else {
            continue;
        };
        used_indices[idx] = true;
        let handle = state.toplevels[idx].0.clone();

        if let Some(thumb) = capture_single(
            &mut queue,
            &qh,
            &mut state,
            &shm,
            &source_mgr,
            &capture_mgr,
            &handle,
            max_w,
            max_h,
        ) {
            out.insert(win.address.clone(), thumb);
        }
    }

    // Clean up handles before dropping connection.
    for (handle, _, _) in state.toplevels.drain(..) {
        handle.destroy();
    }
    if let Some(list) = state.toplevel_list.take() {
        list.stop();
        list.destroy();
    }
    let _ = queue.roundtrip(&mut state);

    out
}

#[allow(clippy::too_many_arguments)]
fn capture_single(
    queue: &mut wayland_client::EventQueue<CaptureState>,
    qh: &QueueHandle<CaptureState>,
    state: &mut CaptureState,
    shm: &WlShm,
    source_mgr: &ExtForeignToplevelImageCaptureSourceManagerV1,
    capture_mgr: &ExtImageCopyCaptureManagerV1,
    handle: &ExtForeignToplevelHandleV1,
    max_w: u32,
    max_h: u32,
) -> Option<WindowThumbnail> {
    state.reset_capture();

    let source = source_mgr.create_source(handle, qh, ());
    let session = capture_mgr.create_session(&source, Options::empty(), qh, ());

    // Wait for buffer size & supported shm formats (`Done`).
    for _ in 0..8 {
        if state.session_done || state.frame_failed {
            break;
        }
        if queue.roundtrip(state).is_err() {
            break;
        }
    }

    let (w, h) = state.buffer_size?;
    let format = state.pick_format()?;
    if w == 0 || h == 0 {
        session.destroy();
        source.destroy();
        return None;
    }

    let stride = w.checked_mul(4)?;
    let byte_len = (stride as usize).checked_mul(h as usize)?;
    let mut file = create_shm_file(byte_len).ok()?;

    let pool = shm.create_pool(file.as_fd(), byte_len as i32, qh, ());
    let buffer = pool.create_buffer(0, w as i32, h as i32, stride as i32, format, qh, ());
    let frame = session.create_frame(qh, ());
    frame.attach_buffer(&buffer);
    frame.capture();

    for _ in 0..20 {
        if state.frame_ready || state.frame_failed {
            break;
        }
        if queue.blocking_dispatch(state).is_err() {
            break;
        }
    }

    frame.destroy();
    buffer.destroy();
    pool.destroy();
    session.destroy();
    source.destroy();

    if !state.frame_ready || state.frame_failed {
        return None;
    }

    let mut raw = vec![0u8; byte_len];
    file.seek(SeekFrom::Start(0)).ok()?;
    file.read_exact(&mut raw).ok()?;

    convert_to_rgba(&mut raw, format);
    let rgba_img = RgbaImage::from_raw(w, h, raw)?;
    let thumb = if w > max_w || h > max_h {
        DynamicImage::ImageRgba8(rgba_img)
            .resize(max_w.max(1), max_h.max(1), FilterType::Triangle)
            .to_rgba8()
    } else {
        rgba_img
    };

    Some(WindowThumbnail {
        width: thumb.width(),
        height: thumb.height(),
        pixels: thumb.into_raw(),
    })
}

fn match_toplevel(
    toplevels: &[(ExtForeignToplevelHandleV1, String, String)],
    used: &[bool],
    win: &WindowInfo,
) -> Option<usize> {
    // 1. Exact class + title match.
    if let Some(idx) = toplevels.iter().enumerate().position(|(i, (_, app, title))| {
        !used[i] && app.eq_ignore_ascii_case(&win.class) && title == &win.title
    }) {
        return Some(idx);
    }

    // 2. Fallback: exact class match.
    toplevels
        .iter()
        .enumerate()
        .position(|(i, (_, app, _))| !used[i] && app.eq_ignore_ascii_case(&win.class))
}

fn convert_to_rgba(bytes: &mut [u8], format: Format) {
    match format {
        Format::Argb8888 => {
            // Little-endian BGRA -> RGBA
            for px in bytes.chunks_exact_mut(4) {
                px.swap(0, 2);
            }
        }
        Format::Xrgb8888 => {
            for px in bytes.chunks_exact_mut(4) {
                px.swap(0, 2);
                px[3] = 255;
            }
        }
        Format::Xbgr8888 => {
            for px in bytes.chunks_exact_mut(4) {
                px[3] = 255;
            }
        }
        Format::Abgr8888 => {}
        _ => {}
    }
}

fn create_shm_file(len: usize) -> io::Result<File> {
    let dir = env::var("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| env::temp_dir());
    let seq = SHM_SEQ.fetch_add(1, Ordering::Relaxed);
    let path = dir.join(format!("de-capture-{}-{seq}.shm", std::process::id()));

    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&path)?;
    let _ = fs::remove_file(&path);
    file.set_len(len as u64)?;
    Ok(file)
}

impl Dispatch<WlRegistry, ()> for CaptureState {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        else {
            return;
        };

        match interface.as_str() {
            "wl_shm" => {
                state.shm = Some(registry.bind::<WlShm, _, _>(name, version.min(1), qh, ()));
            }
            "ext_foreign_toplevel_list_v1" => {
                state.toplevel_list =
                    Some(registry.bind::<ExtForeignToplevelListV1, _, _>(name, version.min(1), qh, ()));
            }
            "ext_foreign_toplevel_image_capture_source_manager_v1" => {
                state.source_mgr = Some(
                    registry.bind::<ExtForeignToplevelImageCaptureSourceManagerV1, _, _>(
                        name,
                        version.min(1),
                        qh,
                        (),
                    ),
                );
            }
            "ext_image_copy_capture_manager_v1" => {
                state.capture_mgr = Some(
                    registry.bind::<ExtImageCopyCaptureManagerV1, _, _>(
                        name,
                        version.min(1),
                        qh,
                        (),
                    ),
                );
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtForeignToplevelListV1, ()> for CaptureState {
    fn event(
        state: &mut Self,
        _: &ExtForeignToplevelListV1,
        event: ext_foreign_toplevel_list_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel } = event {
            state.toplevels.push((toplevel, String::new(), String::new()));
        }
    }

    wayland_client::event_created_child!(CaptureState, ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ())
    ]);
}

impl Dispatch<ExtForeignToplevelHandleV1, ()> for CaptureState {
    fn event(
        state: &mut Self,
        handle: &ExtForeignToplevelHandleV1,
        event: ext_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(entry) = state.toplevels.iter_mut().find(|(h, _, _)| h == handle) else {
            return;
        };

        match event {
            ext_foreign_toplevel_handle_v1::Event::AppId { app_id } => entry.1 = app_id,
            ext_foreign_toplevel_handle_v1::Event::Title { title } => entry.2 = title,
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureSessionV1, ()> for CaptureState {
    fn event(
        state: &mut Self,
        _: &ExtImageCopyCaptureSessionV1,
        event: ext_image_copy_capture_session_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_image_copy_capture_session_v1::Event::BufferSize { width, height } => {
                state.buffer_size = Some((width, height));
            }
            ext_image_copy_capture_session_v1::Event::ShmFormat {
                format: WEnum::Value(fmt),
            } => {
                state.shm_formats.push(fmt);
            }
            ext_image_copy_capture_session_v1::Event::Done => {
                state.session_done = true;
            }
            ext_image_copy_capture_session_v1::Event::Stopped => {
                state.frame_failed = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, ()> for CaptureState {
    fn event(
        state: &mut Self,
        _: &ExtImageCopyCaptureFrameV1,
        event: ext_image_copy_capture_frame_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_image_copy_capture_frame_v1::Event::Ready => {
                state.frame_ready = true;
            }
            ext_image_copy_capture_frame_v1::Event::Failed { .. } => {
                state.frame_failed = true;
            }
            _ => {}
        }
    }
}

delegate_noop!(CaptureState: ignore WlShm);
delegate_noop!(CaptureState: ignore WlShmPool);
delegate_noop!(CaptureState: ignore WlBuffer);
delegate_noop!(CaptureState: ignore ExtForeignToplevelImageCaptureSourceManagerV1);
delegate_noop!(CaptureState: ignore ExtImageCaptureSourceV1);
delegate_noop!(CaptureState: ignore ExtImageCopyCaptureManagerV1);
