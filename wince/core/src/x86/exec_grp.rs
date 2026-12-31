//! Opcode groups 2 to 5 (shifts, unary/multiply/divide, INC/DEC/CALL/JMP/PUSH r/m) and IMUL with an immediate.

use super::alu::*;
use super::fetch::Rm;
use super::flags::*;
use crate::abi::*;
use crate::cpu::{Core, Res};

// Group-3 operation numbers (ModRM reg of F6/F7).
const G3_TEST: usize = 0;
/// Undocumented alias of TEST.
const G3_TEST_ALIAS: usize = 1;
const G3_NOT: usize = 2;
const G3_NEG: usize = 3;
const G3_MUL: usize = 4;
const G3_IMUL: usize = 5;
const G3_DIV: usize = 6;

// Group-5 operation numbers (ModRM reg of FF).
const G5_INC: usize = 0;
const G5_DEC: usize = 1;
const G5_CALL: usize = 2;
const G5_JMP: usize = 4;
const G5_PUSH: usize = 6;

impl Core {
    /// C0/C1 (imm8), D0/D1 (1), D2/D3 (CL): rotate/shift r/m.
    pub(crate) fn x_grp2(&mut self, op: u32) -> Res {
        let sz = if op & 1 == 0 { 1 } else { self.x_osz() };
        let (reg, rm) = self.x_modrm()?;
        let count = match op {
            0xC0 | 0xC1 => self.x_fb()?,
            0xD0 | 0xD1 => 1,
            _ => self.x86.r[X86_ECX] & 0xFF,
        } & SHIFT_COUNT_MASK;
        match rm {
            Rm::R(i) => {
                let r = self.x_shift(reg as u32, self.x_getr(i, sz), count, sz);
                self.x_setr(i, sz, r);
            }
            Rm::M(a) => {
                let l = self.x_loc(a, sz, true)?;
                let r = self.x_shift(reg as u32, l.rd(sz), count, sz);
                l.wr(sz, r);
            }
        }
        Ok(())
    }

    /// F6/F7: TEST imm, NOT, NEG, MUL, IMUL, DIV, IDIV.
    pub(crate) fn x_grp3(&mut self, op: u32) -> Res {
        let sz = if op & 1 == 0 { 1 } else { self.x_osz() };
        let (reg, rm) = self.x_modrm()?;
        match reg {
            G3_TEST | G3_TEST_ALIAS => {
                let imm = self.x_fimm(sz)?;
                let a = self.x_rd_rm(rm, sz)?;
                self.x_alu(ALU_AND, a, imm, sz);
                Ok(())
            }
            G3_NOT | G3_NEG => {
                let m = size_mask(sz);
                let f = |c: &mut Core, a: u32| if reg == G3_NOT { !a & m } else { c.x_alu(ALU_SUB, 0, a, sz) };
                match rm {
                    Rm::R(i) => {
                        let r = f(self, self.x_getr(i, sz));
                        self.x_setr(i, sz, r);
                    }
                    Rm::M(a) => {
                        let l = self.x_loc(a, sz, true)?;
                        let r = f(self, l.rd(sz));
                        l.wr(sz, r);
                    }
                }
                Ok(())
            }
            _ => {
                let src = self.x_rd_rm(rm, sz)?;
                match reg {
                    G3_MUL | G3_IMUL => {
                        self.x_mul_acc(reg == G3_IMUL, src, sz);
                        Ok(())
                    }
                    _ => self.x_div_acc(reg == G3_DIV, src, sz),
                }
            }
        }
    }

    /// FE: INC/DEC r/m8.
    pub(crate) fn x_grp4(&mut self) -> Res {
        let (reg, rm) = self.x_modrm()?;
        if reg > G5_DEC {
            return self.x_undef();
        }
        self.x_incdec_rm(rm, reg == G5_DEC, 1)
    }

    fn x_incdec_rm(&mut self, rm: Rm, dec: bool, sz: u32) -> Res {
        match rm {
            Rm::R(i) => {
                let r = self.x_incdec(self.x_getr(i, sz), dec, sz);
                self.x_setr(i, sz, r);
            }
            Rm::M(a) => {
                let l = self.x_loc(a, sz, true)?;
                let r = self.x_incdec(l.rd(sz), dec, sz);
                l.wr(sz, r);
            }
        }
        Ok(())
    }

