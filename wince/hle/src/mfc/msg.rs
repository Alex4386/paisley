//! Message maps: CWnd::WindowProc / OnWndMsg (window messages by handler signature), OnCommand / OnNotify /
//! OnChildNotify, CCmdTarget::OnCmdMsg (_AfxDispatchCmdMsg) and CTestCmdUI. Signature numbers are those of
//! mfcce400.dll's AfxSig enumeration (they differ from desktop MFC).

use super::cont::{call, done, pure_call, pure_vcall, seq, vcall, Step};
use super::data::VT_TESTCMDUI;
use super::layout::*;
use super::wndmap::{dc_from_handle, from_handle_permanent, handle_object, hwnd_of, wnd_from_handle};
use super::{addr, thunk, Args, Native, MFC};
use crate::emu::Emu;
use crate::{kernel, mem};

pub type K2 = Box<dyn FnOnce(&mut Emu, bool, u32) -> Step + Send>;

/// void f() (also the signature of ON_COMMAND handlers).
pub const SIG_V_V: u32 = 12;
const ON_WND_MSG: &str = "?OnWndMsg@CWnd@@MAAHIIJPAJ@Z";

fn lo(v: u32) -> u32 {
    v & 0xffff
}
fn hi(v: u32) -> u32 {
    v >> 16
}
fn sx(v: u32) -> u32 {
    v as u16 as i16 as i32 as u32
}

/// Entry arrays of `obj`'s message maps, most derived first (cached per vtable: maps are static).
fn map_chain(emu: &mut Emu, obj: u32) -> Vec<u32> {
    let vt = mem::r32(emu, obj);
    if let Some(c) = emu.mfc.map_cache.get(&vt) {
        return c.clone();
    }
    let mut chain = Vec::new();
    let mut map = pure_vcall(emu, obj, VT_GET_MESSAGE_MAP, &[]);
    while map != 0 && chain.len() < 64 {
        chain.push(mem::r32(emu, map + 4));
        let base = mem::r32(emu, map);
        map = if base == 0 { 0 } else { pure_call(emu, base, 0, &[]) };
    }
    emu.mfc.map_cache.insert(vt, chain.clone());
    chain
}

/// AfxFindMessageEntry: the first entry for (message, code) whose id range holds `id`.
fn find_entry(emu: &mut Emu, entries: u32, msg: u32, code: u32, id: u32) -> Option<u32> {
    let mut e = entries;
    loop {
        let sig = mem::r32(emu, e + 16);
        if sig == 0 {
            return None;
        }
        let (m, c, first, last) = (mem::r32(emu, e), mem::r32(emu, e + 4), mem::r32(emu, e + 8), mem::r32(emu, e + 12));
        if m == msg && c == code && first <= id && id <= last {
            return Some(e);
        }
        e += SIZEOF_MSGMAP_ENTRY;
    }
}

/// The handler entry for a window message, registered messages included.
fn find_wnd_entry(emu: &mut Emu, obj: u32, msg: u32) -> Option<u32> {
    for entries in map_chain(emu, obj) {
        if msg < WM_USER_REGISTERED {
            if let Some(e) = find_entry(emu, entries, msg, 0, 0) {
                return Some(e);
            }
        } else {
            let mut from = entries;
            while let Some(e) = find_entry(emu, from, WM_USER_REGISTERED, 0, 0) {
                let pid = mem::r32(emu, e + 16);
                if mem::r32(emu, pid) == msg {
                    return Some(e);
                }
                from = e + SIZEOF_MSGMAP_ENTRY;
            }
        }
    }
    None
}

/// Whether any message map of `obj` handles `msg` (used to skip idle-time broadcasts nobody wants).
pub fn handles(emu: &mut Emu, obj: u32, msg: u32) -> bool {
    find_wnd_entry(emu, obj, msg).is_some()
}

#[derive(Clone, Copy)]
enum Res {
    /// void handler: lResult 0.
    V,
    /// lResult = return value.
    R,
    /// lResult = TRUE.
    T,
}

