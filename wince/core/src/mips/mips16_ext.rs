//! MIPS16e: EXTEND-prefixed instructions, SAVE/RESTORE and the MIPS16 64-bit (I64) group.

use super::consts::*;
use super::mips16::{T8, rx16, ry16};
use super::sx32;
use crate::abi::*;
use crate::cpu::{Core, Res};

/// aregs field of SAVE/RESTORE -> (argument registers stored in the caller's frame, static registers saved);
/// None = reserved. Encoding as in the MIPS16e specification (args << 2 | statics, 0b1011 = four statics,
/// 0b1110 = four arguments).
const AREGS: [Option<(u32, u32)>; 16] = [
    Some((0, 0)),
    Some((0, 1)),
    Some((0, 2)),
    Some((0, 3)),
    Some((1, 0)),
    Some((1, 1)),
    Some((1, 2)),
    Some((1, 3)),
    Some((2, 0)),
    Some((2, 1)),
    Some((2, 2)),
    Some((0, 4)),
    Some((3, 0)),
    Some((3, 1)),
    Some((4, 0)),
    None,
];
/// xsregs = n saves the first n of s2..s7, s8 (stored from the last one down).
const XSREGS: [usize; 7] = [18, 19, 20, 21, 22, 23, 30];
const S0: usize = 16;
const S1: usize = 17;
const A3: usize = 7;
/// Most words SAVE/RESTORE transfer: 4 arguments (or statics), ra, 7 extra statics, s0, s1.
const SVRS_MAX: usize = 14;

impl Core {
    /// An EXTEND at pc followed by the instruction it extends (4 bytes in all).
    pub(super) fn m16_extended(&mut self, pc: u32, ext: u32) -> Res {
        let h = self.fetch16(pc.wrapping_add(2))?;
        let insn = (ext << 16) | h;
        let op = h >> 11;
        let (rx, ry) = (rx16(h), ry16(h));
        // imm[15:11] = EXTEND bits 4..0, imm[10:5] = EXTEND bits 10..5, imm[4:0] = instruction bits 4..0.
        let imm = ((ext & 0x1f) << 11) | (ext & 0x7e0) | (h & 0x1f);
        let simm = imm as u16 as i16 as i32 as u32;
        let next = pc.wrapping_add(4);
        let sp = self.g(MIPS_SP) as u32;
        self.mips.pc = next;
        match op {
            M16_ADDIUSP => self.wr(rx, sx32(sp.wrapping_add(simm))),
            M16_ADDIUPC => self.wr(rx, sx32((pc & !3).wrapping_add(simm))),
            M16_B => self.branch16(true, next, simm << 1),
            M16_BEQZ => self.branch16(self.g(rx) == 0, next, simm << 1),
            M16_BNEZ => self.branch16(self.g(rx) != 0, next, simm << 1),
            M16_SHIFT => {
                // sa[4:0] in EXTEND bits 10..6, and for DSLL sa[5] in EXTEND bit 5.
                let s = ((ext >> 6) & 0x1f) | if h & 3 == 1 { ((ext >> 5) & 1) << 5 } else { 0 };
                self.m16_shift(h & 3, rx, ry, s);
            }
            M16_RRIA => {
                // 15-bit immediate: imm[14:11] = EXTEND bits 3..0, imm[10:4] = EXTEND bits 10..4.
                let imm15 = ((ext & 0xf) << 11) | (((ext >> 4) & 0x7f) << 4) | (h & 0xf);
                let imm = ((imm15 << 17) as i32 >> 17) as i64;
                let v = if h & 0x10 != 0 {
                    self.g(rx).wrapping_add(imm as u64)
                } else {
                    sx32((self.g(rx) as u32).wrapping_add(imm as u32))
                };
                self.wr(ry, v);
            }
            M16_ADDIU8 => self.wr(rx, sx32((self.g(rx) as u32).wrapping_add(simm))),
            M16_SLTI => self.wr(T8, ((self.g(rx) as i64) < simm as i32 as i64) as u64),
            M16_SLTIU => self.wr(T8, (self.g(rx) < simm as i32 as i64 as u64) as u64),
            M16_I8 => match (h >> 8) & 7 {
                I8_BTEQZ => self.branch16(self.g(T8) == 0, next, simm << 1),
                I8_BTNEZ => self.branch16(self.g(T8) != 0, next, simm << 1),
                I8_SWRASP => return self.mstore(sp.wrapping_add(simm), 4, self.g(MIPS_RA)),
                I8_ADJSP => self.wr(MIPS_SP, sx32(sp.wrapping_add(simm))),
                I8_SVRS => {
                    let frame = ((((ext >> 4) & 0xf) << 4) | (h & 0xf)) << 3;
                    return self.save_restore(pc, insn, h, ext, frame);
                }
                _ => return self.undef(pc, insn),
            },
            // LI and CMPI zero-extend their 16-bit immediate.
            M16_LI => self.wr(rx, imm as u64),
            M16_CMPI => self.wr(T8, self.g(rx) ^ imm as u64),
            M16_LD | M16_SD | M16_LB | M16_LH | M16_LW | M16_LBU | M16_LHU | M16_LWU | M16_SB | M16_SH | M16_SW => {
                return self.m16_mem(op, rx, ry, simm);
            }
            M16_LWSP => return self.load_gpr(rx, sp.wrapping_add(simm), 4, true),
            M16_SWSP => return self.mstore(sp.wrapping_add(simm), 4, self.g(rx)),
            M16_LWPC => return self.load_gpr(rx, (pc & !3).wrapping_add(simm), 4, true),
            M16_I64 => return self.m16_i64(h, pc, Some(simm)),
            // RRR, RR, JAL and a second EXTEND cannot be extended.
            _ => return self.undef(pc, insn),
        }
        Ok(())
    }

