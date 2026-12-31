//! The one-byte opcode map.

use super::alu::*;
use super::fetch::Rm;
use super::flags::*;
use crate::abi::*;
use crate::cpu::{Core, Res};

impl Core {
    /// Executes the instruction whose first opcode byte (after prefixes) is op.
    #[inline(always)]
    pub(crate) fn x_exec(&mut self, op: u32) -> Res {
        match op {
            0x00..=0x3F if op & 7 < 6 => self.x_alu_form(op),
            0x27 => self.x_daa_das(false),
            0x2F => self.x_daa_das(true),
            0x37 => self.x_aaa_aas(false),
            0x3F => self.x_aaa_aas(true),
            0x40..=0x4F => {
                let (i, sz) = ((op & 7) as usize, self.x_osz());
                let r = self.x_incdec(self.x_getr(i, sz), op >= 0x48, sz);
                self.x_setr(i, sz, r);
                Ok(())
            }
            0x50..=0x57 => {
                let sz = self.x_osz();
                self.x_push(self.x_getr((op & 7) as usize, sz), sz)
            }
            0x58..=0x5F => {
                let sz = self.x_osz();
                let v = self.x_pop(sz)?;
                self.x_setr((op & 7) as usize, sz, v);
                Ok(())
            }
            0x60 => self.x_pushad(),
            0x61 => self.x_popad(),
            0x68 => {
                let sz = self.x_osz();
                let v = self.x_fimm(sz)?;
                self.x_push(v, sz)
            }
            0x6A => {
                let v = self.x_fsb()?;
                self.x_push(v, self.x_osz())
            }
            0x69 | 0x6B => self.x_imul_imm(op == 0x6B),
            0x70..=0x7F => {
                let d = self.x_fsb()?;
                if self.x86.o16 {
                    return self.x_undef();
                }
                if self.x86.cond(op & 15) {
                    self.x_jump_rel(d);
                }
                Ok(())
            }
            0x80..=0x83 => self.x_grp1(op),
            0x84 | 0x85 => {
                let sz = if op & 1 == 0 { 1 } else { self.x_osz() };
                let (reg, rm) = self.x_modrm()?;
                let a = self.x_rd_rm(rm, sz)?;
                self.x_alu(ALU_AND, a, self.x_getr(reg, sz), sz);
                Ok(())
            }
            0x86 | 0x87 => self.x_xchg_rm(op),
            0x88..=0x8B => self.x_mov_rm(op),
            0x8D => self.x_lea(),
            0x8F => self.x_pop_rm(),
            0x90 => Ok(()),
            0x91..=0x97 => {
                let (i, sz) = ((op & 7) as usize, self.x_osz());
                let t = self.x_getr(i, sz);
                self.x_setr(i, sz, self.x_getr(X86_EAX, sz));
                self.x_setr(X86_EAX, sz, t);
                Ok(())
            }
            0x98 => {
                // CBW / CWDE
                let r = &mut self.x86.r;
                if self.x86.o16 {
                    r[X86_EAX] = (r[X86_EAX] & 0xFFFF_0000) | (r[X86_EAX] as i8 as i16 as u16 as u32);
                } else {
                    r[X86_EAX] = r[X86_EAX] as i16 as i32 as u32;
                }
                Ok(())
            }
            0x99 => {
                // CWD / CDQ
                let r = &mut self.x86.r;
                if self.x86.o16 {
                    let s = if r[X86_EAX] & 0x8000 != 0 { 0xFFFF } else { 0 };
                    r[X86_EDX] = (r[X86_EDX] & 0xFFFF_0000) | s;
                } else {
                    r[X86_EDX] = ((r[X86_EAX] as i32) >> 31) as u32;
                }
                Ok(())
            }
            0x9B => Ok(()), // FWAIT: unmasked x87 exceptions are reported precisely, nothing is pending.
            0x9C => {
                let sz = self.x_osz();
                let f = self.x86.eflags() & EFLAGS_PUSH_MASK;
                self.x_push(f, sz)
            }
            0x9D => {
                let sz = self.x_osz();
                let v = self.x_pop(sz)?;
                let mask = if sz == 2 { EFLAGS_USER & 0xFFFF } else { EFLAGS_USER };
                self.x86.write_flags(v, mask);
                Ok(())
            }
            0x9E => {
                // SAHF: SF ZF AF PF CF from AH.
                let ah = (self.x86.r[X86_EAX] >> 8) & 0xFF;
                self.x86.write_flags(ah, SF | ZF | AF | PF | CF);
                Ok(())
            }
            0x9F => {
                // LAHF: AH = SF:ZF:0:AF:0:PF:1:CF.
                let f = (self.x86.eflags() & (SF | ZF | AF | PF | CF)) | EFLAGS_FIXED;
                self.x_setr(4, 1, f);
                Ok(())
            }
            0xA0..=0xA3 => self.x_mov_moffs(op),
            0xA4..=0xA7 | 0xAA..=0xAF => self.x_string_op(op),
            0xA8 | 0xA9 => {
                let sz = if op & 1 == 0 { 1 } else { self.x_osz() };
                let imm = self.x_fimm(sz)?;
                self.x_alu(ALU_AND, self.x_getr(X86_EAX, sz), imm, sz);
                Ok(())
            }
            0xB0..=0xB7 => {
                let v = self.x_fb()?;
                self.x_setr((op & 7) as usize, 1, v);
                Ok(())
            }
            0xB8..=0xBF => {
                let sz = self.x_osz();
                let v = self.x_fimm(sz)?;
                self.x_setr((op & 7) as usize, sz, v);
                Ok(())
            }
            0xC0 | 0xC1 | 0xD0..=0xD3 => self.x_grp2(op),
            0xC2 | 0xC3 => {
                let extra = if op == 0xC2 { self.x_fw()? } else { 0 };
                if self.x86.o16 {
                    return self.x_undef();
                }
                let t = self.x_pop(4)?;
                self.x86.r[X86_ESP] = self.x86.r[X86_ESP].wrapping_add(extra);
                self.x_jump_abs(t);
                Ok(())
            }
            0xC6 | 0xC7 => {
                let sz = if op & 1 == 0 { 1 } else { self.x_osz() };
                let (reg, rm) = self.x_modrm()?;
                let v = self.x_fimm(sz)?;
                if reg != 0 {
                    return self.x_undef();
                }
                self.x_wr_rm(rm, sz, v)
            }
            0xC8 => self.x_enter(),
            0xC9 => self.x_leave(),
            0xCC => Err(self.exit(EXIT_BKPT, self.x86.cur, 3)),
            0xCD => {
                let n = self.x_fb()?;
                Err(self.exit(EXIT_SWI, self.x86.cur, n))
            }
            0xCE => {
                if self.x86.of() {
                    return Err(self.exit(EXIT_ARITH, self.x86.cur, ARITH_OVERFLOW));
                }
                Ok(())
            }
            0xD4 => self.x_aam(),
            0xD5 => self.x_aad(),
            0xD6 => {
                // SALC: AL = CF ? 0xFF : 0.
                let v = if self.x86.cf() { 0xFF } else { 0 };
                self.x_setr(X86_EAX, 1, v);
                Ok(())
            }
            0xD7 => {
                // XLAT: AL = [seg:EBX + AL].
                let a = self.x86.r[X86_EBX].wrapping_add(self.x_getr(X86_EAX, 1)).wrapping_add(self.x86.seg);
                let v = self.x_rd(a, 1)?;
                self.x_setr(X86_EAX, 1, v);
                Ok(())
            }
            0xD8..=0xDF => self.x87_exec(op),
            0xE0..=0xE3 => self.x_loop_jcxz(op),
            0xE8 => {
                let d = self.x_fd()?;
                if self.x86.o16 {
                    return self.x_undef();
                }
                self.x_push(self.x_next_eip(), 4)?;
                self.x_jump_rel(d);
                Ok(())
            }
            0xE9 | 0xEB => {
                let d = if op == 0xE9 { self.x_fd()? } else { self.x_fsb()? };
                if self.x86.o16 {
                    return self.x_undef();
                }
                self.x_jump_rel(d);
                Ok(())
            }
            0xF5 => {
                let c = !self.x86.cf();
                self.x86.set_cf(c);
                Ok(())
            }
            0xF6 | 0xF7 => self.x_grp3(op),
            0xF8 | 0xF9 => {
                self.x86.set_cf(op == 0xF9);
                Ok(())
            }
            0xFC | 0xFD => {
                self.x86.fl = if op == 0xFD { self.x86.fl | DF } else { self.x86.fl & !DF };
                Ok(())
            }
            0xFE => self.x_grp4(),
            0xFF => self.x_grp5(),
            0x0F => self.x_exec_0f(),
            _ => self.x_undef(),
        }
    }

