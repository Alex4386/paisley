//! Calls of plugin host DLL exports (host_dll.rs). An export returns at once, or (an async JavaScript function) becomes
//! a pending call: the calling thread waits in the API while the host runs the plugin, and the emulator runs the
//! built-in implementation each time the plugin awaits `ctx.next()`. A built-in implementation that blocks makes the
//! thread wait for it as any blocking API does (it runs again when the thread wakes, the plugin does not); one that
//! ends the thread (ExitThread) ends the call, whose promise then never settles.

use crate::api::{ApiCall, ApiFn, ApiResult, WaitSpec};
use crate::emu::Emu;
use crate::host_dll::{EmuMem, HOST_CALL_ARGS, HostCallResult, HostCallStatus, HostEvent};
use crate::kernel::ThreadId;
use crate::platform::LogLevel;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};

/// ERROR_PROC_NOT_FOUND: the host does not implement the export.
const ERROR_PROC_NOT_FOUND: u32 = 127;
const LOG_SRC: &str = "hostdll";

/// Ids of plugin calls: unique in the process, since one host may serve several emulators.
static NEXT_ID: AtomicU32 = AtomicU32::new(1);

/// Pending plugin calls of each thread, innermost last (guest code a built-in implementation calls may make another).
#[derive(Default)]
pub struct HostPending {
    calls: HashMap<ThreadId, Vec<Pending>>,
}

impl HostPending {
    pub fn is_empty(&self) -> bool {
        self.calls.is_empty()
    }
}

struct Pending {
    id: u32,
    phase: Phase,
    /// R1 of the last 64-bit built-in result, kept for the plugin's result.
    hi: Option<u32>,
}

#[derive(Clone, Copy)]
enum Phase {
    /// The host runs the plugin.
    Host,
    /// The built-in implementation runs for `ctx.next()`; `retry` counts its runs after blocking.
    Builtin { retry: u32 },
}

/// The handler of every plugin export.
pub fn call(emu: &mut Emu, c: &mut ApiCall) -> ApiResult {
    if c.retry > 0 && top(emu, c.tid).is_some() {
        return service(emu, c);
    }
    let original = emu.api.original(c.dll, c.name).map(|d| d.func);
    let Some(host) = emu.host_dlls.clone() else { return missing(emu, c, original) };
    let mut args = [0u32; HOST_CALL_ARGS];
    for (i, a) in args.iter_mut().enumerate() {
        *a = c.arg(emu, i);
    }
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    match host.call(id, c.dll, c.name, &args, &mut EmuMem { emu }) {
        HostCallStatus::Missing => missing(emu, c, original),
        HostCallStatus::Done(r) => {
            // A ctx.next() outside an async function has nothing to await it.
            host.forget(id);
            finish(emu, c, r, None)
        }
        HostCallStatus::Pending => {
            emu.host_pending.calls.entry(c.tid).or_default().push(Pending { id, phase: Phase::Host, hi: None });
            service(emu, c)
        }
    }
}

/// The export is not implemented by the host: the built-in one runs, if there is one.
fn missing(emu: &mut Emu, c: &mut ApiCall, original: Option<ApiFn>) -> ApiResult {
    if let Some(f) = original {
        return f(emu, c);
    }
    emu.log(LogLevel::Warn, LOG_SRC, &format!("{}!{} is not implemented by the host", c.dll, c.name));
    c.set_last_error(emu, ERROR_PROC_NOT_FOUND);
    ApiResult::Ret(0)
}

fn finish(emu: &mut Emu, c: &ApiCall, r: HostCallResult, hi: Option<u32>) -> ApiResult {
    if let Some(e) = r.last_error {
        c.set_last_error(emu, e);
    }
    match hi {
        Some(hi) => ApiResult::Ret64(r.ret, hi),
        None => ApiResult::Ret(r.ret),
    }
}

fn top(emu: &Emu, tid: ThreadId) -> Option<&Pending> {
    emu.host_pending.calls.get(&tid)?.last()
}

fn top_mut(emu: &mut Emu, tid: ThreadId) -> Option<&mut Pending> {
    emu.host_pending.calls.get_mut(&tid)?.last_mut()
}

fn pop(emu: &mut Emu, tid: ThreadId) -> Option<Pending> {
    let list = emu.host_pending.calls.get_mut(&tid)?;
    let p = list.pop();
    if list.is_empty() {
        emu.host_pending.calls.remove(&tid);
    }
    p
}

/// Moves the thread's innermost pending call on until it has to wait or ends.
fn service(emu: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let Some(host) = emu.host_dlls.clone() else {
        pop(emu, c.tid);
        return ApiResult::Ret(0);
    };
    loop {
        let Some((id, phase)) = top(emu, c.tid).map(|p| (p.id, p.phase)) else { return ApiResult::Ret(0) };
        match phase {
            Phase::Host => match host.take_event(id) {
                None => {
                    let until = move |e: &Emu| e.host_dlls.as_ref().is_some_and(|h| h.has_event(id));
                    return ApiResult::Block(WaitSpec { until: Some(Box::new(until)), timeout_ms: None });
                }
                Some(HostEvent::Settled(r)) => {
                    let hi = pop(emu, c.tid).and_then(|p| p.hi);
                    return finish(emu, c, r, hi);
                }
                Some(HostEvent::Next) => {
                    if let Some(p) = top_mut(emu, c.tid) {
                        p.phase = Phase::Builtin { retry: 0 };
                    }
                }
            },
            Phase::Builtin { retry } => {
                let f = emu.api.original(c.dll, c.name).map_or(crate::loader::unimplemented as ApiFn, |d| d.func);
                let mut oc = ApiCall { dll: c.dll, name: c.name, tid: c.tid, retry, timed_out: retry > 0 && c.timed_out, sp: c.sp, regs: c.regs };
                // Not the trap's own call any more: a built-in implementation that would hand the thread to guest code
                // (a window procedure) calls it and returns, so its value comes back to the plugin.
                emu.kernel.trap_call = None;
                let (ret, hi) = match f(emu, &mut oc) {
                    ApiResult::Ret(v) => (v, None),
                    r @ (ApiResult::Ret64(..) | ApiResult::RetFloat { .. }) => r.words(),
                    ApiResult::Void => (0, None),
                    ApiResult::Block(w) => {
                        if let Some(p) = top_mut(emu, c.tid) {
                            p.phase = Phase::Builtin { retry: retry + 1 };
                        }
                        return ApiResult::Block(w);
                    }
                    ApiResult::NoReturn => {
                        if let Some(p) = pop(emu, c.tid) {
                            host.forget(p.id);
                        }
                        return ApiResult::NoReturn;
                    }
                };
                if let Some(p) = top_mut(emu, c.tid) {
                    p.phase = Phase::Host;
                    p.hi = hi.or(p.hi);
                }
                host.next_result(id, ret, &mut EmuMem { emu });
            }
        }
    }
}
