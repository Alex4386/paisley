//! CFrameWnd's message map handlers (the entries in maps.rs), as in the release mfcce400.dll. Palette, help-mode,
//! control-bar and menu-popup handlers are left out: without help mode, control bars or command bar menus they
//! end in the default processing anyway.

use super::cont::{api, core, done, seq, vcall, Step};
use super::cstring;
use super::frame::{active_view, top_level_frame};
use super::framelayout::recalc_layout;
use super::layout::*;
use super::wnd::default_step;
use super::wndex::{get_menu, set_menu};
use super::wndmap::hwnd_of;
use super::{app, Args, Native, INTERNAL, MFC};
use crate::emu::Emu;
use crate::{kernel, mem};

/// WM_FLOATSTATUS / FS_SYNCACTIVE: asks a window whether it keeps its frame looking active.
const WM_FLOATSTATUS: u32 = 0x036D;
const FS_SYNCACTIVE: u32 = 0x0040;
/// CView::OnActivateView and OnActivateFrame.
const VT_VIEW_ON_ACTIVATE_VIEW: u32 = 0xcc;
const VT_VIEW_ON_ACTIVATE_FRAME: u32 = 0xd0;
/// CWinApp::SaveAllModified.
const VT_SAVE_ALL_MODIFIED: u32 = 0x88;
const HWND_BOTTOM: u32 = 1;

/// ?OnCreate@CFrameWnd@@IAAHPAUtagCREATESTRUCTW@@@Z: OnCreateHelper(lpcs, lpcs->lpCreateParams).
fn on_create(emu: &mut Emu, a: &Args) -> Step {
    let [this, cs, _, _] = a.r;
    let ctx = mem::r32(emu, cs + CS_CREATE_PARAMS);
    on_create_helper(emu, this, cs, ctx)
}

/// CFrameWnd::OnCreateHelper: the default creation, the client, the idle prompt, the layout.
fn on_create_helper(emu: &mut Emu, this: u32, cs: u32, ctx: u32) -> Step {
    let s = default_step(emu, this);
    seq(emu, s, move |e, r| {
        if r == u32::MAX {
            return done(u32::MAX);
        }
        vcall(e, this, VT_ON_CREATE_CLIENT, &[cs, ctx], move |e, ok| {
            if ok == 0 {
                return done(u32::MAX);
            }
            let h = hwnd_of(e, this);
            core(e, "PostMessageW", &[h, WM_SETMESSAGESTRING, AFX_IDS_IDLEMESSAGE, 0]);
            let s = recalc_layout(e, this);
            seq(e, s, |_, _| done(0))
        })
    })
}

/// ?OnCreateHelper@CFrameWnd@@IAAHPAUtagCREATESTRUCTW@@PAUCCreateContext@@@Z
fn on_create_helper_native(emu: &mut Emu, a: &Args) -> Step {
    on_create_helper(emu, a.r[0], a.r[1], a.r[2])
}

/// ?OnCreateClient@CFrameWnd@@MAAHPAUtagCREATESTRUCTW@@PAUCCreateContext@@@Z: a view only for a context that
/// names a view class, which the built-in MFC cannot create.
fn on_create_client(emu: &mut Emu, a: &Args) -> Step {
    let ctx = a.r[2];
    if ctx != 0 && mem::r32(emu, ctx + CTX_NEW_VIEW_CLASS) != 0 {
        super::warn(emu, "CFrameWnd::CreateView: views are not supported");
        return done(0);
    }
    done(1)
}

/// ?OnSize@CFrameWnd@@IAAXIHH@Z
fn on_size(emu: &mut Emu, a: &Args) -> Step {
    let [this, ty, _, _] = a.r;
    let s = default_step(emu, this);
    seq(emu, s, move |e, _| if ty != SIZE_MINIMIZED { recalc_layout(e, this) } else { done(0) })
}

