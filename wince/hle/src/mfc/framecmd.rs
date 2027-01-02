//! CFrameWnd's command routing, keyboard accelerators, modal state, menu and title updates and window class, as in
//! the release mfcce400.dll (the rest of CFrameWnd is in frame.rs).

use super::cont::{api, core, done, seq, vcall, Step};
use super::frame::{active_view, top_level_frame};
use super::layout::*;
use super::msg::{cmd_target_on_cmd_msg, wnd_on_command};
use super::wndex::{is_descendant, set_menu, top_level_parent};
use super::wndmap::{from_handle_permanent, hwnd_of};
use super::{app, Args, Native, MFC};
use crate::emu::Emu;
use crate::{kernel, mem};

/// ?BeginModalState@CFrameWnd@@UAAXXZ: disables the other enabled top-level windows of the application.
fn begin_modal_state(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let depth = mem::r32(emu, this + FRAME_MODAL_STACK) + 1;
    mem::w32(emu, this + FRAME_MODAL_STACK, depth);
    if depth > 1 {
        return done(0);
    }
    let h = hwnd_of(emu, this);
    let top = top_level_parent(emu, h);
    let main = super::wndex::main_hwnd(emu);
    let mut h = core(emu, "GetWindow", &[main, GW_HWNDFIRST]);
    let mut list = Vec::new();
    while h != 0 {
        if core(emu, "IsWindowEnabled", &[h]) != 0 && from_handle_permanent(emu, h) != 0 && is_descendant(emu, top, h) {
            list.push(h);
        }
        h = core(emu, "GetWindow", &[h, GW_HWNDNEXT]);
    }
    disable_next(emu, this, list, Vec::new())
}

/// Windows answering WM_DISABLEMODAL with 0 are disabled and remembered in m_phWndDisable.
fn disable_next(emu: &mut Emu, this: u32, mut left: Vec<u32>, mut disabled: Vec<u32>) -> Step {
    let Some(h) = left.pop() else {
        if !disabled.is_empty() {
            let arr = kernel::heap_alloc(emu, 4 * (disabled.len() as u32 + 1), true);
            for (i, d) in disabled.iter().enumerate() {
                mem::w32(emu, arr + 4 * i as u32, *d);
            }
            mem::w32(emu, this + FRAME_DISABLED, arr);
        }
        return done(0);
    };
    api(emu, "SendMessageW", vec![h, WM_DISABLEMODAL, 0, 0], move |e, r| {
        if r == 0 {
            core(e, "EnableWindow", &[h, 0]);
            disabled.push(h);
        }
        disable_next(e, this, left, disabled)
    })
}

/// ?EndModalState@CFrameWnd@@UAAXXZ
fn end_modal_state(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let depth = mem::r32(emu, this + FRAME_MODAL_STACK);
    if depth == 0 {
        return done(0);
    }
    mem::w32(emu, this + FRAME_MODAL_STACK, depth - 1);
    let arr = mem::r32(emu, this + FRAME_DISABLED);
    if depth - 1 > 0 || arr == 0 {
        return done(0);
    }
    let mut p = arr;
    loop {
        let h = mem::r32(emu, p);
        if h == 0 {
            break;
        }
        if core(emu, "IsWindow", &[h]) != 0 {
            core(emu, "EnableWindow", &[h, 1]);
        }
        p += 4;
    }
    kernel::heap_free(emu, arr);
    mem::w32(emu, this + FRAME_DISABLED, 0);
    done(0)
}

/// ?DelayUpdateFrameMenu@CFrameWnd@@UAAXPAUHMENU__@@@Z
fn delay_update_frame_menu(emu: &mut Emu, a: &Args) -> Step {
    let [this, menu, _, _] = a.r;
    mem::w32(emu, this + FRAME_MENU_ALT, menu);
    let f = mem::r32(emu, this + FRAME_IDLE_FLAGS);
    mem::w32(emu, this + FRAME_IDLE_FLAGS, f | IDLE_MENU);
    done(0)
}

