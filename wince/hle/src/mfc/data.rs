//! The static data of the built-in MFC in guest memory: module state, the shared empty CString, runtime classes,
//! message maps, vtables and the wndTop/wndBottom/wndTopMost objects. Built once, on the first import of an exported
//! object or the first native call that needs one.

use super::cont::{done, Step};
use super::layout::*;
use super::{addr, thunk, Args, Native, INTERNAL, MFC};
use crate::emu::Emu;
use crate::{kernel, mem};

const BLOCK_SIZE: u32 = 0x2000;

pub const MODULE_STATE: &str = "module_state";
pub const NIL_STRING: &str = "nil_string";
pub const STATIC_TM: &str = "static_tm";
pub const AFX_WND_CLASS: &str = "afx_wnd_class";
pub const WND_TOP: &str = "?wndTop@CWnd@@2V1@B";
pub const WND_BOTTOM: &str = "?wndBottom@CWnd@@2V1@B";
pub const WND_TOPMOST: &str = "?wndTopMost@CWnd@@2V1@B";
pub const MAP_CMDTARGET: &str = "?messageMap@CCmdTarget@@1UAFX_MSGMAP@@B";
pub const MAP_WND: &str = "?messageMap@CWnd@@1UAFX_MSGMAP@@B";
pub const MAP_WINAPP: &str = "?messageMap@CWinApp@@1UAFX_MSGMAP@@B";
pub const VT_WND: &str = "vt:CWnd";
pub const VT_WINAPP: &str = "vt:CWinApp";
pub const VT_DC: &str = "vt:CDC";
pub const VT_PAINTDC: &str = "vt:CPaintDC";
pub const VT_FILE: &str = "vt:CFile";
pub const VT_FILEDIALOG: &str = "vt:CFileDialog";
pub const VT_FILEEXCEPTION: &str = "vt:CFileException";
pub const VT_TESTCMDUI: &str = "vt:CTestCmdUI";
pub const VT_WINTHREAD: &str = "vt:CWinThread";
pub const VT_IMAGELIST: &str = "vt:CImageList";
/// Name of the window class CWnd::PreCreateWindow uses when none is given.
const AFX_WND: &str = "AfxWnd42u";

