//! x86 interpreter (ARCH_X86): IA-32 user mode (i486/Pentium integer ISA plus CMOV, CMPXCHG8B, CPUID, RDTSC and the
//! x87 FPU) in a flat 32-bit address space, as used by Windows CE x86 programs.
//!
//! Model:
//! - CS/DS/ES/SS are flat with base 0. FS and GS have a base address (X86_FS_BASE / X86_GS_BASE); the 0x64/0x65
//!   prefixes add it to a memory operand, the other segment overrides are no-ops. Loading a segment register, far
//!   transfers, IN/OUT, CLI/STI, HLT and other system instructions exit with EXIT_UNDEF.
//! - EIP is only written when an instruction completes. Every exit leaves EIP on the instruction (for a trap or a
//!   fault on the first instruction byte: on the target) and the instruction without architectural side effects:
//!   all memory operands, including both halves of a page-crossing access, are translated before anything is
//!   written. A REP string instruction that exits mid-way leaves ECX/ESI/EDI at an iteration boundary.
//! - REP and the budget: one step of a REP string instruction runs at most `string::REP_CHUNK` iterations and
//!   counts as one instruction; if iterations remain EIP stays on the instruction and the next step continues.
//! - EXIT_UNDEF args: (EIP, the first 4 bytes at EIP, prefixes included, little-endian; bytes that could not be
//!   fetched read as 0). The address-size prefix 0x67, the operand-size prefix on near branches and on ENTER, and
//!   16-bit FPU environment layouts are not supported and exit with EXIT_UNDEF too.
//! - An instruction that straddles into a page that is not executable (not present, or a trap page) exits with
//!   EXIT_FAULT (start of that page, FAULT_EXEC) with EIP on the instruction, but only if the bytes are needed.
//! - EFLAGS are computed lazily (see flags.rs). The x87 registers are kept as f64, so the FPU computes with double
//!   precision whatever the precision control says (see x87.rs).

mod alu;
mod exec;
mod exec_grp;
mod fetch;
mod flags;
mod mem;
mod misc;
mod ops0f;
mod string;
mod x87;
mod x87_conv;
mod x87_env;
mod x87_math;
mod x87_ops;
mod x87_round;

use crate::abi::*;
use crate::cpu::{Core, Res};
pub(crate) use flags::*;

/// Longest instruction the CPU accepts; a longer encoding (redundant prefixes) exits with EXIT_UNDEF.
pub(crate) const MAX_INSN_LEN: u32 = 15;

// Context layout (save_context / restore_context), in words.
/// Words 0..=7: EAX, ECX, EDX, EBX, ESP, EBP, ESI, EDI.
pub const CTX_GPR: usize = 0;
pub const CTX_EIP: usize = 8;
pub const CTX_EFLAGS: usize = 9;
pub const CTX_FS_BASE: usize = 10;
pub const CTX_GS_BASE: usize = 11;
/// x87 control word (low 16 bits).
pub const CTX_FCW: usize = 12;
/// x87 status word including TOP (low 16 bits).
pub const CTX_FSW: usize = 13;
/// x87 tag word, 2 bits per physical register as FNSTENV stores it (low 16 bits).
pub const CTX_FTW: usize = 14;
/// Last x87 instruction pointer, opcode (11 bits) and data pointer.
pub const CTX_FIP: usize = 15;
pub const CTX_FOP: usize = 16;
pub const CTX_FDP: usize = 17;
/// Words 18..=33: physical registers R0..R7 as f64 bit patterns, low word first.
pub const CTX_FPR: usize = 18;

pub struct X86State {
    /// EAX..EDI in encoding order.
    pub(crate) r: [u32; 8],
    /// Address of the next instruction.
    pub(crate) eip: u32,
    pub(crate) fs_base: u32,
    pub(crate) gs_base: u32,
    /// EFLAGS (lazy, see flags.rs).
    pub(crate) fl: u32,
    pub(crate) fop: u8,
    pub(crate) fmask: u32,
    pub(crate) fa: u32,
    pub(crate) fb: u32,
    pub(crate) fres: u32,
    // ── decode state of the instruction being executed ──
    /// Address of the instruction.
    pub(crate) cur: u32,
    /// Its bytes: into the code page, or into ibuf for an instruction near the end of a page.
    pub(crate) ib: *const u8,
    /// Bytes consumed so far; branches set it to target - cur.
    pub(crate) ipos: u32,
    /// Bytes available at ib.
    pub(crate) ilim: u32,
    pub(crate) ibuf: [u8; 16],
    /// Operand-size prefix seen.
    pub(crate) o16: bool,
    /// Base added to memory operands by a segment override (FS/GS), else 0.
    pub(crate) seg: u32,
    /// 0, or the REP prefix byte (0xF2 / 0xF3).
    pub(crate) rep: u8,
    /// Instructions completed in the current run (for RDTSC).
    pub(crate) done: u32,
    pub(crate) fpu: x87::X87,
}

impl X86State {
    pub fn new() -> X86State {
        X86State {
            r: [0; 8],
            eip: 0,
            fs_base: 0,
            gs_base: 0,
            fl: EFLAGS_INIT,
            fop: FOP_NONE,
            fmask: 0,
            fa: 0,
            fb: 0,
            fres: 0,
            cur: 0,
            ib: core::ptr::null(),
            ipos: 0,
            ilim: 0,
            ibuf: [0; 16],
            o16: false,
            seg: 0,
            rep: 0,
            done: 0,
            fpu: x87::X87::new(),
        }
    }
}

