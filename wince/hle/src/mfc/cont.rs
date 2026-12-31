//! Native MFC functions as continuation-passing steps.
//!
//! MFC calls back into the application all the time (virtual functions, message handlers), and that code may block
//! in GetMessageW, run a modal loop or switch threads. A Rust frame must not stay underneath such code, so a native
//! function returns a `Step`: either its result, or a guest call to make plus the closure that continues with the
//! callee's R0.
//!
//! When the native function was invoked by the trap handler for the guest (`is_direct_trap`), `run` makes the call
//! by jumping to the callee with LR = the `mfc.internal!Continue` thunk and records a `Frame` for the thread. The
//! callee returns into that thunk, `resume` pops the frame and runs the closure, and so on until a `Done` value goes
//! back to the original caller's LR. Nothing of the native function stays on the Rust stack while guest code runs.
//!
//! Invoked any other way (a synchronous SendMessage from gwes, which is itself inside a Rust frame), the calls are
//! made with `kernel::call_guest`, like the guest DLL would have been run.

use super::{native_at, Args, INTERNAL};
use crate::api::{ApiCall, ApiResult};
use crate::emu::Emu;
use crate::kernel::{self, cpu, ThreadId};
use crate::platform::LogLevel;
use crate::{loader, mem};

pub type Then = Box<dyn FnOnce(&mut Emu, u32) -> Step + Send>;

pub enum Step {
    /// The function's result.
    Done(u32),
    /// Call `addr` with `args` (R0..R3, the rest on the stack), then continue with its R0.
    Call { addr: u32, args: Vec<u32>, then: Then },
    /// Throw the MFC exception object (AfxThrow).
    Throw(u32),
}

/// A guest call in flight for a native function that was entered from the guest.
pub struct Frame {
    then: Then,
    /// Where the native function returns when it is done.
    ret_lr: u32,
    /// SP the callee was entered with (it returns with the same SP).
    sp_call: u32,
    /// SP of the native function's caller.
    sp_restore: u32,
}

pub const CONTINUE: &str = "Continue";

pub fn done(v: u32) -> Step {
    Step::Done(v)
}

/// Calls `addr` (guest code or any thunk), then `then`. Our own natives taking at most 4 words run directly.
pub fn call(
    emu: &mut Emu,
    addr: u32,
    args: Vec<u32>,
    then: impl FnOnce(&mut Emu, u32) -> Step + Send + 'static,
) -> Step {
    if args.len() <= 4 {
        if let Some(f) = native_at(emu, addr) {
            let mut r = [0u32; 4];
            r[..args.len()].copy_from_slice(&args);
            let step = f(emu, &Args { r, sp: 0 });
            return seq(emu, step, then);
        }
    }
    Step::Call { addr, args, then: Box::new(then) }
}

/// Calls a coredll export through its thunk.
pub fn api(
    emu: &mut Emu,
    name: &str,
    args: Vec<u32>,
    then: impl FnOnce(&mut Emu, u32) -> Step + Send + 'static,
) -> Step {
    let addr = loader::thunk_for(emu, "coredll.dll", name);
    Step::Call { addr, args, then: Box::new(then) }
}

/// Calls the virtual function at byte offset `slot` of `obj`'s vtable with `this` = obj.
pub fn vcall(
    emu: &mut Emu,
    obj: u32,
    slot: u32,
    args: &[u32],
    then: impl FnOnce(&mut Emu, u32) -> Step + Send + 'static,
) -> Step {
    let vt = mem::r32(emu, obj);
    let addr = mem::r32(emu, vt.wrapping_add(slot));
    let mut all = Vec::with_capacity(args.len() + 1);
    all.push(obj);
    all.extend_from_slice(args);
    call(emu, addr, all, then)
}

/// Runs `f` with the result of `step`.
pub fn seq(emu: &mut Emu, step: Step, f: impl FnOnce(&mut Emu, u32) -> Step + Send + 'static) -> Step {
    match step {
        Step::Done(v) => f(emu, v),
        Step::Throw(e) => Step::Throw(e),
        Step::Call { addr, args, then } => {
            Step::Call {
            addr,
            args,
            then: Box::new(move |e: &mut Emu, r: u32| {
                let next = then(e, r);
                seq(e, next, f)
            }),
        }
        }
    }
}

/// A virtual call whose callee is known not to block (GetMessageMap, GetRuntimeClass, ...): made synchronously.
pub fn pure_vcall(emu: &mut Emu, obj: u32, slot: u32, args: &[u32]) -> u32 {
    let vt = mem::r32(emu, obj);
    let addr = mem::r32(emu, vt.wrapping_add(slot));
    pure_call(emu, addr, obj, args)
}

/// Synchronous call of `addr` with `this` = obj (our natives directly, guest code through call_guest).
pub fn pure_call(emu: &mut Emu, addr: u32, obj: u32, args: &[u32]) -> u32 {
    let mut all = vec![obj];
    all.extend_from_slice(args);
    if all.len() <= 4 {
        if let Some(f) = native_at(emu, addr) {
            let mut r = [0u32; 4];
            r[..all.len()].copy_from_slice(&all);
            let step = f(emu, &Args { r, sp: 0 });
            return run_sync(emu, step);
        }
    }
    kernel::call_guest(emu, addr, &all)
}

