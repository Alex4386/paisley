//! Built-in MFC for Windows CE: mfcce400.dll (MFC 4.x for CE, Unicode) and olece400.dll, implemented natively.
//!
//! Applications link to these DLLs by ordinal; `ordinals.rs` names the ordinals (recovered from the release and
//! debug builds by tools/mfc-ordinals). Every export an application is known to import is implemented here with the
//! object layouts and behaviour of the release DLL (read from its disassembly), so application code that reads MFC
//! objects directly or overrides MFC virtual functions keeps working. Exports without an implementation resolve to
//! the loader's "unimplemented" stub like any other HLE export.
//!
//! The built-in DLLs stand in when the files are missing, or always with `Config::native_mfc`.

pub mod app;
mod classes;
pub mod cont;
pub mod cstring;
mod data;
mod dialog;
pub mod except;
pub mod file;
mod filetime;
mod frame;
mod framecmd;
mod framelayout;
mod framemsg;
pub mod gdi;
mod gdiex;
pub mod layout;
mod maps;
pub mod misc;
mod modal;
pub mod msg;
pub mod ordinals;
mod slots;
mod strex;
mod sync;
pub mod thread;
pub mod wnd;
mod wndex;
mod wndmap;

use crate::api::{ApiCall, ApiResult, ApiTable};
use crate::emu::Emu;
use crate::kernel::{self, ThreadId};
use crate::{loader, mem};
use cont::Step;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

pub const MFC: &str = "mfcce400.dll";
pub const OLE: &str = "olece400.dll";
/// Internal entry points (continuations, deleting destructors, ...) that are not exports.
pub const INTERNAL: &str = "mfc.internal";

/// Arguments of a native function: R0..R3 and the caller's SP (stack arguments; 0 for direct native calls).
pub struct Args {
    pub r: [u32; 4],
    pub sp: u32,
}

impl Args {
    /// Argument word `i` (stack arguments from the 5th on).
    pub fn get(&self, emu: &mut Emu, i: usize) -> u32 {
        if i < 4 { self.r[i] } else { mem::r32(emu, self.sp.wrapping_add(4 * (i as u32 - 4))) }
    }
}

pub type Native = fn(&mut Emu, &Args) -> Step;

#[derive(Default)]
pub struct MfcState {
    /// Named static objects (exported data, runtime classes, vtables, message maps). Empty until first needed.
    pub addrs: HashMap<&'static str, u32>,
    pub built: bool,
    /// Pending guest calls of native functions, per thread.
    pub conts: HashMap<ThreadId, Vec<cont::Frame>>,
    /// AfxHookWindowCreate: the CWnd being created, and the class procedure its window starts with.
    pub wnd_init: HashMap<ThreadId, u32>,
    pub init_proc: HashMap<ThreadId, u32>,
    /// The message being handled per thread (CWnd::Default), saved around nested messages.
    pub last_sent: HashMap<ThreadId, [u32; 4]>,
    /// Handle maps: permanent objects (attached by the application) and temporary ones made by FromHandle.
    pub wnd_perm: HashMap<u32, u32>,
    pub wnd_temp: HashMap<u32, u32>,
    pub dc_perm: HashMap<u32, u32>,
    pub dc_temp: HashMap<u32, u32>,
    /// Message map chains per vtable (entry arrays, most derived first).
    pub map_cache: HashMap<u32, Vec<u32>>,
    /// "WCE_" classes registered for CreateEx.
    pub wce_classes: HashSet<String>,
    /// AfxRegisterWndClass names (guest copies).
    pub afx_classes: HashMap<String, u32>,
    /// Top AFX_EXCEPTION_LINK per thread.
    pub exc_top: HashMap<ThreadId, u32>,
}

fn all_natives() -> impl Iterator<Item = &'static (&'static str, &'static str, Native)> {
    app::FUNCS
        .iter()
        .chain(cstring::FUNCS)
        .chain(except::FUNCS)
        .chain(file::FUNCS)
        .chain(gdi::FUNCS)
        .chain(misc::FUNCS)
        .chain(msg::FUNCS)
        .chain(thread::FUNCS)
        .chain(wnd::FUNCS)
        .chain(wndmap::FUNCS)
        .chain(data::FUNCS)
        .chain(classes::FUNCS)
        .chain(maps::FUNCS)
        .chain(strex::FUNCS)
        .chain(sync::FUNCS)
        .chain(wndex::FUNCS)
        .chain(filetime::FUNCS)
        .chain(gdiex::FUNCS)
        .chain(dialog::FUNCS)
        .chain(modal::FUNCS)
        .chain(frame::FUNCS)
        .chain(framecmd::FUNCS)
        .chain(framelayout::FUNCS)
        .chain(framemsg::FUNCS)
}

