//! The rest of CString (copy and ANSI construction, concatenation, searching, in-place edits, buffer control),
//! CStringList::RemoveAll and the string helpers AfxExtractSubString, AfxGetEmptyString and AfxIsValidString.
//! Behaviour follows the release mfcce400.dll: searches return -1 when not found, edits copy shared data first.

use super::cont::{core, done, Step};
use super::cstring::{buffer, construct, get, init, len, release, set};
use super::data::EMPTY_STRING;
use super::layout::*;
use super::{addr, wunits, Args, Native, MFC};
use crate::crt::constants::{CP_ACP, CT_SPACE};
use crate::crt::{ctype, nls};
use crate::emu::Emu;
use crate::mem;

const NOT_FOUND: u32 = u32::MAX;

/// The NUL-terminated ANSI string at `p` (code page CP_ACP) as UTF-16.
fn ansi(emu: &mut Emu, p: u32) -> Vec<u16> {
    if p == 0 {
        return Vec::new();
    }
    let mut bytes = Vec::new();
    let mut a = p;
    loop {
        let b = mem::r8(emu, a) as u8;
        if b == 0 || bytes.len() >= 1 << 20 {
            break;
        }
        bytes.push(b);
        a += 1;
    }
    let mut u = nls::mb_to_wide(&bytes, CP_ACP, 0).unwrap_or_default();
    if let Some(z) = u.iter().position(|&c| c == 0) {
        u.truncate(z);
    }
    u
}

/// ??0CString@@QAA@ABV0@@Z: shares the source's data unless it is locked (nRefs < 0), else copies.
fn copy_ctor(emu: &mut Emu, a: &Args) -> Step {
    let [this, src, _, _] = a.r;
    let d = mem::r32(emu, src);
    let h = d - STR_HDR;
    let refs = mem::r32(emu, h) as i32;
    if refs >= 0 {
        mem::w32(emu, h, (refs + 1) as u32);
        mem::w32(emu, this, d);
    } else {
        let u = get(emu, src);
        construct(emu, this, &u);
    }
    done(this)
}

/// ??0CString@@QAA@PBD@Z
fn ctor_ansi(emu: &mut Emu, a: &Args) -> Step {
    let u = ansi(emu, a.r[1]);
    construct(emu, a.r[0], &u);
    done(a.r[0])
}

/// ??4CString@@QAAABV0@PBD@Z
fn assign_ansi(emu: &mut Emu, a: &Args) -> Step {
    let u = ansi(emu, a.r[1]);
    set(emu, a.r[0], &u);
    done(a.r[0])
}

/// ??H@YA?AVCString@@PBGABV0@@Z (result, psz, str)
fn plus_psz_str(emu: &mut Emu, a: &Args) -> Step {
    let mut u = wunits(emu, a.r[1]);
    u.extend(get(emu, a.r[2]));
    construct(emu, a.r[0], &u);
    done(a.r[0])
}

/// ??YCString@@QAAABV0@ABV0@@Z (+= CString)
fn append_str(emu: &mut Emu, a: &Args) -> Step {
    let mut u = get(emu, a.r[0]);
    u.extend(get(emu, a.r[1]));
    set(emu, a.r[0], &u);
    done(a.r[0])
}

/// ??YCString@@QAAABV0@G@Z (+= TCHAR)
fn append_ch(emu: &mut Emu, a: &Args) -> Step {
    let mut u = get(emu, a.r[0]);
    u.push(a.r[1] as u16);
    set(emu, a.r[0], &u);
    done(a.r[0])
}

/// ?Empty@CString@@QAAXXZ: releases the data, or (locked) assigns the empty string.
fn empty(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    if len(emu, this) == 0 {
        return done(0);
    }
    let h = mem::r32(emu, this) - STR_HDR;
    if mem::r32(emu, h) as i32 >= 0 {
        release(emu, this);
    } else {
        set(emu, this, &[]);
    }
    done(0)
}