    /// 00..3F with low bits 0..5: OP r/m8,r8 / r/m,r / r8,r/m8 / r,r/m / AL,imm8 / eAX,imm.
    #[inline(always)]
    fn x_alu_form(&mut self, op: u32) -> Res {
        let aop = (op >> 3) & 7;
        let sz = if op & 1 == 0 { 1 } else { self.x_osz() };
        match op & 7 {
            0 | 1 => {
                let (reg, rm) = self.x_modrm()?;
                let b = self.x_getr(reg, sz);
                self.x_alu_rm(aop, rm, b, sz)
            }
            2 | 3 => {
                let (reg, rm) = self.x_modrm()?;
                let b = self.x_rd_rm(rm, sz)?;
                let r = self.x_alu(aop, self.x_getr(reg, sz), b, sz);
                if aop != ALU_CMP {
                    self.x_setr(reg, sz, r);
                }
                Ok(())
            }
            _ => {
                let b = self.x_fimm(sz)?;
                let r = self.x_alu(aop, self.x_getr(X86_EAX, sz), b, sz);
                if aop != ALU_CMP {
                    self.x_setr(X86_EAX, sz, r);
                }
                Ok(())
            }
        }
    }

    /// r/m = r/m OP b (CMP only compares).
    #[inline(always)]
    pub(crate) fn x_alu_rm(&mut self, aop: u32, rm: Rm, b: u32, sz: u32) -> Res {
        match rm {
            Rm::R(i) => {
                let r = self.x_alu(aop, self.x_getr(i, sz), b, sz);
                if aop != ALU_CMP {
                    self.x_setr(i, sz, r);
                }
                Ok(())
            }
            Rm::M(addr) => {
                if aop == ALU_CMP {
                    let a = self.x_rd(addr, sz)?;
                    self.x_alu(aop, a, b, sz);
                } else {
                    let l = self.x_loc(addr, sz, true)?;
                    let r = self.x_alu(aop, l.rd(sz), b, sz);
                    l.wr(sz, r);
                }
                Ok(())
            }
        }
    }