/// Runtime classes: (class, base class, object size, exported CRuntimeClass name).
pub const CLASSES: &[(&str, &str, u32, &str)] = &[
    ("CObject", "", 4, "?classCObject@CObject@@2UCRuntimeClass@@B"),
    ("CCmdTarget", "CObject", SIZEOF_CCMDTARGET, "?classCCmdTarget@CCmdTarget@@2UCRuntimeClass@@B"),
    ("CWnd", "CCmdTarget", SIZEOF_CWND, "?classCWnd@CWnd@@2UCRuntimeClass@@B"),
    ("CWinThread", "CCmdTarget", SIZEOF_CWINTHREAD, "?classCWinThread@CWinThread@@2UCRuntimeClass@@B"),
    ("CWinApp", "CWinThread", SIZEOF_CWINAPP, "?classCWinApp@CWinApp@@2UCRuntimeClass@@B"),
    ("CDC", "CObject", SIZEOF_CDC, "?classCDC@CDC@@2UCRuntimeClass@@B"),
    ("CPaintDC", "CDC", PDC_PS + SIZEOF_PAINTSTRUCT, "?classCPaintDC@CPaintDC@@2UCRuntimeClass@@B"),
    ("CGdiObject", "CObject", 8, "?classCGdiObject@CGdiObject@@2UCRuntimeClass@@B"),
    ("CBitmap", "CGdiObject", 8, "?classCBitmap@CBitmap@@2UCRuntimeClass@@B"),
    ("CFont", "CGdiObject", 8, "?classCFont@CFont@@2UCRuntimeClass@@B"),
    ("CRgn", "CGdiObject", 8, "?classCRgn@CRgn@@2UCRuntimeClass@@B"),
    ("CFile", "CObject", SIZEOF_CFILE, "?classCFile@CFile@@2UCRuntimeClass@@B"),
    ("CException", "CObject", 8, "?classCException@CException@@2UCRuntimeClass@@B"),
    ("CFileException", "CException", SIZEOF_CFILEEXCEPTION, "?classCFileException@CFileException@@2UCRuntimeClass@@B"),
    ("CDialog", "CWnd", 0x64, "?classCDialog@CDialog@@2UCRuntimeClass@@B"),
    ("CCommonDialog", "CDialog", 0x64, "?classCCommonDialog@CCommonDialog@@2UCRuntimeClass@@B"),
    ("CFileDialog", "CCommonDialog", SIZEOF_CFILEDIALOG, "?classCFileDialog@CFileDialog@@2UCRuntimeClass@@B"),
    ("CImageList", "CObject", SIZEOF_CIMAGELIST, "?classCImageList@CImageList@@2UCRuntimeClass@@B"),
];
const C_OBJECT: usize = 0;
const C_CMDTARGET: usize = 1;
const C_WND: usize = 2;
const C_WINTHREAD: usize = 3;
const C_WINAPP: usize = 4;
const C_DC: usize = 5;
const C_PAINTDC: usize = 6;
const C_GDIOBJECT: usize = 7;
const C_BITMAP: usize = 8;
const C_FONT: usize = 9;
const C_RGN: usize = 10;
const C_FILE: usize = 11;
const C_EXCEPTION: usize = 12;
const C_FILEEXCEPTION: usize = 13;
const C_DIALOG: usize = 14;
const C_COMMONDIALOG: usize = 15;
const C_FILEDIALOG: usize = 16;
pub(super) const C_IMAGELIST: usize = 17;

/// Exported data objects the loader may resolve.
pub const DATA_EXPORTS: &[&str] = &[
    WND_TOP,
    WND_BOTTOM,
    WND_TOPMOST,
    MAP_CMDTARGET,
    MAP_WND,
    MAP_WINAPP,
    "?classCObject@CObject@@2UCRuntimeClass@@B",
    "?classCCmdTarget@CCmdTarget@@2UCRuntimeClass@@B",
    "?classCWnd@CWnd@@2UCRuntimeClass@@B",
    "?classCWinThread@CWinThread@@2UCRuntimeClass@@B",
    "?classCWinApp@CWinApp@@2UCRuntimeClass@@B",
    "?classCDC@CDC@@2UCRuntimeClass@@B",
    "?classCPaintDC@CPaintDC@@2UCRuntimeClass@@B",
    "?classCGdiObject@CGdiObject@@2UCRuntimeClass@@B",
    "?classCBitmap@CBitmap@@2UCRuntimeClass@@B",
    "?classCFont@CFont@@2UCRuntimeClass@@B",
    "?classCRgn@CRgn@@2UCRuntimeClass@@B",
    "?classCFile@CFile@@2UCRuntimeClass@@B",
    "?classCException@CException@@2UCRuntimeClass@@B",
    "?classCFileException@CFileException@@2UCRuntimeClass@@B",
    "?classCDialog@CDialog@@2UCRuntimeClass@@B",
    "?classCCommonDialog@CCommonDialog@@2UCRuntimeClass@@B",
    "?classCFileDialog@CFileDialog@@2UCRuntimeClass@@B",
];