impl Default for X86State {
    fn default() -> Self {
        X86State::new()
    }
}

impl Core {
    /// Runs up to `max` instructions; returns the number completed. Exits through self.exit(..).
    pub(crate) fn run_x86(&mut self, max: u32) -> u32 {
        let bp = self.breakpoint;
        let mut done: u32 = 0;
        while done < max {
            let eip = self.x86.eip;
            if eip == bp && done != 0 {
                self.exit(EXIT_BREAKPOINT, eip, 0);
                break;
            }
            self.x86.done = done;
            // EIP is only written when an instruction completes, so an exit leaves it on the instruction.
            if self.x86_step(eip).is_err() {
                break;
            }
            done += 1;
        }
        done
    }

    #[inline(always)]
    fn x86_step(&mut self, eip: u32) -> Res {
        self.x_fetch_begin(eip)?;
        self.x86.o16 = false;
        self.x86.seg = 0;
        self.x86.rep = 0;
        let mut op = self.x_fb()?;
        loop {
            match op {
                0x66 => self.x86.o16 = true,
                0x67 => return self.x_undef(),
                0xF0 => {}
                0xF2 | 0xF3 => self.x86.rep = op as u8,
                0x26 | 0x2E | 0x36 | 0x3E => self.x86.seg = 0,
                0x64 => self.x86.seg = self.x86.fs_base,
                0x65 => self.x86.seg = self.x86.gs_base,
                _ => break,
            }
            op = self.x_fb()?;
        }
        self.x_exec(op)?;
        self.x86.eip = eip.wrapping_add(self.x86.ipos);
        Ok(())
    }

    pub(crate) fn x86_reg(&self, i: usize) -> u32 {
        match i {
            X86_EAX..=X86_EDI => self.x86.r[i],
            X86_EIP => self.x86.eip,
            X86_EFLAGS => self.x86.eflags(),
            X86_FS_BASE => self.x86.fs_base,
            X86_GS_BASE => self.x86.gs_base,
            _ => 0,
        }
    }

    pub(crate) fn x86_set_reg(&mut self, i: usize, v: u32) {
        match i {
            X86_EAX..=X86_EDI => self.x86.r[i] = v,
            X86_EIP => self.x86.eip = v,
            X86_EFLAGS => self.x86.load_eflags(v),
            X86_FS_BASE => self.x86.fs_base = v,
            X86_GS_BASE => self.x86.gs_base = v,
            _ => {}
        }
    }

    /// Context layout: see the CTX_* constants; unused words are 0.
    pub(crate) fn x86_save(&self, w: &mut [u32; CONTEXT_WORDS]) {
        let x = &self.x86;
        w[CTX_GPR..CTX_GPR + 8].copy_from_slice(&x.r);
        w[CTX_EIP] = x.eip;
        w[CTX_EFLAGS] = x.eflags();
        w[CTX_FS_BASE] = x.fs_base;
        w[CTX_GS_BASE] = x.gs_base;
        let f = &x.fpu;
        w[CTX_FCW] = f.cw as u32;
        w[CTX_FSW] = f.status() as u32;
        w[CTX_FTW] = f.tag_word() as u32;
        w[CTX_FIP] = f.fip;
        w[CTX_FOP] = f.fop as u32;
        w[CTX_FDP] = f.fdp;
        for (i, v) in f.st.iter().enumerate() {
            let b = v.to_bits();
            w[CTX_FPR + 2 * i] = b as u32;
            w[CTX_FPR + 2 * i + 1] = (b >> 32) as u32;
        }
    }

    pub(crate) fn x86_restore(&mut self, w: &[u32; CONTEXT_WORDS]) {
        let x = &mut self.x86;
        x.r.copy_from_slice(&w[CTX_GPR..CTX_GPR + 8]);
        x.eip = w[CTX_EIP];
        x.load_eflags(w[CTX_EFLAGS]);
        x.fs_base = w[CTX_FS_BASE];
        x.gs_base = w[CTX_GS_BASE];
        let f = &mut x.fpu;
        f.cw = w[CTX_FCW] as u16;
        f.set_status(w[CTX_FSW] as u16);
        f.set_tag_word(w[CTX_FTW] as u16);
        f.fip = w[CTX_FIP];
        f.fop = w[CTX_FOP] as u16 & x87::FOP_MASK;
        f.fdp = w[CTX_FDP];
        for i in 0..8 {
            let b = w[CTX_FPR + 2 * i] as u64 | (w[CTX_FPR + 2 * i + 1] as u64) << 32;
            f.st[i] = f64::from_bits(b);
        }
    }

    /// FLD of a value (stack overflow gives the masked response whatever the control word says).
    pub(crate) fn x87_push(&mut self, v: f64) {
        self.x86.fpu.push(v);
        self.x86.fpu.absorb();
    }

    /// FSTP to a double (an empty ST(0) gives the masked response, the default NaN).
    pub(crate) fn x87_pop(&mut self) -> f64 {
        let v = self.x86.fpu.get(0);
        self.x86.fpu.pop();
        self.x86.fpu.absorb();
        v
    }
}