/// CWnd::OnWndMsg. `k` gets (handled, lResult).
pub fn on_wnd_msg(emu: &mut Emu, this: u32, msg: u32, wp: u32, lp: u32, k: K2) -> Step {
    if msg == WM_COMMAND {
        return vcall(emu, this, VT_ON_COMMAND, &[wp, lp], move |e, r| if r != 0 { k(e, true, 1) } else { k(e, false, 0) });
    }
    if msg == WM_NOTIFY {
        if lp == 0 || mem::r32(emu, lp) == 0 {
            return k(emu, false, 0);
        }
        let res = kernel::heap_alloc(emu, 4, true);
        return vcall(emu, this, VT_ON_NOTIFY, &[wp, lp, res], move |e, r| {
            let v = mem::r32(e, res);
            kernel::heap_free(e, res);
            if r != 0 { k(e, true, v) } else { k(e, false, 0) }
        });
    }
    let Some(entry) = find_wnd_entry(emu, this, msg) else { return k(emu, false, 0) };
    let pfn = mem::r32(emu, entry + 20);
    let mut sig = mem::r32(emu, entry + 16);
    if msg >= WM_USER_REGISTERED {
        return call(emu, pfn, vec![this, wp, lp], move |e, r| k(e, true, r));
    }
    if msg == WM_SETTINGCHANGE {
        sig = SIG_SETTINGCHANGE;
    }
    let h = hwnd_of(emu, this);
    let (args, res): (Vec<u32>, Res) = match sig {
        1 => (vec![dc_from_handle(emu, wp)], Res::R),
        2 => (vec![wp], Res::R),
        3 | 8 => (vec![wnd_from_handle(emu, wp), sx(lo(lp)), hi(lp)], Res::R),
        4 => {
            let (cw, cdc, ty) = (mem::r32(emu, lp), mem::r32(emu, lp + 4), mem::r32(emu, lp + 8));
            (vec![dc_from_handle(emu, cdc), wnd_from_handle(emu, cw), ty], Res::R)
        }
        5 => {
            let (cdc, ty) = (mem::r32(emu, lp + 4), mem::r32(emu, lp + 8));
            (vec![dc_from_handle(emu, cdc), ty], Res::R)
        }
        6 => (vec![lo(wp), wnd_from_handle(emu, lp), hi(wp)], Res::R),
        7 => (vec![lo(wp), hi(wp)], Res::R),
        9 | 42 => (vec![lp], Res::R),
        10 | 33 => (vec![wp, lp], Res::R),
        11 => (vec![lo(wp), hi(wp), handle_object(emu, lp)], Res::R),
        12 => (vec![], Res::V),
        13 => (vec![wp], Res::V),
        14 | 18 | 37 | 47 => (vec![wp, lp], Res::V),
        15 => (vec![sx(lo(lp)), sx(hi(lp))], Res::V),
        16 | 17 => (vec![wp, lo(lp), hi(lp)], Res::V),
        19 => (vec![u32::from(h == lp), wnd_from_handle(emu, lp), wnd_from_handle(emu, wp)], Res::V),
        20 => (vec![dc_from_handle(emu, wp)], Res::V),
        21 => (vec![handle_object(emu, wp)], Res::V),
        22 => (vec![handle_object(emu, wp), lo(lp), hi(lp)], Res::V),
        23 => (vec![wnd_from_handle(emu, wp)], Res::V),
        24 => (vec![wnd_from_handle(emu, wp), lo(lp), hi(lp)], Res::V),
        25 => (vec![wnd_from_handle(emu, wp), sx(lo(lp)), sx(hi(lp))], Res::V),
        26 => (vec![wnd_from_handle(emu, wp), lp], Res::V),
        27 => (vec![wp, wnd_from_handle(emu, lp)], Res::V),
        28 => (vec![lo(wp), wnd_from_handle(emu, lp), hi(wp)], Res::V),
        29 => (vec![sx(lo(wp)), sx(hi(wp)), wnd_from_handle(emu, lp)], Res::V),
        30 => (vec![sx(lo(wp)), sx(hi(wp))], Res::V),
        31 | 36 => (vec![lp], Res::V),
        32 | 43 => (vec![wp, lp], Res::T),
        34 => (vec![sx(lo(lp)), sx(hi(lp))], Res::R),
        35 => (vec![], Res::R),
        38..=41 | 46 => return k(emu, true, 0),
        44 => (vec![wnd_from_handle(emu, lp)], Res::V),
        45 => (vec![wnd_from_handle(emu, wp), lp], Res::R),
        48 => (vec![lo(wp), hi(wp), lp], Res::V),
        49 => (vec![wp, sx(lo(lp)), sx(hi(lp))], Res::V),
        _ => {
            super::warn(emu, &format!("message 0x{msg:x}: unknown handler signature {sig}"));
            return k(emu, false, 0);
        }
    };
    let mut all = vec![this];
    all.extend(args);
    call(emu, pfn, all, move |e, r| {
        let v = match res {
            Res::V => 0,
            Res::R => r,
            Res::T => 1,
        };
        k(e, true, v)
    })
}
/// WM_SETTINGCHANGE handlers are dispatched as void f(UINT, LPCTSTR).
const SIG_SETTINGCHANGE: u32 = 47;

