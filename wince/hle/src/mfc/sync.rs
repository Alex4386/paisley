//! CSyncObject and CSingleLock (afxmt.h), the CException constructors, CException::GetErrorMessage / ReportError
//! and AfxThrowResourceException, as in the release mfcce400.dll.

use super::cont::{api, core, done, vcall, Step};
use super::data::{RESOURCE_EXCEPTION, VT_EXCEPTION, VT_SYNCOBJECT};
use super::layout::*;
use super::{addr, Args, Native, INTERNAL, MFC};
use crate::emu::Emu;
use crate::{kernel, mem};

const WAIT_OBJECT_0: u32 = 0;
const INFINITE: u32 = u32::MAX;

/// ??0CSyncObject@@QAA@PBG@Z (this, pstrName): the name is only kept by debug builds.
fn sync_ctor(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let vt = addr(emu, VT_SYNCOBJECT);
    mem::w32(emu, this, vt);
    mem::w32(emu, this + SYNC_HOBJECT, 0);
    done(this)
}

/// ??1CSyncObject@@UAA@XZ: closes the handle.
fn sync_dtor(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let vt = addr(emu, VT_SYNCOBJECT);
    mem::w32(emu, this, vt);
    let h = mem::r32(emu, this + SYNC_HOBJECT);
    if h != 0 {
        core(emu, "CloseHandle", &[h]);
        mem::w32(emu, this + SYNC_HOBJECT, 0);
    }
    done(0)
}

fn sync_deleting_dtor(emu: &mut Emu, a: &Args) -> Step {
    sync_dtor(emu, a);
    if a.r[1] & 1 != 0 {
        kernel::heap_free(emu, a.r[0]);
    }
    done(a.r[0])
}

/// ?Lock@CSyncObject@@UAAHK@Z (this, dwTimeout): WaitForSingleObject on the handle.
fn sync_lock(emu: &mut Emu, a: &Args) -> Step {
    let h = mem::r32(emu, a.r[0] + SYNC_HOBJECT);
    api(emu, "WaitForSingleObject", vec![h, a.r[1]], |_, r| done(u32::from(r == WAIT_OBJECT_0)))
}

/// ?Unlock@CSyncObject@@UAAHJPAJ@Z
fn sync_unlock_count(_: &mut Emu, _: &Args) -> Step {
    done(1)
}

/// ?Lock@CSingleLock@@QAAHK@Z: m_bAcquired = m_pObject->Lock(dwTimeout).
fn single_lock_lock(emu: &mut Emu, a: &Args) -> Step {
    let [this, timeout, _, _] = a.r;
    let obj = mem::r32(emu, this + LOCK_OBJECT);
    vcall(emu, obj, VT_SYNC_LOCK, &[timeout], move |e, r| {
        mem::w32(e, this + LOCK_ACQUIRED, r);
        done(r)
    })
}

/// ??0CSingleLock@@QAA@PAVCSyncObject@@H@Z (this, pObject, bInitialLock)
fn single_lock_ctor(emu: &mut Emu, a: &Args) -> Step {
    let [this, obj, initial, _] = a.r;
    mem::w32(emu, this + LOCK_OBJECT, obj);
    let h = mem::r32(emu, obj + SYNC_HOBJECT);
    mem::w32(emu, this + LOCK_HOBJECT, h);
    mem::w32(emu, this + LOCK_ACQUIRED, 0);
    if initial == 0 {
        return done(this);
    }
    let s = single_lock_lock(emu, &Args { r: [this, INFINITE, 0, 0], sp: 0 });
    super::cont::seq(emu, s, move |_, _| done(this))
}

/// ?Unlock@CSingleLock@@QAAHXZ: TRUE when the lock is (now) released.
fn single_lock_unlock(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    if mem::r32(emu, this + LOCK_ACQUIRED) == 0 {
        return done(1);
    }
    let obj = mem::r32(emu, this + LOCK_OBJECT);
    vcall(emu, obj, VT_SYNC_UNLOCK, &[], move |e, r| {
        let still = u32::from(r == 0);
        mem::w32(e, this + LOCK_ACQUIRED, still);
        done(u32::from(still == 0))
    })
}

