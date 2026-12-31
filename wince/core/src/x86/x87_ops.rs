//! x87 instruction decoding (escape opcodes D8..DF).

use super::fetch::Rm;
use super::x87::*;
use super::x87_conv::*;
use super::x87_env::F80_SIZE;
use super::x87_math::*;
use crate::abi::*;
use crate::cpu::{Core, Res};

/// Jcc condition numbers of FCMOVB, FCMOVE, FCMOVBE, FCMOVU (DA); DB uses the negations (cc + 1).
const FCMOV_CC: [u32; 4] = [0x2, 0x4, 0x6, 0xA];
const ESC_BASE: u32 = 0xD8;

/// f32 to f64 keeping NaN payloads and the quiet bit (a plain conversion may quiet signalling NaNs).
fn f32_to_f64(v: f32) -> f64 {
    if v.is_nan() {
        let b = v.to_bits() as u64;
        return f64::from_bits(((b >> 31) << 63) | (0x7FFu64 << 52) | ((b & 0x7F_FFFF) << 29));
    }
    v as f64
}

impl Core {
    pub(crate) fn x87_exec(&mut self, op: u32) -> Res {
        let mpos = self.x86.ipos;
        let (reg, rm) = self.x_modrm()?;
        // SAFETY: the ModRM byte at mpos was fetched, so it lies inside the available bytes.
        let modrm = unsafe { *self.x86.ib.add(mpos as usize) } as u16;
        self.x86.fpu.ex = 0;
        let r = reg as u32;
        // Control instructions (FLDENV, FLDCW, FNSTENV, FNSTCW, FRSTOR, FNSAVE, FNSTSW, FNCLEX, FNINIT, ...) keep
        // the last-instruction pointers and the condition codes.
        let control = match rm {
            Rm::M(_) => matches!((op, r), (0xD9, 4..=7) | (0xDD, 4 | 6 | 7)),
            Rm::R(i) => matches!((op, r, i), (0xDF, 4, 0) | (0xDB, 4, _)),
        };
        if !control {
            // C1 is 0 unless the instruction reports a stack overflow, a sign, a quotient bit or a rounded-up
            // inexact result in it (the round-up indication is computed for the basic arithmetic, FSQRT, FRNDINT,
            // FST m32 and integer/BCD stores, not for the transcendentals).
            self.x86.fpu.sw &= !FSW_C1;
        }
        match rm {
            Rm::M(a) => self.x87_mem(op, r, a)?,
            Rm::R(i) => self.x87_reg(op, r, i as u32)?,
        }
        if !control {
            let f = &mut self.x86.fpu;
            f.fip = self.x86.cur;
            f.fop = (((op - ESC_BASE) as u16) << 8 | modrm) & FOP_MASK;
            if let Rm::M(a) = rm {
                f.fdp = a;
            }
        }
        Ok(())
    }

    /// FADD..FDIVR / FCOM / FCOMP of ST(0) with a memory operand already converted to f64.
    fn x_fop_mem(&mut self, r: u32, b: f64) -> Res {
        let b = if is_snan(b) {
            self.x_fraise(FSW_IE);
            f64::from_bits(b.to_bits() | F64_QUIET)
        } else {
            b
        };
        let a = self.x86.fpu.get(0);
        if r == FA_COM || r == FA_COMP {
            let c = self.x_fcompare(a, b, false);
            self.x_fcheck()?;
            self.x_fcc(c);
            if r == FA_COMP {
                self.x86.fpu.pop();
            }
        } else {
            let v = self.x_farith(r, a, b);
            self.x_fcheck()?;
            self.x86.fpu.set(0, v);
        }
        Ok(())
    }

    /// FLD of a value.
    fn x_fld(&mut self, v: f64) -> Res {
        self.x86.fpu.push_check();
        self.x_fcheck()?;
        self.x86.fpu.push(v);
        Ok(())
    }

    /// Stores ST(0) as a signed integer of `bits` bits (FIST/FISTP/FISTTP), popping if asked.
    fn x_fist(&mut self, a: u32, bits: u32, truncate: bool, pop: bool) -> Res {
        let l = self.x_loc(a, bits / 8, true)?;
        let v = self.x86.fpu.get(0);
        let i = self.x_f_to_int(v, bits, truncate);
        self.x_fcheck()?;
        l.wr_bytes(0, &i.to_le_bytes()[..(bits / 8) as usize]);
        if pop {
            self.x86.fpu.pop();
        }
        Ok(())
    }

