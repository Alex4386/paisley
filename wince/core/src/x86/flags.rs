//! EFLAGS: bit constants, lazy evaluation and condition codes.
//!
//! The arithmetic flags are computed on demand from the last flag-setting operation: `fop` names its kind, `fa`/`fb`
//! are the operands, `fres` the result masked to the operand size `fmask`. `fl` holds every other EFLAGS bit, and
//! all of them when `fop` is FOP_NONE; for FOP_INC/FOP_DEC its CF bit is the preserved carry, for FOP_RES its
//! CF/AF/OF bits are the operation's (SF/ZF/PF follow the result).

use super::X86State;

pub const CF: u32 = 1 << 0;
/// Bit 1 always reads 1.
pub const EFLAGS_FIXED: u32 = 1 << 1;
pub const PF: u32 = 1 << 2;
pub const AF: u32 = 1 << 4;
pub const ZF: u32 = 1 << 6;
pub const SF: u32 = 1 << 7;
pub const IF: u32 = 1 << 9;
pub const DF: u32 = 1 << 10;
pub const OF: u32 = 1 << 11;
pub const AC: u32 = 1 << 18;
pub const ID: u32 = 1 << 21;
pub const OF_SHIFT: u32 = 11;
/// The six arithmetic status flags.
pub const ARITH: u32 = CF | PF | AF | ZF | SF | OF;
/// Flags a user-mode POPFD can change (IOPL = 0: IF and IOPL are kept; TF single-stepping is not modelled).
pub const EFLAGS_USER: u32 = ARITH | DF | AC | ID;
/// EFLAGS after reset as the core starts threads: IF set, bit 1 set.
pub const EFLAGS_INIT: u32 = IF | EFLAGS_FIXED;
/// Bits PUSHFD stores (VM and RF read as 0).
pub const EFLAGS_PUSH_MASK: u32 = 0x00FC_FFFF;
/// Bits that may be loaded through set_reg / restore_context (reserved bits 3, 5, 15 and 22..31 read 0).
pub const EFLAGS_DEFINED: u32 = 0x003F_7FD7;

/// Lazy flag kinds.
pub const FOP_NONE: u8 = 0;
/// a + b (+ carry): ADD, ADC, XADD.
pub const FOP_ADD: u8 = 1;
/// a - b (- borrow): SUB, SBB, CMP, NEG, CMPXCHG, CMPS, SCAS.
pub const FOP_SUB: u8 = 2;
/// AND, OR, XOR, TEST: CF = OF = AF = 0.
pub const FOP_LOGIC: u8 = 3;
/// a + 1 / a - 1 with CF preserved in fl.
pub const FOP_INC: u8 = 4;
pub const FOP_DEC: u8 = 5;
/// SF/ZF/PF from fres, CF/AF/OF from fl (shifts, multiplies, BCD adjustments).
pub const FOP_RES: u8 = 6;

/// PF for the low byte of r: set when it has an even number of 1 bits.
#[inline(always)]
pub fn parity(r: u32) -> bool {
    (r as u8).count_ones() & 1 == 0
}

/// Operand-size mask for an operand of sz bytes (1, 2 or 4).
#[inline(always)]
pub fn size_mask(sz: u32) -> u32 {
    u32::MAX >> (32 - 8 * sz)
}

/// Most significant bit of an operand of sz bytes.
#[inline(always)]
pub fn size_sign(sz: u32) -> u32 {
    1 << (8 * sz - 1)
}

impl X86State {
    #[inline(always)]
    fn sign(&self) -> u32 {
        (self.fmask >> 1) + 1
    }

    #[inline(always)]
    pub(crate) fn cf(&self) -> bool {
        let (a, b, r) = (self.fa, self.fb, self.fres);
        match self.fop {
            FOP_ADD => ((a & b) | ((a | b) & !r)) & self.sign() != 0,
            FOP_SUB => ((!a & b) | ((!a | b) & r)) & self.sign() != 0,
            FOP_LOGIC => false,
            _ => self.fl & CF != 0,
        }
    }

    #[inline(always)]
    pub(crate) fn zf(&self) -> bool {
        if self.fop == FOP_NONE { self.fl & ZF != 0 } else { self.fres == 0 }
    }

    #[inline(always)]
    pub(crate) fn sf(&self) -> bool {
        if self.fop == FOP_NONE { self.fl & SF != 0 } else { self.fres & self.sign() != 0 }
    }

    #[inline(always)]
    pub(crate) fn pf(&self) -> bool {
        if self.fop == FOP_NONE { self.fl & PF != 0 } else { parity(self.fres) }
    }

