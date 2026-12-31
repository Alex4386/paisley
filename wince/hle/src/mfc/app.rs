//! CWinApp / CWinThread: construction, AfxWinMain, the message loop (Run, PumpMessage, OnIdle, IsIdleMessage,
//! PreTranslateMessage) and the CWinApp virtual functions.

use super::cont::{api, core, done, seq, vcall, Step};
use super::data::{self, VT_WINAPP};
use super::layout::*;
use super::wndmap::{construct_cmdtarget, delete_temp_maps, from_handle_permanent, hwnd_of};
use super::{addr, app, free, msg, wcsdup, wnd, Args, Native, INTERNAL, MFC};
use crate::emu::Emu;
use crate::kernel::constants::CURRENT_THREAD_HANDLE;
use crate::{kernel, mem};

/// ??0CWinApp@@QAA@PBG@Z (this, lpszAppName)
fn ctor(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let ms = addr(emu, data::MODULE_STATE);
    let vt = addr(emu, VT_WINAPP);
    construct_cmdtarget(emu, this, vt, ms);
    // CWinThread::CommonConstruct.
    mem::fill(emu, this + SIZEOF_CCMDTARGET, (SIZEOF_CWINAPP - SIZEOF_CCMDTARGET) as usize, 0);
    mem::w32(emu, this + TH_AUTO_DELETE, 1);
    let name = wcsdup(emu, a.r[1]);
    mem::w32(emu, this + APP_NAME, name);
    mem::w32(emu, this + APP_B0, APP_B0_VALUE);
    mem::w32(emu, ms + MS_APP, this);
    // GetCurrentThread / GetCurrentThreadId are kfuncs.h inlines on CE: a pseudo handle and a KData read.
    mem::w32(emu, this + TH_HTHREAD, CURRENT_THREAD_HANDLE);
    let id = mem::r32(emu, crate::kernel::arch::layout(emu).kdata_tid());
    mem::w32(emu, this + TH_THREAD_ID, id);
    done(this)
}

/// ??1CWinApp@@UAA@XZ
fn dtor(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    for off in [APP_NAME, APP_REGISTRY_KEY, APP_EXE_NAME, APP_HELP_FILE, APP_PROFILE_NAME] {
        let p = mem::r32(emu, this + off);
        free(emu, p);
        mem::w32(emu, this + off, 0);
    }
    let ms = addr(emu, data::MODULE_STATE);
    if mem::r32(emu, ms + MS_APP) == this {
        mem::w32(emu, ms + MS_APP, 0);
    }
    done(0)
}

fn deleting_dtor(emu: &mut Emu, a: &Args) -> Step {
    let (this, flags) = (a.r[0], a.r[1]);
    let s = dtor(emu, a);
    seq(emu, s, move |e, _| {
        if flags & 1 != 0 {
            kernel::heap_free(e, this);
        }
        done(this)
    })
}

/// ?AfxWinMain@@YAHPAUHINSTANCE__@@0PAGH@Z (hInstance, hPrevInstance, lpCmdLine, nCmdShow)
fn afx_win_main(emu: &mut Emu, a: &Args) -> Step {
    let [hinst, hprev, cmdline, show] = a.r;
    let ms = addr(emu, data::MODULE_STATE);
    mem::w32(emu, ms + MS_HINST, hinst);
    mem::w32(emu, ms + MS_HRES, hinst);
    let app = app(emu);
    if app == 0 {
        super::warn(emu, "AfxWinMain: no CWinApp object was constructed");
        return done(u32::MAX);
    }
    for (off, v) in [(APP_HINSTANCE, hinst), (APP_HPREV, hprev), (APP_CMDLINE, cmdline), (APP_CMDSHOW, show)] {
        mem::w32(emu, app + off, v);
    }
    vcall(emu, app, VT_INIT_APPLICATION, &[], move |e, ok| {
        if ok == 0 {
            return done(u32::MAX);
        }
        vcall(e, app, VT_INIT_INSTANCE, &[], move |e, ok| {
            if ok != 0 {
                return vcall(e, app, VT_RUN, &[], |_, r| done(r));
            }
            let main = mem::r32(e, app + TH_MAIN_WND);
            let s = if main != 0 { vcall(e, main, VT_DESTROY_WINDOW, &[], |_, r| done(r)) } else { done(0) };
            seq(e, s, move |e, _| vcall(e, app, VT_EXIT_INSTANCE, &[], |_, r| done(r)))
        })
    })
}

