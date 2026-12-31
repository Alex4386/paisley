//! Object layouts, vtable slots and constants of mfcce400.dll (release build), as its code reads and writes them.

// ── CObject / CCmdTarget ──
pub const VT_GET_RUNTIME_CLASS: u32 = 0x00;
pub const VT_DELETING_DTOR: u32 = 0x04;
pub const VT_ON_CMD_MSG: u32 = 0x14;
pub const VT_GET_MESSAGE_MAP: u32 = 0x30;
/// CCmdTarget fields set by its constructor.
pub const CT_REF: u32 = 0x04;
pub const CT_14: u32 = 0x14;
pub const CT_MODULE_STATE: u32 = 0x1c;
pub const SIZEOF_CCMDTARGET: u32 = 0x20;

// ── CWnd ──
pub const WND_HWND: u32 = 0x20;
pub const WND_FLAGS: u32 = 0x2c;
pub const WND_SUPER: u32 = 0x30;
pub const WND_MODAL_RESULT: u32 = 0x34;
pub const WND_38: u32 = 0x38;
pub const WND_OLE_CONTAINER: u32 = 0x3c;
pub const WND_CTRL_SITE: u32 = 0x40;
pub const SIZEOF_CWND: u32 = 0x44;
/// m_nFlags: the modal loop keeps running.
pub const WF_CONTINUEMODAL: u32 = 0x10;

pub const VT_PRE_SUBCLASS_WINDOW: u32 = 0x54;
pub const VT_DESTROY_WINDOW: u32 = 0x5c;
pub const VT_PRE_CREATE_WINDOW: u32 = 0x60;
pub const VT_ON_COMMAND: u32 = 0x78;
pub const VT_ON_NOTIFY: u32 = 0x7c;
pub const VT_GET_SUPER_WNDPROC_ADDR: u32 = 0x80;
pub const VT_WND_PRE_TRANSLATE: u32 = 0x90;
pub const VT_WINDOW_PROC: u32 = 0x98;
pub const VT_ON_WND_MSG: u32 = 0x9c;
pub const VT_DEF_WINDOW_PROC: u32 = 0xa0;
pub const VT_POST_NC_DESTROY: u32 = 0xa4;
pub const VT_ON_CHILD_NOTIFY: u32 = 0xa8;

// ── CWinThread / CWinApp ──
pub const TH_MAIN_WND: u32 = 0x20;
pub const TH_ACTIVE_WND: u32 = 0x24;
pub const TH_AUTO_DELETE: u32 = 0x28;
pub const TH_HTHREAD: u32 = 0x2c;
pub const TH_THREAD_ID: u32 = 0x30;
/// m_msgCur (MSG: hwnd, message, wParam, lParam, time, pt).
pub const TH_MSG_CUR: u32 = 0x34;
/// MSG.wParam.
pub const MSG_WPARAM: u32 = 0x08;
/// m_pThreadParams and m_pfnThreadProc (AfxBeginThread's worker procedure and its argument).
pub const TH_THREAD_PARAMS: u32 = 0x50;
pub const TH_THREAD_PROC: u32 = 0x54;
pub const TH_PT_CURSOR_LAST: u32 = 0x5c;
pub const TH_MSG_LAST: u32 = 0x64;
pub const APP_HINSTANCE: u32 = 0x68;
pub const APP_HPREV: u32 = 0x6c;
pub const APP_CMDLINE: u32 = 0x70;
pub const APP_CMDSHOW: u32 = 0x74;
pub const APP_NAME: u32 = 0x78;
pub const APP_REGISTRY_KEY: u32 = 0x7c;
pub const APP_DOC_MANAGER: u32 = 0x80;
pub const APP_EXE_NAME: u32 = 0x88;
pub const APP_HELP_FILE: u32 = 0x8c;
pub const APP_PROFILE_NAME: u32 = 0x90;
pub const APP_WAIT_COUNT: u32 = 0x9c;
pub const APP_WAIT_RESTORE: u32 = 0xa0;
pub const APP_B0: u32 = 0xb0;
pub const APP_B0_VALUE: u32 = 512;
pub const SIZEOF_CWINAPP: u32 = 0xb4;
pub const SIZEOF_CWINTHREAD: u32 = 0x68;

