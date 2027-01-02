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
/// CE keeps a window's menu in the CWnd (wce_GetMenu / wce_SetMenu).
pub const WND_MENU: u32 = 0x24;
/// m_nFlags bits.
pub const WF_STAYDISABLED: u32 = 0x04;
pub const WF_MODALLOOP: u32 = 0x08;
pub const WF_CONTINUEMODAL: u32 = 0x10;
pub const WF_STAYACTIVE: u32 = 0x20;
pub const WF_NOPOPMSG: u32 = 0x40;
pub const WF_MODALDISABLE: u32 = 0x80;
pub const WF_OLECTLCONTAINER: u32 = 0x100;

pub const VT_PRE_SUBCLASS_WINDOW: u32 = 0x54;
pub const VT_DESTROY_WINDOW: u32 = 0x5c;
pub const VT_PRE_CREATE_WINDOW: u32 = 0x60;
pub const VT_CALC_WINDOW_RECT: u32 = 0x64;
pub const VT_CONTINUE_MODAL: u32 = 0x70;
pub const VT_END_MODAL_LOOP: u32 = 0x74;
pub const VT_DO_DATA_EXCHANGE: u32 = 0x84;
pub const VT_BEGIN_MODAL_STATE: u32 = 0x88;
pub const VT_END_MODAL_STATE: u32 = 0x8c;
pub const VT_ON_COMMAND: u32 = 0x78;
pub const VT_ON_NOTIFY: u32 = 0x7c;
pub const VT_GET_SUPER_WNDPROC_ADDR: u32 = 0x80;
pub const VT_WND_PRE_TRANSLATE: u32 = 0x90;
pub const VT_WINDOW_PROC: u32 = 0x98;
pub const VT_ON_WND_MSG: u32 = 0x9c;
pub const VT_DEF_WINDOW_PROC: u32 = 0xa0;
pub const VT_POST_NC_DESTROY: u32 = 0xa4;
pub const VT_ON_CHILD_NOTIFY: u32 = 0xa8;
pub const VT_IS_FRAME_WND: u32 = 0xb0;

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
/// MFC for CE keeps the pen position in the CDC (CE has no MoveToEx current point).
pub const DC_CUR_X: u32 = 0x10;
pub const DC_CUR_Y: u32 = 0x14;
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
pub const DLG_ID_HELP: u32 = 0x44;
pub const DLG_TEMPLATE_NAME: u32 = 0x48;
pub const DLG_HTEMPLATE: u32 = 0x4c;
pub const DLG_TEMPLATE: u32 = 0x50;
pub const DLG_INIT: u32 = 0x54;
pub const DLG_PARENT: u32 = 0x58;
pub const DLG_WND_TOP: u32 = 0x5c;
pub const DLG_OCC_INFO: u32 = 0x60;
pub const SIZEOF_CDIALOG: u32 = 0x64;
pub const VT_DO_MODAL: u32 = 0xb8;
pub const VT_ON_INIT_DIALOG: u32 = 0xbc;
pub const VT_ON_SET_FONT: u32 = 0xc0;
pub const VT_ON_OK: u32 = 0xc4;
pub const VT_ON_CANCEL: u32 = 0xc8;
pub const VT_PRE_INIT_DIALOG: u32 = 0xcc;
/// CDataExchange: m_bSaveAndValidate, m_pDlgWnd, m_hWndLastControl, m_bEditLastControl.
pub const SIZEOF_CDATAEXCHANGE: u32 = 16;
/// DLGTEMPLATE: style, dwExtendedStyle, cdit, x, y; DLGTEMPLATEEX: dlgVer, signature, helpID, exStyle, style,
/// cDlgItems, x, y.
pub const DLG_X: u32 = 10;
pub const DLG_Y: u32 = 12;
pub const DLGTEMPLATEEX_SIGNATURE: u32 = 0xFFFF;
pub const DLGEX_STYLE: u32 = 0x0c;
pub const DLGEX_X: u32 = 0x12;
pub const DLGEX_Y: u32 = 0x14;
pub const DS_CENTER: u32 = 0x0800;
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