    /// Stores ST(0) as m32fp / m64fp / m80fp, popping if asked.
    fn x_fst_mem(&mut self, a: u32, size: u32, pop: bool) -> Res {
        let l = self.x_loc(a, size, true)?;
        let v = self.x86.fpu.get(0);
        let bytes: [u8; 10] = match size {
            4 => {
                let mut b = [0u8; 10];
                b[..4].copy_from_slice(&self.x_f_to_f32(v).to_le_bytes());
                b
            }
            8 => {
                if is_snan(v) {
                    self.x_fraise(FSW_IE);
                }
                let mut b = [0u8; 10];
                b[..8].copy_from_slice(&v.to_le_bytes());
                b
            }
            _ => f64_to_f80(v),
        };
        self.x_fcheck()?;
        l.wr_bytes(0, &bytes[..size as usize]);
        if pop {
            self.x86.fpu.pop();
        }
        Ok(())
    }

    fn x87_mem(&mut self, op: u32, r: u32, a: u32) -> Res {
        match (op, r) {
            (0xD8, _) => {
                let b = f32_to_f64(f32::from_bits(self.x_rd(a, 4)?));
                self.x_fop_mem(r, b)
            }
            (0xDC, _) => {
                let b = f64::from_bits(self.x_rd64(a)?);
                self.x_fop_mem(r, b)
            }
            (0xDA, _) => {
                let b = self.x_rd(a, 4)? as i32 as f64;
                self.x_fop_mem(r, b)
            }
            (0xDE, _) => {
                let b = self.x_rd(a, 2)? as i16 as f64;
                self.x_fop_mem(r, b)
            }
            (0xD9, 0) | (0xDD, 0) => {
                let v = if op == 0xD9 {
                    f32_to_f64(f32::from_bits(self.x_rd(a, 4)?))
                } else {
                    f64::from_bits(self.x_rd64(a)?)
                };
                let v = if is_snan(v) {
                    self.x_fraise(FSW_IE);
                    f64::from_bits(v.to_bits() | F64_QUIET)
                } else {
                    v
                };
                self.x_fld(v)
            }
            (0xD9, 2 | 3) => self.x_fst_mem(a, 4, r == 3),
            (0xDD, 2 | 3) => self.x_fst_mem(a, 8, r == 3),
            (0xDB, 7) => self.x_fst_mem(a, F80_SIZE, true),
            (0xDB, 5) => {
                let l = self.x_loc(a, F80_SIZE, false)?;
                let mut b = [0u8; 10];
                l.rd_bytes(0, &mut b);
                self.x_fld(f80_to_f64(&b))
            }
            (0xD9, 4) => self.x_fldenv(a, false),
            (0xDD, 4) => self.x_fldenv(a, true),
            (0xD9, 6) => self.x_fstenv(a, false),
            (0xDD, 6) => self.x_fstenv(a, true),
            (0xD9, 5) => {
                self.x86.fpu.cw = self.x_rd(a, 2)? as u16;
                Ok(())
            }
            (0xD9, 7) => self.x_wr(a, 2, self.x86.fpu.cw as u32),
            (0xDD, 7) => self.x_wr(a, 2, self.x86.fpu.status() as u32),
            (0xDB, 0) => {
                let v = self.x_rd(a, 4)? as i32 as f64;
                self.x_fld(v)
            }
            (0xDF, 0) => {
                let v = self.x_rd(a, 2)? as i16 as f64;
                self.x_fld(v)
            }
            (0xDF, 5) => {
                let v = self.x_rd64(a)? as i64 as f64;
                self.x_fld(v)
            }
            (0xDF, 1..=3) => self.x_fist(a, 16, r == 1, r != 2),
            (0xDB, 1..=3) => self.x_fist(a, 32, r == 1, r != 2),
            (0xDD, 1) => self.x_fist(a, 64, true, true),
            (0xDF, 7) => self.x_fist(a, 64, false, true),
            (0xDF, 4) => {
                let l = self.x_loc(a, F80_SIZE, false)?;
                let mut b = [0u8; 10];
                l.rd_bytes(0, &mut b);
                self.x_fld(bcd_to_f64(&b))
            }
            (0xDF, 6) => {
                let l = self.x_loc(a, F80_SIZE, true)?;
                let v = self.x86.fpu.get(0);
                let r = round_rc(v, self.x86.fpu.rc());
                self.x_round_up(r.abs() > v.abs());
                let b = match f64_to_bcd(r) {
                    Some(b) => b,
                    None => {
                        self.x_fraise(FSW_IE);
                        BCD_INDEFINITE
                    }
                };
                self.x_fcheck()?;
                l.wr_bytes(0, &b);
                self.x86.fpu.pop();
                Ok(())
            }
            _ => self.x_undef(),
        }
    }