    /// The I64 group; `ext` is the sign-extended 16-bit immediate of the extended form (used unscaled). base is the
    /// PC for LDPC / DADDIUPC.
    pub(super) fn m16_i64(&mut self, h: u32, base: u32, ext: Option<u32>) -> Res {
        let ry = ry16(h);
        let off5 = h & 0x1f;
        let sp = self.g(MIPS_SP);
        let sp32 = sp as u32;
        match (h >> 8) & 7 {
            I64_LDSP => self.load_gpr(ry, sp32.wrapping_add(ext.unwrap_or(off5 << 3)), 8, true),
            I64_SDSP => self.mstore(sp32.wrapping_add(ext.unwrap_or(off5 << 3)), 8, self.g(ry)),
            I64_SDRASP => self.mstore(sp32.wrapping_add(ext.unwrap_or((h & 0xff) << 3)), 8, self.g(MIPS_RA)),
            I64_DADJSP => {
                let off = ext.unwrap_or(((h as i8 as i32) << 3) as u32);
                self.wr(MIPS_SP, sp.wrapping_add(off as i32 as i64 as u64));
                Ok(())
            }
            I64_LDPC => self.load_gpr(ry, (base & !7).wrapping_add(ext.unwrap_or(off5 << 3)), 8, true),
            I64_DADDIU5 => {
                let off = ext.unwrap_or(((h << 27) as i32 >> 27) as u32);
                self.wr(ry, self.g(ry).wrapping_add(off as i32 as i64 as u64));
                Ok(())
            }
            I64_DADDIUPC => {
                let off = ext.unwrap_or(off5 << 2);
                self.wr(ry, sx32(base & !3).wrapping_add(off as i32 as i64 as u64));
                Ok(())
            }
            _ => {
                // DADDIUSP
                let off = ext.unwrap_or(off5 << 2);
                self.wr(ry, sp.wrapping_add(off as i32 as i64 as u64));
                Ok(())
            }
        }
    }

    /// SAVE / RESTORE. h is the instruction (SAVE, ra, s0, s1 bits), ext the EXTEND word (xsregs in bits 10..8,
    /// aregs in bits 3..0; 0 for the short form), frame the frame size in bytes. SAVE stores the argument registers
    /// at sp + 0, 4, ... and then ra, the extra statics, s1, s0 and the static argument registers (a3 down) below
    /// sp, and lowers sp by frame; RESTORE loads the same words below sp + frame (not the arguments) and raises sp.
    /// Every word is translated before anything is transferred.
    pub(super) fn save_restore(&mut self, pc: u32, insn: u32, h: u32, ext: u32, frame: u32) -> Res {
        let save = h & SVRS_SAVE != 0;
        let Some((args, statics)) = AREGS[(ext & 0xf) as usize] else {
            return self.undef(pc, insn);
        };
        let xsregs = ((ext >> 8) & 7) as usize;
        let sp = self.g(MIPS_SP) as u32;
        if sp & 3 != 0 {
            return Err(self.misaligned(sp, if save { FAULT_WRITE } else { 0 }));
        }
        let mut slots = [(0u32, 0usize); SVRS_MAX];
        let mut n = 0;
        if save {
            for k in 0..args as usize {
                slots[n] = (sp.wrapping_add(4 * k as u32), MIPS_A0 + k);
                n += 1;
            }
        }
        let mut regs = [0usize; SVRS_MAX];
        let mut m = 0;
        if h & SVRS_RA != 0 {
            regs[m] = MIPS_RA;
            m += 1;
        }
        for k in (0..xsregs).rev() {
            regs[m] = XSREGS[k];
            m += 1;
        }
        if h & SVRS_S1 != 0 {
            regs[m] = S1;
            m += 1;
        }
        if h & SVRS_S0 != 0 {
            regs[m] = S0;
            m += 1;
        }
        for k in 0..statics as usize {
            regs[m] = A3 - k;
            m += 1;
        }
        let mut at = if save { sp } else { sp.wrapping_add(frame) };
        for &r in &regs[..m] {
            at = at.wrapping_sub(4);
            slots[n] = (at, r);
            n += 1;
        }
        if let Some(&(a, _)) = slots[..n].iter().find(|&&(a, _)| !self.mem.probe(a, save)) {
            return Err(self.dfault(a, save));
        }
        for &(a, r) in &slots[..n] {
            if save {
                self.mstore(a, 4, self.g(r))?;
            } else {
                self.load_gpr(r, a, 4, true)?;
            }
        }
        let new_sp = if save { sp.wrapping_sub(frame) } else { sp.wrapping_add(frame) };
        self.wr(MIPS_SP, sx32(new_sp));
        Ok(())
    }
}
