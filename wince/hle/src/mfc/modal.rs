//! Modal dialogs as the release mfcce400.dll runs them: CDialog::DoModal (PreModal, CreateDlgIndirect,
//! RunModalLoop, PostModal), the first dialog procedure that hooks the new dialog to its CDialog
//! (wce_FirstDlgProc), AfxDlgProc, CWnd::RunModalLoop and CDialog::EndDialog.
//!
//! CreateDlgIndirect leaves the template's font alone: mfcce400 only rewrites it to the system font for the
//! "MS Shell Dlg" / "MS Sans Serif" / "Helv" faces on DBCS systems.

use super::classes::{class_addr, C_COMMONDIALOG, C_DIALOG};
use super::cont::{api, core, done, seq, vcall, Step};
use super::data::MODULE_STATE;
use super::except::is_kind_of;
use super::layout::*;
use super::wndex::safe_owner;
use super::wndmap::{detach_wnd, from_handle_permanent, hwnd_of};
use super::{addr, app, thunk, tid, Args, Native, MFC};
use crate::emu::Emu;
use crate::{loader, mem};

const FIRST_DLG_PROC: &str = "?wce_FirstDlgProc@@YAHPAUHWND__@@IIJ@Z";
const AFX_DLG_PROC: &str = "?AfxDlgProc@@YAHPAUHWND__@@IIJ@Z";

fn resource_handle(emu: &mut Emu) -> u32 {
    let ms = addr(emu, MODULE_STATE);
    mem::r32(emu, ms + MS_HRES)
}

/// AfxHookWindowCreate.
fn hook(emu: &mut Emu, wnd: u32) {
    let t = tid(emu);
    emu.mfc.wnd_init.insert(t, wnd);
    emu.mfc.init_proc.remove(&t);
}

/// AfxUnhookWindowCreate: TRUE when the hook already attached the window.
fn unhook(emu: &mut Emu) -> bool {
    let t = tid(emu);
    emu.mfc.init_proc.remove(&t);
    emu.mfc.wnd_init.remove(&t).is_none()
}

/// The dialog template a CDialog runs with: its resource, else the one given by handle or pointer.
fn dialog_template(emu: &mut Emu, this: u32) -> (u32, u32) {
    let name = mem::r32(emu, this + DLG_TEMPLATE_NAME);
    let hinst = resource_handle(emu);
    let mut htmpl = mem::r32(emu, this + DLG_HTEMPLATE);
    let mut tmpl = mem::r32(emu, this + DLG_TEMPLATE);
    if name != 0 {
        let res = core(emu, "FindResourceW", &[hinst, name, RT_DIALOG]);
        htmpl = if res != 0 { core(emu, "LoadResource", &[hinst, res]) } else { 0 };
    }
    // LockResource is the identity on Windows CE.
    if htmpl != 0 {
        tmpl = htmpl;
    }
    (tmpl, hinst)
}

/// CDialog::CheckAutoCenter: centre unless the template has DS_CENTER or a position.
pub fn check_auto_center(emu: &mut Emu, this: u32) -> u32 {
    let (tmpl, _) = dialog_template(emu, this);
    if tmpl == 0 {
        return 1;
    }
    let ex = mem::r16(emu, tmpl + 2) == DLGTEMPLATEEX_SIGNATURE;
    let (style, x, y) = if ex {
        (mem::r32(emu, tmpl + DLGEX_STYLE), mem::r16(emu, tmpl + DLGEX_X), mem::r16(emu, tmpl + DLGEX_Y))
    } else {
        (mem::r32(emu, tmpl), mem::r16(emu, tmpl + DLG_X), mem::r16(emu, tmpl + DLG_Y))
    };
    u32::from(style & DS_CENTER == 0 && x == 0 && y == 0)
}

