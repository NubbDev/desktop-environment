use std::ffi::{CStr, c_char, c_void};
use std::fs;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};

use libloading::Library;
use vst3::Steinberg::Vst::{
    AudioBusBuffers, AudioBusBuffers__type0, BusDirections_, IAudioProcessor, IAudioProcessorTrait,
    IComponent, IComponentTrait, IEditController, IEditControllerTrait, MediaTypes_, ProcessData,
    ProcessModes_, ProcessSetup, SymbolicSampleSizes_,
};
use vst3::Steinberg::{
    FUnknown, IBStream, IPlugFrame, IPlugView, IPlugViewTrait, IPluginBaseTrait, IPluginFactory,
    IPluginFactoryTrait, PClassInfo, TUID, ViewRect, kPlatformTypeX11EmbedWindowID, kResultOk,
};
use vst3::{ComPtr, ComWrapper, Interface};

use super::vst3_host::{Vst3HostFrame, Vst3MemStream};
use super::x11_window::X11EditorWindow;

type ModuleEntryFn = unsafe extern "C" fn(*mut c_void) -> bool;
type ModuleExitFn = unsafe extern "C" fn() -> bool;
type GetPluginFactoryFn = unsafe extern "C" fn() -> *mut IPluginFactory;

/// Live loaded VST3 plugin instance supporting lock-free RT audio processing,
/// `IBStream` state persistence, and on-demand X11/XWayland floating editor windows.
pub(crate) struct Vst3Instance {
    _lib: Library,
    module_exit: Option<ModuleExitFn>,
    factory: ComPtr<IPluginFactory>,
    component: ComPtr<IComponent>,
    processor: ComPtr<IAudioProcessor>,
    controller: Option<ComPtr<IEditController>>,
    separate_controller: bool,
    host_frame: ComWrapper<Vst3HostFrame>,
    plug_view: Option<ComPtr<IPlugView>>,
    active_window: Option<X11EditorWindow>,
    bypassed: AtomicBool,
}

// SAFETY: `Vst3Instance` is owned by a single PipeWire channel thread; only `bypassed` is atomic.
unsafe impl Send for Vst3Instance {}

impl Vst3Instance {
    pub(crate) fn load(
        bundle_path: &str,
        plugin_id: &str,
        sample_rate: f64,
        max_frames: u32,
        bypassed: bool,
    ) -> Result<Self, String> {
        let so_path = resolve_vst3_binary(Path::new(bundle_path))
            .ok_or_else(|| format!("no x86_64-linux .so found inside `{bundle_path}`"))?;

        // SAFETY: Standard VST3 Linux COM lifecycle (`ModuleEntry` -> `GetPluginFactory` -> `IComponent`).
        unsafe {
            let lib = Library::new(&so_path)
                .map_err(|err| format!("failed to load VST3 `{}`: {err}", so_path.display()))?;

            if let Ok(entry) = lib.get::<ModuleEntryFn>(b"ModuleEntry\0") {
                let _ = entry(ptr::null_mut());
            }
            let module_exit = lib.get::<ModuleExitFn>(b"ModuleExit\0").ok().map(|s| *s);

            let get_factory = *lib
                .get::<GetPluginFactoryFn>(b"GetPluginFactory\0")
                .map_err(|err| format!("missing GetPluginFactory in `{bundle_path}`: {err}"))?;
            let factory_raw = get_factory();
            let factory = ComPtr::from_raw(factory_raw)
                .ok_or_else(|| format!("GetPluginFactory returned null for `{bundle_path}`"))?;

            let cid = resolve_class_id(&factory, plugin_id)
                .ok_or_else(|| format!("no Audio Module Class found in `{bundle_path}`"))?;

            let mut comp_raw: *mut c_void = ptr::null_mut();
            let res = factory.createInstance(
                cid.as_ptr(),
                IComponent::IID.as_ptr() as *const c_char,
                &mut comp_raw,
            );
            if res != kResultOk || comp_raw.is_null() {
                return Err(format!("VST3 createInstance(IComponent) failed ({res})"));
            }
            let component = ComPtr::<IComponent>::from_raw(comp_raw.cast())
                .ok_or("null IComponent pointer")?;

            let host_frame = ComWrapper::new(Vst3HostFrame::new());
            let host_unknown = host_frame
                .to_com_ptr::<FUnknown>()
                .ok_or("failed to cast Vst3HostFrame to FUnknown")?;

            if component.initialize(host_unknown.as_ptr()) != kResultOk {
                return Err("VST3 IComponent::initialize failed".into());
            }

            let processor = component
                .cast::<IAudioProcessor>()
                .ok_or("VST3 component does not implement IAudioProcessor")?;

            let mut setup = ProcessSetup {
                processMode: ProcessModes_::kRealtime as i32,
                symbolicSampleSize: SymbolicSampleSizes_::kSample32 as i32,
                maxSamplesPerBlock: max_frames as i32,
                sampleRate: sample_rate,
            };
            let _ = processor.setupProcessing(&mut setup);

            let _ = component.activateBus(
                MediaTypes_::kAudio as i32,
                BusDirections_::kInput as i32,
                0,
                1,
            );
            let _ = component.activateBus(
                MediaTypes_::kAudio as i32,
                BusDirections_::kOutput as i32,
                0,
                1,
            );
            let _ = component.setActive(1);
            let _ = processor.setProcessing(1);

            // Attach or instantiate the edit controller (single-component vs split-component VST3).
            let (controller, separate_controller) =
                init_controller(&factory, &component, &host_unknown);

            Ok(Self {
                _lib: lib,
                module_exit,
                factory,
                component,
                processor,
                controller,
                separate_controller,
                host_frame,
                plug_view: None,
                active_window: None,
                bypassed: AtomicBool::new(bypassed),
            })
        }
    }

