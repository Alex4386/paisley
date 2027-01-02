//! CTime conversions to and from SYSTEMTIME and FILETIME, and the CFile members that work on files by name or on
//! the open handle's status: GetStatus, Remove and Rename (as in the release mfcce400.dll).

use super::cont::{core, done, Step};
use super::cstring;
use super::except::{os_error_to_cause, throw_file_exception};
use super::layout::*;
use super::misc::{local_mktime, local_tm};
use super::{write_units, Args, Native, MFC};
use crate::emu::Emu;
use crate::kernel::time::{days_from_civil, filetime_to_unix_ms};
use crate::{kernel, mem};

/// CTime(SYSTEMTIME) has no time before 1900.
const MIN_YEAR: i64 = 1900;
const INVALID_FILE_ATTRIBUTES: u32 = u32::MAX;
const INVALID_FILE_SIZE: u32 = u32::MAX;

/// ??0CTime@@QAA@ABU_SYSTEMTIME@@H@Z (this, sysTime, nDST)
fn time_from_systemtime(emu: &mut Emu, a: &Args) -> Step {
    let [this, st, _, _] = a.r;
    let f = |emu: &mut Emu, off: u32| i64::from(mem::r16(emu, st + off) as u16);
    let year = f(emu, 0);
    let t = if year < MIN_YEAR {
        0
    } else {
        let fields = [year, f(emu, 2), f(emu, 6), f(emu, 8), f(emu, 10), f(emu, 12)];
        local_mktime(emu, fields)
    };
    mem::w32(emu, this, t);
    done(this)
}

/// ?GetAsSystemTime@CTime@@QBAHAAU_SYSTEMTIME@@@Z (this, timeDest): local time, milliseconds 0.
fn get_as_systemtime(emu: &mut Emu, a: &Args) -> Step {
    let [this, st, _, _] = a.r;
    let t = mem::r32(emu, this);
    let tm = local_tm(emu, t);
    let idx = |off: u32| tm[(off / 4) as usize];
    let fields = [idx(TM_YEAR) + MIN_YEAR, idx(TM_MON) + 1, idx(TM_WDAY), idx(TM_MDAY), idx(TM_HOUR), idx(TM_MIN), idx(TM_SEC), 0];
    for (i, v) in fields.iter().enumerate() {
        mem::w16(emu, st + 2 * i as u32, *v as u32);
    }
    done(1)
}

/// CTime(FILETIME, -1): the file time in local time, 0 before 1900.
fn time_from_filetime(emu: &mut Emu, ft: u32) -> u32 {
    let lo = u64::from(mem::r32(emu, ft));
    let hi = u64::from(mem::r32(emu, ft + 4));
    let secs = (filetime_to_unix_ms(hi << 32 | lo) / 1000.0).floor() as i64;
    let tz = i64::from(emu.plat.tz_offset_min()) * 60;
    if secs + tz < days_from_civil(MIN_YEAR, 1, 1) * 86_400 {
        return 0;
    }
    secs as u32
}

/// ?GetStatus@CFile@@QBAHAAUCFileStatus@@@Z (this, rStatus)
fn get_status(emu: &mut Emu, a: &Args) -> Step {
    let [this, st, _, _] = a.r;
    mem::fill(emu, st, SIZEOF_CFILESTATUS as usize, 0);
    let name = cstring::get(emu, this + FILE_NAME);
    let n = name.len().min(MAX_PATH as usize - 1);
    write_units(emu, st + FS_FULL_NAME, &name[..n]);
    let h = mem::r32(emu, this + FILE_HFILE);
    if h == HFILE_NULL {
        return done(1);
    }
    let times = kernel::heap_alloc(emu, 3 * SIZEOF_FILETIME, true);
    let (created, accessed, written) = (times, times + SIZEOF_FILETIME, times + 2 * SIZEOF_FILETIME);
    let ok = core(emu, "GetFileTime", &[h, created, accessed, written]) != 0;
    let size = if ok { core(emu, "GetFileSize", &[h, 0]) } else { INVALID_FILE_SIZE };
    if !ok || size == INVALID_FILE_SIZE {
        kernel::heap_free(emu, times);
        return done(0);
    }
    mem::w32(emu, st + FS_SIZE, size);
    let attr = if name.is_empty() {
        0
    } else {
        let p = mem::r32(emu, this + FILE_NAME);
        match core(emu, "GetFileAttributesW", &[p]) {
            INVALID_FILE_ATTRIBUTES => 0,
            v => v & 0xff,
        }
    };
    mem::w8(emu, st + FS_ATTRIBUTE, attr);
    let (c, acc, w) = (time_from_filetime(emu, created), time_from_filetime(emu, accessed), time_from_filetime(emu, written));
    kernel::heap_free(emu, times);
    // A file system without creation or access times reports the modification time for them.
    mem::w32(emu, st + FS_CTIME, if c == 0 { w } else { c });
    mem::w32(emu, st + FS_MTIME, w);
    mem::w32(emu, st + FS_ATIME, if acc == 0 { w } else { acc });
    done(1)
}

/// CFileException::ThrowOsError(GetLastError(), NULL) after a failed file call.
fn throw_last_error(emu: &mut Emu) -> Step {
    let os = core(emu, "GetLastError", &[]);
    throw_file_exception(emu, os_error_to_cause(os), os, &[])
}

/// ?Remove@CFile@@SAXPBG@Z
fn remove(emu: &mut Emu, a: &Args) -> Step {
    if core(emu, "DeleteFileW", &[a.r[0]]) == 0 {
        return throw_last_error(emu);
    }
    done(0)
}

/// ?Rename@CFile@@SAXPBG0@Z
fn rename(emu: &mut Emu, a: &Args) -> Step {
    if core(emu, "MoveFileW", &[a.r[0], a.r[1]]) == 0 {
        return throw_last_error(emu);
    }
    done(0)
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (MFC, "??0CTime@@QAA@ABU_SYSTEMTIME@@H@Z", time_from_systemtime),
    (MFC, "?GetAsSystemTime@CTime@@QBAHAAU_SYSTEMTIME@@@Z", get_as_systemtime),
    (MFC, "?GetStatus@CFile@@QBAHAAUCFileStatus@@@Z", get_status),
    (MFC, "?Remove@CFile@@SAXPBG@Z", remove),
    (MFC, "?Rename@CFile@@SAXPBG0@Z", rename),
];
