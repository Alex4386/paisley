//! CWnd window creation and the window procedure: CreateEx with MFC for CE's creation hook (the window starts on
//! wce_FirstDefWindowProc, whose first message attaches the CWnd and subclasses it to AfxWndProc), AfxWndProc /
//! AfxCallWndProc, CWnd::Default / DefWindowProc and the WM_DESTROY / NCDESTROY handling.

use super::cont::{api, core, done, pure_vcall, seq, vcall, Step};
use super::data::{self, AFX_WND_CLASS};
use super::layout::*;
use super::wndmap::{attach_wnd, detach_wnd, from_handle_permanent, hwnd_of};
use super::{addr, app, thunk, tid, wunits, Args, Native, INTERNAL, MFC};
use crate::emu::Emu;
use crate::{kernel, mem};

pub const AFX_WND_PROC: &str = "?AfxWndProc@@YAJPAUHWND__@@IIJ@Z";
pub const FIRST_DEF_WND_PROC: &str = "?wce_FirstDefWindowProc@@YAJPAUHWND__@@IIJ@Z";
const NULL_WND_PROC: &str = "NullWndProc";
/// Class names starting with this were registered by MFC itself and start on DefWindowProc.
const AFX_CLASS_PREFIX: &str = "Afx";
const WCE_CLASS_PREFIX: &str = "WCE_";

fn def_window_proc_thunk(emu: &mut Emu) -> u32 {
    crate::loader::thunk_for(emu, "coredll.dll", "DefWindowProcW")
}

/// ?CreateEx@CWnd@@QAAHKPBG0KABUtagRECT@@PAV1@IPAX@Z
/// (this, dwExStyle, lpszClassName, lpszWindowName, dwStyle, const RECT&, pParentWnd, nID, lpParam)
fn create_ex(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let (style, rect, parent, id, param) = (a.get(emu, 4), a.get(emu, 5), a.get(emu, 6), a.get(emu, 7), a.get(emu, 8));
    let r: Vec<i32> = (0..4).map(|i| mem::r32(emu, rect + 4 * i) as i32).collect();
    let hparent = hwnd_of(emu, parent);
    create_window(emu, this, [a.r[1], a.r[2], a.r[3], style], [r[0], r[1], r[2] - r[0], r[3] - r[1]], hparent, id, param)
}

/// ?Create@CWnd@@UAAHPBG0KABUtagRECT@@PAV1@IPAUCCreateContext@@@Z
/// (this, lpszClassName, lpszWindowName, dwStyle, const RECT&, pParentWnd, nID, pContext): a child window.
fn create(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let (rect, parent, id, ctx) = (a.get(emu, 4), a.get(emu, 5), a.get(emu, 6), a.get(emu, 7));
    let r: Vec<i32> = (0..4).map(|i| mem::r32(emu, rect + 4 * i) as i32).collect();
    let hparent = hwnd_of(emu, parent);
    create_window(emu, this, [0, a.r[1], a.r[2], a.r[3] | WS_CHILD], [r[0], r[1], r[2] - r[0], r[3] - r[1]], hparent, id, ctx)
}

/// CWnd::CreateEx(dwExStyle, class, name, style, x, y, cx, cy, hWndParent, nIDorHMenu, lpParam).
pub fn create_window(emu: &mut Emu, this: u32, s: [u32; 4], pos: [i32; 4], hparent: u32, menu: u32, param: u32) -> Step {
    let ms = addr(emu, data::MODULE_STATE);
    let hinst = mem::r32(emu, ms + MS_HINST);
    let cs = kernel::heap_alloc(emu, SIZEOF_CREATESTRUCTW, true);
    let [ex, class, name, style] = s;
    let [x, y, cx, cy] = pos.map(|v| v as u32);
    for (i, v) in [param, hinst, menu, hparent, cy, cx, y, x, style, name, class, ex].iter().enumerate() {
        mem::w32(emu, cs + 4 * i as u32, *v);
    }
    vcall(emu, this, VT_PRE_CREATE_WINDOW, &[cs], move |e, ok| {
        if ok == 0 {
            kernel::heap_free(e, cs);
            return vcall(e, this, VT_POST_NC_DESTROY, &[], |_, _| done(0));
        }
        let f: Vec<u32> = (0..12).map(|i| mem::r32(e, cs + 4 * i)).collect();
        kernel::heap_free(e, cs);
        let (class, init_proc) = pre_create_class(e, f[10], f[1]);
        let t = tid(e);
        e.mfc.wnd_init.insert(t, this);
        e.mfc.init_proc.insert(t, init_proc);
        let args = vec![f[11], class, f[9], f[8], f[7], f[6], f[5], f[4], f[3], f[2], f[1], f[0]];
        api(e, "CreateWindowExW", args, move |e, hwnd| post_create(e, this, hwnd))
    })
}

