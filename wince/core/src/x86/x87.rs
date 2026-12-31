//! x87 FPU state: the register stack, control/status/tag words and exception reporting.
//!
//! The eight 80-bit registers are kept as f64: values carry double precision and range whatever the precision
//! control says, and arithmetic rounds to nearest (the rounding control is honoured by FRNDINT, FIST(P) and FBSTP).
//! m80 loads round to double; m80 stores are exact.
//!
//! Exceptions: IE (stack faults with SF, invalid operands and operations), ZE and OE are detected; DE, UE and PE
//! are never reported. A masked exception sets its status flag and produces the masked response (QNaN indefinite,
//! integer indefinite, infinity). An unmasked one sets its flag plus ES and B, leaves the destination and the stack
//! unchanged and exits with EXIT_ARITH (EIP, ARITH_FLOAT) on the faulting instruction (a precise model of the
//! deferred #MF).

use crate::abi::*;
use crate::cpu::{Core, Res};

// Status word.
pub const FSW_IE: u16 = 1 << 0;
pub const FSW_DE: u16 = 1 << 1;
pub const FSW_ZE: u16 = 1 << 2;
pub const FSW_OE: u16 = 1 << 3;
pub const FSW_UE: u16 = 1 << 4;
pub const FSW_PE: u16 = 1 << 5;
/// Stack fault (with IE; C1 tells overflow from underflow).
pub const FSW_SF: u16 = 1 << 6;
/// Error summary.
pub const FSW_ES: u16 = 1 << 7;
pub const FSW_C0: u16 = 1 << 8;
pub const FSW_C1: u16 = 1 << 9;
pub const FSW_C2: u16 = 1 << 10;
pub const FSW_TOP_SHIFT: u32 = 11;
pub const FSW_TOP_MASK: u16 = 7 << 11;
pub const FSW_C3: u16 = 1 << 14;
pub const FSW_B: u16 = 1 << 15;
/// The six exception flags (also the six mask bits of the control word).
pub const FSW_EXC: u16 = FSW_IE | FSW_DE | FSW_ZE | FSW_OE | FSW_UE | FSW_PE;
pub const FSW_CC: u16 = FSW_C0 | FSW_C1 | FSW_C2 | FSW_C3;

// Control word.
/// After FNINIT: all exceptions masked, 64-bit precision, round to nearest.
pub const FCW_INIT: u16 = 0x037F;
pub const FCW_RC_SHIFT: u32 = 10;
pub const RC_NEAREST: u16 = 0;
pub const RC_DOWN: u16 = 1;
pub const RC_UP: u16 = 2;
pub const RC_ZERO: u16 = 3;

// Tag word values (2 bits per physical register).
pub const TAG_VALID: u16 = 0;
pub const TAG_ZERO: u16 = 1;
pub const TAG_SPECIAL: u16 = 2;
pub const TAG_EMPTY: u16 = 3;

/// The last-instruction opcode keeps 11 bits.
pub const FOP_MASK: u16 = 0x7FF;
/// QNaN floating-point indefinite (the default NaN of invalid operations).
pub const NAN_INDEF: u64 = 0xFFF8_0000_0000_0000;
/// The quiet bit of an f64 NaN.
pub const F64_QUIET: u64 = 1 << 51;

pub fn nan_indef() -> f64 {
    f64::from_bits(NAN_INDEF)
}

pub fn is_snan(v: f64) -> bool {
    v.is_nan() && v.to_bits() & F64_QUIET == 0
}

pub struct X87 {
    /// Physical registers R0..R7.
    pub st: [f64; 8],
    pub top: u32,
    /// Bit i set: physical register i is empty.
    pub empty: u8,
    pub cw: u16,
    /// Status word without TOP (kept in `top`).
    pub sw: u16,
    pub fip: u32,
    pub fdp: u32,
    pub fop: u16,
    /// Exceptions raised so far by the current instruction.
    pub ex: u16,
}

impl X87 {
    pub fn new() -> X87 {
        let mut f = X87 { st: [0.0; 8], top: 0, empty: 0xFF, cw: 0, sw: 0, fip: 0, fdp: 0, fop: 0, ex: 0 };
        f.init();
        f
    }

    /// FNINIT.
    pub fn init(&mut self) {
        self.cw = FCW_INIT;
        self.sw = 0;
        self.top = 0;
        self.empty = 0xFF;
        self.fip = 0;
        self.fdp = 0;
        self.fop = 0;
        self.ex = 0;
    }

    #[inline(always)]
    pub fn phys(&self, i: u32) -> usize {
        ((self.top + i) & 7) as usize
    }

    #[inline(always)]
    pub fn is_empty(&self, i: u32) -> bool {
        self.empty & (1 << self.phys(i)) != 0
    }

