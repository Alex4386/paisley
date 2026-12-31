//! BCD adjustments, PUSHAD/POPAD, ENTER/LEAVE, CPUID and RDTSC.

use super::flags::*;
use crate::abi::*;
use crate::cpu::{Core, Res};

/// ENTER nesting levels are taken modulo 32.
const ENTER_LEVEL_MASK: u32 = 0x1F;

/// CPUID leaf 0: highest basic leaf and the vendor string "GenuineIntel" (EBX, EDX, ECX).
const CPUID_MAX_LEAF: u32 = 1;
const CPUID_VENDOR_EBX: u32 = u32::from_le_bytes(*b"Genu");
const CPUID_VENDOR_EDX: u32 = u32::from_le_bytes(*b"ineI");
const CPUID_VENDOR_ECX: u32 = u32::from_le_bytes(*b"ntel");
/// CPUID leaf 1 EAX: stepping 5, model 2, family 5 (a Pentium P54C).
const CPUID_SIGNATURE: u32 = (5 << 8) | (2 << 4) | 5;
// CPUID leaf 1 EDX feature bits.
const CPUID_FPU: u32 = 1 << 0;
const CPUID_TSC: u32 = 1 << 4;
const CPUID_CX8: u32 = 1 << 8;
const CPUID_CMOV: u32 = 1 << 15;
const CPUID_FEATURES: u32 = CPUID_FPU | CPUID_TSC | CPUID_CX8 | CPUID_CMOV;

impl Core {
    /// DAA (sub = false) / DAS, per the SDM pseudocode. OF is undefined (cleared).
    pub(crate) fn x_daa_das(&mut self, sub: bool) -> Res {
        let old_al = self.x_getr(X86_EAX, 1);
        let old_cf = self.x86.cf();
        let mut al = old_al;
        let mut cf = false;
        let af = if (al & 0xF) > 9 || self.x86.af() {
            let (r, carry) = if sub { (al.wrapping_sub(6), al < 6) } else { (al + 6, al + 6 > 0xFF) };
            al = r & 0xFF;
            cf = old_cf || carry;
            true
        } else {
            false
        };
        if old_al > 0x99 || old_cf {
            al = if sub { al.wrapping_sub(0x60) } else { al + 0x60 } & 0xFF;
            cf = true;
        } else if !sub {
            cf = false;
        }
        self.x_setr(X86_EAX, 1, al);
        self.x86.lazy_res(0xFF, al, cf, false);
        if af {
            self.x86.fl |= AF;
        }
        Ok(())
    }

    /// AAA (sub = false) / AAS, per the SDM pseudocode. OF/SF/ZF/PF are undefined (follow AL).
    pub(crate) fn x_aaa_aas(&mut self, sub: bool) -> Res {
        let ax = self.x_getr(X86_EAX, 2);
        let adjust = (ax & 0xF) > 9 || self.x86.af();
        let mut v = ax;
        if adjust {
            v = if sub { v.wrapping_sub(6).wrapping_sub(0x100) } else { v.wrapping_add(0x106) };
        }
        let r = v & 0xFF0F;
        self.x_setr(X86_EAX, 2, r);
        self.x86.lazy_res(0xFF, r, adjust, false);
        if adjust {
            self.x86.fl |= AF;
        }
        Ok(())
    }

    /// AAM imm8: AH = AL / imm8, AL = AL % imm8; imm8 = 0 is a divide error.
    pub(crate) fn x_aam(&mut self) -> Res {
        let base = self.x_fb()?;
        if base == 0 {
            return Err(self.exit(EXIT_ARITH, self.x86.cur, ARITH_DIV_ZERO));
        }
        let al = self.x_getr(X86_EAX, 1);
        let r = ((al / base) << 8) | (al % base);
        self.x_setr(X86_EAX, 2, r);
        self.x86.lazy_res(0xFF, r, false, false);
        Ok(())
    }

    /// AAD imm8: AL = AL + AH * imm8, AH = 0.
    pub(crate) fn x_aad(&mut self) -> Res {
        let base = self.x_fb()?;
        let ax = self.x_getr(X86_EAX, 2);
        let al = ((ax & 0xFF) + (ax >> 8) * base) & 0xFF;
        self.x_setr(X86_EAX, 2, al);
        self.x86.lazy_res(0xFF, al, false, false);
        Ok(())
    }

