//! Instruction fetch (with instructions that straddle two pages), immediates, ModRM/SIB decoding, register access.

use super::MAX_INSN_LEN;
use crate::abi::*;
use crate::cpu::{Core, Res, Stop};
use crate::mem::CodePage;

/// A decoded r/m operand: a register number or a linear address (segment base included).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Rm {
    R(usize),
    M(u32),
}

impl Core {
    /// Makes the bytes at eip readable through fb() and friends. Exits on a trap page or a non-executable page.
    #[inline(always)]
    pub(crate) fn x_fetch_begin(&mut self, eip: u32) -> Res {
        if eip & !PAGE_MASK != self.mem.code_tag {
            self.x86_code_miss(eip)?;
        }
        self.x86.cur = eip;
        self.x86.ipos = 0;
        let off = eip & PAGE_MASK;
        if off <= PAGE_SIZE - MAX_INSN_LEN {
            // SAFETY: code_host is the base of a valid page and off + MAX_INSN_LEN <= PAGE_SIZE.
            self.x86.ib = unsafe { self.mem.code_host.add(off as usize) };
            self.x86.ilim = MAX_INSN_LEN;
            Ok(())
        } else {
            self.x_fetch_straddle(eip);
            Ok(())
        }
    }

    #[cold]
    #[inline(never)]
    fn x86_code_miss(&mut self, pc: u32) -> Res {
        match self.mem.code_fill(pc) {
            CodePage::Ok => Ok(()),
            CodePage::Trap => Err(self.exit(EXIT_TRAP, pc, 0)),
            CodePage::Fault => Err(self.exit(EXIT_FAULT, pc, FAULT_EXEC)),
        }
    }

    /// The instruction may continue on the next page: copy what is there into ibuf. If the next page cannot be
    /// executed, ilim stops at the page end and fetching past it exits (fetch_past).
    #[cold]
    #[inline(never)]
    fn x_fetch_straddle(&mut self, eip: u32) {
        let off = eip & PAGE_MASK;
        let n0 = (PAGE_SIZE - off) as usize;
        let mut buf = [0u8; 16];
        // SAFETY: code_host is the base of a valid page and off + n0 == PAGE_SIZE.
        let first = unsafe { core::slice::from_raw_parts(self.mem.code_host.add(off as usize), n0) };
        buf[..n0].copy_from_slice(first);
        let next = (eip & !PAGE_MASK).wrapping_add(PAGE_SIZE);
        let mut lim = n0 as u32;
        if let CodePage::Ok = self.mem.code_fill(next) {
            let n1 = MAX_INSN_LEN as usize - n0;
            // SAFETY: code_host is the base of a valid page and n1 < PAGE_SIZE.
            let second = unsafe { core::slice::from_raw_parts(self.mem.code_host, n1) };
            buf[n0..n0 + n1].copy_from_slice(second);
            lim = MAX_INSN_LEN;
        }
        self.x86.ibuf = buf;
        self.x86.ib = self.x86.ibuf.as_ptr();
        self.x86.ilim = lim;
    }

    /// Fetching beyond the available bytes: an over-long instruction or a straddle into a bad page.
    #[cold]
    #[inline(never)]
    fn x_fetch_past(&mut self) -> Stop {
        let cur = self.x86.cur;
        if self.x86.ilim >= MAX_INSN_LEN {
            let w = self.x_insn_word();
            return self.exit(EXIT_UNDEF, cur, w);
        }
        let next = (cur & !PAGE_MASK).wrapping_add(PAGE_SIZE);
        self.exit(EXIT_FAULT, next, FAULT_EXEC)
    }

    /// The first 4 bytes of the current instruction (0 where not fetchable).
    pub(crate) fn x_insn_word(&self) -> u32 {
        let mut w = 0u32;
        for i in 0..4u32.min(self.x86.ilim) {
            // SAFETY: i < ilim bytes are readable at ib.
            w |= (unsafe { *self.x86.ib.add(i as usize) } as u32) << (8 * i);
        }
        w
    }

    /// EXIT_UNDEF for the current instruction.
    #[cold]
    #[inline(never)]
    pub(crate) fn x_undef(&mut self) -> Res {
        let w = self.x_insn_word();
        Err(self.exit(EXIT_UNDEF, self.x86.cur, w))
    }

    /// Next instruction byte.
    #[inline(always)]
    pub(crate) fn x_fb(&mut self) -> Result<u32, Stop> {
        let p = self.x86.ipos;
        if p >= self.x86.ilim {
            return Err(self.x_fetch_past());
        }
        self.x86.ipos = p + 1;
        // SAFETY: p < ilim bytes are readable at ib.
        Ok(unsafe { *self.x86.ib.add(p as usize) } as u32)
    }

    /// Next 16-bit immediate.
    #[inline(always)]
    pub(crate) fn x_fw(&mut self) -> Result<u32, Stop> {
        let p = self.x86.ipos;
        if p + 2 > self.x86.ilim {
            return Err(self.x_fetch_past());
        }
        self.x86.ipos = p + 2;
        // SAFETY: p + 2 <= ilim bytes are readable at ib.
        Ok(u16::from_le(unsafe { (self.x86.ib.add(p as usize) as *const u16).read_unaligned() }) as u32)
    }

