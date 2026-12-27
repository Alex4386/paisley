//! CFile (over CreateFileW/ReadFile/WriteFile), CFileDialog (GetOpenFileNameW/GetSaveFileNameW) and the CDialog
//! destructor. CArchive is not supported: an application that serializes reports it clearly.

use super::cont::{api, core, done, Step};
use super::cstring;
use super::data::{VT_FILE, VT_FILEDIALOG, VT_WND};
use super::except::{fill_file_exception, os_error_to_cause, throw_file_exception, FE_DISK_FULL};
use super::layout::*;
use super::wndmap::{construct_cwnd, hwnd_of};
use super::{addr, app, wunits, Args, Native, INTERNAL, MFC};
use crate::emu::Emu;
use crate::{kernel, mem};

const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const FILE_SHARE_READ: u32 = 1;
const FILE_SHARE_WRITE: u32 = 2;
const CREATE_ALWAYS: u32 = 2;
const OPEN_EXISTING: u32 = 3;
const OPEN_ALWAYS: u32 = 4;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
const FILE_CURRENT: u32 = 1;
const INVALID_SET_FILE_POINTER: u32 = 0xffff_ffff;
/// CFile::OpenFlags.
const MODE_ACCESS_MASK: u32 = 3;
const MODE_WRITE: u32 = 1;
const MODE_READ_WRITE: u32 = 2;
const SHARE_MASK: u32 = 0x70;
const SHARE_DENY_WRITE: u32 = 0x20;
const SHARE_DENY_READ: u32 = 0x30;
const SHARE_DENY_NONE: u32 = 0x40;
const MODE_CREATE: u32 = 0x1000;
const MODE_NO_TRUNCATE: u32 = 0x2000;

/// ??0CFile@@QAA@XZ
fn ctor(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let vt = addr(emu, VT_FILE);
    mem::w32(emu, this, vt);
    mem::w32(emu, this + FILE_HFILE, HFILE_NULL);
    mem::w32(emu, this + FILE_CLOSE_ON_DELETE, 0);
    cstring::init(emu, this + FILE_NAME);
    done(this)
}

fn close_handle(emu: &mut Emu, this: u32) -> bool {
    let h = mem::r32(emu, this + FILE_HFILE);
    let ok = h == HFILE_NULL || core(emu, "CloseHandle", &[h]) != 0;
    mem::w32(emu, this + FILE_HFILE, HFILE_NULL);
    mem::w32(emu, this + FILE_CLOSE_ON_DELETE, 0);
    cstring::set(emu, this + FILE_NAME, &[]);
    ok
}

/// ??1CFile@@UAA@XZ
fn dtor(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    if mem::r32(emu, this + FILE_HFILE) != HFILE_NULL && mem::r32(emu, this + FILE_CLOSE_ON_DELETE) != 0 {
        close_handle(emu, this);
    }
    cstring::release(emu, this + FILE_NAME);
    done(0)
}

fn deleting_dtor(emu: &mut Emu, a: &Args) -> Step {
    dtor(emu, a);
    if a.r[1] & 1 != 0 {
        kernel::heap_free(emu, a.r[0]);
    }
    done(a.r[0])
}

/// ?Open@CFile@@UAAHPBGIPAVCFileException@@@Z (this, lpszFileName, nOpenFlags, pError)
fn open(emu: &mut Emu, a: &Args) -> Step {
    let [this, name, flags, err] = a.r;
    mem::w32(emu, this + FILE_HFILE, HFILE_NULL);
    mem::w32(emu, this + FILE_CLOSE_ON_DELETE, 0);
    let units = wunits(emu, name);
    cstring::set(emu, this + FILE_NAME, &units);
    let access = match flags & MODE_ACCESS_MASK {
        MODE_WRITE => GENERIC_WRITE,
        MODE_READ_WRITE => GENERIC_READ | GENERIC_WRITE,
        _ => GENERIC_READ,
    };
    let share = match flags & SHARE_MASK {
        SHARE_DENY_WRITE => FILE_SHARE_READ,
        SHARE_DENY_READ => FILE_SHARE_WRITE,
        SHARE_DENY_NONE => FILE_SHARE_READ | FILE_SHARE_WRITE,
        _ => 0,
    };
    let create = match (flags & MODE_CREATE != 0, flags & MODE_NO_TRUNCATE != 0) {
        (true, true) => OPEN_ALWAYS,
        (true, false) => CREATE_ALWAYS,
        _ => OPEN_EXISTING,
    };
    let h = core(emu, "CreateFileW", &[name, access, share, 0, create, FILE_ATTRIBUTE_NORMAL, 0]);
    if h == HFILE_NULL {
        if err != 0 {
            let os = core(emu, "GetLastError", &[]);
            fill_file_exception(emu, err, os_error_to_cause(os), os, &units);
        }
        return done(0);
    }
    mem::w32(emu, this + FILE_HFILE, h);
    mem::w32(emu, this + FILE_CLOSE_ON_DELETE, 1);
    done(1)
}

