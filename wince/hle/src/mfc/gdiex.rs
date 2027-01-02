//! CClientDC, CDC's pen position (MFC for CE keeps the current point in the CDC and draws lines with Polyline),
//! FillSolidRect(LPCRECT), SaveDC / RestoreDC and selecting brushes, pens, fonts and stock objects into a CDC.

use super::cont::{core, done, Step};
use super::data::{RESOURCE_EXCEPTION, VT_CLIENTDC};
use super::layout::*;
use super::wndmap::{handle_object, hwnd_of};
use super::{addr, Args, Native, INTERNAL, MFC};
use crate::emu::Emu;
use crate::gwes::gdi::constants::ETO_OPAQUE;
use crate::{kernel, mem};

/// ??0CClientDC@@QAA@PAVCWnd@@@Z: GetDC of the window, attached; AfxThrowResourceException if that fails.
fn client_dc_ctor(emu: &mut Emu, a: &Args) -> Step {
    let [this, wnd, _, _] = a.r;
    let vt = addr(emu, VT_CLIENTDC);
    mem::w32(emu, this, vt);
    mem::fill(emu, this + DC_HDC, (SIZEOF_CCLIENTDC - DC_HDC) as usize, 0);
    let h = hwnd_of(emu, wnd);
    mem::w32(emu, this + CLIENTDC_HWND, h);
    let hdc = core(emu, "GetDC", &[h]);
    if hdc == 0 {
        return Step::Throw(addr(emu, RESOURCE_EXCEPTION));
    }
    mem::w32(emu, this + DC_HDC, hdc);
    mem::w32(emu, this + DC_HATTRIB, hdc);
    emu.mfc.dc_perm.insert(hdc, this);
    done(this)
}

/// ??1CClientDC@@UAA@XZ: ReleaseDC of the detached DC.
fn client_dc_dtor(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let vt = addr(emu, VT_CLIENTDC);
    mem::w32(emu, this, vt);
    let hdc = mem::r32(emu, this + DC_HDC);
    if hdc != 0 && emu.mfc.dc_perm.get(&hdc) == Some(&this) {
        emu.mfc.dc_perm.remove(&hdc);
    }
    mem::w32(emu, this + DC_HDC, 0);
    mem::w32(emu, this + DC_HATTRIB, 0);
    let h = mem::r32(emu, this + CLIENTDC_HWND);
    core(emu, "ReleaseDC", &[h, hdc]);
    done(0)
}

fn client_dc_deleting_dtor(emu: &mut Emu, a: &Args) -> Step {
    client_dc_dtor(emu, a);
    if a.r[1] & 1 != 0 {
        kernel::heap_free(emu, a.r[0]);
    }
    done(a.r[0])
}

/// ?MoveTo@CDC@@QAA?AVCPoint@@HH@Z (this, result, x, y): the previous position.
fn move_to(emu: &mut Emu, a: &Args) -> Step {
    let [this, result, x, y] = a.r;
    let (ox, oy) = (mem::r32(emu, this + DC_CUR_X), mem::r32(emu, this + DC_CUR_Y));
    mem::w32(emu, this + DC_CUR_X, x);
    mem::w32(emu, this + DC_CUR_Y, y);
    mem::w32(emu, result, ox);
    mem::w32(emu, result + 4, oy);
    done(result)
}

/// ?LineTo@CDC@@QAAHHH@Z: a two-point Polyline from the current position, which moves on success.
fn line_to(emu: &mut Emu, a: &Args) -> Step {
    let [this, x, y, _] = a.r;
    let pts = kernel::heap_alloc(emu, 16, false);
    let (cx, cy) = (mem::r32(emu, this + DC_CUR_X), mem::r32(emu, this + DC_CUR_Y));
    for (i, v) in [cx, cy, x, y].iter().enumerate() {
        mem::w32(emu, pts + 4 * i as u32, *v);
    }
    let hdc = mem::r32(emu, this + DC_HDC);
    let ok = core(emu, "Polyline", &[hdc, pts, 2]);
    kernel::heap_free(emu, pts);
    if ok != 0 {
        mem::w32(emu, this + DC_CUR_X, x);
        mem::w32(emu, this + DC_CUR_Y, y);
    }
    done(ok)
}

