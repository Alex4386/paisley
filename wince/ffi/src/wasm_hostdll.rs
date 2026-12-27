//! wasm32: plugin host DLLs (wince_hle::host_dll) implemented by JS. A plugin export call becomes the `host_call`
//! import; while it runs (and while `host_next` runs), JS reads and writes guest memory through `wce_guest_read` /
//! `wce_guest_write`. An async export reports with `wce_host_next` / `wce_host_settle`; between steps, its code reaches
//! guest memory with `wce_emu_guest_read` / `wce_emu_guest_write` (wasm_api.rs).

use crate::wasm_api::{bytes, bytes_mut};
use std::cell::Cell;
use std::ffi::c_char;
use wince_hle::host_dll::{GuestMem, HOST_CALL_ARGS, HostCallResult, HostCallStatus, HostDlls, HostEvent, HostMailbox};

use crate::constants::{HOST_CALL_MISSING as CALL_MISSING, HOST_CALL_PENDING as CALL_PENDING, HOST_CALL_SET_ERROR as CALL_SET_ERROR};

#[link(wasm_import_module = "wce_host")]
unsafe extern "C" {
    /// args: HOST_CALL_ARGS u32 words. out: 2 u32 words (return value, last error).
    #[link_name = "host_call"]
    fn host_call(id: u32, dll_ptr: *const c_char, dll_len: usize, name_ptr: *const c_char, name_len: usize, args: *const u32, out: *mut u32) -> i32;
    /// The value of pending call `id`'s ctx.next().
    #[link_name = "host_next"]
    fn host_next(id: u32, ret: u32);
}

type ActiveMem = *mut (dyn GuestMem + 'static);

thread_local! {
    /// Guest memory of the plugin call in progress (None outside one).
    static ACTIVE: Cell<Option<ActiveMem>> = const { Cell::new(None) };
    /// What JS's pending calls did.
    static MAILBOX: HostMailbox = HostMailbox::default();
}

/// Clears (restores) the active guest memory on every exit path.
struct Restore(Option<ActiveMem>);

impl Drop for Restore {
    fn drop(&mut self) {
        ACTIVE.with(|a| a.set(self.0));
    }
}

/// Makes `mem` the active guest memory while `f` runs.
fn with_mem<R>(mem: &mut dyn GuestMem, f: impl FnOnce() -> R) -> R {
    let raw: *mut (dyn GuestMem + '_) = mem;
    // SAFETY: the pointer is only dereferenced through ACTIVE while `f` runs; Restore removes it before `mem`'s
    // borrow ends.
    let raw: ActiveMem = unsafe { std::mem::transmute(raw) };
    let _restore = Restore(ACTIVE.with(|a| a.replace(Some(raw))));
    f()
}

pub struct WasmHostDlls;

impl HostDlls for WasmHostDlls {
    fn call(&self, id: u32, dll: &str, name: &str, args: &[u32; HOST_CALL_ARGS], mem: &mut dyn GuestMem) -> HostCallStatus {
        let mut out = [0u32; 2];
        let r = with_mem(mem, || unsafe {
            host_call(id, dll.as_ptr().cast(), dll.len(), name.as_ptr().cast(), name.len(), args.as_ptr(), out.as_mut_ptr())
        });
        match r {
            CALL_MISSING => HostCallStatus::Missing,
            CALL_PENDING => HostCallStatus::Pending,
            CALL_SET_ERROR => HostCallStatus::Done(HostCallResult { ret: out[0], last_error: Some(out[1]) }),
            _ => HostCallStatus::Done(HostCallResult { ret: out[0], last_error: None }),
        }
    }
    fn next_result(&self, id: u32, ret: u32, mem: &mut dyn GuestMem) {
        with_mem(mem, || unsafe { host_next(id, ret) });
    }
    fn take_event(&self, id: u32) -> Option<HostEvent> {
        MAILBOX.with(|m| m.take(id))
    }
    fn has_event(&self, id: u32) -> bool {
        MAILBOX.with(|m| m.has(id))
    }
    fn forget(&self, id: u32) {
        MAILBOX.with(|m| m.forget(id));
    }
}

fn with_active(f: impl FnOnce(&mut dyn GuestMem) -> bool) -> i32 {
    match ACTIVE.with(|a| a.take()) {
        Some(p) => {
            let _restore = Restore(Some(p));
            // SAFETY: see with_mem. Taking it out of ACTIVE keeps a nested call from aliasing it.
            f(unsafe { &mut *p }) as i32
        }
        None => 0,
    }
}

/// Copies `len` guest bytes at `addr` to wasm memory at `ptr`. 1 = done, 0 = unmapped, or no plugin call running.
#[unsafe(no_mangle)]
pub extern "C" fn wce_guest_read(addr: u32, ptr: u32, len: u32) -> i32 {
    let Some(out) = bytes_mut(ptr, len) else { return 0 };
    with_active(|m| m.read(addr, out))
}

/// Copies `len` bytes at `ptr` in wasm memory to the guest at `addr`. 1 = done, 0 = unmapped or read-only, or no
/// plugin call running.
#[unsafe(no_mangle)]
pub extern "C" fn wce_guest_write(addr: u32, ptr: u32, len: u32) -> i32 {
    let Some(data) = bytes(ptr, len) else { return 0 };
    with_active(|m| m.write(addr, data))
}

/// Pending call `id` awaits ctx.next(): the emulator runs the built-in implementation and gives its value to the
/// `host_next` import. Returns 1.
#[unsafe(no_mangle)]
pub extern "C" fn wce_host_next(id: u32) -> i32 {
    MAILBOX.with(|m| m.push(id, HostEvent::Next));
    1
}

/// Pending call `id` finished with `ret` (and, if `set_error` is not 0, the thread's last error `last_error`).
/// Returns 1.
#[unsafe(no_mangle)]
pub extern "C" fn wce_host_settle(id: u32, ret: u32, last_error: u32, set_error: i32) -> i32 {
    let r = HostCallResult { ret, last_error: (set_error != 0).then_some(last_error) };
    MAILBOX.with(|m| m.push(id, HostEvent::Settled(r)));
    1
}