const CMDTARGET_SLOTS: [&str; 16] = [
    "?OnCmdMsg@CCmdTarget@@UAAHIHPAXPAUAFX_CMDHANDLERINFO@@@Z",
    "?OnFinalRelease@CCmdTarget@@UAAXXZ",
    "?IsInvokeAllowed@CCmdTarget@@UAAHJ@Z",
    "?GetDispatchIID@CCmdTarget@@UAAHPAU_GUID@@@Z",
    "?GetTypeInfoCount@CCmdTarget@@UAAIXZ",
    "?GetTypeLibCache@CCmdTarget@@UAAPAVCTypeLibCache@@XZ",
    "?GetTypeLib@CCmdTarget@@UAAJKPAPAUITypeLib@@@Z",
    "?GetMessageMap@CCmdTarget@@MBAPBUAFX_MSGMAP@@XZ",
    "?GetDispatchMap@CCmdTarget@@MBAPBUAFX_DISPMAP@@XZ",
    "?GetConnectionMap@CCmdTarget@@MBAPBUAFX_CONNECTIONMAP@@XZ",
    "?GetInterfaceMap@CCmdTarget@@MBAPBUAFX_INTERFACEMAP@@XZ",
    "?GetEventSinkMap@CCmdTarget@@MBAPBUAFX_EVENTSINKMAP@@XZ",
    "?OnCreateAggregates@CCmdTarget@@UAAHXZ",
    "?GetInterfaceHook@CCmdTarget@@UAAPAUIUnknown@@PBX@Z",
    "?GetExtraConnectionPoints@CCmdTarget@@MAAHPAVCPtrArray@@@Z",
    "?GetConnectionHook@CCmdTarget@@MAAPAUIConnectionPoint@@ABU_GUID@@@Z",
];
/// CCmdTarget slot index of GetMessageMap and OnFinalRelease within CMDTARGET_SLOTS.
const CT_GET_MESSAGE_MAP: usize = 7;
const CT_ON_FINAL_RELEASE: usize = 1;

const WND_SLOTS: [&str; 25] = [
    "?PreSubclassWindow@CWnd@@UAAXXZ",
    "?Create@CWnd@@UAAHPBG0KABUtagRECT@@PAV1@IPAUCCreateContext@@@Z",
    "?DestroyWindow@CWnd@@UAAHXZ",
    "?PreCreateWindow@CWnd@@UAAHAAUtagCREATESTRUCTW@@@Z",
    "?CalcWindowRect@CWnd@@UAAXPAUtagRECT@@I@Z",
    "?GetScrollBarCtrl@CWnd@@UBAPAVCScrollBar@@H@Z",
    "?WinHelp@CWnd@@UAAXKI@Z",
    "?ContinueModal@CWnd@@UAAHXZ",
    "?EndModalLoop@CWnd@@UAAXH@Z",
    "?OnCommand@CWnd@@MAAHIJ@Z",
    "?OnNotify@CWnd@@MAAHIJPAJ@Z",
    "?GetSuperWndProcAddr@CWnd@@MAAPAP6AJPAUHWND__@@IIJ@ZXZ",
    "?DoDataExchange@CWnd@@MAAXPAVCDataExchange@@@Z",
    "?BeginModalState@CWnd@@UAAXXZ",
    "?EndModalState@CWnd@@UAAXXZ",
    "?PreTranslateMessage@CWnd@@UAAHPAUtagMSG@@@Z",
    "?OnAmbientProperty@CWnd@@UAAHPAVCOleControlSite@@JPAUtagVARIANT@@@Z",
    "?WindowProc@CWnd@@MAAJIIJ@Z",
    "?OnWndMsg@CWnd@@MAAHIIJPAJ@Z",
    "?DefWindowProcW@CWnd@@MAAJIIJ@Z",
    "?PostNcDestroy@CWnd@@MAAXXZ",
    "?OnChildNotify@CWnd@@MAAHIIJPAJ@Z",
    "?CheckAutoCenter@CWnd@@UAAHXZ",
    "?IsFrameWnd@CWnd@@UBAHXZ",
    "?SetOccDialogInfo@CWnd@@MAAHPAU_AFX_OCC_DIALOG_INFO@@@Z",
];

