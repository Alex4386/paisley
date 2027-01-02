//! The static data of the built-in MFC in guest memory: module state, the shared empty CString, runtime classes,
//! message maps, vtables, the wndTop/wndBottom/wndTopMost objects and CFrameWnd::rectDefault. Built once, on the
//! first import of an exported object or the first native call that needs one.

use super::classes::{self, CLASSES};
use super::cont::{done, Step};
use super::layout::*;
use super::maps::{self, MAPS};
use super::slots::{self, Slots, NOP1, PURECALL};
use super::{thunk, Args, Native, INTERNAL, MFC};
use crate::emu::Emu;
use crate::{kernel, mem};

const BLOCK_SIZE: u32 = 0x3000;

pub const MODULE_STATE: &str = "module_state";
pub const NIL_STRING: &str = "nil_string";
/// afxEmptyString: a CString whose data is the shared empty string.
pub const EMPTY_STRING: &str = "empty_string";
pub const STATIC_TM: &str = "static_tm";
pub const AFX_WND_CLASS: &str = "afx_wnd_class";
pub const AFX_FRAME_CLASS: &str = "afx_frame_class";
/// The CResourceException AfxThrowResourceException throws (not auto-deleted).
pub const RESOURCE_EXCEPTION: &str = "resource_exception";
pub const WND_TOP: &str = "?wndTop@CWnd@@2V1@B";
pub const WND_BOTTOM: &str = "?wndBottom@CWnd@@2V1@B";
pub const WND_TOPMOST: &str = "?wndTopMost@CWnd@@2V1@B";
pub const RECT_DEFAULT: &str = "?rectDefault@CFrameWnd@@2VCRect@@B";
pub const VT_WND: &str = "vt:CWnd";
pub const VT_WINAPP: &str = "vt:CWinApp";
pub const VT_DC: &str = "vt:CDC";
pub const VT_PAINTDC: &str = "vt:CPaintDC";
pub const VT_CLIENTDC: &str = "vt:CClientDC";
pub const VT_FILE: &str = "vt:CFile";
pub const VT_DIALOG: &str = "vt:CDialog";
pub const VT_FILEDIALOG: &str = "vt:CFileDialog";
pub const VT_FRAMEWND: &str = "vt:CFrameWnd";
pub const VT_EXCEPTION: &str = "vt:CException";
pub const VT_FILEEXCEPTION: &str = "vt:CFileException";
pub const VT_SYNCOBJECT: &str = "vt:CSyncObject";
pub const VT_PTRLIST: &str = "vt:CPtrList";
pub const VT_TESTCMDUI: &str = "vt:CTestCmdUI";
pub const VT_WINTHREAD: &str = "vt:CWinThread";
pub const VT_IMAGELIST: &str = "vt:CImageList";
/// Window classes CWnd::PreCreateWindow and CFrameWnd::PreCreateWindow use when none is given.
const AFX_WND: &str = "AfxWnd42u";
const AFX_FRAME: &str = "AfxFrameOrView42u";
/// CW_USEDEFAULT: rectDefault is (CW_USEDEFAULT, CW_USEDEFAULT, 0, 0).
const CW_USEDEFAULT: u32 = 0x8000_0000;

/// Exported data objects the loader may resolve.
pub fn is_data_export(name: &str) -> bool {
    [WND_TOP, WND_BOTTOM, WND_TOPMOST, RECT_DEFAULT].contains(&name)
        || maps::is_map_export(name)
        || classes::is_class_export(name)
}

struct Bump {
    next: u32,
    end: u32,
}

impl Bump {
    fn take(&mut self, size: u32) -> u32 {
        let a = (self.next + 3) & !3;
        assert!(a + size <= self.end, "built-in MFC static data block is full");
        self.next = a + size;
        a
    }
}

fn words(emu: &mut Emu, at: u32, w: &[u32]) {
    for (i, v) in w.iter().enumerate() {
        mem::w32(emu, at + 4 * i as u32, *v);
    }
}

fn vtable(emu: &mut Emu, b: &mut Bump, key: &'static str, slots: Slots) {
    let at = b.take(4 * slots.0.len() as u32);
    for (i, s) in slots.0.iter().enumerate() {
        let t = thunk(emu, s);
        mem::w32(emu, at + 4 * i as u32, t);
    }
    emu.mfc.addrs.insert(key, at);
}

fn astr(emu: &mut Emu, b: &mut Bump, s: &str) -> u32 {
    let at = b.take(s.len() as u32 + 1);
    let mut bytes = s.as_bytes().to_vec();
    bytes.push(0);
    mem::write(emu, at, &bytes);
    at
}

fn wstr(emu: &mut Emu, b: &mut Bump, key: &'static str, s: &str) {
    let units: Vec<u16> = s.encode_utf16().collect();
    let at = b.take(2 * (units.len() as u32 + 1));
    super::write_units(emu, at, &units);
    emu.mfc.addrs.insert(key, at);
}

