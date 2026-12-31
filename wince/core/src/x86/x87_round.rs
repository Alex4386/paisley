//! Rounding for x87 arithmetic. The host computes f64 results rounded to nearest; the exact error of the operation
//! (from TwoSum / FMA residuals) tells whether that result lies above or below the exact one. That gives the other
//! rounding directions (one ulp away at most) and the "rounded up" indication the FPU reports in C1 (the magnitude
//! of the result exceeds the exact magnitude).
//!
//! Every function returns (result, rounded up).

use super::x87::{RC_DOWN, RC_NEAREST, RC_UP};

/// Rounds the exact value v = r + err (r = v rounded to nearest) in direction rc.
#[inline]
fn finish(r: f64, err: f64, rc: u16) -> (f64, bool) {
    if err == 0.0 || !r.is_finite() || err.is_nan() {
        return (r, false);
    }
    let up = match rc {
        RC_NEAREST => false,
        RC_UP => err > 0.0,
        RC_DOWN => false,
        // Toward zero: up for negative results that lie below the exact value.
        _ => r < 0.0 && err > 0.0,
    };
    let down = match rc {
        RC_NEAREST | RC_UP => false,
        RC_DOWN => err < 0.0,
        _ => r > 0.0 && err < 0.0,
    };
    let (v, err_sign_negative) = if up {
        (r.next_up(), true)
    } else if down {
        (r.next_down(), false)
    } else {
        (r, err < 0.0)
    };
    // |v| > |exact| when the remaining error points toward zero from v.
    let away = if v > 0.0 { err_sign_negative } else { v < 0.0 && !err_sign_negative };
    (v, away)
}

/// x + y rounded by rc.
pub fn add(x: f64, y: f64, rc: u16) -> (f64, bool) {
    let s = x + y;
    if s == 0.0 {
        if rc == RC_NEAREST {
            return (s, false);
        }
        // An exact zero sum is -0 when rounding down, unless both operands are +0 (IEEE 754 6.3).
        let both_pos_zero = x == 0.0 && y == 0.0 && !x.is_sign_negative() && !y.is_sign_negative();
        let both_neg_zero = x == 0.0 && y == 0.0 && x.is_sign_negative() && y.is_sign_negative();
        return (if both_neg_zero || (rc == RC_DOWN && !both_pos_zero) { -0.0 } else { 0.0 }, false);
    }
    // TwoSum: the exact error of s.
    let bb = s - x;
    let err = (x - (s - bb)) + (y - bb);
    finish(s, err, rc)
}

/// x * y rounded by rc.
pub fn mul(x: f64, y: f64, rc: u16) -> (f64, bool) {
    let p = x * y;
    finish(p, x.mul_add(y, -p), rc)
}

/// x / y rounded by rc.
pub fn div(x: f64, y: f64, rc: u16) -> (f64, bool) {
    let q = x / y;
    if !y.is_finite() || y == 0.0 {
        return (q, false);
    }
    // x - q * y exactly; the error of q has its sign times the sign of y.
    let rem = (-q).mul_add(y, x);
    finish(q, if y < 0.0 { -rem } else { rem }, rc)
}

/// sqrt(x) rounded by rc.
pub fn sqrt(x: f64, rc: u16) -> (f64, bool) {
    let r = x.sqrt();
    finish(r, (-r).mul_add(r, x), rc)
}

/// f64 to f32 rounded by rc (FST m32fp).
pub fn to_f32(x: f64, rc: u16) -> (f32, bool) {
    let r = x as f32;
    if x.is_nan() || x.is_infinite() {
        return (r, false);
    }
    if r.is_infinite() {
        // Overflow: infinity only when rounding away from zero in the value's direction, else the largest finite.
        let to_inf = rc == RC_NEAREST || (rc == RC_UP && x > 0.0) || (rc == RC_DOWN && x < 0.0);
        return if to_inf { (r, true) } else { (f32::MAX.copysign(r), false) };
    }
    let back = r as f64;
    if back == x {
        return (r, false);
    }
    let up = match rc {
        RC_NEAREST | RC_DOWN => false,
        RC_UP => x > back,
        _ => back < x && back < 0.0,
    };
    let down = match rc {
        RC_NEAREST | RC_UP => false,
        RC_DOWN => x < back,
        _ => back > x && back > 0.0,
    };
    let v = if up {
        r.next_up()
    } else if down {
        r.next_down()
    } else {
        r
    };
    (v, (v as f64).abs() > x.abs())
}
