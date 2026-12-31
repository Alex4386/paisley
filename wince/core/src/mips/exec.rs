//! MIPS32/MIPS IV decode: the primary opcode dispatch and the immediate-operand instructions.

use super::consts::*;
use super::{rs, rt, simm, sx32};
use crate::abi::*;
use crate::cpu::{Core, Res};

impl Core {
    /// Executes one 32-bit instruction at pc. PC already holds pc + 4. SLOT = the instruction is in a delay slot
    /// (branches there are UNPREDICTABLE and exit with EXIT_UNDEF). Every exit happens before any state changes.
    #[inline(always)]
    pub(super) fn exec<const SLOT: bool>(&mut self, insn: u32, pc: u32) -> Res {
        let rs = rs(insn);
        let rt = rt(insn);
        match insn >> 26 {
            OP_SPECIAL => self.special::<SLOT>(insn, pc),
            OP_REGIMM => self.regimm::<SLOT>(insn, pc),
            OP_J | OP_JAL | OP_JALX => {
                if SLOT {
                    return self.undef(pc, insn);
                }
                self.jump(insn, pc)
            }
            OP_BEQ..=OP_BGTZ | OP_BEQL..=OP_BGTZL => {
                if SLOT {
                    return self.undef(pc, insn);
                }
                self.branch_cmp(insn, pc)
            }
            OP_ADDI => match (self.g(rs) as i32).checked_add(insn as i16 as i32) {
                Some(v) => {
                    self.wr(rt, sx32(v as u32));
                    Ok(())
                }
                None => self.arith(pc, ARITH_OVERFLOW),
            },
            OP_ADDIU => {
                self.wr(rt, sx32((self.g(rs) as u32).wrapping_add(insn as i16 as u32)));
                Ok(())
            }
            OP_SLTI => {
                self.wr(rt, ((self.g(rs) as i64) < simm(insn)) as u64);
                Ok(())
            }
            OP_SLTIU => {
                self.wr(rt, (self.g(rs) < simm(insn) as u64) as u64);
                Ok(())
            }
            OP_ANDI => {
                self.wr(rt, self.g(rs) & (insn & 0xffff) as u64);
                Ok(())
            }
            OP_ORI => {
                self.wr(rt, self.g(rs) | (insn & 0xffff) as u64);
                Ok(())
            }
            OP_XORI => {
                self.wr(rt, self.g(rs) ^ (insn & 0xffff) as u64);
                Ok(())
            }
            OP_LUI => {
                self.wr(rt, sx32(insn << 16));
                Ok(())
            }
            OP_DADDI => match (self.g(rs) as i64).checked_add(simm(insn)) {
                Some(v) => {
                    self.wr(rt, v as u64);
                    Ok(())
                }
                None => self.arith(pc, ARITH_OVERFLOW),
            },
            OP_DADDIU => {
                self.wr(rt, self.g(rs).wrapping_add(simm(insn) as u64));
                Ok(())
            }
            OP_COP1 => self.cop1::<SLOT>(insn, pc),
            OP_COP1X => self.cop1x(insn, pc),
            OP_SPECIAL2 => self.special2(insn, pc),
            OP_SPECIAL3 => self.special3(insn, pc),
            OP_LDL | OP_LDR | OP_LB..=OP_SD => self.mem_op(insn, pc),
            // COP0 (privileged), COP2 (none on Windows CE MIPS parts), MDMX and reserved opcodes.
            _ => self.undef(pc, insn),
        }
    }

    /// REGIMM: BLTZ/BGEZ (and the likely / and-link forms), the trap-immediate instructions and SYNCI.
    #[inline(always)]
    pub(super) fn regimm<const SLOT: bool>(&mut self, insn: u32, pc: u32) -> Res {
        let a = self.g(rs(insn));
        let imm = simm(insn);
        let fire = match rt(insn) as u32 {
            RI_BLTZ | RI_BGEZ | RI_BLTZL | RI_BGEZL | RI_BLTZAL | RI_BGEZAL | RI_BLTZALL | RI_BGEZALL => {
                if SLOT {
                    return self.undef(pc, insn);
                }
                return self.branch_regimm(insn, pc);
            }
            RI_TGEI => (a as i64) >= imm,
            RI_TGEIU => a >= imm as u64,
            RI_TLTI => (a as i64) < imm,
            RI_TLTIU => a < imm as u64,
            RI_TEQI => a as i64 == imm,
            RI_TNEI => a as i64 != imm,
            // SYNCI only orders instruction fetches after code writes; the core caches no decoded instructions.
            RI_SYNCI => false,
            _ => return self.undef(pc, insn),
        };
        if fire { self.arith(pc, ARITH_TRAP) } else { Ok(()) }
    }
}