    #[inline(always)]
    pub(crate) fn af(&self) -> bool {
        match self.fop {
            FOP_ADD | FOP_SUB | FOP_INC | FOP_DEC => (self.fa ^ self.fb ^ self.fres) & 0x10 != 0,
            FOP_LOGIC => false,
            _ => self.fl & AF != 0,
        }
    }

    #[inline(always)]
    pub(crate) fn of(&self) -> bool {
        let (a, b, r) = (self.fa, self.fb, self.fres);
        match self.fop {
            FOP_ADD | FOP_INC => (a ^ r) & (b ^ r) & self.sign() != 0,
            FOP_SUB | FOP_DEC => (a ^ b) & (a ^ r) & self.sign() != 0,
            FOP_LOGIC => false,
            _ => self.fl & OF != 0,
        }
    }

    #[inline(always)]
    pub(crate) fn df(&self) -> bool {
        self.fl & DF != 0
    }

    /// EFLAGS with the arithmetic flags materialised.
    pub(crate) fn eflags(&self) -> u32 {
        if self.fop == FOP_NONE {
            return self.fl;
        }
        let mut f = self.fl & !ARITH;
        f |= self.cf() as u32;
        f |= (self.pf() as u32) << 2;
        f |= (self.af() as u32) << 4;
        f |= (self.zf() as u32) << 6;
        f |= (self.sf() as u32) << 7;
        f |= (self.of() as u32) << OF_SHIFT;
        f
    }

    /// Makes `fl` hold every flag (FOP_NONE).
    #[inline(always)]
    pub(crate) fn materialize(&mut self) {
        if self.fop != FOP_NONE {
            self.fl = self.eflags();
            self.fop = FOP_NONE;
        }
    }

    /// Loads EFLAGS from the host (set_reg, restore_context): reserved bits cleared, bit 1 set.
    pub(crate) fn load_eflags(&mut self, v: u32) {
        self.fl = (v & EFLAGS_DEFINED) | EFLAGS_FIXED;
        self.fop = FOP_NONE;
    }

    /// POPFD / SAHF style update: the bits in `mask` come from v, the others stay.
    pub(crate) fn write_flags(&mut self, v: u32, mask: u32) {
        self.materialize();
        self.fl = (self.fl & !mask) | (v & mask);
    }

    /// Sets the flags of an ADD/SUB/logic operation. a and b masked to the operand size, r unmasked.
    #[inline(always)]
    pub(crate) fn lazy(&mut self, op: u8, mask: u32, a: u32, b: u32, r: u32) {
        self.fop = op;
        self.fmask = mask;
        self.fa = a;
        self.fb = b;
        self.fres = r & mask;
    }

    /// INC / DEC: like ADD / SUB with 1, CF preserved.
    #[inline(always)]
    pub(crate) fn lazy_incdec(&mut self, dec: bool, mask: u32, a: u32, r: u32) {
        let c = self.cf();
        self.fl = (self.fl & !CF) | c as u32;
        self.lazy(if dec { FOP_DEC } else { FOP_INC }, mask, a, 1, r);
    }

    /// SF/ZF/PF from the result r, CF and OF given, AF cleared.
    #[inline(always)]
    pub(crate) fn lazy_res(&mut self, mask: u32, r: u32, cf: bool, of: bool) {
        self.fl = (self.fl & !(CF | AF | OF)) | cf as u32 | (of as u32) << OF_SHIFT;
        self.fop = FOP_RES;
        self.fmask = mask;
        self.fres = r & mask;
    }

    /// Sets CF only (BT*, CLC/STC/CMC).
    #[inline(always)]
    pub(crate) fn set_cf(&mut self, c: bool) {
        self.materialize();
        self.fl = (self.fl & !CF) | c as u32;
    }

    /// Sets CF and OF only (rotates).
    pub(crate) fn set_cf_of(&mut self, c: bool, o: bool) {
        self.materialize();
        self.fl = (self.fl & !(CF | OF)) | c as u32 | (o as u32) << OF_SHIFT;
    }

    /// Sets ZF only (BSF/BSR, CMPXCHG8B).
    pub(crate) fn set_zf(&mut self, z: bool) {
        self.materialize();
        self.fl = (self.fl & !ZF) | (z as u32) << 6;
    }

    /// Jcc/SETcc/CMOVcc condition 0..15 (O, NO, B, AE, E, NE, BE, A, S, NS, P, NP, L, GE, LE, G).
    #[inline(always)]
    pub(crate) fn cond(&self, cc: u32) -> bool {
        let r = match (cc >> 1) & 7 {
            0 => self.of(),
            1 => self.cf(),
            2 => self.zf(),
            3 => self.cf() || self.zf(),
            4 => self.sf(),
            5 => self.pf(),
            6 => self.sf() != self.of(),
            _ => self.zf() || self.sf() != self.of(),
        };
        r != (cc & 1 != 0)
    }
}
