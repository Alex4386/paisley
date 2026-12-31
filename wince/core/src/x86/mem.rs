//! x86 data access: little-endian, unaligned, page-crossing; and the stack.
//!
//! Every helper translates the whole operand (both pages of a page-crossing access) before it reads or writes, so
//! a faulting access changes nothing. Instructions with several memory operands translate them all first.

use crate::abi::*;
use crate::cpu::{Core, Res, Stop};

/// The host location of a guest range of at most PAGE_SIZE bytes: n0 bytes at p0, the rest at p1 (next page).
#[derive(Clone, Copy)]
pub(crate) struct Loc {
    p0: *mut u8,
    p1: *mut u8,
    n0: u32,
}

impl Loc {
    #[inline(always)]
    fn byte(&self, i: u32) -> *mut u8 {
        // SAFETY: the range was translated; byte i lies in the first or second page.
        unsafe {
            if i < self.n0 { self.p0.add(i as usize) } else { self.p1.add((i - self.n0) as usize) }
        }
    }

    /// Reads sz (1, 2 or 4) bytes at offset 0.
    #[inline(always)]
    pub(crate) fn rd(&self, sz: u32) -> u32 {
        if self.n0 >= sz {
            // SAFETY: sz bytes at p0 lie inside one translated page.
            unsafe {
                match sz {
                    1 => self.p0.read() as u32,
                    2 => u16::from_le((self.p0 as *const u16).read_unaligned()) as u32,
                    _ => u32::from_le((self.p0 as *const u32).read_unaligned()),
                }
            }
        } else {
            let mut v = 0;
            for i in 0..sz {
                // SAFETY: see byte().
                v |= (unsafe { self.byte(i).read() } as u32) << (8 * i);
            }
            v
        }
    }

    /// Writes sz (1, 2 or 4) bytes at offset 0.
    #[inline(always)]
    pub(crate) fn wr(&self, sz: u32, v: u32) {
        if self.n0 >= sz {
            // SAFETY: sz bytes at p0 lie inside one translated, writable page.
            unsafe {
                match sz {
                    1 => self.p0.write(v as u8),
                    2 => (self.p0 as *mut u16).write_unaligned((v as u16).to_le()),
                    _ => (self.p0 as *mut u32).write_unaligned(v.to_le()),
                }
            }
        } else {
            for i in 0..sz {
                // SAFETY: see byte().
                unsafe { self.byte(i).write((v >> (8 * i)) as u8) };
            }
        }
    }

    /// Copies bytes [off, off + out.len()) of the range into out.
    pub(crate) fn rd_bytes(&self, off: u32, out: &mut [u8]) {
        for (i, b) in out.iter_mut().enumerate() {
            // SAFETY: see byte().
            *b = unsafe { self.byte(off + i as u32).read() };
        }
    }

    /// Copies data to bytes [off, off + data.len()) of the range.
    pub(crate) fn wr_bytes(&self, off: u32, data: &[u8]) {
        for (i, &b) in data.iter().enumerate() {
            // SAFETY: see byte().
            unsafe { self.byte(off + i as u32).write(b) };
        }
    }

    /// Reads a little-endian u32 at byte offset off.
    pub(crate) fn rd32_at(&self, off: u32) -> u32 {
        let mut b = [0u8; 4];
        self.rd_bytes(off, &mut b);
        u32::from_le_bytes(b)
    }

    pub(crate) fn wr32_at(&self, off: u32, v: u32) {
        self.wr_bytes(off, &v.to_le_bytes());
    }
}

impl Core {
    /// Translates [addr, addr + len) (len 1..=PAGE_SIZE) for reading or writing. Faults report the operand address,
    /// or the start of the second page if only that one is bad.
    #[inline(always)]
    pub(crate) fn x_loc(&mut self, addr: u32, len: u32, write: bool) -> Result<Loc, Stop> {
        if (addr & PAGE_MASK) + len <= PAGE_SIZE {
            let p0 = if write { self.wp(addr)? } else { self.rp(addr)? };
            return Ok(Loc { p0, p1: core::ptr::null_mut(), n0: len });
        }
        self.x_loc_split(addr, write)
    }

    #[cold]
    #[inline(never)]
    fn x_loc_split(&mut self, addr: u32, write: bool) -> Result<Loc, Stop> {
        let second = (addr & !PAGE_MASK).wrapping_add(PAGE_SIZE);
        if !self.mem.probe(second, write) && self.mem.probe(addr, write) {
            // Only the second page is bad: fault on it without touching the first page's PTE flags.
            return Err(self.dfault(second, write));
        }
        let p0 = if write { self.wp(addr)? } else { self.rp(addr)? };
        let p1 = if write { self.wp(second)? } else { self.rp(second)? };
        Ok(Loc { p0, p1, n0: PAGE_SIZE - (addr & PAGE_MASK) })
    }

    /// Reads sz (1, 2 or 4) bytes.
    #[inline(always)]
    pub(crate) fn x_rd(&mut self, addr: u32, sz: u32) -> Result<u32, Stop> {
        if addr & PAGE_MASK <= PAGE_SIZE - sz {
            let p = self.rp(addr)?;
            // SAFETY: sz bytes at p lie inside one valid page.
            return Ok(unsafe {
                match sz {
                    1 => p.read() as u32,
                    2 => u16::from_le((p as *const u16).read_unaligned()) as u32,
                    _ => u32::from_le((p as *const u32).read_unaligned()),
                }
            });
        }
        Ok(self.x_loc(addr, sz, false)?.rd(sz))
    }

    /// Writes sz (1, 2 or 4) bytes.
    #[inline(always)]
    pub(crate) fn x_wr(&mut self, addr: u32, sz: u32, v: u32) -> Res {
        if addr & PAGE_MASK <= PAGE_SIZE - sz {
            let p = self.wp(addr)?;
            // SAFETY: sz bytes at p lie inside one valid, writable page.
            unsafe {
                match sz {
                    1 => p.write(v as u8),
                    2 => (p as *mut u16).write_unaligned((v as u16).to_le()),
                    _ => (p as *mut u32).write_unaligned(v.to_le()),
                }
            }
            return Ok(());
        }
        self.x_loc(addr, sz, true)?.wr(sz, v);
        Ok(())
    }

    /// Reads 8 bytes.
    pub(crate) fn x_rd64(&mut self, addr: u32) -> Result<u64, Stop> {
        let l = self.x_loc(addr, 8, false)?;
        let mut b = [0u8; 8];
        l.rd_bytes(0, &mut b);
        Ok(u64::from_le_bytes(b))
    }

    // ───────────── stack ─────────────

    /// PUSH of sz (2 or 4) bytes.
    #[inline(always)]
    pub(crate) fn x_push(&mut self, v: u32, sz: u32) -> Res {
        let a = self.x86.r[X86_ESP].wrapping_sub(sz);
        self.x_wr(a, sz, v)?;
        self.x86.r[X86_ESP] = a;
        Ok(())
    }

    /// POP of sz (2 or 4) bytes.
    #[inline(always)]
    pub(crate) fn x_pop(&mut self, sz: u32) -> Result<u32, Stop> {
        let sp = self.x86.r[X86_ESP];
        let v = self.x_rd(sp, sz)?;
        self.x86.r[X86_ESP] = sp.wrapping_add(sz);
        Ok(v)
    }
}