fn throw_os_error(emu: &mut Emu, this: u32) -> Step {
    let os = core(emu, "GetLastError", &[]);
    let name = cstring::get(emu, this + FILE_NAME);
    throw_file_exception(emu, os_error_to_cause(os), os, &name)
}

/// ?Read@CFile@@UAAIPAXI@Z
fn read(emu: &mut Emu, a: &Args) -> Step {
    let [this, buf, n, _] = a.r;
    if n == 0 {
        return done(0);
    }
    let h = mem::r32(emu, this + FILE_HFILE);
    let got = kernel::heap_alloc(emu, 4, true);
    let ok = core(emu, "ReadFile", &[h, buf, n, got, 0]) != 0;
    let r = mem::r32(emu, got);
    kernel::heap_free(emu, got);
    if !ok {
        return throw_os_error(emu, this);
    }
    done(r)
}

/// ?Write@CFile@@UAAXPBXI@Z
fn write(emu: &mut Emu, a: &Args) -> Step {
    let [this, buf, n, _] = a.r;
    if n == 0 {
        return done(0);
    }
    let h = mem::r32(emu, this + FILE_HFILE);
    let put = kernel::heap_alloc(emu, 4, true);
    let ok = core(emu, "WriteFile", &[h, buf, n, put, 0]) != 0;
    let w = mem::r32(emu, put);
    kernel::heap_free(emu, put);
    if !ok {
        return throw_os_error(emu, this);
    }
    if w < n {
        let name = cstring::get(emu, this + FILE_NAME);
        return throw_file_exception(emu, FE_DISK_FULL, 0, &name);
    }
    done(0)
}

/// ?Seek@CFile@@UAAJJI@Z (this, lOff, nFrom)
fn seek(emu: &mut Emu, a: &Args) -> Step {
    let h = mem::r32(emu, a.r[0] + FILE_HFILE);
    let pos = core(emu, "SetFilePointer", &[h, a.r[1], 0, a.r[2]]);
    if pos == INVALID_SET_FILE_POINTER {
        return throw_os_error(emu, a.r[0]);
    }
    done(pos)
}

/// ?GetPosition@CFile@@UBAKXZ
fn get_position(emu: &mut Emu, a: &Args) -> Step {
    let h = mem::r32(emu, a.r[0] + FILE_HFILE);
    done(core(emu, "SetFilePointer", &[h, 0, 0, FILE_CURRENT]))
}

/// ?GetLength@CFile@@UBAKXZ
fn get_length(emu: &mut Emu, a: &Args) -> Step {
    let h = mem::r32(emu, a.r[0] + FILE_HFILE);
    done(core(emu, "GetFileSize", &[h, 0]))
}

/// ?Close@CFile@@UAAXXZ
fn close(emu: &mut Emu, a: &Args) -> Step {
    if !close_handle(emu, a.r[0]) {
        return throw_os_error(emu, a.r[0]);
    }
    done(0)
}

/// ?Abort@CFile@@UAAXXZ: close, ignoring errors.
fn abort(emu: &mut Emu, a: &Args) -> Step {
    close_handle(emu, a.r[0]);
    done(0)
}

/// ?Flush@CFile@@UAAXXZ
fn flush(emu: &mut Emu, a: &Args) -> Step {
    let h = mem::r32(emu, a.r[0] + FILE_HFILE);
    if h != HFILE_NULL {
        core(emu, "FlushFileBuffers", &[h]);
    }
    done(0)
}

fn archive(emu: &mut Emu, _: &Args) -> Step {
    kernel::crash(emu, "CArchive (MFC serialization) is not supported by the built-in mfcce400.dll");
    done(0)
}