fn find_from(u: &[u16], sub: &[u16], start: usize) -> u32 {
    if sub.is_empty() {
        return start as u32;
    }
    u[start..].windows(sub.len()).position(|w| w == sub).map_or(NOT_FOUND, |i| (start + i) as u32)
}

/// ?Find@CString@@QBAHGH@Z (this, ch, nStart)
fn find_ch_from(emu: &mut Emu, a: &Args) -> Step {
    let u = get(emu, a.r[0]);
    let start = a.r[2] as i32;
    if start < 0 || start as usize >= u.len() {
        return done(NOT_FOUND);
    }
    let ch = a.r[1] as u16;
    done(u[start as usize..].iter().position(|&c| c == ch).map_or(NOT_FOUND, |i| (start as usize + i) as u32))
}

/// ?Find@CString@@QBAHG@Z
fn find_ch(emu: &mut Emu, a: &Args) -> Step {
    find_ch_from(emu, &Args { r: [a.r[0], a.r[1], 0, 0], sp: 0 })
}

/// ?Find@CString@@QBAHPBGH@Z (this, lpszSub, nStart)
fn find_sub_from(emu: &mut Emu, a: &Args) -> Step {
    let u = get(emu, a.r[0]);
    let start = a.r[2] as i32;
    if start < 0 || start as usize > u.len() {
        return done(NOT_FOUND);
    }
    let sub = wunits(emu, a.r[1]);
    done(find_from(&u, &sub, start as usize))
}

/// ?Find@CString@@QBAHPBG@Z
fn find_sub(emu: &mut Emu, a: &Args) -> Step {
    find_sub_from(emu, &Args { r: [a.r[0], a.r[1], 0, 0], sp: 0 })
}

/// ?ReverseFind@CString@@QBAHG@Z (wcsrchr: the terminator matches NUL)
fn reverse_find(emu: &mut Emu, a: &Args) -> Step {
    let u = get(emu, a.r[0]);
    let ch = a.r[1] as u16;
    if ch == 0 {
        return done(u.len() as u32);
    }
    done(u.iter().rposition(|&c| c == ch).map_or(NOT_FOUND, |i| i as u32))
}

/// Sets the length of an unshared buffer and its terminator.
fn set_length(emu: &mut Emu, this: u32, n: u32) {
    let d = mem::r32(emu, this);
    mem::w32(emu, d - 8, n);
    mem::w16(emu, d + 2 * n, 0);
}

/// ?GetBufferSetLength@CString@@QAAPAGH@Z
fn get_buffer_set_length(emu: &mut Emu, a: &Args) -> Step {
    let [this, n, _, _] = a.r;
    let p = buffer(emu, this, n);
    if n != 0 {
        set_length(emu, this, n);
    }
    done(p)
}

/// ?ReleaseBuffer@CString@@QAAXH@Z: -1 measures the string up to its NUL.
fn release_buffer(emu: &mut Emu, a: &Args) -> Step {
    let [this, n, _, _] = a.r;
    let cur = len(emu, this);
    let d = buffer(emu, this, cur);
    let n = if n as i32 == -1 { wunits(emu, d).len() as u32 } else { n };
    if mem::r32(emu, this) != addr(emu, super::data::NIL_STRING) + STR_HDR {
        set_length(emu, this, n);
    }
    done(0)
}

/// ?Insert@CString@@QAAHHG@Z: returns the new length.
fn insert_ch(emu: &mut Emu, a: &Args) -> Step {
    let mut u = get(emu, a.r[0]);
    let at = (a.r[1] as i32).clamp(0, u.len() as i32) as usize;
    u.insert(at, a.r[2] as u16);
    set(emu, a.r[0], &u);
    done(u.len() as u32)
}

/// ?MakeUpper@CString@@QAAXXZ (CharUpperW)
fn make_upper(emu: &mut Emu, a: &Args) -> Step {
    let u = get(emu, a.r[0]);
    let up: Vec<u16> = u.iter().map(|&c| ctype::to_upper_w(c)).collect();
    if up != u {
        set(emu, a.r[0], &up);
    }
    done(0)
}

