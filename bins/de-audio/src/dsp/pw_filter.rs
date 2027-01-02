use std::ffi::{CString, c_void};
use std::ptr;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use de_ipc::{ChannelFormat, ChannelKind, ChannelSpec, PluginSlot};
use pipewire as pw;
use pw::context::ContextRc;
use pw::main_loop::MainLoopRc;
use pw::properties::properties;
use pw::spa::utils::Direction;
use pw::sys as pw_sys;

use super::clap_plugin::ClapInstance;
use super::state_codec;
use super::vst2_plugin::Vst2Instance;
use super::vst3_plugin::Vst3Instance;

enum PluginRuntime {
    Clap(ClapInstance),
    Vst2(Vst2Instance),
    Vst3(Vst3Instance),
}

impl PluginRuntime {
    fn set_bypassed(&self, bypassed: bool) {
        match self {
            Self::Clap(p) => p.set_bypassed(bypassed),
            Self::Vst2(p) => p.set_bypassed(bypassed),
            Self::Vst3(p) => p.set_bypassed(bypassed),
        }
    }

    fn is_gui_open(&self) -> bool {
        match self {
            Self::Clap(p) => p.is_gui_open(),
            Self::Vst2(p) => p.is_gui_open(),
            Self::Vst3(p) => p.is_gui_open(),
        }
    }

    fn process(&mut self, in_ptrs: &mut [*mut f32], out_ptrs: &mut [*mut f32], frames: u32) {
        match self {
            Self::Clap(p) => p.process(in_ptrs, out_ptrs, frames),
            Self::Vst2(p) => p.process(in_ptrs, out_ptrs, frames),
            Self::Vst3(p) => p.process(in_ptrs, out_ptrs, frames),
        }
    }

    fn open_gui(&mut self, title: &str) -> Result<(), String> {
        match self {
            Self::Clap(p) => p.open_gui(title),
            Self::Vst2(p) => p.open_gui(title),
            Self::Vst3(p) => p.open_gui(title),
        }
    }

    fn close_gui(&mut self) {
        match self {
            Self::Clap(p) => p.close_gui(),
            Self::Vst2(p) => p.close_gui(),
            Self::Vst3(p) => p.close_gui(),
        }
    }

    fn poll_main_thread(&mut self) {
        match self {
            Self::Clap(p) => p.poll_main_thread(),
            Self::Vst2(p) => p.poll_main_thread(),
            Self::Vst3(p) => p.poll_main_thread(),
        }
    }

    fn save_state_b64(&self) -> Option<String> {
        let raw = match self {
            Self::Clap(p) => p.save_state()?,
            Self::Vst2(p) => p.save_state()?,
            Self::Vst3(p) => p.save_state()?,
        };
        Some(state_codec::encode_b64(&raw))
    }

    fn load_state_b64(&self, b64: &str) {
        let Some(raw) = state_codec::decode_b64(b64) else {
            return;
        };
        match self {
            Self::Clap(p) => p.load_state(&raw),
            Self::Vst2(p) => p.load_state(&raw),
            Self::Vst3(p) => p.load_state(&raw),
        }
    }
}

const MAX_DSP_FRAMES: usize = 4096;
const DEFAULT_SAMPLE_RATE: f64 = 48_000.0;

pub(crate) enum DspCommand {
    UpdateChain { plugins: Vec<PluginSlot> },
    SetGain { volume: f32, muted: bool },
    SetBypass { index: usize, bypassed: bool },
    OpenGui { index: usize, title: String },
    CloseGui { index: usize },
    SnapshotStates { reply: std::sync::mpsc::Sender<Vec<Option<String>>> },
    Shutdown,
}

struct ChainState {
    in_ports: Vec<*mut c_void>,
    out_ports: Vec<*mut c_void>,
    ch_count: usize,
    volume: f32,
    muted: bool,
    instances: Vec<Option<PluginRuntime>>,
    scratch_a: Vec<Vec<f32>>,
    scratch_b: Vec<Vec<f32>>,
}