// ── CFrameWnd ──
pub const FRAME_SELF: u32 = 0x44;
pub const FRAME_MENU_NAME: u32 = 0x4c;
pub const FRAME_AUTO_MENU_ENABLE: u32 = 0x50;
pub const FRAME_WINDOW: u32 = 0x54;
pub const FRAME_MENU_DEFAULT: u32 = 0x58;
pub const FRAME_ACCEL: u32 = 0x5c;
pub const FRAME_PROMPT_CONTEXT: u32 = 0x60;
pub const FRAME_HELP_MODE: u32 = 0x64;
pub const FRAME_68: u32 = 0x68;
pub const FRAME_RECT_BORDER: u32 = 0x6c;
pub const FRAME_CONTROL_BARS: u32 = 0x7c;
pub const FRAME_SHOW_DELAY: u32 = 0x98;
pub const FRAME_ID_HELP: u32 = 0x9c;
pub const FRAME_ID_TRACKING: u32 = 0xa0;
pub const FRAME_ID_LAST_MESSAGE: u32 = 0xa4;
pub const FRAME_VIEW_ACTIVE: u32 = 0xa8;
pub const FRAME_CLOSE_PROC: u32 = 0xac;
pub const FRAME_MODAL_STACK: u32 = 0xb0;
pub const FRAME_DISABLED: u32 = 0xb4;
pub const FRAME_MENU_ALT: u32 = 0xb8;
pub const FRAME_TITLE: u32 = 0xbc;
pub const FRAME_IN_RECALC: u32 = 0xc0;
pub const FRAME_IDLE_FLAGS: u32 = 0xc4;
pub const SIZEOF_CFRAMEWND: u32 = 0xc8;
/// m_nIdleFlags.
pub const IDLE_MENU: u32 = 0x1;
pub const IDLE_TITLE: u32 = 0x2;
pub const IDLE_NOTIFY: u32 = 0x4;
pub const IDLE_LAYOUT: u32 = 0x8;
pub const VT_LOAD_FRAME: u32 = 0xb8;
pub const VT_GET_ACTIVE_DOCUMENT: u32 = 0xbc;
pub const VT_GET_ACTIVE_FRAME: u32 = 0xc0;
pub const VT_GET_MESSAGE_STRING: u32 = 0xc4;
pub const VT_RECALC_LAYOUT: u32 = 0xc8;
pub const VT_ACTIVATE_FRAME: u32 = 0xcc;
pub const VT_GET_MESSAGE_BAR: u32 = 0xd0;
pub const VT_NEGOTIATE_BORDER_SPACE: u32 = 0xd4;
pub const VT_ON_CREATE_CLIENT: u32 = 0xd8;
pub const VT_ON_UPDATE_FRAME_TITLE: u32 = 0xdc;
pub const VT_ON_UPDATE_FRAME_MENU: u32 = 0xe0;
pub const VT_GET_DEFAULT_ACCELERATOR: u32 = 0xe4;
/// CView: m_pDocument; CDocument's CanCloseFrame, GetDefaultMenu and GetDefaultAccelerator slots.
pub const VIEW_DOCUMENT: u32 = 0x44;
pub const VT_DOC_GET_DEFAULT_MENU: u32 = 0xa8;
pub const VT_DOC_GET_DEFAULT_ACCELERATOR: u32 = 0xac;
pub const VT_DOC_CAN_CLOSE_FRAME: u32 = 0x90;
/// CCreateContext: m_pNewViewClass.
pub const CTX_NEW_VIEW_CLASS: u32 = 0x00;
/// AFX_SIZEPARENTPARAMS: hDWP, rect, sizeTotal, bStretch.
pub const SPP_HDWP: u32 = 0x00;
pub const SPP_RECT: u32 = 0x04;
pub const SPP_SIZE: u32 = 0x14;
pub const SPP_STRETCH: u32 = 0x1c;
pub const SIZEOF_SIZEPARENTPARAMS: u32 = 0x20;
/// RepositionBars nFlags.
pub const REPOS_DEFAULT: u32 = 0;
pub const REPOS_QUERY: u32 = 1;
pub const REPOS_EXTRA: u32 = 2;
/// CFrameWnd::NegotiateBorderSpace commands.
pub const BORDER_GET: u32 = 1;
pub const BORDER_REQUEST: u32 = 2;
pub const BORDER_SET: u32 = 3;
pub const AFX_IDW_PANE_FIRST: u32 = 0xE900;
pub const AFX_IDW_STATUS_BAR: u32 = 0xE801;
pub const AFX_IDS_IDLEMESSAGE: u32 = 0xE001;
pub const ID_HELP: u32 = 0xE146;
pub const ID_DEFAULT_HELP: u32 = 0xE147;
pub const ID_CONTEXT_HELP: u32 = 0xE145;
pub const HID_BASE_COMMAND: u32 = 0x10000;
pub const FWS_ADDTOTITLE: u32 = 0x8000;
pub const FWS_PREFIXTITLE: u32 = 0x4000;
pub const FWS_SNAPTOBARS: u32 = 0x2000;
/// Longest string CFrameWnd::GetMessageString loads.
pub const MESSAGE_STRING_MAX: u32 = 255;

