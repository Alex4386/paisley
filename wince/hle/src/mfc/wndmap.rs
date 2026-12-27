//! Handle maps (CWnd::FromHandle, CDC::FromHandle and their permanent objects), object construction shared by
//! several classes, and the CWnd members that are thin wrappers over coredll.

use super::cont::{api, call, core, done, Step};
use super::data::{self, VT_DC, VT_WND, WND_BOTTOM, WND_TOP, WND_TOPMOST};
use super::layout::*;
use super::{addr, Args, Native, INTERNAL, MFC};
use crate::emu::Emu;
use crate::{kernel, mem};

/// CCmdTarget::CCmdTarget with vtable `vt`.
pub fn construct_cmdtarget(emu: &mut Emu, this: u32, vt: u32, module_state: u32) {
    mem::w32(emu, this, vt);
    for off in (CT_REF..SIZEOF_CCMDTARGET).step_by(4) {
        mem::w32(emu, this + off, 0);
    }
    mem::w32(emu, this + CT_REF, 1);
    mem::w32(emu, this + CT_14, 1);
    mem::w32(emu, this + CT_MODULE_STATE, module_state);
}

/// CWnd::CWnd with vtable `vt`: CCmdTarget, then +0x20..+0x44 zeroed.
pub fn construct_cwnd(emu: &mut Emu, this: u32, vt: u32, module_state: u32) {
    construct_cmdtarget(emu, this, vt, module_state);
    mem::fill(emu, this + SIZEOF_CCMDTARGET, (SIZEOF_CWND - SIZEOF_CCMDTARGET) as usize, 0);
}

pub fn hwnd_of(emu: &mut Emu, wnd: u32) -> u32 {
    if wnd == 0 { 0 } else { mem::r32(emu, wnd + WND_HWND) }
}

pub fn from_handle_permanent(emu: &mut Emu, h: u32) -> u32 {
    emu.mfc.wnd_perm.get(&h).copied().unwrap_or(0)
}

/// CWnd::FromHandle: the permanent object, else a temporary CWnd (freed at idle time).
pub fn wnd_from_handle(emu: &mut Emu, h: u32) -> u32 {
    if h == 0 {
        return 0;
    }
    if let Some(&w) = emu.mfc.wnd_perm.get(&h).or_else(|| emu.mfc.wnd_temp.get(&h)) {
        return w;
    }
    let vt = addr(emu, VT_WND);
    let ms = addr(emu, data::MODULE_STATE);
    let w = kernel::heap_alloc(emu, SIZEOF_CWND, true);
    construct_cwnd(emu, w, vt, ms);
    mem::w32(emu, w + WND_HWND, h);
    emu.mfc.wnd_temp.insert(h, w);
    w
}

/// CWnd::Attach.
pub fn attach_wnd(emu: &mut Emu, wnd: u32, h: u32) {
    mem::w32(emu, wnd + WND_HWND, h);
    if let Some(t) = emu.mfc.wnd_temp.remove(&h) {
        kernel::heap_free(emu, t);
    }
    emu.mfc.wnd_perm.insert(h, wnd);
}

/// CWnd::Detach: returns the old handle.
pub fn detach_wnd(emu: &mut Emu, wnd: u32) -> u32 {
    let h = mem::r32(emu, wnd + WND_HWND);
    if h != 0 && emu.mfc.wnd_perm.get(&h) == Some(&wnd) {
        emu.mfc.wnd_perm.remove(&h);
    }
    mem::w32(emu, wnd + WND_HWND, 0);
    h
}

/// CDC::FromHandle: the permanent object, else a temporary CDC.
pub fn dc_from_handle(emu: &mut Emu, h: u32) -> u32 {
    if h == 0 {
        return 0;
    }
    if let Some(&d) = emu.mfc.dc_perm.get(&h).or_else(|| emu.mfc.dc_temp.get(&h)) {
        return d;
    }
    let vt = addr(emu, VT_DC);
    let d = kernel::heap_alloc(emu, SIZEOF_CDC, true);
    mem::w32(emu, d, vt);
    mem::w32(emu, d + DC_HDC, h);
    mem::w32(emu, d + DC_HATTRIB, h);
    emu.mfc.dc_temp.insert(h, d);
    d
}

/// A temporary handle wrapper (CMenu and other CObject-with-handle classes MFC hands to handlers).
pub fn handle_object(emu: &mut Emu, h: u32) -> u32 {
    if h == 0 {
        return 0;
    }
    if let Some(&o) = emu.mfc.dc_temp.get(&(h ^ HANDLE_OBJECT_KEY)) {
        return o;
    }
    let o = kernel::heap_alloc(emu, 8, true);
    mem::w32(emu, o + 4, h);
    emu.mfc.dc_temp.insert(h ^ HANDLE_OBJECT_KEY, o);
    o
}
/// Keeps handle wrappers apart from CDCs in the temporary map.
const HANDLE_OBJECT_KEY: u32 = 0x8000_0001;

