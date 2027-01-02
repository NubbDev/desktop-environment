use std::ffi::{CStr, c_char, c_int, c_void};

/// FourCC magic `'VstP'` (`0x56737450`) identifying a valid VST2 `AEffect` struct.
pub(crate) const VST_MAGIC: i32 = 0x5673_7450;

pub(crate) const EFF_FLAGS_HAS_EDITOR: i32 = 1 << 0;
pub(crate) const EFF_FLAGS_PROGRAM_CHUNKS: i32 = 1 << 5;

// Host -> Plugin dispatcher opcodes (Vestige open-source VST2 ABI).
pub(crate) const EFF_OPEN: i32 = 0;
pub(crate) const EFF_CLOSE: i32 = 1;
pub(crate) const EFF_SET_SAMPLE_RATE: i32 = 10;
pub(crate) const EFF_SET_BLOCK_SIZE: i32 = 11;
pub(crate) const EFF_MAINS_CHANGED: i32 = 12;
pub(crate) const EFF_EDIT_GET_RECT: i32 = 13;
pub(crate) const EFF_EDIT_OPEN: i32 = 14;
pub(crate) const EFF_EDIT_CLOSE: i32 = 15;
pub(crate) const EFF_EDIT_IDLE: i32 = 19;
pub(crate) const EFF_GET_CHUNK: i32 = 23;
pub(crate) const EFF_SET_CHUNK: i32 = 24;
pub(crate) const EFF_GET_EFFECT_NAME: i32 = 45;
pub(crate) const EFF_GET_VENDOR_STRING: i32 = 47;

// Plugin -> Host audioMaster callback opcodes.
pub(crate) const AUDIO_MASTER_VERSION: i32 = 1;
pub(crate) const AUDIO_MASTER_CURRENT_ID: i32 = 2;
pub(crate) const AUDIO_MASTER_IDLE: i32 = 3;
pub(crate) const AUDIO_MASTER_GET_SAMPLE_RATE: i32 = 16;
pub(crate) const AUDIO_MASTER_GET_BLOCK_SIZE: i32 = 17;
pub(crate) const AUDIO_MASTER_GET_CURRENT_PROCESS_LEVEL: i32 = 23;
pub(crate) const AUDIO_MASTER_GET_VENDOR_STRING: i32 = 32;
pub(crate) const AUDIO_MASTER_GET_PRODUCT_STRING: i32 = 33;
pub(crate) const AUDIO_MASTER_GET_VENDOR_VERSION: i32 = 34;
pub(crate) const AUDIO_MASTER_CAN_DO: i32 = 37;

pub(crate) type HostCallback = unsafe extern "C" fn(
    effect: *mut AEffect,
    opcode: i32,
    index: i32,
    value: isize,
    ptr: *mut c_void,
    opt: f32,
) -> isize;

pub(crate) type VstEntryFn = unsafe extern "C" fn(callback: HostCallback) -> *mut AEffect;

/// VST2 editor window bounding rectangle returned by `EFF_EDIT_GET_RECT`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ERect {
    pub top: i16,
    pub left: i16,
    pub bottom: i16,
    pub right: i16,
}

/// Open-source Vestige VST2 `AEffect` C ABI structure.
#[repr(C)]
pub(crate) struct AEffect {
    pub magic: i32,
    pub dispatcher: Option<
        unsafe extern "C" fn(
            effect: *mut AEffect,
            opcode: i32,
            index: i32,
            value: isize,
            ptr: *mut c_void,
            opt: f32,
        ) -> isize,
    >,
    pub process: Option<
        unsafe extern "C" fn(
            effect: *mut AEffect,
            inputs: *mut *mut f32,
            outputs: *mut *mut f32,
            sample_frames: i32,
        ),
    >,
    pub set_parameter: Option<unsafe extern "C" fn(effect: *mut AEffect, index: i32, value: f32)>,
    pub get_parameter: Option<unsafe extern "C" fn(effect: *mut AEffect, index: i32) -> f32>,
    pub num_programs: i32,
    pub num_params: i32,
    pub num_inputs: i32,
    pub num_outputs: i32,
    pub flags: i32,
    pub reserved1: isize,
    pub reserved2: isize,
    pub initial_delay: i32,
    pub real_qualities: i32,
    pub off_qualities: i32,
    pub io_ratio: f32,
    pub object: *mut c_void,
    pub user: *mut c_void,
    pub unique_id: i32,
    pub version: i32,
    pub process_replacing: Option<
        unsafe extern "C" fn(
            effect: *mut AEffect,
            inputs: *mut *mut f32,
            outputs: *mut *mut f32,
            sample_frames: i32,
        ),
    >,
    pub process_double_replacing: Option<
        unsafe extern "C" fn(
            effect: *mut AEffect,
            inputs: *mut *mut f64,
            outputs: *mut *mut f64,
            sample_frames: i32,
        ),
    >,
    pub future: [u8; 56],
}

/// Calls `effect->dispatcher(...)` safely if present.
pub(crate) unsafe fn dispatch(
    effect: *mut AEffect,
    opcode: i32,
    index: i32,
    value: isize,
    ptr: *mut c_void,
    opt: f32,
) -> isize {
    if effect.is_null() {
        return 0;
    }
    let Some(disp) = (unsafe { (*effect).dispatcher }) else {
        return 0;
    };
    unsafe { disp(effect, opcode, index, value, ptr, opt) }
}

/// Queries a NUL-terminated string from a VST2 dispatcher opcode (e.g. name or vendor).
pub(crate) unsafe fn dispatch_string(effect: *mut AEffect, opcode: i32) -> String {
    let mut buf = [0u8; 256];
    let _ = unsafe { dispatch(effect, opcode, 0, 0, buf.as_mut_ptr().cast::<c_void>(), 0.0) };
    buf[255] = 0;
    let cstr = unsafe { CStr::from_ptr(buf.as_ptr().cast::<c_char>()) };
    cstr.to_string_lossy().trim().to_string()
}

/// Standard VST2 host callback responding to version, sample rate, block size, and metadata queries.
pub(crate) unsafe extern "C" fn default_host_callback(
    _effect: *mut AEffect,
    opcode: i32,
    _index: i32,
    _value: isize,
    ptr: *mut c_void,
    _opt: f32,
) -> isize {
    match opcode {
        AUDIO_MASTER_VERSION => 2400,
        AUDIO_MASTER_CURRENT_ID => 0,
        AUDIO_MASTER_IDLE => 0,
        AUDIO_MASTER_GET_SAMPLE_RATE => 48_000,
        AUDIO_MASTER_GET_BLOCK_SIZE => 1024,
        AUDIO_MASTER_GET_CURRENT_PROCESS_LEVEL => 2,
        AUDIO_MASTER_GET_VENDOR_STRING => {
            write_cstr(ptr, b"de-audio\0");
            1
        }
        AUDIO_MASTER_GET_PRODUCT_STRING => {
            write_cstr(ptr, b"de-audio\0");
            1
        }
        AUDIO_MASTER_GET_VENDOR_VERSION => 100,
        AUDIO_MASTER_CAN_DO => 0,
        _ => 0,
    }
}

fn write_cstr(dst: *mut c_void, bytes: &[u8]) {
    if dst.is_null() {
        return;
    }
    // SAFETY: Caller passes a VST2 host string buffer (>= 64 bytes per spec).
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst.cast::<u8>(), bytes.len());
    }
}

pub(crate) fn _check_c_int_layout(_: c_int) {}
