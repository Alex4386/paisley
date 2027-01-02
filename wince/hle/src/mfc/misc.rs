//! The rest of what applications import: operator new/delete, CPlex, CTime, AfxMessageBox, wait cursors, module
//! state and resource handles, AfxSocketInit, CCmdTarget's OLE defaults and olece400's AfxEnableControlContainer.

use super::cont::{api, done, hcall, vcall, Step};
use super::cstring;
use super::data::{self, STATIC_TM};
use super::layout::*;
use super::wndmap::delete_object;
use super::{addr, app, Args, Native, MFC, OLE};
use crate::emu::Emu;
use crate::kernel::time::{civil_from_days, days_from_civil, filetime_to_unix_ms, system_filetime};
use crate::{kernel, mem};

const SECS_PER_DAY: i64 = 86_400;
/// 1970-01-01 was a Thursday.
const EPOCH_WEEKDAY: i64 = 4;
const TM_YEAR_BASE: i64 = 1900;
const E_NOTIMPL: u32 = 0x8000_4001;
const WINSOCK_VERSION_1_1: u32 = 0x0101;
const SIZEOF_WSADATA: u32 = 400;

/// ??2@YAPAXI@Z
fn op_new(emu: &mut Emu, a: &Args) -> Step {
    done(kernel::heap_alloc(emu, a.r[0].max(1), false))
}

/// ??3@YAXPAX@Z
fn op_delete(emu: &mut Emu, a: &Args) -> Step {
    super::free(emu, a.r[0]);
    done(0)
}

/// ?Create@CPlex@@SAPAU1@AAPAU1@II@Z (CPlex*& pHead, nMax, cbElement): a block linked at the head.
fn plex_create(emu: &mut Emu, a: &Args) -> Step {
    let [head, max, cb, _] = a.r;
    let p = kernel::heap_alloc(emu, 4 + max.wrapping_mul(cb), false);
    if p == 0 {
        return done(0);
    }
    let old = mem::r32(emu, head);
    mem::w32(emu, p, old);
    mem::w32(emu, head, p);
    done(p)
}

/// ?FreeDataChain@CPlex@@QAAXXZ
fn plex_free_chain(emu: &mut Emu, a: &Args) -> Step {
    let mut p = a.r[0];
    while p != 0 {
        let next = mem::r32(emu, p);
        kernel::heap_free(emu, p);
        p = next;
    }
    done(0)
}

fn tz_secs(emu: &mut Emu) -> i64 {
    emu.plat.tz_offset_min() as i64 * 60
}

/// ??0CTime@@QAA@HHHHHHH@Z (this, year, month, day, hour, min, sec, nDST): mktime of local time.
fn time_ctor(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let [y, mo, d] = [a.r[1], a.r[2], a.r[3]].map(|v| v as i32 as i64);
    let (h, mi, s) = (a.get(emu, 4) as i32 as i64, a.get(emu, 5) as i32 as i64, a.get(emu, 6) as i32 as i64);
    let t = local_mktime(emu, [y, mo, d, h, mi, s]);
    mem::w32(emu, this, t);
    done(this)
}

/// mktime of a local [year, month, day, hour, minute, second] (out-of-range months are normalised).
pub fn local_mktime(emu: &mut Emu, f: [i64; 6]) -> u32 {
    let [y, mo, d, h, mi, s] = f;
    let m0 = mo - 1;
    let (y, m) = (y + m0.div_euclid(12), m0.rem_euclid(12) + 1);
    let days = days_from_civil(y, m as u32, 1) + d - 1;
    let local = days * SECS_PER_DAY + h * 3600 + mi * 60 + s;
    (local - tz_secs(emu)) as u32
}

/// ?GetCurrentTime@CTime@@SA?AV1@XZ (result)
fn time_now(emu: &mut Emu, a: &Args) -> Step {
    let ft = system_filetime(emu);
    let secs = (filetime_to_unix_ms(ft) / 1000.0).floor() as i64;
    mem::w32(emu, a.r[0], secs as u32);
    done(a.r[0])
}