/// AfxUnlockTempMaps at idle time: frees the temporary objects.
pub fn delete_temp_maps(emu: &mut Emu) {
    let objs: Vec<u32> = emu.mfc.wnd_temp.drain().map(|(_, o)| o).chain(emu.mfc.dc_temp.drain().map(|(_, o)| o)).collect();
    for o in objs {
        kernel::heap_free(emu, o);
    }
}

/// True for wndTop / wndBottom / wndTopMost.
fn is_static_wnd(emu: &mut Emu, wnd: u32) -> bool {
    [WND_TOP, WND_BOTTOM, WND_TOPMOST].iter().any(|k| addr(emu, k) == wnd)
}

// ── Natives ──

/// ??0CWnd@@QAA@XZ
fn ctor(emu: &mut Emu, a: &Args) -> Step {
    let vt = addr(emu, VT_WND);
    let ms = addr(emu, data::MODULE_STATE);
    construct_cwnd(emu, a.r[0], vt, ms);
    done(a.r[0])
}

/// ??1CWnd@@UAA@XZ: destroys a window still attached (not for wndTop & co.).
pub fn dtor(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let h = hwnd_of(emu, this);
    let step = if h != 0 && !is_static_wnd(emu, this) { destroy_window(emu, this) } else { done(0) };
    super::cont::seq(emu, step, move |e, _| {
        mem::w32(e, this + WND_OLE_CONTAINER, 0);
        if mem::r32(e, this + WND_HWND) != 0 {
            detach_wnd(e, this);
        }
        done(0)
    })
}

/// Scalar deleting destructor of CWnd.
fn deleting_dtor(emu: &mut Emu, a: &Args) -> Step {
    let (this, flags) = (a.r[0], a.r[1]);
    let step = dtor(emu, a);
    super::cont::seq(emu, step, move |e, _| {
        if flags & 1 != 0 {
            kernel::heap_free(e, this);
        }
        done(this)
    })
}

/// CWnd::DestroyWindow: ::DestroyWindow, then Detach if the object was not in the permanent map.
pub fn destroy_window(emu: &mut Emu, this: u32) -> Step {
    let h = hwnd_of(emu, this);
    if h == 0 {
        return done(0);
    }
    let perm = from_handle_permanent(emu, h) == this;
    api(emu, "DestroyWindow", vec![h], move |e, r| {
        if !perm {
            detach_wnd(e, this);
        }
        done(r)
    })
}

fn destroy_window_native(emu: &mut Emu, a: &Args) -> Step {
    destroy_window(emu, a.r[0])
}

/// ?FromHandle@CWnd@@SAPAV1@PAUHWND__@@@Z
fn from_handle(emu: &mut Emu, a: &Args) -> Step {
    done(wnd_from_handle(emu, a.r[0]))
}

/// ?ShowWindow@CWnd@@QAAHH@Z
fn show_window(emu: &mut Emu, a: &Args) -> Step {
    let h = hwnd_of(emu, a.r[0]);
    api(emu, "ShowWindow", vec![h, a.r[1]], |_, r| done(r))
}

/// ?SetWindowPos@CWnd@@QAAHPBV1@HHHHI@Z (this, pWndInsertAfter, x, y, cx, cy, flags)
fn set_window_pos(emu: &mut Emu, a: &Args) -> Step {
    let h = hwnd_of(emu, a.r[0]);
    let after = hwnd_of(emu, a.r[1]);
    let (cx, cy, fl) = (a.get(emu, 4), a.get(emu, 5), a.get(emu, 6));
    api(emu, "SetWindowPos", vec![h, after, a.r[2], a.r[3], cx, cy, fl], |_, r| done(r))
}

/// ?GetWindowTextW@CWnd@@QBAHPAGH@Z
fn get_window_text(emu: &mut Emu, a: &Args) -> Step {
    let h = hwnd_of(emu, a.r[0]);
    api(emu, "GetWindowTextW", vec![h, a.r[1], a.r[2]], |_, r| done(r))
}

/// ?GetSuperWndProcAddr@CWnd@@...: &m_pfnSuper.
fn get_super_wndproc_addr(_: &mut Emu, a: &Args) -> Step {
    done(a.r[0] + WND_SUPER)
}

/// ?CalcWindowRect@CWnd@@UAAXPAUtagRECT@@I@Z: AdjustWindowRectEx with the window's styles.
fn calc_window_rect(emu: &mut Emu, a: &Args) -> Step {
    let h = hwnd_of(emu, a.r[0]);
    let style = core(emu, "GetWindowLongW", &[h, GWL_STYLE]);
    let mut ex = core(emu, "GetWindowLongW", &[h, GWL_EXSTYLE]);
    if a.r[2] == 0 {
        ex &= !WS_EX_CLIENTEDGE;
    }
    core(emu, "AdjustWindowRectEx", &[a.r[1], style, 0, ex]);
    done(0)
}
const WS_EX_CLIENTEDGE: u32 = 0x200;

