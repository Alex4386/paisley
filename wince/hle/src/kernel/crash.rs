//! Process exit and crash reports (registers plus a heuristic backtrace).

use super::constants::*;
use super::cpu;
use crate::emu::Emu;
use crate::platform::{HostEvent, LogLevel, ProcessState};
use wince_core::abi::*;

fn describe(emu: &Emu, addr: u32) -> String {
    match emu.kernel.hooks.describe {
        Some(f) => f(emu, addr),
        None => crate::loader::describe_address(emu, addr),
    }
}

/// Plausible code address: inside an image range and on a present page.
fn code_like(emu: &Emu, v: u32) -> bool {
    let in_image = (0x0001_0000..USER_VM_BASE).contains(&v) || (USER_VM_END..VIEW_BASE).contains(&v);
    in_image && cpu::pte(emu, v) & PTE_PRESENT != 0
}

/// The link register first (ARM LR, MIPS $ra), then return-address-looking words on the stack.
pub fn backtrace(emu: &Emu) -> Vec<String> {
    let mut out = Vec::new();
    let pc = emu.core.pc();
    out.push(format!("pc {}", describe(emu, pc)));
    let lr = super::callconv::link_register(emu);
    if let Some(lr) = lr {
        out.push(format!("lr {}", describe(emu, lr & !1)));
    }
    let lr = lr.unwrap_or(u32::MAX);
    let sp = super::callconv::sp(emu);
    for i in 0..BACKTRACE_SCAN_WORDS {
        if out.len() >= BACKTRACE_MAX {
            break;
        }
        let a = sp.wrapping_add(4 * i);
        let pte = cpu::pte(emu, a);
        if pte & PTE_PRESENT == 0 {
            break;
        }
        let off = (pte & PTE_FRAME_MASK) + (a & PAGE_MASK);
        // SAFETY: a present page's frame; 4 bytes within the page since `a` is word aligned.
        let v = unsafe { (cpu::host_ptr(emu, off & !3) as *const u32).read_unaligned() };
        if v != lr && code_like(emu, v & !1) {
            let d = describe(emu, v & !1);
            if !d.starts_with("0x") {
                out.push(format!("[sp+0x{:x}] {d}", 4 * i));
            }
        }
    }
    out
}

pub fn crash(emu: &mut Emu, reason: &str) {
    if emu.kernel.sched.exited {
        emu.log(LogLevel::Error, "kernel", &format!("crash after exit: {reason}"));
        return;
    }
    let reason = &with_missing_dlls(emu, reason);
    let (names, regs) = super::callconv::crash_regs(emu);
    let pc = emu.core.pc();
    let bt = backtrace(emu);
    let tid = emu.kernel.threads.cur.unwrap_or(0);
    emu.log(LogLevel::Error, "kernel", &format!("CRASH (thread 0x{tid:08x}): {reason}"));
    let dump: Vec<String> = names.iter().zip(regs.iter()).map(|(n, v)| format!("{n}={v:08x}")).collect();
    emu.log(LogLevel::Error, "kernel", &dump.join(" "));
    for l in &bt {
        emu.log(LogLevel::Error, "kernel", &format!("  at {l}"));
    }
    emu.plat.emit(HostEvent::Crash { reason: reason.to_string(), pc, regs, reg_names: names, backtrace: bt });
    exit_process(emu, 0xC000_0005);
}

/// A crash after imports were bound to stubs is most likely their doing: say which DLLs were missing.
fn with_missing_dlls(emu: &Emu, reason: &str) -> String {
    let missing = emu.loader.missing_dlls();
    if missing.is_empty() {
        return reason.to_string();
    }
    format!("{reason} (missing DLL: {}; calls into it return 0)", missing.join(", "))
}

pub fn exit_process(emu: &mut Emu, code: u32) {
    if emu.kernel.sched.exited {
        return;
    }
    emu.kernel.sched.exited = true;
    super::mapping::flush_all(emu);
    let tids: Vec<u32> = emu.kernel.threads.map.keys().copied().collect();
    for tid in tids {
        if let Some(t) = emu.kernel.threads.map.remove(&tid)
            && let Some(o) = emu.kernel.handles.downcast_mut::<super::threads::ThreadObj>(t.handle)
        {
            o.exited = true;
            o.exit_code = code;
        }
    }
    emu.log(LogLevel::Info, "kernel", &format!("process exited with code 0x{code:x}"));
    emu.plat.emit(HostEvent::State { state: ProcessState::Exited, detail: format!("exit code 0x{code:x}") });
}
