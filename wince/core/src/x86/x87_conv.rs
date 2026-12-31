//! x87 data conversions: 80-bit extended and packed BCD to and from f64, integer stores, ldexp.

use super::x87::*;
use crate::cpu::Core;

/// Exponent bias of the 80-bit extended format and of f64.
const F80_BIAS: i32 = 16383;
const F64_BIAS: i32 = 1023;
const F80_EXP_MAX: u16 = 0x7FFF;
/// The explicit integer bit of the 80-bit significand.
const F80_INT_BIT: u64 = 1 << 63;
const F64_FRAC_BITS: u32 = 52;
const F64_FRAC_MASK: u64 = (1 << F64_FRAC_BITS) - 1;
/// f64 subnormals are frac * 2^F64_SUBNORMAL_EXP.
const F64_SUBNORMAL_EXP: i32 = -1074;
const F32_EXP_MASK: u32 = 0x7F80_0000;
const F32_FRAC_MASK: u32 = 0x007F_FFFF;
const F32_QUIET: u32 = 1 << 22;
/// Packed BCD: 9 bytes of digit pairs, the sign in bit 7 of byte 9; 18 digits at most.
const BCD_DIGIT_BYTES: usize = 9;
const BCD_SIGN: u8 = 0x80;
const BCD_LIMIT: f64 = 1e18;
/// The packed BCD indefinite FBSTP stores on an invalid operation.
pub const BCD_INDEFINITE: [u8; 10] = [0, 0, 0, 0, 0, 0, 0, 0xC0, 0xFF, 0xFF];

/// x * 2^n without intermediate overflow or underflow.
pub fn ldexp(mut x: f64, mut n: i32) -> f64 {
    const STEP: i32 = 1000;
    let p = |e: i32| f64::from_bits(((e + F64_BIAS) as u64) << F64_FRAC_BITS);
    while n > STEP && x.is_finite() && x != 0.0 {
        x *= p(STEP);
        n -= STEP;
    }
    while n < -STEP && x.is_finite() && x != 0.0 {
        x *= p(-STEP);
        n += STEP;
    }
    if !x.is_finite() || x == 0.0 {
        return x;
    }
    x * p(n.clamp(-STEP, STEP))
}

/// An 80-bit extended value rounded to f64 (pseudo-denormals and unnormals are taken at face value).
pub fn f80_to_f64(b: &[u8; 10]) -> f64 {
    let mut m = [0u8; 8];
    m.copy_from_slice(&b[..8]);
    let mant = u64::from_le_bytes(m);
    let se = u16::from_le_bytes([b[8], b[9]]);
    let neg = se & 0x8000 != 0;
    let exp = se & F80_EXP_MAX;
    let v = if exp == F80_EXP_MAX {
        let frac = mant & !F80_INT_BIT;
        if frac == 0 {
            f64::INFINITY
        } else {
            // Keep the quiet bit (62 -> 51) and the top of the payload; never turn a NaN into infinity.
            let f = (frac >> 11).max(1);
            f64::from_bits((0x7FFu64 << F64_FRAC_BITS) | f)
        }
    } else if mant == 0 {
        0.0
    } else {
        let e = (exp.max(1) as i32) - F80_BIAS - 63;
        ldexp(mant as f64, e)
    };
    if neg { -v } else { v }
}

/// f64 to the 80-bit extended format (exact).
pub fn f64_to_f80(v: f64) -> [u8; 10] {
    let bits = v.to_bits();
    let sign = ((bits >> 63) as u16) << 15;
    let e = ((bits >> F64_FRAC_BITS) & 0x7FF) as i32;
    let frac = bits & F64_FRAC_MASK;
    let (exp, mant): (u16, u64) = if e == 0x7FF {
        (F80_EXP_MAX, F80_INT_BIT | (frac << 11))
    } else if e == 0 {
        if frac == 0 {
            (0, 0)
        } else {
            // Subnormal double: normalise (frac * 2^-1074 = (frac << s) * 2^(-1074 - s)).
            let s = frac.leading_zeros();
            ((F64_SUBNORMAL_EXP - s as i32 + F80_BIAS + 63) as u16, frac << s)
        }
    } else {
        ((e - F64_BIAS + F80_BIAS) as u16, F80_INT_BIT | (frac << 11))
    };
    let mut out = [0u8; 10];
    out[..8].copy_from_slice(&mant.to_le_bytes());
    out[8..].copy_from_slice(&(exp | sign).to_le_bytes());
    out
}

/// Packed BCD to f64.
pub fn bcd_to_f64(b: &[u8; 10]) -> f64 {
    let mut v: u64 = 0;
    for i in (0..BCD_DIGIT_BYTES).rev() {
        v = v * 100 + ((b[i] >> 4) as u64) * 10 + (b[i] & 0xF) as u64;
    }
    let x = v as f64;
    if b[9] & BCD_SIGN != 0 { -x } else { x }
}

/// An integral f64 to packed BCD, or None if it has more than 18 digits (or is not a number).
pub fn f64_to_bcd(x: f64) -> Option<[u8; 10]> {
    if x.is_nan() || x.abs() >= BCD_LIMIT {
        return None;
    }
    let mut v = x.abs() as u64;
    let mut out = [0u8; 10];
    for o in out.iter_mut().take(BCD_DIGIT_BYTES) {
        let lo = (v % 10) as u8;
        v /= 10;
        let hi = (v % 10) as u8;
        v /= 10;
        *o = (hi << 4) | lo;
    }
    if x.is_sign_negative() {
        out[9] = BCD_SIGN;
    }
    Some(out)
}

impl Core {
    /// x as a signed integer of `bits` bits (16, 32, 64), rounded by RC (or truncated for FISTTP). Out of range
    /// or NaN raises IE and gives the integer indefinite (the most negative value).
    pub(crate) fn x_f_to_int(&mut self, x: f64, bits: u32, truncate: bool) -> i64 {
        let r = if truncate { x.trunc() } else { round_rc(x, self.x86.fpu.rc()) };
        let lim = (1u64 << (bits - 1)) as f64;
        if r.is_nan() || r < -lim || r >= lim {
            self.x_fraise(FSW_IE);
            return i64::MIN >> (64 - bits);
        }
        self.x_round_up(r.abs() > x.abs());
        r as i64
    }

    /// f64 to f32 for FST m32, rounded by RC: overflow of a finite value raises OE; a NaN keeps the top of its
    /// payload and is quieted (a signalling NaN raises IE).
    pub(crate) fn x_f_to_f32(&mut self, x: f64) -> f32 {
        if x.is_nan() {
            if is_snan(x) {
                self.x_fraise(FSW_IE);
            }
            let b = x.to_bits();
            let frac = ((b >> 29) as u32 & F32_FRAC_MASK) | F32_QUIET;
            return f32::from_bits(((b >> 63) as u32) << 31 | F32_EXP_MASK | frac);
        }
        let (r, up) = super::x87_round::to_f32(x, self.x86.fpu.rc());
        self.x_round_up(up);
        if r.is_infinite() && x.is_finite() {
            self.x_fraise(FSW_OE);
        }
        r
    }
}
