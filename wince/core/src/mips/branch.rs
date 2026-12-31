//! MIPS32 branches and jumps with their delay slots (see mod.rs for how a branch and its slot form one step).

use super::consts::*;
use super::{btarget, rd, rs, rt, sx32};
use crate::abi::*;
use crate::cpu::{Core, Res};

/// REGIMM branch rt field: bit 0 = branch on >= 0 (else < 0), bit 1 = likely, bit 4 = and link.
const RI_GEZ_BIT: u32 = 1 << 0;
const RI_LIKELY_BIT: u32 = 1 << 1;
const RI_LINK_BIT: u32 = 1 << 4;

impl Core {
    /// Executes the delay slot at pc + 4. Not inlined: it is the only caller of exec::<true>.
    #[inline(never)]
    fn slot32(&mut self, pc: u32) -> Res {
        let at = pc.wrapping_add(4);
        let insn = self.fetch32(at)?;
        self.exec::<true>(insn, at)
    }

    /// A taken branch: runs the delay slot, then moves to target in ISA mode m16.
    #[inline(always)]
    fn take32(&mut self, pc: u32, target: u32, m16: bool) -> Res {
        self.slot32(pc)?;
        self.mips.pc = target;
        self.mips.m16 = m16;
        Ok(())
    }

    /// A conditional branch: a likely branch that is not taken annuls its delay slot.
    #[inline(always)]
    fn cond32(&mut self, pc: u32, taken: bool, target: u32, likely: bool) -> Res {
        if taken {
            return self.take32(pc, target, false);
        }
        if !likely {
            self.slot32(pc)?;
        }
        self.mips.pc = pc.wrapping_add(8);
        Ok(())
    }

    /// Writes `link` to rd, runs `rest` and puts rd back if it exits, so an exit in the slot leaves no trace.
    #[inline(always)]
    pub(super) fn linked(&mut self, rd: usize, link: u64, rest: impl FnOnce(&mut Core) -> Res) -> Res {
        let old = self.mips.gpr[rd];
        self.wr(rd, link);
        let r = rest(self);
        if r.is_err() {
            self.mips.gpr[rd] = old;
        }
        r
    }

    /// J, JAL, JALX (JALX toggles the ISA mode into MIPS16e).
    #[inline(always)]
    pub(super) fn jump(&mut self, insn: u32, pc: u32) -> Res {
        let target = (pc.wrapping_add(4) & JUMP_REGION) | ((insn & JUMP_INDEX) << 2);
        match insn >> 26 {
            OP_J => self.take32(pc, target, false),
            OP_JAL => self.linked(MIPS_RA, sx32(pc.wrapping_add(8)), |c| c.take32(pc, target, false)),
            _ => self.linked(MIPS_RA, sx32(pc.wrapping_add(8)), |c| c.take32(pc, target, true)),
        }
    }

    /// JR and JALR: bit 0 of the target selects the ISA mode (1 = MIPS16e).
    #[inline(always)]
    pub(super) fn jump_reg(&mut self, insn: u32, pc: u32, link: bool) -> Res {
        let t = self.g(rs(insn)) as u32;
        if link {
            self.linked(rd(insn), sx32(pc.wrapping_add(8)), |c| c.take32(pc, t & !1, t & 1 != 0))
        } else {
            self.take32(pc, t & !1, t & 1 != 0)
        }
    }

    /// BEQ, BNE, BLEZ, BGTZ and their likely forms (64-bit comparisons).
    #[inline(always)]
    pub(super) fn branch_cmp(&mut self, insn: u32, pc: u32) -> Res {
        let a = self.g(rs(insn));
        let op = insn >> 26;
        let taken = match op {
            OP_BEQ | OP_BEQL => a == self.g(rt(insn)),
            OP_BNE | OP_BNEL => a != self.g(rt(insn)),
            OP_BLEZ | OP_BLEZL => (a as i64) <= 0,
            _ => (a as i64) > 0,
        };
        self.cond32(pc, taken, btarget(pc, insn), op >= OP_BEQL)
    }

    /// BLTZ, BGEZ, BLTZL, BGEZL, BLTZAL, BGEZAL, BLTZALL, BGEZALL. The and-link forms link whether or not the
    /// branch is taken.
    #[inline(always)]
    pub(super) fn branch_regimm(&mut self, insn: u32, pc: u32) -> Res {
        let f = rt(insn) as u32;
        let neg = (self.g(rs(insn)) as i64) < 0;
        let taken = if f & RI_GEZ_BIT != 0 { !neg } else { neg };
        let likely = f & RI_LIKELY_BIT != 0;
        let target = btarget(pc, insn);
        if f & RI_LINK_BIT != 0 {
            self.linked(MIPS_RA, sx32(pc.wrapping_add(8)), |c| c.cond32(pc, taken, target, likely))
        } else {
            self.cond32(pc, taken, target, likely)
        }
    }

    /// BC1F, BC1T, BC1FL, BC1TL on condition code cc (MIPS IV: 0..7).
    #[inline(always)]
    pub(super) fn bc1<const SLOT: bool>(&mut self, insn: u32, pc: u32) -> Res {
        if SLOT {
            return self.undef(pc, insn);
        }
        let cc = (insn >> BC_CC_SHIFT) & 7;
        let taken = self.fcc(cc) == (insn & BC_TF != 0);
        self.cond32(pc, taken, btarget(pc, insn), insn & BC_ND != 0)
    }
}
