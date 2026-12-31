//! MIPS16e: the non-extended 16-bit instructions, JAL/JALX (32-bit) and JR/JALR/JRC/JALRC.
//!
//! JAL, JALX, JR and JALR have a delay slot holding one non-extended 16-bit instruction (an EXTEND, a JAL or any
//! branch there exits EXIT_UNDEF); the conditional and unconditional branches (B, BEQZ, ...) and JRC/JALRC have
//! none. Return addresses written in MIPS16e mode carry bit 0 = 1. PC-relative instructions use the address of the
//! instruction, or of the jump when they sit in its delay slot.

use super::consts::*;
use super::sx32;
use crate::abi::*;
use crate::cpu::{Core, Res};

/// The 3-bit register fields name s0, s1, v0, v1, a0..a3.
pub(super) const XLAT: [usize; 8] = [16, 17, 2, 3, 4, 5, 6, 7];
pub(super) const T8: usize = 24;
pub(super) const M16_ISA_BIT: u32 = 1;

#[inline(always)]
pub(super) fn rx16(h: u32) -> usize {
    XLAT[((h >> 8) & 7) as usize]
}
#[inline(always)]
pub(super) fn ry16(h: u32) -> usize {
    XLAT[((h >> 5) & 7) as usize]
}
/// A 3-bit shift amount where 0 means 8.
#[inline(always)]
pub(super) fn sa3(v: u32) -> u32 {
    if v & 7 == 0 { 8 } else { v & 7 }
}
/// Access size of a MIPS16 load/store major opcode.
#[inline(always)]
fn mem_size(op: u32) -> u32 {
    match op {
        M16_LB | M16_LBU | M16_SB => 1,
        M16_LH | M16_LHU | M16_SH => 2,
        M16_LD | M16_SD => 8,
        _ => 4,
    }
}

impl Core {
    #[inline(always)]
    pub(super) fn step16(&mut self, pc: u32) -> Res {
        let h = self.fetch16(pc)?;
        match h >> 11 {
            M16_EXTEND => self.m16_extended(pc, h),
            M16_JAL => self.m16_jal(pc, h),
            _ => {
                self.mips.pc = pc.wrapping_add(2);
                self.exec16::<false>(h, pc, pc)
            }
        }
    }

    /// The delay slot at `at` of the jump at jpc. Not inlined: it is the only caller of exec16::<true>.
    #[inline(never)]
    fn slot16(&mut self, jpc: u32, at: u32) -> Res {
        let h = self.fetch16(at)?;
        if matches!(h >> 11, M16_EXTEND | M16_JAL) {
            return self.undef(at, h);
        }
        self.exec16::<true>(h, at, jpc)
    }

    #[inline(always)]
    fn take16(&mut self, jpc: u32, slot: u32, target: u32, m16: bool) -> Res {
        self.slot16(jpc, slot)?;
        self.mips.pc = target;
        self.mips.m16 = m16;
        Ok(())
    }

    /// JAL / JALX (two halfwords); JALX switches to MIPS32.
    fn m16_jal(&mut self, pc: u32, h: u32) -> Res {
        let lo = self.fetch16(pc.wrapping_add(2))?;
        let index = ((h & 0x1f) << 21) | (((h >> 5) & 0x1f) << 16) | lo;
        let target = (pc.wrapping_add(4) & JUMP_REGION) | ((index << 2) & !JUMP_REGION);
        let m16 = h & M16_JALX_BIT == 0;
        let link = sx32(pc.wrapping_add(6) | M16_ISA_BIT);
        self.linked(MIPS_RA, link, |c| c.take16(pc, pc.wrapping_add(4), target, m16))
    }

    /// JR rx, JR ra, JALR ra, rx (with delay slot), JRC, JALRC (compact). Bit 0 of the target selects the ISA mode.
    fn m16_jr(&mut self, h: u32, pc: u32) -> Res {
        let t = if h & JR_RA != 0 { self.g(MIPS_RA) } else { self.g(rx16(h)) } as u32;
        let (target, m16) = (t & !1, t & 1 != 0);
        let link = h & JR_LINK != 0;
        if h & JR_ND != 0 {
            if link {
                self.wr(MIPS_RA, sx32(pc.wrapping_add(2) | M16_ISA_BIT));
            }
            self.mips.pc = target;
            self.mips.m16 = m16;
            return Ok(());
        }
        let slot = pc.wrapping_add(2);
        if link {
            self.linked(MIPS_RA, sx32(pc.wrapping_add(4) | M16_ISA_BIT), |c| c.take16(pc, slot, target, m16))
        } else {
            self.take16(pc, slot, target, m16)
        }
    }

