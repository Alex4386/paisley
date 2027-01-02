//! Message maps of the built-in MFC classes ({pfnGetBaseMap, lpEntries} and AFX_MSGMAP_ENTRY arrays), their
//! GetMessageMap functions and the pfnGetBaseMap functions. Entries follow the release mfcce400.dll's maps; handlers
//! that only call CWnd::Default are left out, which routes those messages to DefWindowProc the same way.

use super::cont::{done, Step};
use super::layout::*;
use super::msg::SIG_V_V;
use super::{addr, Args, Native, INTERNAL, MFC};
use crate::emu::Emu;

/// AfxSig values of the handlers below (mfcce400's numbering).
const SIG_B_D: u32 = 1;
const SIG_I_S: u32 = 9;
const SIG_L_WL: u32 = 10;
const SIG_V_W: u32 = 13;
const SIG_V_WII: u32 = 17;
const SIG_V_W_W: u32 = 23;
const SIG_V_WWB: u32 = 28;
const SIG_V_IIW: u32 = 29;

/// (message, code, first id, last id, signature, handler).
type Entry = (u32, u32, u32, u32, u32, &'static str);

pub const ID_APP_EXIT: u32 = 0xE141;

pub struct Map {
    pub key: &'static str,
    /// Index of the base class's map in MAPS, if any.
    pub base: Option<usize>,
    pub entries: &'static [Entry],
}

pub const MAP_CMDTARGET: &str = "?messageMap@CCmdTarget@@1UAFX_MSGMAP@@B";

pub const MAPS: &[Map] = &[
    Map { key: MAP_CMDTARGET, base: None, entries: &[] },
    Map {
        key: "?messageMap@CWnd@@1UAFX_MSGMAP@@B",
        base: Some(0),
        entries: &[
            (WM_AFX_NCDESTROY, 0, 0, 0, SIG_V_V, "?OnNcDestroy@CWnd@@IAAXXZ"),
            (WM_DESTROY, 0, 0, 0, SIG_V_V, "?OnDestroy@CWnd@@IAAXXZ"),
        ],
    },
    Map {
        key: "?messageMap@CWinApp@@1UAFX_MSGMAP@@B",
        base: Some(0),
        entries: &[(WM_COMMAND, 0, ID_APP_EXIT, ID_APP_EXIT, SIG_V_V, "?OnAppExit@CWinApp@@IAAXXZ")],
    },
    Map {
        key: "?messageMap@CDialog@@1UAFX_MSGMAP@@B",
        base: Some(1),
        entries: &[
            (WM_COMMAND, 0, IDOK, IDOK, SIG_V_V, "dlg:OnOK"),
            (WM_COMMAND, 0, IDCANCEL, IDCANCEL, SIG_V_V, "dlg:OnCancel"),
            (WM_INITDIALOG, 0, 0, 0, SIG_L_WL, "?HandleInitDialog@CDialog@@IAAJIJ@Z"),
            (WM_SETFONT, 0, 0, 0, SIG_L_WL, "?HandleSetFont@CDialog@@IAAJIJ@Z"),
        ],
    },
    Map {
        key: "?messageMap@CFrameWnd@@1UAFX_MSGMAP@@B",
        base: Some(1),
        entries: &[
            (WM_POPMESSAGESTRING, 0, 0, 0, SIG_L_WL, "frame:OnPopMessageString"),
            (WM_SETMESSAGESTRING, 0, 0, 0, SIG_L_WL, "frame:OnSetMessageString"),
            (WM_HELPPROMPTADDR, 0, 0, 0, SIG_L_WL, "frame:OnHelpPromptAddr"),
            (WM_IDLEUPDATECMDUI, 0, 0, 0, SIG_V_V, "frame:OnIdleUpdateCmdUI"),
            (WM_HSCROLL, 0, 0, 0, SIG_V_IIW, "frame:OnHScroll"),
            (WM_VSCROLL, 0, 0, 0, SIG_V_IIW, "frame:OnVScroll"),
            (WM_SETFOCUS, 0, 0, 0, SIG_V_W_W, "frame:OnSetFocus"),
            (WM_CREATE, 0, 0, 0, SIG_I_S, "?OnCreate@CFrameWnd@@IAAHPAUtagCREATESTRUCTW@@@Z"),
            (WM_DESTROY, 0, 0, 0, SIG_V_V, "frame:OnDestroy"),
            (WM_CLOSE, 0, 0, 0, SIG_V_V, "frame:OnClose"),
            (WM_SIZE, 0, 0, 0, SIG_V_WII, "?OnSize@CFrameWnd@@IAAXIHH@Z"),
            (WM_ERASEBKGND, 0, 0, 0, SIG_B_D, "frame:OnEraseBkgnd"),
            (WM_ACTIVATE, 0, 0, 0, SIG_V_WWB, "frame:OnActivate"),
            (WM_ENABLE, 0, 0, 0, SIG_V_W, "frame:OnEnable"),
        ],
    },
];
#[cfg(test)]
pub const M_DIALOG: usize = 3;
#[cfg(test)]
pub const M_FRAMEWND: usize = 4;

/// Whether `name` is one of the exported messageMap objects.
pub fn is_map_export(name: &str) -> bool {
    MAPS.iter().any(|m| m.key == name)
}

/// The map object of MAPS[I].
fn map<const I: usize>(emu: &mut Emu, _: &Args) -> Step {
    done(addr(emu, MAPS[I].key))
}

/// pfnGetBaseMap of MAPS[I].
fn base_map<const I: usize>(emu: &mut Emu, _: &Args) -> Step {
    match MAPS[I].base {
        Some(b) => done(addr(emu, MAPS[b].key)),
        None => done(0),
    }
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (INTERNAL, "basemap:0", base_map::<0>),
    (INTERNAL, "basemap:1", base_map::<1>),
    (INTERNAL, "basemap:2", base_map::<2>),
    (INTERNAL, "basemap:3", base_map::<3>),
    (INTERNAL, "basemap:4", base_map::<4>),
    (MFC, "?GetMessageMap@CCmdTarget@@MBAPBUAFX_MSGMAP@@XZ", map::<0>),
    (MFC, "?GetMessageMap@CWnd@@MBAPBUAFX_MSGMAP@@XZ", map::<1>),
    (MFC, "?GetMessageMap@CWinApp@@MBAPBUAFX_MSGMAP@@XZ", map::<2>),
    (MFC, "?GetMessageMap@CDialog@@MBAPBUAFX_MSGMAP@@XZ", map::<3>),
    (MFC, "?GetMessageMap@CFrameWnd@@MBAPBUAFX_MSGMAP@@XZ", map::<4>),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_indices_match_the_table() {
        assert_eq!(MAPS[M_DIALOG].key, "?messageMap@CDialog@@1UAFX_MSGMAP@@B");
        assert_eq!(MAPS[M_FRAMEWND].key, "?messageMap@CFrameWnd@@1UAFX_MSGMAP@@B");
        assert_eq!(FUNCS.iter().filter(|f| f.1.starts_with("basemap:")).count(), MAPS.len());
    }
}
