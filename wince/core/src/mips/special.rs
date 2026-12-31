//! SPECIAL (register ALU, shifts, HI/LO, traps, SYSCALL/BREAK, JR/JALR), SPECIAL2 and SPECIAL3.

use super::consts::*;
use super::{rd, rs, rt, sa, sx32};
use crate::abi::*;
use crate::cpu::{Core, Res};

/// SYSCALL and BREAK carry a 20-bit code in bits 25..6.
const CODE_SHIFT: u32 = 6;
const CODE_MASK: u32 = 0xf_ffff;
/// MOVF/MOVT (SPECIAL MOVCI) condition code field.
const MOVCI_CC_SHIFT: u32 = 18;
const MOVCI_TF: u32 = 1 << 16;

impl Core {
    #[inline(always)]
    pub(super) fn special<const SLOT: bool>(&mut self, insn: u32, pc: u32) -> Res {
        let a = self.g(rs(insn));
        let b = self.g(rt(insn));
        let s = sa(insn);
        let v = match insn & 0x3f {
            SP_SLL => sx32((b as u32) << s),
            SP_SRL => {
                if insn & SRL_ROTATE != 0 {
                    sx32((b as u32).rotate_right(s))
                } else {
                    sx32((b as u32) >> s)
                }
            }
            SP_SRA => sx32(((b as i32) >> s) as u32),
            SP_SLLV => sx32((b as u32) << (a & 31)),
            SP_SRLV => {
                if insn & SRLV_ROTATE != 0 {
                    sx32((b as u32).rotate_right(a as u32 & 31))
                } else {
                    sx32((b as u32) >> (a & 31))
                }
            }
            SP_SRAV => sx32(((b as i32) >> (a & 31)) as u32),
            SP_MOVCI => {
                let cc = (insn >> MOVCI_CC_SHIFT) & 7;
                if self.fcc(cc) != (insn & MOVCI_TF != 0) {
                    return Ok(());
                }
                a
            }
            SP_JR | SP_JALR => {
                if SLOT {
                    return self.undef(pc, insn);
                }
                return self.jump_reg(insn, pc, insn & 0x3f == SP_JALR);
            }
            SP_MOVZ => {
                if b != 0 {
                    return Ok(());
                }
                a
            }
            SP_MOVN => {
                if b == 0 {
                    return Ok(());
                }
                a
            }
            SP_SYSCALL => return Err(self.exit(EXIT_SWI, pc, (insn >> CODE_SHIFT) & CODE_MASK)),
            SP_BREAK => return Err(self.exit(EXIT_BKPT, pc, (insn >> CODE_SHIFT) & CODE_MASK)),
            SP_SYNC => return Ok(()),
            SP_MFHI => self.mips.hi,
            SP_MTHI => {
                self.mips.hi = a;
                return Ok(());
            }
            SP_MFLO => self.mips.lo,
            SP_MTLO => {
                self.mips.lo = a;
                return Ok(());
            }
            SP_DSLLV => b << (a & 63),
            SP_DSRLV => b >> (a & 63),
            SP_DSRAV => ((b as i64) >> (a & 63)) as u64,
            SP_MULT..=SP_DDIVU => {
                self.muldiv(insn & 0x3f, a, b);
                return Ok(());
            }
            SP_ADD => match (a as i32).checked_add(b as i32) {
                Some(v) => sx32(v as u32),
                None => return self.arith(pc, ARITH_OVERFLOW),
            },
            SP_ADDU => sx32((a as u32).wrapping_add(b as u32)),
            SP_SUB => match (a as i32).checked_sub(b as i32) {
                Some(v) => sx32(v as u32),
                None => return self.arith(pc, ARITH_OVERFLOW),
            },
            SP_SUBU => sx32((a as u32).wrapping_sub(b as u32)),
            SP_AND => a & b,
            SP_OR => a | b,
            SP_XOR => a ^ b,
            SP_NOR => !(a | b),
            SP_SLT => ((a as i64) < (b as i64)) as u64,
            SP_SLTU => (a < b) as u64,
            SP_DADD => match (a as i64).checked_add(b as i64) {
                Some(v) => v as u64,
                None => return self.arith(pc, ARITH_OVERFLOW),
            },
            SP_DADDU => a.wrapping_add(b),
            SP_DSUB => match (a as i64).checked_sub(b as i64) {
                Some(v) => v as u64,
                None => return self.arith(pc, ARITH_OVERFLOW),
            },
            SP_DSUBU => a.wrapping_sub(b),
            SP_TGE..=SP_TNE => {
                let fire = match insn & 0x3f {
                    SP_TGE => (a as i64) >= (b as i64),
                    SP_TGEU => a >= b,
                    SP_TLT => (a as i64) < (b as i64),
                    SP_TLTU => a < b,
                    SP_TEQ => a == b,
                    SP_TNE => a != b,
                    _ => return self.undef(pc, insn),
                };
                return if fire { self.arith(pc, ARITH_TRAP) } else { Ok(()) };
            }
            SP_DSLL => b << s,
            SP_DSRL => b >> s,
            SP_DSRA => ((b as i64) >> s) as u64,
            SP_DSLL32 => b << (s + 32),
            SP_DSRL32 => b >> (s + 32),
            SP_DSRA32 => ((b as i64) >> (s + 32)) as u64,
            _ => return self.undef(pc, insn),
        };
        self.wr(rd(insn), v);
        Ok(())
    }

