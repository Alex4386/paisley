//! Worker threads: AfxBeginThread's worker form, the CWinThread it creates, and the thread entry that runs the
//! thread procedure (MFC's _AfxThreadEntry for worker threads, then AfxEndThread).
//!
//! From the release mfcce400.dll: AfxBeginThread news a 0x68-byte CWinThread(pfn, param), calls
//! CWinThread::CreateThread(flags | CREATE_SUSPENDED, nStackSize, lpSecurityAttrs), deletes the object through its
//! Delete virtual if that fails, else sets the priority and resumes the thread unless CREATE_SUSPENDED was asked.
//! MFC's own CreateThread synchronizes with the new thread to set up its thread state; the built-in MFC keeps no
//! per-thread state, so it creates the thread directly.

use super::cont::{call, core, done, Step};
use super::data::VT_WINTHREAD;
use super::layout::*;
use super::wndmap::construct_cmdtarget;
use super::{addr, data, Args, Native, INTERNAL, MFC};
use crate::emu::Emu;
use crate::kernel::constants::{CREATE_SUSPENDED, CURRENT_THREAD_HANDLE};
use crate::{kernel, loader, mem};

/// The thread start routine of AfxBeginThread's threads (its parameter is the CWinThread).
const THREAD_ENTRY: &str = "thread:entry";

/// CWinThread's virtual functions after CCmdTarget's (the CWinApp vtable overrides some of them).
pub const WINTHREAD_SLOTS: [&str; 10] = [
    "?InitInstance@CWinThread@@UAAHXZ",
    "?Run@CWinThread@@UAAHXZ",
    "?PreTranslateMessage@CWinThread@@UAAHPAUtagMSG@@@Z",
    "?PumpMessage@CWinThread@@UAAHXZ",
    "?OnIdle@CWinThread@@UAAHJ@Z",
    "?IsIdleMessage@CWinThread@@UAAHPAUtagMSG@@@Z",
    "?ExitInstance@CWinThread@@UAAHXZ",
    "?ProcessWndProcException@CWinThread@@UAAJPAVCException@@PBUtagMSG@@@Z",
    "?GetMainWnd@CWinThread@@UAAPAVCWnd@@XZ",
    "?Delete@CWinThread@@UAAXXZ",
];

/// ??0CWinThread@@QAA@P6AIPAX@Z0@Z (this, pfnThreadProc, pParam)
fn construct(emu: &mut Emu, this: u32, pfn: u32, param: u32) {
    let ms = addr(emu, data::MODULE_STATE);
    let vt = addr(emu, VT_WINTHREAD);
    construct_cmdtarget(emu, this, vt, ms);
    // CWinThread::CommonConstruct.
    mem::fill(emu, this + SIZEOF_CCMDTARGET, (SIZEOF_CWINTHREAD - SIZEOF_CCMDTARGET) as usize, 0);
    mem::w32(emu, this + TH_AUTO_DELETE, 1);
    mem::w32(emu, this + TH_THREAD_PARAMS, param);
    mem::w32(emu, this + TH_THREAD_PROC, pfn);
}

fn ctor(emu: &mut Emu, a: &Args) -> Step {
    construct(emu, a.r[0], a.r[1], a.r[2]);
    done(a.r[0])
}

/// ?AfxBeginThread@@YAPAVCWinThread@@P6AIPAX@Z0HIKPAU_SECURITY_ATTRIBUTES@@@Z
/// (pfnThreadProc, pParam, nPriority, nStackSize, dwCreateFlags, lpSecurityAttrs)
fn begin_thread(emu: &mut Emu, a: &Args) -> Step {
    let [pfn, param, priority, stack] = a.r;
    let (flags, sa) = (a.get(emu, 4), a.get(emu, 5));
    let t = kernel::heap_alloc(emu, SIZEOF_CWINTHREAD, true);
    if t == 0 {
        return done(0);
    }
    construct(emu, t, pfn, param);
    let entry = loader::thunk_for(emu, INTERNAL, THREAD_ENTRY);
    let h = core(emu, "CreateThread", &[sa, stack, entry, t, flags | CREATE_SUSPENDED, t + TH_THREAD_ID]);
    if h == 0 {
        // The Delete virtual: frees the object (m_bAutoDelete is set).
        let vt = mem::r32(emu, t);
        let f = mem::r32(emu, vt + VT_THREAD_DELETE);
        return call(emu, f, vec![t], |_, _| done(0));
    }
    mem::w32(emu, t + TH_HTHREAD, h);
    core(emu, "SetThreadPriority", &[h, priority]);
    if flags & CREATE_SUSPENDED == 0 {
        core(emu, "ResumeThread", &[h]);
    }
    done(t)
}

/// The new thread: runs pfnThreadProc(pParam), then AfxEndThread(result): the CWinThread is deleted when
/// m_bAutoDelete is set, and returning ends the thread with the procedure's result.
fn thread_entry(emu: &mut Emu, a: &Args) -> Step {
    let t = a.r[0];
    let pfn = mem::r32(emu, t + TH_THREAD_PROC);
    let param = mem::r32(emu, t + TH_THREAD_PARAMS);
    call(emu, pfn, vec![param], move |e, code| {
        if mem::r32(e, t + TH_AUTO_DELETE) == 0 {
            return done(code);
        }
        let vt = mem::r32(e, t);
        let f = mem::r32(e, vt + VT_THREAD_DELETE);
        call(e, f, vec![t], move |_, _| done(code))
    })
}

/// ?InitInstance@CWinThread@@UAAHXZ: a worker thread has nothing to initialize (FALSE).
fn init_instance(_: &mut Emu, _: &Args) -> Step {
    done(0)
}

/// ?ExitInstance@CWinThread@@UAAHXZ: the exit code is the last message's wParam.
fn exit_instance(emu: &mut Emu, a: &Args) -> Step {
    done(mem::r32(emu, a.r[0] + TH_MSG_CUR + MSG_WPARAM))
}

/// ??1CWinThread@@UAA@XZ: closes the thread handle.
fn dtor(emu: &mut Emu, a: &Args) -> Step {
    let h = mem::r32(emu, a.r[0] + TH_HTHREAD);
    if h != 0 && h != CURRENT_THREAD_HANDLE {
        core(emu, "CloseHandle", &[h]);
    }
    mem::w32(emu, a.r[0] + TH_HTHREAD, 0);
    done(0)
}

fn deleting_dtor(emu: &mut Emu, a: &Args) -> Step {
    let (this, flags) = (a.r[0], a.r[1]);
    dtor(emu, a);
    if flags & 1 != 0 {
        kernel::heap_free(emu, this);
    }
    done(this)
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (MFC, "?AfxBeginThread@@YAPAVCWinThread@@P6AIPAX@Z0HIKPAU_SECURITY_ATTRIBUTES@@@Z", begin_thread),
    (MFC, "??0CWinThread@@QAA@P6AIPAX@Z0@Z", ctor),
    (MFC, "??1CWinThread@@UAA@XZ", dtor),
    (INTERNAL, "dtor:CWinThread", deleting_dtor),
    (INTERNAL, THREAD_ENTRY, thread_entry),
    (MFC, "?InitInstance@CWinThread@@UAAHXZ", init_instance),
    (MFC, "?ExitInstance@CWinThread@@UAAHXZ", exit_instance),
];

