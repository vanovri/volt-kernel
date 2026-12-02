use std::alloc::{alloc, dealloc, Layout};
use std::slice;
use std::sync::Mutex;
use volt_core::{
    export_custom_sld_dxf_json, export_sld_dxf_json, run_custom_study_json, run_study_json,
    KERNEL_VERSION,
};

static LAST_OUT: Mutex<Vec<u8>> = Mutex::new(Vec::new());

fn store_output(bytes: Vec<u8>) -> *const u8 {
    let mut guard = LAST_OUT.lock().unwrap_or_else(|e| e.into_inner());
    *guard = bytes;
    guard.as_ptr()
}

/// # Safety
/// Caller must pass a pointer previously allocated by `vk_alloc` with the same `len`.
#[no_mangle]
pub extern "C" fn vk_alloc(len: usize) -> *mut u8 {
    let size = len.max(1);
    let layout = Layout::from_size_align(size, 1).expect("valid layout");
    unsafe { alloc(layout) }
}

/// # Safety
/// `ptr` must have been allocated by `vk_alloc(len)` and not previously freed.
#[no_mangle]
pub unsafe extern "C" fn vk_dealloc(ptr: *mut u8, len: usize) {
    if ptr.is_null() {
        return;
    }
    let size = len.max(1);
    let layout = Layout::from_size_align(size, 1).expect("valid layout");
    unsafe { dealloc(ptr, layout) }
}

#[no_mangle]
pub extern "C" fn vk_last_len() -> usize {
    let guard = LAST_OUT.lock().unwrap_or_else(|e| e.into_inner());
    guard.len()
}

#[no_mangle]
pub extern "C" fn vk_version() -> *const u8 {
    store_output(KERNEL_VERSION.as_bytes().to_vec())
}

/// # Safety
/// `req_ptr` must be valid for `req_len` readable bytes (or null when `req_len == 0`).
#[no_mangle]
pub unsafe extern "C" fn vk_run_study(req_ptr: *const u8, req_len: usize) -> *const u8 {
    let input = if req_ptr.is_null() || req_len == 0 {
        "{}"
    } else {
        let slice = unsafe { slice::from_raw_parts(req_ptr, req_len) };
        std::str::from_utf8(slice).unwrap_or("{}")
    };
    let out = match run_study_json(input) {
        Ok(json) => json,
        Err(err) => format!("{{\"error\":\"{}\"}}", volt_core::json::esc(&err)),
    };
    store_output(out.into_bytes())
}

/// # Safety
/// `req_ptr` must be valid for `req_len` readable bytes (or null when `req_len == 0`).
#[no_mangle]
pub unsafe extern "C" fn vk_export_dxf(req_ptr: *const u8, req_len: usize) -> *const u8 {
    let input = if req_ptr.is_null() || req_len == 0 {
        "{}"
    } else {
        let slice = unsafe { slice::from_raw_parts(req_ptr, req_len) };
        std::str::from_utf8(slice).unwrap_or("{}")
    };
    let out = match export_sld_dxf_json(input) {
        Ok(dxf) => dxf,
        Err(err) => format!("ERROR: {}", err),
    };
    store_output(out.into_bytes())
}

/// # Safety
/// Both pointer/length pairs must reference valid UTF-8 byte ranges in WASM linear memory.
#[no_mangle]
pub unsafe extern "C" fn vk_run_custom_study(
    net_ptr: *const u8,
    net_len: usize,
    ov_ptr: *const u8,
    ov_len: usize,
) -> *const u8 {
    let net_str = if net_ptr.is_null() || net_len == 0 {
        "{}"
    } else {
        let s = unsafe { slice::from_raw_parts(net_ptr, net_len) };
        std::str::from_utf8(s).unwrap_or("{}")
    };
    let ov_str = if ov_ptr.is_null() || ov_len == 0 {
        "{}"
    } else {
        let s = unsafe { slice::from_raw_parts(ov_ptr, ov_len) };
        std::str::from_utf8(s).unwrap_or("{}")
    };
    let out = match run_custom_study_json(net_str, ov_str) {
        Ok(json) => json,
        Err(err) => format!("{{\"error\":\"{}\"}}", volt_core::json::esc(&err)),
    };
    store_output(out.into_bytes())
}

/// # Safety
/// Both pointer/length pairs must reference valid UTF-8 byte ranges in WASM linear memory.
#[no_mangle]
pub unsafe extern "C" fn vk_export_custom_dxf(
    net_ptr: *const u8,
    net_len: usize,
    ov_ptr: *const u8,
    ov_len: usize,
) -> *const u8 {
    let net_str = if net_ptr.is_null() || net_len == 0 {
        "{}"
    } else {
        let s = unsafe { slice::from_raw_parts(net_ptr, net_len) };
        std::str::from_utf8(s).unwrap_or("{}")
    };
    let ov_str = if ov_ptr.is_null() || ov_len == 0 {
        "{}"
    } else {
        let s = unsafe { slice::from_raw_parts(ov_ptr, ov_len) };
        std::str::from_utf8(s).unwrap_or("{}")
    };
    let out = match export_custom_sld_dxf_json(net_str, ov_str) {
        Ok(dxf) => dxf,
        Err(err) => format!("ERROR: {}", err),
    };
    store_output(out.into_bytes())
}