/// Calls an HLE export synchronously from Rust (non-blocking APIs only). Arguments past the 4th go below SP.
pub fn hcall(emu: &mut Emu, dll: &str, name: &str, args: &[u32]) -> u32 {
    let Some(def) = emu.api.get(dll, name) else {
        emu.log(LogLevel::Error, "mfc", &format!("no HLE function {dll}!{name}"));
        return 0;
    };
    let saved_sp = cpu::reg(emu, 13);
    let extra = args.len().saturating_sub(4) as u32;
    let sp = saved_sp.wrapping_sub(4 * extra) & !7;
    for (i, a) in args.iter().skip(4).enumerate() {
        mem::w32(emu, sp + 4 * i as u32, *a);
    }
    cpu::set_reg(emu, 13, sp);
    let mut regs = [0u32; 4];
    for (i, a) in args.iter().take(4).enumerate() {
        regs[i] = *a;
    }
    let tid = kernel::current_thread(emu);
    let mut c = ApiCall { dll: def.dll, name: def.name, tid, retry: 0, timed_out: false, sp, regs };
    let r = match (def.func)(emu, &mut c) {
        r @ (ApiResult::Ret(_) | ApiResult::Ret64(..) | ApiResult::RetFloat { .. }) => r.words().0,
        ApiResult::Void => 0,
        ApiResult::Block(_) | ApiResult::NoReturn => {
            emu.log(LogLevel::Error, "mfc", &format!("{dll}!{name} cannot block when called from built-in MFC"));
            0
        }
    };
    cpu::set_reg(emu, 13, saved_sp);
    r
}

/// coredll export, synchronously.
pub fn core(emu: &mut Emu, name: &str, args: &[u32]) -> u32 {
    hcall(emu, "coredll.dll", name, args)
}

/// Finishes `step` for an API call: in continuation mode when the trap invoked us for the guest, otherwise with
/// nested guest calls.
pub fn run(emu: &mut Emu, c: &ApiCall, step: Step) -> ApiResult {
    if kernel::is_direct_trap(emu, c) {
        let lr = cpu::reg(emu, 14);
        return drive(emu, c.tid, step, lr);
    }
    ApiResult::Ret(run_sync(emu, step))
}

fn run_sync(emu: &mut Emu, mut step: Step) -> u32 {
    loop {
        match step {
            Step::Done(v) => return v,
            Step::Call { addr, args, then } => {
                let r = kernel::call_guest(emu, addr, &args);
                if kernel::exited(emu) {
                    return 0;
                }
                step = then(emu, r);
            }
            Step::Throw(e) => {
                kernel::crash(
                    emu,
                    &format!("MFC exception 0x{e:08x} thrown where it cannot unwind (inside a nested window message)"),
                );
                return 0;
            }
        }
    }
}

fn drive(emu: &mut Emu, tid: ThreadId, step: Step, ret_lr: u32) -> ApiResult {
    match step {
        Step::Done(v) => {
            cpu::set_reg(emu, 14, ret_lr);
            ApiResult::Ret(v)
        }
        Step::Throw(e) => super::except::throw(emu, tid, e),
        Step::Call { addr, args, then } => {
            let sp = cpu::reg(emu, 13);
            let extra = args.len().saturating_sub(4) as u32;
            let sp_call = sp.wrapping_sub(4 * extra) & !7;
            for (i, a) in args.iter().skip(4).enumerate() {
                mem::w32(emu, sp_call + 4 * i as u32, *a);
            }
            emu.mfc.conts.entry(tid).or_default().push(Frame { then, ret_lr, sp_call, sp_restore: sp });
            for i in 0..4 {
                cpu::set_reg(emu, i, args.get(i).copied().unwrap_or(0));
            }
            let cont = loader::thunk_for(emu, INTERNAL, CONTINUE);
            cpu::set_reg(emu, 13, sp_call);
            cpu::set_reg(emu, 14, cont);
            cpu::set_pc_interwork(emu, addr);
            ApiResult::NoReturn
        }
    }
}

/// mfc.internal!Continue: a guest call made by `drive` returned.
pub fn resume(emu: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let sp = cpu::reg(emu, 13);
    let frames = emu.mfc.conts.entry(c.tid).or_default();
    // Frames whose callee was unwound past (longjmp) are dead.
    while frames.last().is_some_and(|f| f.sp_call < sp) {
        frames.pop();
    }
    let Some(f) = frames.pop() else {
        kernel::crash(emu, "returned into built-in MFC with no call pending");
        return ApiResult::NoReturn;
    };
    if f.sp_call != sp {
        kernel::crash(emu, &format!("guest call from built-in MFC returned with SP 0x{sp:08x}, expected 0x{:08x}", f.sp_call));
        return ApiResult::NoReturn;
    }
    cpu::set_reg(emu, 13, f.sp_restore);
    let step = (f.then)(emu, c.regs[0]);
    drive(emu, c.tid, step, f.ret_lr)
}

/// Drops the pending frames of `tid` whose callee runs below `sp` (the stack is being unwound to `sp`).
pub fn unwind_to(emu: &mut Emu, tid: ThreadId, sp: u32) {
    if let Some(frames) = emu.mfc.conts.get_mut(&tid) {
        while frames.last().is_some_and(|f| f.sp_call < sp) {
            frames.pop();
        }
    }
}
