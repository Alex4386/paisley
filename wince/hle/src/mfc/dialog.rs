//! CDialog's constructors and members besides the modal loop (modal.rs), CWnd::ExecuteDlgInit and
//! CWnd::UpdateData, as in the release mfcce400.dll. OLE control sites (m_pOccDialogInfo) are never created, so
//! HandleInitDialog goes straight to Default.

use super::cont::{api, core, done, seq, vcall, Step};
use super::data::{MODULE_STATE, VT_DIALOG};
use super::layout::*;
use super::modal::{check_auto_center, end_dialog};
use super::msg::cmd_target_on_cmd_msg;
use super::wndex::{pre_translate_input, send_to_descendants};
use super::wndmap::{construct_cwnd, handle_object, hwnd_of, wnd_from_handle};
use super::{addr, app, Args, Native, INTERNAL, MFC};
use crate::crt::nls::mb_to_wide;
use crate::emu::Emu;
use crate::{kernel, mem};

const CP_ACP: u32 = 0;

fn construct(emu: &mut Emu, this: u32) {
    let ms = addr(emu, MODULE_STATE);
    let vt = addr(emu, VT_DIALOG);
    construct_cwnd(emu, this, vt, ms);
    mem::fill(emu, this + SIZEOF_CWND, (SIZEOF_CDIALOG - SIZEOF_CWND) as usize, 0);
}

/// ??0CDialog@@QAA@XZ
fn ctor(emu: &mut Emu, a: &Args) -> Step {
    construct(emu, a.r[0]);
    done(a.r[0])
}

/// ??0CDialog@@QAA@IPAVCWnd@@@Z (this, nIDTemplate, pParentWnd)
fn ctor_id(emu: &mut Emu, a: &Args) -> Step {
    let [this, id, parent, _] = a.r;
    construct(emu, this);
    mem::w32(emu, this + DLG_TEMPLATE_NAME, id & 0xffff);
    mem::w32(emu, this + DLG_ID_HELP, id);
    mem::w32(emu, this + DLG_PARENT, parent);
    done(this)
}

/// Scalar deleting destructor of CDialog (~CDialog is ~CWnd).
fn deleting_dtor(emu: &mut Emu, a: &Args) -> Step {
    let (this, flags) = (a.r[0], a.r[1]);
    let s = super::wndmap::dtor(emu, a);
    seq(emu, s, move |e, _| {
        if flags & 1 != 0 {
            kernel::heap_free(e, this);
        }
        done(this)
    })
}

/// CWnd::ExecuteDlgInit(lpResource): the DLGINIT records (LB_ADDSTRING / CB_ADDSTRING with ANSI text), then
/// WM_INITIALUPDATE to the children.
fn execute_dlg_init_data(emu: &mut Emu, this: u32, data: u32) -> Step {
    let h = hwnd_of(emu, this);
    let mut ok = true;
    let mut p = data;
    while p != 0 && mem::r16(emu, p) != 0 {
        let idc = mem::r16(emu, p);
        let msg = match mem::r16(emu, p + 2) {
            LB_ADDSTRING_16 => LB_ADDSTRING,
            CB_ADDSTRING_16 => CB_ADDSTRING,
            m => m,
        };
        let len = mem::r32(emu, p + 4);
        let text = p + 8;
        if msg == LB_ADDSTRING || msg == CB_ADDSTRING {
            let bytes = mem::read(emu, text, len as usize);
            let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            let mut w = mb_to_wide(&bytes[..end], CP_ACP, 0).unwrap_or_default();
            w.push(0);
            let buf = kernel::heap_alloc(emu, 2 * w.len() as u32, false);
            super::write_units(emu, buf, &w);
            if core(emu, "SendDlgItemMessageW", &[h, idc, msg, 0, buf]) == LB_ERR {
                ok = false;
            }
            kernel::heap_free(emu, buf);
        }
        p = text + len;
    }
    if !ok {
        return done(0);
    }
    let s = send_to_descendants(emu, h, WM_INITIALUPDATE, 0, 0, false, false);
    seq(emu, s, |_, _| done(1))
}

/// CWnd::ExecuteDlgInit(lpszResourceName): the RT_DLGINIT resource of that name, if any.
fn execute_dlg_init(emu: &mut Emu, this: u32, name: u32) -> Step {
    let mut data = 0;
    if name != 0 {
        let ms = addr(emu, MODULE_STATE);
        let hinst = mem::r32(emu, ms + MS_HRES);
        let res = core(emu, "FindResourceW", &[hinst, name, RT_DLGINIT]);
        if res != 0 {
            data = core(emu, "LoadResource", &[hinst, res]);
        }
    }
    execute_dlg_init_data(emu, this, data)
}

/// ?ExecuteDlgInit@CWnd@@QAAHPBG@Z
fn execute_dlg_init_name(emu: &mut Emu, a: &Args) -> Step {
    execute_dlg_init(emu, a.r[0], a.r[1])
}