/// ?Mid@CString@@QBA?AV1@H@Z (this, result, nFirst): the rest from nFirst.
fn mid_rest(emu: &mut Emu, a: &Args) -> Step {
    let u = get(emu, a.r[0]);
    let first = (a.r[2] as i32).clamp(0, u.len() as i32) as usize;
    construct(emu, a.r[1], &u[first..]);
    done(a.r[1])
}

/// ?Replace@CString@@QAAHGG@Z: returns how many characters changed.
fn replace_ch(emu: &mut Emu, a: &Args) -> Step {
    let (old, new) = (a.r[1] as u16, a.r[2] as u16);
    let u = get(emu, a.r[0]);
    let count = u.iter().filter(|&&c| c == old).count() as u32;
    if old != new && count != 0 {
        let out: Vec<u16> = u.iter().map(|&c| if c == old { new } else { c }).collect();
        set(emu, a.r[0], &out);
    }
    done(count)
}

/// ?Replace@CString@@QAAHPBG0@Z: non-overlapping occurrences, left to right; returns the count.
fn replace_sub(emu: &mut Emu, a: &Args) -> Step {
    let old = wunits(emu, a.r[1]);
    if old.is_empty() {
        return done(0);
    }
    let new = wunits(emu, a.r[2]);
    let u = get(emu, a.r[0]);
    let (mut out, mut i, mut count) = (Vec::with_capacity(u.len()), 0, 0u32);
    while i < u.len() {
        if u[i..].starts_with(&old) {
            out.extend_from_slice(&new);
            i += old.len();
            count += 1;
        } else {
            out.push(u[i]);
            i += 1;
        }
    }
    if count != 0 {
        set(emu, a.r[0], &out);
    }
    done(count)
}

/// ?SetAt@CString@@QAAXHG@Z
fn set_at(emu: &mut Emu, a: &Args) -> Step {
    let [this, i, ch, _] = a.r;
    let n = len(emu, this);
    if i < n {
        let d = buffer(emu, this, n);
        mem::w16(emu, d + 2 * i, ch);
    }
    done(0)
}

fn is_space(c: u16) -> bool {
    ctype::wide_bits(u32::from(c)) & CT_SPACE != 0
}

/// ?TrimLeft@CString@@QAAXXZ (white space)
fn trim_left(emu: &mut Emu, a: &Args) -> Step {
    let u = get(emu, a.r[0]);
    let skip = u.iter().take_while(|&&c| is_space(c)).count();
    if skip != 0 {
        set(emu, a.r[0], &u[skip..].to_vec());
    }
    done(0)
}

/// ?TrimRight@CString@@QAAXXZ (white space)
fn trim_right(emu: &mut Emu, a: &Args) -> Step {
    let u = get(emu, a.r[0]);
    let end = u.iter().rposition(|&c| !is_space(c)).map_or(0, |i| i + 1);
    if end != u.len() {
        set(emu, a.r[0], &u[..end].to_vec());
    }
    done(0)
}

/// ?RemoveAll@CStringList@@QAAXXZ: destroys each element, then frees the node blocks.
fn string_list_remove_all(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let mut node = mem::r32(emu, this + LIST_HEAD);
    while node != 0 {
        release(emu, node + LIST_NODE_DATA);
        node = mem::r32(emu, node + LIST_NODE_NEXT);
    }
    let mut block = mem::r32(emu, this + LIST_BLOCKS);
    for off in [LIST_HEAD, LIST_TAIL, LIST_COUNT, LIST_FREE, LIST_BLOCKS] {
        mem::w32(emu, this + off, 0);
    }
    while block != 0 {
        let next = mem::r32(emu, block);
        crate::kernel::heap_free(emu, block);
        block = next;
    }
    done(0)
}

