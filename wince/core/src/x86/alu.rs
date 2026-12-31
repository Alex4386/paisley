//! Integer ALU operations and their flags: the eight group-1 operations, INC/DEC, shifts and rotates, SHLD/SHRD.

use super::flags::*;
use crate::cpu::Core;

// Group-1 operation numbers (opcode bits 5..3 of 00..3F, ModRM reg of 80..83).
pub const ALU_ADD: u32 = 0;
pub const ALU_OR: u32 = 1;
pub const ALU_ADC: u32 = 2;
pub const ALU_SBB: u32 = 3;
pub const ALU_AND: u32 = 4;
pub const ALU_SUB: u32 = 5;
pub const ALU_XOR: u32 = 6;
pub const ALU_CMP: u32 = 7;

// Group-2 operation numbers (ModRM reg of C0, C1, D0..D3).
pub const SH_ROL: u32 = 0;
pub const SH_ROR: u32 = 1;
pub const SH_RCL: u32 = 2;
pub const SH_RCR: u32 = 3;
pub const SH_SHL: u32 = 4;
pub const SH_SHR: u32 = 5;
/// SAL with reg = 6 is an undocumented alias of SHL.
pub const SH_SAL: u32 = 6;
pub const SH_SAR: u32 = 7;

/// Shift and rotate counts are masked to 5 bits (no 64-bit operands here).
pub const SHIFT_COUNT_MASK: u32 = 0x1F;

impl Core {
    /// a OP b at size sz with flags; returns the result masked to sz (CMP returns a - b, which the caller drops).
    #[inline(always)]
    pub(crate) fn x_alu(&mut self, op: u32, a: u32, b: u32, sz: u32) -> u32 {
        let m = size_mask(sz);
        let x = &mut self.x86;
        let r = match op {
            ALU_ADD => {
                let r = a.wrapping_add(b);
                x.lazy(FOP_ADD, m, a, b, r);
                r
            }
            ALU_OR => {
                let r = a | b;
                x.lazy(FOP_LOGIC, m, a, b, r);
                r
            }
            ALU_ADC => {
                let r = a.wrapping_add(b).wrapping_add(x.cf() as u32);
                x.lazy(FOP_ADD, m, a, b, r);
                r
            }
            ALU_SBB => {
                let r = a.wrapping_sub(b).wrapping_sub(x.cf() as u32);
                x.lazy(FOP_SUB, m, a, b, r);
                r
            }
            ALU_AND => {
                let r = a & b;
                x.lazy(FOP_LOGIC, m, a, b, r);
                r
            }
            ALU_XOR => {
                let r = a ^ b;
                x.lazy(FOP_LOGIC, m, a, b, r);
                r
            }
            _ => {
                let r = a.wrapping_sub(b);
                x.lazy(FOP_SUB, m, a, b, r);
                r
            }
        };
        r & m
    }

    /// INC (dec = false) / DEC of a at size sz.
    #[inline(always)]
    pub(crate) fn x_incdec(&mut self, a: u32, dec: bool, sz: u32) -> u32 {
        let m = size_mask(sz);
        let r = if dec { a.wrapping_sub(1) } else { a.wrapping_add(1) };
        self.x86.lazy_incdec(dec, m, a, r);
        r & m
    }

    /// Group-2 shift/rotate of a (masked to sz) by count (already masked with SHIFT_COUNT_MASK). A zero count
    /// changes nothing, flags included.
    pub(crate) fn x_shift(&mut self, op: u32, a: u32, count: u32, sz: u32) -> u32 {
        if count == 0 {
            return a;
        }
        let bits = 8 * sz;
        let m = size_mask(sz);
        let msb = |v: u32| (v >> (bits - 1)) & 1 != 0;
        match op {
            SH_ROL => {
                let t = count % bits;
                let r = if t == 0 { a } else { ((a << t) | (a >> (bits - t))) & m };
                let c = r & 1 != 0;
                self.x86.set_cf_of(c, msb(r) != c);
                r
            }
            SH_ROR => {
                let t = count % bits;
                let r = if t == 0 { a } else { ((a >> t) | (a << (bits - t))) & m };
                self.x86.set_cf_of(msb(r), msb(r) != ((r >> (bits - 2)) & 1 != 0));
                r
            }
            SH_RCL | SH_RCR => {
                let t = if bits == 32 { count } else { count % (bits + 1) };
                if t == 0 {
                    return a;
                }
                let cf = self.x86.cf();
                let w = ((cf as u64) << bits) | a as u64;
                let wm = (1u64 << (bits + 1)) - 1;
                let rot = if op == SH_RCL {
                    ((w << t) | (w >> (bits + 1 - t))) & wm
                } else {
                    ((w >> t) | (w << (bits + 1 - t))) & wm
                };
                let r = rot as u32 & m;
                let c = (rot >> bits) & 1 != 0;
                // RCL: OF = MSB(result) XOR CF(new); RCR: OF = MSB(original) XOR CF(original).
                let o = if op == SH_RCL { msb(r) != c } else { msb(a) != cf };
                self.x86.set_cf_of(c, o);
                r
            }
            SH_SHL | SH_SAL => {
                let w = (a as u64) << count;
                let r = w as u32 & m;
                let c = (w >> bits) & 1 != 0;
                self.x86.lazy_res(m, r, c, msb(r) != c);
                r
            }
            SH_SHR => {
                let r = a >> count;
                let c = (a >> (count - 1)) & 1 != 0;
                self.x86.lazy_res(m, r, c, msb(a));
                r
            }
            _ => {
                debug_assert_eq!(op, SH_SAR);
                // SAR: sign-extend from the operand size first.
                let s = ((a << (32 - bits)) as i32) >> (32 - bits);
                let r = (s >> count) as u32 & m;
                let c = (s >> (count - 1)) & 1 != 0;
                self.x86.lazy_res(m, r, c, false);
                r
            }
        }
    }

    /// SHLD (left = true) / SHRD of dest with bits from src by count (masked to 5 bits by the caller). A zero
    /// count changes nothing; for 16-bit operands counts above 16 give an undefined result (zeros shifted in).
    pub(crate) fn x_shiftd(&mut self, left: bool, d: u32, s: u32, count: u32, sz: u32) -> u32 {
        if count == 0 {
            return d;
        }
        let bits = 8 * sz;
        let m = size_mask(sz);
        let (r, c) = if left {
            let w = ((d as u128) << bits) | s as u128;
            (((w << count) >> bits) as u32 & m, (w >> (2 * bits - count)) & 1 != 0)
        } else {
            let w = ((s as u128) << bits) | d as u128;
            ((w >> count) as u32 & m, (w >> (count - 1)) & 1 != 0)
        };
        let sign = size_sign(sz);
        self.x86.lazy_res(m, r, c, (r ^ d) & sign != 0);
        r
    }
}