/// ?ExecuteDlgInit@CWnd@@QAAHPAX@Z
fn execute_dlg_init_ptr(emu: &mut Emu, a: &Args) -> Step {
    execute_dlg_init_data(emu, a.r[0], a.r[1])
}

/// CWnd::UpdateData(bSaveAndValidate): DoDataExchange with a CDataExchange for this window.
pub fn update_data(emu: &mut Emu, this: u32, save: u32) -> Step {
    let dx = kernel::heap_alloc(emu, SIZEOF_CDATAEXCHANGE, true);
    mem::w32(emu, dx, save);
    mem::w32(emu, dx + 4, this);
    vcall(emu, this, VT_DO_DATA_EXCHANGE, &[dx], move |e, _| {
        kernel::heap_free(e, dx);
        done(1)
    })
}

/// ?UpdateData@CWnd@@QAAHH@Z
fn update_data_native(emu: &mut Emu, a: &Args) -> Step {
    update_data(emu, a.r[0], a.r[1])
}

/// ?OnInitDialog@CDialog@@UAAHXZ: DLGINIT, UpdateData(FALSE), the help button hidden (help is not enabled).
fn on_init_dialog(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let init = mem::r32(emu, this + DLG_INIT);
    let s = if init != 0 {
        execute_dlg_init_data(emu, this, init)
    } else {
        let name = mem::r32(emu, this + DLG_TEMPLATE_NAME);
        execute_dlg_init(emu, this, name)
    };
    seq(emu, s, move |e, ok| {
        let s = if ok != 0 { update_data(e, this, 0) } else { done(0) };
        seq(e, s, move |e, ok| {
            if ok == 0 {
                let s = end_dialog(e, this, u32::MAX);
                return seq(e, s, |_, _| done(0));
            }
            let h = hwnd_of(e, this);
            let help = core(e, "GetDlgItem", &[h, ID_HELP]);
            if help == 0 {
                return done(1);
            }
            api(e, "ShowWindow", vec![help, SW_HIDE], |_, _| done(1))
        })
    })
}

/// ?HandleInitDialog@CDialog@@IAAJIJ@Z: PreInitDialog, then the default processing (which calls OnInitDialog
/// through AfxDlgProc).
fn handle_init_dialog(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    vcall(emu, this, VT_PRE_INIT_DIALOG, &[], move |e, _| super::wnd::default_step(e, this))
}

/// ?HandleSetFont@CDialog@@IAAJIJ@Z: OnSetFont(CFont::FromHandle(wParam)), then the default processing.
fn handle_set_font(emu: &mut Emu, a: &Args) -> Step {
    let [this, wp, _, _] = a.r;
    let font = handle_object(emu, wp);
    vcall(emu, this, VT_ON_SET_FONT, &[font], move |e, _| super::wnd::default_step(e, this))
}

/// ?OnOK@CDialog@@MAAXXZ
fn on_ok(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let s = update_data(emu, this, 1);
    seq(emu, s, move |e, ok| if ok != 0 { end_dialog(e, this, IDOK) } else { done(0) })
}

/// ?OnCancel@CDialog@@MAAXXZ
fn on_cancel(emu: &mut Emu, a: &Args) -> Step {
    end_dialog(emu, a.r[0], IDCANCEL)
}

/// The IDOK / IDCANCEL message map entries: the virtual OnOK / OnCancel.
fn map_on_ok(emu: &mut Emu, a: &Args) -> Step {
    vcall(emu, a.r[0], VT_ON_OK, &[], |_, _| done(0))
}

fn map_on_cancel(emu: &mut Emu, a: &Args) -> Step {
    vcall(emu, a.r[0], VT_ON_CANCEL, &[], |_, _| done(0))
}

/// OnSetFont / PreInitDialog: nothing.
fn nothing(_: &mut Emu, _: &Args) -> Step {
    done(0)
}

/// ?SetOccDialogInfo@CDialog@@MAAHPAU_AFX_OCC_DIALOG_INFO@@@Z
fn set_occ_dialog_info(emu: &mut Emu, a: &Args) -> Step {
    mem::w32(emu, a.r[0] + DLG_OCC_INFO, a.r[1]);
    done(1)
}

/// ?InitModalIndirect@CDialog@@QAAHPAXPAVCWnd@@@Z (this, hDialogTemplate, pParentWnd)
fn init_modal_indirect(emu: &mut Emu, a: &Args) -> Step {
    let [this, htmpl, parent, _] = a.r;
    mem::w32(emu, this + DLG_HTEMPLATE, htmpl);
    if mem::r32(emu, this + DLG_PARENT) == 0 {
        mem::w32(emu, this + DLG_PARENT, parent);
    }
    done(1)
}

/// ?CheckAutoCenter@CDialog@@UAAHXZ
fn check_auto_center_native(emu: &mut Emu, a: &Args) -> Step {
    done(check_auto_center(emu, a.r[0]))
}

