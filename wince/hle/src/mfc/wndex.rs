//! CWnd members that wrap coredll (window text, focus, enable state, styles, rectangles, dialog items), the window
//! tree helpers MFC builds on (GetTopLevelParent, GetSafeOwner_, SendMessageToDescendants, AfxIsDescendant), the
//! CE menu slot (wce_GetMenu / wce_SetMenu), AfxGetThread, AfxRegisterClass and CRect::InflateRect. A CWnd with an
//! OLE control site would route these through the site; the built-in MFC never creates sites.

use super::cont::{api, core, done, seq, Step};
use super::cstring;
use super::layout::*;
use super::wndmap::{detach_wnd, from_handle_permanent, hwnd_of, wnd_from_handle};
use super::{app, Args, Native, MFC};
use crate::emu::Emu;
use crate::mem;

/// AfxGetParentOwner: the parent of a child window, else the owner.
pub fn parent_owner(emu: &mut Emu, h: u32) -> u32 {
    if core(emu, "GetWindowLongW", &[h, GWL_STYLE]) & WS_CHILD != 0 {
        core(emu, "GetParent", &[h])
    } else {
        core(emu, "GetWindow", &[h, GW_OWNER])
    }
}

/// CWnd::GetTopLevelParent as a handle (0 for no window).
pub fn top_level_parent(emu: &mut Emu, h: u32) -> u32 {
    if h == 0 {
        return 0;
    }
    let mut top = h;
    loop {
        let p = parent_owner(emu, top);
        if p == 0 {
            return top;
        }
        top = p;
    }
}

/// AfxIsDescendant: whether `child` is `parent` or below it through parents and owners.
pub fn is_descendant(emu: &mut Emu, parent: u32, mut child: u32) -> bool {
    while child != 0 {
        if child == parent {
            return true;
        }
        child = parent_owner(emu, child);
    }
    false
}

/// The application's main window handle (AfxGetMainWnd()->GetSafeHwnd()).
pub fn main_hwnd(emu: &mut Emu) -> u32 {
    let a = app(emu);
    let main = if a != 0 { mem::r32(emu, a + TH_MAIN_WND) } else { 0 };
    hwnd_of(emu, main)
}

/// CWnd::GetSafeOwner_(hParent, pWndTop): the owner a modal window should use; when pWndTop is given, the
/// top-level window it disables (if any) goes there.
pub fn safe_owner(emu: &mut Emu, parent: u32, top_out: u32) -> Step {
    let mut h = if parent != 0 { parent } else { main_hwnd(emu) };
    while h != 0 && core(emu, "GetWindowLongW", &[h, GWL_STYLE]) & WS_CHILD != 0 {
        h = core(emu, "GetParent", &[h]);
    }
    let mut top = h;
    while top != 0 {
        let p = core(emu, "GetParent", &[top]);
        if p == 0 {
            break;
        }
        top = p;
    }
    if top_out == 0 {
        return done(h);
    }
    if top != 0 && top != h && core(emu, "IsWindowEnabled", &[top]) != 0 {
        mem::w32(emu, top_out, top);
        return api(emu, "EnableWindow", vec![top, 0], move |_, _| done(h));
    }
    mem::w32(emu, top_out, 0);
    done(h)
}

/// CWnd::SendMessageToDescendants: every child (recursively with `deep`); only permanent CWnds with `only_perm`.
pub fn send_to_descendants(emu: &mut Emu, h: u32, msg: u32, wp: u32, lp: u32, deep: bool, only_perm: bool) -> Step {
    let first = core(emu, "GetWindow", &[h, GW_CHILD]);
    send_from(emu, first, msg, wp, lp, deep, only_perm)
}

fn send_from(emu: &mut Emu, child: u32, msg: u32, wp: u32, lp: u32, deep: bool, only_perm: bool) -> Step {
    if child == 0 {
        return done(0);
    }
    let sent = if only_perm {
        let w = from_handle_permanent(emu, child);
        if w != 0 { super::wnd::afx_call_wnd_proc(emu, w, child, msg, wp, lp) } else { done(0) }
    } else {
        api(emu, "SendMessageW", vec![child, msg, wp, lp], |_, r| done(r))
    };
    seq(emu, sent, move |e, _| {
        let below = if deep && core(e, "GetWindow", &[child, GW_CHILD]) != 0 {
            send_to_descendants(e, child, msg, wp, lp, deep, only_perm)
        } else {
            done(0)
        };
        seq(e, below, move |e, _| {
            let next = core(e, "GetWindow", &[child, GW_HWNDNEXT]);
            send_from(e, next, msg, wp, lp, deep, only_perm)
        })
    })
}

