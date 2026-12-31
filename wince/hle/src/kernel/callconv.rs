//! Calling conventions of the Windows CE CPUs: where a trapped call's arguments are, where results go, how the HLE
//! returns to the caller and how it enters guest code (callbacks, thread starts, tail calls).
//!
//! - ARM: arguments in R0..R3, then [SP]; results in R0(/R1); return to LR (bit 0 = Thumb).
//! - MIPS (o32): arguments in $a0..$a3 with a 16-byte home area at [SP] that the caller reserves, then [SP+16];
//!   results in $v0(/$v1); return to $ra (bit 0 = MIPS16e). Images built for a hardware FPU pass a leading
//!   floating-point argument in $f12 (the next in $f14) and return one in $f0.
//! - x86: every function is cdecl on CE (the SDK headers define __stdcall as __cdecl): arguments on the stack above
//!   the return address, the caller pops them; results in EAX(/EDX), floating-point results in ST(0).

use super::constants::*;
use super::cpu;
use crate::emu::Emu;
use crate::mem;
use wince_core::abi::*;

fn arch(emu: &Emu) -> u32 {
    emu.core.arch()
}

/// Register index of the stack pointer.
fn sp_index(emu: &Emu) -> usize {
    match arch(emu) {
        ARCH_MIPS => MIPS_SP,
        ARCH_X86 => X86_ESP,
        _ => ST_SP,
    }
}

pub fn sp(emu: &Emu) -> u32 {
    cpu::reg(emu, sp_index(emu))
}

pub fn set_sp(emu: &mut Emu, v: u32) {
    let i = sp_index(emu);
    cpu::set_reg(emu, i, v);
}

/// Register index of the (first) result register: R0, $v0, EAX.
fn result_index(emu: &Emu) -> usize {
    if arch(emu) == ARCH_MIPS { MIPS_V0 } else { 0 }
}

/// The first result register (R0, $v0, EAX), e.g. what a guest function returned.
pub fn result(emu: &Emu) -> u32 {
    cpu::reg(emu, result_index(emu))
}

/// The first four argument words of a call that trapped into the HLE, and the address of the fifth.
pub fn call_args(emu: &mut Emu) -> ([u32; 4], u32) {
    let sp = sp(emu);
    match arch(emu) {
        ARCH_X86 => {
            // [ESP] is the return address. Words past the actual arguments may lie beyond the stack's top: read
            // them without faulting (a callee that takes fewer arguments never looks at them).
            let mut r = [0u32; 4];
            for (i, w) in r.iter_mut().enumerate() {
                *w = mem::try_r32(emu, sp.wrapping_add(4 + 4 * i as u32)).unwrap_or(0);
            }
            (r, sp.wrapping_add(20))
        }
        ARCH_MIPS => {
            let r = std::array::from_fn(|i| cpu::reg(emu, MIPS_A0 + i));
            (r, sp.wrapping_add(16))
        }
        _ => (std::array::from_fn(|i| cpu::reg(emu, i)), sp),
    }
}

/// The address the trapped call returns to.
pub fn return_address(emu: &mut Emu) -> u32 {
    match arch(emu) {
        ARCH_X86 => {
            let sp = sp(emu);
            mem::try_r32(emu, sp).unwrap_or(0)
        }
        ARCH_MIPS => cpu::reg(emu, MIPS_RA),
        _ => cpu::reg(emu, ST_LR),
    }
}

/// Changes where the trapped call returns to (ARM LR, MIPS $ra, x86 [ESP]).
pub fn set_return_address(emu: &mut Emu, ret: u32) {
    match arch(emu) {
        ARCH_X86 => {
            let sp = sp(emu);
            mem::w32(emu, sp, ret);
        }
        ARCH_MIPS => cpu::set_reg(emu, MIPS_RA, ret),
        _ => cpu::set_reg(emu, ST_LR, ret),
    }
}

/// The link register, if the CPU has one (for backtraces).
pub fn link_register(emu: &Emu) -> Option<u32> {
    match arch(emu) {
        ARCH_X86 => None,
        ARCH_MIPS => Some(cpu::reg(emu, MIPS_RA)),
        _ => Some(cpu::reg(emu, ST_LR)),
    }
}