const DIALOG_SLOTS: [&str; 6] = [
    "?DoModal@CFileDialog@@UAAHXZ",
    "?OnInitDialog@CDialog@@UAAHXZ",
    "?OnSetFont@CDialog@@UAAXPAVCFont@@@Z",
    "?OnOK@CDialog@@MAAXXZ",
    "?OnCancel@CDialog@@MAAXXZ",
    "?PreInitDialog@CDialog@@MAAXXZ",
];

const WINAPP_SLOTS: [&str; 18] = [
    "?InitInstance@CWinApp@@UAAHXZ",
    "?Run@CWinApp@@UAAHXZ",
    "?PreTranslateMessage@CWinThread@@UAAHPAUtagMSG@@@Z",
    "?PumpMessage@CWinThread@@UAAHXZ",
    "?OnIdle@CWinApp@@UAAHJ@Z",
    "?IsIdleMessage@CWinThread@@UAAHPAUtagMSG@@@Z",
    "?ExitInstance@CWinApp@@UAAHXZ",
    "?ProcessWndProcException@CWinApp@@UAAJPAVCException@@PBUtagMSG@@@Z",
    "?GetMainWnd@CWinThread@@UAAPAVCWnd@@XZ",
    "?Delete@CWinThread@@UAAXXZ",
    "?OpenDocumentFile@CWinApp@@UAAPAVCDocument@@PBG@Z",
    "?AddToRecentFileList@CWinApp@@UAAXPBG@Z",
    "?InitApplication@CWinApp@@UAAHXZ",
    "?SaveAllModified@CWinApp@@UAAHXZ",
    "?DoMessageBox@CWinApp@@UAAHPBGII@Z",
    "?DoWaitCursor@CWinApp@@UAAXH@Z",
    "?OnDDECommand@CWinApp@@UAAHPAG@Z",
    "?WinHelp@CWinApp@@UAAXKI@Z",
];

const DC_SLOTS: [&str; 14] = [
    "?SetAttribDC@CDC@@UAAXPAUHDC__@@@Z",
    "?SetOutputDC@CDC@@UAAXPAUHDC__@@@Z",
    "?ReleaseAttribDC@CDC@@UAAXXZ",
    "?ReleaseOutputDC@CDC@@UAAXXZ",
    "?SaveDC@CDC@@UAAHXZ",
    "?RestoreDC@CDC@@UAAHH@Z",
    "?SelectStockObject@CDC@@UAAPAVCGdiObject@@H@Z",
    "?SelectObject@CDC@@UAAPAVCFont@@PAV2@@Z",
    "?SetBkColor@CDC@@UAAKK@Z",
    "?SetTextColor@CDC@@UAAKK@Z",
    "?GetClipBox@CDC@@UBAHPAUtagRECT@@@Z",
    "?RectVisible@CDC@@UBAHPBUtagRECT@@@Z",
    "?ExtTextOutW@CDC@@UAAHHHIPBUtagRECT@@PBGIPAH@Z",
    "?DrawTextW@CDC@@UAAHPBGHPAUtagRECT@@I@Z",
];

const FILE_SLOTS: [&str; 15] = [
    "?GetPosition@CFile@@UBAKXZ",
    "?GetFileName@CFile@@UBA?AVCString@@XZ",
    "?GetFileTitle@CFile@@UBA?AVCString@@XZ",
    "?GetFilePath@CFile@@UBA?AVCString@@XZ",
    "?SetFilePath@CFile@@UAAXPBG@Z",
    "?Open@CFile@@UAAHPBGIPAVCFileException@@@Z",
    "?Seek@CFile@@UAAJJI@Z",
    "?SetLength@CFile@@UAAXK@Z",
    "?GetLength@CFile@@UBAKXZ",
    "?Read@CFile@@UAAIPAXI@Z",
    "?Write@CFile@@UAAXPBXI@Z",
    "?Abort@CFile@@UAAXXZ",
    "?Flush@CFile@@UAAXXZ",
    "?Close@CFile@@UAAXXZ",
    "?GetBufferPtr@CFile@@UAAIIIPAPAX0@Z",
];