/// CWnd::CreateDlgIndirect(lpDialogTemplate, pParentWnd, hInst): TRUE when the dialog exists.
pub fn create_dlg_indirect(emu: &mut Emu, this: u32, tmpl: u32, parent: u32, hinst: u32) -> Step {
    let hinst = if hinst != 0 { hinst } else { resource_handle(emu) };
    mem::w32(emu, this + WND_MODAL_RESULT, u32::MAX);
    let flags = mem::r32(emu, this + WND_FLAGS);
    mem::w32(emu, this + WND_FLAGS, flags | WF_CONTINUEMODAL);
    hook(emu, this);
    let hparent = hwnd_of(emu, parent);
    let first = thunk(emu, FIRST_DLG_PROC);
    api(emu, "CreateDialogIndirectParamW", vec![hinst, tmpl, hparent, first, 0], move |e, hwnd| {
        let post = if unhook(e) { done(0) } else { vcall(e, this, VT_POST_NC_DESTROY, &[], |_, _| done(0)) };
        seq(e, post, move |e, _| {
            if hwnd != 0 && mem::r32(e, this + WND_FLAGS) & WF_CONTINUEMODAL == 0 {
                return api(e, "DestroyWindow", vec![hwnd], |_, _| done(0));
            }
            done(u32::from(hwnd != 0))
        })
    })
}

/// ?CreateDlgIndirect@CWnd@@IAAHPBUDLGTEMPLATE@@PAV1@PAUHINSTANCE__@@@Z
fn create_dlg_indirect_native(emu: &mut Emu, a: &Args) -> Step {
    create_dlg_indirect(emu, a.r[0], a.r[1], a.r[2], a.r[3])
}

/// wce_FirstDlgProc: the dialog's first message. The window goes back to DefDlgProc, the dialog procedure
/// becomes AfxDlgProc (not for common dialogs), the CBT hook subclasses the window to AfxWndProc, and the message
/// is handled there.
fn first_dlg_proc(emu: &mut Emu, a: &Args) -> Step {
    let [hwnd, msg, wp, lp] = a.r;
    let def = loader::thunk_for(emu, "coredll.dll", "DefDlgProcW");
    core(emu, "SetWindowLongW", &[hwnd, GWL_WNDPROC, def]);
    let t = tid(emu);
    let init = emu.mfc.wnd_init.get(&t).copied().unwrap_or(0);
    let common = class_addr(emu, C_COMMONDIALOG);
    if init == 0 || !is_kind_of(emu, init, common) {
        let proc_ = thunk(emu, AFX_DLG_PROC);
        core(emu, "SetWindowLongW", &[hwnd, DWL_DLGPROC, proc_]);
    }
    let step = super::wnd::cbt_hook(emu, hwnd);
    seq(emu, step, move |e, _| super::wnd::afx_wnd_proc_step(e, hwnd, msg, wp, lp))
}

/// ?AfxDlgProc@@YAHPAUHWND__@@IIJ@Z: WM_INITDIALOG goes to CDialog::OnInitDialog.
fn afx_dlg_proc(emu: &mut Emu, a: &Args) -> Step {
    let [hwnd, msg, _, _] = a.r;
    if msg != WM_INITDIALOG {
        return done(0);
    }
    let wnd = from_handle_permanent(emu, hwnd);
    let dialog = class_addr(emu, C_DIALOG);
    if wnd == 0 || !is_kind_of(emu, wnd, dialog) {
        return done(1);
    }
    vcall(emu, wnd, VT_ON_INIT_DIALOG, &[], |_, r| done(r))
}

/// CDialog::PreModal: the owner (disabling its top-level window), and the creation hook.
fn pre_modal(emu: &mut Emu, this: u32) -> Step {
    let parent = mem::r32(emu, this + DLG_PARENT);
    let hparent = hwnd_of(emu, parent);
    let s = safe_owner(emu, hparent, this + DLG_WND_TOP);
    seq(emu, s, move |e, owner| {
        hook(e, this);
        done(owner)
    })
}

/// CDialog::PostModal: unhook, Detach, re-enable the top-level window PreModal disabled.
fn post_modal(emu: &mut Emu, this: u32) -> Step {
    unhook(emu);
    if hwnd_of(emu, this) != 0 {
        detach_wnd(emu, this);
    }
    let top = mem::r32(emu, this + DLG_WND_TOP);
    mem::w32(emu, this + DLG_WND_TOP, 0);
    if top != 0 && core(emu, "IsWindow", &[top]) != 0 {
        return api(emu, "EnableWindow", vec![top, 1], |_, _| done(0));
    }
    done(0)
}