/// ?GetLocalTm@CTime@@QBAPAUtm@@PAU2@@Z (this, ptm): localtime into ptm, or MFC's static tm.
fn time_local_tm(emu: &mut Emu, a: &Args) -> Step {
    let t = mem::r32(emu, a.r[0]);
    let ptm = if a.r[1] != 0 { a.r[1] } else { addr(emu, STATIC_TM) };
    let f = local_tm(emu, t);
    for (i, v) in f.iter().enumerate() {
        mem::w32(emu, ptm + 4 * i as u32, *v as u32);
    }
    done(ptm)
}

/// localtime: struct tm's nine fields of time_t `t`.
pub fn local_tm(emu: &mut Emu, t: u32) -> [i64; 9] {
    let local = t as i32 as i64 + tz_secs(emu);
    let days = local.div_euclid(SECS_PER_DAY);
    let secs = local.rem_euclid(SECS_PER_DAY);
    let (y, m, d) = civil_from_days(days);
    let yday = days - days_from_civil(y, 1, 1);
    let wday = (days + EPOCH_WEEKDAY).rem_euclid(7);
    [secs % 60, secs / 60 % 60, secs / 3600, d as i64, m as i64 - 1, y - TM_YEAR_BASE, wday, yday, 0]
}

/// ?AfxMessageBox@@YAHPBGII@Z (lpszText, nType, nIDHelp): through CWinApp::DoMessageBox.
fn message_box(emu: &mut Emu, a: &Args) -> Step {
    let [text, ty, help, _] = a.r;
    message_box_step(emu, text, ty, help)
}

fn message_box_step(emu: &mut Emu, text: u32, ty: u32, help: u32) -> Step {
    let app = app(emu);
    if app != 0 {
        return vcall(emu, app, VT_DO_MESSAGE_BOX, &[text, ty, help], |_, r| done(r));
    }
    api(emu, "MessageBoxW", vec![0, text, 0, ty], |_, r| done(r))
}

/// ?AfxMessageBox@@YAHIII@Z (nIDPrompt, nType, nIDHelp): the prompt is a string resource.
fn message_box_id(emu: &mut Emu, a: &Args) -> Step {
    let [id, ty, help, _] = a.r;
    let help = if help == u32::MAX { id } else { help };
    let s = kernel::heap_alloc(emu, 4, false);
    cstring::init(emu, s);
    cstring::load_string(emu, s, id);
    let text = mem::r32(emu, s);
    let step = message_box_step(emu, text, ty, help);
    super::cont::seq(emu, step, move |e, r| {
        cstring::release(e, s);
        kernel::heap_free(e, s);
        done(r)
    })
}

fn wait_cursor(emu: &mut Emu, code: u32) -> Step {
    let app = app(emu);
    if app == 0 {
        return done(0);
    }
    vcall(emu, app, VT_DO_WAIT_CURSOR, &[code], |_, _| done(0))
}

/// ?BeginWaitCursor@CCmdTarget@@QAAXXZ
fn begin_wait_cursor(emu: &mut Emu, _: &Args) -> Step {
    wait_cursor(emu, 1)
}

/// ?EndWaitCursor@CCmdTarget@@QAAXXZ
fn end_wait_cursor(emu: &mut Emu, _: &Args) -> Step {
    wait_cursor(emu, u32::MAX)
}

/// ?AfxGetModuleState@@YAPAVAFX_MODULE_STATE@@XZ
fn get_module_state(emu: &mut Emu, _: &Args) -> Step {
    done(addr(emu, data::MODULE_STATE))
}

/// ?AfxFindResourceHandle@@YAPAUHINSTANCE__@@PBG0@Z: the application's resources.
fn find_resource_handle(emu: &mut Emu, _: &Args) -> Step {
    let ms = addr(emu, data::MODULE_STATE);
    done(mem::r32(emu, ms + MS_HRES))
}

/// ?AfxSocketInit@@YAHPAUWSAData@@@Z: WSAStartup(1.1).
fn socket_init(emu: &mut Emu, a: &Args) -> Step {
    let data = if a.r[0] != 0 { a.r[0] } else { kernel::heap_alloc(emu, SIZEOF_WSADATA, true) };
    let r = hcall(emu, "ws2.dll", "WSAStartup", &[WINSOCK_VERSION_1_1, data]);
    if a.r[0] == 0 {
        kernel::heap_free(emu, data);
    }
    done(u32::from(r == 0))
}

