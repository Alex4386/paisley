//! FNSTENV / FLDENV / FNSAVE / FRSTOR in the 32-bit protected-mode layout (SDM Vol. 1, 8.1.10):
//!
//! | offset | contents                                             |
//! |--------|------------------------------------------------------|
//! | 0      | control word (upper 16 bits reserved)                |
//! | 4      | status word                                          |
//! | 8      | tag word                                             |
//! | 12     | FPU instruction pointer offset                       |
//! | 16     | CS selector (bits 0..15), opcode (bits 16..26)       |
//! | 20     | FPU operand pointer offset                           |
//! | 24     | operand selector (bits 0..15)                        |
//!
//! FNSAVE / FRSTOR append ST(0)..ST(7) as 80-bit values (offset 28, 10 bytes each). Selectors are stored as 0.

use super::x87::*;
use super::x87_conv::{f64_to_f80, f80_to_f64};
use crate::cpu::{Core, Res};

pub const ENV_SIZE: u32 = 28;
pub const SAVE_SIZE: u32 = ENV_SIZE + 8 * F80_SIZE;
pub const F80_SIZE: u32 = 10;
const ENV_CW: u32 = 0;
const ENV_SW: u32 = 4;
const ENV_TW: u32 = 8;
const ENV_FIP: u32 = 12;
const ENV_FOP_SEL: u32 = 16;
const ENV_FOP_SHIFT: u32 = 16;
const ENV_FDP: u32 = 20;
const ENV_FDS: u32 = 24;
/// Reserved upper halves of the 16-bit fields read as 1s on real CPUs.
const ENV_RESERVED_HIGH: u32 = 0xFFFF_0000;

impl Core {
    /// FNSTENV m28 (save = false) or FNSAVE m108 (save = true). FNSTENV then masks all exceptions; FNSAVE then
    /// initialises the FPU.
    pub(crate) fn x_fstenv(&mut self, addr: u32, save: bool) -> Res {
        if self.x86.o16 {
            return self.x_undef();
        }
        let len = if save { SAVE_SIZE } else { ENV_SIZE };
        let l = self.x_loc(addr, len, true)?;
        let f = &mut self.x86.fpu;
        l.wr32_at(ENV_CW, f.cw as u32 | ENV_RESERVED_HIGH);
        l.wr32_at(ENV_SW, f.status() as u32 | ENV_RESERVED_HIGH);
        l.wr32_at(ENV_TW, f.tag_word() as u32 | ENV_RESERVED_HIGH);
        l.wr32_at(ENV_FIP, f.fip);
        l.wr32_at(ENV_FOP_SEL, (f.fop as u32) << ENV_FOP_SHIFT);
        l.wr32_at(ENV_FDP, f.fdp);
        l.wr32_at(ENV_FDS, ENV_RESERVED_HIGH);
        if save {
            for i in 0..8 {
                let v = f.st[f.phys(i)];
                l.wr_bytes(ENV_SIZE + i * F80_SIZE, &f64_to_f80(v));
            }
            f.init();
        } else {
            f.cw |= FSW_EXC;
        }
        Ok(())
    }

    /// FLDENV m28 (restore = false) or FRSTOR m108 (restore = true).
    pub(crate) fn x_fldenv(&mut self, addr: u32, restore: bool) -> Res {
        if self.x86.o16 {
            return self.x_undef();
        }
        let len = if restore { SAVE_SIZE } else { ENV_SIZE };
        let l = self.x_loc(addr, len, false)?;
        let f = &mut self.x86.fpu;
        f.cw = l.rd32_at(ENV_CW) as u16;
        f.set_status(l.rd32_at(ENV_SW) as u16);
        f.set_tag_word(l.rd32_at(ENV_TW) as u16);
        f.fip = l.rd32_at(ENV_FIP);
        f.fop = (l.rd32_at(ENV_FOP_SEL) >> ENV_FOP_SHIFT) as u16 & FOP_MASK;
        f.fdp = l.rd32_at(ENV_FDP);
        if restore {
            for i in 0..8 {
                let mut b = [0u8; 10];
                l.rd_bytes(ENV_SIZE + i * F80_SIZE, &mut b);
                let p = f.phys(i);
                f.st[p] = f80_to_f64(&b);
            }
        }
        Ok(())
    }
}