/// ?OnUpdateFrameMenu@CFrameWnd@@UAAXPAUHMENU__@@@Z: the given menu, else the document's, else the default.
fn on_update_frame_menu(emu: &mut Emu, a: &Args) -> Step {
    let [this, menu, _, _] = a.r;
    let set = move |e: &mut Emu, m: u32| {
        let m = if m != 0 { m } else { mem::r32(e, this + FRAME_MENU_DEFAULT) };
        let h = hwnd_of(e, this);
        set_menu(e, h, m);
        done(0)
    };
    if menu != 0 {
        return set(emu, menu);
    }
    vcall(emu, this, VT_GET_ACTIVE_DOCUMENT, &[], move |e, doc| {
        if doc == 0 {
            return set(e, 0);
        }
        vcall(e, doc, VT_DOC_GET_DEFAULT_MENU, &[], move |e, m| set(e, m))
    })
}

/// ?OnUpdateFrameTitle@CFrameWnd@@UAAXH@Z: with FWS_ADDTOTITLE, the title stays the frame's own (the built-in MFC
/// has no documents to add).
fn on_update_frame_title(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let h = hwnd_of(emu, this);
    if core(emu, "GetWindowLongW", &[h, GWL_STYLE]) & FWS_ADDTOTITLE == 0 {
        return done(0);
    }
    let title = mem::r32(emu, this + FRAME_TITLE);
    api(emu, "SetWindowTextW", vec![h, title], |_, _| done(0))
}

/// ?PostNcDestroy@CFrameWnd@@MAAXXZ: frames delete themselves.
fn post_nc_destroy(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    vcall(emu, this, VT_DELETING_DTOR, &[1], |_, _| done(0))
}

/// ?PreCreateWindow@CFrameWnd@@MAAHAAUtagCREATESTRUCTW@@@Z: the AfxFrameOrView class by default.
fn pre_create_window(emu: &mut Emu, a: &Args) -> Step {
    let cs = a.r[1];
    if mem::r32(emu, cs + CS_CLASS) == 0 {
        let class = super::wnd::frame_class(emu);
        mem::w32(emu, cs + CS_CLASS, class);
    }
    done(1)
}

/// _AfxIsComboBoxControl: a "combobox" window of the given CBS_ type.
fn is_combo(emu: &mut Emu, h: u32, ty: u32) -> bool {
    h != 0 && core(emu, "GetWindowLongW", &[h, GWL_STYLE]) & CBS_TYPE_MASK == ty && super::dialog::is_class(emu, h, "combobox")
}

/// AfxCancelModes: closes the list of a combo box that has the focus, unless the input goes to it.
pub fn cancel_modes(emu: &mut Emu, rcvr: u32) {
    let mut cancel = core(emu, "GetFocus", &[]);
    if cancel == 0 || cancel == rcvr {
        return;
    }
    if !is_combo(emu, cancel, CBS_DROPDOWNLIST) {
        cancel = core(emu, "GetParent", &[cancel]);
        if cancel == rcvr || !is_combo(emu, cancel, CBS_DROPDOWN) {
            return;
        }
    }
    if rcvr != 0 && core(emu, "GetWindowLongW", &[rcvr, GWL_STYLE]) & WS_CHILD != 0 {
        let desktop = core(emu, "GetDesktopWindow", &[]);
        if core(emu, "GetParent", &[rcvr]) == desktop {
            return;
        }
    }
    core(emu, "SendMessageW", &[cancel, CB_SHOWDROPDOWN, 0, 0]);
}

