//! CP1: FPR access under Status.FR, the COP1 dispatch, GPR <-> FPR and control register moves, condition codes,
//! the FCSR exception logic and COP1X (indexed loads/stores and the MADD family).

use super::consts::*;
use super::fpu_arith::{add, default_nan, mul, nan_result, round_to, to_f64};
use super::{rd, rs, rt, sa, sx32};
use crate::abi::*;
use crate::cpu::{Core, Res};

/// Sign bit of an S (in the low word) or D value.
#[inline(always)]
pub(super) fn sign_bit(dbl: bool) -> u64 {
    if dbl { 1 << 63 } else { 1 << 31 }
}

/// FCSR bit of condition code cc.
#[inline(always)]
fn fcc_bit(cc: u32) -> u32 {
    if cc == 0 { 1 << FCSR_FCC0 } else { 1 << (FCSR_FCC1 + cc - 1) }
}

/// All condition code bits of the FCSR.
const FCC_ALL: u32 = (1 << FCSR_FCC0) | (0x7f << FCSR_FCC1);

impl Core {
    // ───────────── registers ─────────────

    #[inline(always)]
    pub(super) fn read_s(&self, i: usize) -> u32 {
        self.mips.fpr[i] as u32
    }

    /// Writes a 32-bit value; with FR = 1 the upper half of the register is UNPREDICTABLE and is kept.
    #[inline(always)]
    pub(super) fn write_s(&mut self, i: usize, v: u32) {
        let r = &mut self.mips.fpr[i];
        *r = (*r & 0xffff_ffff_0000_0000) | v as u64;
    }

    /// A 64-bit value: with FR = 0 the even/odd pair (low word in the even register; an odd index uses its pair).
    #[inline(always)]
    pub(super) fn read_d(&self, i: usize) -> u64 {
        if self.mips.fr {
            self.mips.fpr[i]
        } else {
            let e = i & !1;
            (self.mips.fpr[e] as u32 as u64) | ((self.mips.fpr[e + 1] as u32 as u64) << 32)
        }
    }

    #[inline(always)]
    pub(super) fn write_d(&mut self, i: usize, v: u64) {
        if self.mips.fr {
            self.mips.fpr[i] = v;
        } else {
            let e = i & !1;
            self.write_s(e, v as u32);
            self.write_s(e + 1, (v >> 32) as u32);
        }
    }

    /// An S (low 32 bits) or D operand.
    #[inline(always)]
    pub(super) fn read_fmt(&self, i: usize, dbl: bool) -> u64 {
        if dbl { self.read_d(i) } else { self.read_s(i) as u64 }
    }

    #[inline(always)]
    pub(super) fn write_fmt(&mut self, i: usize, dbl: bool, v: u64) {
        if dbl { self.write_d(i, v) } else { self.write_s(i, v as u32) }
    }

    #[inline(always)]
    pub(super) fn fcc(&self, cc: u32) -> bool {
        self.mips.fcsr & fcc_bit(cc) != 0
    }

    #[inline(always)]
    pub(super) fn set_fcc(&mut self, cc: u32, v: bool) {
        if v {
            self.mips.fcsr |= fcc_bit(cc);
        } else {
            self.mips.fcsr &= !fcc_bit(cc);
        }
    }

    /// Records the IEEE exceptions (FP_*) of an arithmetic operation in the Cause field. If one of them is enabled
    /// (or it is E), exits with EXIT_ARITH (pc, ARITH_FLOAT) before the destination is written and without touching
    /// the Flags, as the hardware does; otherwise the Flags accumulate.
    #[inline(always)]
    pub(super) fn fp_cause(&mut self, pc: u32, cause: u32) -> Res {
        let fcsr = (self.mips.fcsr & !FCSR_CAUSE_MASK) | (cause << FCSR_CAUSE_SHIFT);
        let enabled = (fcsr >> FCSR_ENABLES_SHIFT) & FP_IEEE;
        if cause & (enabled | FP_E) != 0 {
            self.mips.fcsr = fcsr;
            return self.arith(pc, ARITH_FLOAT);
        }
        self.mips.fcsr = fcsr | ((cause & FP_IEEE) << FCSR_FLAGS_SHIFT);
        Ok(())
    }

    // ───────────── COP1 ─────────────

    #[inline(always)]
    pub(super) fn cop1<const SLOT: bool>(&mut self, insn: u32, pc: u32) -> Res {
        let rt = rt(insn);
        let fs = rd(insn);
        match rs(insn) as u32 {
            C1_MFC1 => self.wr(rt, sx32(self.read_s(fs))),
            C1_DMFC1 => self.wr(rt, self.read_d(fs)),
            C1_CFC1 => self.wr(rt, sx32(self.cfc1(fs))),
            C1_MFHC1 => self.wr(rt, sx32((self.read_d(fs) >> 32) as u32)),
            C1_MTC1 => self.write_s(fs, self.g(rt) as u32),
            C1_DMTC1 => self.write_d(fs, self.g(rt)),
            C1_CTC1 => self.ctc1(fs, self.g(rt) as u32),
            C1_MTHC1 => {
                let v = (self.read_d(fs) & 0xffff_ffff) | (self.g(rt) << 32);
                self.write_d(fs, v);
            }
            C1_BC => return self.bc1::<SLOT>(insn, pc),
            FMT_S => return self.fp_op(insn, pc, false),
            FMT_D => return self.fp_op(insn, pc, true),
            FMT_W => return self.fp_from_int(insn, pc, false),
            FMT_L => return self.fp_from_int(insn, pc, true),
            _ => return self.undef(pc, insn),
        }
        Ok(())
    }