/// ??0CFileDialog@@QAA@HPBG0K0PAVCWnd@@@Z
/// (this, bOpenFileDialog, lpszDefExt, lpszFileName, dwFlags, lpszFilter, pParentWnd)
fn dialog_ctor(emu: &mut Emu, a: &Args) -> Step {
    let [this, open, def_ext, file_name] = a.r;
    let (flags, filter, parent) = (a.get(emu, 4), a.get(emu, 5), a.get(emu, 6));
    let ms = addr(emu, super::data::MODULE_STATE);
    let vt = addr(emu, VT_WND);
    construct_cwnd(emu, this, vt, ms);
    mem::fill(emu, this + SIZEOF_CWND, (SIZEOF_CFILEDIALOG - SIZEOF_CWND) as usize, 0);
    mem::w32(emu, this + DLG_PARENT, parent);
    let vt = addr(emu, VT_FILEDIALOG);
    mem::w32(emu, this, vt);
    cstring::init(emu, this + FD_FILTER);
    let ofn = this + FD_OFN;
    mem::w32(emu, ofn, SIZEOF_OFN);
    mem::w32(emu, this + FD_OPEN, open);
    let hres = mem::r32(emu, ms + MS_HRES);
    mem::w32(emu, ofn + OFN_HINSTANCE, hres);
    mem::w32(emu, ofn + OFN_FILE, this + FD_FILE_NAME);
    mem::w32(emu, ofn + OFN_MAX_FILE, FD_FILE_NAME_LEN);
    mem::w32(emu, ofn + OFN_FILE_TITLE, this + FD_FILE_TITLE);
    mem::w32(emu, ofn + OFN_MAX_FILE_TITLE, FD_FILE_TITLE_LEN);
    mem::w32(emu, ofn + OFN_FLAGS, flags);
    mem::w32(emu, ofn + OFN_DEF_EXT, def_ext);
    if file_name != 0 {
        let u = wunits(emu, file_name);
        let n = u.len().min(FD_FILE_NAME_LEN as usize - 1);
        super::write_units(emu, this + FD_FILE_NAME, &u[..n]);
    }
    if filter != 0 {
        // "Text (*.txt)|*.txt||" -> NUL-separated.
        let u: Vec<u16> = wunits(emu, filter).into_iter().map(|c| if c == u16::from(b'|') { 0 } else { c }).collect();
        cstring::set(emu, this + FD_FILTER, &u);
        let p = mem::r32(emu, this + FD_FILTER);
        mem::w32(emu, ofn + OFN_FILTER, p);
    }
    done(this)
}

/// ?DoModal@CFileDialog@@UAAHXZ: IDOK or IDCANCEL.
fn do_modal(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let ofn = this + FD_OFN;
    let parent = mem::r32(emu, this + DLG_PARENT);
    let mut owner = hwnd_of(emu, parent);
    if owner == 0 {
        let app = app(emu);
        let main = if app != 0 { mem::r32(emu, app + TH_MAIN_WND) } else { 0 };
        owner = hwnd_of(emu, main);
    }
    mem::w32(emu, ofn + OFN_OWNER, owner);
    let name = if mem::r32(emu, this + FD_OPEN) != 0 { "GetOpenFileNameW" } else { "GetSaveFileNameW" };
    api(emu, name, vec![ofn], |_, r| done(if r != 0 { IDOK } else { IDCANCEL }))
}

/// ?GetPathName@CFileDialog@@QBA?AVCString@@XZ (this, result)
fn get_path_name(emu: &mut Emu, a: &Args) -> Step {
    let [this, result, _, _] = a.r;
    let p = mem::r32(emu, this + FD_OFN + OFN_FILE);
    let u = wunits(emu, p);
    cstring::construct(emu, result, &u);
    done(result)
}

/// ??1CDialog@@UAA@XZ: destroys a remaining window, then ~CWnd.
fn dialog_dtor(emu: &mut Emu, a: &Args) -> Step {
    super::wndmap::dtor(emu, a)
}

fn dialog_deleting_dtor(emu: &mut Emu, a: &Args) -> Step {
    let (this, flags) = (a.r[0], a.r[1]);
    cstring::release(emu, this + FD_FILTER);
    let s = dialog_dtor(emu, a);
    super::cont::seq(emu, s, move |e, _| {
        if flags & 1 != 0 {
            kernel::heap_free(e, this);
        }
        done(this)
    })
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (MFC, "??0CFile@@QAA@XZ", ctor),
    (MFC, "??1CFile@@UAA@XZ", dtor),
    (INTERNAL, "dtor:CFile", deleting_dtor),
    (MFC, "?Open@CFile@@UAAHPBGIPAVCFileException@@@Z", open),
    (MFC, "?Read@CFile@@UAAIPAXI@Z", read),
    (MFC, "?Write@CFile@@UAAXPBXI@Z", write),
    (MFC, "?Seek@CFile@@UAAJJI@Z", seek),
    (MFC, "?GetPosition@CFile@@UBAKXZ", get_position),
    (MFC, "?GetLength@CFile@@UBAKXZ", get_length),
    (MFC, "?Close@CFile@@UAAXXZ", close),
    (MFC, "?Abort@CFile@@UAAXXZ", abort),
    (MFC, "?Flush@CFile@@UAAXXZ", flush),
    (MFC, "?Write@CArchive@@QAAXPBXI@Z", archive),
    (MFC, "?Read@CArchive@@QAAIPAXI@Z", archive),
    (MFC, "?ReadCount@CArchive@@QAAKXZ", archive),
    (MFC, "?WriteCount@CArchive@@QAAXK@Z", archive),
    (MFC, "??0CFileDialog@@QAA@HPBG0K0PAVCWnd@@@Z", dialog_ctor),
    (MFC, "?DoModal@CFileDialog@@UAAHXZ", do_modal),
    (MFC, "?GetPathName@CFileDialog@@QBA?AVCString@@XZ", get_path_name),
    (MFC, "??1CDialog@@UAA@XZ", dialog_dtor),
    (INTERNAL, "dtor:CFileDialog", dialog_deleting_dtor),
];
