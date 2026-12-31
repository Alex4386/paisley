//! x87 arithmetic, comparisons and the D9 E0..FF operations (constants, transcendentals, FPREM, FXTRACT, ...).

use super::flags::*;
use super::x87::*;
use super::x87_conv::ldexp;
use super::x87_round as round;
use crate::cpu::{Core, Res};
use std::f64::consts;

// Arithmetic operation numbers as in the ModRM reg field of D8 / DC m64 / DA / DE m16.
pub const FA_ADD: u32 = 0;
pub const FA_MUL: u32 = 1;
pub const FA_COM: u32 = 2;
pub const FA_COMP: u32 = 3;
pub const FA_SUB: u32 = 4;
pub const FA_SUBR: u32 = 5;
pub const FA_DIV: u32 = 6;
pub const FA_DIVR: u32 = 7;

/// FSIN/FCOS/FSINCOS/FPTAN accept |x| < 2^63; beyond, they set C2 and change nothing.
const TRIG_LIMIT: f64 = 9.223_372_036_854_775_808e18;
/// FSCALE scale factors beyond this saturate (the result is 0 or infinity either way).
const SCALE_LIMIT: f64 = 100_000.0;

/// A comparison result as (C3, C2, C0): greater (0,0,0), less (0,0,1), equal (1,0,0), unordered (1,1,1).
pub type Cmp = (bool, bool, bool);

fn quiet(v: f64) -> f64 {
    f64::from_bits(v.to_bits() | F64_QUIET)
}

/// The NaN an operation with NaN operands returns: the one with the larger significand, quieted.
fn nan_of(x: f64, y: f64) -> f64 {
    match (x.is_nan(), y.is_nan()) {
        (true, true) => {
            let m = |v: f64| v.to_bits() & ((1 << 52) - 1);
            quiet(if m(x) >= m(y) { x } else { y })
        }
        (true, false) => quiet(x),
        _ => quiet(y),
    }
}

impl Core {
    /// a OP b for FADD..FDIVR (a = destination, b = source; SUBR/DIVR reverse the operands) with IE/ZE/OE.
    pub(crate) fn x_farith(&mut self, op: u32, a: f64, b: f64) -> f64 {
        let (x, y) = if op == FA_SUBR || op == FA_DIVR { (b, a) } else { (a, b) };
        if x.is_nan() || y.is_nan() {
            if is_snan(x) || is_snan(y) {
                self.x_fraise(FSW_IE);
            }
            return nan_of(x, y);
        }
        let div = op == FA_DIV || op == FA_DIVR;
        let rc = self.x86.fpu.rc();
        let (r, up) = match op {
            FA_ADD => round::add(x, y, rc),
            FA_MUL => round::mul(x, y, rc),
            FA_SUB | FA_SUBR => round::add(x, -y, rc),
            _ => round::div(x, y, rc),
        };
        self.x_round_up(up);
        if r.is_nan() {
            self.x_fraise(FSW_IE);
            return nan_indef();
        }
        if div && y == 0.0 && x.is_finite() {
            self.x_fraise(FSW_ZE);
        } else if r.is_infinite() && x.is_finite() && y.is_finite() {
            self.x_fraise(FSW_OE);
        }
        r
    }

    /// Records in C1 that an inexact result was rounded up (away from zero).
    #[inline(always)]
    pub(crate) fn x_round_up(&mut self, up: bool) {
        if up {
            self.x86.fpu.sw |= FSW_C1;
        }
    }

    /// Compares a with b; NaNs raise IE unless `unordered_ok` (FUCOM*), where only signalling NaNs do.
    pub(crate) fn x_fcompare(&mut self, a: f64, b: f64, unordered_ok: bool) -> Cmp {
        if a.is_nan() || b.is_nan() {
            if !unordered_ok || is_snan(a) || is_snan(b) {
                self.x_fraise(FSW_IE);
            }
            return (true, true, true);
        }
        if a > b {
            (false, false, false)
        } else if a < b {
            (false, false, true)
        } else {
            (true, false, false)
        }
    }

    /// FCOM-style result into C3/C2/C0 (C1 = 0).
    pub(crate) fn x_fcc(&mut self, c: Cmp) {
        self.x86.fpu.set_cc(c.0, c.1, false, c.2);
    }

    /// FCOMI-style result into ZF/PF/CF (OF, SF, AF cleared).
    pub(crate) fn x_fcc_eflags(&mut self, c: Cmp) {
        let v = (c.0 as u32) << 6 | (c.1 as u32) << 2 | c.2 as u32;
        self.x86.write_flags(v, ZF | PF | CF | OF | SF | AF);
    }