/// wce_PreCreateWindow: the class to create with and the procedure the window must end up on. MFC's own classes
/// already start on wce_FirstDefWindowProc; any other class is copied as "WCE_<name>" with that procedure.
fn pre_create_class(emu: &mut Emu, class: u32, hinst: u32) -> (u32, u32) {
    let def = def_window_proc_thunk(emu);
    let wc = kernel::heap_alloc(emu, SIZEOF_WNDCLASSW, true);
    let found = core(emu, "GetClassInfoW", &[hinst, class, wc]) != 0;
    let name = if class >> 16 == 0 { None } else { Some(String::from_utf16_lossy(&wunits(emu, class))) };
    let result = match (found, name) {
        (true, Some(n)) if !n.starts_with(AFX_CLASS_PREFIX) => {
            let orig = mem::r32(emu, wc + 4);
            let wce = format!("{WCE_CLASS_PREFIX}{n}");
            let units: Vec<u16> = wce.encode_utf16().collect();
            let wname = kernel::heap_alloc(emu, 2 * units.len() as u32 + 2, false);
            super::write_units(emu, wname, &units);
            if emu.mfc.wce_classes.insert(wce) {
                let first = thunk(emu, FIRST_DEF_WND_PROC);
                mem::w32(emu, wc + 4, first);
                mem::w32(emu, wc + 36, wname);
                core(emu, "RegisterClassW", &[wc]);
            }
            (wname, orig)
        }
        _ => (class, def),
    };
    kernel::heap_free(emu, wc);
    result
}

/// wce_PostCreateWindow + AfxUnhookWindowCreate.
fn post_create(emu: &mut Emu, this: u32, hwnd: u32) -> Step {
    let t = tid(emu);
    let pending = emu.mfc.wnd_init.get(&t) == Some(&this);
    let step = if pending && hwnd != 0 {
        // The window got no message before CreateWindowExW returned: hook it now.
        let proc_ = emu.mfc.init_proc.remove(&t).unwrap_or(0);
        core(emu, "SetWindowLongW", &[hwnd, GWL_WNDPROC, proc_]);
        cbt_hook(emu, hwnd)
    } else {
        done(0)
    };
    seq(emu, step, move |e, _| {
        let t = tid(e);
        e.mfc.init_proc.remove(&t);
        if e.mfc.wnd_init.remove(&t).is_some() {
            // Creation failed before the window existed: clean up like MFC does.
            return vcall(e, this, VT_POST_NC_DESTROY, &[], |_, _| done(0));
        }
        done(u32::from(hwnd != 0))
    })
}

/// _AfxCbtFilterHook for the window being created: Attach, PreSubclassWindow, subclass to AfxWndProc keeping the
/// previous procedure in *GetSuperWndProcAddr().
pub fn cbt_hook(emu: &mut Emu, hwnd: u32) -> Step {
    let t = tid(emu);
    let Some(&wnd) = emu.mfc.wnd_init.get(&t) else { return done(0) };
    attach_wnd(emu, wnd, hwnd);
    vcall(emu, wnd, VT_PRE_SUBCLASS_WINDOW, &[], move |e, _| {
        let t = tid(e);
        e.mfc.wnd_init.remove(&t);
        let slot = pure_vcall(e, wnd, VT_GET_SUPER_WNDPROC_ADDR, &[]);
        let afx = thunk(e, AFX_WND_PROC);
        let old = core(e, "SetWindowLongW", &[hwnd, GWL_WNDPROC, afx]);
        if old != afx && slot != 0 {
            mem::w32(e, slot, old);
        }
        done(0)
    })
}