/// OnDestroy: the default menu back, then CWnd::OnDestroy.
fn on_destroy(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let m = mem::r32(emu, this + FRAME_MENU_DEFAULT);
    let h = hwnd_of(emu, this);
    if m != 0 && get_menu(emu, h) != m {
        set_menu(emu, h, m);
    }
    let f = super::thunk(emu, "?OnDestroy@CWnd@@IAAXXZ");
    super::cont::call(emu, f, vec![this], |_, _| done(0))
}

/// OnClose: the close hook, the document, then for the main window the application's documents; DestroyWindow.
fn on_close(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let hook = mem::r32(emu, this + FRAME_CLOSE_PROC);
    let s = if hook != 0 { super::cont::call(emu, hook, vec![this], |_, r| done(r)) } else { done(1) };
    seq(emu, s, move |e, go| {
        if go == 0 {
            return done(0);
        }
        vcall(e, this, VT_GET_ACTIVE_DOCUMENT, &[], move |e, doc| {
            let s = if doc != 0 { vcall(e, doc, VT_DOC_CAN_CLOSE_FRAME, &[this], |_, r| done(r)) } else { done(1) };
            seq(e, s, move |e, go| {
                if go == 0 {
                    return done(0);
                }
                let t = app(e);
                if t == 0 || mem::r32(e, t + TH_MAIN_WND) != this {
                    return vcall(e, this, VT_DESTROY_WINDOW, &[], |_, _| done(0));
                }
                let s = if doc == 0 { vcall(e, t, VT_SAVE_ALL_MODIFIED, &[], |_, r| done(r)) } else { done(1) };
                seq(e, s, move |e, go| if go == 0 { done(0) } else { hide_and_destroy(e, this) })
            })
        })
    })
}

/// CWinApp::HideApplication (the main window hidden and sent to the bottom), then DestroyWindow.
fn hide_and_destroy(emu: &mut Emu, this: u32) -> Step {
    let h = hwnd_of(emu, this);
    api(emu, "ShowWindow", vec![h, SW_HIDE], move |e, _| {
        let swp = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        api(e, "SetWindowPos", vec![h, HWND_BOTTOM, 0, 0, 0, 0, swp], move |e, _| {
            vcall(e, this, VT_DESTROY_WINDOW, &[], |_, _| done(0))
        })
    })
}

/// OnSetFocus: to the active view, else the default.
fn on_set_focus(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let view = active_view(emu, this);
    if view == 0 {
        return default_step(emu, this);
    }
    let h = hwnd_of(emu, view);
    api(emu, "SetFocus", vec![h], |_, _| done(0))
}

/// OnEraseBkgnd: nothing to erase under a view.
fn on_erase_bkgnd(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    if active_view(emu, this) != 0 {
        return done(1);
    }
    default_step(emu, this)
}

/// OnActivate(nState, pWndOther, bMinimized): whether the top-level frame stays active, the active view told.
fn on_activate(emu: &mut Emu, a: &Args) -> Step {
    let [this, state, other, minimized] = a.r;
    let h = hwnd_of(emu, this);
    let top = if core(emu, "GetWindowLongW", &[h, GWL_STYLE]) & WS_CHILD != 0 { this } else { top_level_frame(emu, this) };
    let active = if state == WA_INACTIVE { other } else { this };
    let stay = if top == active {
        done(1)
    } else if active != 0 && top_level_frame(emu, active) == top {
        let ha = hwnd_of(emu, active);
        api(emu, "SendMessageW", vec![ha, WM_FLOATSTATUS, FS_SYNCACTIVE, 0], |_, r| done(u32::from(r != 0)))
    } else {
        done(0)
    };
    seq(emu, stay, move |e, stay| {
        if top != 0 {
            let f = mem::r32(e, top + WND_FLAGS) & !WF_STAYACTIVE;
            mem::w32(e, top + WND_FLAGS, if stay != 0 { f | WF_STAYACTIVE } else { f });
        }
        let view = active_view(e, this);
        if view == 0 {
            return default_step(e, this);
        }
        let s = if state != WA_INACTIVE && minimized == 0 {
            vcall(e, view, VT_VIEW_ON_ACTIVATE_VIEW, &[1, view, view], |_, _| done(0))
        } else {
            done(0)
        };
        seq(e, s, move |e, _| {
            vcall(e, view, VT_VIEW_ON_ACTIVATE_FRAME, &[state, this], move |e, _| default_step(e, this))
        })
    })
}