/// ?SendMessageToDescendants@CWnd@@SAXPAUHWND__@@IIJHH@Z (hWnd, message, wParam, lParam, bDeep, bOnlyPerm)
fn send_message_to_descendants(emu: &mut Emu, a: &Args) -> Step {
    let (deep, perm) = (a.get(emu, 4) != 0, a.get(emu, 5) != 0);
    send_to_descendants(emu, a.r[0], a.r[1], a.r[2], a.r[3], deep, perm)
}

/// ?GetTopLevelParent@CWnd@@QBAPAV1@XZ
fn get_top_level_parent(emu: &mut Emu, a: &Args) -> Step {
    let h = hwnd_of(emu, a.r[0]);
    let top = top_level_parent(emu, h);
    done(wnd_from_handle(emu, top))
}

/// ?ActivateTopParent@CWnd@@QAAXXZ: activates the top-level parent unless the active window is this or inside it.
fn activate_top_parent(emu: &mut Emu, a: &Args) -> Step {
    let h = hwnd_of(emu, a.r[0]);
    let top = top_level_parent(emu, h);
    let active = core(emu, "GetActiveWindow", &[]);
    if active != 0 && (active == h || core(emu, "IsChild", &[active, h]) != 0) {
        return done(0);
    }
    api(emu, "SetActiveWindow", vec![top], |_, _| done(0))
}

/// ?GetSafeOwner_@CWnd@@SAPAUHWND__@@PAU2@PAPAU2@@Z (hParent, pWndTop)
fn get_safe_owner(emu: &mut Emu, a: &Args) -> Step {
    safe_owner(emu, a.r[0], a.r[1])
}

/// ?FromHandlePermanent@CWnd@@SAPAV1@PAUHWND__@@@Z
fn from_handle_perm(emu: &mut Emu, a: &Args) -> Step {
    done(from_handle_permanent(emu, a.r[0]))
}

/// ?Detach@CWnd@@QAAPAUHWND__@@XZ
fn detach(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let h = if hwnd_of(emu, this) != 0 { detach_wnd(emu, this) } else { 0 };
    mem::w32(emu, this + WND_CTRL_SITE, 0);
    done(h)
}

/// ?EnableWindow@CWnd@@QAAHH@Z
fn enable_window(emu: &mut Emu, a: &Args) -> Step {
    let h = hwnd_of(emu, a.r[0]);
    api(emu, "EnableWindow", vec![h, a.r[1]], |_, r| done(r))
}

/// ?IsWindowEnabled@CWnd@@QBAHXZ
fn is_window_enabled(emu: &mut Emu, a: &Args) -> Step {
    let h = hwnd_of(emu, a.r[0]);
    done(core(emu, "IsWindowEnabled", &[h]))
}

/// ?SetFocus@CWnd@@QAAPAV1@XZ: the window that had the focus.
fn set_focus(emu: &mut Emu, a: &Args) -> Step {
    let h = hwnd_of(emu, a.r[0]);
    api(emu, "SetFocus", vec![h], |e, old| done(wnd_from_handle(e, old)))
}

/// ?GetDlgItem@CWnd@@QBAPAV1@H@Z
fn get_dlg_item(emu: &mut Emu, a: &Args) -> Step {
    let h = hwnd_of(emu, a.r[0]);
    let item = core(emu, "GetDlgItem", &[h, a.r[1]]);
    done(wnd_from_handle(emu, item))
}

/// ?SetWindowTextW@CWnd@@QAAXPBG@Z
fn set_window_text(emu: &mut Emu, a: &Args) -> Step {
    let h = hwnd_of(emu, a.r[0]);
    api(emu, "SetWindowTextW", vec![h, a.r[1]], |_, _| done(0))
}

/// ?GetWindowTextW@CWnd@@QBAXAAVCString@@@Z (this, rString)
fn get_window_text_string(emu: &mut Emu, a: &Args) -> Step {
    let [this, s, _, _] = a.r;
    let h = hwnd_of(emu, this);
    api(emu, "GetWindowTextLengthW", vec![h], move |e, n| {
        let buf = cstring::buffer(e, s, n);
        api(e, "GetWindowTextW", vec![h, buf, n + 1], move |e, _| {
            let d = mem::r32(e, s);
            let len = super::wunits(e, d).len() as u32;
            if len != 0 || cstring::len(e, s) != 0 {
                mem::w32(e, d - 8, len);
                mem::w16(e, d + 2 * len, 0);
            }
            done(0)
        })
    })
}

