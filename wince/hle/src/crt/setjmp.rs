//! setjmp / longjmp for each CPU. setjmp is reached by a call to its thunk, so the callee-saved registers, the stack
//! pointer and the return address at the trap are exactly the caller's state; longjmp puts them back and returns
//! `val` (1 if 0) from that setjmp. MFC's TRY/CATCH (setjmp based on CE) unwinds through `restore`.

use super::constants::*;
use super::util::{branch_exchange, reg, set_reg};
use crate::api::{ApiCall, ApiResult};
use crate::emu::Emu;
use crate::kernel::callconv;
use crate::mem;
use wince_core::abi::*;

pub fn setjmp(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let buf = c.regs[0];
    match e.core.arch() {
        ARCH_X86 => {
            let esp = callconv::sp(e);
            let ret = callconv::return_address(e);
            let fs = reg(e, X86_FS_BASE);
            let seh = mem::r32(e, fs);
            for (w, v) in [
                (JB_X86_EBP, reg(e, X86_EBP)),
                (JB_X86_EBX, reg(e, X86_EBX)),
                (JB_X86_EDI, reg(e, X86_EDI)),
                (JB_X86_ESI, reg(e, X86_ESI)),
                // As if the call had returned: the return address popped.
                (JB_X86_ESP, esp.wrapping_add(4)),
                (JB_X86_EIP, ret),
                (JB_X86_REGISTRATION, seh),
            ] {
                mem::w32(e, buf + 4 * w, v);
            }
        }
        ARCH_MIPS => {
            for i in 0..8u32 {
                let v = reg(e, MIPS_S0 + i as usize);
                mem::w32(e, buf + 4 * (JB_MIPS_S0 + i), v);
            }
            for (w, r) in [(JB_MIPS_S8, MIPS_S8), (JB_MIPS_GP, MIPS_GP), (JB_MIPS_SP, MIPS_SP), (JB_MIPS_RA, MIPS_RA)] {
                let v = reg(e, r);
                mem::w32(e, buf + 4 * w, v);
            }
            if e.kernel.layout.fp_hard {
                for i in 0..MIPS_SAVED_FPRS {
                    let v = e.core.fpr(MIPS_F20 + i as usize) as u32;
                    mem::w32(e, buf + 4 * (JB_MIPS_F20 + i), v);
                }
            }
        }
        _ => {
            for i in 0..8u32 {
                let v = reg(e, 4 + i as usize);
                mem::w32(e, buf + 4 * (JB_R4 + i), v);
            }
            let lr = reg(e, ST_LR);
            mem::w32(e, buf + 4 * JB_SP, c.sp);
            mem::w32(e, buf + 4 * JB_LR, lr);
        }
    }
    ApiResult::Ret(0)
}

/// longjmp(buf, val).
pub fn longjmp(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    if restore(e, c.regs[0], c.regs[1]) { ApiResult::NoReturn } else { ApiResult::Void }
}

/// The stack pointer a setjmp buffer returns to.
pub fn saved_sp(e: &mut Emu, buf: u32) -> u32 {
    let w = match e.core.arch() {
        ARCH_X86 => JB_X86_ESP,
        ARCH_MIPS => JB_MIPS_SP,
        _ => JB_SP,
    };
    mem::r32(e, buf + 4 * w)
}

/// Puts the CPU into the state of the setjmp that filled `buf`, returning `val` (1 if 0) from it. False (and
/// nothing changed) if the buffer cannot be read.
pub fn restore(e: &mut Emu, buf: u32, val: u32) -> bool {
    let mut words = [0u32; 24];
    for (i, w) in words.iter_mut().enumerate() {
        *w = mem::r32(e, buf + 4 * i as u32);
    }
    if e.kernel.pending_fault.is_some() {
        return false;
    }
    let val = if val == 0 { 1 } else { val };
    let w = |i: u32| words[i as usize];
    match e.core.arch() {
        ARCH_X86 => {
            for (r, i) in [(X86_EBP, JB_X86_EBP), (X86_EBX, JB_X86_EBX), (X86_EDI, JB_X86_EDI), (X86_ESI, JB_X86_ESI)] {
                set_reg(e, r, w(i));
            }
            let fs = reg(e, X86_FS_BASE);
            mem::w32(e, fs, w(JB_X86_REGISTRATION));
            set_reg(e, X86_ESP, w(JB_X86_ESP));
            set_reg(e, X86_EAX, val);
            branch_exchange(e, w(JB_X86_EIP));
        }
        ARCH_MIPS => {
            for i in 0..8u32 {
                set_reg(e, MIPS_S0 + i as usize, w(JB_MIPS_S0 + i));
            }
            for (i, r) in [(JB_MIPS_S8, MIPS_S8), (JB_MIPS_GP, MIPS_GP), (JB_MIPS_SP, MIPS_SP), (JB_MIPS_RA, MIPS_RA)] {
                set_reg(e, r, w(i));
            }
            if e.kernel.layout.fp_hard {
                for i in 0..MIPS_SAVED_FPRS {
                    e.core.set_fpr(MIPS_F20 + i as usize, w(JB_MIPS_F20 + i) as u64);
                }
            }
            set_reg(e, MIPS_V0, val);
            branch_exchange(e, w(JB_MIPS_RA));
        }
        _ => {
            for i in 0..8 {
                set_reg(e, 4 + i, words[JB_R4 as usize + i]);
            }
            set_reg(e, ST_SP, w(JB_SP));
            set_reg(e, ST_LR, w(JB_LR));
            set_reg(e, 0, val);
            branch_exchange(e, w(JB_LR));
        }
    }
    true
}