/// OnEnable(bEnable): a top-level frame disabled by a modal window disables its other windows too.
fn on_enable(emu: &mut Emu, a: &Args) -> Step {
    let [this, enable, _, _] = a.r;
    let h = hwnd_of(emu, this);
    let flags = mem::r32(emu, this + WND_FLAGS);
    if enable != 0 && flags & WF_STAYDISABLED != 0 {
        core(emu, "EnableWindow", &[h, 0]);
        return api(emu, "SetFocus", vec![0], |_, _| done(0));
    }
    if core(emu, "GetParent", &[h]) != 0 {
        return done(0);
    }
    if enable == 0 {
        if mem::r32(emu, this + FRAME_MODAL_STACK) != 0 {
            return done(0);
        }
        mem::w32(emu, this + WND_FLAGS, flags | WF_MODALDISABLE);
        return vcall(emu, this, VT_BEGIN_MODAL_STATE, &[], |_, _| done(0));
    }
    if flags & WF_MODALDISABLE == 0 {
        return done(0);
    }
    mem::w32(emu, this + WND_FLAGS, flags & !WF_MODALDISABLE);
    vcall(emu, this, VT_END_MODAL_STATE, &[], move |e, _| {
        if core(e, "GetActiveWindow", &[]) != h {
            return done(0);
        }
        api(e, "SendMessageW", vec![h, WM_ACTIVATE, WA_ACTIVE, 0], |_, _| done(0))
    })
}

/// OnIdleUpdateCmdUI: the delayed menu, title and layout updates.
fn on_idle_update_cmd_ui(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let flags = mem::r32(emu, this + FRAME_IDLE_FLAGS);
    let alt = mem::r32(emu, this + FRAME_MENU_ALT);
    let s = if flags & IDLE_MENU != 0 { vcall(emu, this, VT_ON_UPDATE_FRAME_MENU, &[alt], |_, _| done(0)) } else { done(0) };
    seq(emu, s, move |e, _| {
        let flags = mem::r32(e, this + FRAME_IDLE_FLAGS);
        let s = if flags & IDLE_TITLE != 0 { vcall(e, this, VT_ON_UPDATE_FRAME_TITLE, &[1], |_, _| done(0)) } else { done(0) };
        seq(e, s, move |e, _| {
            let flags = mem::r32(e, this + FRAME_IDLE_FLAGS);
            let s = if flags & IDLE_LAYOUT != 0 {
                vcall(e, this, VT_RECALC_LAYOUT, &[flags & IDLE_NOTIFY], move |e, _| {
                    let h = hwnd_of(e, this);
                    api(e, "UpdateWindow", vec![h], |_, _| done(0))
                })
            } else {
                done(0)
            };
            seq(e, s, move |e, _| {
                mem::w32(e, this + FRAME_IDLE_FLAGS, 0);
                done(0)
            })
        })
    })
}