fn exception_construct(emu: &mut Emu, this: u32, auto_delete: u32) {
    let vt = addr(emu, VT_EXCEPTION);
    mem::w32(emu, this, vt);
    mem::w32(emu, this + EXC_AUTO_DELETE, auto_delete);
}

/// ??0CException@@QAA@XZ
fn exception_ctor(emu: &mut Emu, a: &Args) -> Step {
    exception_construct(emu, a.r[0], 1);
    done(a.r[0])
}

/// ??0CException@@QAA@H@Z (this, bAutoDelete)
fn exception_ctor_auto(emu: &mut Emu, a: &Args) -> Step {
    exception_construct(emu, a.r[0], a.r[1]);
    done(a.r[0])
}

/// ?GetErrorMessage@CException@@UAAHPAGIPAI@Z (this, lpszError, nMaxError, pnHelpContext): no message.
fn get_error_message(emu: &mut Emu, a: &Args) -> Step {
    let [_, buf, max, help] = a.r;
    if help != 0 {
        mem::w32(emu, help, 0);
    }
    if buf != 0 && max != 0 {
        mem::w16(emu, buf, 0);
    }
    done(0)
}

/// ?ReportError@CException@@UAAHII@Z (this, nType, nMessageID): the error message in a message box, else the
/// nMessageID prompt (AFX_IDP_NO_ERROR_AVAILABLE when none is given).
fn report_error(emu: &mut Emu, a: &Args) -> Step {
    let [this, ty, id, _] = a.r;
    let buf = kernel::heap_alloc(emu, 2 * REPORT_ERROR_MAX, true);
    vcall(emu, this, VT_EXC_GET_ERROR_MESSAGE, &[buf, REPORT_ERROR_MAX, 0], move |e, got| {
        let box_ = if got != 0 {
            let f = super::thunk(e, "?AfxMessageBox@@YAHPBGII@Z");
            super::cont::call(e, f, vec![buf, ty, id], |_, r| done(r))
        } else {
            let id = if id == 0 { AFX_IDP_NO_ERROR_AVAILABLE } else { id };
            let f = super::thunk(e, "?AfxMessageBox@@YAHIII@Z");
            super::cont::call(e, f, vec![id, ty, 0], |_, r| done(r))
        };
        super::cont::seq(e, box_, move |e, r| {
            kernel::heap_free(e, buf);
            done(r)
        })
    })
}

/// ?AfxThrowResourceException@@YAXXZ: throws MFC's static CResourceException.
fn throw_resource_exception(emu: &mut Emu, _: &Args) -> Step {
    Step::Throw(addr(emu, RESOURCE_EXCEPTION))
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (MFC, "??0CSyncObject@@QAA@PBG@Z", sync_ctor),
    (MFC, "??1CSyncObject@@UAA@XZ", sync_dtor),
    (INTERNAL, "dtor:CSyncObject", sync_deleting_dtor),
    (MFC, "?Lock@CSyncObject@@UAAHK@Z", sync_lock),
    (MFC, "?Unlock@CSyncObject@@UAAHJPAJ@Z", sync_unlock_count),
    (MFC, "??0CSingleLock@@QAA@PAVCSyncObject@@H@Z", single_lock_ctor),
    (MFC, "?Lock@CSingleLock@@QAAHK@Z", single_lock_lock),
    (MFC, "?Unlock@CSingleLock@@QAAHXZ", single_lock_unlock),
    (MFC, "??0CException@@QAA@XZ", exception_ctor),
    (MFC, "??0CException@@QAA@H@Z", exception_ctor_auto),
    (MFC, "?GetErrorMessage@CException@@UAAHPAGIPAI@Z", get_error_message),
    (MFC, "?GetErrorMessage@CFileException@@UAAHPAGIPAI@Z", get_error_message),
    (MFC, "?ReportError@CException@@UAAHII@Z", report_error),
    (MFC, "?AfxThrowResourceException@@YAXXZ", throw_resource_exception),
];
