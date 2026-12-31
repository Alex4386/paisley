//! The two-byte opcode map (0F xx): Jcc rel32, SETcc, CMOVcc, MOVZX/MOVSX, bit operations, SHLD/SHRD, IMUL,
//! CMPXCHG, CMPXCHG8B, XADD, BSWAP, CPUID, RDTSC and the hint NOPs. Everything else exits with EXIT_UNDEF.

use super::alu::*;
use super::fetch::Rm;
use crate::abi::*;
use crate::cpu::{Core, Res};

// BT family: ModRM reg of 0F BA, and bits 4..3 of 0F A3/AB/B3/BB.
const BT_TEST: u32 = 0;
const BT_SET: u32 = 1;
const BT_RESET: u32 = 2;
const BT_COMPLEMENT: u32 = 3;
/// 0F BA: reg 4..7 are BT, BTS, BTR, BTC.
const BT_GROUP_FIRST: usize = 4;
/// 0F C7 /1: CMPXCHG8B m64.
const CMPXCHG8B_REG: usize = 1;

impl Core {
    pub(crate) fn x_exec_0f(&mut self) -> Res {
        let op = self.x_fb()?;
        match op {
            0x80..=0x8F => {
                let d = self.x_fd()?;
                if self.x86.o16 {
                    return self.x_undef();
                }
                if self.x86.cond(op & 15) {
                    self.x_jump_rel(d);
                }
                Ok(())
            }
            0x40..=0x4F => {
                // CMOVcc: the source is read (and may fault) whatever the condition.
                let sz = self.x_osz();
                let (reg, rm) = self.x_modrm()?;
                let v = self.x_rd_rm(rm, sz)?;
                if self.x86.cond(op & 15) {
                    self.x_setr(reg, sz, v);
                }
                Ok(())
            }
            0x90..=0x9F => {
                let (_, rm) = self.x_modrm()?;
                let v = self.x86.cond(op & 15) as u32;
                self.x_wr_rm(rm, 1, v)
            }
            0xB6 | 0xB7 | 0xBE | 0xBF => {
                let ssz = if op & 1 == 0 { 1 } else { 2 };
                let (reg, rm) = self.x_modrm()?;
                let v = self.x_rd_rm(rm, ssz)?;
                let v = if op >= 0xBE { if ssz == 1 { v as i8 as u32 } else { v as i16 as u32 } } else { v };
                self.x_setr(reg, self.x_osz(), v);
                Ok(())
            }
            0xA3 | 0xAB | 0xB3 | 0xBB => self.x_bt_reg((op >> 3) & 3),
            0xBA => self.x_bt_imm(),
            0xA4 | 0xA5 | 0xAC | 0xAD => self.x_shld_shrd(op),
            0xAF => {
                let sz = self.x_osz();
                let (reg, rm) = self.x_modrm()?;
                let b = self.x_rd_rm(rm, sz)?;
                let r = self.x_imul_trunc(self.x_getr(reg, sz), b, sz);
                self.x_setr(reg, sz, r);
                Ok(())
            }
            0xBC | 0xBD => {
                // BSF / BSR (an F3 prefix, TZCNT/LZCNT on later CPUs, is ignored). A zero source sets ZF and leaves
                // the destination unchanged.
                let sz = self.x_osz();
                let (reg, rm) = self.x_modrm()?;
                let v = self.x_rd_rm(rm, sz)?;
                if v == 0 {
                    self.x86.set_zf(true);
                } else {
                    let r = if op == 0xBC { v.trailing_zeros() } else { 31 - v.leading_zeros() };
                    self.x_setr(reg, sz, r);
                    self.x86.set_zf(false);
                }
                Ok(())
            }
            0xB0 | 0xB1 => self.x_cmpxchg(op),
            0xC0 | 0xC1 => self.x_xadd(op),
            0xC7 => self.x_cmpxchg8b(),
            0xC8..=0xCF => {
                // BSWAP; with a 16-bit operand the result is undefined (zero here, as on Intel CPUs).
                let i = (op & 7) as usize;
                if self.x86.o16 {
                    self.x_setr(i, 2, 0);
                } else {
                    self.x86.r[i] = self.x86.r[i].swap_bytes();
                }
                Ok(())
            }
            0xA2 => {
                self.x_cpuid();
                Ok(())
            }
            0x31 => {
                self.x_rdtsc();
                Ok(())
            }
            0x18..=0x1F => {
                // Hint NOPs (multi-byte NOP 0F 1F /0, prefetch hints): decode the operand, do nothing.
                self.x_modrm()?;
                Ok(())
            }
            _ => self.x_undef(),
        }
    }

    /// BT/BTS/BTR/BTC r/m, r: a memory operand is addressed with the signed bit offset beyond the operand.
    fn x_bt_reg(&mut self, kind: u32) -> Res {
        let sz = self.x_osz();
        let bits = 8 * sz;
        let (reg, rm) = self.x_modrm()?;
        let off = self.x_getr(reg, sz);
        let rm = match rm {
            Rm::R(i) => Rm::R(i),
            Rm::M(a) => {
                let soff = if sz == 2 { off as i16 as i32 } else { off as i32 };
                Rm::M(a.wrapping_add(((soff >> (bits.trailing_zeros())) * sz as i32) as u32))
            }
        };
        self.x_bt_do(kind, rm, off & (bits - 1), sz)
    }

