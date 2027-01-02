//! Runtime classes of the built-in MFC: the CRuntimeClass objects (built with the rest of the static data), each
//! class's GetRuntimeClass and pfnGetBaseClass, and the exported class* data objects.

use super::cont::{done, Step};
use super::layout::*;
use super::{addr, Args, Native, INTERNAL, MFC};
use crate::emu::Emu;

/// Runtime classes: (class, base class, object size, exported CRuntimeClass name). Sizes are the release DLL's.
pub const CLASSES: &[(&str, &str, u32, &str)] = &[
    ("CObject", "", 4, "?classCObject@CObject@@2UCRuntimeClass@@B"),
    ("CCmdTarget", "CObject", SIZEOF_CCMDTARGET, "?classCCmdTarget@CCmdTarget@@2UCRuntimeClass@@B"),
    ("CWnd", "CCmdTarget", SIZEOF_CWND, "?classCWnd@CWnd@@2UCRuntimeClass@@B"),
    ("CWinThread", "CCmdTarget", SIZEOF_CWINTHREAD, "?classCWinThread@CWinThread@@2UCRuntimeClass@@B"),
    ("CWinApp", "CWinThread", SIZEOF_CWINAPP, "?classCWinApp@CWinApp@@2UCRuntimeClass@@B"),
    ("CDC", "CObject", SIZEOF_CDC, "?classCDC@CDC@@2UCRuntimeClass@@B"),
    ("CPaintDC", "CDC", PDC_PS + SIZEOF_PAINTSTRUCT, "?classCPaintDC@CPaintDC@@2UCRuntimeClass@@B"),
    ("CGdiObject", "CObject", SIZEOF_CGDIOBJECT, "?classCGdiObject@CGdiObject@@2UCRuntimeClass@@B"),
    ("CBitmap", "CGdiObject", SIZEOF_CGDIOBJECT, "?classCBitmap@CBitmap@@2UCRuntimeClass@@B"),
    ("CFont", "CGdiObject", SIZEOF_CGDIOBJECT, "?classCFont@CFont@@2UCRuntimeClass@@B"),
    ("CRgn", "CGdiObject", SIZEOF_CGDIOBJECT, "?classCRgn@CRgn@@2UCRuntimeClass@@B"),
    ("CFile", "CObject", SIZEOF_CFILE, "?classCFile@CFile@@2UCRuntimeClass@@B"),
    ("CException", "CObject", SIZEOF_CEXCEPTION, "?classCException@CException@@2UCRuntimeClass@@B"),
    ("CFileException", "CException", SIZEOF_CFILEEXCEPTION, "?classCFileException@CFileException@@2UCRuntimeClass@@B"),
    ("CDialog", "CWnd", SIZEOF_CDIALOG, "?classCDialog@CDialog@@2UCRuntimeClass@@B"),
    ("CCommonDialog", "CDialog", SIZEOF_CDIALOG, "?classCCommonDialog@CCommonDialog@@2UCRuntimeClass@@B"),
    ("CFileDialog", "CCommonDialog", SIZEOF_CFILEDIALOG, "?classCFileDialog@CFileDialog@@2UCRuntimeClass@@B"),
    ("CImageList", "CObject", SIZEOF_CIMAGELIST, "?classCImageList@CImageList@@2UCRuntimeClass@@B"),
    ("CFrameWnd", "CWnd", SIZEOF_CFRAMEWND, "?classCFrameWnd@CFrameWnd@@2UCRuntimeClass@@B"),
    ("CClientDC", "CDC", SIZEOF_CCLIENTDC, "?classCClientDC@CClientDC@@2UCRuntimeClass@@B"),
    ("CSyncObject", "CObject", SIZEOF_CSYNCOBJECT, "?classCSyncObject@CSyncObject@@2UCRuntimeClass@@B"),
    ("CCriticalSection", "CSyncObject", SIZEOF_CCRITICALSECTION, "?classCCriticalSection@CCriticalSection@@2UCRuntimeClass@@B"),
    ("CBrush", "CGdiObject", SIZEOF_CGDIOBJECT, "?classCBrush@CBrush@@2UCRuntimeClass@@B"),
    ("CPen", "CGdiObject", SIZEOF_CGDIOBJECT, "?classCPen@CPen@@2UCRuntimeClass@@B"),
    ("CPtrList", "CObject", SIZEOF_CPTRLIST, "?classCPtrList@CPtrList@@2UCRuntimeClass@@B"),
    ("CSimpleException", "CException", SIZEOF_CSIMPLEEXCEPTION, "?classCSimpleException@CSimpleException@@2UCRuntimeClass@@B"),
    ("CResourceException", "CSimpleException", SIZEOF_CSIMPLEEXCEPTION, "?classCResourceException@CResourceException@@2UCRuntimeClass@@B"),
];
pub const C_DIALOG: usize = 14;
pub const C_COMMONDIALOG: usize = 15;
#[cfg(test)]
pub const C_FRAMEWND: usize = 18;
#[cfg(test)]
pub const C_RESOURCEEXCEPTION: usize = 26;

