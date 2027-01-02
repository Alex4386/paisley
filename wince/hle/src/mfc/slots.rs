//! Virtual function tables of the built-in MFC classes, slot by slot as in the release mfcce400.dll: CObject's five
//! slots, CCmdTarget's sixteen, CWnd's twenty-five, then each class's own. A class that overrides a base function
//! replaces that slot (`with`), so application code calling through MFC's vtables reaches the same functions.

use super::layout::*;

const SERIALIZE: &str = "?Serialize@CObject@@UAAXAAVCArchive@@@Z";
/// AssertValid / Dump: nothing in a release build.
pub const NOP1: &str = "nop1";
/// A pure virtual slot (_purecall).
pub const PURECALL: &str = "purecall";

const CMDTARGET: [&str; 16] = [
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
const VT_ON_FINAL_RELEASE: u32 = 0x18;

const WND: [&str; 25] = [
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
const VT_CHECK_AUTO_CENTER: u32 = 0xac;
const VT_SET_OCC_DIALOG_INFO: u32 = 0xb4;

const DIALOG: [&str; 6] = [
    "?DoModal@CDialog@@UAAHXZ",
    "?OnInitDialog@CDialog@@UAAHXZ",
    "?OnSetFont@CDialog@@UAAXPAVCFont@@@Z",
    "?OnOK@CDialog@@MAAXXZ",
    "?OnCancel@CDialog@@MAAXXZ",
    "?PreInitDialog@CDialog@@MAAXXZ",
];

const FRAME: [&str; 13] = [
    "?LoadFrame@CFrameWnd@@UAAHIKPAVCWnd@@PAUCCreateContext@@@Z",
    "?GetActiveDocument@CFrameWnd@@UAAPAVCDocument@@XZ",
    "?GetActiveFrame@CFrameWnd@@UAAPAV1@XZ",
    "?GetMessageString@CFrameWnd@@UBAXIAAVCString@@@Z",
    "?RecalcLayout@CFrameWnd@@UAAXH@Z",
    "?ActivateFrame@CFrameWnd@@UAAXH@Z",
    "?GetMessageBar@CFrameWnd@@UAAPAVCWnd@@XZ",
    "?NegotiateBorderSpace@CFrameWnd@@UAAHIPAUtagRECT@@@Z",
    "?OnCreateClient@CFrameWnd@@MAAHPAUtagCREATESTRUCTW@@PAUCCreateContext@@@Z",
    "?OnUpdateFrameTitle@CFrameWnd@@UAAXH@Z",
    "?OnUpdateFrameMenu@CFrameWnd@@UAAXPAUHMENU__@@@Z",
    "?GetDefaultAccelerator@CFrameWnd@@UAAPAUHACCEL__@@XZ",
    "?DelayUpdateFrameMenu@CFrameWnd@@UAAXPAUHMENU__@@@Z",
];

const WINAPP: [&str; 18] = [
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

const DC: [&str; 14] = [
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

const FILE: [&str; 15] = [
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

pub const TESTCMDUI: [&str; 4] = [
    "?Enable@CTestCmdUI@@UAAXH@Z",
    "?SetCheck@CTestCmdUI@@UAAXH@Z",
    "?SetRadio@CTestCmdUI@@UAAXH@Z",
    "?SetText@CTestCmdUI@@UAAXPBG@Z",
];

const SYNC: [&str; 3] = ["?Lock@CSyncObject@@UAAHK@Z", "?Unlock@CSyncObject@@UAAHJPAJ@Z", PURECALL];
const EXCEPTION: [&str; 2] = ["?GetErrorMessage@CException@@UAAHPAGIPAI@Z", "?ReportError@CException@@UAAHII@Z"];

/// A vtable under construction: slot names by index.
pub struct Slots(pub Vec<String>);

impl Slots {
    /// CObject's slots: GetRuntimeClass, deleting destructor, Serialize, AssertValid, Dump.
    pub fn object(class: &str, dtor: &str) -> Self {
        Slots(vec![format!("rtc:{class}"), dtor.to_string(), SERIALIZE.to_string(), NOP1.to_string(), NOP1.to_string()])
    }

    fn cmdtarget(class: &str, dtor: &str, map: &str) -> Self {
        let mut s = Self::object(class, dtor).extend(&CMDTARGET);
        s.set(VT_GET_MESSAGE_MAP, map);
        s
    }

    fn wnd(class: &str, dtor: &str, map: &str) -> Self {
        let mut s = Self::cmdtarget(class, dtor, map).extend(&WND);
        s.set(VT_ON_FINAL_RELEASE, "?OnFinalRelease@CWnd@@UAAXXZ");
        s
    }

    fn extend(mut self, names: &[&str]) -> Self {
        self.0.extend(names.iter().map(|s| s.to_string()));
        self
    }

    /// Replaces the slot at byte offset `off`.
    fn set(&mut self, off: u32, name: &str) {
        self.0[(off / 4) as usize] = name.to_string();
    }

    fn with(mut self, off: u32, name: &str) -> Self {
        self.set(off, name);
        self
    }
}

pub fn cwnd() -> Slots {
    Slots::wnd("CWnd", "dtor:CWnd", "?GetMessageMap@CWnd@@MBAPBUAFX_MSGMAP@@XZ")
}

fn dialog_of(class: &str, dtor: &str, do_modal: &str) -> Slots {
    Slots::wnd(class, dtor, "?GetMessageMap@CDialog@@MBAPBUAFX_MSGMAP@@XZ")
        .with(VT_ON_CMD_MSG, "?OnCmdMsg@CDialog@@UAAHIHPAXPAUAFX_CMDHANDLERINFO@@@Z")
        .with(VT_WND_PRE_TRANSLATE, "?PreTranslateMessage@CDialog@@UAAHPAUtagMSG@@@Z")
        .with(VT_CHECK_AUTO_CENTER, "?CheckAutoCenter@CDialog@@UAAHXZ")
        .with(VT_SET_OCC_DIALOG_INFO, "?SetOccDialogInfo@CDialog@@MAAHPAU_AFX_OCC_DIALOG_INFO@@@Z")
        .extend(&DIALOG)
        .with(VT_DO_MODAL, do_modal)
}

pub fn dialog() -> Slots {
    dialog_of("CDialog", "dtor:CDialog", DIALOG[0])
}

pub fn file_dialog() -> Slots {
    dialog_of("CFileDialog", "dtor:CFileDialog", "?DoModal@CFileDialog@@UAAHXZ")
}

pub fn frame() -> Slots {
    Slots::wnd("CFrameWnd", "dtor:CFrameWnd", "?GetMessageMap@CFrameWnd@@MBAPBUAFX_MSGMAP@@XZ")
        .with(VT_ON_CMD_MSG, "?OnCmdMsg@CFrameWnd@@UAAHIHPAXPAUAFX_CMDHANDLERINFO@@@Z")
        .with(VT_PRE_CREATE_WINDOW, "?PreCreateWindow@CFrameWnd@@MAAHAAUtagCREATESTRUCTW@@@Z")
        .with(VT_ON_COMMAND, "?OnCommand@CFrameWnd@@MAAHIJ@Z")
        .with(VT_BEGIN_MODAL_STATE, "?BeginModalState@CFrameWnd@@UAAXXZ")
        .with(VT_END_MODAL_STATE, "?EndModalState@CFrameWnd@@UAAXXZ")
        .with(VT_WND_PRE_TRANSLATE, "?PreTranslateMessage@CFrameWnd@@UAAHPAUtagMSG@@@Z")
        .with(VT_POST_NC_DESTROY, "?PostNcDestroy@CFrameWnd@@MAAXXZ")
        .with(VT_IS_FRAME_WND, "?IsFrameWnd@CFrameWnd@@UBAHXZ")
        .extend(&FRAME)
}

pub fn winapp() -> Slots {
    Slots::cmdtarget("CWinApp", "dtor:CWinApp", "?GetMessageMap@CWinApp@@MBAPBUAFX_MSGMAP@@XZ").extend(&WINAPP)
}

pub fn winthread() -> Slots {
    Slots::cmdtarget("CWinThread", "dtor:CWinThread", CMDTARGET[(VT_GET_MESSAGE_MAP / 4 - 5) as usize])
        .extend(&super::thread::WINTHREAD_SLOTS)
}

pub fn dc(class: &str, dtor: &str) -> Slots {
    Slots::object(class, dtor).extend(&DC)
}

pub fn file() -> Slots {
    Slots::object("CFile", "dtor:CFile").extend(&FILE)
}

pub fn sync() -> Slots {
    Slots::object("CSyncObject", "dtor:CSyncObject").extend(&SYNC)
}

pub fn exception(class: &str) -> Slots {
    Slots::object(class, "dtor:CException").extend(&EXCEPTION)
}

pub fn file_exception() -> Slots {
    exception("CFileException").with(VT_EXC_GET_ERROR_MESSAGE, "?GetErrorMessage@CFileException@@UAAHPAGIPAI@Z")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &Slots, off: u32) -> &str {
        &s.0[(off / 4) as usize]
    }

    #[test]
    fn slots_sit_where_mfc_calls_them() {
        let f = frame();
        assert_eq!(at(&f, VT_GET_MESSAGE_MAP), "?GetMessageMap@CFrameWnd@@MBAPBUAFX_MSGMAP@@XZ");
        assert_eq!(at(&f, VT_DESTROY_WINDOW), "?DestroyWindow@CWnd@@UAAHXZ");
        assert_eq!(at(&f, VT_WINDOW_PROC), "?WindowProc@CWnd@@MAAJIIJ@Z");
        assert_eq!(at(&f, VT_LOAD_FRAME), FRAME[0]);
        assert_eq!(at(&f, VT_GET_DEFAULT_ACCELERATOR), "?GetDefaultAccelerator@CFrameWnd@@UAAPAUHACCEL__@@XZ");
        assert_eq!(f.0.len(), 0xec / 4);
        let d = dialog();
        assert_eq!(at(&d, VT_ON_INIT_DIALOG), DIALOG[1]);
        assert_eq!(at(&d, VT_PRE_INIT_DIALOG), DIALOG[5]);
        assert_eq!(at(&winthread(), VT_GET_MESSAGE_MAP), CMDTARGET[7]);
        assert_eq!(at(&winapp(), VT_DO_MESSAGE_BOX), "?DoMessageBox@CWinApp@@UAAHPBGII@Z");
        assert_eq!(at(&sync(), VT_SYNC_UNLOCK), PURECALL);
    }
}