/// ?OnWndMsg@CWnd@@MAAHIIJPAJ@Z (this, message, wParam, lParam, pResult)
fn on_wnd_msg_native(emu: &mut Emu, a: &Args) -> Step {
    let presult = a.get(emu, 4);
    on_wnd_msg(
        emu,
        a.r[0],
        a.r[1],
        a.r[2],
        a.r[3],
        Box::new(move |e, handled, v| {
            if presult != 0 {
                mem::w32(e, presult, v);
            }
            done(u32::from(handled))
        }),
    )
}

/// ?WindowProc@CWnd@@MAAJIIJ@Z: OnWndMsg, else DefWindowProc.
fn window_proc(emu: &mut Emu, a: &Args) -> Step {
    let [this, msg, wp, lp] = a.r;
    let k: K2 = Box::new(move |e, handled, v| {
        if handled {
            return done(v);
        }
        vcall(e, this, VT_DEF_WINDOW_PROC, &[msg, wp, lp], |_, r| done(r))
    });
    let vt = mem::r32(emu, this);
    let slot = mem::r32(emu, vt + VT_ON_WND_MSG);
    if slot == thunk(emu, ON_WND_MSG) {
        return on_wnd_msg(emu, this, msg, wp, lp, k);
    }
    // Overridden by the application.
    let res = kernel::heap_alloc(emu, 4, true);
    call(emu, slot, vec![this, msg, wp, lp, res], move |e, handled| {
        let v = mem::r32(e, res);
        kernel::heap_free(e, res);
        k(e, handled != 0, v)
    })
}

/// ?OnCommand@CWnd@@MAAHIJ@Z (this, wParam, lParam)
fn on_command(emu: &mut Emu, a: &Args) -> Step {
    let [this, wp, lp, _] = a.r;
    wnd_on_command(emu, this, wp, lp)
}

/// CWnd::OnCommand.
pub fn wnd_on_command(emu: &mut Emu, this: u32, wp: u32, lp: u32) -> Step {
    let (id, code) = (lo(wp), hi(wp));
    if lp == 0 {
        if id == 0 {
            return done(0);
        }
        // Disabled commands are not routed (CTestCmdUI through CN_UPDATE_COMMAND_UI).
        let ui = kernel::heap_alloc(emu, SIZEOF_CTESTCMDUI, true);
        let vt = addr(emu, VT_TESTCMDUI);
        mem::w32(emu, ui, vt);
        mem::w32(emu, ui + CMDUI_ID, id);
        mem::w32(emu, ui + TESTCMDUI_ENABLED, 1);
        return vcall(emu, this, VT_ON_CMD_MSG, &[id, CN_UPDATE_COMMAND_UI, ui, 0], move |e, _| {
            let enabled = mem::r32(e, ui + TESTCMDUI_ENABLED) != 0;
            kernel::heap_free(e, ui);
            if !enabled {
                return done(1);
            }
            vcall(e, this, VT_ON_CMD_MSG, &[id, 0, 0, 0], |_, r| done(r))
        });
    }
    let child = from_handle_permanent(emu, lp);
    let reflect = if child != 0 {
        vcall(emu, child, VT_ON_CHILD_NOTIFY, &[WM_COMMAND, wp, lp, 0], |_, r| done(r))
    } else {
        done(0)
    };
    seq(emu, reflect, move |e, r| {
        if r != 0 {
            return done(1);
        }
        if id == 0 {
            return done(0);
        }
        vcall(e, this, VT_ON_CMD_MSG, &[id, code, 0, 0], |_, r| done(r))
    })
}