/// ?Run@CWinApp@@UAAHXZ
fn run(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    if mem::r32(emu, this + TH_MAIN_WND) == 0 {
        core(emu, "PostQuitMessage", &[0]);
    }
    thread_run(emu, this)
}

/// ?Run@CWinThread@@UAAHXZ
fn thread_run_native(emu: &mut Emu, a: &Args) -> Step {
    thread_run(emu, a.r[0])
}

/// CWinThread::Run: OnIdle while the queue is empty, then pump until it is empty again.
fn thread_run(emu: &mut Emu, this: u32) -> Step {
    idle(emu, this, 0)
}

fn peek(emu: &mut Emu, this: u32) -> bool {
    core(emu, "PeekMessageW", &[this + TH_MSG_CUR, 0, 0, 0, PM_NOREMOVE]) != 0
}

/// `while (bIdle && !PeekMessage()) if (!OnIdle(lIdleCount++)) bIdle = FALSE;`
fn idle(emu: &mut Emu, this: u32, count: u32) -> Step {
    if peek(emu, this) {
        return pump(emu, this, true, count);
    }
    vcall(emu, this, VT_ON_IDLE, &[count], move |e, more| {
        if more != 0 {
            return idle(e, this, count + 1);
        }
        pump(e, this, false, count + 1)
    })
}

/// `do { if (!PumpMessage()) return ExitInstance(); if (IsIdleMessage()) { bIdle = TRUE; lIdleCount = 0; } }
/// while (PeekMessage());`
fn pump(emu: &mut Emu, this: u32, idle_flag: bool, count: u32) -> Step {
    vcall(emu, this, VT_PUMP_MESSAGE, &[], move |e, ok| {
        if ok == 0 {
            return vcall(e, this, VT_EXIT_INSTANCE, &[], |_, r| done(r));
        }
        vcall(e, this, VT_IS_IDLE_MESSAGE, &[this + TH_MSG_CUR], move |e, is_idle| {
            let (idle_flag, count) = if is_idle != 0 { (true, 0) } else { (idle_flag, count) };
            if peek(e, this) {
                return pump(e, this, idle_flag, count);
            }
            if idle_flag { idle(e, this, count) } else { pump(e, this, false, count) }
        })
    })
}

/// ?PumpMessage@CWinThread@@UAAHXZ
fn pump_message(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let m = this + TH_MSG_CUR;
    api(emu, "GetMessageW", vec![m, 0, 0, 0], move |e, r| {
        if r == 0 {
            return done(0);
        }
        if mem::r32(e, m + 4) == WM_KICKIDLE {
            return done(1);
        }
        vcall(e, this, VT_THREAD_PRE_TRANSLATE, &[m], move |e, handled| {
            if handled != 0 {
                return done(1);
            }
            core(e, "TranslateMessage", &[m]);
            api(e, "DispatchMessageW", vec![m], |_, _| done(1))
        })
    })
}

/// ?PreTranslateMessage@CWinThread@@UAAHPAUtagMSG@@@Z: thread messages through the thread's message map, then
/// CWnd::PreTranslateMessage from the target up to the main window.
fn pre_translate(emu: &mut Emu, a: &Args) -> Step {
    let [this, m, _, _] = a.r;
    let hwnd = mem::r32(emu, m);
    if hwnd == 0 {
        let message = mem::r32(emu, m + 4);
        if msg::handles(emu, this, message) {
            let (wp, lp) = (mem::r32(emu, m + 8), mem::r32(emu, m + 12));
            return msg::on_wnd_msg(emu, this, message, wp, lp, Box::new(|_, h, _| done(u32::from(h))));
        }
    }
    let main = mem::r32(emu, this + TH_MAIN_WND);
    let stop = hwnd_of(emu, main);
    walk_pre_translate(emu, hwnd, stop, m)
}

/// CWnd::WalkPreTranslateTree.
fn walk_pre_translate(emu: &mut Emu, hwnd: u32, stop: u32, m: u32) -> Step {
    if hwnd == 0 {
        return done(0);
    }
    let wnd = from_handle_permanent(emu, hwnd);
    let s = if wnd != 0 { vcall(emu, wnd, VT_WND_PRE_TRANSLATE, &[m], |_, r| done(r)) } else { done(0) };
    seq(emu, s, move |e, r| {
        if r != 0 {
            return done(1);
        }
        if hwnd == stop {
            return done(0);
        }
        let parent = core(e, "GetParent", &[hwnd]);
        walk_pre_translate(e, parent, stop, m)
    })
}

