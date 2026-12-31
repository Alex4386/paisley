//! CP1 operations on S and D (arithmetic, conversions, compares, conditional moves) and conversions from W and L.

use super::consts::*;
use super::fpu::sign_bit;
use super::fpu_arith::{add, default_nan, div, from_int, is_snan, mul, nan_result, round_to, sqrt, to_f64, to_int};
use super::{rd, rt, sa};
use crate::cpu::{Core, Res};

/// ROUND/TRUNC/CEIL/FLOOR: the low two function bits are the rounding mode they use (RN, RZ, RP, RM).
const FIXED_MODE: u32 = 0x3;

/// A two-operand operation (ADD, SUB, MUL, DIV) on S/D bits: result bits and IEEE exceptions.
fn arith2(funct: u32, a: u64, b: u64, dbl: bool, rm: u32) -> (u64, u32) {
    let (x, y) = (to_f64(a, dbl), to_f64(b, dbl));
    if x.is_nan() || y.is_nan() {
        return nan_result(&[a, b], dbl);
    }
    let (r, e) = match funct {
        F_ADD => add(x, y),
        F_SUB => add(x, -y),
        F_MUL => mul(x, y),
        _ => {
            if y == 0.0 {
                if x == 0.0 {
                    return (default_nan(dbl), FP_V);
                }
                let (bits, _) = round_to(dbl, x / y, 0, rm);
                return (bits, FP_Z);
            }
            div(x, y)
        }
    };
    if r.is_nan() {
        return (default_nan(dbl), FP_V);
    }
    round_to(dbl, r, e, rm)
}

/// SQRT, RECIP, RSQRT on S/D bits.
fn arith1(funct: u32, a: u64, dbl: bool, rm: u32) -> (u64, u32) {
    let x = to_f64(a, dbl);
    if x.is_nan() {
        return nan_result(&[a], dbl);
    }
    if funct != F_RECIP && x < 0.0 {
        return (default_nan(dbl), FP_V);
    }
    if funct != F_SQRT && x == 0.0 {
        // 1 / +-0 (RSQRT(-0) = 1 / -0): an exact infinity and Divide by zero.
        let (bits, _) = round_to(dbl, 1.0 / x, 0, rm);
        return (bits, FP_Z);
    }
    match funct {
        F_SQRT => {
            let (r, e) = sqrt(x);
            round_to(dbl, r, e, rm)
        }
        F_RECIP => {
            let (r, e) = div(1.0, x);
            round_to(dbl, r, e, rm)
        }
        _ => {
            let (r, e) = sqrt(x);
            let (sb, c1) = round_to(dbl, r, e, rm);
            let (q, e2) = div(1.0, to_f64(sb, dbl));
            let (qb, c2) = round_to(dbl, q, e2, rm);
            (qb, c1 | c2)
        }
    }
}

impl Core {
    /// COP1 with fmt = S (dbl = false) or D.
    pub(super) fn fp_op(&mut self, insn: u32, pc: u32, dbl: bool) -> Res {
        let (ft, fs, fd) = (rt(insn), rd(insn), sa(insn) as usize);
        let rm = self.mips.fcsr & FCSR_RM;
        let funct = insn & 0x3f;
        // (result bits, IEEE exceptions, destination is 64-bit (D or L) rather than 32-bit (S or W))
        let (bits, cause, dst64) = match funct {
            F_ADD | F_SUB | F_MUL | F_DIV => {
                let (b, c) = arith2(funct, self.read_fmt(fs, dbl), self.read_fmt(ft, dbl), dbl, rm);
                (b, c, dbl)
            }
            F_SQRT | F_RECIP | F_RSQRT => {
                let (b, c) = arith1(funct, self.read_fmt(fs, dbl), dbl, rm);
                (b, c, dbl)
            }
            F_ABS | F_NEG => {
                let a = self.read_fmt(fs, dbl);
                if is_snan(a, dbl) {
                    (default_nan(dbl), FP_V, dbl)
                } else if funct == F_ABS {
                    (a & !sign_bit(dbl), 0, dbl)
                } else {
                    (a ^ sign_bit(dbl), 0, dbl)
                }
            }
            F_MOV => {
                self.write_fmt(fd, dbl, self.read_fmt(fs, dbl));
                return Ok(());
            }
            F_MOVCF | F_MOVZ | F_MOVN => {
                let take = match funct {
                    F_MOVCF => self.fcc((insn >> MOVCF_CC_SHIFT) & 7) == (insn & MOVCF_TF != 0),
                    F_MOVZ => self.g(ft) == 0,
                    _ => self.g(ft) != 0,
                };
                if take {
                    self.write_fmt(fd, dbl, self.read_fmt(fs, dbl));
                }
                return Ok(());
            }
            F_ROUND_L..=F_FLOOR_W | F_CVT_W | F_CVT_L => {
                let mode = if funct >= F_CVT_W { rm } else { funct & FIXED_MODE };
                let long = funct == F_CVT_L || funct < F_ROUND_W;
                let (b, c) = to_int(to_f64(self.read_fmt(fs, dbl), dbl), mode, long);
                (b, c, long)
            }
            F_CVT_S | F_CVT_D => {
                let to_dbl = funct == F_CVT_D;
                if to_dbl == dbl {
                    return self.undef(pc, insn);
                }
                let a = self.read_fmt(fs, dbl);
                let x = to_f64(a, dbl);
                let (b, c) = if x.is_nan() {
                    (default_nan(to_dbl), if is_snan(a, dbl) { FP_V } else { 0 })
                } else {
                    round_to(to_dbl, x, 0, rm)
                };
                (b, c, to_dbl)
            }
            F_C_FIRST..=F_C_LAST => return self.fp_compare(insn, pc, dbl),
            _ => return self.undef(pc, insn),
        };
        self.fp_cause(pc, cause)?;
        self.write_fmt(fd, dst64, bits);
        Ok(())
    }

    /// C.cond.fmt: sets condition code cc. Unordered operands signal Invalid for the signaling conditions and for
    /// signaling NaNs.
    fn fp_compare(&mut self, insn: u32, pc: u32, dbl: bool) -> Res {
        let (a, b) = (self.read_fmt(rd(insn), dbl), self.read_fmt(rt(insn), dbl));
        let (x, y) = (to_f64(a, dbl), to_f64(b, dbl));
        let cond = insn & 0xf;
        let un = x.is_nan() || y.is_nan();
        let r = (cond & COND_LT != 0 && x < y) || (cond & COND_EQ != 0 && x == y) || (cond & COND_UN != 0 && un);
        let signal = un && (cond & COND_SIGNAL != 0 || is_snan(a, dbl) || is_snan(b, dbl));
        self.fp_cause(pc, if signal { FP_V } else { 0 })?;
        self.set_fcc((insn >> C_CC_SHIFT) & 7, r);
        Ok(())
    }

    /// COP1 with fmt = W or L: CVT.S and CVT.D.
    pub(super) fn fp_from_int(&mut self, insn: u32, pc: u32, long: bool) -> Res {
        let (fs, fd) = (rd(insn), sa(insn) as usize);
        let v = if long { self.read_d(fs) as i64 } else { self.read_s(fs) as i32 as i64 };
        let rm = self.mips.fcsr & FCSR_RM;
        let to_dbl = match insn & 0x3f {
            F_CVT_S => false,
            F_CVT_D => true,
            _ => return self.undef(pc, insn),
        };
        let (bits, cause) = from_int(v, to_dbl, rm);
        self.fp_cause(pc, cause)?;
        self.write_fmt(fd, to_dbl, bits);
        Ok(())
    }
}