/// wce_FirstDefWindowProc: the first message of a window MFC creates.
fn first_def_window_proc(emu: &mut Emu, a: &Args) -> Step {
    let [hwnd, msg, wp, lp] = a.r;
    let t = tid(emu);
    let def = def_window_proc_thunk(emu);
    let proc_ = emu.mfc.init_proc.remove(&t).unwrap_or(def);
    core(emu, "SetWindowLongW", &[hwnd, GWL_WNDPROC, proc_]);
    let step = cbt_hook(emu, hwnd);
    seq(emu, step, move |e, _| afx_wnd_proc_step(e, hwnd, msg, wp, lp))
}

/// ?AfxWndProc@@YAJPAUHWND__@@IIJ@Z
fn afx_wnd_proc(emu: &mut Emu, a: &Args) -> Step {
    let [hwnd, msg, wp, lp] = a.r;
    afx_wnd_proc_step(emu, hwnd, msg, wp, lp)
}

pub fn afx_wnd_proc_step(emu: &mut Emu, hwnd: u32, msg: u32, wp: u32, lp: u32) -> Step {
    if msg == WM_QUERYAFXWNDPROC {
        return done(1);
    }
    let wnd = from_handle_permanent(emu, hwnd);
    if wnd == 0 {
        return api(emu, "DefWindowProcW", vec![hwnd, msg, wp, lp], |_, r| done(r));
    }
    let step = afx_call_wnd_proc(emu, wnd, hwnd, msg, wp, lp);
    seq(emu, step, move |e, r| {
        if msg != WM_DESTROY {
            return done(r);
        }
        // CE has no WM_NCDESTROY: send MFC's stand-in, then park the window on a procedure that does nothing.
        api(e, "SendMessageW", vec![hwnd, WM_AFX_NCDESTROY, 0, 0], move |e, _| {
            let null = thunk(e, NULL_WND_PROC);
            core(e, "SetWindowLongW", &[hwnd, GWL_WNDPROC, null]);
            done(r)
        })
    })
}

/// AfxCallWndProc: records the message for CWnd::Default and calls the virtual WindowProc.
pub fn afx_call_wnd_proc(emu: &mut Emu, wnd: u32, hwnd: u32, msg: u32, wp: u32, lp: u32) -> Step {
    let t = tid(emu);
    let saved = emu.mfc.last_sent.insert(t, [hwnd, msg, wp, lp]);
    let pre = if msg == WM_DESTROY { delete_ole_container(emu, wnd) } else { done(0) };
    seq(emu, pre, move |e, _| {
        vcall(e, wnd, VT_WINDOW_PROC, &[msg, wp, lp], move |e, r| {
            let t = tid(e);
            match saved {
                Some(s) => e.mfc.last_sent.insert(t, s),
                None => e.mfc.last_sent.remove(&t),
            };
            done(r)
        })
    })
}

/// The OLE control container (m_pCtrlCont) is never created by the built-in MFC; drop a stray one.
fn delete_ole_container(emu: &mut Emu, wnd: u32) -> Step {
    let cont = mem::r32(emu, wnd + WND_OLE_CONTAINER);
    mem::w32(emu, wnd + WND_OLE_CONTAINER, 0);
    super::wndmap::delete_object(emu, cont)
}

/// ?Default@CWnd@@IAAJXZ: DefWindowProc with the current message.
fn default(emu: &mut Emu, a: &Args) -> Step {
    default_step(emu, a.r[0])
}