    /// D9 E0..FF.
    pub(crate) fn x_fmisc(&mut self, m: u32) -> Res {
        let f = &mut self.x86.fpu;
        match m {
            0xE0 | 0xE1 => {
                let a = f.get(0);
                self.x_fcheck()?;
                let r = if m == 0xE0 { -a } else { a.abs() };
                self.x86.fpu.set(0, r);
                self.x86.fpu.sw &= !FSW_C1;
            }
            0xE4 => {
                let a = f.get(0);
                let c = self.x_fcompare(a, 0.0, false);
                self.x_fcheck()?;
                self.x_fcc(c);
            }
            0xE5 => self.x_fxam(),
            0xE8..=0xEE => {
                let v = match m {
                    0xE8 => 1.0,
                    0xE9 => consts::LOG2_10,
                    0xEA => consts::LOG2_E,
                    0xEB => consts::PI,
                    0xEC => consts::LOG10_2,
                    0xED => consts::LN_2,
                    _ => 0.0,
                };
                f.push_check();
                self.x_fcheck()?;
                self.x86.fpu.push(v);
            }
            0xF0 | 0xFA | 0xFC => {
                // F2XM1, FSQRT, FRNDINT
                let a = f.get(0);
                let rc = f.rc();
                let r = if a.is_nan() {
                    if is_snan(a) {
                        self.x_fraise(FSW_IE);
                    }
                    quiet(a)
                } else {
                    match m {
                        0xF0 => (a * consts::LN_2).exp_m1(),
                        0xFA if a < 0.0 => {
                            self.x_fraise(FSW_IE);
                            nan_indef()
                        }
                        0xFA => {
                            let (r, up) = round::sqrt(a, rc);
                            self.x_round_up(up);
                            r
                        }
                        _ => {
                            let r = round_rc(a, rc);
                            self.x_round_up(r.abs() > a.abs());
                            r
                        }
                    }
                };
                self.x_fcheck()?;
                self.x86.fpu.set(0, r);
            }
            0xF1 | 0xF3 | 0xF9 | 0xFD => self.x_fbinary(m)?,
            0xF2 | 0xFB | 0xFE | 0xFF => self.x_ftrig(m)?,
            0xF4 => self.x_fxtract()?,
            0xF5 | 0xF8 => self.x_fprem(m == 0xF5)?,
            0xF6 => {
                f.top = (f.top + 7) & 7;
                f.sw &= !FSW_C1;
            }
            0xF7 => {
                f.top = (f.top + 1) & 7;
                f.sw &= !FSW_C1;
            }
            _ => return self.x_undef(),
        }
        Ok(())
    }

    /// FXAM: classify ST(0) into C3/C2/C0, C1 = sign.
    fn x_fxam(&mut self) {
        let f = &mut self.x86.fpu;
        let v = f.st[f.phys(0)];
        let neg = v.is_sign_negative();
        let (c3, c2, c0) = if f.is_empty(0) {
            (true, false, true)
        } else if v.is_nan() {
            (false, false, true)
        } else if v.is_infinite() {
            (false, true, true)
        } else if v == 0.0 {
            (true, false, false)
        } else {
            // f64 subnormals are normal numbers in the 80-bit format.
            (false, true, false)
        };
        f.set_cc(c3, c2, neg, c0);
    }

    /// FYL2X, FPATAN, FYL2XP1 (ST(1) = f(ST(1), ST(0)), pop) and FSCALE (ST(0) = ST(0) * 2^trunc(ST(1))).
    fn x_fbinary(&mut self, m: u32) -> Res {
        let a = self.x86.fpu.get(0);
        let b = self.x86.fpu.get(1);
        let r = if a.is_nan() || b.is_nan() {
            if is_snan(a) || is_snan(b) {
                self.x_fraise(FSW_IE);
            }
            nan_of(a, b)
        } else {
            let r = match m {
                0xF1 => {
                    if a == 0.0 && b.is_finite() && b != 0.0 {
                        self.x_fraise(FSW_ZE);
                    }
                    if a < 0.0 { f64::NAN } else { b * a.log2() }
                }
                0xF3 => b.atan2(a),
                0xF9 => b * a.ln_1p() * consts::LOG2_E,
                _ => fscale(a, b),
            };
            if r.is_nan() {
                self.x_fraise(FSW_IE);
                nan_indef()
            } else {
                if r.is_infinite() && a.is_finite() && b.is_finite() && m != 0xF1 {
                    self.x_fraise(FSW_OE);
                }
                r
            }
        };
        self.x_fcheck()?;
        let f = &mut self.x86.fpu;
        if m == 0xFD {
            f.set(0, r);
        } else {
            f.set(1, r);
            f.pop();
        }
        Ok(())
    }