pub const VT_INIT_INSTANCE: u32 = 0x54;
pub const VT_RUN: u32 = 0x58;
pub const VT_THREAD_PRE_TRANSLATE: u32 = 0x5c;
pub const VT_PUMP_MESSAGE: u32 = 0x60;
pub const VT_ON_IDLE: u32 = 0x64;
pub const VT_IS_IDLE_MESSAGE: u32 = 0x68;
/// CWinThread::Delete (AfxBeginThread calls it through the vtable).
pub const VT_THREAD_DELETE: u32 = 0x78;
pub const VT_EXIT_INSTANCE: u32 = 0x6c;
pub const VT_INIT_APPLICATION: u32 = 0x84;
pub const VT_DO_MESSAGE_BOX: u32 = 0x8c;
pub const VT_DO_WAIT_CURSOR: u32 = 0x90;

// ── Module state ──
pub const MS_APP: u32 = 0x04;
pub const MS_HINST: u32 = 0x08;
pub const MS_HRES: u32 = 0x0c;
pub const MS_IS_DLL: u32 = 0x14;
pub const SIZEOF_MODULE_STATE: u32 = 0x40;

// ── CString ──
/// CStringData header before the characters: nRefs, nDataLength, nAllocLength.
pub const STR_HDR: u32 = 12;

// ── CDC / CPaintDC / CGdiObject ──
pub const DC_HDC: u32 = 0x04;
pub const DC_HATTRIB: u32 = 0x08;
pub const SIZEOF_CDC: u32 = 0x18;
pub const VT_SET_ATTRIB_DC: u32 = 0x14;
pub const PDC_HWND: u32 = 0x18;
pub const PDC_PS: u32 = 0x1c;
pub const GDI_HOBJECT: u32 = 0x04;
/// CImageList: vtable, m_hImageList.
pub const IL_HIMAGELIST: u32 = 0x04;
pub const SIZEOF_CIMAGELIST: u32 = 0x08;
/// LOGPEN: lopnStyle, lopnWidth (POINT), lopnColor.
pub const LOGPEN_WIDTH: u32 = 0x04;
pub const LOGPEN_COLOR: u32 = 0x0c;
pub const SIZEOF_LOGPEN: u32 = 0x10;

// ── CFile / CFileException ──
pub const FILE_HFILE: u32 = 0x04;
pub const FILE_CLOSE_ON_DELETE: u32 = 0x08;
pub const FILE_NAME: u32 = 0x0c;
pub const SIZEOF_CFILE: u32 = 0x10;
pub const HFILE_NULL: u32 = 0xffff_ffff;
pub const EXC_AUTO_DELETE: u32 = 0x04;
pub const FEXC_CAUSE: u32 = 0x08;
pub const FEXC_OS_ERROR: u32 = 0x0c;
pub const FEXC_FILE_NAME: u32 = 0x10;
pub const SIZEOF_CFILEEXCEPTION: u32 = 0x14;

// ── CDialog / CFileDialog ──
pub const DLG_PARENT: u32 = 0x58;
pub const FD_OFN: u32 = 0x64;
pub const SIZEOF_OFN: u32 = 76;
pub const FD_OPEN: u32 = 0xb0;
pub const FD_FILTER: u32 = 0xb4;
pub const FD_FILE_TITLE: u32 = 0xb8;
pub const FD_FILE_TITLE_LEN: u32 = 64;
pub const FD_FILE_NAME: u32 = 0x138;
pub const FD_FILE_NAME_LEN: u32 = 260;
pub const FD_340: u32 = 0x340;
pub const SIZEOF_CFILEDIALOG: u32 = 0x344;
/// OPENFILENAME offsets.
pub const OFN_OWNER: u32 = 0x04;
pub const OFN_HINSTANCE: u32 = 0x08;
pub const OFN_FILTER: u32 = 0x0c;
pub const OFN_FILE: u32 = 0x1c;
pub const OFN_MAX_FILE: u32 = 0x20;
pub const OFN_FILE_TITLE: u32 = 0x24;
pub const OFN_MAX_FILE_TITLE: u32 = 0x28;
pub const OFN_FLAGS: u32 = 0x34;
pub const OFN_DEF_EXT: u32 = 0x3c;