/// ?IsIdleMessage@CWinThread@@UAAHPAUtagMSG@@@Z
fn is_idle_message(emu: &mut Emu, a: &Args) -> Step {
    let [this, m, _, _] = a.r;
    let message = mem::r32(emu, m + 4);
    if message == WM_MOUSEMOVE {
        let (x, y) = (mem::r32(emu, m + 20), mem::r32(emu, m + 24));
        let (lx, ly) = (mem::r32(emu, this + TH_PT_CURSOR_LAST), mem::r32(emu, this + TH_PT_CURSOR_LAST + 4));
        if (x, y) == (lx, ly) && mem::r32(emu, this + TH_MSG_LAST) == message {
            return done(0);
        }
        mem::w32(emu, this + TH_PT_CURSOR_LAST, x);
        mem::w32(emu, this + TH_PT_CURSOR_LAST + 4, y);
        mem::w32(emu, this + TH_MSG_LAST, message);
        return done(1);
    }
    done(u32::from(message != WM_PAINT && message != WM_SYSTIMER))
}

/// ?OnIdle@CWinApp@@UAAHJ@Z: idle update for the main window at count 0, temporary objects freed at count 1.
fn on_idle(emu: &mut Emu, a: &Args) -> Step {
    let [this, count, _, _] = a.r;
    let count = count as i32;
    if count >= 1 {
        delete_temp_maps(emu);
        return done(0);
    }
    let main = mem::r32(emu, this + TH_MAIN_WND);
    let h = hwnd_of(emu, main);
    if main != 0 && h != 0 && core(emu, "IsWindowVisible", &[h]) != 0 && msg::handles(emu, main, WM_IDLEUPDATECMDUI) {
        let s = wnd::afx_call_wnd_proc(emu, main, h, WM_IDLEUPDATECMDUI, 1, 0);
        return seq(emu, s, |_, _| done(1));
    }
    done(1)
}

/// ?ExitInstance@CWinApp@@UAAHXZ: the WM_QUIT exit code.
fn exit_instance(emu: &mut Emu, a: &Args) -> Step {
    done(mem::r32(emu, a.r[0] + TH_MSG_CUR + 8))
}

/// ?ProcessWndProcException@CWinApp@@...: the built-in AfxCallWndProc does not catch, so this is never reached.
fn process_wndproc_exception(emu: &mut Emu, _: &Args) -> Step {
    super::warn(emu, "ProcessWndProcException called");
    done(0)
}

fn get_main_wnd(emu: &mut Emu, a: &Args) -> Step {
    done(mem::r32(emu, a.r[0] + TH_MAIN_WND))
}

/// ?Delete@CWinThread@@UAAXXZ: delete this if auto-delete.
fn delete(emu: &mut Emu, a: &Args) -> Step {
    if mem::r32(emu, a.r[0] + TH_AUTO_DELETE) != 0 {
        return super::wndmap::delete_object(emu, a.r[0]);
    }
    done(0)
}

/// ?DoMessageBox@CWinApp@@UAAHPBGII@Z (this, lpszPrompt, nType, nIDPrompt)
fn do_message_box(emu: &mut Emu, a: &Args) -> Step {
    let [this, text, mut ty, _] = a.r;
    if ty & MB_ICONMASK == 0 {
        ty |= match ty & MB_TYPEMASK {
            MB_OKCANCEL => MB_ICONEXCLAMATION,
            MB_YESNO | MB_YESNOCANCEL => MB_ICONQUESTION,
            _ => MB_ICONEXCLAMATION,
        };
    }
    let main = mem::r32(emu, this + TH_MAIN_WND);
    let owner = hwnd_of(emu, main);
    let title = mem::r32(emu, this + APP_NAME);
    api(emu, "MessageBoxW", vec![owner, text, title, ty], |_, r| done(r))
}

/// ?DoWaitCursor@CWinApp@@UAAXH@Z: +1 shows the wait cursor, -1 restores, 0 re-shows.
fn do_wait_cursor(emu: &mut Emu, a: &Args) -> Step {
    let [this, code, _, _] = a.r;
    let count = mem::r32(emu, this + APP_WAIT_COUNT) as i32 + code as i32;
    let wait = core(emu, "LoadCursorW", &[0, IDC_WAIT]);
    if code == 0 || count > 0 {
        let prev = core(emu, "SetCursor", &[wait]);
        if code as i32 > 0 && count == code as i32 {
            mem::w32(emu, this + APP_WAIT_RESTORE, prev);
        }
    } else {
        let restore = mem::r32(emu, this + APP_WAIT_RESTORE);
        core(emu, "SetCursor", &[restore]);
    }
    mem::w32(emu, this + APP_WAIT_COUNT, count.max(0) as u32);
    done(0)
}