    /// FPTAN, FSINCOS, FSIN, FCOS.
    fn x_ftrig(&mut self, m: u32) -> Res {
        let a = self.x86.fpu.get(0);
        if a.is_finite() && a.abs() >= TRIG_LIMIT {
            self.x_fcheck()?;
            self.x86.fpu.sw |= FSW_C2;
            return Ok(());
        }
        let pushes = m == 0xF2 || m == 0xFB;
        // A stack overflow replaces both results with the default NaN (masked response).
        let overflow = pushes && self.x86.fpu.push_check();
        let (r0, r1) = if a.is_nan() {
            if is_snan(a) {
                self.x_fraise(FSW_IE);
            }
            (quiet(a), quiet(a))
        } else if a.is_infinite() {
            self.x_fraise(FSW_IE);
            (nan_indef(), nan_indef())
        } else {
            match m {
                0xF2 => (a.tan(), 1.0),
                0xFB => (a.sin(), a.cos()),
                0xFE => (a.sin(), 0.0),
                _ => (a.cos(), 0.0),
            }
        };
        let (r0, r1) = if overflow { (nan_indef(), nan_indef()) } else { (r0, r1) };
        self.x_fcheck()?;
        let f = &mut self.x86.fpu;
        f.sw &= !(FSW_C2 | FSW_C1);
        f.set(0, r0);
        if pushes {
            f.push(r1);
        }
        Ok(())
    }

    /// FXTRACT: ST(0) = exponent, then push the significand (1 <= |s| < 2).
    fn x_fxtract(&mut self) -> Res {
        let a = self.x86.fpu.get(0);
        // A stack overflow replaces both results with the default NaN (masked response).
        let overflow = self.x86.fpu.push_check();
        let (e, s) = if a.is_nan() {
            if is_snan(a) {
                self.x_fraise(FSW_IE);
            }
            (quiet(a), quiet(a))
        } else if a == 0.0 {
            self.x_fraise(FSW_ZE);
            (f64::NEG_INFINITY, a)
        } else if a.is_infinite() {
            (f64::INFINITY, a)
        } else {
            let (mut x, mut adj) = (a, 0);
            if x.abs() < f64::MIN_POSITIVE {
                x = ldexp(x, 64);
                adj = 64;
            }
            let bits = x.to_bits();
            let e = ((bits >> 52) & 0x7FF) as i32 - 1023;
            let s = f64::from_bits((bits & !(0x7FFu64 << 52)) | (1023u64 << 52));
            ((e - adj) as f64, s)
        };
        let (e, s) = if overflow { (nan_indef(), nan_indef()) } else { (e, s) };
        self.x_fcheck()?;
        self.x86.fpu.set(0, e);
        self.x86.fpu.push(s);
        Ok(())
    }

    /// FPREM (truncating) / FPREM1 (IEEE): always a complete reduction (C2 = 0); C0, C3, C1 = quotient bits 2, 1,
    /// 0 (exact for quotients below 2^53).
    fn x_fprem(&mut self, ieee: bool) -> Res {
        let a = self.x86.fpu.get(0);
        let b = self.x86.fpu.get(1);
        let mut q: u64 = 0;
        let r = if a.is_nan() || b.is_nan() {
            if is_snan(a) || is_snan(b) {
                self.x_fraise(FSW_IE);
            }
            nan_of(a, b)
        } else if b == 0.0 || a.is_infinite() {
            self.x_fraise(FSW_IE);
            nan_indef()
        } else if b.is_infinite() {
            a
        } else {
            let mut r = a % b;
            q = ((a - r) / b).abs() as u64;
            if ieee {
                let half = b.abs() / 2.0;
                if r.abs() > half || (r.abs() == half && q & 1 == 1) {
                    r -= b.abs().copysign(r);
                    q = q.wrapping_add(1);
                }
            }
            r
        };
        self.x_fcheck()?;
        let f = &mut self.x86.fpu;
        f.set(0, r);
        f.set_cc(q & 2 != 0, false, q & 1 != 0, q & 4 != 0);
        Ok(())
    }
}

/// FSCALE: a * 2^trunc(b).
fn fscale(a: f64, b: f64) -> f64 {
    if b.is_infinite() {
        return if b > 0.0 {
            if a == 0.0 { f64::NAN } else { a * f64::INFINITY }
        } else if a.is_infinite() {
            f64::NAN
        } else {
            a * 0.0
        };
    }
    ldexp(a, b.trunc().clamp(-SCALE_LIMIT, SCALE_LIMIT) as i32)
}
