//! MIPS loads and stores: aligned accesses (misaligned ones exit EXIT_ALIGN, checked before translation as the
//! address error precedes the TLB check on hardware), the unaligned-pair instructions LWL/LWR/SWL/SWR and
//! LDL/LDR/SDL/SDR (little-endian), LL/SC, LLD/SCD and the CP1 loads and stores.
//!
//! Aligned accesses never cross a page, and the unaligned-pair instructions touch only the aligned unit containing
//! the address, so one translation per access is enough. Every helper translates before it changes anything.

use super::consts::*;
use super::{rs, rt, sx32};
use crate::abi::*;
use crate::cpu::{Core, Res, Stop};

impl Core {
    /// Effective address of an I-format load/store: rs + sign-extended offset (32-bit addressing).
    #[inline(always)]
    fn ea(&self, insn: u32) -> u32 {
        (self.g(rs(insn)) as u32).wrapping_add(insn as i16 as u32)
    }

    /// Aligned load of `size` (1, 2, 4 or 8) bytes, zero-extended.
    #[inline(always)]
    pub(super) fn mload(&mut self, addr: u32, size: u32) -> Result<u64, Stop> {
        if addr & (size - 1) != 0 {
            return Err(self.misaligned(addr, 0));
        }
        let p = self.rp(addr)?;
        // SAFETY: an aligned access of at most 8 bytes lies inside the valid page p points into.
        Ok(unsafe {
            match size {
                1 => p.read() as u64,
                2 => u16::from_le((p as *const u16).read_unaligned()) as u64,
                4 => u32::from_le((p as *const u32).read_unaligned()) as u64,
                _ => u64::from_le((p as *const u64).read_unaligned()),
            }
        })
    }

    /// Aligned store of the low `size` (1, 2, 4 or 8) bytes of v.
    #[inline(always)]
    pub(super) fn mstore(&mut self, addr: u32, size: u32, v: u64) -> Res {
        if addr & (size - 1) != 0 {
            return Err(self.misaligned(addr, FAULT_WRITE));
        }
        let p = self.wp(addr)?;
        // SAFETY: an aligned access of at most 8 bytes lies inside the valid page p points into.
        unsafe {
            match size {
                1 => p.write(v as u8),
                2 => (p as *mut u16).write_unaligned((v as u16).to_le()),
                4 => (p as *mut u32).write_unaligned((v as u32).to_le()),
                _ => (p as *mut u64).write_unaligned(v.to_le()),
            }
        }
        Ok(())
    }

    /// LB/LH/LW/LD (signed) or LBU/LHU/LWU (unsigned) into GPR rt.
    #[inline(always)]
    pub(super) fn load_gpr(&mut self, rt: usize, addr: u32, size: u32, signed: bool) -> Res {
        let v = self.mload(addr, size)?;
        let v = if !signed {
            v
        } else {
            match size {
                1 => v as i8 as i64 as u64,
                2 => v as i16 as i64 as u64,
                4 => sx32(v as u32),
                _ => v,
            }
        };
        self.wr(rt, v);
        Ok(())
    }

    /// The aligned unit of `size` (4 or 8) bytes containing addr, for read-modify-write by the unaligned-pair
    /// instructions. Translates addr itself, so a fault reports the instruction's address.
    #[inline(always)]
    fn unit_ptr(&mut self, addr: u32, size: u32, write: bool) -> Result<*mut u8, Stop> {
        let p = if write { self.wp(addr)? } else { self.rp(addr)? };
        // SAFETY: the aligned unit lies in the same valid page, addr & (size - 1) bytes earlier.
        Ok(unsafe { p.sub((addr & (size - 1)) as usize) })
    }

    /// LWL/LWR/LDL/LDR: merges part of the aligned unit into GPR rt.
    fn load_part(&mut self, op: u32, rt: usize, addr: u32) -> Res {
        let old = self.g(rt);
        let v = if op == OP_LWL || op == OP_LWR {
            let p = self.unit_ptr(addr, 4, false)?;
            // SAFETY: p is an aligned word inside a valid page.
            let w = u32::from_le(unsafe { (p as *const u32).read_unaligned() });
            let o = old as u32;
            let merged = if op == OP_LWL {
                // The bytes from the aligned word up to addr become the most significant bytes.
                let sh = 8 * (3 - (addr & 3));
                (w << sh) | (o & ((1u32 << sh) - 1))
            } else {
                // The bytes from addr to the end of the word become the least significant bytes.
                let sh = 8 * (addr & 3);
                (w >> sh) | (o & !(u32::MAX >> sh))
            };
            sx32(merged)
        } else {
            let p = self.unit_ptr(addr, 8, false)?;
            // SAFETY: p is an aligned doubleword inside a valid page.
            let d = u64::from_le(unsafe { (p as *const u64).read_unaligned() });
            if op == OP_LDL {
                let sh = 8 * (7 - (addr & 7));
                (d << sh) | (old & ((1u64 << sh) - 1))
            } else {
                let sh = 8 * (addr & 7);
                (d >> sh) | (old & !(u64::MAX >> sh))
            }
        };
        self.wr(rt, v);
        Ok(())
    }