/// ?OnNotify@CWnd@@MAAHIJPAJ@Z (this, wParam, lParam, pResult)
fn on_notify(emu: &mut Emu, a: &Args) -> Step {
    let [this, _, nmhdr, presult] = a.r;
    let from = mem::r32(emu, nmhdr);
    let code = mem::r32(emu, nmhdr + 8);
    let id = super::cont::core(emu, "GetDlgCtrlID", &[from]);
    let child = from_handle_permanent(emu, from);
    let reflect = if child != 0 {
        vcall(emu, child, VT_ON_CHILD_NOTIFY, &[WM_NOTIFY, a.r[1], nmhdr, presult], |_, r| done(r))
    } else {
        done(0)
    };
    seq(emu, reflect, move |e, r| {
        if r != 0 {
            return done(1);
        }
        let notify = kernel::heap_alloc(e, 8, false);
        mem::w32(e, notify, presult);
        mem::w32(e, notify + 4, nmhdr);
        vcall(e, this, VT_ON_CMD_MSG, &[id, (WM_NOTIFY << 16) | lo(code), notify, 0], move |e, r| {
            kernel::heap_free(e, notify);
            done(r)
        })
    })
}

/// ?OnChildNotify@CWnd@@MAAHIIJPAJ@Z: ReflectChildNotify for WM_COMMAND and WM_NOTIFY.
fn on_child_notify(emu: &mut Emu, a: &Args) -> Step {
    let [this, msg, wp, lp] = a.r;
    let presult = a.get(emu, 4);
    match msg {
        WM_COMMAND => {
            let code = ((WM_REFLECT_BASE + WM_COMMAND) << 16) | hi(wp);
            vcall(emu, this, VT_ON_CMD_MSG, &[0, code, 0, 0], move |e, r| {
                if r != 0 && presult != 0 {
                    mem::w32(e, presult, 1);
                }
                done(r)
            })
        }
        WM_NOTIFY => {
            let code = ((WM_REFLECT_BASE + WM_NOTIFY) << 16) | lo(mem::r32(emu, lp + 8));
            let notify = kernel::heap_alloc(emu, 8, false);
            mem::w32(emu, notify, presult);
            mem::w32(emu, notify + 4, lp);
            vcall(emu, this, VT_ON_CMD_MSG, &[0, code, notify, 0], move |e, r| {
                kernel::heap_free(e, notify);
                done(r)
            })
        }
        _ => done(0),
    }
}

/// ?OnCmdMsg@CCmdTarget@@UAAHIHPAXPAUAFX_CMDHANDLERINFO@@@Z (this, nID, nCode, pExtra, pHandlerInfo)
fn on_cmd_msg(emu: &mut Emu, a: &Args) -> Step {
    let [this, id, ncode, extra] = a.r;
    let info = a.get(emu, 4);
    cmd_target_on_cmd_msg(emu, this, id, ncode, extra, info)
}