// ── CSyncObject / CSingleLock / CException ──
pub const SYNC_HOBJECT: u32 = 0x04;
pub const SIZEOF_CSYNCOBJECT: u32 = 0x08;
pub const SIZEOF_CCRITICALSECTION: u32 = 0x1c;
pub const VT_SYNC_LOCK: u32 = 0x14;
pub const VT_SYNC_UNLOCK: u32 = 0x1c;
pub const LOCK_OBJECT: u32 = 0x00;
pub const LOCK_HOBJECT: u32 = 0x04;
pub const LOCK_ACQUIRED: u32 = 0x08;
pub const SIZEOF_CEXCEPTION: u32 = 0x08;
/// CSimpleException and CResourceException (m_bInitialized, m_bLoaded, m_szMessage[128], m_nResourceID).
pub const SIZEOF_CSIMPLEEXCEPTION: u32 = 0x118;
pub const VT_EXC_GET_ERROR_MESSAGE: u32 = 0x14;
/// Buffer CException::ReportError formats the message into.
pub const REPORT_ERROR_MAX: u32 = 512;
pub const AFX_IDP_NO_ERROR_AVAILABLE: u32 = 0xF020;
pub const MB_ICONERROR: u32 = 0x10;

// ── CGdiObject and CClientDC ──
pub const SIZEOF_CGDIOBJECT: u32 = 0x08;
pub const CLIENTDC_HWND: u32 = 0x18;
pub const SIZEOF_CCLIENTDC: u32 = 0x1c;

// ── CPtrList / CStringList (CObList layout) ──
pub const LIST_HEAD: u32 = 0x04;
pub const LIST_TAIL: u32 = 0x08;
pub const LIST_COUNT: u32 = 0x0c;
pub const LIST_FREE: u32 = 0x10;
pub const LIST_BLOCKS: u32 = 0x14;
pub const LIST_BLOCK_SIZE: u32 = 0x18;
pub const SIZEOF_CPTRLIST: u32 = 0x1c;
pub const LIST_NODE_NEXT: u32 = 0x00;
pub const LIST_NODE_DATA: u32 = 0x08;