/// OnSetMessageString(nID, lpsz): the prompt into the message bar; the previous ID.
fn on_set_message_string(emu: &mut Emu, a: &Args) -> Step {
    let [this, id, text, _] = a.r;
    let last = mem::r32(emu, this + FRAME_ID_LAST_MESSAGE);
    let flags = mem::r32(emu, this + WND_FLAGS);
    mem::w32(emu, this + WND_FLAGS, flags & !WF_NOPOPMSG);
    let finish = move |e: &mut Emu| {
        mem::w32(e, this + FRAME_ID_TRACKING, id);
        mem::w32(e, this + FRAME_ID_LAST_MESSAGE, id);
        done(last)
    };
    vcall(emu, this, VT_GET_MESSAGE_BAR, &[], move |e, bar| {
        if bar == 0 {
            return finish(e);
        }
        let s = kernel::heap_alloc(e, 4, true);
        cstring::init(e, s);
        let got = if text != 0 || id == 0 {
            done(text)
        } else {
            vcall(e, this, VT_GET_MESSAGE_STRING, &[id, s], move |e, _| done(mem::r32(e, s)))
        };
        seq(e, got, move |e, p| {
            let hb = hwnd_of(e, bar);
            api(e, "SetWindowTextW", vec![hb, p], move |e, _| {
                cstring::release(e, s);
                kernel::heap_free(e, s);
                let pf = super::frame::parent_frame(e, bar);
                if pf != 0 {
                    mem::w32(e, pf + FRAME_ID_TRACKING, id);
                    mem::w32(e, pf + FRAME_ID_LAST_MESSAGE, id);
                }
                finish(e)
            })
        })
    })
}

/// OnPopMessageString: WM_SETMESSAGESTRING unless a message is pinned.
fn on_pop_message_string(emu: &mut Emu, a: &Args) -> Step {
    let [this, wp, lp, _] = a.r;
    if mem::r32(emu, this + WND_FLAGS) & WF_NOPOPMSG != 0 {
        return done(0);
    }
    let h = hwnd_of(emu, this);
    api(emu, "SendMessageW", vec![h, WM_SETMESSAGESTRING, wp, lp], |_, r| done(r))
}

/// OnHelpPromptAddr: &m_dwPromptContext.
fn on_help_prompt_addr(_: &mut Emu, a: &Args) -> Step {
    done(a.r[0] + FRAME_PROMPT_CONTEXT)
}

/// OnHScroll / OnVScroll: the current message passed on to the active view.
fn forward_scroll(emu: &mut Emu, this: u32, msg: u32) -> Step {
    let view = active_view(emu, this);
    if view == 0 {
        return done(0);
    }
    let t = super::tid(emu);
    let [_, _, wp, lp] = emu.mfc.last_sent.get(&t).copied().unwrap_or_default();
    let h = hwnd_of(emu, view);
    api(emu, "SendMessageW", vec![h, msg, wp, lp], |_, _| done(0))
}

fn on_hscroll(emu: &mut Emu, a: &Args) -> Step {
    forward_scroll(emu, a.r[0], WM_HSCROLL)
}

fn on_vscroll(emu: &mut Emu, a: &Args) -> Step {
    forward_scroll(emu, a.r[0], WM_VSCROLL)
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (MFC, "?OnCreate@CFrameWnd@@IAAHPAUtagCREATESTRUCTW@@@Z", on_create),
    (MFC, "?OnCreateHelper@CFrameWnd@@IAAHPAUtagCREATESTRUCTW@@PAUCCreateContext@@@Z", on_create_helper_native),
    (MFC, "?OnCreateClient@CFrameWnd@@MAAHPAUtagCREATESTRUCTW@@PAUCCreateContext@@@Z", on_create_client),
    (MFC, "?OnSize@CFrameWnd@@IAAXIHH@Z", on_size),
    (INTERNAL, "frame:OnDestroy", on_destroy),
    (INTERNAL, "frame:OnClose", on_close),
    (INTERNAL, "frame:OnSetFocus", on_set_focus),
    (INTERNAL, "frame:OnEraseBkgnd", on_erase_bkgnd),
    (INTERNAL, "frame:OnActivate", on_activate),
    (INTERNAL, "frame:OnEnable", on_enable),
    (INTERNAL, "frame:OnIdleUpdateCmdUI", on_idle_update_cmd_ui),
    (INTERNAL, "frame:OnSetMessageString", on_set_message_string),
    (INTERNAL, "frame:OnPopMessageString", on_pop_message_string),
    (INTERNAL, "frame:OnHelpPromptAddr", on_help_prompt_addr),
    (INTERNAL, "frame:OnHScroll", on_hscroll),
    (INTERNAL, "frame:OnVScroll", on_vscroll),
];