fn set_results(emu: &mut Emu, vals: &[u32]) {
    let first = result_index(emu);
    let x86 = arch(emu) == ARCH_X86;
    for (i, v) in vals.iter().enumerate().take(2) {
        // EDX is register 2, $v1 is $v0 + 1, R1 is R0 + 1.
        let r = if x86 && i == 1 { X86_EDX } else { first + i };
        cpu::set_reg(emu, r, *v);
    }
}

/// Ends an HLE call: `vals` (at most two words) go into the result registers and the CPU returns to the caller.
pub fn finish_call(emu: &mut Emu, vals: &[u32]) {
    set_results(emu, vals);
    match arch(emu) {
        ARCH_X86 => {
            let sp = sp(emu);
            let ret = mem::r32(emu, sp);
            set_sp(emu, sp.wrapping_add(4));
            emu.core.branch_to(ret);
        }
        ARCH_MIPS => {
            let ra = cpu::reg(emu, MIPS_RA);
            emu.core.branch_to(ra);
        }
        _ => {
            let lr = cpu::reg(emu, ST_LR);
            cpu::set_pc_interwork(emu, lr);
        }
    }
}

/// Ends an HLE call with a floating-point result (`single` = float, else double).
pub fn finish_call_float(emu: &mut Emu, v: f64, single: bool) {
    let hard = emu.kernel.layout.fp_hard;
    match arch(emu) {
        ARCH_X86 => {
            emu.core.fpu_push(if single { v as f32 as f64 } else { v });
            finish_call(emu, &[]);
        }
        ARCH_MIPS if hard => {
            if single {
                emu.core.set_fpr(0, (v as f32).to_bits() as u64);
            } else {
                // FR = 0 keeps a double in the $f0/$f1 pair; FR = 1 in $f0 alone. Writing both serves either.
                let b = v.to_bits();
                emu.core.set_fpr(0, b);
                emu.core.set_fpr(1, b >> 32);
            }
            finish_call(emu, &[]);
        }
        _ if single => finish_call(emu, &[(v as f32).to_bits()]),
        _ => {
            let b = v.to_bits();
            finish_call(emu, &[b as u32, (b >> 32) as u32]);
        }
    }
}

/// Floating-point argument registers of a MIPS hardware-FPU image: a double in argument words 0-1 is in $f12, one
/// in words 2-3 in $f14 (only when the first argument was floating-point too, which the caller knows).
pub fn mips_fp_arg(emu: &Emu, word: usize, single: bool) -> Option<f64> {
    if arch(emu) != ARCH_MIPS || !emu.kernel.layout.fp_hard || !matches!(word, 0 | 2) {
        return None;
    }
    let r = 12 + word;
    let lo = emu.core.fpr(r);
    if single {
        return Some(f32::from_bits(lo as u32) as f64);
    }
    let hi = emu.core.fpr(r + 1) as u32 as u64;
    Some(f64::from_bits((lo & 0xFFFF_FFFF) | (hi << 32)))
}

/// Starts a call of guest code at `addr` with word arguments `args`, returning to `ret`, with its frame below `sp`.
/// Stack writes that fault leave `pending_fault` set for the caller to report.
pub fn enter(emu: &mut Emu, addr: u32, args: &[u32], ret: u32, sp: u32) {
    match arch(emu) {
        ARCH_X86 => {
            let base = sp.wrapping_sub(4 * args.len() as u32) & !15;
            for (i, a) in args.iter().enumerate() {
                mem::w32(emu, base + 4 * i as u32, *a);
            }
            let esp = base.wrapping_sub(4);
            mem::w32(emu, esp, ret);
            set_sp(emu, esp);
            emu.core.branch_to(addr);
        }
        ARCH_MIPS => {
            let extra = args.len().saturating_sub(4) as u32;
            let new_sp = sp.wrapping_sub(16 + 4 * extra) & !7;
            for (i, a) in args.iter().skip(4).enumerate() {
                mem::w32(emu, new_sp + 16 + 4 * i as u32, *a);
            }
            for i in 0..4 {
                cpu::set_reg(emu, MIPS_A0 + i, args.get(i).copied().unwrap_or(0));
            }
            set_sp(emu, new_sp);
            cpu::set_reg(emu, MIPS_RA, ret);
            cpu::set_reg(emu, MIPS_T9, addr);
            emu.core.branch_to(addr);
        }
        _ => {
            let extra = args.len().saturating_sub(4) as u32;
            let new_sp = sp.wrapping_sub(4 * extra) & !7;
            for (i, a) in args.iter().skip(4).enumerate() {
                mem::w32(emu, new_sp + 4 * i as u32, *a);
            }
            for i in 0..4 {
                cpu::set_reg(emu, i, args.get(i).copied().unwrap_or(0));
            }
            set_sp(emu, new_sp);
            cpu::set_reg(emu, ST_LR, ret);
            cpu::set_pc_interwork(emu, addr);
        }
    }
}