/// ?MoveWindow@CWnd@@QAAXHHHHH@Z (this, x, y, nWidth, nHeight, bRepaint)
fn move_window(emu: &mut Emu, a: &Args) -> Step {
    let h = hwnd_of(emu, a.r[0]);
    let (cy, repaint) = (a.get(emu, 4), a.get(emu, 5));
    api(emu, "MoveWindow", vec![h, a.r[1], a.r[2], a.r[3], cy, repaint], |_, _| done(0))
}

/// CWnd::ModifyStyle(hWnd, nStyleOffset, dwRemove, dwAdd, nFlags): TRUE if the style changed.
pub fn modify_style_of(emu: &mut Emu, h: u32, index: u32, remove: u32, add: u32, flags: u32) -> Step {
    let style = core(emu, "GetWindowLongW", &[h, index]);
    let new = (style & !remove) | add;
    if style == new {
        return done(0);
    }
    core(emu, "SetWindowLongW", &[h, index, new]);
    if flags == 0 {
        return done(1);
    }
    let swp = SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | flags;
    api(emu, "SetWindowPos", vec![h, 0, 0, 0, 0, 0, swp], |_, _| done(1))
}

/// ?ModifyStyle@CWnd@@QAAHKKI@Z (this, dwRemove, dwAdd, nFlags)
fn modify_style(emu: &mut Emu, a: &Args) -> Step {
    let h = hwnd_of(emu, a.r[0]);
    modify_style_of(emu, h, GWL_STYLE, a.r[1], a.r[2], a.r[3])
}

/// ?ModifyStyle@CWnd@@SAHPAUHWND__@@KKI@Z (hWnd, dwRemove, dwAdd, nFlags)
fn modify_style_static(emu: &mut Emu, a: &Args) -> Step {
    modify_style_of(emu, a.r[0], GWL_STYLE, a.r[1], a.r[2], a.r[3])
}

/// Swaps a rectangle's left and right (mirrored WS_EX_LAYOUTRTL windows).
fn swap_left_right(emu: &mut Emu, r: u32) {
    let (l, rt) = (mem::r32(emu, r), mem::r32(emu, r + 8));
    mem::w32(emu, r, rt);
    mem::w32(emu, r + 8, l);
}

fn map_rect(emu: &mut Emu, a: &Args, f: &str) -> Step {
    let [this, r, _, _] = a.r;
    let h = hwnd_of(emu, this);
    core(emu, f, &[h, r]);
    core(emu, f, &[h, r + 8]);
    if core(emu, "GetWindowLongW", &[h, GWL_EXSTYLE]) & WS_EX_LAYOUTRTL != 0 {
        swap_left_right(emu, r);
    }
    done(0)
}

/// ?ClientToScreen@CWnd@@QBAXPAUtagRECT@@@Z
fn client_to_screen(emu: &mut Emu, a: &Args) -> Step {
    map_rect(emu, a, "ClientToScreen")
}

/// ?ScreenToClient@CWnd@@QBAXPAUtagRECT@@@Z
fn screen_to_client(emu: &mut Emu, a: &Args) -> Step {
    map_rect(emu, a, "ScreenToClient")
}

/// wce_GetMenu: CE windows have no menu of their own; MFC keeps it in the CWnd.
pub fn get_menu(emu: &mut Emu, h: u32) -> u32 {
    let w = wnd_from_handle(emu, h);
    if w == 0 { 0 } else { mem::r32(emu, w + WND_MENU) }
}

/// wce_SetMenu.
pub fn set_menu(emu: &mut Emu, h: u32, menu: u32) -> u32 {
    let w = wnd_from_handle(emu, h);
    if w == 0 {
        return 0;
    }
    mem::w32(emu, w + WND_MENU, menu);
    1
}

/// ?wce_GetMenu@@YAPAUHMENU__@@PAUHWND__@@@Z
fn wce_get_menu(emu: &mut Emu, a: &Args) -> Step {
    done(get_menu(emu, a.r[0]))
}

/// ?wce_SetMenu@@YAHPAUHWND__@@PAUHMENU__@@@Z
fn wce_set_menu(emu: &mut Emu, a: &Args) -> Step {
    done(set_menu(emu, a.r[0], a.r[1]))
}

/// ?AfxGetThread@@YAPAVCWinThread@@XZ: the built-in MFC keeps no per-thread CWinThread, so the application.
fn afx_get_thread(emu: &mut Emu, _: &Args) -> Step {
    done(app(emu))
}

