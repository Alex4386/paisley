//! CString (Unicode): m_pchData points past a CStringData header {nRefs, nDataLength, nAllocLength}; the empty
//! string is a shared static (nRefs -1). Copies share the data and bump nRefs, writes copy first.

use super::cont::{core, done, Step};
use super::data::{self, NIL_STRING};
use super::layout::*;
use super::{addr, wunits, Args, Native, MFC};
use crate::api::{ApiCall, ApiResult};
use crate::crt::printf::{format as printf, FmtArgs, FmtOpts};
use crate::emu::Emu;
use crate::{kernel, mem};

pub const FORMAT: &str = "?Format@CString@@QAAXPBGZZ";
/// Longest string CString::LoadString reads.
const LOAD_STRING_MAX: u32 = 256;

fn nil(emu: &mut Emu) -> u32 {
    addr(emu, NIL_STRING) + STR_HDR
}

fn hdr(emu: &mut Emu, s: u32) -> u32 {
    mem::r32(emu, s) - STR_HDR
}

pub fn len(emu: &mut Emu, s: u32) -> u32 {
    let d = mem::r32(emu, s);
    mem::r32(emu, d - 8)
}

/// The characters of the CString at `s`.
pub fn get(emu: &mut Emu, s: u32) -> Vec<u16> {
    let d = mem::r32(emu, s);
    let n = mem::r32(emu, d - 8) as usize;
    let b = mem::read(emu, d, n * 2);
    b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect()
}

/// CString::Init: the shared empty string.
pub fn init(emu: &mut Emu, s: u32) {
    let n = nil(emu);
    mem::w32(emu, s, n);
}

/// Release: drop this reference (free at zero), then point at the empty string.
pub fn release(emu: &mut Emu, s: u32) {
    let d = mem::r32(emu, s);
    let n = nil(emu);
    if d != n && d != 0 {
        let h = d - STR_HDR;
        let refs = mem::r32(emu, h) as i32 - 1;
        mem::w32(emu, h, refs as u32);
        if refs <= 0 {
            kernel::heap_free(emu, h);
        }
    }
    mem::w32(emu, s, n);
}

/// AllocBuffer: fresh data for `n` characters (length `n`, not shared).
fn alloc(emu: &mut Emu, s: u32, n: u32) {
    if n == 0 {
        init(emu, s);
        return;
    }
    let h = kernel::heap_alloc(emu, STR_HDR + 2 * (n + 1), false);
    mem::w32(emu, h, 1);
    mem::w32(emu, h + 4, n);
    mem::w32(emu, h + 8, n);
    mem::w16(emu, h + STR_HDR + 2 * n, 0);
    mem::w32(emu, s, h + STR_HDR);
}

/// Replaces the contents (AssignCopy).
pub fn set(emu: &mut Emu, s: u32, units: &[u16]) {
    let n = units.len() as u32;
    let d = mem::r32(emu, s);
    let h = d - STR_HDR;
    let n_ok = d != nil(emu) && mem::r32(emu, h) as i32 <= 1 && mem::r32(emu, h + 8) >= n && n > 0;
    if !n_ok {
        release(emu, s);
        alloc(emu, s, n);
    }
    if n > 0 {
        let d = mem::r32(emu, s);
        super::write_units(emu, d, units);
        mem::w32(emu, d - 8, n);
    }
}

/// A CString object at `s` constructed from `units`.
pub fn construct(emu: &mut Emu, s: u32, units: &[u16]) {
    init(emu, s);
    set(emu, s, units);
}

/// ??0CString@@QAA@XZ
fn ctor(emu: &mut Emu, a: &Args) -> Step {
    init(emu, a.r[0]);
    done(a.r[0])
}

/// ??0CString@@QAA@PBG@Z: a string, or a string resource when the pointer is a MAKEINTRESOURCE id.
fn ctor_psz(emu: &mut Emu, a: &Args) -> Step {
    let [this, p, _, _] = a.r;
    init(emu, this);
    if p != 0 && p >> 16 == 0 {
        load_string(emu, this, p & 0xffff);
    } else {
        let u = wunits(emu, p);
        set(emu, this, &u);
    }
    done(this)
}

/// CString::LoadString from the resource module.
pub fn load_string(emu: &mut Emu, s: u32, id: u32) -> bool {
    let ms = addr(emu, data::MODULE_STATE);
    let hres = mem::r32(emu, ms + MS_HRES);
    let buf = kernel::heap_alloc(emu, 2 * LOAD_STRING_MAX, true);
    let n = core(emu, "LoadStringW", &[hres, id, buf, LOAD_STRING_MAX]);
    let u = wunits(emu, buf);
    kernel::heap_free(emu, buf);
    set(emu, s, &u);
    n != 0
}

