//! MIPS interpreter (ARCH_MIPS), little-endian user mode: the MIPS I-IV integer ISA with 64-bit GPRs (32-bit
//! operations sign-extend their results), the MIPS32 additions compilers emit (MUL, MADD/MSUB, CLZ/CLO, and the
//! Release 2 EXT/INS/SEB/SEH/WSBH/ROTR), the MIPS IV CP1 FPU and the MIPS16e ASE (with the MIPS16 64-bit
//! instructions).
//!
//! A branch or jump executes together with its delay slot as one step that counts as ONE instruction. The link
//! register is written before the delay slot runs (so the slot sees it, as on hardware) and is restored if the slot
//! exits, so an exit in the delay slot leaves PC on the branch and the branch without effect; the exit arguments
//! name the delay-slot instruction (its address for EXIT_UNDEF / EXIT_SWI / EXIT_BKPT / EXIT_ARITH). A branch in a
//! delay slot is UNPREDICTABLE on MIPS and exits with EXIT_UNDEF. A breakpoint on a delay-slot address is not seen.
//!
//! Context layout (save_context / restore_context), 128 words, 64-bit values as (low word, high word):
//! - words 0..58: GPRs r1..r25 then r28..r31 (r0 is always 0; k0/k1 = r26/r27 belong to the kernel, which
//!   clobbers them on every exception, so they are not part of a user context and restore leaves them alone);
//! - word 58: PC, bit 0 set = MIPS16e ISA mode;
//! - word 59: FCSR, with bit 18 (reserved in the FCSR, always 0 there) holding Status.FR;
//! - words 60..62: HI; words 62..64: LO;
//! - words 64..128: FPR 0..31.
//!
//! LL/SC: restore_context clears LLbit (a thread switch is an exception return), so a SC after a switch fails.

mod branch;
mod consts;
mod exec;
mod fpu;
mod fpu_arith;
mod fpu_ops;
mod mem;
mod mips16;
mod mips16_ext;
mod special;

use crate::abi::*;
use crate::cpu::{Core, Res, Stop};

pub struct MipsState {
    pub(crate) gpr: [u64; 32],
    /// Address of the next instruction (bit 0 always clear; the ISA mode is in m16).
    pub(crate) pc: u32,
    pub(crate) hi: u64,
    pub(crate) lo: u64,
    /// ISA mode: true = MIPS16e.
    pub(crate) m16: bool,
    /// CP1 registers as raw bits. With FR = 0 only the low 32 bits of each are used.
    pub(crate) fpr: [u64; 32],
    pub(crate) fcsr: u32,
    /// CP0 Status.FR: false = 32-bit FPRs with doubles in even/odd pairs, true = 64-bit FPRs.
    pub(crate) fr: bool,
    /// LLbit: set by LL/LLD; SC/SCD store only while it is set and always clear it.
    pub(crate) llbit: bool,
}

impl MipsState {
    pub fn new() -> MipsState {
        MipsState { gpr: [0; 32], pc: 0, hi: 0, lo: 0, m16: false, fpr: [0; 32], fcsr: 0, fr: false, llbit: false }
    }
}

impl Default for MipsState {
    fn default() -> Self {
        MipsState::new()
    }
}

// ───────────── context layout ─────────────
const CTX_PC: usize = 58;
const CTX_FCSR: usize = 59;
const CTX_HI: usize = 60;
const CTX_LO: usize = 62;
const CTX_FPR: usize = 64;
const CTX_PC_M16: u32 = 1;
const CTX_FCSR_FR: u32 = 1 << 18;
const K0: usize = 26;
const K1: usize = 27;

/// Context word of the low half of GPR i (i != 0, K0, K1).
#[inline]
fn ctx_gpr(i: usize) -> usize {
    if i < K0 { 2 * (i - 1) } else { 2 * (i - 3) }
}

#[inline]
fn put64(w: &mut [u32; CONTEXT_WORDS], at: usize, v: u64) {
    w[at] = v as u32;
    w[at + 1] = (v >> 32) as u32;
}

#[inline]
fn get64(w: &[u32; CONTEXT_WORDS], at: usize) -> u64 {
    w[at] as u64 | (w[at + 1] as u64) << 32
}

// ───────────── instruction fields ─────────────
#[inline(always)]
fn rs(i: u32) -> usize {
    ((i >> 21) & 31) as usize
}
#[inline(always)]
fn rt(i: u32) -> usize {
    ((i >> 16) & 31) as usize
}
#[inline(always)]
fn rd(i: u32) -> usize {
    ((i >> 11) & 31) as usize
}
#[inline(always)]
fn sa(i: u32) -> u32 {
    (i >> 6) & 31
}
/// The sign-extended 16-bit immediate.
#[inline(always)]
fn simm(i: u32) -> i64 {
    i as i16 as i64
}
/// A 32-bit result sign-extended into a 64-bit GPR.
#[inline(always)]
fn sx32(v: u32) -> u64 {
    v as i32 as i64 as u64
}
/// Target of a PC-relative branch at pc (relative to the delay slot).
#[inline(always)]
fn btarget(pc: u32, insn: u32) -> u32 {
    pc.wrapping_add(4).wrapping_add(((insn as i16 as i32) << 2) as u32)
}

