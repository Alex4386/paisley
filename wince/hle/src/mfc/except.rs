//! MFC exceptions (setjmp/longjmp based in MFC for CE): AFX_EXCEPTION_LINK, AfxThrow, AfxTryCleanup, AfxCatchProc,
//! and CFileException objects thrown by CFile.

use super::cont::{done, pure_call, pure_vcall, unwind_to, Step};
use super::data::VT_FILEEXCEPTION;
use super::layout::*;
use super::{addr, cstring, tid, Args, Native, INTERNAL, MFC};
use crate::api::ApiResult;
use crate::emu::Emu;
use crate::kernel::{self, cpu, ThreadId};
use crate::mem;

/// CFileException causes.
pub const FE_GENERIC: u32 = 1;
const FE_FILE_NOT_FOUND: u32 = 2;
const FE_BAD_PATH: u32 = 3;
const FE_TOO_MANY_OPEN_FILES: u32 = 4;
const FE_ACCESS_DENIED: u32 = 5;
const FE_INVALID_FILE: u32 = 6;
const FE_REMOVE_CURRENT_DIR: u32 = 7;
const FE_SHARING_VIOLATION: u32 = 11;
const FE_LOCK_VIOLATION: u32 = 12;
pub const FE_DISK_FULL: u32 = 13;
pub const FE_END_OF_FILE: u32 = 14;

/// CFileException::OsErrorToException.
pub fn os_error_to_cause(err: u32) -> u32 {
    const ERROR_FILE_NOT_FOUND: u32 = 2;
    const ERROR_PATH_NOT_FOUND: u32 = 3;
    const ERROR_TOO_MANY_OPEN_FILES: u32 = 4;
    const ERROR_ACCESS_DENIED: u32 = 5;
    const ERROR_INVALID_HANDLE: u32 = 6;
    const ERROR_INVALID_DRIVE: u32 = 15;
    const ERROR_CURRENT_DIRECTORY: u32 = 16;
    const ERROR_SHARING_VIOLATION: u32 = 32;
    const ERROR_LOCK_VIOLATION: u32 = 33;
    const ERROR_HANDLE_DISK_FULL: u32 = 39;
    const ERROR_FILE_EXISTS: u32 = 80;
    const ERROR_DISK_FULL: u32 = 112;
    const ERROR_ALREADY_EXISTS: u32 = 183;
    match err {
        ERROR_FILE_NOT_FOUND => FE_FILE_NOT_FOUND,
        ERROR_PATH_NOT_FOUND | ERROR_INVALID_DRIVE => FE_BAD_PATH,
        ERROR_TOO_MANY_OPEN_FILES => FE_TOO_MANY_OPEN_FILES,
        ERROR_ACCESS_DENIED | ERROR_FILE_EXISTS | ERROR_ALREADY_EXISTS => FE_ACCESS_DENIED,
        ERROR_INVALID_HANDLE => FE_INVALID_FILE,
        ERROR_CURRENT_DIRECTORY => FE_REMOVE_CURRENT_DIR,
        ERROR_SHARING_VIOLATION => FE_SHARING_VIOLATION,
        ERROR_LOCK_VIOLATION => FE_LOCK_VIOLATION,
        ERROR_HANDLE_DISK_FULL | ERROR_DISK_FULL => FE_DISK_FULL,
        _ => FE_GENERIC,
    }
}

/// Fills a CFileException's cause, OS error and file name.
pub fn fill_file_exception(emu: &mut Emu, e: u32, cause: u32, os_error: u32, name: &[u16]) {
    mem::w32(emu, e + FEXC_CAUSE, cause);
    mem::w32(emu, e + FEXC_OS_ERROR, os_error);
    cstring::set(emu, e + FEXC_FILE_NAME, name);
}

/// AfxThrowFileException: a new auto-deleting CFileException, thrown.
pub fn throw_file_exception(emu: &mut Emu, cause: u32, os_error: u32, name: &[u16]) -> Step {
    let e = kernel::heap_alloc(emu, SIZEOF_CFILEEXCEPTION, true);
    let vt = addr(emu, VT_FILEEXCEPTION);
    mem::w32(emu, e, vt);
    mem::w32(emu, e + EXC_AUTO_DELETE, 1);
    cstring::init(emu, e + FEXC_FILE_NAME);
    fill_file_exception(emu, e, cause, os_error, name);
    Step::Throw(e)
}

/// ??0AFX_EXCEPTION_LINK@@QAA@XZ: pushes the link.
fn link_ctor(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let t = tid(emu);
    let prev = emu.mfc.exc_top.get(&t).copied().unwrap_or(0);
    mem::w32(emu, this + LINK_TYPE, 0);
    mem::w32(emu, this + LINK_EXCEPTION, 0);
    mem::w32(emu, this + LINK_PREV, prev);
    emu.mfc.exc_top.insert(t, this);
    done(this)
}