/// ?SetRegistryKey@CWinApp@@IAAXPBG@Z: registry key, and the profile name from the application name.
fn set_registry_key(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let old = mem::r32(emu, this + APP_REGISTRY_KEY);
    free(emu, old);
    let key = wcsdup(emu, a.r[1]);
    mem::w32(emu, this + APP_REGISTRY_KEY, key);
    let old = mem::r32(emu, this + APP_PROFILE_NAME);
    free(emu, old);
    let name = mem::r32(emu, this + APP_NAME);
    let p = wcsdup(emu, name);
    mem::w32(emu, this + APP_PROFILE_NAME, p);
    done(0)
}

/// ?OnAppExit@CWinApp@@IAAXXZ: close the main window.
fn on_app_exit(emu: &mut Emu, a: &Args) -> Step {
    let main = mem::r32(emu, a.r[0] + TH_MAIN_WND);
    let h = hwnd_of(emu, main);
    if h == 0 {
        return done(0);
    }
    api(emu, "SendMessageW", vec![h, WM_CLOSE, 0, 0], |_, _| done(0))
}
const WM_CLOSE: u32 = 0x0010;

fn ret0(_: &mut Emu, _: &Args) -> Step {
    done(0)
}

fn ret1(_: &mut Emu, _: &Args) -> Step {
    done(1)
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (MFC, "??0CWinApp@@QAA@PBG@Z", ctor),
    (MFC, "??1CWinApp@@UAA@XZ", dtor),
    (INTERNAL, "dtor:CWinApp", deleting_dtor),
    (MFC, "?AfxWinMain@@YAHPAUHINSTANCE__@@0PAGH@Z", afx_win_main),
    (MFC, "?Run@CWinApp@@UAAHXZ", run),
    (MFC, "?Run@CWinThread@@UAAHXZ", thread_run_native),
    (MFC, "?PumpMessage@CWinThread@@UAAHXZ", pump_message),
    (MFC, "?PreTranslateMessage@CWinThread@@UAAHPAUtagMSG@@@Z", pre_translate),
    (MFC, "?IsIdleMessage@CWinThread@@UAAHPAUtagMSG@@@Z", is_idle_message),
    (MFC, "?OnIdle@CWinApp@@UAAHJ@Z", on_idle),
    (MFC, "?ExitInstance@CWinApp@@UAAHXZ", exit_instance),
    (MFC, "?ProcessWndProcException@CWinApp@@UAAJPAVCException@@PBUtagMSG@@@Z", process_wndproc_exception),
    (MFC, "?GetMainWnd@CWinThread@@UAAPAVCWnd@@XZ", get_main_wnd),
    (MFC, "?Delete@CWinThread@@UAAXXZ", delete),
    (MFC, "?DoMessageBox@CWinApp@@UAAHPBGII@Z", do_message_box),
    (MFC, "?DoWaitCursor@CWinApp@@UAAXH@Z", do_wait_cursor),
    (MFC, "?SetRegistryKey@CWinApp@@IAAXPBG@Z", set_registry_key),
    (MFC, "?OnAppExit@CWinApp@@IAAXXZ", on_app_exit),
    (MFC, "?InitInstance@CWinApp@@UAAHXZ", ret1),
    (MFC, "?InitApplication@CWinApp@@UAAHXZ", ret1),
    (MFC, "?SaveAllModified@CWinApp@@UAAHXZ", ret1),
    (MFC, "?OpenDocumentFile@CWinApp@@UAAPAVCDocument@@PBG@Z", ret0),
    (MFC, "?AddToRecentFileList@CWinApp@@UAAXPBG@Z", ret0),
    (MFC, "?OnDDECommand@CWinApp@@UAAHPAG@Z", ret0),
    (MFC, "?WinHelp@CWinApp@@UAAXKI@Z", ret0),
    (MFC, "?OnFileNew@CWinApp@@IAAXXZ", ret0),
    (MFC, "?OnFileOpen@CWinApp@@IAAXXZ", ret0),
];