/// ?AfxRegisterClass@@YAHPAUtagWNDCLASSW@@@Z: registers unless the class exists.
fn afx_register_class(emu: &mut Emu, a: &Args) -> Step {
    let wc = a.r[0];
    let (hinst, name) = (mem::r32(emu, wc + WNDCLASS_HINSTANCE), mem::r32(emu, wc + WNDCLASS_NAME));
    let tmp = crate::kernel::heap_alloc(emu, SIZEOF_WNDCLASSW, true);
    let found = core(emu, "GetClassInfoW", &[hinst, name, tmp]) != 0;
    crate::kernel::heap_free(emu, tmp);
    if found {
        return done(1);
    }
    done(u32::from(core(emu, "RegisterClassW", &[wc]) & 0xffff != 0))
}

/// ?InflateRect@CRect@@QAAXHHHH@Z (this, l, t, r, b)
fn inflate_rect(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let b = a.get(emu, 4);
    for (off, d, grow) in [(0, a.r[1], false), (4, a.r[2], false), (8, a.r[3], true), (12, b, true)] {
        let v = mem::r32(emu, this + off);
        mem::w32(emu, this + off, if grow { v.wrapping_add(d) } else { v.wrapping_sub(d) });
    }
    done(0)
}

/// CWnd::IsDialogMessage with no OLE control container: ::IsDialogMessage.
pub fn is_dialog_message(emu: &mut Emu, this: u32, m: u32) -> Step {
    let h = hwnd_of(emu, this);
    api(emu, "IsDialogMessageW", vec![h, m], |_, r| done(r))
}

/// CWnd::PreTranslateInput: keyboard and mouse messages through IsDialogMessage.
pub fn pre_translate_input(emu: &mut Emu, this: u32, m: u32) -> Step {
    let msg = mem::r32(emu, m + 4);
    if (WM_KEYDOWN..=WM_KEYLAST).contains(&msg) || (WM_MOUSEMOVE..=WM_MOUSELAST).contains(&msg) {
        return is_dialog_message(emu, this, m);
    }
    done(0)
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (MFC, "?SendMessageToDescendants@CWnd@@SAXPAUHWND__@@IIJHH@Z", send_message_to_descendants),
    (MFC, "?GetTopLevelParent@CWnd@@QBAPAV1@XZ", get_top_level_parent),
    (MFC, "?ActivateTopParent@CWnd@@QAAXXZ", activate_top_parent),
    (MFC, "?GetSafeOwner_@CWnd@@SAPAUHWND__@@PAU2@PAPAU2@@Z", get_safe_owner),
    (MFC, "?FromHandlePermanent@CWnd@@SAPAV1@PAUHWND__@@@Z", from_handle_perm),
    (MFC, "?Detach@CWnd@@QAAPAUHWND__@@XZ", detach),
    (MFC, "?EnableWindow@CWnd@@QAAHH@Z", enable_window),
    (MFC, "?IsWindowEnabled@CWnd@@QBAHXZ", is_window_enabled),
    (MFC, "?SetFocus@CWnd@@QAAPAV1@XZ", set_focus),
    (MFC, "?GetDlgItem@CWnd@@QBAPAV1@H@Z", get_dlg_item),
    (MFC, "?SetWindowTextW@CWnd@@QAAXPBG@Z", set_window_text),
    (MFC, "?GetWindowTextW@CWnd@@QBAXAAVCString@@@Z", get_window_text_string),
    (MFC, "?MoveWindow@CWnd@@QAAXHHHHH@Z", move_window),
    (MFC, "?ModifyStyle@CWnd@@QAAHKKI@Z", modify_style),
    (MFC, "?ModifyStyle@CWnd@@SAHPAUHWND__@@KKI@Z", modify_style_static),
    (MFC, "?ClientToScreen@CWnd@@QBAXPAUtagRECT@@@Z", client_to_screen),
    (MFC, "?ScreenToClient@CWnd@@QBAXPAUtagRECT@@@Z", screen_to_client),
    (MFC, "?wce_GetMenu@@YAPAUHMENU__@@PAUHWND__@@@Z", wce_get_menu),
    (MFC, "?wce_SetMenu@@YAHPAUHWND__@@PAUHMENU__@@@Z", wce_set_menu),
    (MFC, "?AfxGetThread@@YAPAVCWinThread@@XZ", afx_get_thread),
    (MFC, "?AfxRegisterClass@@YAHPAUtagWNDCLASSW@@@Z", afx_register_class),
    (MFC, "?InflateRect@CRect@@QAAXHHHH@Z", inflate_rect),
];