/// ?FillSolidRect@CDC@@QAAXPBUtagRECT@@K@Z: an opaque ExtTextOut in the colour.
fn fill_solid_rect(emu: &mut Emu, a: &Args) -> Step {
    let [this, rect, clr, _] = a.r;
    let hdc = mem::r32(emu, this + DC_HDC);
    core(emu, "SetBkColor", &[hdc, clr]);
    core(emu, "ExtTextOutW", &[hdc, 0, 0, ETO_OPAQUE, rect, 0, 0, 0]);
    done(0)
}

/// ?SelectGdiObject@CDC@@KAPAVCGdiObject@@PAUHDC__@@PAX@Z (hDC, hObject)
fn select_gdi_object(emu: &mut Emu, a: &Args) -> Step {
    let old = core(emu, "SelectObject", &[a.r[0], a.r[1]]);
    done(handle_object(emu, old))
}

/// CDC::SelectObject(CBrush*) / (CPen*) / (CFont*).
fn select_object(emu: &mut Emu, a: &Args) -> Step {
    let [this, obj, _, _] = a.r;
    let h = if obj != 0 { mem::r32(emu, obj + GDI_HOBJECT) } else { 0 };
    done(select_handle(emu, this, h))
}

/// Selects `h` into the output DC (when it differs) and the attribute DC; the CGdiObject of the old object.
fn select_handle(emu: &mut Emu, this: u32, h: u32) -> u32 {
    let (hdc, attrib) = (mem::r32(emu, this + DC_HDC), mem::r32(emu, this + DC_HATTRIB));
    let mut old = 0;
    if hdc != attrib {
        old = core(emu, "SelectObject", &[hdc, h]);
    }
    if attrib != 0 {
        old = core(emu, "SelectObject", &[attrib, h]);
    }
    handle_object(emu, old)
}

/// ?SelectStockObject@CDC@@UAAPAVCGdiObject@@H@Z
fn select_stock_object(emu: &mut Emu, a: &Args) -> Step {
    let h = core(emu, "GetStockObject", &[a.r[1]]);
    done(select_handle(emu, a.r[0], h))
}

/// ?SaveDC@CDC@@UAAHXZ: the attribute DC's saved state; -1 when the output DC was saved too.
fn save_dc(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let (hdc, attrib) = (mem::r32(emu, this + DC_HDC), mem::r32(emu, this + DC_HATTRIB));
    let mut r = 0;
    if attrib != 0 {
        r = core(emu, "SaveDC", &[attrib]);
    }
    if hdc != attrib && core(emu, "SaveDC", &[hdc]) != 0 {
        r = u32::MAX;
    }
    done(r)
}

/// ?RestoreDC@CDC@@UAAHH@Z
fn restore_dc(emu: &mut Emu, a: &Args) -> Step {
    let [this, saved, _, _] = a.r;
    let (hdc, attrib) = (mem::r32(emu, this + DC_HDC), mem::r32(emu, this + DC_HATTRIB));
    let mut ok = true;
    if hdc != attrib {
        ok = core(emu, "RestoreDC", &[hdc, saved]) != 0;
    }
    if attrib != 0 {
        ok = ok && core(emu, "RestoreDC", &[attrib, saved]) != 0;
    }
    done(u32::from(ok))
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (MFC, "?SelectStockObject@CDC@@UAAPAVCGdiObject@@H@Z", select_stock_object),
    (MFC, "?SaveDC@CDC@@UAAHXZ", save_dc),
    (MFC, "?RestoreDC@CDC@@UAAHH@Z", restore_dc),
    (MFC, "?SelectObject@CDC@@UAAPAVCFont@@PAV2@@Z", select_object),
    (MFC, "??0CClientDC@@QAA@PAVCWnd@@@Z", client_dc_ctor),
    (MFC, "??1CClientDC@@UAA@XZ", client_dc_dtor),
    (INTERNAL, "dtor:CClientDC", client_dc_deleting_dtor),
    (MFC, "?MoveTo@CDC@@QAA?AVCPoint@@HH@Z", move_to),
    (MFC, "?LineTo@CDC@@QAAHHH@Z", line_to),
    (MFC, "?FillSolidRect@CDC@@QAAXPBUtagRECT@@K@Z", fill_solid_rect),
    (MFC, "?SelectGdiObject@CDC@@KAPAVCGdiObject@@PAUHDC__@@PAX@Z", select_gdi_object),
    (MFC, "?SelectObject@CDC@@QAAPAVCBrush@@PAV2@@Z", select_object),
    (MFC, "?SelectObject@CDC@@QAAPAVCPen@@PAV2@@Z", select_object),
];