/// ??1CString@@QAA@XZ
fn dtor(emu: &mut Emu, a: &Args) -> Step {
    release(emu, a.r[0]);
    done(0)
}

/// ??4CString@@QAAABV0@ABV0@@Z: shares the data unless either side is locked (nRefs < 0) or static.
fn assign(emu: &mut Emu, a: &Args) -> Step {
    let [this, src, _, _] = a.r;
    let (d, sd) = (mem::r32(emu, this), mem::r32(emu, src));
    if d == sd {
        return done(this);
    }
    let n = nil(emu);
    let locked = |emu: &mut Emu, p: u32| p != n && (mem::r32(emu, p - STR_HDR) as i32) < 0;
    if (locked(emu, d) && d != n) || locked(emu, sd) || sd == n {
        let u = get(emu, src);
        set(emu, this, &u);
    } else {
        release(emu, this);
        let h = hdr(emu, src);
        let refs = mem::r32(emu, h);
        mem::w32(emu, h, refs + 1);
        mem::w32(emu, this, sd);
    }
    done(this)
}

/// ??4CString@@QAAABV0@PBG@Z
fn assign_psz(emu: &mut Emu, a: &Args) -> Step {
    let u = wunits(emu, a.r[1]);
    set(emu, a.r[0], &u);
    done(a.r[0])
}

/// ??YCString@@QAAABV0@PBG@Z (+=)
fn append_psz(emu: &mut Emu, a: &Args) -> Step {
    let mut u = get(emu, a.r[0]);
    u.extend(wunits(emu, a.r[1]));
    set(emu, a.r[0], &u);
    done(a.r[0])
}

/// ??H@YA?AVCString@@ABV0@0@Z (result, a, b)
fn plus(emu: &mut Emu, a: &Args) -> Step {
    let mut u = get(emu, a.r[1]);
    u.extend(get(emu, a.r[2]));
    construct(emu, a.r[0], &u);
    done(a.r[0])
}

/// ??H@YA?AVCString@@ABV0@PBG@Z (result, a, psz)
fn plus_psz(emu: &mut Emu, a: &Args) -> Step {
    let mut u = get(emu, a.r[1]);
    u.extend(wunits(emu, a.r[2]));
    construct(emu, a.r[0], &u);
    done(a.r[0])
}

/// ?Mid@CString@@QBA?AV1@HH@Z (this, result, nFirst, nCount)
fn mid(emu: &mut Emu, a: &Args) -> Step {
    let u = get(emu, a.r[0]);
    let n = u.len() as i32;
    let first = (a.r[2] as i32).clamp(0, n);
    let count = (a.r[3] as i32).max(0).min(n - first);
    construct(emu, a.r[1], &u[first as usize..(first + count) as usize]);
    done(a.r[1])
}

/// ?Left@CString@@QBA?AV1@H@Z (this, result, nCount)
fn left(emu: &mut Emu, a: &Args) -> Step {
    let u = get(emu, a.r[0]);
    let c = (a.r[2] as i32).clamp(0, u.len() as i32) as usize;
    construct(emu, a.r[1], &u[..c]);
    done(a.r[1])
}

/// ?Right@CString@@QBA?AV1@H@Z (this, result, nCount)
fn right(emu: &mut Emu, a: &Args) -> Step {
    let u = get(emu, a.r[0]);
    let c = (a.r[2] as i32).clamp(0, u.len() as i32) as usize;
    construct(emu, a.r[1], &u[u.len() - c..]);
    done(a.r[1])
}

/// ?GetBuffer@CString@@QAAPAGH@Z: an unshared buffer of at least nMinBufLength characters.
fn get_buffer(emu: &mut Emu, a: &Args) -> Step {
    let p = buffer(emu, a.r[0], a.r[1]);
    done(p)
}

/// CString::GetBuffer: makes the data unshared with room for `min` characters, returns it.
pub fn buffer(emu: &mut Emu, this: u32, min: u32) -> u32 {
    let d = mem::r32(emu, this);
    let n = nil(emu);
    let h = d - STR_HDR;
    let shared = d == n || mem::r32(emu, h) as i32 > 1;
    if shared || (min as i32) > mem::r32(emu, h + 8) as i32 {
        let u = get(emu, this);
        let cap = (min as i32).max(u.len() as i32) as u32;
        release(emu, this);
        alloc(emu, this, cap);
        let d = mem::r32(emu, this);
        super::write_units(emu, d, &u);
        mem::w32(emu, d - 8, u.len() as u32);
    }
    mem::r32(emu, this)
}