    /// PUSHAD / PUSHA: EAX, ECX, EDX, EBX, the original ESP, EBP, ESI, EDI.
    pub(crate) fn x_pushad(&mut self) -> Res {
        let sz = self.x_osz();
        let sp = self.x86.r[X86_ESP];
        let base = sp.wrapping_sub(8 * sz);
        let l = self.x_loc(base, 8 * sz, true)?;
        for i in 0..8 {
            // EDI goes to the lowest address.
            let v = self.x_getr(7 - i, sz);
            let mut b = [0u8; 4];
            b.copy_from_slice(&v.to_le_bytes());
            l.wr_bytes(i as u32 * sz, &b[..sz as usize]);
        }
        self.x86.r[X86_ESP] = base;
        Ok(())
    }

    /// POPAD / POPA: the saved ESP is skipped.
    pub(crate) fn x_popad(&mut self) -> Res {
        let sz = self.x_osz();
        let sp = self.x86.r[X86_ESP];
        let l = self.x_loc(sp, 8 * sz, false)?;
        for i in 0..8usize {
            let mut b = [0u8; 4];
            l.rd_bytes(i as u32 * sz, &mut b[..sz as usize]);
            if 7 - i != X86_ESP {
                self.x_setr(7 - i, sz, u32::from_le_bytes(b));
            }
        }
        self.x86.r[X86_ESP] = sp.wrapping_add(8 * sz);
        Ok(())
    }

    /// ENTER imm16, imm8 (32-bit operand size only).
    pub(crate) fn x_enter(&mut self) -> Res {
        let size = self.x_fw()?;
        let level = self.x_fb()? & ENTER_LEVEL_MASK;
        if self.x86.o16 {
            return self.x_undef();
        }
        let sp = self.x86.r[X86_ESP];
        let mut ebp = self.x86.r[X86_EBP];
        // Values to push: EBP, then (level > 0) the level-1 outer frame pointers and the new frame pointer.
        let frame = sp.wrapping_sub(4);
        let mut vals = [0u32; 33];
        vals[0] = ebp;
        let mut n = 1;
        if level > 0 {
            for _ in 1..level {
                ebp = ebp.wrapping_sub(4);
                vals[n] = self.x_rd(ebp, 4)?;
                n += 1;
            }
            vals[n] = frame;
            n += 1;
        }
        let bytes = 4 * n as u32;
        let low = sp.wrapping_sub(bytes);
        let l = self.x_loc(low, bytes, true)?;
        for (k, v) in vals[..n].iter().enumerate() {
            // vals[0] is pushed first, at the highest address.
            l.wr32_at(bytes - 4 * (k as u32 + 1), *v);
        }
        self.x86.r[X86_EBP] = frame;
        self.x86.r[X86_ESP] = low.wrapping_sub(size);
        Ok(())
    }

    /// LEAVE: ESP = EBP, POP EBP.
    pub(crate) fn x_leave(&mut self) -> Res {
        let sz = self.x_osz();
        let bp = self.x86.r[X86_EBP];
        let v = self.x_rd(bp, sz)?;
        self.x86.r[X86_ESP] = bp.wrapping_add(sz);
        self.x_setr(X86_EBP, sz, v);
        Ok(())
    }

    /// CPUID: a Pentium-class "GenuineIntel", family 5, with FPU, TSC, CX8 and CMOV. Other leaves return 0.
    pub(crate) fn x_cpuid(&mut self) {
        let r = &mut self.x86.r;
        let (a, b, c, d) = match r[X86_EAX] {
            0 => (CPUID_MAX_LEAF, CPUID_VENDOR_EBX, CPUID_VENDOR_ECX, CPUID_VENDOR_EDX),
            1 => (CPUID_SIGNATURE, 0, 0, CPUID_FEATURES),
            _ => (0, 0, 0, 0),
        };
        r[X86_EAX] = a;
        r[X86_EBX] = b;
        r[X86_ECX] = c;
        r[X86_EDX] = d;
    }

    /// RDTSC: EDX:EAX = instructions executed (including those of the current run).
    pub(crate) fn x_rdtsc(&mut self) {
        let t = self.insn_count().wrapping_add(self.x86.done as u64);
        self.x86.r[X86_EAX] = t as u32;
        self.x86.r[X86_EDX] = (t >> 32) as u32;
    }
}
