//! CFrameWnd as the release mfcce400.dll implements it: construction, LoadFrame / Create,
//! the active view and document, the message bar. Command routing, accelerators, modal state and menus are in
//! framecmd.rs, the layout code (RecalcLayout, RepositionBars, NegotiateBorderSpace) in framelayout.rs, the message
//! map handlers in framemsg.rs.
//!
//! The built-in MFC has no document/view architecture of its own: a frame's active view is whatever the
//! application put in m_pViewActive, and CreateView is not supported.

use super::cont::{api, call, core, done, pure_vcall, seq, vcall, Step};
use super::cstring;
use super::data::{MODULE_STATE, RECT_DEFAULT, VT_FRAMEWND, VT_PTRLIST};
use super::layout::*;
use super::wndex::{get_menu, pre_translate_input, send_to_descendants, top_level_parent};
use super::wndmap::{construct_cwnd, from_handle_permanent, hwnd_of, wnd_from_handle};
use super::{addr, thunk, Args, Native, INTERNAL, MFC};
use crate::emu::Emu;
use crate::{kernel, mem};

const WS_MINIMIZE: u32 = 0x2000_0000;

fn resource_handle(emu: &mut Emu) -> u32 {
    let ms = addr(emu, MODULE_STATE);
    mem::r32(emu, ms + MS_HRES)
}

fn instance_handle(emu: &mut Emu) -> u32 {
    let ms = addr(emu, MODULE_STATE);
    mem::r32(emu, ms + MS_HINST)
}

/// ??0CFrameWnd@@QAA@XZ
fn ctor(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let ms = addr(emu, MODULE_STATE);
    let vt = addr(emu, VT_FRAMEWND);
    construct_cwnd(emu, this, vt, ms);
    mem::fill(emu, this + SIZEOF_CWND, (SIZEOF_CFRAMEWND - SIZEOF_CWND) as usize, 0);
    let list = this + FRAME_CONTROL_BARS;
    let list_vt = addr(emu, VT_PTRLIST);
    mem::w32(emu, list, list_vt);
    mem::w32(emu, list + LIST_BLOCK_SIZE, 10);
    cstring::init(emu, this + FRAME_TITLE);
    mem::w32(emu, this + FRAME_AUTO_MENU_ENABLE, 1);
    mem::w32(emu, this + FRAME_WINDOW, u32::MAX);
    mem::w32(emu, this + FRAME_SHOW_DELAY, u32::MAX);
    mem::w32(emu, this + FRAME_SELF, this);
    done(this)
}