impl Core {
    /// Runs up to `max` instructions (a branch with its delay slot counts as one); returns the number completed.
    pub(crate) fn run_mips(&mut self, max: u32) -> u32 {
        let bp = self.breakpoint;
        let mut done: u32 = 0;
        while done < max {
            let pc = self.mips.pc;
            if pc == bp && done != 0 {
                self.exit(EXIT_BREAKPOINT, pc, 0);
                break;
            }
            let r = if self.mips.m16 { self.step16(pc) } else { self.step32(pc) };
            if r.is_err() {
                // Exits leave PC on the instruction (for traps and fetch faults: on the target).
                self.mips.pc = pc;
                break;
            }
            done += 1;
        }
        done
    }

    #[inline(always)]
    fn step32(&mut self, pc: u32) -> Res {
        // fetch32 reads the aligned word but checks the page first, so a fetch from a trap page exits EXIT_TRAP even
        // at a misaligned address (Windows CE implicit kernel calls).
        let insn = self.fetch32(pc)?;
        if pc & 3 != 0 {
            return Err(self.misaligned(pc, FAULT_EXEC));
        }
        self.mips.pc = pc.wrapping_add(4);
        self.exec::<false>(insn, pc)
    }

    #[inline(always)]
    fn g(&self, r: usize) -> u64 {
        self.mips.gpr[r]
    }

    #[inline(always)]
    fn wr(&mut self, r: usize, v: u64) {
        self.mips.gpr[r] = v;
        self.mips.gpr[0] = 0;
    }

    #[cold]
    #[inline(never)]
    fn arith(&mut self, pc: u32, why: u32) -> Res {
        Err(self.exit(EXIT_ARITH, pc, why))
    }

    #[cold]
    #[inline(never)]
    fn misaligned(&mut self, addr: u32, flags: u32) -> Stop {
        self.exit(EXIT_ALIGN, addr, flags)
    }

    // ───────────── state access for cpu.rs ─────────────

    pub(crate) fn mips_reg(&self, i: usize) -> u32 {
        match i {
            0..=31 => self.mips.gpr[i] as u32,
            MIPS_PC => self.mips.pc,
            MIPS_HI => self.mips.hi as u32,
            MIPS_LO => self.mips.lo as u32,
            _ => 0,
        }
    }

    pub(crate) fn mips_set_reg(&mut self, i: usize, v: u32) {
        match i {
            1..=31 => self.mips.gpr[i] = sx32(v),
            MIPS_PC => self.mips.pc = v,
            MIPS_HI => self.mips.hi = sx32(v),
            MIPS_LO => self.mips.lo = sx32(v),
            _ => {}
        }
    }

    /// Like JR: bit 0 set selects MIPS16e and is cleared from PC.
    pub(crate) fn mips_branch_to(&mut self, addr: u32) {
        self.mips.m16 = addr & 1 != 0;
        self.mips.pc = addr & !1;
    }

    /// CP0 Status.FR: false (the reset default) = 32-bit FPRs, doubles in even/odd pairs; true = 64-bit FPRs.
    #[allow(dead_code)] // part of the core's interface for the HLE; the context's FR bit sets it too
    pub(crate) fn set_mips_fr(&mut self, fr: bool) {
        self.mips.fr = fr;
    }

    pub(crate) fn mips_save(&self, w: &mut [u32; CONTEXT_WORDS]) {
        let m = &self.mips;
        for i in (1..32).filter(|&i| i != K0 && i != K1) {
            put64(w, ctx_gpr(i), m.gpr[i]);
        }
        w[CTX_PC] = m.pc | if m.m16 { CTX_PC_M16 } else { 0 };
        w[CTX_FCSR] = (m.fcsr & FCSR_WRITABLE_CTX) | if m.fr { CTX_FCSR_FR } else { 0 };
        put64(w, CTX_HI, m.hi);
        put64(w, CTX_LO, m.lo);
        for i in 0..32 {
            put64(w, CTX_FPR + 2 * i, m.fpr[i]);
        }
    }

    pub(crate) fn mips_restore(&mut self, w: &[u32; CONTEXT_WORDS]) {
        let m = &mut self.mips;
        for i in (1..32).filter(|&i| i != K0 && i != K1) {
            m.gpr[i] = get64(w, ctx_gpr(i));
        }
        m.gpr[0] = 0;
        m.m16 = w[CTX_PC] & CTX_PC_M16 != 0;
        m.pc = w[CTX_PC] & !CTX_PC_M16;
        m.fr = w[CTX_FCSR] & CTX_FCSR_FR != 0;
        m.fcsr = w[CTX_FCSR] & FCSR_WRITABLE_CTX;
        m.hi = get64(w, CTX_HI);
        m.lo = get64(w, CTX_LO);
        for i in 0..32 {
            m.fpr[i] = get64(w, CTX_FPR + 2 * i);
        }
        m.llbit = false;
    }

    pub(crate) fn mips_fpr(&self, i: usize) -> u64 {
        if i < 32 { self.mips.fpr[i] } else { 0 }
    }

    pub(crate) fn mips_set_fpr(&mut self, i: usize, v: u64) {
        if i < 32 {
            self.mips.fpr[i] = v;
        }
    }
}

/// FCSR bits kept in a context (everything but the reserved bits 22..18).
const FCSR_WRITABLE_CTX: u32 = consts::FCSR_WRITABLE;
