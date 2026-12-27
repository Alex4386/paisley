//! Native: plugin host DLLs (wince_hle::host_dll) implemented by the embedder through `WcePlatform.host_call`. While
//! a call runs (and while `host_next` runs), the embedder reads and writes guest memory with `wce_guest_read` /
//! `wce_guest_write`. An async export reports with `wce_host_next` / `wce_host_settle` (the native counterpart of
//! wasm_hostdll.rs).

use crate::constants::{HOST_CALL_MISSING, HOST_CALL_PENDING, HOST_CALL_SET_ERROR};
use crate::cplatform::{HostCallFn, HostNextFn};
use std::cell::Cell;
use std::ffi::c_void;
use wince_hle::host_dll::{GuestMem, HOST_CALL_ARGS, HostCallResult, HostCallStatus, HostDlls, HostEvent, HostMailbox};

type ActiveMem = *mut (dyn GuestMem + 'static);

thread_local! {
    /// Guest memory of the plugin call in progress on this thread (None outside one).
    static ACTIVE: Cell<Option<ActiveMem>> = const { Cell::new(None) };
    /// What the embedder's pending calls did (ids are unique in the process).
    static MAILBOX: HostMailbox = HostMailbox::default();
}

/// Restores the previous active guest memory on every exit path.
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

/// HostDlls over the embedder's host_call / host_next callbacks.
pub struct CHostDlls {
    call: HostCallFn,
    next: Option<HostNextFn>,
    user: *mut c_void,
}

impl CHostDlls {
    pub fn new(call: HostCallFn, next: Option<HostNextFn>, user: *mut c_void) -> Self {
        CHostDlls { call, next, user }
    }
}

impl HostDlls for CHostDlls {
    fn call(&self, id: u32, dll: &str, name: &str, args: &[u32; HOST_CALL_ARGS], mem: &mut dyn GuestMem) -> HostCallStatus {
        let mut out = [0u32; 2];
        let r = with_mem(mem, || unsafe {
            (self.call)(self.user, id, dll.as_ptr().cast(), dll.len(), name.as_ptr().cast(), name.len(), args.as_ptr(), out.as_mut_ptr())
        });
        match r {
            HOST_CALL_MISSING => HostCallStatus::Missing,
            HOST_CALL_PENDING => HostCallStatus::Pending,
            HOST_CALL_SET_ERROR => HostCallStatus::Done(HostCallResult { ret: out[0], last_error: Some(out[1]) }),
            _ => HostCallStatus::Done(HostCallResult { ret: out[0], last_error: None }),
        }
    }
    fn next_result(&self, id: u32, ret: u32, mem: &mut dyn GuestMem) {
        if let Some(f) = self.next {
            with_mem(mem, || unsafe { f(self.user, id, ret) });
        }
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

/// Copies `len` guest bytes at `addr` to `buf`. 1 = done; 0 = unmapped, bad arguments, or no plugin call running on
/// this thread.
///
/// # Safety
/// `buf` must be NULL or valid for `len` bytes of writes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wce_guest_read(addr: u32, buf: *mut u8, len: usize) -> i32 {
    if len == 0 {
        return with_active(|_| true);
    }
    if buf.is_null() {
        return 0;
    }
    let out = unsafe { std::slice::from_raw_parts_mut(buf, len) };
    with_active(|m| m.read(addr, out))
}

/// Copies `len` bytes at `buf` to the guest at `addr`. 1 = done; 0 = unmapped or read-only, bad arguments, or no
/// plugin call running on this thread.
///
/// # Safety
/// `buf` must be NULL or valid for `len` bytes of reads.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wce_guest_write(addr: u32, buf: *const u8, len: usize) -> i32 {
    if len == 0 {
        return with_active(|_| true);
    }
    if buf.is_null() {
        return 0;
    }
    let data = unsafe { std::slice::from_raw_parts(buf, len) };
    with_active(|m| m.write(addr, data))
}

/// Pending call `id` awaits ctx.next(): the emulator runs the built-in implementation and gives its value to
/// `host_next`. Call it on the emulator's thread. Returns 1.
#[unsafe(no_mangle)]
pub extern "C" fn wce_host_next(id: u32) -> i32 {
    MAILBOX.with(|m| m.push(id, HostEvent::Next));
    1
}

/// Pending call `id` finished with `ret` (and, if `set_error` is not 0, the thread's last error `last_error`). Call it
/// on the emulator's thread. Returns 1.
#[unsafe(no_mangle)]
pub extern "C" fn wce_host_settle(id: u32, ret: u32, last_error: u32, set_error: i32) -> i32 {
    let r = HostCallResult { ret, last_error: (set_error != 0).then_some(last_error) };
    MAILBOX.with(|m| m.push(id, HostEvent::Settled(r)));
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::HOST_CALL_OK;
    use std::ffi::c_char;

    /// 16 bytes of guest memory at 0x1000.
    struct Mem([u8; 16]);
    const BASE: u32 = 0x1000;

    impl GuestMem for Mem {
        fn read(&mut self, addr: u32, out: &mut [u8]) -> bool {
            let Some(off) = addr.checked_sub(BASE).map(|o| o as usize) else { return false };
            let Some(src) = self.0.get(off..off + out.len()) else { return false };
            out.copy_from_slice(src);
            true
        }
        fn write(&mut self, addr: u32, data: &[u8]) -> bool {
            let Some(off) = addr.checked_sub(BASE).map(|o| o as usize) else { return false };
            let Some(dst) = self.0.get_mut(off..off + data.len()) else { return false };
            dst.copy_from_slice(data);
            true
        }
    }

    /// "x.dll!Sum": reads two u32 at args[0], writes their sum at args[0] + 8, returns it. "x.dll!Fail" sets the last
    /// error 5. "x.dll!Later" is async: it awaits ctx.next() and settles with its value + 1 (in host_next). Anything
    /// else is missing.
    unsafe extern "C" fn host_call(_: *mut c_void, id: u32, d: *const c_char, dl: usize, n: *const c_char, nl: usize, args: *const u32, out: *mut u32) -> i32 {
        let dll = unsafe { std::slice::from_raw_parts(d.cast::<u8>(), dl) };
        let name = unsafe { std::slice::from_raw_parts(n.cast::<u8>(), nl) };
        let args = unsafe { std::slice::from_raw_parts(args, HOST_CALL_ARGS) };
        let out = unsafe { std::slice::from_raw_parts_mut(out, 2) };
        match (dll, name) {
            (b"x.dll", b"Sum") => {
                let mut b = [0u8; 8];
                assert_eq!(unsafe { wce_guest_read(args[0], b.as_mut_ptr(), b.len()) }, 1);
                let sum = u32::from_le_bytes(b[..4].try_into().unwrap()) + u32::from_le_bytes(b[4..].try_into().unwrap());
                assert_eq!(unsafe { wce_guest_write(args[0] + 8, sum.to_le_bytes().as_ptr(), 4) }, 1);
                assert_eq!(unsafe { wce_guest_read(BASE + 64, b.as_mut_ptr(), 4) }, 0, "unmapped");
                out[0] = sum;
                HOST_CALL_OK
            }
            (b"x.dll", b"Fail") => {
                out[1] = 5;
                HOST_CALL_SET_ERROR
            }
            (b"x.dll", b"Later") => {
                wce_host_next(id);
                HOST_CALL_PENDING
            }
            _ => HOST_CALL_MISSING,
        }
    }

    unsafe extern "C" fn host_next(_: *mut c_void, id: u32, ret: u32) {
        let mut b = [0u8; 4];
        assert_eq!(unsafe { wce_guest_read(BASE, b.as_mut_ptr(), 4) }, 1, "guest memory during host_next");
        wce_host_settle(id, ret + 1, 0, 0);
    }

    #[test]
    fn calls_reach_the_callback_with_guest_memory() {
        let mut mem = Mem([0; 16]);
        mem.0[..8].copy_from_slice(&[2, 0, 0, 0, 40, 0, 0, 0]);
        let h = CHostDlls::new(host_call, Some(host_next), std::ptr::null_mut());
        let mut args = [0u32; HOST_CALL_ARGS];
        args[0] = BASE;
        assert_eq!(h.call(1, "x.dll", "Sum", &args, &mut mem), HostCallStatus::Done(HostCallResult { ret: 42, last_error: None }));
        assert_eq!(&mem.0[8..12], &42u32.to_le_bytes());
        assert_eq!(h.call(2, "x.dll", "Fail", &args, &mut mem), HostCallStatus::Done(HostCallResult { ret: 0, last_error: Some(5) }));
        assert_eq!(h.call(3, "x.dll", "Nope", &args, &mut mem), HostCallStatus::Missing);
    }

    #[test]
    fn async_calls_report_through_the_mailbox() {
        let mut mem = Mem([0; 16]);
        let h = CHostDlls::new(host_call, Some(host_next), std::ptr::null_mut());
        let args = [0u32; HOST_CALL_ARGS];
        assert_eq!(h.call(7, "x.dll", "Later", &args, &mut mem), HostCallStatus::Pending);
        assert!(h.has_event(7));
        assert_eq!(h.take_event(7), Some(HostEvent::Next));
        h.next_result(7, 41, &mut mem);
        assert_eq!(h.take_event(7), Some(HostEvent::Settled(HostCallResult { ret: 42, last_error: None })));
        assert!(!h.has_event(7));
    }

    #[test]
    fn guest_memory_is_only_reachable_inside_a_call() {
        let mut b = [0u8; 4];
        assert_eq!(unsafe { wce_guest_read(BASE, b.as_mut_ptr(), b.len()) }, 0);
        assert_eq!(unsafe { wce_guest_write(BASE, b.as_ptr(), b.len()) }, 0);
    }
}