    pub(crate) fn set_bypassed(&self, bypassed: bool) {
        self.bypassed.store(bypassed, Ordering::Relaxed);
    }

    pub(crate) fn is_gui_open(&self) -> bool {
        self.active_window.is_some()
    }

    /// Lock-free real-time VST3 `IAudioProcessor::process` callback (0 heap allocations).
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
                unsafe {
                    ptr::copy_nonoverlapping(in_ptrs[ch], out_ptrs[ch], frames as usize);
                }
            }
            return;
        }

        let mut in_bus = AudioBusBuffers {
            numChannels: ch_count as i32,
            silenceFlags: 0,
            __field0: AudioBusBuffers__type0 {
                channelBuffers32: in_ptrs.as_mut_ptr(),
            },
        };
        let mut out_bus = AudioBusBuffers {
            numChannels: ch_count as i32,
            silenceFlags: 0,
            __field0: AudioBusBuffers__type0 {
                channelBuffers32: out_ptrs.as_mut_ptr(),
            },
        };
        let mut data = ProcessData {
            processMode: ProcessModes_::kRealtime as i32,
            symbolicSampleSize: SymbolicSampleSizes_::kSample32 as i32,
            numSamples: frames as i32,
            numInputs: 1,
            numOutputs: 1,
            inputs: &mut in_bus,
            outputs: &mut out_bus,
            inputParameterChanges: ptr::null_mut(),
            outputParameterChanges: ptr::null_mut(),
            inputEvents: ptr::null_mut(),
            outputEvents: ptr::null_mut(),
            processContext: ptr::null_mut(),
        };

        unsafe {
            let _ = self.processor.process(&mut data);
        }
    }

    /// Serializes component state via `IComponent::getState(IBStream)`.
    pub(crate) fn save_state(&self) -> Option<Vec<u8>> {
        let stream = ComWrapper::new(Vst3MemStream::new(Vec::new()));
        let ibstream = stream.to_com_ptr::<IBStream>()?;
        let res = unsafe { self.component.getState(ibstream.as_ptr()) };
        if res == kResultOk {
            let bytes = stream.take_bytes();
            if !bytes.is_empty() {
                return Some(bytes);
            }
        }
        None
    }

    /// Restores component (and edit controller) state via `setState`/`setComponentState`.
    pub(crate) fn load_state(&self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let stream = ComWrapper::new(Vst3MemStream::new(bytes.to_vec()));
        let Some(ibstream) = stream.to_com_ptr::<IBStream>() else {
            return;
        };
        unsafe {
            let _ = self.component.setState(ibstream.as_ptr());
        }
        if let Some(ctrl) = &self.controller {
            let ctrl_stream = ComWrapper::new(Vst3MemStream::new(bytes.to_vec()));
            if let Some(ctrl_ib) = ctrl_stream.to_com_ptr::<IBStream>() {
                unsafe {
                    let _ = ctrl.setComponentState(ctrl_ib.as_ptr());
                }
            }
        }
    }

    pub(crate) fn open_gui(&mut self, title: &str) -> Result<(), String> {
        if self.active_window.is_some() {
            return Ok(());
        }
        let Some(ctrl) = &self.controller else {
            return Err("VST3 plugin has no IEditController".into());
        };

        // Sync current component state into controller right before opening the editor.
        if let Some(bytes) = self.save_state() {
            let stream = ComWrapper::new(Vst3MemStream::new(bytes));
            if let Some(ib) = stream.to_com_ptr::<IBStream>() {
                unsafe {
                    let _ = ctrl.setComponentState(ib.as_ptr());
                }
            }
        }

        // SAFETY: Standard VST3 `IEditController::createView` -> `IPlugView::attached(X11)`.
        unsafe {
            let view_raw = ctrl.createView(c"editor".as_ptr());
            let Some(view) = ComPtr::<IPlugView>::from_raw(view_raw) else {
                return Err("VST3 plugin does not expose a native editor view".into());
            };
            if view.isPlatformTypeSupported(kPlatformTypeX11EmbedWindowID) != kResultOk {
                return Err("VST3 view does not support X11EmbedWindowID".into());
            }

            let mut rect = ViewRect {
                left: 0,
                top: 0,
                right: 640,
                bottom: 420,
            };
            let _ = view.getSize(&mut rect);
            let width = (rect.right - rect.left).max(320) as u16;
            let height = (rect.bottom - rect.top).max(200) as u16;

            if let Some(frame_ptr) = self.host_frame.to_com_ptr::<IPlugFrame>() {
                let _ = view.setFrame(frame_ptr.as_ptr());
            }

            let window = X11EditorWindow::open(title, width, height)?;
            let res = view.attached(
                window.xid() as usize as *mut c_void,
                kPlatformTypeX11EmbedWindowID,
            );
            if res != kResultOk {
                return Err(format!("VST3 IPlugView::attached failed ({res})"));
            }

            self.plug_view = Some(view);
            self.active_window = Some(window);
            Ok(())
        }
    }

    pub(crate) fn close_gui(&mut self) {
        if let Some(view) = self.plug_view.take() {
            unsafe {
                let _ = view.removed();
                let _ = view.setFrame(ptr::null_mut());
            }
        }
        self.host_frame.clear_gui_handlers();
        self.active_window = None;
    }

    pub(crate) fn poll_main_thread(&mut self) {
        self.host_frame.poll_events(self.active_window.as_ref());
        if let Some(win) = &self.active_window
            && win.poll_closed()
        {
            self.close_gui();
        }
    }
}