// ── CCmdUI / CTestCmdUI ──
pub const CMDUI_ID: u32 = 0x04;
pub const CMDUI_ENABLE_CHANGED: u32 = 0x18;
pub const CMDUI_CONTINUE_ROUTING: u32 = 0x1c;
pub const TESTCMDUI_ENABLED: u32 = 0x28;
pub const SIZEOF_CTESTCMDUI: u32 = 0x2c;

// ── AFX_EXCEPTION_LINK ──
pub const LINK_TYPE: u32 = 0x2c;
pub const LINK_PREV: u32 = 0x30;
pub const LINK_EXCEPTION: u32 = 0x34;
/// jmp_buf words: r4..r11, sp, lr.

// ── CRuntimeClass / message maps ──
pub const RTC_BASE_FN: u32 = 0x10;
pub const SIZEOF_RTC: u32 = 24;
/// AFX_MSGMAP_ENTRY: nMessage, nCode, nID, nLastID, nSig, pfn.
pub const SIZEOF_MSGMAP_ENTRY: u32 = 24;

// ── Messages and constants used by MFC itself ──
pub const WM_DESTROY: u32 = 0x0002;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_SETTINGCHANGE: u32 = 0x001A;
pub const WM_NOTIFY: u32 = 0x004E;
pub const WM_COMMAND: u32 = 0x0111;
pub const WM_SYSTIMER: u32 = 0x0118;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_USER_REGISTERED: u32 = 0xC000;
/// MFC private messages.
pub const WM_QUERYAFXWNDPROC: u32 = 0x0360;
pub const WM_IDLEUPDATECMDUI: u32 = 0x0363;
pub const WM_KICKIDLE: u32 = 0x036A;
/// CE has no WM_NCDESTROY: MFC sends this after WM_DESTROY.
pub const WM_AFX_NCDESTROY: u32 = 0x7FFF;
pub const WM_REFLECT_BASE: u32 = 0xBC00;
pub const CN_UPDATE_COMMAND_UI: u32 = 0xFFFF_FFFF;
pub const GWL_WNDPROC: u32 = 0xFFFF_FFFC;
pub const GWL_STYLE: u32 = 0xFFFF_FFF0;
pub const GWL_EXSTYLE: u32 = 0xFFFF_FFEC;
pub const PM_NOREMOVE: u32 = 0;
pub const WS_CHILD: u32 = 0x4000_0000;
pub const IDOK: u32 = 1;
pub const IDCANCEL: u32 = 2;
pub const IDC_WAIT: u32 = 32514;
pub const MB_ICONMASK: u32 = 0xF0;
pub const MB_TYPEMASK: u32 = 0x0F;
pub const MB_OKCANCEL: u32 = 0x01;
pub const MB_YESNOCANCEL: u32 = 0x03;
pub const MB_YESNO: u32 = 0x04;
pub const MB_ICONQUESTION: u32 = 0x20;
pub const MB_ICONEXCLAMATION: u32 = 0x30;
pub const RGN_COPY: u32 = 5;
pub const ERROR_RGN: u32 = 0;
pub const LF_FACESIZE: u32 = 32;
pub const SIZEOF_LOGFONTW: u32 = 92;
pub const SIZEOF_WNDCLASSW: u32 = 40;
pub const SIZEOF_CREATESTRUCTW: u32 = 48;
pub const SIZEOF_PAINTSTRUCT: u32 = 64;
pub const SIZEOF_TM: u32 = 36;