/// ?OnFinalRelease@CCmdTarget@@UAAXXZ: delete this.
fn cmdtarget_final_release(emu: &mut Emu, a: &Args) -> Step {
    delete_object(emu, a.r[0])
}

fn ret0(_: &mut Emu, _: &Args) -> Step {
    done(0)
}

fn ret1(_: &mut Emu, _: &Args) -> Step {
    done(1)
}

fn ret_notimpl(_: &mut Emu, _: &Args) -> Step {
    done(E_NOTIMPL)
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (MFC, "??2@YAPAXI@Z", op_new),
    (MFC, "??3@YAXPAX@Z", op_delete),
    (MFC, "??3CObject@@SAXPAX@Z", op_delete),
    (MFC, "??3CObject@@SAXPAX0@Z", op_delete),
    (MFC, "?Create@CPlex@@SAPAU1@AAPAU1@II@Z", plex_create),
    (MFC, "?FreeDataChain@CPlex@@QAAXXZ", plex_free_chain),
    (MFC, "??0CTime@@QAA@HHHHHHH@Z", time_ctor),
    (MFC, "?GetCurrentTime@CTime@@SA?AV1@XZ", time_now),
    (MFC, "?GetLocalTm@CTime@@QBAPAUtm@@PAU2@@Z", time_local_tm),
    (MFC, "?AfxMessageBox@@YAHPBGII@Z", message_box),
    (MFC, "?AfxMessageBox@@YAHIII@Z", message_box_id),
    (MFC, "?BeginWaitCursor@CCmdTarget@@QAAXXZ", begin_wait_cursor),
    (MFC, "?EndWaitCursor@CCmdTarget@@QAAXXZ", end_wait_cursor),
    (MFC, "?AfxGetModuleState@@YAPAVAFX_MODULE_STATE@@XZ", get_module_state),
    (MFC, "?AfxFindResourceHandle@@YAPAUHINSTANCE__@@PBG0@Z", find_resource_handle),
    (MFC, "?AfxSocketInit@@YAHPAUWSAData@@@Z", socket_init),
    (MFC, "?OnFinalRelease@CCmdTarget@@UAAXXZ", cmdtarget_final_release),
    (MFC, "?IsInvokeAllowed@CCmdTarget@@UAAHJ@Z", ret1),
    (MFC, "?GetDispatchIID@CCmdTarget@@UAAHPAU_GUID@@@Z", ret0),
    (MFC, "?GetTypeInfoCount@CCmdTarget@@UAAIXZ", ret0),
    (MFC, "?GetTypeLibCache@CCmdTarget@@UAAPAVCTypeLibCache@@XZ", ret0),
    (MFC, "?GetTypeLib@CCmdTarget@@UAAJKPAPAUITypeLib@@@Z", ret_notimpl),
    (MFC, "?GetDispatchMap@CCmdTarget@@MBAPBUAFX_DISPMAP@@XZ", ret0),
    (MFC, "?GetConnectionMap@CCmdTarget@@MBAPBUAFX_CONNECTIONMAP@@XZ", ret0),
    (MFC, "?GetInterfaceMap@CCmdTarget@@MBAPBUAFX_INTERFACEMAP@@XZ", ret0),
    (MFC, "?GetEventSinkMap@CCmdTarget@@MBAPBUAFX_EVENTSINKMAP@@XZ", ret0),
    (MFC, "?OnCreateAggregates@CCmdTarget@@UAAHXZ", ret1),
    (MFC, "?GetInterfaceHook@CCmdTarget@@UAAPAUIUnknown@@PBX@Z", ret0),
    (MFC, "?GetExtraConnectionPoints@CCmdTarget@@MAAHPAVCPtrArray@@@Z", ret0),
    (MFC, "?GetConnectionHook@CCmdTarget@@MAAPAUIConnectionPoint@@ABU_GUID@@@Z", ret0),
    (OLE, "?AfxEnableControlContainer@@YAXPAVCOccManager@@@Z", ret0),
];