    /// FF: INC, DEC, CALL r/m, JMP r/m, PUSH r/m (far forms exit EXIT_UNDEF).
    pub(crate) fn x_grp5(&mut self) -> Res {
        let sz = self.x_osz();
        let (reg, rm) = self.x_modrm()?;
        match reg {
            G5_INC | G5_DEC => self.x_incdec_rm(rm, reg == G5_DEC, sz),
            G5_CALL | G5_JMP => {
                if self.x86.o16 {
                    return self.x_undef();
                }
                let t = self.x_rd_rm(rm, 4)?;
                if reg == G5_CALL {
                    self.x_push(self.x_next_eip(), 4)?;
                }
                self.x_jump_abs(t);
                Ok(())
            }
            G5_PUSH => {
                let v = self.x_rd_rm(rm, sz)?;
                self.x_push(v, sz)
            }
            _ => self.x_undef(),
        }
    }

    /// One-operand MUL / IMUL: AX = AL * src, DX:AX = AX * src, EDX:EAX = EAX * src. CF = OF = the high half is
    /// significant; SF/ZF/PF follow the low half (architecturally undefined).
    fn x_mul_acc(&mut self, signed: bool, src: u32, sz: u32) {
        let bits = 8 * sz;
        let m = size_mask(sz);
        let a = self.x_getr(X86_EAX, sz);
        let sx = |v: u32| (((v as u64) << (64 - bits)) as i64) >> (64 - bits);
        let p: u64 = if signed { (sx(a) * sx(src)) as u64 } else { a as u64 * src as u64 };
        let lo = p as u32 & m;
        let hi = (p >> bits) as u32 & m;
        // Signed: the product (which fits 2 * bits signed bits) differs from the sign extension of its low half.
        let big = if signed { sx(lo) != p as i64 } else { hi != 0 };
        match sz {
            1 => self.x_setr(X86_EAX, 2, p as u32 & 0xFFFF),
            _ => {
                self.x_setr(X86_EAX, sz, lo);
                self.x_setr(X86_EDX, sz, hi);
            }
        }
        self.x86.lazy_res(m, lo, big, big);
    }

    /// One-operand DIV / IDIV. Divide by zero and quotient overflow exit (EXIT_ARITH) before anything changes.
    fn x_div_acc(&mut self, unsigned: bool, src: u32, sz: u32) -> Res {
        let bits = 8 * sz;
        let m = size_mask(sz);
        if src == 0 {
            return Err(self.exit(EXIT_ARITH, self.x86.cur, ARITH_DIV_ZERO));
        }
        let dividend: u64 = match sz {
            1 => self.x_getr(X86_EAX, 2) as u64,
            _ => ((self.x_getr(X86_EDX, sz) as u64) << bits) | self.x_getr(X86_EAX, sz) as u64,
        };
        let (q, r) = if unsigned {
            let q = dividend / src as u64;
            if q > m as u64 {
                return Err(self.exit(EXIT_ARITH, self.x86.cur, ARITH_OVERFLOW));
            }
            (q as u32, (dividend % src as u64) as u32)
        } else {
            let n = ((dividend << (64 - 2 * bits)) as i64) >> (64 - 2 * bits);
            let d = (((src as u64) << (64 - bits)) as i64) >> (64 - bits);
            let lim = 1i64 << (bits - 1);
            match n.checked_div(d) {
                Some(q) if q >= -lim && q < lim => (q as u32 & m, (n % d) as u32 & m),
                _ => return Err(self.exit(EXIT_ARITH, self.x86.cur, ARITH_OVERFLOW)),
            }
        };
        match sz {
            1 => self.x_setr(X86_EAX, 2, (r << 8) | q),
            _ => {
                self.x_setr(X86_EAX, sz, q);
                self.x_setr(X86_EDX, sz, r);
            }
        }
        Ok(())
    }

    /// Truncating signed multiply a * b at size sz: (result, CF = OF = the result does not fit).
    pub(crate) fn x_imul_trunc(&mut self, a: u32, b: u32, sz: u32) -> u32 {
        let bits = 8 * sz;
        let m = size_mask(sz);
        let sx = |v: u32| (((v as u64) << (64 - bits)) as i64) >> (64 - bits);
        let p = sx(a & m) * sx(b & m);
        let r = p as u32 & m;
        let big = sx(r) != p;
        self.x86.lazy_res(m, r, big, big);
        r
    }

    /// 69 /r iz and 6B /r ib: IMUL r, r/m, imm.
    pub(crate) fn x_imul_imm(&mut self, imm8: bool) -> Res {
        let sz = self.x_osz();
        let (reg, rm) = self.x_modrm()?;
        let imm = if imm8 { self.x_fsb()? } else { self.x_fimm(sz)? };
        let a = self.x_rd_rm(rm, sz)?;
        let r = self.x_imul_trunc(a, imm, sz);
        self.x_setr(reg, sz, r);
        Ok(())
    }
}