/// CCmdTarget::OnCmdMsg: the command through `this`'s message maps.
pub fn cmd_target_on_cmd_msg(emu: &mut Emu, this: u32, id: u32, ncode: u32, extra: u32, info: u32) -> Step {
    if ncode == CN_OLE_COMMAND {
        return done(0);
    }
    let (msg, code) = if ncode == CN_UPDATE_COMMAND_UI {
        (WM_COMMAND, CN_UPDATE_COMMAND_UI)
    } else {
        let m = hi(ncode);
        (if m == 0 { WM_COMMAND } else { m }, lo(ncode))
    };
    for entries in map_chain(emu, this) {
        if let Some(e) = find_entry(emu, entries, msg, code, id) {
            let sig = mem::r32(emu, e + 16);
            let pfn = mem::r32(emu, e + 20);
            return dispatch_cmd(emu, this, id, pfn, extra, sig, info);
        }
    }
    done(0)
}
/// CN_OLECOMMAND: OLE command routing, not supported.
const CN_OLE_COMMAND: u32 = 0xFFFF_FFFE;

/// _AfxDispatchCmdMsg.
fn dispatch_cmd(emu: &mut Emu, this: u32, id: u32, pfn: u32, extra: u32, sig: u32, info: u32) -> Step {
    if info != 0 {
        mem::w32(emu, info, this);
        mem::w32(emu, info + 4, pfn);
        return done(1);
    }
    let (pres, nmhdr) = if extra != 0 { (mem::r32(emu, extra), mem::r32(emu, extra + 4)) } else { (0, 0) };
    let ret = |r: u32| move |_: &mut Emu, v: u32| done(if r == RET_VALUE { v } else { r });
    match sig {
        2 => call(emu, pfn, vec![this, id], ret(RET_VALUE)),
        12 => call(emu, pfn, vec![this], ret(1)),
        13 => call(emu, pfn, vec![this, id], ret(1)),
        35 => call(emu, pfn, vec![this], ret(RET_VALUE)),
        38 => call(emu, pfn, vec![this, nmhdr, pres], ret(1)),
        39 => call(emu, pfn, vec![this, nmhdr, pres], ret(RET_VALUE)),
        40 => call(emu, pfn, vec![this, id, nmhdr, pres], ret(1)),
        41 => call(emu, pfn, vec![this, id, nmhdr, pres], ret(RET_VALUE)),
        44 | 45 => {
            let args = if sig == 44 { vec![this, extra] } else { vec![this, extra, id] };
            call(emu, pfn, args, move |e, _| {
                if mem::r32(e, extra + CMDUI_CONTINUE_ROUTING) != 0 {
                    mem::w32(e, extra + CMDUI_CONTINUE_ROUTING, 0);
                    return done(0);
                }
                done(1)
            })
        }
        46 => call(emu, pfn, vec![this, extra], ret(1)),
        47 => call(emu, pfn, vec![this, extra], ret(RET_VALUE)),
        _ => done(0),
    }
}
const RET_VALUE: u32 = u32::MAX;

/// ?Enable@CTestCmdUI@@UAAXH@Z
fn test_enable(emu: &mut Emu, a: &Args) -> Step {
    mem::w32(emu, a.r[0] + TESTCMDUI_ENABLED, a.r[1]);
    mem::w32(emu, a.r[0] + CMDUI_ENABLE_CHANGED, 1);
    done(0)
}

fn nothing(_: &mut Emu, _: &Args) -> Step {
    done(0)
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (MFC, ON_WND_MSG, on_wnd_msg_native),
    (MFC, "?WindowProc@CWnd@@MAAJIIJ@Z", window_proc),
    (MFC, "?OnCommand@CWnd@@MAAHIJ@Z", on_command),
    (MFC, "?OnNotify@CWnd@@MAAHIJPAJ@Z", on_notify),
    (MFC, "?OnChildNotify@CWnd@@MAAHIIJPAJ@Z", on_child_notify),
    (MFC, "?OnCmdMsg@CCmdTarget@@UAAHIHPAXPAUAFX_CMDHANDLERINFO@@@Z", on_cmd_msg),
    (MFC, "?Enable@CTestCmdUI@@UAAXH@Z", test_enable),
    (MFC, "?SetCheck@CTestCmdUI@@UAAXH@Z", nothing),
    (MFC, "?SetRadio@CTestCmdUI@@UAAXH@Z", nothing),
    (MFC, "?SetText@CTestCmdUI@@UAAXPBG@Z", nothing),
];