pub fn build(emu: &mut Emu) {
    if emu.mfc.built {
        return;
    }
    emu.mfc.built = true;
    // From the process heap: pages of its own would shift where the application's own allocations land.
    let base = kernel::heap_alloc(emu, BLOCK_SIZE, true);
    let mut b = Bump { next: base, end: base + BLOCK_SIZE };

    let ms = b.take(SIZEOF_MODULE_STATE);
    emu.mfc.addrs.insert(MODULE_STATE, ms);
    let nil = b.take(16);
    words(emu, nil, &[u32::MAX, 0, 0, 0]);
    emu.mfc.addrs.insert(NIL_STRING, nil);
    let empty = b.take(4);
    mem::w32(emu, empty, nil + STR_HDR);
    emu.mfc.addrs.insert(EMPTY_STRING, empty);
    let tm = b.take(SIZEOF_TM);
    emu.mfc.addrs.insert(STATIC_TM, tm);
    wstr(emu, &mut b, AFX_WND_CLASS, AFX_WND);
    wstr(emu, &mut b, AFX_FRAME_CLASS, AFX_FRAME);
    let rect = b.take(16);
    words(emu, rect, &[CW_USEDEFAULT, CW_USEDEFAULT, 0, 0]);
    emu.mfc.addrs.insert(RECT_DEFAULT, rect);

    // Runtime classes: name, size, schema, pfnCreateObject, pfnGetBaseClass, m_pNextClass.
    for &(name, _, size, export) in CLASSES {
        let rtc = b.take(SIZEOF_RTC);
        emu.mfc.addrs.insert(export, rtc);
        let n = astr(emu, &mut b, name);
        let base_fn = thunk(emu, &format!("base:{name}"));
        words(emu, rtc, &[n, size, 0xffff, 0, base_fn, 0]);
    }

    // Message maps: {pfnGetBaseMap, lpEntries}, entries ended by a zero entry.
    for (i, m) in MAPS.iter().enumerate() {
        let entries = b.take(SIZEOF_MSGMAP_ENTRY * (m.entries.len() as u32 + 1));
        for (j, &(msg, code, id, last, sig, pfn)) in m.entries.iter().enumerate() {
            let f = thunk(emu, pfn);
            words(emu, entries + SIZEOF_MSGMAP_ENTRY * j as u32, &[msg, code, id, last, sig, f]);
        }
        words(emu, entries + SIZEOF_MSGMAP_ENTRY * m.entries.len() as u32, &[0; 6]);
        let map = b.take(8);
        let f = thunk(emu, &format!("basemap:{i}"));
        words(emu, map, &[f, entries]);
        emu.mfc.addrs.insert(m.key, map);
    }

    // Vtables.
    vtable(emu, &mut b, VT_WND, slots::cwnd());
    vtable(emu, &mut b, VT_DIALOG, slots::dialog());
    vtable(emu, &mut b, VT_FILEDIALOG, slots::file_dialog());
    vtable(emu, &mut b, VT_FRAMEWND, slots::frame());
    vtable(emu, &mut b, VT_WINAPP, slots::winapp());
    vtable(emu, &mut b, VT_WINTHREAD, slots::winthread());
    vtable(emu, &mut b, VT_IMAGELIST, Slots::object("CImageList", "dtor:CImageList"));
    vtable(emu, &mut b, VT_PTRLIST, Slots::object("CPtrList", "dtor:CPtrList"));
    vtable(emu, &mut b, VT_DC, slots::dc("CDC", "dtor:CDC"));
    vtable(emu, &mut b, VT_PAINTDC, slots::dc("CPaintDC", "dtor:CPaintDC"));
    vtable(emu, &mut b, VT_CLIENTDC, slots::dc("CClientDC", "dtor:CClientDC"));
    vtable(emu, &mut b, VT_FILE, slots::file());
    vtable(emu, &mut b, VT_EXCEPTION, slots::exception("CException"));
    vtable(emu, &mut b, VT_FILEEXCEPTION, slots::file_exception());
    vtable(emu, &mut b, VT_SYNCOBJECT, slots::sync());
    let cmdui = Slots(slots::TESTCMDUI.iter().map(|s| s.to_string()).collect());
    vtable(emu, &mut b, VT_TESTCMDUI, cmdui);
    let res_vt = b.take(4 * 7);
    for (i, s) in slots::exception("CResourceException").0.iter().enumerate() {
        let t = thunk(emu, s);
        mem::w32(emu, res_vt + 4 * i as u32, t);
    }

    // The static CResourceException.
    let res = b.take(SIZEOF_CSIMPLEEXCEPTION);
    mem::fill(emu, res, SIZEOF_CSIMPLEEXCEPTION as usize, 0);
    mem::w32(emu, res, res_vt);
    emu.mfc.addrs.insert(RESOURCE_EXCEPTION, res);

    // wndTop / wndBottom / wndTopMost: CWnd objects whose m_hWnd is HWND_TOP / HWND_BOTTOM / HWND_TOPMOST.
    let vt_wnd = emu.mfc.addrs[VT_WND];
    for (key, h) in [(WND_TOP, 0u32), (WND_BOTTOM, 1), (WND_TOPMOST, u32::MAX)] {
        let w = b.take(SIZEOF_CWND);
        super::wndmap::construct_cwnd(emu, w, vt_wnd, ms);
        mem::w32(emu, w + WND_HWND, h);
        emu.mfc.addrs.insert(key, w);
    }
}

/// AssertValid / Dump / Serialize: nothing in a release build.
fn nop(_: &mut Emu, _: &Args) -> Step {
    done(0)
}

/// _purecall: a pure virtual function was called.
fn purecall(emu: &mut Emu, _: &Args) -> Step {
    super::warn(emu, "pure virtual function called");
    done(0)
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (INTERNAL, NOP1, nop),
    (INTERNAL, PURECALL, purecall),
    (MFC, "?Serialize@CObject@@UAAXAAVCArchive@@@Z", nop),
];