    fn x87_reg(&mut self, op: u32, r: u32, i: u32) -> Res {
        match (op, r) {
            (0xD8, FA_COM | FA_COMP) | (0xDD, 4 | 5) | (0xDB | 0xDF, 5 | 6) => {
                // FCOM/FCOMP, FUCOM/FUCOMP, FUCOMI(P)/FCOMI(P).
                let unordered_ok = op == 0xDD || r == 5;
                let a = self.x86.fpu.get(0);
                let b = self.x86.fpu.get(i);
                let c = self.x_fcompare(a, b, unordered_ok);
                self.x_fcheck()?;
                if op == 0xDB || op == 0xDF {
                    self.x_fcc_eflags(c);
                } else {
                    self.x_fcc(c);
                }
                if (op == 0xD8 && r == FA_COMP) || (op == 0xDD && r == 5) || op == 0xDF {
                    self.x86.fpu.pop();
                }
                Ok(())
            }
            (0xD8, _) => {
                let a = self.x86.fpu.get(0);
                let b = self.x86.fpu.get(i);
                let v = self.x_farith(r, a, b);
                self.x_fcheck()?;
                self.x86.fpu.set(0, v);
                Ok(())
            }
            (0xDC | 0xDE, FA_ADD | FA_MUL | 4..=7) => {
                // Destination ST(i): the SUB/SUBR and DIV/DIVR encodings are swapped relative to D8.
                let fop = if r >= FA_SUB { r ^ 1 } else { r };
                let a = self.x86.fpu.get(i);
                let b = self.x86.fpu.get(0);
                let v = self.x_farith(fop, a, b);
                self.x_fcheck()?;
                self.x86.fpu.set(i, v);
                if op == 0xDE {
                    self.x86.fpu.pop();
                }
                Ok(())
            }
            (0xDA, 5) | (0xDE, 3) if i == 1 => {
                // FUCOMPP / FCOMPP
                let a = self.x86.fpu.get(0);
                let b = self.x86.fpu.get(1);
                let c = self.x_fcompare(a, b, op == 0xDA);
                self.x_fcheck()?;
                self.x_fcc(c);
                self.x86.fpu.pop();
                self.x86.fpu.pop();
                Ok(())
            }
            (0xDA | 0xDB, 0..=3) => {
                // An empty ST(0) or ST(i) is a stack underflow whatever the condition (the masked response
                // loads the default NaN into ST(0)), as the hardware does.
                let cc = FCMOV_CC[r as usize] + (op == 0xDB) as u32;
                let a = self.x86.fpu.get(0);
                let v = self.x86.fpu.get(i);
                let under = self.x86.fpu.ex != 0;
                self.x_fcheck()?;
                if under {
                    self.x86.fpu.set(0, nan_indef());
                } else if self.x86.cond(cc) {
                    self.x86.fpu.set(0, v);
                } else {
                    self.x86.fpu.set(0, a);
                }
                Ok(())
            }
            (0xD9, 0) => {
                let v = self.x86.fpu.get(i);
                self.x_fld(v)
            }
            (0xD9, 1) => {
                let a = self.x86.fpu.get(0);
                let b = self.x86.fpu.get(i);
                self.x_fcheck()?;
                let f = &mut self.x86.fpu;
                f.set(0, b);
                f.set(i, a);
                f.sw &= !FSW_C1;
                Ok(())
            }
            (0xD9, 2) if i == 0 => Ok(()), // FNOP
            (0xD9, 4..=7) => self.x_fmisc(0xC0 | r << 3 | i),
            (0xDB, 4) => {
                let f = &mut self.x86.fpu;
                match i {
                    2 => f.sw &= !(FSW_EXC | FSW_SF | FSW_ES | FSW_B), // FNCLEX
                    3 => f.init(),                                   // FNINIT
                    0 | 1 | 4 => {}                                  // FENI, FDISI, FSETPM: no-ops since the 387
                    _ => return self.x_undef(),
                }
                Ok(())
            }
            (0xDD, 0) | (0xDF, 0) => {
                // FFREE ST(i); FFREEP (undocumented) also pops.
                let f = &mut self.x86.fpu;
                f.empty |= 1 << f.phys(i);
                if op == 0xDF {
                    f.top = (f.top + 1) & 7;
                }
                Ok(())
            }
            (0xDD, 2 | 3) => {
                let v = self.x86.fpu.get(0);
                self.x_fcheck()?;
                self.x86.fpu.set(i, v);
                if r == 3 {
                    self.x86.fpu.pop();
                }
                Ok(())
            }
            (0xDF, 4) if i == 0 => {
                let s = self.x86.fpu.status() as u32;
                self.x_setr(X86_EAX, 2, s);
                Ok(())
            }
            _ => self.x_undef(),
        }
    }
}