    /// Next 32-bit immediate.
    #[inline(always)]
    pub(crate) fn x_fd(&mut self) -> Result<u32, Stop> {
        let p = self.x86.ipos;
        if p + 4 > self.x86.ilim {
            return Err(self.x_fetch_past());
        }
        self.x86.ipos = p + 4;
        // SAFETY: p + 4 <= ilim bytes are readable at ib.
        Ok(u32::from_le(unsafe { (self.x86.ib.add(p as usize) as *const u32).read_unaligned() }))
    }

    /// Immediate of sz bytes (1, 2 or 4), zero-extended.
    #[inline(always)]
    pub(crate) fn x_fimm(&mut self, sz: u32) -> Result<u32, Stop> {
        match sz {
            1 => self.x_fb(),
            2 => self.x_fw(),
            _ => self.x_fd(),
        }
    }

    /// Sign-extended 8-bit immediate.
    #[inline(always)]
    pub(crate) fn x_fsb(&mut self) -> Result<u32, Stop> {
        Ok(self.x_fb()? as i8 as u32)
    }

    /// Operand size of a full-size operand: 2 with the 0x66 prefix, else 4.
    #[inline(always)]
    pub(crate) fn x_osz(&self) -> u32 {
        if self.x86.o16 { 2 } else { 4 }
    }

    /// ModRM (+ SIB + displacement): (reg field, r/m operand). Memory operands include the segment base.
    #[inline(always)]
    pub(crate) fn x_modrm(&mut self) -> Result<(usize, Rm), Stop> {
        let m = self.x_fb()?;
        let reg = ((m >> 3) & 7) as usize;
        let md = m >> 6;
        let rm = m & 7;
        if md == 3 {
            return Ok((reg, Rm::R(rm as usize)));
        }
        let ea = self.x_ea32(md, rm)?;
        Ok((reg, Rm::M(ea.wrapping_add(self.x86.seg))))
    }

    /// 32-bit effective address (offset) of mod (0..2) and r/m.
    #[inline(always)]
    fn x_ea32(&mut self, md: u32, rm: u32) -> Result<u32, Stop> {
        let base = if rm == 4 {
            let s = self.x_fb()?;
            let idx = ((s >> 3) & 7) as usize;
            let b = s & 7;
            let index = if idx == 4 { 0 } else { self.x86.r[idx] << (s >> 6) };
            let base = if b == 5 && md == 0 { self.x_fd()? } else { self.x86.r[b as usize] };
            base.wrapping_add(index)
        } else if rm == 5 && md == 0 {
            return self.x_fd();
        } else {
            self.x86.r[rm as usize]
        };
        Ok(match md {
            0 => base,
            1 => base.wrapping_add(self.x_fsb()?),
            _ => base.wrapping_add(self.x_fd()?),
        })
    }

    // ───────────── registers ─────────────

    /// Register i at size sz: 8-bit registers 0..3 are AL..BL, 4..7 are AH..BH.
    #[inline(always)]
    pub(crate) fn x_getr(&self, i: usize, sz: u32) -> u32 {
        match sz {
            4 => self.x86.r[i],
            2 => self.x86.r[i] & 0xFFFF,
            _ => {
                if i < 4 {
                    self.x86.r[i] & 0xFF
                } else {
                    (self.x86.r[i - 4] >> 8) & 0xFF
                }
            }
        }
    }

    #[inline(always)]
    pub(crate) fn x_setr(&mut self, i: usize, sz: u32, v: u32) {
        match sz {
            4 => self.x86.r[i] = v,
            2 => self.x86.r[i] = (self.x86.r[i] & 0xFFFF_0000) | (v & 0xFFFF),
            _ => {
                if i < 4 {
                    self.x86.r[i] = (self.x86.r[i] & !0xFF) | (v & 0xFF);
                } else {
                    self.x86.r[i - 4] = (self.x86.r[i - 4] & !0xFF00) | ((v & 0xFF) << 8);
                }
            }
        }
    }

    /// Reads an r/m operand.
    #[inline(always)]
    pub(crate) fn x_rd_rm(&mut self, rm: Rm, sz: u32) -> Result<u32, Stop> {
        match rm {
            Rm::R(i) => Ok(self.x_getr(i, sz)),
            Rm::M(a) => self.x_rd(a, sz),
        }
    }

    /// Writes an r/m operand.
    #[inline(always)]
    pub(crate) fn x_wr_rm(&mut self, rm: Rm, sz: u32, v: u32) -> Res {
        match rm {
            Rm::R(i) => {
                self.x_setr(i, sz, v);
                Ok(())
            }
            Rm::M(a) => self.x_wr(a, sz, v),
        }
    }

    /// Relative branch: the next EIP becomes (address of the next instruction) + rel.
    #[inline(always)]
    pub(crate) fn x_jump_rel(&mut self, rel: u32) {
        self.x86.ipos = self.x86.ipos.wrapping_add(rel);
    }

    /// Absolute branch.
    #[inline(always)]
    pub(crate) fn x_jump_abs(&mut self, target: u32) {
        self.x86.ipos = target.wrapping_sub(self.x86.cur);
    }

    /// Address of the next instruction (valid once all of the instruction's bytes are fetched).
    #[inline(always)]
    pub(crate) fn x_next_eip(&self) -> u32 {
        self.x86.cur.wrapping_add(self.x86.ipos)
    }
}