impl Drop for Vst3Instance {
    fn drop(&mut self) {
        self.close_gui();
        unsafe {
            let _ = self.processor.setProcessing(0);
            let _ = self.component.setActive(0);
            if self.separate_controller
                && let Some(ctrl) = self.controller.take()
            {
                let _ = ctrl.terminate();
                drop(ctrl);
            } else {
                self.controller = None;
            }
            let _ = self.component.terminate();
            // Explicitly drop COM pointers before calling `ModuleExit` and unloading `_lib`.
            let _ = &self.factory;
        }
        if let Some(exit) = self.module_exit {
            unsafe {
                let _ = exit();
            }
        }
    }
}

unsafe fn init_controller(
    factory: &ComPtr<IPluginFactory>,
    component: &ComPtr<IComponent>,
    host_unknown: &ComPtr<FUnknown>,
) -> (Option<ComPtr<IEditController>>, bool) {
    // 1. Single-component VST3 (e.g. JUCE, RNNoise): component itself implements IEditController.
    if let Some(ctrl) = component.cast::<IEditController>() {
        return (Some(ctrl), false);
    }

    // 2. Split component/controller VST3 (e.g. LSP Plugins): query controller CID & instantiate.
    let mut ctrl_cid: TUID = [0; 16];
    if unsafe { component.getControllerClassId(&mut ctrl_cid) } != kResultOk {
        return (None, false);
    }
    let mut ctrl_raw: *mut c_void = ptr::null_mut();
    let res = unsafe {
        factory.createInstance(
            ctrl_cid.as_ptr(),
            IEditController::IID.as_ptr() as *const c_char,
            &mut ctrl_raw,
        )
    };
    if res != kResultOk || ctrl_raw.is_null() {
        return (None, false);
    }
    let Some(ctrl) = (unsafe { ComPtr::<IEditController>::from_raw(ctrl_raw.cast()) }) else {
        return (None, false);
    };
    if unsafe { ctrl.initialize(host_unknown.as_ptr()) } != kResultOk {
        return (None, false);
    }
    (Some(ctrl), true)
}

unsafe fn resolve_class_id(factory: &ComPtr<IPluginFactory>, plugin_id: &str) -> Option<TUID> {
    if let Some(parsed) = parse_hex_tuid(plugin_id) {
        return Some(parsed);
    }

    // Fallback: pick the first `Audio Module Class` exposed by the VST3 factory.
    let count = unsafe { factory.countClasses() };
    let target_cat = c"Audio Module Class";
    for idx in 0..count {
        let mut info: PClassInfo = unsafe { std::mem::zeroed() };
        if unsafe { factory.getClassInfo(idx, &mut info) } == kResultOk {
            let cat = unsafe { CStr::from_ptr(info.category.as_ptr()) };
            if cat == target_cat {
                return Some(info.cid);
            }
        }
    }
    None
}

fn parse_hex_tuid(hex: &str) -> Option<TUID> {
    let clean: String = hex.chars().filter(char::is_ascii_hexdigit).collect();
    if clean.len() != 32 {
        return None;
    }
    let mut out: TUID = [0; 16];
    for i in 0..16 {
        let byte = u8::from_str_radix(&clean[i * 2..i * 2 + 2], 16).ok()?;
        out[i] = byte as c_char;
    }
    Some(out)
}

fn resolve_vst3_binary(bundle: &Path) -> Option<PathBuf> {
    let arch_dir = bundle.join("Contents/x86_64-linux");
    if let Ok(entries) = fs::read_dir(&arch_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("so") {
                return Some(p);
            }
        }
    }
    None
}