const TESTCMDUI_SLOTS: [&str; 4] = [
    "?Enable@CTestCmdUI@@UAAXH@Z",
    "?SetCheck@CTestCmdUI@@UAAXH@Z",
    "?SetRadio@CTestCmdUI@@UAAXH@Z",
    "?SetText@CTestCmdUI@@UAAXPBG@Z",
];

const SERIALIZE: &str = "?Serialize@CObject@@UAAXAAVCArchive@@@Z";
const NOP1: &str = "nop1";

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

/// CObject's five slots: GetRuntimeClass, deleting destructor, Serialize, AssertValid, Dump.
fn object_slots(class: &str, dtor: &'static str) -> Vec<String> {
    vec![format!("rtc:{class}"), dtor.to_string(), SERIALIZE.to_string(), NOP1.to_string(), NOP1.to_string()]
}

fn cmdtarget_slots(class: &str, dtor: &'static str, map: &str, final_release: &str) -> Vec<String> {
    let mut v = object_slots(class, dtor);
    for (i, s) in CMDTARGET_SLOTS.iter().enumerate() {
        v.push(match i {
            CT_GET_MESSAGE_MAP => map.to_string(),
            CT_ON_FINAL_RELEASE => final_release.to_string(),
            _ => s.to_string(),
        });
    }
    v
}