    /// A MIPS16 branch without delay slot: next = the following instruction (at `next`) + offset.
    #[inline(always)]
    pub(super) fn branch16(&mut self, taken: bool, next: u32, offset: u32) {
        if taken {
            self.mips.pc = next.wrapping_add(offset);
        }
    }

    /// LB..SW, LD, SD, LWU with base rx, data register ry and a byte offset.
    #[inline(always)]
    pub(super) fn m16_mem(&mut self, op: u32, rx: usize, ry: usize, off: u32) -> Res {
        let addr = (self.g(rx) as u32).wrapping_add(off);
        let size = mem_size(op);
        match op {
            M16_SB | M16_SH | M16_SW | M16_SD => self.mstore(addr, size, self.g(ry)),
            M16_LBU | M16_LHU | M16_LWU => self.load_gpr(ry, addr, size, false),
            _ => self.load_gpr(ry, addr, size, true),
        }
    }

    /// SLL, DSLL, SRL, SRA (f = the SHIFT function field): rx = ry shifted by s.
    #[inline(always)]
    pub(super) fn m16_shift(&mut self, f: u32, rx: usize, ry: usize, s: u32) {
        let b = self.g(ry);
        let v = match f {
            0 => sx32((b as u32) << (s & 31)),
            1 => b << (s & 63),
            2 => sx32((b as u32) >> (s & 31)),
            _ => sx32(((b as i32) >> (s & 31)) as u32),
        };
        self.wr(rx, v);
    }

    /// One non-extended instruction at pc; `base` is the PC for PC-relative operands. PC holds pc + 2.
    #[inline(always)]
    pub(super) fn exec16<const SLOT: bool>(&mut self, h: u32, pc: u32, base: u32) -> Res {
        let (rx, ry) = (rx16(h), ry16(h));
        let imm8 = h & 0xff;
        let op = h >> 11;
        let next = pc.wrapping_add(2);
        match op {
            M16_ADDIUSP => self.wr(rx, sx32((self.g(MIPS_SP) as u32).wrapping_add(imm8 << 2))),
            M16_ADDIUPC => self.wr(rx, sx32((base & !3).wrapping_add(imm8 << 2))),
            M16_B | M16_BEQZ | M16_BNEZ => {
                if SLOT {
                    return self.undef(pc, h);
                }
                let (taken, off) = match op {
                    // 11-bit offset in halfwords.
                    M16_B => (true, ((h << 21) as i32 >> 20) as u32),
                    M16_BEQZ => (self.g(rx) == 0, ((h as i8 as i32) << 1) as u32),
                    _ => (self.g(rx) != 0, ((h as i8 as i32) << 1) as u32),
                };
                self.branch16(taken, next, off);
            }
            M16_SHIFT => self.m16_shift(h & 3, rx, ry, sa3(h >> 2)),
            M16_RRIA => {
                let imm = ((h << 28) as i32 >> 28) as i64;
                let v = if h & 0x10 != 0 {
                    self.g(rx).wrapping_add(imm as u64)
                } else {
                    sx32((self.g(rx) as u32).wrapping_add(imm as u32))
                };
                self.wr(ry, v);
            }
            M16_ADDIU8 => self.wr(rx, sx32((self.g(rx) as u32).wrapping_add(h as i8 as u32))),
            M16_SLTI => self.wr(T8, ((self.g(rx) as i64) < imm8 as i64) as u64),
            M16_SLTIU => self.wr(T8, (self.g(rx) < imm8 as u64) as u64),
            M16_I8 => return self.m16_i8::<SLOT>(h, pc),
            M16_LI => self.wr(rx, imm8 as u64),
            M16_CMPI => self.wr(T8, self.g(rx) ^ imm8 as u64),
            M16_LD | M16_SD | M16_LB | M16_LH | M16_LW | M16_LBU | M16_LHU | M16_LWU | M16_SB | M16_SH | M16_SW => {
                return self.m16_mem(op, rx, ry, (h & 0x1f) * mem_size(op));
            }
            M16_LWSP => return self.load_gpr(rx, (self.g(MIPS_SP) as u32).wrapping_add(imm8 << 2), 4, true),
            M16_SWSP => return self.mstore((self.g(MIPS_SP) as u32).wrapping_add(imm8 << 2), 4, self.g(rx)),
            M16_LWPC => return self.load_gpr(rx, (base & !3).wrapping_add(imm8 << 2), 4, true),
            M16_RRR => {
                let rz = XLAT[((h >> 2) & 7) as usize];
                let (a, b) = (self.g(rx), self.g(ry));
                let v = match h & 3 {
                    RRR_ADDU => sx32((a as u32).wrapping_add(b as u32)),
                    RRR_SUBU => sx32((a as u32).wrapping_sub(b as u32)),
                    RRR_DADDU => a.wrapping_add(b),
                    _ => a.wrapping_sub(b),
                };
                self.wr(rz, v);
            }
            M16_RR => return self.m16_rr::<SLOT>(h, pc),
            M16_I64 => return self.m16_i64(h, base, None),
            // EXTEND and JAL never reach here outside a delay slot.
            _ => return self.undef(pc, h),
        }
        Ok(())
    }