    /// CFC1: FIR, FCCR, FEXR, FENR, FCSR; other registers read 0.
    fn cfc1(&self, fs: usize) -> u32 {
        let f = self.mips.fcsr;
        match fs {
            FCR_FIR => FIR_S | FIR_D | FIR_W | FIR_L | FIR_F64,
            FCR_FCCR => ((f >> (FCSR_FCC1 - 1)) & 0xfe) | ((f >> FCSR_FCC0) & 1),
            FCR_FEXR => f & FEXR_MASK,
            FCR_FENR => (f & (FENR_ENABLES | FCSR_RM)) | if f & FCSR_FS != 0 { FENR_FS } else { 0 },
            FCR_FCSR => f,
            _ => 0,
        }
    }

    /// CTC1 to FCCR, FEXR, FENR or FCSR; other registers ignore writes. (Setting a Cause bit together with its
    /// Enable does not raise an exception here.)
    fn ctc1(&mut self, fs: usize, v: u32) {
        let f = self.mips.fcsr;
        self.mips.fcsr = match fs {
            FCR_FCCR => (f & !FCC_ALL) | ((v & 1) << FCSR_FCC0) | ((v & 0xfe) << (FCSR_FCC1 - 1)),
            FCR_FEXR => (f & !FEXR_MASK) | (v & FEXR_MASK),
            FCR_FENR => {
                let fs_bit = if v & FENR_FS != 0 { FCSR_FS } else { 0 };
                (f & !(FENR_ENABLES | FCSR_FS | FCSR_RM)) | (v & (FENR_ENABLES | FCSR_RM)) | fs_bit
            }
            FCR_FCSR => v & FCSR_WRITABLE,
            _ => f,
        };
    }

    // ───────────── COP1X ─────────────

    pub(super) fn cop1x(&mut self, insn: u32, pc: u32) -> Res {
        let addr = (self.g(rs(insn)) as u32).wrapping_add(self.g(rt(insn)) as u32);
        let fd = sa(insn) as usize;
        let fs = rd(insn);
        match insn & 0x3f {
            X_LWXC1 => {
                let v = self.mload(addr, 4)?;
                self.write_s(fd, v as u32);
                Ok(())
            }
            X_LDXC1 => {
                let v = self.mload(addr, 8)?;
                self.write_d(fd, v);
                Ok(())
            }
            X_SWXC1 => self.mstore(addr, 4, self.read_s(fs) as u64),
            X_SDXC1 => self.mstore(addr, 8, self.read_d(fs)),
            X_PREFX => Ok(()),
            f if matches!(f >> 3, X_MADD..=X_NMSUB) && f & 7 <= X_FMT_D => self.fp_madd(insn, pc),
            _ => self.undef(pc, insn),
        }
    }

    /// MADD/MSUB/NMADD/NMSUB.fmt: fd = +-(fs * ft +- fr), the product rounded before the sum (MIPS IV, unfused).
    fn fp_madd(&mut self, insn: u32, pc: u32) -> Res {
        let op = (insn >> 3) & 7;
        let dbl = insn & 7 == X_FMT_D;
        let (fr, ft, fs, fd) = (rs(insn), rt(insn), rd(insn), sa(insn) as usize);
        let (bf, bs, bt) = (self.read_fmt(fr, dbl), self.read_fmt(fs, dbl), self.read_fmt(ft, dbl));
        let rm = self.mips.fcsr & FCSR_RM;
        let (c, x, y) = (to_f64(bf, dbl), to_f64(bs, dbl), to_f64(bt, dbl));
        let (bits, cause) = if c.is_nan() || x.is_nan() || y.is_nan() {
            nan_result(&[bf, bs, bt], dbl)
        } else {
            let (p, e) = mul(x, y);
            let (pb, c1) = if p.is_nan() { (default_nan(dbl), FP_V) } else { round_to(dbl, p, e, rm) };
            let negate_c = op == X_MSUB || op == X_NMSUB;
            let (s, e2) = add(to_f64(pb, dbl), if negate_c { -c } else { c });
            if c1 & FP_V != 0 || s.is_nan() {
                (default_nan(dbl), c1 | FP_V)
            } else {
                let (sb, c2) = round_to(dbl, s, e2, rm);
                let negate = op == X_NMADD || op == X_NMSUB;
                (if negate { sb ^ sign_bit(dbl) } else { sb }, c1 | c2)
            }
        };
        self.fp_cause(pc, cause)?;
        self.write_fmt(fd, dbl, bits);
        Ok(())
    }
}