fn continue_modal(emu: &mut Emu, a: &Args) -> Step {
    done(u32::from(mem::r32(emu, a.r[0] + WND_FLAGS) & WF_CONTINUEMODAL != 0))
}

/// ?EndModalLoop@CWnd@@UAAXH@Z
fn end_modal_loop(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    mem::w32(emu, this + WND_MODAL_RESULT, a.r[1]);
    let flags = mem::r32(emu, this + WND_FLAGS);
    if flags & WF_CONTINUEMODAL != 0 {
        mem::w32(emu, this + WND_FLAGS, flags & !WF_CONTINUEMODAL);
        let h = hwnd_of(emu, this);
        core(emu, "PostMessageW", &[h, WM_NULL, 0, 0]);
    }
    done(0)
}
const WM_NULL: u32 = 0;

fn begin_modal_state(emu: &mut Emu, a: &Args) -> Step {
    let h = hwnd_of(emu, a.r[0]);
    api(emu, "EnableWindow", vec![h, 0], |_, _| done(0))
}

fn end_modal_state(emu: &mut Emu, a: &Args) -> Step {
    let h = hwnd_of(emu, a.r[0]);
    api(emu, "EnableWindow", vec![h, 1], |_, _| done(0))
}

/// ?OnFinalRelease@CWnd@@UAAXXZ: DestroyWindow if there is a window, else PostNcDestroy.
fn on_final_release(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    if hwnd_of(emu, this) != 0 {
        let s = destroy_window(emu, this);
        return super::cont::seq(emu, s, |_, _| done(0));
    }
    super::cont::vcall(emu, this, VT_POST_NC_DESTROY, &[], |_, _| done(0))
}

fn ret0(_: &mut Emu, _: &Args) -> Step {
    done(0)
}

fn ret1(_: &mut Emu, _: &Args) -> Step {
    done(1)
}

/// Calls the deleting destructor of `obj` (delete obj), if any.
pub fn delete_object(emu: &mut Emu, obj: u32) -> Step {
    if obj == 0 {
        return done(0);
    }
    let vt = mem::r32(emu, obj);
    let f = mem::r32(emu, vt + VT_DELETING_DTOR);
    call(emu, f, vec![obj, 1], |_, _| done(0))
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (MFC, "??0CWnd@@QAA@XZ", ctor),
    (MFC, "??1CWnd@@UAA@XZ", dtor),
    (INTERNAL, "dtor:CWnd", deleting_dtor),
    (MFC, "?DestroyWindow@CWnd@@UAAHXZ", destroy_window_native),
    (MFC, "?FromHandle@CWnd@@SAPAV1@PAUHWND__@@@Z", from_handle),
    (MFC, "?ShowWindow@CWnd@@QAAHH@Z", show_window),
    (MFC, "?SetWindowPos@CWnd@@QAAHPBV1@HHHHI@Z", set_window_pos),
    (MFC, "?GetWindowTextW@CWnd@@QBAHPAGH@Z", get_window_text),
    (MFC, "?GetSuperWndProcAddr@CWnd@@MAAPAP6AJPAUHWND__@@IIJ@ZXZ", get_super_wndproc_addr),
    (MFC, "?CalcWindowRect@CWnd@@UAAXPAUtagRECT@@I@Z", calc_window_rect),
    (MFC, "?ContinueModal@CWnd@@UAAHXZ", continue_modal),
    (MFC, "?EndModalLoop@CWnd@@UAAXH@Z", end_modal_loop),
    (MFC, "?BeginModalState@CWnd@@UAAXXZ", begin_modal_state),
    (MFC, "?EndModalState@CWnd@@UAAXXZ", end_modal_state),
    (MFC, "?OnFinalRelease@CWnd@@UAAXXZ", on_final_release),
    (MFC, "?PreSubclassWindow@CWnd@@UAAXXZ", ret0),
    (MFC, "?PostNcDestroy@CWnd@@MAAXXZ", ret0),
    (MFC, "?GetScrollBarCtrl@CWnd@@UBAPAVCScrollBar@@H@Z", ret0),
    (MFC, "?WinHelp@CWnd@@UAAXKI@Z", ret0),
    (MFC, "?DoDataExchange@CWnd@@MAAXPAVCDataExchange@@@Z", ret0),
    (MFC, "?PreTranslateMessage@CWnd@@UAAHPAUtagMSG@@@Z", ret0),
    (MFC, "?OnAmbientProperty@CWnd@@UAAHPAVCOleControlSite@@JPAUtagVARIANT@@@Z", ret0),
    (MFC, "?CheckAutoCenter@CWnd@@UAAHXZ", ret1),
    (MFC, "?IsFrameWnd@CWnd@@UBAHXZ", ret0),
    (MFC, "?SetOccDialogInfo@CWnd@@MAAHPAU_AFX_OCC_DIALOG_INFO@@@Z", ret0),
];