    /// MULT, MULTU, DIV, DIVU and the doubleword forms (funct = their SPECIAL function, which MIPS16 RR shares).
    /// Division by zero leaves HI and LO unchanged (the result is UNPREDICTABLE; compilers check with TEQ / BREAK).
    pub(super) fn muldiv(&mut self, funct: u32, a: u64, b: u64) {
        let (lo, hi) = match funct {
            SP_MULT => {
                let p = (a as i32 as i64).wrapping_mul(b as i32 as i64);
                (sx32(p as u32), sx32((p >> 32) as u32))
            }
            SP_MULTU => {
                let p = (a as u32 as u64) * (b as u32 as u64);
                (sx32(p as u32), sx32((p >> 32) as u32))
            }
            SP_DIV => {
                let (x, y) = (a as i32, b as i32);
                if y == 0 {
                    return;
                }
                (sx32(x.wrapping_div(y) as u32), sx32(x.wrapping_rem(y) as u32))
            }
            SP_DIVU => {
                let (x, y) = (a as u32, b as u32);
                if y == 0 {
                    return;
                }
                (sx32(x / y), sx32(x % y))
            }
            SP_DMULT => {
                let p = (a as i64 as i128).wrapping_mul(b as i64 as i128);
                (p as u64, (p >> 64) as u64)
            }
            SP_DMULTU => {
                let p = (a as u128) * (b as u128);
                (p as u64, (p >> 64) as u64)
            }
            SP_DDIV => {
                let (x, y) = (a as i64, b as i64);
                if y == 0 {
                    return;
                }
                (x.wrapping_div(y) as u64, x.wrapping_rem(y) as u64)
            }
            _ => {
                if b == 0 {
                    return;
                }
                (a / b, a % b)
            }
        };
        self.mips.lo = lo;
        self.mips.hi = hi;
    }

    /// SPECIAL2 (MIPS32): MADD/MADDU/MSUB/MSUBU, MUL, CLZ/CLO and the MIPS64 DCLZ/DCLO.
    pub(super) fn special2(&mut self, insn: u32, pc: u32) -> Res {
        let a = self.g(rs(insn));
        let b = self.g(rt(insn));
        let acc = || (self.mips.hi << 32) | (self.mips.lo & 0xffff_ffff);
        let v = match insn & 0x3f {
            S2_MADD | S2_MSUB => {
                let p = (a as i32 as i64).wrapping_mul(b as i32 as i64);
                let acc = acc() as i64;
                let r = if insn & 0x3f == S2_MADD { acc.wrapping_add(p) } else { acc.wrapping_sub(p) };
                self.mips.lo = sx32(r as u32);
                self.mips.hi = sx32((r >> 32) as u32);
                return Ok(());
            }
            S2_MADDU | S2_MSUBU => {
                let p = (a as u32 as u64) * (b as u32 as u64);
                let acc = acc();
                let r = if insn & 0x3f == S2_MADDU { acc.wrapping_add(p) } else { acc.wrapping_sub(p) };
                self.mips.lo = sx32(r as u32);
                self.mips.hi = sx32((r >> 32) as u32);
                return Ok(());
            }
            S2_MUL => sx32((a as i32).wrapping_mul(b as i32) as u32),
            S2_CLZ => (a as u32).leading_zeros() as u64,
            S2_CLO => (!(a as u32)).leading_zeros() as u64,
            S2_DCLZ => a.leading_zeros() as u64,
            S2_DCLO => (!a).leading_zeros() as u64,
            // SDBBP (EJTAG debug) and reserved functions.
            _ => return self.undef(pc, insn),
        };
        self.wr(rd(insn), v);
        Ok(())
    }

    /// SPECIAL3 (MIPS32 Release 2): EXT, INS, and in BSHFL WSBH, SEB, SEH. RDHWR and the rest are UNDEF.
    pub(super) fn special3(&mut self, insn: u32, pc: u32) -> Res {
        let a = self.g(rs(insn)) as u32;
        let b = self.g(rt(insn)) as u32;
        let lsb = sa(insn);
        let msbd = rd(insn) as u32;
        match insn & 0x3f {
            S3_EXT => {
                // msbd holds size - 1; pos + size > 32 is UNPREDICTABLE.
                if lsb + msbd > 31 {
                    return self.undef(pc, insn);
                }
                let v = (a >> lsb) & (u32::MAX >> (31 - msbd));
                self.wr(rt(insn), sx32(v));
            }
            S3_INS => {
                // The rd field holds msb; msb < lsb is UNPREDICTABLE.
                if msbd < lsb {
                    return self.undef(pc, insn);
                }
                let mask = (u32::MAX >> (31 - (msbd - lsb))) << lsb;
                let v = (b & !mask) | ((a << lsb) & mask);
                self.wr(rt(insn), sx32(v));
            }
            S3_BSHFL => {
                let v = match lsb {
                    BSHFL_WSBH => ((b & 0x00ff_00ff) << 8) | ((b >> 8) & 0x00ff_00ff),
                    BSHFL_SEB => b as i8 as i32 as u32,
                    BSHFL_SEH => b as i16 as i32 as u32,
                    _ => return self.undef(pc, insn),
                };
                self.wr(rd(insn), sx32(v));
            }
            _ => return self.undef(pc, insn),
        }
        Ok(())
    }
}
