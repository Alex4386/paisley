//! String instructions MOVS, CMPS, STOS, LODS, SCAS with REP/REPE/REPNE and the direction flag.
//!
//! The source (ESI) honours a segment override, the destination (EDI) always uses ES (base 0). Each iteration
//! translates its operands before it changes anything, so an exit leaves ECX/ESI/EDI at an iteration boundary.

use super::alu::ALU_CMP;
use crate::abi::*;
use crate::cpu::{Core, Res, Stop};

/// Iterations one step of a REP string instruction runs at most; it counts as one instruction against the
/// budget. If iterations remain, EIP stays on the instruction and the next step continues.
pub(crate) const REP_CHUNK: u32 = 4096;

// String opcodes with the size bit cleared.
const S_MOVS: u32 = 0xA4;
const S_CMPS: u32 = 0xA6;
const S_STOS: u32 = 0xAA;
const S_LODS: u32 = 0xAC;
const S_SCAS: u32 = 0xAE;
const REPNE: u8 = 0xF2;

impl Core {
    pub(crate) fn x_string_op(&mut self, op: u32) -> Res {
        let sz = if op & 1 == 0 { 1 } else { self.x_osz() };
        let kind = op & !1;
        let rep = self.x86.rep;
        if rep == 0 {
            return self.x_str_once(kind, sz);
        }
        let compares = kind == S_CMPS || kind == S_SCAS;
        let mut n = 0;
        loop {
            let ecx = self.x86.r[X86_ECX];
            if ecx == 0 {
                return Ok(());
            }
            if n >= REP_CHUNK {
                // Continue with the same instruction in the next step.
                self.x86.ipos = 0;
                return Ok(());
            }
            if (kind == S_MOVS || kind == S_STOS) && !self.x86.df() {
                let k = self.x_rep_fast(kind, sz, ecx.min(REP_CHUNK - n))?;
                if k > 0 {
                    n += k;
                    continue;
                }
            }
            self.x_str_once(kind, sz)?;
            self.x86.r[X86_ECX] = ecx - 1;
            n += 1;
            if compares && (self.x86.zf() == (rep == REPNE)) {
                return Ok(());
            }
        }
    }

    /// One iteration (without the ECX update).
    fn x_str_once(&mut self, kind: u32, sz: u32) -> Res {
        let step = if self.x86.df() { sz.wrapping_neg() } else { sz };
        let esi = self.x86.r[X86_ESI];
        let edi = self.x86.r[X86_EDI];
        let si = esi.wrapping_add(self.x86.seg);
        match kind {
            S_MOVS => {
                let s = self.x_loc(si, sz, false)?;
                let d = self.x_loc(edi, sz, true)?;
                d.wr(sz, s.rd(sz));
                self.x86.r[X86_ESI] = esi.wrapping_add(step);
                self.x86.r[X86_EDI] = edi.wrapping_add(step);
            }
            S_CMPS => {
                let s = self.x_loc(si, sz, false)?;
                let d = self.x_loc(edi, sz, false)?;
                self.x_alu(ALU_CMP, s.rd(sz), d.rd(sz), sz);
                self.x86.r[X86_ESI] = esi.wrapping_add(step);
                self.x86.r[X86_EDI] = edi.wrapping_add(step);
            }
            S_STOS => {
                self.x_wr(edi, sz, self.x_getr(X86_EAX, sz))?;
                self.x86.r[X86_EDI] = edi.wrapping_add(step);
            }
            S_LODS => {
                let v = self.x_rd(si, sz)?;
                self.x_setr(X86_EAX, sz, v);
                self.x86.r[X86_ESI] = esi.wrapping_add(step);
            }
            _ => {
                let b = self.x_rd(edi, sz)?;
                self.x_alu(ALU_CMP, self.x_getr(X86_EAX, sz), b, sz);
                self.x86.r[X86_EDI] = edi.wrapping_add(step);
            }
        }
        Ok(())
    }

    /// REP MOVS / REP STOS with DF = 0: up to max elements that stay inside the current source and destination
    /// pages, at once. Returns the elements done (0 when the next element crosses a page: the caller does it).
    fn x_rep_fast(&mut self, kind: u32, sz: u32, max: u32) -> Result<u32, Stop> {
        let room = |a: u32| (PAGE_SIZE - (a & PAGE_MASK)) / sz;
        let edi = self.x86.r[X86_EDI];
        let esi = self.x86.r[X86_ESI];
        let si = esi.wrapping_add(self.x86.seg);
        let mut k = max.min(room(edi));
        if kind == S_MOVS {
            k = k.min(room(si));
        }
        if k == 0 {
            return Ok(0);
        }
        let len = (k * sz) as usize;
        if kind == S_MOVS {
            let s = self.rp(si)?;
            let d = self.wp(edi)?;
            let (sa, da) = (s as usize, d as usize);
            // SAFETY: both ranges lie inside translated pages (k elements fit in each page).
            unsafe {
                if da <= sa || da >= sa + len {
                    // No overlap, or the destination is below the source: a forward copy equals memmove.
                    core::ptr::copy(s, d, len);
                } else {
                    // Overlapping with the destination above: element by element, as the CPU does.
                    for i in 0..k as usize {
                        let o = i * sz as usize;
                        match sz {
                            1 => d.add(o).write(s.add(o).read()),
                            2 => (d.add(o) as *mut u16).write_unaligned((s.add(o) as *const u16).read_unaligned()),
                            _ => (d.add(o) as *mut u32).write_unaligned((s.add(o) as *const u32).read_unaligned()),
                        }
                    }
                }
            }
            self.x86.r[X86_ESI] = esi.wrapping_add(len as u32);
        } else {
            let d = self.wp(edi)?;
            let v = self.x_getr(X86_EAX, sz);
            // SAFETY: the range lies inside one translated, writable page.
            unsafe {
                match sz {
                    1 => core::ptr::write_bytes(d, v as u8, len),
                    2 => {
                        for i in 0..k as usize {
                            (d.add(2 * i) as *mut u16).write_unaligned((v as u16).to_le());
                        }
                    }
                    _ => {
                        for i in 0..k as usize {
                            (d.add(4 * i) as *mut u32).write_unaligned(v.to_le());
                        }
                    }
                }
            }
        }
        self.x86.r[X86_EDI] = edi.wrapping_add(len as u32);
        self.x86.r[X86_ECX] = self.x86.r[X86_ECX].wrapping_sub(k);
        Ok(k)
    }
}