fn index() -> &'static HashMap<(&'static str, &'static str), Native> {
    static INDEX: OnceLock<HashMap<(&'static str, &'static str), Native>> = OnceLock::new();
    INDEX.get_or_init(|| all_natives().map(|&(d, n, f)| ((d, n), f)).collect())
}

pub fn register(t: &mut ApiTable) {
    for &(dll, name, _) in all_natives() {
        t.def(dll, name, dispatch);
    }
    t.def(INTERNAL, cont::CONTINUE, cont::resume);
    // Variadic: reads its arguments through the ApiCall.
    t.def(MFC, cstring::FORMAT, cstring::format);
}

fn dispatch(emu: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let Some(&f) = index().get(&(c.dll, c.name)) else { return ApiResult::Ret(0) };
    let a = Args { r: c.regs, sp: c.sp };
    let step = f(emu, &a);
    cont::run(emu, c, step)
}

/// The native function behind a thunk address, if it is one of ours.
pub fn native_at(emu: &Emu, addr: u32) -> Option<Native> {
    let d = loader::api_for_thunk(emu, addr)?;
    if d.dll != MFC && d.dll != OLE && d.dll != INTERNAL {
        return None;
    }
    index().get(&(d.dll, d.name)).copied()
}

/// Address of an exported data object of the built-in DLLs (None for anything else).
pub fn data_export(emu: &mut Emu, dll: &str, name: &str) -> Option<u32> {
    if !dll.eq_ignore_ascii_case(MFC) && !dll.eq_ignore_ascii_case(OLE) {
        return None;
    }
    if !data::is_data_export(name) {
        return None;
    }
    Some(addr(emu, name))
}

/// A named static object (builds the static data on first use). 0 if unknown.
pub fn addr(emu: &mut Emu, name: &str) -> u32 {
    if !emu.mfc.built {
        data::build(emu);
    }
    emu.mfc.addrs.get(name).copied().unwrap_or(0)
}

/// Thunk address of one of our exports or internal entry points.
pub fn thunk(emu: &mut Emu, name: &str) -> u32 {
    let dll = if name.starts_with('?') { MFC } else { INTERNAL };
    loader::thunk_for(emu, dll, name)
}

pub fn tid(emu: &Emu) -> ThreadId {
    kernel::current_thread(emu)
}

/// The application object (module state m_pCurrentWinApp).
pub fn app(emu: &mut Emu) -> u32 {
    let ms = addr(emu, data::MODULE_STATE);
    mem::r32(emu, ms + layout::MS_APP)
}

/// UTF-16 units of the string at `p` up to its NUL (empty for NULL).
pub fn wunits(emu: &mut Emu, p: u32) -> Vec<u16> {
    let mut v = Vec::new();
    if p == 0 {
        return v;
    }
    let mut a = p;
    loop {
        let u = mem::r16(emu, a) as u16;
        if u == 0 || v.len() >= 1 << 20 {
            return v;
        }
        v.push(u);
        a += 2;
    }
}

/// Writes units plus a NUL.
pub fn write_units(emu: &mut Emu, p: u32, units: &[u16]) {
    let mut b = Vec::with_capacity(units.len() * 2 + 2);
    for u in units {
        b.extend_from_slice(&u.to_le_bytes());
    }
    b.extend_from_slice(&[0, 0]);
    mem::write(emu, p, &b);
}

/// A heap copy of a NUL-terminated UTF-16 string (_wcsdup). 0 for NULL.
pub fn wcsdup(emu: &mut Emu, p: u32) -> u32 {
    if p == 0 {
        return 0;
    }
    let u = wunits(emu, p);
    let d = kernel::heap_alloc(emu, (u.len() as u32 + 1) * 2, false);
    if d != 0 {
        write_units(emu, d, &u);
    }
    d
}

pub fn free(emu: &mut Emu, p: u32) {
    if p != 0 {
        kernel::heap_free(emu, p);
    }
}

pub fn log(emu: &mut Emu, msg: &str) {
    emu.log(crate::platform::LogLevel::Debug, "mfc", msg);
}

pub fn warn(emu: &mut Emu, msg: &str) {
    emu.log(crate::platform::LogLevel::Warn, "mfc", msg);
}