/// ?DoModal@CDialog@@UAAHXZ
fn do_modal(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let (tmpl, hinst) = dialog_template(emu, this);
    if tmpl == 0 {
        return done(u32::MAX);
    }
    let pre = pre_modal(emu, this);
    seq(emu, pre, move |e, hparent| {
        unhook(e);
        let enable_parent = hparent != 0 && core(e, "IsWindowEnabled", &[hparent]) != 0;
        if enable_parent {
            core(e, "EnableWindow", &[hparent, 0]);
        }
        hook(e, this);
        let parent = super::wndmap::wnd_from_handle(e, hparent);
        let created = create_dlg_indirect(e, this, tmpl, parent, hinst);
        seq(e, created, move |e, ok| {
            let looped = if ok != 0 && mem::r32(e, this + WND_FLAGS) & WF_CONTINUEMODAL != 0 {
                run_modal_loop(e, this, MLF_SHOWONIDLE)
            } else {
                done(0)
            };
            seq(e, looped, move |e, _| {
                let h = hwnd_of(e, this);
                let hide = if ok != 0 && h != 0 {
                    let swp = SWP_HIDEWINDOW | SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOZORDER;
                    api(e, "SetWindowPos", vec![h, 0, 0, 0, 0, 0, swp], |_, _| done(0))
                } else {
                    done(0)
                };
                seq(e, hide, move |e, _| end_modal(e, this, hparent, enable_parent))
            })
        })
    })
}

/// The end of DoModal: the owner back, the dialog destroyed, PostModal, m_nModalResult.
fn end_modal(emu: &mut Emu, this: u32, hparent: u32, enable_parent: bool) -> Step {
    if enable_parent {
        core(emu, "EnableWindow", &[hparent, 1]);
    }
    let h = hwnd_of(emu, this);
    let activate = if hparent != 0 && h != 0 && core(emu, "GetActiveWindow", &[]) == h {
        api(emu, "SetActiveWindow", vec![hparent], |_, _| done(0))
    } else {
        done(0)
    };
    seq(emu, activate, move |e, _| {
        vcall(e, this, VT_DESTROY_WINDOW, &[], move |e, _| {
            let s = post_modal(e, this);
            seq(e, s, move |e, _| done(mem::r32(e, this + WND_MODAL_RESULT)))
        })
    })
}

/// The messages RunModalLoop drops while the dialog is still hidden: input to a disabled window.
fn is_dropped_input(emu: &mut Emu, m: u32) -> bool {
    let msg = mem::r32(emu, m + 4);
    let input = (WM_MOUSEMOVE..=WM_MOUSELAST).contains(&msg) || msg == WM_SYSKEYUP;
    let target = mem::r32(emu, m);
    input && core(emu, "IsWindowEnabled", &[target]) == 0
}

fn show_now(emu: &mut Emu, h: u32) -> Step {
    api(emu, "ShowWindow", vec![h, SW_SHOWNORMAL], move |e, _| api(e, "UpdateWindow", vec![h], |_, _| done(0)))
}

/// CWnd::RunModalLoop(dwFlags): pumps the thread's messages until EndModalLoop; the modal result.
pub fn run_modal_loop(emu: &mut Emu, this: u32, flags: u32) -> Step {
    let h = hwnd_of(emu, this);
    let style = core(emu, "GetWindowLongW", &[h, GWL_STYLE]);
    let show_idle = flags & MLF_SHOWONIDLE != 0 && style & WS_VISIBLE == 0;
    let f = mem::r32(emu, this + WND_FLAGS);
    mem::w32(emu, this + WND_FLAGS, f | WF_MODALLOOP | WF_CONTINUEMODAL);
    modal_idle(emu, this, true, show_idle)
}

/// `while (bIdle && !PeekMessage(NOREMOVE)) { show if pending; bIdle = FALSE; }`, then the pump.
fn modal_idle(emu: &mut Emu, this: u32, idle: bool, show_idle: bool) -> Step {
    let thread = app(emu);
    let m = thread + TH_MSG_CUR;
    let h = hwnd_of(emu, this);
    if idle && core(emu, "PeekMessageW", &[m, 0, 0, 0, PM_NOREMOVE]) == 0 {
        let s = if show_idle { show_now(emu, h) } else { done(0) };
        return seq(emu, s, move |e, _| modal_pump(e, this, false, false));
    }
    modal_pump(emu, this, idle, show_idle)
}