// SAFETY: PipeWire filter port pointers are only dereferenced inside the PipeWire thread/callback.
unsafe impl Send for ChainState {}

/// Owns a live native PipeWire RT filter node (`de-audio.<id>.dsp`) running a channel's
/// linear plugin chain on its own PipeWire thread.
pub(crate) struct ChannelDspNode {
    tx: pw::channel::Sender<DspCommand>,
    open_guis: Arc<Mutex<Vec<usize>>>,
    thread: Option<JoinHandle<()>>,
}

impl ChannelDspNode {
    pub(crate) fn spawn(channel: &ChannelSpec) -> Self {
        let (tx, rx) = pw::channel::channel::<DspCommand>();
        let open_guis = Arc::new(Mutex::new(Vec::new()));
        let open_guis_bg = Arc::clone(&open_guis);
        let spec = channel.clone();

        let thread = thread::Builder::new()
            .name(format!("de-audio-dsp-{}", spec.id))
            .spawn(move || {
                run_pw_filter_thread(spec, rx, open_guis_bg);
            })
            .ok();

        Self {
            tx,
            open_guis,
            thread,
        }
    }

    pub(crate) fn send(&self, cmd: DspCommand) {
        let _ = self.tx.send(cmd);
    }

    pub(crate) fn open_gui_indices(&self) -> Vec<usize> {
        self.open_guis
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub(crate) fn snapshot_states(&self) -> Option<Vec<Option<String>>> {
        let (reply_tx, reply_rx) = std::sync::mpsc::channel();
        let _ = self.tx.send(DspCommand::SnapshotStates { reply: reply_tx });
        reply_rx.recv_timeout(Duration::from_millis(400)).ok()
    }
}

impl Drop for ChannelDspNode {
    fn drop(&mut self) {
        let _ = self.tx.send(DspCommand::Shutdown);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

fn run_pw_filter_thread(
    spec: ChannelSpec,
    rx: pw::channel::Receiver<DspCommand>,
    open_guis: Arc<Mutex<Vec<usize>>>,
) {
    pw::init();

    let Ok(mainloop) = MainLoopRc::new(None) else {
        tracing::error!(channel = %spec.id, "failed to create PipeWire MainLoop");
        return;
    };
    let Ok(context) = ContextRc::new(&mainloop, None) else {
        tracing::error!(channel = %spec.id, "failed to create PipeWire Context");
        return;
    };
    let Ok(core) = context.connect_rc(None) else {
        tracing::error!(channel = %spec.id, "failed to connect to PipeWire core");
        return;
    };

    let node_name = spec.pw_node_name();
    let Ok(c_node_name) = CString::new(node_name.as_str()) else {
        return;
    };
    let ch_count = match spec.format {
        ChannelFormat::Mono => 1usize,
        ChannelFormat::Stereo => 2usize,
    };
    let media_class = match spec.kind {
        ChannelKind::Playback => "Audio/Sink",
        ChannelKind::Capture => "Audio/Source/Virtual",
    };
    let (channels_str, positions_str) = match spec.format {
        ChannelFormat::Mono => ("1", "[MONO]"),
        ChannelFormat::Stereo => ("2", "[FL,FR]"),
    };

    let filter_props = properties! {
        "node.name" => node_name.as_str(),
        "node.description" => spec.name.as_str(),
        "media.class" => media_class,
        "media.type" => "Audio",
        "audio.channels" => channels_str,
        "audio.position" => positions_str,
    };

    // SAFETY: Valid connected PipeWire core and properties; destroyed before exiting this function.
    let filter_ptr = unsafe {
        pw_sys::pw_filter_new(
            core.as_raw_ptr(),
            c_node_name.as_ptr(),
            filter_props.into_raw(),
        )
    };
    if filter_ptr.is_null() {
        tracing::error!(channel = %spec.id, "pw_filter_new returned null");
        return;
    }

    let port_labels: &[&str] = if ch_count == 1 {
        &["MONO"]
    } else {
        &["FL", "FR"]
    };
    let (in_prefix, out_prefix) = match spec.kind {
        ChannelKind::Playback => ("playback", "monitor"),
        ChannelKind::Capture => ("input", "capture"),
    };

    let mut in_ports = Vec::with_capacity(ch_count);
    let mut out_ports = Vec::with_capacity(ch_count);

    for label in port_labels {
        let in_props = properties! {
            "format.dsp" => "32 bit float mono audio",
            "port.name" => format!("{in_prefix}_{label}"),
            "audio.channel" => *label,
        };
        let out_props = properties! {
            "format.dsp" => "32 bit float mono audio",
            "port.name" => format!("{out_prefix}_{label}"),
            "audio.channel" => *label,
        };

        // SAFETY: Valid `pw_filter` pointer and owned `pw_properties`.
        let in_p = unsafe {
            pw_sys::pw_filter_add_port(
                filter_ptr,
                Direction::Input.as_raw(),
                pw_sys::pw_filter_port_flags_PW_FILTER_PORT_FLAG_MAP_BUFFERS,
                0,
                in_props.into_raw(),
                ptr::null_mut(),
                0,
            )
        };
        let out_p = unsafe {
            pw_sys::pw_filter_add_port(
                filter_ptr,
                Direction::Output.as_raw(),
                pw_sys::pw_filter_port_flags_PW_FILTER_PORT_FLAG_MAP_BUFFERS,
                0,
                out_props.into_raw(),
                ptr::null_mut(),
                0,
            )
        };
        if in_p.is_null() || out_p.is_null() {
            unsafe { pw_sys::pw_filter_destroy(filter_ptr) };
            return;
        }
        in_ports.push(in_p);
        out_ports.push(out_p);
    }

    let chain = Arc::new(Mutex::new(ChainState {
        in_ports,
        out_ports,
        ch_count,
        volume: spec.volume,
        muted: spec.muted,
        instances: build_instances(&spec.plugins),
        scratch_a: vec![vec![0.0; MAX_DSP_FRAMES]; ch_count],
        scratch_b: vec![vec![0.0; MAX_DSP_FRAMES]; ch_count],
    }));

    let mut rt_chain = Box::new(Arc::clone(&chain));

    let mut listener: pw::spa::sys::spa_hook = unsafe { std::mem::zeroed() };
    let events = pw_sys::pw_filter_events {
        version: pw_sys::PW_VERSION_FILTER_EVENTS,
        destroy: None,
        state_changed: None,
        io_changed: None,
        param_changed: None,
        add_buffer: None,
        remove_buffer: None,
        process: Some(on_filter_process),
        drained: None,
        command: None,
    };

    unsafe {
        pw_sys::pw_filter_add_listener(
            filter_ptr,
            &mut listener,
            &events,
            (&mut *rt_chain as *mut Arc<Mutex<ChainState>>).cast::<c_void>(),
        );
        let res = pw_sys::pw_filter_connect(
            filter_ptr,
            pw_sys::pw_filter_flags_PW_FILTER_FLAG_RT_PROCESS,
            ptr::null_mut(),
            0,
        );
        if res < 0 {
            tracing::error!(channel = %spec.id, code = res, "pw_filter_connect failed");
            pw_sys::pw_filter_destroy(filter_ptr);
            return;
        }
    }

    // Handle control commands on the PipeWire MainLoop thread (never blocking RT process).
    let loop_weak = mainloop.downgrade();
    let chain_cmd = Arc::clone(&chain);
    let guis_cmd = Arc::clone(&open_guis);
    let _rx_guard = rx.attach(mainloop.loop_(), move |cmd| match cmd {
        DspCommand::UpdateChain { plugins } => {
            let new_instances = build_instances(&plugins);
            if let Ok(mut state) = chain_cmd.lock() {
                state.instances = new_instances;
            }
            sync_open_gui_list(&chain_cmd, &guis_cmd);
        }
        DspCommand::SetGain { volume, muted } => {
            if let Ok(mut state) = chain_cmd.lock() {
                state.volume = volume;
                state.muted = muted;
            }
        }
        DspCommand::SetBypass { index, bypassed } => {
            if let Ok(state) = chain_cmd.lock()
                && let Some(Some(inst)) = state.instances.get(index)
            {
                inst.set_bypassed(bypassed);
            }
        }
        DspCommand::OpenGui { index, title } => {
            if let Ok(mut state) = chain_cmd.lock()
                && let Some(Some(inst)) = state.instances.get_mut(index)
                && let Err(err) = inst.open_gui(&title)
            {
                tracing::warn!(index, error = %err, "failed to open plugin GUI");
            }
            sync_open_gui_list(&chain_cmd, &guis_cmd);
        }
        DspCommand::CloseGui { index } => {
            if let Ok(mut state) = chain_cmd.lock()
                && let Some(Some(inst)) = state.instances.get_mut(index)
            {
                inst.close_gui();
            }
            sync_open_gui_list(&chain_cmd, &guis_cmd);
        }
        DspCommand::SnapshotStates { reply } => {
            let states = if let Ok(state) = chain_cmd.lock() {
                state
                    .instances
                    .iter()
                    .map(|slot| slot.as_ref().and_then(PluginRuntime::save_state_b64))
                    .collect()
            } else {
                Vec::new()
            };
            let _ = reply.send(states);
        }
        DspCommand::Shutdown => {
            if let Some(ml) = loop_weak.upgrade() {
                ml.quit();
            }
        }
    });

    // 16ms timer on MainLoop thread to pump X11 window close events & CLAP main-thread callbacks.
    let chain_tick = Arc::clone(&chain);
    let guis_tick = Arc::clone(&open_guis);
    let timer = mainloop.loop_().add_timer(move |_| {
        if let Ok(mut state) = chain_tick.try_lock() {
            for inst in state.instances.iter_mut().flatten() {
                inst.poll_main_thread();
            }
        }
        sync_open_gui_list(&chain_tick, &guis_tick);
    });
    let _ = timer.update_timer(
        Some(Duration::from_millis(16)),
        Some(Duration::from_millis(16)),
    );

    tracing::info!(node = %node_name, channels = ch_count, "native PipeWire DSP filter started");
    mainloop.run();

    // SAFETY: MainLoop has exited; destroy filter before `rt_data` and `listener` drop.
    unsafe { pw_sys::pw_filter_destroy(filter_ptr) };
    tracing::info!(node = %node_name, "native PipeWire DSP filter stopped");
}

unsafe extern "C" fn on_filter_process(
    data: *mut c_void,
    position: *mut pw::spa::sys::spa_io_position,
) {
    if data.is_null() || position.is_null() {
        return;
    }
    let chain = unsafe { &*(data.cast::<Arc<Mutex<ChainState>>>()) };
    let n_samples = unsafe { (*position).clock.duration as usize };
    if n_samples == 0 || n_samples > MAX_DSP_FRAMES {
        return;
    }

    // Never block the real-time audio thread if the main thread is swapping plugins.
    let Ok(mut state) = chain.try_lock() else {
        return;
    };

    let ch_count = state.ch_count;

    // Copy PipeWire input DSP buffers into pre-allocated scratch_a.
    for idx in 0..ch_count {
        let in_p = state.in_ports[idx];
        let raw = unsafe { pw_sys::pw_filter_get_dsp_buffer(in_p, n_samples as u32) }.cast::<f32>();
        if !raw.is_null() {
            let slice = unsafe { std::slice::from_raw_parts(raw, n_samples) };
            state.scratch_a[idx][..n_samples].copy_from_slice(slice);
        } else {
            state.scratch_a[idx][..n_samples].fill(0.0);
        }
    }

    // Run linear plugin chain (ping-pong between scratch_a and scratch_b).
    let mut use_a_as_in = true;
    let ChainState {
        instances,
        scratch_a,
        scratch_b,
        ..
    } = &mut *state;

    for slot in instances.iter_mut().flatten() {
        let (src, dst) = if use_a_as_in {
            (scratch_a.as_mut_slice(), scratch_b.as_mut_slice())
        } else {
            (scratch_b.as_mut_slice(), scratch_a.as_mut_slice())
        };
        let mut in_ptrs: [*mut f32; 2] = [ptr::null_mut(); 2];
        let mut out_ptrs: [*mut f32; 2] = [ptr::null_mut(); 2];
        for c in 0..ch_count {
            in_ptrs[c] = src[c].as_mut_ptr();
            out_ptrs[c] = dst[c].as_mut_ptr();
        }
        slot.process(
            &mut in_ptrs[..ch_count],
            &mut out_ptrs[..ch_count],
            n_samples as u32,
        );
        use_a_as_in = !use_a_as_in;
    }

    let gain = if state.muted { 0.0 } else { state.volume };
    let final_buf = if use_a_as_in {
        &state.scratch_a
    } else {
        &state.scratch_b
    };

    for idx in 0..ch_count {
        let out_p = state.out_ports[idx];
        let raw = unsafe { pw_sys::pw_filter_get_dsp_buffer(out_p, n_samples as u32) }.cast::<f32>();
        if !raw.is_null() {
            let slice = unsafe { std::slice::from_raw_parts_mut(raw, n_samples) };
            for (dst, &src) in slice.iter_mut().zip(final_buf[idx][..n_samples].iter()) {
                *dst = src * gain;
            }
        }
    }
}

fn build_instances(plugins: &[PluginSlot]) -> Vec<Option<PluginRuntime>> {
    plugins
        .iter()
        .map(|slot| {
            if slot.bundle_path.is_empty() {
                return None;
            }
            let loaded = match slot.format.as_str() {
                "clap" => match ClapInstance::load(
                    &slot.bundle_path,
                    &slot.id,
                    DEFAULT_SAMPLE_RATE,
                    MAX_DSP_FRAMES as u32,
                    slot.bypassed,
                ) {
                    Ok(inst) => Some(PluginRuntime::Clap(inst)),
                    Err(err) => {
                        tracing::warn!(plugin = %slot.name, error = %err, "could not load CLAP plugin");
                        None
                    }
                },
                "vst2" => match Vst2Instance::load(
                    &slot.bundle_path,
                    DEFAULT_SAMPLE_RATE,
                    MAX_DSP_FRAMES as u32,
                    slot.bypassed,
                ) {
                    Ok(inst) => Some(PluginRuntime::Vst2(inst)),
                    Err(err) => {
                        tracing::warn!(plugin = %slot.name, error = %err, "could not load VST2 plugin");
                        None
                    }
                },
                "vst3" => match Vst3Instance::load(
                    &slot.bundle_path,
                    &slot.id,
                    DEFAULT_SAMPLE_RATE,
                    MAX_DSP_FRAMES as u32,
                    slot.bypassed,
                ) {
                    Ok(inst) => Some(PluginRuntime::Vst3(inst)),
                    Err(err) => {
                        tracing::warn!(plugin = %slot.name, error = %err, "could not load VST3 plugin");
                        None
                    }
                },
                _ => None,
            };
            if let (Some(inst), Some(b64)) = (&loaded, slot.state_b64.as_deref()) {
                inst.load_state_b64(b64);
            }
            loaded
        })
        .collect()
}

fn sync_open_gui_list(chain: &Arc<Mutex<ChainState>>, out: &Arc<Mutex<Vec<usize>>>) {
    let Ok(state) = chain.try_lock() else { return };
    let indices: Vec<usize> = state
        .instances
        .iter()
        .enumerate()
        .filter_map(|(i, slot)| slot.as_ref().is_some_and(PluginRuntime::is_gui_open).then_some(i))
        .collect();
    if let Ok(mut guard) = out.lock() {
        *guard = indices;
    }
}