    /// The I8 group: BTEQZ, BTNEZ, SW ra, ADJSP, SAVE/RESTORE, MOV32R, MOVR32.
    fn m16_i8<const SLOT: bool>(&mut self, h: u32, pc: u32) -> Res {
        let sp = self.g(MIPS_SP) as u32;
        match (h >> 8) & 7 {
            f @ (I8_BTEQZ | I8_BTNEZ) => {
                if SLOT {
                    return self.undef(pc, h);
                }
                let taken = (self.g(T8) == 0) == (f == I8_BTEQZ);
                self.branch16(taken, pc.wrapping_add(2), ((h as i8 as i32) << 1) as u32);
            }
            I8_SWRASP => return self.mstore(sp.wrapping_add((h & 0xff) << 2), 4, self.g(MIPS_RA)),
            I8_ADJSP => self.wr(MIPS_SP, sx32(sp.wrapping_add(((h as i8 as i32) << 3) as u32))),
            I8_SVRS => {
                let frame = if h & 0xf == 0 { 128 } else { (h & 0xf) << 3 };
                return self.save_restore(pc, h, h, 0, frame);
            }
            I8_MOV32R => {
                let r32 = ((((h >> 3) & 3) << 3) | ((h >> 5) & 7)) as usize;
                self.wr(r32, self.g(XLAT[(h & 7) as usize]));
            }
            I8_MOVR32 => self.wr(ry16(h), self.g((h & 0x1f) as usize)),
            _ => return self.undef(pc, h),
        }
        Ok(())
    }

    /// The RR group: jumps, compares, shifts by register, logic, HI/LO, CNVT, multiply/divide, BREAK.
    fn m16_rr<const SLOT: bool>(&mut self, h: u32, pc: u32) -> Res {
        let (rx, ry) = (rx16(h), ry16(h));
        let (a, b) = (self.g(rx), self.g(ry));
        let (dst, v) = match h & 0x1f {
            RR_JR => {
                if SLOT {
                    return self.undef(pc, h);
                }
                return self.m16_jr(h, pc);
            }
            RR_SLT => (T8, ((a as i64) < (b as i64)) as u64),
            RR_SLTU => (T8, (a < b) as u64),
            RR_SLLV => (ry, sx32((b as u32) << (a & 31))),
            RR_SRLV => (ry, sx32((b as u32) >> (a & 31))),
            RR_SRAV => (ry, sx32(((b as i32) >> (a & 31)) as u32)),
            RR_BREAK => return Err(self.exit(EXIT_BKPT, pc, (h >> 5) & 0x3f)),
            // DSRL / DSRA ry, sa: the shift amount sits in the rx field.
            RR_DSRL => (ry, b >> sa3(h >> 8)),
            RR_DSRA => (ry, ((b as i64) >> sa3(h >> 8)) as u64),
            RR_CMP => (T8, a ^ b),
            RR_NEG => (rx, sx32(0u32.wrapping_sub(b as u32))),
            RR_AND => (rx, a & b),
            RR_OR => (rx, a | b),
            RR_XOR => (rx, a ^ b),
            RR_NOT => (rx, !b),
            RR_MFHI => (rx, self.mips.hi),
            RR_MFLO => (rx, self.mips.lo),
            RR_CNVT => {
                let v = match (h >> 5) & 7 {
                    CNVT_ZEB => a & 0xff,
                    CNVT_ZEH => a & 0xffff,
                    CNVT_ZEW => a & 0xffff_ffff,
                    CNVT_SEB => a as i8 as i64 as u64,
                    CNVT_SEH => a as i16 as i64 as u64,
                    CNVT_SEW => sx32(a as u32),
                    _ => return self.undef(pc, h),
                };
                (rx, v)
            }
            RR_DSLLV => (ry, b << (a & 63)),
            RR_DSRLV => (ry, b >> (a & 63)),
            RR_DSRAV => (ry, ((b as i64) >> (a & 63)) as u64),
            f @ RR_MULT..=RR_DDIVU => {
                self.muldiv(f, a, b);
                return Ok(());
            }
            // SDBBP (EJTAG) and reserved functions.
            _ => return self.undef(pc, h),
        };
        self.wr(dst, v);
        Ok(())
    }
}