/// One round of `do { ... } while (PeekMessage(NOREMOVE))`.
fn modal_pump(emu: &mut Emu, this: u32, idle: bool, show_idle: bool) -> Step {
    let thread = app(emu);
    let m = thread + TH_MSG_CUR;
    let h = hwnd_of(emu, this);
    let peeked = core(emu, "PeekMessageW", &[m, 0, 0, 0, PM_NOREMOVE]) != 0;
    let got = if show_idle && peeked && is_dropped_input(emu, m) {
        core(emu, "PeekMessageW", &[m, 0, 0, 0, PM_REMOVE]);
        done(1)
    } else {
        vcall(emu, thread, VT_PUMP_MESSAGE, &[], |_, r| done(r))
    };
    seq(emu, got, move |e, ok| {
        if ok == 0 {
            core(e, "PostQuitMessage", &[0]);
            return done(u32::MAX);
        }
        let msg = mem::r32(e, m + 4);
        let (show, s) = if show_idle && (msg == WM_SYSTIMER || msg == WM_SYSKEYDOWN) {
            (false, show_now(e, h))
        } else {
            (show_idle, done(0))
        };
        seq(e, s, move |e, _| {
            vcall(e, this, VT_CONTINUE_MODAL, &[], move |e, cont| {
                if cont == 0 {
                    return exit_modal(e, this);
                }
                vcall(e, thread, VT_IS_IDLE_MESSAGE, &[m], move |e, is_idle| {
                    let idle = idle || is_idle != 0;
                    if core(e, "PeekMessageW", &[m, 0, 0, 0, PM_NOREMOVE]) != 0 {
                        return modal_pump(e, this, idle, show);
                    }
                    modal_idle(e, this, idle, show)
                })
            })
        })
    })
}

fn exit_modal(emu: &mut Emu, this: u32) -> Step {
    let f = mem::r32(emu, this + WND_FLAGS);
    mem::w32(emu, this + WND_FLAGS, f & !(WF_MODALLOOP | WF_CONTINUEMODAL));
    done(mem::r32(emu, this + WND_MODAL_RESULT))
}

/// ?RunModalLoop@CWnd@@QAAHK@Z
fn run_modal_loop_native(emu: &mut Emu, a: &Args) -> Step {
    run_modal_loop(emu, a.r[0], a.r[1])
}

/// CDialog::EndDialog(nResult): ends the modal loop, then ::EndDialog.
pub fn end_dialog(emu: &mut Emu, this: u32, result: u32) -> Step {
    let flags = mem::r32(emu, this + WND_FLAGS);
    let end = if flags & (WF_MODALLOOP | WF_CONTINUEMODAL) != 0 {
        vcall(emu, this, VT_END_MODAL_LOOP, &[result], |_, _| done(0))
    } else {
        done(0)
    };
    seq(emu, end, move |e, _| {
        let h = hwnd_of(e, this);
        api(e, "EndDialog", vec![h, result], |_, _| done(0))
    })
}

/// ?EndDialog@CDialog@@QAAXH@Z
fn end_dialog_native(emu: &mut Emu, a: &Args) -> Step {
    end_dialog(emu, a.r[0], a.r[1])
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (MFC, "?DoModal@CDialog@@UAAHXZ", do_modal),
    (MFC, "?CreateDlgIndirect@CWnd@@IAAHPBUDLGTEMPLATE@@PAV1@PAUHINSTANCE__@@@Z", create_dlg_indirect_native),
    (MFC, FIRST_DLG_PROC, first_dlg_proc),
    (MFC, AFX_DLG_PROC, afx_dlg_proc),
    (MFC, "?RunModalLoop@CWnd@@QAAHK@Z", run_modal_loop_native),
    (MFC, "?EndDialog@CDialog@@QAAXH@Z", end_dialog_native),
];