    /// 80..83: group 1 with an immediate (82 is an alias of 80; 83 sign-extends imm8).
    fn x_grp1(&mut self, op: u32) -> Res {
        let sz = if op & 1 == 0 { 1 } else { self.x_osz() };
        let (reg, rm) = self.x_modrm()?;
        let b = if op == 0x83 { self.x_fsb()? & size_mask(sz) } else { self.x_fimm(sz)? };
        self.x_alu_rm(reg as u32, rm, b, sz)
    }

    /// 88..8B: MOV r/m,r and r,r/m.
    #[inline(always)]
    fn x_mov_rm(&mut self, op: u32) -> Res {
        let sz = if op & 1 == 0 { 1 } else { self.x_osz() };
        let (reg, rm) = self.x_modrm()?;
        if op & 2 == 0 {
            self.x_wr_rm(rm, sz, self.x_getr(reg, sz))
        } else {
            let v = self.x_rd_rm(rm, sz)?;
            self.x_setr(reg, sz, v);
            Ok(())
        }
    }

    /// A0..A3: MOV AL/eAX, moffs and back.
    fn x_mov_moffs(&mut self, op: u32) -> Res {
        let sz = if op & 1 == 0 { 1 } else { self.x_osz() };
        let a = self.x_fd()?.wrapping_add(self.x86.seg);
        if op & 2 == 0 {
            let v = self.x_rd(a, sz)?;
            self.x_setr(X86_EAX, sz, v);
            Ok(())
        } else {
            self.x_wr(a, sz, self.x_getr(X86_EAX, sz))
        }
    }

    fn x_lea(&mut self) -> Res {
        let (reg, rm) = self.x_modrm()?;
        match rm {
            Rm::M(a) => {
                let off = a.wrapping_sub(self.x86.seg);
                self.x_setr(reg, self.x_osz(), off);
                Ok(())
            }
            Rm::R(_) => self.x_undef(),
        }
    }

    /// 86/87: XCHG r/m, r.
    fn x_xchg_rm(&mut self, op: u32) -> Res {
        let sz = if op & 1 == 0 { 1 } else { self.x_osz() };
        let (reg, rm) = self.x_modrm()?;
        let b = self.x_getr(reg, sz);
        match rm {
            Rm::R(i) => {
                let a = self.x_getr(i, sz);
                self.x_setr(i, sz, b);
                self.x_setr(reg, sz, a);
            }
            Rm::M(addr) => {
                let l = self.x_loc(addr, sz, true)?;
                let a = l.rd(sz);
                l.wr(sz, b);
                self.x_setr(reg, sz, a);
            }
        }
        Ok(())
    }

    /// 8F /0: POP r/m. An ESP-based address is computed with ESP already incremented.
    fn x_pop_rm(&mut self) -> Res {
        let sz = self.x_osz();
        let sp = self.x86.r[X86_ESP];
        let v = self.x_rd(sp, sz)?;
        self.x86.r[X86_ESP] = sp.wrapping_add(sz);
        let res = (|| {
            let (reg, rm) = self.x_modrm()?;
            if reg != 0 {
                return self.x_undef();
            }
            self.x_wr_rm(rm, sz, v)
        })();
        if res.is_err() {
            self.x86.r[X86_ESP] = sp;
        }
        res
    }

    /// E0..E3: LOOPNE, LOOPE, LOOP, JECXZ.
    fn x_loop_jcxz(&mut self, op: u32) -> Res {
        let d = self.x_fsb()?;
        if self.x86.o16 {
            return self.x_undef();
        }
        let ecx = self.x86.r[X86_ECX];
        let take = if op == 0xE3 {
            ecx == 0
        } else {
            let c = ecx.wrapping_sub(1);
            self.x86.r[X86_ECX] = c;
            c != 0
                && match op {
                    0xE0 => !self.x86.zf(),
                    0xE1 => self.x86.zf(),
                    _ => true,
                }
        };
        if take {
            self.x_jump_rel(d);
        }
        Ok(())
    }
}