pub fn default_step(emu: &mut Emu, this: u32) -> Step {
    let t = tid(emu);
    let [_, msg, wp, lp] = emu.mfc.last_sent.get(&t).copied().unwrap_or_default();
    vcall(emu, this, VT_DEF_WINDOW_PROC, &[msg, wp, lp], |_, r| done(r))
}

/// ?DefWindowProcW@CWnd@@MAAJIIJ@Z: the superclass procedure, else ::DefWindowProcW.
fn def_window_proc(emu: &mut Emu, a: &Args) -> Step {
    let [this, msg, wp, lp] = a.r;
    let h = hwnd_of(emu, this);
    let mut sup = mem::r32(emu, this + WND_SUPER);
    if sup == 0 {
        let slot = pure_vcall(emu, this, VT_GET_SUPER_WNDPROC_ADDR, &[]);
        sup = if slot != 0 { mem::r32(emu, slot) } else { 0 };
    }
    if sup != 0 {
        return api(emu, "CallWindowProcW", vec![sup, h, msg, wp, lp], |_, r| done(r));
    }
    api(emu, "DefWindowProcW", vec![h, msg, wp, lp], |_, r| done(r))
}

/// ?OnDestroy@CWnd@@IAAXXZ
fn on_destroy(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let s = delete_ole_container(emu, this);
    seq(emu, s, move |e, _| default_step(e, this))
}

/// ?OnNcDestroy@CWnd@@IAAXXZ: ends the message loop for the main window, restores the superclass procedure,
/// detaches and calls PostNcDestroy (where windows usually delete themselves).
fn on_nc_destroy(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let app = app(emu);
    if app != 0 {
        if mem::r32(emu, app + TH_MAIN_WND) == this {
            let ms = addr(emu, data::MODULE_STATE);
            if mem::r8(emu, ms + MS_IS_DLL) == 0 {
                core(emu, "PostQuitMessage", &[0]);
            }
            mem::w32(emu, app + TH_MAIN_WND, 0);
        }
        if mem::r32(emu, app + TH_ACTIVE_WND) == this {
            mem::w32(emu, app + TH_ACTIVE_WND, 0);
        }
    }
    mem::w32(emu, this + WND_38, 0);
    let s = delete_ole_container(emu, this);
    seq(emu, s, move |e, _| {
        let h = hwnd_of(e, this);
        let before = core(e, "GetWindowLongW", &[h, GWL_WNDPROC]);
        let s = default_step(e, this);
        seq(e, s, move |e, _| {
            let h = hwnd_of(e, this);
            if core(e, "GetWindowLongW", &[h, GWL_WNDPROC]) == before {
                let slot = pure_vcall(e, this, VT_GET_SUPER_WNDPROC_ADDR, &[]);
                let sup = if slot != 0 { mem::r32(e, slot) } else { 0 };
                if sup != 0 {
                    core(e, "SetWindowLongW", &[h, GWL_WNDPROC, sup]);
                }
            }
            detach_wnd(e, this);
            vcall(e, this, VT_POST_NC_DESTROY, &[], |_, _| done(0))
        })
    })
}

/// ?PreCreateWindow@CWnd@@UAAHAAUtagCREATESTRUCTW@@@Z: no class means MFC's default window class.
fn pre_create_window(emu: &mut Emu, a: &Args) -> Step {
    let cs = a.r[1];
    if mem::r32(emu, cs + 40) == 0 {
        let name = addr(emu, AFX_WND_CLASS);
        let ms = addr(emu, data::MODULE_STATE);
        let hinst = mem::r32(emu, ms + MS_HINST);
        register_afx_class(emu, name, hinst, CS_DBLCLKS, 0, 0, 0);
        mem::w32(emu, cs + 40, name);
    }
    done(1)
}
const CS_DBLCLKS: u32 = 0x0008;
const CS_HREDRAW: u32 = 0x0002;
const CS_VREDRAW: u32 = 0x0001;
/// COLOR_WINDOW + 1: the background brush of AfxFrameOrView classes.
const FRAME_BRUSH: u32 = 5 + 1;