fn trim(emu: &mut Emu, a: &Args, left: bool) -> Step {
    let u = get(emu, a.r[0]);
    let set_chars = wunits(emu, a.r[1]);
    let keep = |c: &u16| !set_chars.contains(c);
    let out: Vec<u16> = if left {
        u.iter().skip_while(|c| !keep(c)).copied().collect()
    } else {
        let end = u.iter().rposition(keep).map_or(0, |i| i + 1);
        u[..end].to_vec()
    };
    if out.len() != u.len() {
        set(emu, a.r[0], &out);
    }
    done(0)
}

/// ?TrimLeft@CString@@QAAXPBG@Z
fn trim_left(emu: &mut Emu, a: &Args) -> Step {
    trim(emu, a, true)
}

/// ?TrimRight@CString@@QAAXPBG@Z
fn trim_right(emu: &mut Emu, a: &Args) -> Step {
    trim(emu, a, false)
}

/// ?Remove@CString@@QAAHG@Z: removes every chRemove, returns the count.
fn remove(emu: &mut Emu, a: &Args) -> Step {
    let ch = a.r[1] as u16;
    let u = get(emu, a.r[0]);
    let out: Vec<u16> = u.iter().copied().filter(|&c| c != ch).collect();
    let removed = (u.len() - out.len()) as u32;
    if removed != 0 {
        set(emu, a.r[0], &out);
    }
    done(removed)
}

/// ?Insert@CString@@QAAHHPBG@Z: returns the new length.
fn insert(emu: &mut Emu, a: &Args) -> Step {
    let mut u = get(emu, a.r[0]);
    let ins = wunits(emu, a.r[2]);
    if !ins.is_empty() {
        let at = (a.r[1] as i32).clamp(0, u.len() as i32) as usize;
        u.splice(at..at, ins);
        set(emu, a.r[0], &u);
    }
    done(u.len() as u32)
}

struct CallArgs<'a> {
    e: &'a mut Emu,
    c: &'a ApiCall,
    i: usize,
}

impl FmtArgs for CallArgs<'_> {
    fn next(&mut self) -> u32 {
        let v = self.c.arg(self.e, self.i);
        self.i += 1;
        v
    }
    fn astr(&mut self, addr: u32, max: Option<usize>) -> Vec<u8> {
        let mut v = Vec::new();
        let mut a = addr;
        while max.is_none_or(|m| v.len() < m) {
            let b = mem::r8(self.e, a) as u8;
            if b == 0 {
                break;
            }
            v.push(b);
            a += 1;
        }
        v
    }
    fn wstr(&mut self, addr: u32, max: Option<usize>) -> Vec<u16> {
        let mut v = wunits(self.e, addr);
        if let Some(m) = max {
            v.truncate(m);
        }
        v
    }
    fn store(&mut self, addr: u32, value: u32, size: u32) {
        if size == 2 { mem::w16(self.e, addr, value) } else { mem::w32(self.e, addr, value) }
    }
}

/// ?Format@CString@@QAAXPBGZZ (this, lpszFormat, ...): variadic, so it reads its own arguments.
pub fn format(emu: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let this = c.regs[0];
    let fmt = wunits(emu, c.regs[1]);
    let out = {
        let mut args = CallArgs { e: emu, c, i: 2 };
        printf(&fmt, FmtOpts::wide(), &mut args)
    };
    set(emu, this, &out);
    ApiResult::Void
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (MFC, "??0CString@@QAA@XZ", ctor),
    (MFC, "??0CString@@QAA@PBG@Z", ctor_psz),
    (MFC, "??1CString@@QAA@XZ", dtor),
    (MFC, "??4CString@@QAAABV0@ABV0@@Z", assign),
    (MFC, "??4CString@@QAAABV0@PBG@Z", assign_psz),
    (MFC, "??YCString@@QAAABV0@PBG@Z", append_psz),
    (MFC, "??H@YA?AVCString@@ABV0@0@Z", plus),
    (MFC, "??H@YA?AVCString@@ABV0@PBG@Z", plus_psz),
    (MFC, "?Mid@CString@@QBA?AV1@HH@Z", mid),
    (MFC, "?Left@CString@@QBA?AV1@H@Z", left),
    (MFC, "?Right@CString@@QBA?AV1@H@Z", right),
    (MFC, "?GetBuffer@CString@@QAAPAGH@Z", get_buffer),
    (MFC, "?TrimLeft@CString@@QAAXPBG@Z", trim_left),
    (MFC, "?TrimRight@CString@@QAAXPBG@Z", trim_right),
    (MFC, "?Remove@CString@@QAAHG@Z", remove),
    (MFC, "?Insert@CString@@QAAHHPBG@Z", insert),
];