    /// ST(i); an empty register is a stack underflow (IE, SF, C1 = 0) and reads as the default NaN.
    #[inline(always)]
    pub fn get(&mut self, i: u32) -> f64 {
        if self.is_empty(i) {
            self.ex |= FSW_IE | FSW_SF;
            self.sw &= !FSW_C1;
            return nan_indef();
        }
        self.st[self.phys(i)]
    }

    /// ST(i) = v (marks it in use).
    #[inline(always)]
    pub fn set(&mut self, i: u32, v: f64) {
        let p = self.phys(i);
        self.st[p] = v;
        self.empty &= !(1 << p);
    }

    /// Records a stack overflow (IE, SF, C1 = 1) if a push would overwrite a register in use.
    #[inline(always)]
    pub fn push_check(&mut self) -> bool {
        let full = self.empty & (1 << self.phys(7)) == 0;
        if full {
            self.ex |= FSW_IE | FSW_SF;
            self.sw |= FSW_C1;
        }
        full
    }

    /// Pushes v (on overflow the masked response: the default NaN).
    #[inline(always)]
    pub fn push(&mut self, v: f64) {
        let v = if self.push_check() { nan_indef() } else { v };
        self.top = (self.top + 7) & 7;
        self.set(0, v);
    }

    /// Pops ST(0) (marks it empty).
    #[inline(always)]
    pub fn pop(&mut self) {
        self.empty |= 1 << self.phys(0);
        self.top = (self.top + 1) & 7;
    }

    /// Applies the pending exceptions as masked (host-side pushes and pops, which cannot exit).
    pub fn absorb(&mut self) {
        self.sw |= self.ex;
        self.ex = 0;
    }

    pub fn status(&self) -> u16 {
        (self.sw & !FSW_TOP_MASK) | ((self.top as u16) << FSW_TOP_SHIFT)
    }

    pub fn set_status(&mut self, v: u16) {
        self.sw = v & !FSW_TOP_MASK;
        self.top = ((v & FSW_TOP_MASK) >> FSW_TOP_SHIFT) as u32;
    }

    /// Sets C3, C2, C1, C0 (the others unchanged).
    pub fn set_cc(&mut self, c3: bool, c2: bool, c1: bool, c0: bool) {
        self.sw = (self.sw & !FSW_CC)
            | if c3 { FSW_C3 } else { 0 }
            | if c2 { FSW_C2 } else { 0 }
            | if c1 { FSW_C1 } else { 0 }
            | if c0 { FSW_C0 } else { 0 };
    }

    pub fn rc(&self) -> u16 {
        (self.cw >> FCW_RC_SHIFT) & 3
    }

    /// Tag of physical register p as FNSTENV reports it.
    pub fn tag(&self, p: usize) -> u16 {
        if self.empty & (1 << p) != 0 {
            return TAG_EMPTY;
        }
        let v = self.st[p];
        if v == 0.0 {
            TAG_ZERO
        } else if v.is_finite() {
            TAG_VALID
        } else {
            TAG_SPECIAL
        }
    }

    pub fn tag_word(&self) -> u16 {
        (0..8).fold(0, |w, p| w | self.tag(p) << (2 * p))
    }

    /// Loads the tag word: only "empty" versus "in use" is kept (the other tags follow the contents).
    pub fn set_tag_word(&mut self, w: u16) {
        self.empty = (0..8).fold(0, |e, p| if (w >> (2 * p)) & 3 == TAG_EMPTY { e | 1 << p } else { e });
    }
}

impl Default for X87 {
    fn default() -> Self {
        X87::new()
    }
}

/// x rounded to an integer by the rounding control rc.
pub fn round_rc(x: f64, rc: u16) -> f64 {
    match rc {
        RC_NEAREST => x.round_ties_even(),
        RC_DOWN => x.floor(),
        RC_UP => x.ceil(),
        RC_ZERO..=u16::MAX => x.trunc(),
    }
}

impl Core {
    /// Reports the exceptions raised so far by the current FPU instruction: masked ones only set their flags, an
    /// unmasked one also sets ES and B and exits (EXIT_ARITH, ARITH_FLOAT) before the result is stored.
    #[inline(always)]
    pub(crate) fn x_fcheck(&mut self) -> Res {
        let f = &mut self.x86.fpu;
        let ex = f.ex;
        if ex == 0 {
            return Ok(());
        }
        f.ex = 0;
        f.sw |= ex;
        if ex & !f.cw & FSW_EXC != 0 {
            f.sw |= FSW_ES | FSW_B;
            return Err(self.exit(EXIT_ARITH, self.x86.cur, ARITH_FLOAT));
        }
        Ok(())
    }

    /// Raises exception flags for the current instruction (checked by fcheck).
    #[inline(always)]
    pub(crate) fn x_fraise(&mut self, ex: u16) {
        self.x86.fpu.ex |= ex;
    }
}