/// MFC's frame and view class (AFX_WNDFRAMEORVIEW_REG in AfxEndDeferRegisterClass), registered on first use.
pub fn frame_class(emu: &mut Emu) -> u32 {
    let name = addr(emu, data::AFX_FRAME_CLASS);
    let ms = addr(emu, data::MODULE_STATE);
    let hinst = mem::r32(emu, ms + MS_HINST);
    register_afx_class(emu, name, hinst, CS_DBLCLKS | CS_HREDRAW | CS_VREDRAW, 0, FRAME_BRUSH, 0);
    name
}

/// Registers an MFC window class (procedure wce_FirstDefWindowProc) unless it exists.
fn register_afx_class(emu: &mut Emu, name: u32, hinst: u32, style: u32, cursor: u32, brush: u32, icon: u32) -> bool {
    let wc = kernel::heap_alloc(emu, SIZEOF_WNDCLASSW, true);
    let ok = if core(emu, "GetClassInfoW", &[hinst, name, wc]) != 0 {
        true
    } else {
        let first = thunk(emu, FIRST_DEF_WND_PROC);
        for (i, v) in [style, first, 0, 0, hinst, icon, cursor, brush, 0, name].iter().enumerate() {
            mem::w32(emu, wc + 4 * i as u32, *v);
        }
        core(emu, "RegisterClassW", &[wc]) != 0
    };
    kernel::heap_free(emu, wc);
    ok
}

/// ?AfxRegisterWndClass@@YAPBGIPAUHICON__@@PAUHBRUSH__@@0@Z (nClassStyle, hCursor, hbrBackground, hIcon)
fn afx_register_wnd_class(emu: &mut Emu, a: &Args) -> Step {
    let [style, cursor, brush, icon] = a.r;
    let ms = addr(emu, data::MODULE_STATE);
    let hinst = mem::r32(emu, ms + MS_HINST);
    let name = if cursor == 0 && brush == 0 && icon == 0 {
        format!("Afx:{hinst:x}:{style:x}")
    } else {
        format!("Afx:{hinst:x}:{style:x}:{cursor:x}:{brush:x}:{icon:x}")
    };
    let p = match emu.mfc.afx_classes.get(&name) {
        Some(&p) => p,
        None => {
            let units: Vec<u16> = name.encode_utf16().collect();
            let p = kernel::heap_alloc(emu, 2 * units.len() as u32 + 2, false);
            super::write_units(emu, p, &units);
            emu.mfc.afx_classes.insert(name, p);
            p
        }
    };
    if !register_afx_class(emu, p, hinst, style, cursor, brush, icon) {
        return done(0);
    }
    done(p)
}

fn null_wnd_proc(_: &mut Emu, _: &Args) -> Step {
    done(0)
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (MFC, "?CreateEx@CWnd@@QAAHKPBG0KABUtagRECT@@PAV1@IPAX@Z", create_ex),
    (MFC, "?Create@CWnd@@UAAHPBG0KABUtagRECT@@PAV1@IPAUCCreateContext@@@Z", create),
    (MFC, FIRST_DEF_WND_PROC, first_def_window_proc),
    (MFC, AFX_WND_PROC, afx_wnd_proc),
    (MFC, "?Default@CWnd@@IAAJXZ", default),
    (MFC, "?DefWindowProcW@CWnd@@MAAJIIJ@Z", def_window_proc),
    (MFC, "?OnDestroy@CWnd@@IAAXXZ", on_destroy),
    (MFC, "?OnNcDestroy@CWnd@@IAAXXZ", on_nc_destroy),
    (MFC, "?PreCreateWindow@CWnd@@UAAHAAUtagCREATESTRUCTW@@@Z", pre_create_window),
    (MFC, "?AfxRegisterWndClass@@YAPBGIPAUHICON__@@PAUHBRUSH__@@0@Z", afx_register_wnd_class),
    (INTERNAL, NULL_WND_PROC, null_wnd_proc),
];