/// ?AfxExtractSubString@@YAHAAVCString@@PBGHG@Z (rString, lpszFullString, iSubString, chSep)
fn extract_sub_string(emu: &mut Emu, a: &Args) -> Step {
    let [out, full, mut n, sep] = a.r;
    if full == 0 {
        return done(0);
    }
    let u = wunits(emu, full);
    let sep = sep as u16;
    let mut start = 0;
    while n != 0 {
        match u[start..].iter().position(|&c| c == sep) {
            Some(i) => start += i + 1,
            None => {
                set(emu, out, &[]);
                return done(0);
            }
        }
        n -= 1;
    }
    let end = u[start..].iter().position(|&c| c == sep).map_or(u.len(), |i| start + i);
    set(emu, out, &u[start..end]);
    done(1)
}

/// ?AfxGetEmptyString@@YAABVCString@@XZ
fn get_empty_string(emu: &mut Emu, _: &Args) -> Step {
    let s = addr(emu, EMPTY_STRING);
    if mem::r32(emu, s) == 0 {
        init(emu, s);
    }
    done(s)
}

/// ?AfxIsValidString@@YAHPBGH@Z: FALSE for NULL or an unreadable pointer.
fn is_valid_string(emu: &mut Emu, a: &Args) -> Step {
    if a.r[0] == 0 {
        return done(0);
    }
    done(u32::from(core(emu, "IsBadReadPtr", &[a.r[0], 2]) == 0))
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (MFC, "??0CString@@QAA@ABV0@@Z", copy_ctor),
    (MFC, "??0CString@@QAA@PBD@Z", ctor_ansi),
    (MFC, "??4CString@@QAAABV0@PBD@Z", assign_ansi),
    (MFC, "??H@YA?AVCString@@PBGABV0@@Z", plus_psz_str),
    (MFC, "??YCString@@QAAABV0@ABV0@@Z", append_str),
    (MFC, "??YCString@@QAAABV0@G@Z", append_ch),
    (MFC, "?Empty@CString@@QAAXXZ", empty),
    (MFC, "?Find@CString@@QBAHG@Z", find_ch),
    (MFC, "?Find@CString@@QBAHGH@Z", find_ch_from),
    (MFC, "?Find@CString@@QBAHPBG@Z", find_sub),
    (MFC, "?Find@CString@@QBAHPBGH@Z", find_sub_from),
    (MFC, "?ReverseFind@CString@@QBAHG@Z", reverse_find),
    (MFC, "?GetBufferSetLength@CString@@QAAPAGH@Z", get_buffer_set_length),
    (MFC, "?ReleaseBuffer@CString@@QAAXH@Z", release_buffer),
    (MFC, "?Insert@CString@@QAAHHG@Z", insert_ch),
    (MFC, "?MakeUpper@CString@@QAAXXZ", make_upper),
    (MFC, "?Mid@CString@@QBA?AV1@H@Z", mid_rest),
    (MFC, "?Replace@CString@@QAAHGG@Z", replace_ch),
    (MFC, "?Replace@CString@@QAAHPBG0@Z", replace_sub),
    (MFC, "?SetAt@CString@@QAAXHG@Z", set_at),
    (MFC, "?TrimLeft@CString@@QAAXXZ", trim_left),
    (MFC, "?TrimRight@CString@@QAAXXZ", trim_right),
    (MFC, "?RemoveAll@CStringList@@QAAXXZ", string_list_remove_all),
    (MFC, "?AfxExtractSubString@@YAHAAVCString@@PBGHG@Z", extract_sub_string),
    (MFC, "?AfxGetEmptyString@@YAABVCString@@XZ", get_empty_string),
    (MFC, "?AfxIsValidString@@YAHPBGH@Z", is_valid_string),
];

#[cfg(test)]
mod tests {
    use super::find_from;

    #[test]
    fn find_from_matches_wcsstr() {
        let u: Vec<u16> = "abcabc".encode_utf16().collect();
        let bc: Vec<u16> = "bc".encode_utf16().collect();
        assert_eq!(find_from(&u, &bc, 0), 1);
        assert_eq!(find_from(&u, &bc, 2), 4);
        assert_eq!(find_from(&u, &bc, 5), u32::MAX);
        assert_eq!(find_from(&u, &[], 3), 3);
    }
}
