//! IEEE 754 helpers for the CP1 FPU, as pure functions on host floats.
//!
//! An operation is computed as its round-to-nearest f64 result plus the sign of (exact - result), obtained from an
//! error-free transformation (TwoSum, or a fused multiply-add for products, quotients and square roots). From that
//! pair the FCSR rounding mode is applied by stepping one ulp, and the inexact / overflow / underflow exceptions
//! fall out. Single-precision operands are computed in f64 (exactly representable) and then narrowed: for +, -, *,
//! / and sqrt rounding the f64 result to f32 equals rounding the exact result (53 >= 2 * 24 + 2).

use super::consts::*;

const TWO_POW_31: f64 = 2_147_483_648.0;
const TWO_POW_63: f64 = 9_223_372_036_854_775_808.0;

/// -1, 0 or 1 by the sign of x (0 for zeros and NaN).
#[inline(always)]
pub fn sgn(x: f64) -> i32 {
    (x > 0.0) as i32 - (x < 0.0) as i32
}

/// Error sign of an infinite result: from finite operands it is an overflow (the exact value is finite, so it lies
/// on the zero side), from an infinite operand it is exact.
#[inline(always)]
fn inf_err(r: f64, finite_operands: bool) -> i32 {
    if finite_operands { -sgn(r) } else { 0 }
}

/// a + b to nearest, with the sign of the rounding error.
pub fn add(a: f64, b: f64) -> (f64, i32) {
    let s = a + b;
    if !s.is_finite() {
        return (s, inf_err(s, a.is_finite() && b.is_finite()));
    }
    let bv = s - a;
    let e = (a - (s - bv)) + (b - bv);
    (s, sgn(e))
}

/// a * b to nearest, with the sign of the rounding error.
pub fn mul(a: f64, b: f64) -> (f64, i32) {
    let p = a * b;
    if !p.is_finite() {
        return (p, inf_err(p, a.is_finite() && b.is_finite()));
    }
    if p == 0.0 {
        // Exact unless both factors are non-zero (underflow to zero): the exact value has the product's sign.
        return (p, if a == 0.0 || b == 0.0 || !a.is_finite() || !b.is_finite() { 0 } else { sgn(a) * sgn(b) });
    }
    (p, sgn(a.mul_add(b, -p)))
}

/// a / b to nearest (b != 0), with the sign of the rounding error.
pub fn div(a: f64, b: f64) -> (f64, i32) {
    let q = a / b;
    if !q.is_finite() {
        return (q, inf_err(q, a.is_finite()));
    }
    if q == 0.0 {
        return (q, if a == 0.0 || !b.is_finite() { 0 } else { sgn(a) * sgn(b) });
    }
    // exact - q = (a - q * b) / b
    (q, sgn((-q).mul_add(b, a)) * sgn(b))
}

/// sqrt(a) to nearest (a >= 0), with the sign of the rounding error.
pub fn sqrt(a: f64) -> (f64, i32) {
    let r = a.sqrt();
    if a == 0.0 || !a.is_finite() {
        return (r, 0);
    }
    (r, sgn((-r).mul_add(r, a)))
}

macro_rules! rounding {
    ($name:ident, $t:ty) => {
        /// Applies rounding mode rm to the round-to-nearest result r whose exact value differs from it by sign e.
        /// Returns the result and its IEEE exception bits (FP_I, FP_O, FP_U).
        pub fn $name(r: $t, e: i32, rm: u32) -> ($t, u32) {
            if e == 0 {
                return (r, 0);
            }
            if r.is_infinite() {
                // Overflow: the directed modes that round toward zero give the largest finite value.
                let finite = match rm {
                    RM_RZ => true,
                    RM_RP => r < 0.0,
                    RM_RM => r > 0.0,
                    _ => false,
                };
                return (if finite { <$t>::MAX.copysign(r) } else { r }, FP_O | FP_I);
            }
            let v = match rm {
                RM_RZ if r > 0.0 && e < 0 => r.next_down(),
                RM_RZ if r < 0.0 && e > 0 => r.next_up(),
                RM_RP if e > 0 => r.next_up(),
                RM_RM if e < 0 => r.next_down(),
                _ => r,
            };
            let mut flags = FP_I;
            if v.is_infinite() {
                flags |= FP_O;
            } else if v.abs() < <$t>::MIN_POSITIVE {
                flags |= FP_U;
            }
            (v, flags)
        }
    };
}