// ── CFileStatus / SYSTEMTIME ──
pub const FS_CTIME: u32 = 0x00;
pub const FS_MTIME: u32 = 0x04;
pub const FS_ATIME: u32 = 0x08;
pub const FS_SIZE: u32 = 0x0c;
pub const FS_ATTRIBUTE: u32 = 0x10;
pub const FS_FULL_NAME: u32 = 0x12;
pub const SIZEOF_CFILESTATUS: u32 = 540;
pub const MAX_PATH: u32 = 260;
pub const SIZEOF_FILETIME: u32 = 8;
pub const SIZEOF_SYSTEMTIME: u32 = 16;
/// struct tm fields: tm_sec, tm_min, tm_hour, tm_mday, tm_mon, tm_year, tm_wday.
pub const TM_SEC: u32 = 0x00;
pub const TM_MIN: u32 = 0x04;
pub const TM_HOUR: u32 = 0x08;
pub const TM_MDAY: u32 = 0x0c;
pub const TM_MON: u32 = 0x10;
pub const TM_YEAR: u32 = 0x14;
pub const TM_WDAY: u32 = 0x18;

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
pub const WM_CREATE: u32 = 0x0001;
pub const WM_DESTROY: u32 = 0x0002;
pub const WM_SIZE: u32 = 0x0005;
pub const WM_ACTIVATE: u32 = 0x0006;
pub const WM_SETFOCUS: u32 = 0x0007;
pub const WM_ENABLE: u32 = 0x000A;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_SETCURSOR: u32 = 0x0020;
pub const WM_SETFONT: u32 = 0x0030;
pub const WM_SETICON: u32 = 0x0080;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_KEYLAST: u32 = 0x0108;
pub const WM_SYSKEYDOWN: u32 = 0x0104;
pub const WM_SYSKEYUP: u32 = 0x0105;
pub const WM_SYSCHAR: u32 = 0x0106;
pub const WM_INITDIALOG: u32 = 0x0110;
pub const WM_SYSCOMMAND: u32 = 0x0112;
pub const WM_HSCROLL: u32 = 0x0114;
pub const WM_VSCROLL: u32 = 0x0115;
pub const CB_SHOWDROPDOWN: u32 = 0x014F;
pub const CBS_TYPE_MASK: u32 = 0x000F;
pub const CBS_DROPDOWN: u32 = 0x0002;
pub const CBS_DROPDOWNLIST: u32 = 0x0003;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_MOUSELAST: u32 = 0x0209;
pub const WM_SETTINGCHANGE: u32 = 0x001A;
pub const WM_NOTIFY: u32 = 0x004E;
pub const WM_COMMAND: u32 = 0x0111;
pub const WM_SYSTIMER: u32 = 0x0118;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_USER_REGISTERED: u32 = 0xC000;
/// MFC private messages.
pub const WM_QUERYAFXWNDPROC: u32 = 0x0360;
pub const WM_SIZEPARENT: u32 = 0x0361;
pub const WM_SETMESSAGESTRING: u32 = 0x0362;
pub const WM_IDLEUPDATECMDUI: u32 = 0x0363;
pub const WM_INITIALUPDATE: u32 = 0x0364;
pub const WM_COMMANDHELP: u32 = 0x0365;
pub const WM_DISABLEMODAL: u32 = 0x036C;
pub const WM_POPMESSAGESTRING: u32 = 0x0375;
pub const WM_HELPPROMPTADDR: u32 = 0x0376;
pub const WM_KICKIDLE: u32 = 0x036A;
/// CE has no WM_NCDESTROY: MFC sends this after WM_DESTROY.
pub const WM_AFX_NCDESTROY: u32 = 0x7FFF;
pub const WM_REFLECT_BASE: u32 = 0xBC00;
pub const CN_UPDATE_COMMAND_UI: u32 = 0xFFFF_FFFF;
pub const GWL_WNDPROC: u32 = 0xFFFF_FFFC;
pub const GWL_STYLE: u32 = 0xFFFF_FFF0;
pub const GWL_EXSTYLE: u32 = 0xFFFF_FFEC;
pub const PM_NOREMOVE: u32 = 0;
pub const PM_REMOVE: u32 = 1;
pub const DWL_DLGPROC: u32 = 4;
pub const WS_CHILD: u32 = 0x4000_0000;
pub const WS_VISIBLE: u32 = 0x1000_0000;
pub const WS_EX_LAYOUTRTL: u32 = 0x0040_0000;
pub const ES_MULTILINE: u32 = 0x0004;
pub const VK_CANCEL: u32 = 0x03;
pub const VK_ESCAPE: u32 = 0x1B;
pub const SW_HIDE: u32 = 0;
pub const SW_SHOWNORMAL: u32 = 1;
pub const SW_SHOWNOACTIVATE: u32 = 4;
pub const SW_SHOW: u32 = 5;
pub const SW_MINIMIZE: u32 = 6;
pub const SW_SHOWNA: u32 = 8;
/// What CFrameWnd::ActivateFrame shows an iconic frame with (mfcce400's value).
pub const SW_RESTORE_CE: u32 = 13;
pub const SIZE_MINIMIZED: u32 = 1;
pub const WA_INACTIVE: u32 = 0;
pub const WA_ACTIVE: u32 = 1;
pub const GW_HWNDFIRST: u32 = 0;
pub const GW_HWNDNEXT: u32 = 2;
pub const GW_OWNER: u32 = 4;
pub const GW_CHILD: u32 = 5;
pub const SWP_NOSIZE: u32 = 0x0001;
pub const SWP_NOMOVE: u32 = 0x0002;
pub const SWP_NOZORDER: u32 = 0x0004;
pub const SWP_NOACTIVATE: u32 = 0x0010;
pub const SWP_HIDEWINDOW: u32 = 0x0080;
pub const RT_ICON: u32 = 3;
pub const RT_DIALOG: u32 = 5;
pub const RT_ACCELERATOR: u32 = 9;
pub const RT_GROUP_ICON: u32 = 14;
pub const RT_DLGINIT: u32 = 240;
pub const IMAGE_ICON: u32 = 1;
pub const ICON_SMALL: u32 = 0;
pub const SMALL_ICON_SIZE: u32 = 16;
/// DLGINIT messages (the 16-bit numbers a resource may hold, and their Win32 equivalents).
pub const LB_ADDSTRING_16: u32 = 0x0401;
pub const CB_ADDSTRING_16: u32 = 0x0403;
pub const LB_ADDSTRING: u32 = 0x0180;
pub const CB_ADDSTRING: u32 = 0x0143;
pub const LB_ERR: u32 = 0xFFFF_FFFF;
/// MLF_SHOWONIDLE: RunModalLoop shows the window once the queue is empty.
pub const MLF_SHOWONIDLE: u32 = 0x0001 << 2;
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
/// WNDCLASSW: style, lpfnWndProc, cbClsExtra, cbWndExtra, hInstance, hIcon, hCursor, hbrBackground, menu, name.
pub const WNDCLASS_STYLE: u32 = 0x00;
pub const WNDCLASS_HINSTANCE: u32 = 0x10;
pub const WNDCLASS_HICON: u32 = 0x14;
pub const WNDCLASS_HCURSOR: u32 = 0x18;
pub const WNDCLASS_HBRUSH: u32 = 0x1c;
pub const WNDCLASS_NAME: u32 = 0x24;
/// CREATESTRUCTW: lpCreateParams, hInstance, hMenu, hwndParent, cy, cx, y, x, style, lpszName, lpszClass, dwExStyle.
pub const CS_CREATE_PARAMS: u32 = 0x00;
pub const CS_STYLE: u32 = 0x20;
pub const CS_CLASS: u32 = 0x28;
pub const SIZEOF_CREATESTRUCTW: u32 = 48;
pub const SIZEOF_PAINTSTRUCT: u32 = 64;
pub const SIZEOF_TM: u32 = 36;