/// ??1CFrameWnd@@UAA@XZ
fn dtor(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let vt = addr(emu, VT_FRAMEWND);
    mem::w32(emu, this, vt);
    let disabled = mem::r32(emu, this + FRAME_DISABLED);
    if disabled != 0 {
        kernel::heap_free(emu, disabled);
        mem::w32(emu, this + FRAME_DISABLED, 0);
    }
    cstring::release(emu, this + FRAME_TITLE);
    super::wndmap::dtor(emu, a)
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

/// CWnd::GetParentFrame: the nearest frame above the window.
pub fn parent_frame(emu: &mut Emu, wnd: u32) -> u32 {
    let mut h = hwnd_of(emu, wnd);
    if h == 0 {
        return 0;
    }
    loop {
        h = core(emu, "GetParent", &[h]);
        if h == 0 {
            return 0;
        }
        let p = wnd_from_handle(emu, h);
        if p != 0 && pure_vcall(emu, p, VT_IS_FRAME_WND, &[]) != 0 {
            return p;
        }
    }
}

/// CWnd::GetTopLevelFrame.
pub fn top_level_frame(emu: &mut Emu, wnd: u32) -> u32 {
    if wnd == 0 || hwnd_of(emu, wnd) == 0 {
        return 0;
    }
    let mut f = if pure_vcall(emu, wnd, VT_IS_FRAME_WND, &[]) != 0 { wnd } else { parent_frame(emu, wnd) };
    while f != 0 {
        let up = parent_frame(emu, f);
        if up == 0 {
            break;
        }
        f = up;
    }
    f
}

/// ?GetTopLevelFrame@CWnd@@QBAPAVCFrameWnd@@XZ
fn get_top_level_frame(emu: &mut Emu, a: &Args) -> Step {
    done(top_level_frame(emu, a.r[0]))
}

/// ?GetParentFrame@CWnd@@QBAPAVCFrameWnd@@XZ
fn get_parent_frame(emu: &mut Emu, a: &Args) -> Step {
    done(parent_frame(emu, a.r[0]))
}

/// CFrameWnd::Create(lpszClassName, lpszWindowName, dwStyle, rect, pParentWnd, lpszMenuName, dwExStyle, pContext).
fn create_frame(emu: &mut Emu, this: u32, class: u32, name: u32, style: u32, rect: u32, parent: u32, menu: u32, ex: u32, ctx: u32) -> Step {
    mem::w32(emu, this + FRAME_MENU_NAME, menu);
    let title = if name != 0 { super::wunits(emu, name) } else { Vec::new() };
    cstring::set(emu, this + FRAME_TITLE, &title);
    let r: Vec<i32> = (0..4).map(|i| mem::r32(emu, rect + 4 * i) as i32).collect();
    let hparent = hwnd_of(emu, parent);
    let pos = [r[0], r[1], r[2].wrapping_sub(r[0]), r[3].wrapping_sub(r[1])];
    let name = if name != 0 { mem::r32(emu, this + FRAME_TITLE) } else { 0 };
    let s = super::wnd::create_window(emu, this, [ex, class, name, style], pos, hparent, 0, ctx);
    seq(emu, s, move |e, ok| {
        if ok == 0 {
            return done(0);
        }
        if menu != 0 {
            let hinst = resource_handle(e);
            let icon = core(e, "LoadImageW", &[hinst, menu, IMAGE_ICON, SMALL_ICON_SIZE, SMALL_ICON_SIZE, 0]);
            if icon != 0 {
                let h = hwnd_of(e, this);
                core(e, "PostMessageW", &[h, WM_SETICON, ICON_SMALL, icon]);
            }
        }
        done(1)
    })
}

/// ?Create@CFrameWnd@@QAAHPBG0KABUtagRECT@@PAVCWnd@@0KPAUCCreateContext@@@Z
fn create(emu: &mut Emu, a: &Args) -> Step {
    let [this, class, name, style] = a.r;
    let (rect, parent, menu, ex, ctx) = (a.get(emu, 4), a.get(emu, 5), a.get(emu, 6), a.get(emu, 7), a.get(emu, 8));
    create_frame(emu, this, class, name, style, rect, parent, menu, ex, ctx)
}

/// CFrameWnd::GetIconWndClass: a class like PreCreateWindow's with the frame's icon (0 to keep the default).
fn icon_wnd_class(emu: &mut Emu, this: u32, style: u32, id: u32) -> Step {
    let hres = resource_handle(emu);
    let icon = core(emu, "LoadIconW", &[hres, id & 0xffff]);
    if icon == 0 {
        return done(0);
    }
    let cs = kernel::heap_alloc(emu, SIZEOF_CREATESTRUCTW, true);
    mem::w32(emu, cs + CS_STYLE, style);
    vcall(emu, this, VT_PRE_CREATE_WINDOW, &[cs], move |e, _| {
        let class = mem::r32(e, cs + CS_CLASS);
        kernel::heap_free(e, cs);
        if class == 0 {
            return done(0);
        }
        let wc = kernel::heap_alloc(e, SIZEOF_WNDCLASSW, true);
        let hinst = instance_handle(e);
        let found = core(e, "GetClassInfoW", &[hinst, class, wc]) != 0;
        let (cls_style, cursor, brush, cur_icon) = (
            mem::r32(e, wc + WNDCLASS_STYLE),
            mem::r32(e, wc + WNDCLASS_HCURSOR),
            mem::r32(e, wc + WNDCLASS_HBRUSH),
            mem::r32(e, wc + WNDCLASS_HICON),
        );
        kernel::heap_free(e, wc);
        if !found || cur_icon == icon {
            return done(0);
        }
        let f = thunk(e, "?AfxRegisterWndClass@@YAPBGIPAUHICON__@@PAUHBRUSH__@@0@Z");
        call(e, f, vec![cls_style, cursor, brush, icon], |_, r| done(r))
    })
}

/// CFrameWnd::LoadAccelTable.
fn load_accel_table(emu: &mut Emu, this: u32, name: u32) -> u32 {
    let hres = resource_handle(emu);
    let accel = core(emu, "LoadAcceleratorsW", &[hres, name]);
    mem::w32(emu, this + FRAME_ACCEL, accel);
    u32::from(accel != 0)
}

/// ?LoadAccelTable@CFrameWnd@@QAAHPBG@Z
fn load_accel_table_native(emu: &mut Emu, a: &Args) -> Step {
    done(load_accel_table(emu, a.r[0], a.r[1]))
}

/// ?LoadFrame@CFrameWnd@@UAAHIKPAVCWnd@@PAUCCreateContext@@@Z (this, nIDResource, dwDefaultStyle, pParentWnd,
/// pContext). MFC for CE creates the frame WS_VISIBLE whatever the default style says.
fn load_frame(emu: &mut Emu, a: &Args) -> Step {
    let [this, id, style, parent] = a.r;
    let ctx = a.get(emu, 4);
    mem::w32(emu, this + FRAME_ID_HELP, id);
    let full = kernel::heap_alloc(emu, 4, true);
    cstring::init(emu, full);
    cstring::load_string(emu, full, id);
    let units = cstring::get(emu, full);
    cstring::release(emu, full);
    kernel::heap_free(emu, full);
    let title: Vec<u16> = units.split(|&c| c == u16::from(b'\n')).next().unwrap_or(&[]).to_vec();
    cstring::set(emu, this + FRAME_TITLE, &title);
    let s = icon_wnd_class(emu, this, style, id);
    seq(emu, s, move |e, class| {
        let rect = addr(e, RECT_DEFAULT);
        let name = mem::r32(e, this + FRAME_TITLE);
        let menu = id & 0xffff;
        let s = create_frame(e, this, class, name, WS_VISIBLE, rect, parent, menu, 0, ctx);
        seq(e, s, move |e, ok| {
            if ok == 0 {
                return done(0);
            }
            let h = hwnd_of(e, this);
            let m = get_menu(e, h);
            mem::w32(e, this + FRAME_MENU_DEFAULT, m);
            load_accel_table(e, this, id & 0xffff);
            if ctx != 0 {
                return done(1);
            }
            let s = send_to_descendants(e, h, WM_INITIALUPDATE, 0, 0, true, true);
            seq(e, s, |_, _| done(1))
        })
    })
}

/// CFrameWnd::BringToTop(nCmdShow)
fn bring_to_top(emu: &mut Emu, this: u32, show: u32) -> Step {
    if [SW_HIDE, SW_MINIMIZE, SW_SHOWNA, SW_SHOWNOACTIVATE].contains(&show) {
        return done(0);
    }
    let h = hwnd_of(emu, this);
    let top = top_level_parent(emu, h);
    api(emu, "BringWindowToTop", vec![top], |_, _| done(0))
}

/// ?ActivateFrame@CFrameWnd@@UAAXH@Z
fn activate_frame(emu: &mut Emu, a: &Args) -> Step {
    let [this, mut show, _, _] = a.r;
    let h = hwnd_of(emu, this);
    if show == u32::MAX {
        if core(emu, "IsWindowVisible", &[h]) == 0 {
            show = SW_SHOWNORMAL;
        } else if core(emu, "GetWindowLongW", &[h, GWL_STYLE]) & WS_MINIMIZE != 0 {
            show = SW_RESTORE_CE;
        }
    }
    let s = bring_to_top(emu, this, show);
    seq(emu, s, move |e, _| {
        if show == u32::MAX {
            return done(0);
        }
        api(e, "ShowWindow", vec![h, show], move |e, _| bring_to_top(e, this, show))
    })
}

/// CFrameWnd::GetActiveView (m_pViewActive).
pub fn active_view(emu: &mut Emu, this: u32) -> u32 {
    mem::r32(emu, this + FRAME_VIEW_ACTIVE)
}

/// ?GetActiveDocument@CFrameWnd@@UAAPAVCDocument@@XZ
fn get_active_document(emu: &mut Emu, a: &Args) -> Step {
    let view = active_view(emu, a.r[0]);
    done(if view != 0 { mem::r32(emu, view + VIEW_DOCUMENT) } else { 0 })
}

/// ?GetActiveFrame@CFrameWnd@@UAAPAV1@XZ / IsFrameWnd.
fn this_or_true(_: &mut Emu, a: &Args) -> Step {
    done(a.r[0])
}

fn ret1(_: &mut Emu, _: &Args) -> Step {
    done(1)
}

/// ?GetDefaultAccelerator@CFrameWnd@@UAAPAUHACCEL__@@XZ: the document's accelerators, else the frame's.
fn get_default_accelerator(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let own = mem::r32(emu, this + FRAME_ACCEL);
    vcall(emu, this, VT_GET_ACTIVE_DOCUMENT, &[], move |e, doc| {
        if doc == 0 {
            return done(own);
        }
        vcall(e, doc, VT_DOC_GET_DEFAULT_ACCELERATOR, &[], move |_, r| done(if r != 0 { r } else { own }))
    })
}

/// CWnd::GetDescendantWindow(hWnd, nID, bOnlyPerm).
pub fn descendant_window(emu: &mut Emu, h: u32, id: u32, only_perm: bool) -> u32 {
    let child = core(emu, "GetDlgItem", &[h, id]);
    if child != 0 {
        if core(emu, "GetWindow", &[child, GW_CHILD]) != 0 {
            let w = descendant_window(emu, child, id, only_perm);
            if w != 0 {
                return w;
            }
        }
        let w = if only_perm { from_handle_permanent(emu, child) } else { wnd_from_handle(emu, child) };
        if w != 0 {
            return w;
        }
    }
    let mut c = core(emu, "GetWindow", &[h, GW_CHILD]);
    while c != 0 {
        let w = descendant_window(emu, c, id, only_perm);
        if w != 0 {
            return w;
        }
        c = core(emu, "GetWindow", &[c, GW_HWNDNEXT]);
    }
    0
}

/// ?GetMessageBar@CFrameWnd@@UAAPAVCWnd@@XZ: the status bar.
fn get_message_bar(emu: &mut Emu, a: &Args) -> Step {
    let h = hwnd_of(emu, a.r[0]);
    done(descendant_window(emu, h, AFX_IDW_STATUS_BAR, true))
}

/// ?GetMessageString@CFrameWnd@@UBAXIAAVCString@@@Z: the prompt part of the string resource (before '\n').
fn get_message_string(emu: &mut Emu, a: &Args) -> Step {
    let [_, id, s, _] = a.r;
    let tmp = kernel::heap_alloc(emu, 4, true);
    cstring::init(emu, tmp);
    let units = if cstring::load_string(emu, tmp, id) { cstring::get(emu, tmp) } else { Vec::new() };
    cstring::release(emu, tmp);
    kernel::heap_free(emu, tmp);
    let n = units.iter().position(|&c| c == u16::from(b'\n')).unwrap_or(units.len()).min(MESSAGE_STRING_MAX as usize);
    cstring::set(emu, s, &units[..n]);
    done(0)
}

/// ?PreTranslateInput@CWnd@@QAAHPAUtagMSG@@@Z
fn pre_translate_input_native(emu: &mut Emu, a: &Args) -> Step {
    pre_translate_input(emu, a.r[0], a.r[1])
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (MFC, "??0CFrameWnd@@QAA@XZ", ctor),
    (MFC, "??1CFrameWnd@@UAA@XZ", dtor),
    (INTERNAL, "dtor:CFrameWnd", deleting_dtor),
    (MFC, "?GetTopLevelFrame@CWnd@@QBAPAVCFrameWnd@@XZ", get_top_level_frame),
    (MFC, "?GetParentFrame@CWnd@@QBAPAVCFrameWnd@@XZ", get_parent_frame),
    (MFC, "?Create@CFrameWnd@@QAAHPBG0KABUtagRECT@@PAVCWnd@@0KPAUCCreateContext@@@Z", create),
    (MFC, "?LoadAccelTable@CFrameWnd@@QAAHPBG@Z", load_accel_table_native),
    (MFC, "?LoadFrame@CFrameWnd@@UAAHIKPAVCWnd@@PAUCCreateContext@@@Z", load_frame),
    (MFC, "?ActivateFrame@CFrameWnd@@UAAXH@Z", activate_frame),
    (MFC, "?GetActiveDocument@CFrameWnd@@UAAPAVCDocument@@XZ", get_active_document),
    (MFC, "?GetActiveFrame@CFrameWnd@@UAAPAV1@XZ", this_or_true),
    (MFC, "?IsFrameWnd@CFrameWnd@@UBAHXZ", ret1),
    (MFC, "?GetDefaultAccelerator@CFrameWnd@@UAAPAUHACCEL__@@XZ", get_default_accelerator),
    (MFC, "?GetMessageBar@CFrameWnd@@UAAPAVCWnd@@XZ", get_message_bar),
    (MFC, "?GetMessageString@CFrameWnd@@UBAXIAAVCString@@@Z", get_message_string),
    (MFC, "?PreTranslateInput@CWnd@@QAAHPAUtagMSG@@@Z", pre_translate_input_native),
];