/// CException::Delete: delete this if auto-delete.
fn delete_exception(emu: &mut Emu, e: u32) {
    if e != 0 && mem::r32(emu, e + EXC_AUTO_DELETE) as i32 > 0 {
        let vt = mem::r32(emu, e);
        let f = mem::r32(emu, vt + VT_DELETING_DTOR);
        pure_call(emu, f, e, &[1]);
    }
}

/// ?AfxTryCleanup@@YAXXZ: deletes the caught exception and pops the link.
fn try_cleanup(emu: &mut Emu, _: &Args) -> Step {
    let t = tid(emu);
    let top = emu.mfc.exc_top.get(&t).copied().unwrap_or(0);
    if top == 0 {
        return done(0);
    }
    let e = mem::r32(emu, top + LINK_EXCEPTION);
    delete_exception(emu, e);
    let prev = mem::r32(emu, top + LINK_PREV);
    emu.mfc.exc_top.insert(t, prev);
    done(0)
}

/// ?AfxCatchProc@@YAHPAUCRuntimeClass@@@Z: whether the current exception is of the class.
fn catch_proc(emu: &mut Emu, a: &Args) -> Step {
    let t = tid(emu);
    let top = emu.mfc.exc_top.get(&t).copied().unwrap_or(0);
    let e = if top != 0 { mem::r32(emu, top + LINK_EXCEPTION) } else { 0 };
    done(u32::from(e != 0 && is_kind_of(emu, e, a.r[0])))
}

/// CObject::IsKindOf.
pub fn is_kind_of(emu: &mut Emu, obj: u32, class: u32) -> bool {
    let mut c = pure_vcall(emu, obj, VT_GET_RUNTIME_CLASS, &[]);
    for _ in 0..64 {
        if c == 0 {
            return false;
        }
        if c == class {
            return true;
        }
        let f = mem::r32(emu, c + RTC_BASE_FN);
        c = if f == 0 { 0 } else { pure_call(emu, f, 0, &[]) };
    }
    false
}

/// ?AfxThrow@@YAXPAVCException@@@Z
fn afx_throw(_: &mut Emu, a: &Args) -> Step {
    Step::Throw(a.r[0])
}

/// Throws `e` for a native function entered from the guest: longjmp to the innermost TRY.
pub fn throw(emu: &mut Emu, t: ThreadId, e: u32) -> ApiResult {
    loop {
        let top = emu.mfc.exc_top.get(&t).copied().unwrap_or(0);
        if top == 0 {
            kernel::crash(emu, &format!("uncaught MFC exception 0x{e:08x} (AfxTerminate)"));
            return ApiResult::NoReturn;
        }
        let pending = mem::r32(emu, top + LINK_EXCEPTION);
        if pending != 0 {
            // Thrown again from a CATCH block: the old exception is done.
            if pending != e {
                delete_exception(emu, pending);
            }
            mem::w32(emu, top + LINK_EXCEPTION, 0);
            let prev = mem::r32(emu, top + LINK_PREV);
            emu.mfc.exc_top.insert(t, prev);
            continue;
        }
        if mem::r32(emu, top + LINK_TYPE) != 0 {
            kernel::crash(emu, "MFC exception link of an unsupported type");
            return ApiResult::NoReturn;
        }
        mem::w32(emu, top + LINK_EXCEPTION, e);
        // longjmp(link->m_jumpBuf, 1): the jmp_buf is the link's first member.
        for i in 0..8 {
            let v = mem::r32(emu, top + 4 * i);
            cpu::set_reg(emu, 4 + i as usize, v);
        }
        let sp = mem::r32(emu, top + JMP_SP);
        let lr = mem::r32(emu, top + JMP_LR);
        unwind_to(emu, t, sp);
        cpu::set_reg(emu, 13, sp);
        cpu::set_reg(emu, 0, 1);
        cpu::set_pc_interwork(emu, lr);
        return ApiResult::NoReturn;
    }
}

/// Deleting destructor of CException-derived objects made here (CFileException).
fn exception_deleting_dtor(emu: &mut Emu, a: &Args) -> Step {
    let (this, flags) = (a.r[0], a.r[1]);
    cstring::release(emu, this + FEXC_FILE_NAME);
    if flags & 1 != 0 {
        kernel::heap_free(emu, this);
    }
    done(this)
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (MFC, "??0AFX_EXCEPTION_LINK@@QAA@XZ", link_ctor),
    (MFC, "?AfxTryCleanup@@YAXXZ", try_cleanup),
    (MFC, "?AfxCatchProc@@YAHPAUCRuntimeClass@@@Z", catch_proc),
    (MFC, "?AfxThrow@@YAXPAVCException@@@Z", afx_throw),
    (INTERNAL, "dtor:CException", exception_deleting_dtor),
];