/// Whether `name` is the exported CRuntimeClass of one of the classes.
pub fn is_class_export(name: &str) -> bool {
    CLASSES.iter().any(|c| c.3 == name)
}

/// Address of class `i`'s CRuntimeClass.
pub fn class_addr(emu: &mut Emu, i: usize) -> u32 {
    addr(emu, CLASSES[i].3)
}

/// GetRuntimeClass of class `I`.
fn rtc<const I: usize>(emu: &mut Emu, _: &Args) -> Step {
    done(class_addr(emu, I))
}

/// pfnGetBaseClass of class `I`.
fn base<const I: usize>(emu: &mut Emu, _: &Args) -> Step {
    let b = CLASSES[I].1;
    match CLASSES.iter().position(|c| c.0 == b) {
        Some(j) => done(class_addr(emu, j)),
        None => done(0),
    }
}

macro_rules! class_funcs {
    ($($i:literal $n:literal),* $(,)?) => {
        &[$(
            (INTERNAL, concat!("rtc:", $n), rtc::<$i>),
            (INTERNAL, concat!("base:", $n), base::<$i>),
            (MFC, concat!("?GetRuntimeClass@", $n, "@@UBAPAUCRuntimeClass@@XZ"), rtc::<$i>),
        )*]
    };
}

pub const FUNCS: &[(&str, &str, Native)] = class_funcs![
    0 "CObject", 1 "CCmdTarget", 2 "CWnd", 3 "CWinThread", 4 "CWinApp", 5 "CDC", 6 "CPaintDC", 7 "CGdiObject",
    8 "CBitmap", 9 "CFont", 10 "CRgn", 11 "CFile", 12 "CException", 13 "CFileException", 14 "CDialog",
    15 "CCommonDialog", 16 "CFileDialog", 17 "CImageList", 18 "CFrameWnd", 19 "CClientDC", 20 "CSyncObject",
    21 "CCriticalSection", 22 "CBrush", 23 "CPen", 24 "CPtrList", 25 "CSimpleException", 26 "CResourceException",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_funcs_follow_the_table() {
        assert_eq!(FUNCS.len(), 3 * CLASSES.len());
        for (i, c) in CLASSES.iter().enumerate() {
            assert_eq!(FUNCS[3 * i].1, format!("rtc:{}", c.0));
        }
        assert_eq!(CLASSES[C_DIALOG].0, "CDialog");
        assert_eq!(CLASSES[C_COMMONDIALOG].0, "CCommonDialog");
        assert_eq!(CLASSES[C_FRAMEWND].0, "CFrameWnd");
        assert_eq!(CLASSES[C_RESOURCEEXCEPTION].0, "CResourceException");
    }
}
