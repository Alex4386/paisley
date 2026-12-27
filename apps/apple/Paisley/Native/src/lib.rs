//! Paisley's native library. It links the wince emulator (wince-ffi, whose `wce_*` C API is in
//! wince/ffi/include/wince.h) and adds what the browser host gets from the web platform (`include/paisley.h`):
//! - `paisley_wasm_*`: WebAssembly host DLL plugins (wasmi, an interpreter: no JIT, so it runs on iOS too).
//! - `paisley_archive_extract`: zip / 7z / tar (optionally gzip-compressed) archives, for archive mounts.
//!
//! The release profile uses panic=abort, so nothing here may panic on external data.

pub mod archive;
pub mod constants;
pub mod profile;
pub mod wasm;

/// Keeps wince-ffi (and with it every `wce_*` symbol) in the static library.
pub use wince_ffi;

/// Copies `text` into a C buffer as a NUL-terminated string, truncated to fit (at a UTF-8 boundary).
pub(crate) fn write_c_string(text: &str, out: *mut std::ffi::c_char, cap: usize) {
    if out.is_null() || cap == 0 {
        return;
    }
    let mut n = text.len().min(cap - 1);
    while !text.is_char_boundary(n) {
        n -= 1;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(text.as_ptr(), out.cast::<u8>(), n);
        *out.add(n) = 0;
    }
}