    /// 0F BA /4../7 ib: BT/BTS/BTR/BTC r/m, imm8 (offset taken modulo the operand size).
    fn x_bt_imm(&mut self) -> Res {
        let sz = self.x_osz();
        let (reg, rm) = self.x_modrm()?;
        let imm = self.x_fb()?;
        if reg < BT_GROUP_FIRST {
            return self.x_undef();
        }
        self.x_bt_do((reg - BT_GROUP_FIRST) as u32, rm, imm & (8 * sz - 1), sz)
    }

    /// CF = the bit; BTS/BTR/BTC then set/clear/flip it. Only CF changes.
    fn x_bt_do(&mut self, kind: u32, rm: Rm, bit: u32, sz: u32) -> Res {
        let m = 1u32 << bit;
        let f = |v: u32| match kind {
            BT_SET => v | m,
            BT_RESET => v & !m,
            BT_COMPLEMENT => v ^ m,
            _ => v,
        };
        let v = match rm {
            Rm::R(i) => {
                let v = self.x_getr(i, sz);
                if kind != BT_TEST {
                    self.x_setr(i, sz, f(v));
                }
                v
            }
            Rm::M(a) => {
                if kind == BT_TEST {
                    self.x_rd(a, sz)?
                } else {
                    let l = self.x_loc(a, sz, true)?;
                    let v = l.rd(sz);
                    l.wr(sz, f(v));
                    v
                }
            }
        };
        self.x86.set_cf(v & m != 0);
        Ok(())
    }

    /// SHLD (A4 imm8, A5 CL) / SHRD (AC imm8, AD CL).
    fn x_shld_shrd(&mut self, op: u32) -> Res {
        let sz = self.x_osz();
        let (reg, rm) = self.x_modrm()?;
        let count = if op & 1 == 0 { self.x_fb()? } else { self.x86.r[X86_ECX] } & SHIFT_COUNT_MASK;
        let src = self.x_getr(reg, sz);
        let left = op < 0xAC;
        match rm {
            Rm::R(i) => {
                let r = self.x_shiftd(left, self.x_getr(i, sz), src, count, sz);
                self.x_setr(i, sz, r);
            }
            Rm::M(a) => {
                let l = self.x_loc(a, sz, true)?;
                let r = self.x_shiftd(left, l.rd(sz), src, count, sz);
                l.wr(sz, r);
            }
        }
        Ok(())
    }

    /// CMPXCHG r/m, r: flags of CMP accumulator, r/m; equal: r/m = r, else accumulator = r/m. A memory
    /// destination is written in both cases (as the locked bus cycle does), so it must be writable.
    fn x_cmpxchg(&mut self, op: u32) -> Res {
        let sz = if op & 1 == 0 { 1 } else { self.x_osz() };
        let (reg, rm) = self.x_modrm()?;
        let src = self.x_getr(reg, sz);
        let acc = self.x_getr(X86_EAX, sz);
        match rm {
            Rm::R(i) => {
                let d = self.x_getr(i, sz);
                self.x_alu(ALU_CMP, acc, d, sz);
                if acc == d {
                    self.x_setr(i, sz, src);
                } else {
                    self.x_setr(X86_EAX, sz, d);
                }
            }
            Rm::M(a) => {
                let l = self.x_loc(a, sz, true)?;
                let d = l.rd(sz);
                self.x_alu(ALU_CMP, acc, d, sz);
                if acc == d {
                    l.wr(sz, src);
                } else {
                    l.wr(sz, d);
                    self.x_setr(X86_EAX, sz, d);
                }
            }
        }
        Ok(())
    }

    /// XADD r/m, r: temp = r/m + r; r = r/m; r/m = temp.
    fn x_xadd(&mut self, op: u32) -> Res {
        let sz = if op & 1 == 0 { 1 } else { self.x_osz() };
        let (reg, rm) = self.x_modrm()?;
        let src = self.x_getr(reg, sz);
        match rm {
            Rm::R(i) => {
                let d = self.x_getr(i, sz);
                let t = self.x_alu(ALU_ADD, d, src, sz);
                self.x_setr(reg, sz, d);
                self.x_setr(i, sz, t);
            }
            Rm::M(a) => {
                let l = self.x_loc(a, sz, true)?;
                let d = l.rd(sz);
                let t = self.x_alu(ALU_ADD, d, src, sz);
                l.wr(sz, t);
                self.x_setr(reg, sz, d);
            }
        }
        Ok(())
    }

    /// 0F C7 /1: CMPXCHG8B m64 (only ZF changes).
    fn x_cmpxchg8b(&mut self) -> Res {
        let (reg, rm) = self.x_modrm()?;
        let Rm::M(a) = rm else { return self.x_undef() };
        if reg != CMPXCHG8B_REG {
            return self.x_undef();
        }
        let l = self.x_loc(a, 8, true)?;
        let mut b = [0u8; 8];
        l.rd_bytes(0, &mut b);
        let m = u64::from_le_bytes(b);
        let r = &self.x86.r;
        let edx_eax = (r[X86_EDX] as u64) << 32 | r[X86_EAX] as u64;
        let ecx_ebx = (r[X86_ECX] as u64) << 32 | r[X86_EBX] as u64;
        let eq = m == edx_eax;
        if eq {
            l.wr_bytes(0, &ecx_ebx.to_le_bytes());
        } else {
            l.wr_bytes(0, &b);
            self.x86.r[X86_EAX] = m as u32;
            self.x86.r[X86_EDX] = (m >> 32) as u32;
        }
        self.x86.set_zf(eq);
        Ok(())
    }
}