    /// SWL/SWR/SDL/SDR: stores part of GPR v into the aligned unit.
    fn store_part(&mut self, op: u32, v: u64, addr: u32) -> Res {
        if op == OP_SWL || op == OP_SWR {
            let p = self.unit_ptr(addr, 4, true)? as *mut u32;
            // SAFETY: p is an aligned word inside a valid, writable page.
            let w = u32::from_le(unsafe { p.read_unaligned() });
            let v = v as u32;
            let new = if op == OP_SWL {
                // The most significant bytes of v go to the aligned word up to addr.
                let sh = 8 * (3 - (addr & 3));
                let mask = u32::MAX >> sh;
                (w & !mask) | (v >> sh)
            } else {
                // The least significant bytes of v go to addr up to the end of the word.
                let sh = 8 * (addr & 3);
                (w & !(u32::MAX << sh)) | (v << sh)
            };
            // SAFETY: as above.
            unsafe { p.write_unaligned(new.to_le()) };
        } else {
            let p = self.unit_ptr(addr, 8, true)? as *mut u64;
            // SAFETY: p is an aligned doubleword inside a valid, writable page.
            let d = u64::from_le(unsafe { p.read_unaligned() });
            let new = if op == OP_SDL {
                let sh = 8 * (7 - (addr & 7));
                (d & !(u64::MAX >> sh)) | (v >> sh)
            } else {
                let sh = 8 * (addr & 7);
                (d & !(u64::MAX << sh)) | (v << sh)
            };
            // SAFETY: as above.
            unsafe { p.write_unaligned(new.to_le()) };
        }
        Ok(())
    }

    /// SC/SCD: stores only while LLbit is set; rt gets 1 on success, 0 on failure. Alignment and translation are
    /// checked either way.
    fn store_conditional(&mut self, rt: usize, addr: u32, size: u32) -> Res {
        if addr & (size - 1) != 0 {
            return Err(self.misaligned(addr, FAULT_WRITE));
        }
        let p = self.wp(addr)?;
        let ok = self.mips.llbit;
        if ok {
            let v = self.g(rt);
            // SAFETY: an aligned access inside the valid, writable page p points into.
            unsafe {
                if size == 4 {
                    (p as *mut u32).write_unaligned((v as u32).to_le());
                } else {
                    (p as *mut u64).write_unaligned(v.to_le());
                }
            }
        }
        self.mips.llbit = false;
        self.wr(rt, ok as u64);
        Ok(())
    }

    /// Every load/store opcode, plus CACHE (privileged: UNDEF) and PREF (a hint: no-op).
    #[inline(always)]
    pub(super) fn mem_op(&mut self, insn: u32, pc: u32) -> Res {
        let rt = rt(insn);
        let addr = self.ea(insn);
        let op = insn >> 26;
        match op {
            OP_LB => self.load_gpr(rt, addr, 1, true),
            OP_LH => self.load_gpr(rt, addr, 2, true),
            OP_LW => self.load_gpr(rt, addr, 4, true),
            OP_LD => self.load_gpr(rt, addr, 8, true),
            OP_LBU => self.load_gpr(rt, addr, 1, false),
            OP_LHU => self.load_gpr(rt, addr, 2, false),
            OP_LWU => self.load_gpr(rt, addr, 4, false),
            OP_SB => self.mstore(addr, 1, self.g(rt)),
            OP_SH => self.mstore(addr, 2, self.g(rt)),
            OP_SW => self.mstore(addr, 4, self.g(rt)),
            OP_SD => self.mstore(addr, 8, self.g(rt)),
            OP_LWL | OP_LWR | OP_LDL | OP_LDR => self.load_part(op, rt, addr),
            OP_SWL | OP_SWR | OP_SDL | OP_SDR => self.store_part(op, self.g(rt), addr),
            OP_LL | OP_LLD => {
                let size = if op == OP_LL { 4 } else { 8 };
                self.load_gpr(rt, addr, size, true)?;
                self.mips.llbit = true;
                Ok(())
            }
            OP_SC => self.store_conditional(rt, addr, 4),
            OP_SCD => self.store_conditional(rt, addr, 8),
            OP_LWC1 => {
                let v = self.mload(addr, 4)?;
                self.write_s(rt, v as u32);
                Ok(())
            }
            OP_LDC1 => {
                let v = self.mload(addr, 8)?;
                self.write_d(rt, v);
                Ok(())
            }
            OP_SWC1 => self.mstore(addr, 4, self.read_s(rt) as u64),
            OP_SDC1 => self.mstore(addr, 8, self.read_d(rt)),
            OP_PREF => Ok(()),
            // CACHE (privileged), the COP2 loads/stores and reserved opcodes.
            _ => self.undef(pc, insn),
        }
    }
}