/// Ends the current API call by jumping to guest code at `addr` with four word arguments; the callee returns
/// straight to the API's caller with its result as the API's result. ARM and MIPS pass the arguments in registers
/// and leave the return address alone. On x86 the arguments must be pushed: they go below the API's frame with
/// TAILCALL_RETURN as the return address, followed by the API's own ESP (a fifth word the callee ignores), and
/// `tailcall_return` drops them.
pub fn tail_call(emu: &mut Emu, addr: u32, args: &[u32; 4]) {
    match arch(emu) {
        ARCH_X86 => {
            let sp = sp(emu);
            enter(emu, addr, &[args[0], args[1], args[2], args[3], sp], TAILCALL_RETURN, sp);
        }
        ARCH_MIPS => {
            for (i, a) in args.iter().enumerate() {
                cpu::set_reg(emu, MIPS_A0 + i, *a);
            }
            cpu::set_reg(emu, MIPS_T9, addr);
            emu.core.branch_to(addr);
        }
        _ => {
            for (i, a) in args.iter().enumerate() {
                cpu::set_reg(emu, i, *a);
            }
            cpu::set_pc_interwork(emu, addr);
        }
    }
}

/// x86: a tail-called function returned to TAILCALL_RETURN (its arguments are at [ESP], the API's ESP at
/// [ESP + 16]). Restores the API's frame and returns to its caller with the function's EAX/EDX.
pub fn tailcall_return(emu: &mut Emu) {
    let sp = sp(emu);
    let sp = mem::r32(emu, sp.wrapping_add(16));
    let ret = mem::r32(emu, sp);
    set_sp(emu, sp.wrapping_add(4));
    emu.core.branch_to(ret);
}

/// The register state a new thread starts with: `entry(args)` returning to THREAD_RETURN, its stack below `sp`, x86
/// FS at `fs_base`. Its stack is written now (x86 arguments and return address). The live registers are untouched.
pub fn thread_context(emu: &mut Emu, entry: u32, args: &[u32], sp: u32, fs_base: u32) -> [u32; CONTEXT_WORDS] {
    let live = emu.core.save_context();
    emu.core.reset_registers();
    enter(emu, entry, args, THREAD_RETURN, sp);
    if arch(emu) == ARCH_X86 {
        cpu::set_reg(emu, X86_FS_BASE, fs_base);
    }
    let ctx = emu.core.save_context();
    emu.core.restore_context(&live);
    ctx
}

const ARM_NAMES: [&str; 17] =
    ["r0", "r1", "r2", "r3", "r4", "r5", "r6", "r7", "r8", "r9", "r10", "r11", "r12", "sp", "lr", "pc", "cpsr"];
const MIPS_NAMES: [&str; 35] = [
    "zero", "at", "v0", "v1", "a0", "a1", "a2", "a3", "t0", "t1", "t2", "t3", "t4", "t5", "t6", "t7", "s0", "s1", "s2",
    "s3", "s4", "s5", "s6", "s7", "t8", "t9", "k0", "k1", "gp", "sp", "s8", "ra", "pc", "hi", "lo",
];
const X86_NAMES: [&str; 11] = ["eax", "ecx", "edx", "ebx", "esp", "ebp", "esi", "edi", "eip", "eflags", "fs"];

/// Names and values of the registers for a crash report.
pub fn crash_regs(emu: &Emu) -> (Vec<&'static str>, Vec<u32>) {
    match arch(emu) {
        ARCH_MIPS => (MIPS_NAMES.to_vec(), (0..MIPS_NAMES.len()).map(|i| cpu::reg(emu, i)).collect()),
        ARCH_X86 => (X86_NAMES.to_vec(), (0..X86_NAMES.len()).map(|i| cpu::reg(emu, i)).collect()),
        _ => {
            let mut v: Vec<u32> = (0..16).map(|i| cpu::reg(emu, i)).collect();
            v.push(cpu::cpsr(emu));
            (ARM_NAMES.to_vec(), v)
        }
    }
}