fn vtable(emu: &mut Emu, b: &mut Bump, key: &'static str, slots: &[String]) {
    let at = b.take(4 * slots.len() as u32);
    for (i, s) in slots.iter().enumerate() {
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
    let tm = b.take(SIZEOF_TM);
    emu.mfc.addrs.insert(STATIC_TM, tm);
    let wnd_class = b.take(2 * (AFX_WND.len() as u32 + 1));
    let units: Vec<u16> = AFX_WND.encode_utf16().collect();
    super::write_units(emu, wnd_class, &units);
    emu.mfc.addrs.insert(AFX_WND_CLASS, wnd_class);

    // Runtime classes: name, size, schema, pfnCreateObject, pfnGetBaseClass, m_pNextClass.
    for &(name, _, size, export) in CLASSES {
        let rtc = b.take(SIZEOF_RTC);
        emu.mfc.addrs.insert(export, rtc);
        let n = astr(emu, &mut b, name);
        let base_fn = thunk(emu, &format!("base:{name}"));
        words(emu, rtc, &[n, size, 0xffff, 0, base_fn, 0]);
    }

    // Message maps: {pfnGetBaseMap, lpEntries}.
    let end = [0u32; 6];
    let ct_entries = b.take(SIZEOF_MSGMAP_ENTRY);
    words(emu, ct_entries, &end);
    let wnd_entries = b.take(3 * SIZEOF_MSGMAP_ENTRY);
    let nc = thunk(emu, "?OnNcDestroy@CWnd@@IAAXXZ");
    let dstr = thunk(emu, "?OnDestroy@CWnd@@IAAXXZ");
    words(emu, wnd_entries, &[WM_AFX_NCDESTROY, 0, 0, 0, super::msg::SIG_V_V, nc]);
    words(emu, wnd_entries + 24, &[WM_DESTROY, 0, 0, 0, super::msg::SIG_V_V, dstr]);
    words(emu, wnd_entries + 48, &end);
    let app_entries = b.take(2 * SIZEOF_MSGMAP_ENTRY);
    let exit = thunk(emu, "?OnAppExit@CWinApp@@IAAXXZ");
    words(emu, app_entries, &[WM_COMMAND, 0, ID_APP_EXIT, ID_APP_EXIT, super::msg::SIG_V_V, exit]);
    words(emu, app_entries + 24, &end);
    for (key, base_fn, entries) in [
        (MAP_CMDTARGET, "basemap:none", ct_entries),
        (MAP_WND, "basemap:CCmdTarget", wnd_entries),
        (MAP_WINAPP, "basemap:CCmdTarget", app_entries),
    ] {
        let m = b.take(8);
        let f = thunk(emu, base_fn);
        words(emu, m, &[f, entries]);
        emu.mfc.addrs.insert(key, m);
    }

    // Vtables.
    let mut wnd = cmdtarget_slots("CWnd", "dtor:CWnd", "?GetMessageMap@CWnd@@MBAPBUAFX_MSGMAP@@XZ", "?OnFinalRelease@CWnd@@UAAXXZ");
    wnd.extend(WND_SLOTS.iter().map(|s| s.to_string()));
    vtable(emu, &mut b, VT_WND, &wnd);
    let mut fd = cmdtarget_slots(
        "CFileDialog",
        "dtor:CFileDialog",
        "?GetMessageMap@CWnd@@MBAPBUAFX_MSGMAP@@XZ",
        "?OnFinalRelease@CWnd@@UAAXXZ",
    );
    fd.extend(WND_SLOTS.iter().map(|s| s.to_string()));
    fd.extend(DIALOG_SLOTS.iter().map(|s| s.to_string()));
    vtable(emu, &mut b, VT_FILEDIALOG, &fd);
    let mut app = cmdtarget_slots(
        "CWinApp",
        "dtor:CWinApp",
        "?GetMessageMap@CWinApp@@MBAPBUAFX_MSGMAP@@XZ",
        "?OnFinalRelease@CCmdTarget@@UAAXXZ",
    );
    app.extend(WINAPP_SLOTS.iter().map(|s| s.to_string()));
    vtable(emu, &mut b, VT_WINAPP, &app);
    let mut th = cmdtarget_slots("CWinThread", "dtor:CWinThread", CMDTARGET_SLOTS[CT_GET_MESSAGE_MAP], CMDTARGET_SLOTS[CT_ON_FINAL_RELEASE]);
    th.extend(super::thread::WINTHREAD_SLOTS.iter().map(|s| s.to_string()));
    vtable(emu, &mut b, VT_WINTHREAD, &th);
    vtable(emu, &mut b, VT_IMAGELIST, &object_slots("CImageList", "dtor:CImageList"));
    let mut dc = object_slots("CDC", "dtor:CDC");
    dc.extend(DC_SLOTS.iter().map(|s| s.to_string()));
    vtable(emu, &mut b, VT_DC, &dc);
    let mut pdc = object_slots("CPaintDC", "dtor:CPaintDC");
    pdc.extend(DC_SLOTS.iter().map(|s| s.to_string()));
    vtable(emu, &mut b, VT_PAINTDC, &pdc);
    let mut file = object_slots("CFile", "dtor:CFile");
    file.extend(FILE_SLOTS.iter().map(|s| s.to_string()));
    vtable(emu, &mut b, VT_FILE, &file);
    let mut fexc = object_slots("CFileException", "dtor:CException");
    fexc.push("?GetErrorMessage@CFileException@@UAAHPAGIPAI@Z".to_string());
    fexc.push("?ReportError@CException@@UAAHII@Z".to_string());
    vtable(emu, &mut b, VT_FILEEXCEPTION, &fexc);
    let cmdui: Vec<String> = TESTCMDUI_SLOTS.iter().map(|s| s.to_string()).collect();
    vtable(emu, &mut b, VT_TESTCMDUI, &cmdui);

    // wndTop / wndBottom / wndTopMost: CWnd objects whose m_hWnd is HWND_TOP / HWND_BOTTOM / HWND_TOPMOST.
    let vt_wnd = emu.mfc.addrs[VT_WND];
    for (key, h) in [(WND_TOP, 0u32), (WND_BOTTOM, 1), (WND_TOPMOST, u32::MAX)] {
        let w = b.take(SIZEOF_CWND);
        super::wndmap::construct_cwnd(emu, w, vt_wnd, ms);
        mem::w32(emu, w + WND_HWND, h);
        emu.mfc.addrs.insert(key, w);
    }
}

pub const ID_APP_EXIT: u32 = 0xE141;

fn class_addr(emu: &mut Emu, i: usize) -> u32 {
    addr(emu, CLASSES[i].3)
}

/// GetRuntimeClass of class `I`.
pub(super) fn rtc<const I: usize>(emu: &mut Emu, _: &Args) -> Step {
    done(class_addr(emu, I))
}

/// pfnGetBaseClass of class `I`.
pub(super) fn base<const I: usize>(emu: &mut Emu, _: &Args) -> Step {
    let b = CLASSES[I].1;
    match CLASSES.iter().position(|c| c.0 == b) {
        Some(j) => done(class_addr(emu, j)),
        None => done(0),
    }
}

fn basemap_none(_: &mut Emu, _: &Args) -> Step {
    done(0)
}

fn basemap_cmdtarget(emu: &mut Emu, _: &Args) -> Step {
    done(addr(emu, MAP_CMDTARGET))
}

fn get_message_map_cmdtarget(emu: &mut Emu, _: &Args) -> Step {
    done(addr(emu, MAP_CMDTARGET))
}

fn get_message_map_wnd(emu: &mut Emu, _: &Args) -> Step {
    done(addr(emu, MAP_WND))
}

fn get_message_map_winapp(emu: &mut Emu, _: &Args) -> Step {
    done(addr(emu, MAP_WINAPP))
}

/// AssertValid / Dump / Serialize: nothing in a release build.
fn nop(_: &mut Emu, _: &Args) -> Step {
    done(0)
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (INTERNAL, NOP1, nop),
    (MFC, SERIALIZE, nop),
    (INTERNAL, "basemap:none", basemap_none),
    (INTERNAL, "basemap:CCmdTarget", basemap_cmdtarget),
    (MFC, "?GetMessageMap@CCmdTarget@@MBAPBUAFX_MSGMAP@@XZ", get_message_map_cmdtarget),
    (MFC, "?GetMessageMap@CWnd@@MBAPBUAFX_MSGMAP@@XZ", get_message_map_wnd),
    (MFC, "?GetMessageMap@CWinApp@@MBAPBUAFX_MSGMAP@@XZ", get_message_map_winapp),
    (INTERNAL, "rtc:CObject", rtc::<C_OBJECT>),
    (INTERNAL, "rtc:CCmdTarget", rtc::<C_CMDTARGET>),
    (INTERNAL, "rtc:CWnd", rtc::<C_WND>),
    (INTERNAL, "rtc:CWinThread", rtc::<C_WINTHREAD>),
    (INTERNAL, "rtc:CWinApp", rtc::<C_WINAPP>),
    (INTERNAL, "rtc:CDC", rtc::<C_DC>),
    (INTERNAL, "rtc:CPaintDC", rtc::<C_PAINTDC>),
    (INTERNAL, "rtc:CGdiObject", rtc::<C_GDIOBJECT>),
    (INTERNAL, "rtc:CBitmap", rtc::<C_BITMAP>),
    (INTERNAL, "rtc:CFont", rtc::<C_FONT>),
    (INTERNAL, "rtc:CRgn", rtc::<C_RGN>),
    (INTERNAL, "rtc:CFile", rtc::<C_FILE>),
    (INTERNAL, "rtc:CException", rtc::<C_EXCEPTION>),
    (INTERNAL, "rtc:CFileException", rtc::<C_FILEEXCEPTION>),
    (INTERNAL, "rtc:CDialog", rtc::<C_DIALOG>),
    (INTERNAL, "rtc:CCommonDialog", rtc::<C_COMMONDIALOG>),
    (INTERNAL, "rtc:CFileDialog", rtc::<C_FILEDIALOG>),
    (INTERNAL, "base:CObject", base::<C_OBJECT>),
    (INTERNAL, "base:CCmdTarget", base::<C_CMDTARGET>),
    (INTERNAL, "base:CWnd", base::<C_WND>),
    (INTERNAL, "base:CWinThread", base::<C_WINTHREAD>),
    (INTERNAL, "base:CWinApp", base::<C_WINAPP>),
    (INTERNAL, "base:CDC", base::<C_DC>),
    (INTERNAL, "base:CPaintDC", base::<C_PAINTDC>),
    (INTERNAL, "base:CGdiObject", base::<C_GDIOBJECT>),
    (INTERNAL, "base:CBitmap", base::<C_BITMAP>),
    (INTERNAL, "base:CFont", base::<C_FONT>),
    (INTERNAL, "base:CRgn", base::<C_RGN>),
    (INTERNAL, "base:CFile", base::<C_FILE>),
    (INTERNAL, "base:CException", base::<C_EXCEPTION>),
    (INTERNAL, "base:CFileException", base::<C_FILEEXCEPTION>),
    (INTERNAL, "base:CDialog", base::<C_DIALOG>),
    (INTERNAL, "base:CCommonDialog", base::<C_COMMONDIALOG>),
    (INTERNAL, "base:CFileDialog", base::<C_FILEDIALOG>),
    (MFC, "?GetRuntimeClass@CObject@@UBAPAUCRuntimeClass@@XZ", rtc::<C_OBJECT>),
    (MFC, "?GetRuntimeClass@CCmdTarget@@UBAPAUCRuntimeClass@@XZ", rtc::<C_CMDTARGET>),
    (MFC, "?GetRuntimeClass@CWnd@@UBAPAUCRuntimeClass@@XZ", rtc::<C_WND>),
    (MFC, "?GetRuntimeClass@CWinThread@@UBAPAUCRuntimeClass@@XZ", rtc::<C_WINTHREAD>),
    (MFC, "?GetRuntimeClass@CWinApp@@UBAPAUCRuntimeClass@@XZ", rtc::<C_WINAPP>),
    (MFC, "?GetRuntimeClass@CDC@@UBAPAUCRuntimeClass@@XZ", rtc::<C_DC>),
    (MFC, "?GetRuntimeClass@CPaintDC@@UBAPAUCRuntimeClass@@XZ", rtc::<C_PAINTDC>),
    (MFC, "?GetRuntimeClass@CGdiObject@@UBAPAUCRuntimeClass@@XZ", rtc::<C_GDIOBJECT>),
    (MFC, "?GetRuntimeClass@CBitmap@@UBAPAUCRuntimeClass@@XZ", rtc::<C_BITMAP>),
    (MFC, "?GetRuntimeClass@CFont@@UBAPAUCRuntimeClass@@XZ", rtc::<C_FONT>),
    (MFC, "?GetRuntimeClass@CRgn@@UBAPAUCRuntimeClass@@XZ", rtc::<C_RGN>),
    (MFC, "?GetRuntimeClass@CFile@@UBAPAUCRuntimeClass@@XZ", rtc::<C_FILE>),
    (MFC, "?GetRuntimeClass@CException@@UBAPAUCRuntimeClass@@XZ", rtc::<C_EXCEPTION>),
    (MFC, "?GetRuntimeClass@CFileException@@UBAPAUCRuntimeClass@@XZ", rtc::<C_FILEEXCEPTION>),
    (MFC, "?GetRuntimeClass@CDialog@@UBAPAUCRuntimeClass@@XZ", rtc::<C_DIALOG>),
    (MFC, "?GetRuntimeClass@CCommonDialog@@UBAPAUCRuntimeClass@@XZ", rtc::<C_COMMONDIALOG>),
    (MFC, "?GetRuntimeClass@CFileDialog@@UBAPAUCRuntimeClass@@XZ", rtc::<C_FILEDIALOG>),
];