/// ?OnCmdMsg@CDialog@@UAAHIHPAXPAUAFX_CMDHANDLERINFO@@@Z: the dialog's maps, then (for commands from its own
/// controls' range) the parent, then the thread.
fn on_cmd_msg(emu: &mut Emu, a: &Args) -> Step {
    let [this, id, code, extra] = a.r;
    let info = a.get(emu, 4);
    let s = cmd_target_on_cmd_msg(emu, this, id, code, extra, info);
    seq(emu, s, move |e, r| {
        if r != 0 {
            return done(1);
        }
        if !(code == 0 || code == u32::MAX) || id & 0x8000 == 0 || id >= 0xF000 {
            return done(0);
        }
        let h = hwnd_of(e, this);
        let hp = core(e, "GetParent", &[h]);
        let parent = wnd_from_handle(e, hp);
        let up = if parent != 0 {
            vcall(e, parent, VT_ON_CMD_MSG, &[id, code, extra, info], |_, r| done(r))
        } else {
            done(0)
        };
        seq(e, up, move |e, r| {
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

/// Whether `h` is of window class `name` (_AfxCompareClassName).
pub fn is_class(emu: &mut Emu, h: u32, name: &str) -> bool {
    let buf = kernel::heap_alloc(emu, 2 * 64, true);
    let n = core(emu, "GetClassNameW", &[h, buf, 64]);
    let got = mem::read(emu, buf, 2 * n as usize);
    kernel::heap_free(emu, buf);
    let got: Vec<u16> = got.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&got).eq_ignore_ascii_case(name)
}

/// ?PreTranslateMessage@CDialog@@UAAHPAUtagMSG@@@Z: Esc in a multi-line edit cancels the dialog; other input
/// through IsDialogMessage. Nothing while the top-level frame is in help mode.
fn pre_translate(emu: &mut Emu, a: &Args) -> Step {
    let [this, m, _, _] = a.r;
    let frame = super::frame::top_level_frame(emu, this);
    if frame != 0 && mem::r32(emu, frame + FRAME_HELP_MODE) != 0 {
        return done(0);
    }
    let (target, msg, key) = (mem::r32(emu, m), mem::r32(emu, m + 4), mem::r32(emu, m + 8));
    if msg == WM_KEYDOWN
        && (key == VK_ESCAPE || key == VK_CANCEL)
        && core(emu, "GetWindowLongW", &[target, GWL_STYLE]) & ES_MULTILINE != 0
        && is_class(emu, target, "Edit")
    {
        let h = hwnd_of(emu, this);
        let cancel = core(emu, "GetDlgItem", &[h, IDCANCEL]);
        if cancel == 0 || core(emu, "IsWindowEnabled", &[cancel]) != 0 {
            return api(emu, "SendMessageW", vec![h, WM_COMMAND, IDCANCEL, 0], |_, _| done(1));
        }
        return done(1);
    }
    pre_translate_input(emu, this, m)
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (MFC, "??0CDialog@@QAA@XZ", ctor),
    (MFC, "??0CDialog@@QAA@IPAVCWnd@@@Z", ctor_id),
    (INTERNAL, "dtor:CDialog", deleting_dtor),
    (MFC, "?ExecuteDlgInit@CWnd@@QAAHPBG@Z", execute_dlg_init_name),
    (MFC, "?ExecuteDlgInit@CWnd@@QAAHPAX@Z", execute_dlg_init_ptr),
    (MFC, "?UpdateData@CWnd@@QAAHH@Z", update_data_native),
    (MFC, "?OnInitDialog@CDialog@@UAAHXZ", on_init_dialog),
    (MFC, "?HandleInitDialog@CDialog@@IAAJIJ@Z", handle_init_dialog),
    (MFC, "?HandleSetFont@CDialog@@IAAJIJ@Z", handle_set_font),
    (MFC, "?OnOK@CDialog@@MAAXXZ", on_ok),
    (MFC, "?OnCancel@CDialog@@MAAXXZ", on_cancel),
    (INTERNAL, "dlg:OnOK", map_on_ok),
    (INTERNAL, "dlg:OnCancel", map_on_cancel),
    (MFC, "?OnSetFont@CDialog@@UAAXPAVCFont@@@Z", nothing),
    (MFC, "?PreInitDialog@CDialog@@MAAXXZ", nothing),
    (MFC, "?SetOccDialogInfo@CDialog@@MAAHPAU_AFX_OCC_DIALOG_INFO@@@Z", set_occ_dialog_info),
    (MFC, "?InitModalIndirect@CDialog@@QAAHPAXPAVCWnd@@@Z", init_modal_indirect),
    (MFC, "?CheckAutoCenter@CDialog@@UAAHXZ", check_auto_center_native),
    (MFC, "?OnCmdMsg@CDialog@@UAAHIHPAXPAUAFX_CMDHANDLERINFO@@@Z", on_cmd_msg),
    (MFC, "?PreTranslateMessage@CDialog@@UAAHPAUtagMSG@@@Z", pre_translate),
];