/// ?PreTranslateMessage@CFrameWnd@@UAAHPAUtagMSG@@@Z: keyboard accelerators.
fn pre_translate(emu: &mut Emu, a: &Args) -> Step {
    let [this, m, _, _] = a.r;
    let msg = mem::r32(emu, m + 4);
    if msg == WM_LBUTTONDOWN {
        let target = mem::r32(emu, m);
        cancel_modes(emu, target);
    }
    if !(WM_KEYDOWN..=WM_KEYLAST).contains(&msg) {
        return done(0);
    }
    vcall(emu, this, VT_GET_DEFAULT_ACCELERATOR, &[], move |e, accel| {
        if accel == 0 {
            return done(0);
        }
        let h = hwnd_of(e, this);
        api(e, "TranslateAcceleratorW", vec![h, accel, m], |_, r| done(u32::from(r != 0)))
    })
}

/// ?OnCmdMsg@CFrameWnd@@UAAHIHPAXPAUAFX_CMDHANDLERINFO@@@Z: the active view, the frame, then the application.
fn on_cmd_msg(emu: &mut Emu, a: &Args) -> Step {
    let [this, id, code, extra] = a.r;
    let info = a.get(emu, 4);
    let view = active_view(emu, this);
    let s = if view != 0 { vcall(emu, view, VT_ON_CMD_MSG, &[id, code, extra, info], |_, r| done(r)) } else { done(0) };
    seq(emu, s, move |e, r| {
        if r != 0 {
            return done(1);
        }
        let s = cmd_target_on_cmd_msg(e, this, id, code, extra, info);
        seq(e, s, move |e, r| {
            if r != 0 {
                return done(1);
            }
            let t = app(e);
            if t == 0 {
                return done(0);
            }
            vcall(e, t, VT_ON_CMD_MSG, &[id, code, extra, info], |_, r| done(u32::from(r != 0)))
        })
    })
}

/// ?OnCommand@CFrameWnd@@MAAHIJ@Z: in help mode a menu command asks for help; otherwise CWnd::OnCommand.
fn on_command(emu: &mut Emu, a: &Args) -> Step {
    let [this, wp, lp, _] = a.r;
    let id = wp & 0xffff;
    let top = top_level_frame(emu, this);
    let help = top != 0 && mem::r32(emu, top + FRAME_HELP_MODE) != 0;
    if help && lp == 0 && ![ID_HELP, ID_DEFAULT_HELP, ID_CONTEXT_HELP].contains(&id) {
        let h = hwnd_of(emu, this);
        return api(emu, "SendMessageW", vec![h, WM_COMMANDHELP, 0, HID_BASE_COMMAND + id], move |e, r| {
            if r != 0 {
                return done(1);
            }
            api(e, "SendMessageW", vec![h, WM_COMMAND, ID_DEFAULT_HELP, 0], |_, _| done(1))
        });
    }
    wnd_on_command(emu, this, wp, lp)
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (MFC, "?BeginModalState@CFrameWnd@@UAAXXZ", begin_modal_state),
    (MFC, "?EndModalState@CFrameWnd@@UAAXXZ", end_modal_state),
    (MFC, "?DelayUpdateFrameMenu@CFrameWnd@@UAAXPAUHMENU__@@@Z", delay_update_frame_menu),
    (MFC, "?OnUpdateFrameMenu@CFrameWnd@@UAAXPAUHMENU__@@@Z", on_update_frame_menu),
    (MFC, "?OnUpdateFrameTitle@CFrameWnd@@UAAXH@Z", on_update_frame_title),
    (MFC, "?PostNcDestroy@CFrameWnd@@MAAXXZ", post_nc_destroy),
    (MFC, "?PreCreateWindow@CFrameWnd@@MAAHAAUtagCREATESTRUCTW@@@Z", pre_create_window),
    (MFC, "?PreTranslateMessage@CFrameWnd@@UAAHPAUtagMSG@@@Z", pre_translate),
    (MFC, "?OnCmdMsg@CFrameWnd@@UAAHIHPAXPAUAFX_CMDHANDLERINFO@@@Z", on_cmd_msg),
    (MFC, "?OnCommand@CFrameWnd@@MAAHIJ@Z", on_command),
];