rounding!(round_f64, f64);
rounding!(round_f32, f32);

/// Rounds an f64 result (error sign e) to the nearest f32, returning the f32 and its error sign.
pub fn narrow(r: f64, e: i32) -> (f32, i32) {
    let s = r as f32;
    if r.is_infinite() {
        return (s, e);
    }
    let d = r - s as f64;
    (s, if d != 0.0 { sgn(d) } else { e })
}

/// Rounds (r, e) to the destination format with mode rm: the raw bits (an f32 in the low word for S) and the IEEE
/// exception bits.
pub fn round_to(dbl: bool, r: f64, e: i32, rm: u32) -> (u64, u32) {
    if dbl {
        let (v, f) = round_f64(r, e, rm);
        (v.to_bits(), f)
    } else {
        let (s, e) = narrow(r, e);
        let (v, f) = round_f32(s, e, rm);
        (v.to_bits() as u64, f)
    }
}

/// The value of raw S (low 32 bits) or D bits as an f64 (exact for S).
#[inline(always)]
pub fn to_f64(bits: u64, dbl: bool) -> f64 {
    if dbl { f64::from_bits(bits) } else { f32::from_bits(bits as u32) as f64 }
}

/// True for a signaling NaN in the MIPS legacy encoding (fraction MSB set).
pub fn is_snan(bits: u64, dbl: bool) -> bool {
    if dbl {
        f64::from_bits(bits).is_nan() && bits & D_QUIET_BIT != 0
    } else {
        f32::from_bits(bits as u32).is_nan() && bits as u32 & S_QUIET_BIT != 0
    }
}

/// The default quiet NaN of the format.
#[inline(always)]
pub fn default_nan(dbl: bool) -> u64 {
    if dbl { D_QNAN } else { S_QNAN as u64 }
}

/// Result of an operation with a NaN operand: a signaling NaN gives the default NaN and Invalid, otherwise the first
/// quiet NaN operand propagates.
pub fn nan_result(ops: &[u64], dbl: bool) -> (u64, u32) {
    if ops.iter().any(|&b| is_snan(b, dbl)) {
        return (default_nan(dbl), FP_V);
    }
    match ops.iter().find(|&&b| to_f64(b, dbl).is_nan()) {
        Some(&b) => (b, 0),
        None => (default_nan(dbl), FP_V),
    }
}

/// Float to W (32-bit) or L (64-bit) integer with rounding mode rm: the result bits and the IEEE exception bits.
/// NaN, infinity and out-of-range values are Invalid with the default result 2^31 - 1 (2^63 - 1).
pub fn to_int(x: f64, rm: u32, long: bool) -> (u64, u32) {
    let invalid = if long { (L_INVALID, FP_V) } else { (W_INVALID as u64, FP_V) };
    if x.is_nan() {
        return invalid;
    }
    let r = match rm {
        RM_RZ => x.trunc(),
        RM_RP => x.ceil(),
        RM_RM => x.floor(),
        _ => x.round_ties_even(),
    };
    let limit = if long { TWO_POW_63 } else { TWO_POW_31 };
    if r >= limit || r < -limit {
        return invalid;
    }
    let inexact = if r != x { FP_I } else { 0 };
    if long { (r as i64 as u64, inexact) } else { (r as i32 as u32 as u64, inexact) }
}

/// W or L integer to S or D with rounding mode rm: the result bits and the IEEE exception bits.
pub fn from_int(v: i64, dbl: bool, rm: u32) -> (u64, u32) {
    if dbl {
        let r = v as f64;
        let e = (v as i128 - r as i128).signum() as i32;
        let (x, f) = round_f64(r, e, rm);
        (x.to_bits(), f)
    } else {
        let r = v as f32;
        let e = (v as i128 - r as i128).signum() as i32;
        let (x, f) = round_f32(r, e, rm);
        (x.to_bits() as u64, f)
    }
}
