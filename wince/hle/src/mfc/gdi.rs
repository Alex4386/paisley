//! CDC, CPaintDC and CGdiObject, and MFC for CE's wce_ GDI helpers (CE lacks CreateFont and CreateRectRgn).

use super::cont::{core, done, vcall, Step};
use super::data::{base, rtc, C_IMAGELIST, VT_DC, VT_IMAGELIST, VT_PAINTDC};
use super::layout::*;
use super::wndmap::{dc_from_handle, hwnd_of};
use super::{addr, Args, Native, INTERNAL, MFC};
use crate::emu::Emu;
use crate::gwes::gdi::constants::{ETO_OPAQUE, PS_DASH, PS_DOT};
use crate::{kernel, mem};

fn construct_dc(emu: &mut Emu, this: u32, vt: u32) {
    mem::w32(emu, this, vt);
    for off in (DC_HDC..SIZEOF_CDC).step_by(4) {
        mem::w32(emu, this + off, 0);
    }
}

/// ??0CDC@@QAA@XZ
fn dc_ctor(emu: &mut Emu, a: &Args) -> Step {
    let vt = addr(emu, VT_DC);
    construct_dc(emu, a.r[0], vt);
    done(a.r[0])
}

/// CDC::Detach: the old output DC.
fn detach(emu: &mut Emu, this: u32) -> u32 {
    let h = mem::r32(emu, this + DC_HDC);
    if h != 0 && emu.mfc.dc_perm.get(&h) == Some(&this) {
        emu.mfc.dc_perm.remove(&h);
    }
    mem::w32(emu, this + DC_HDC, 0);
    mem::w32(emu, this + DC_HATTRIB, 0);
    h
}

/// ??1CDC@@UAA@XZ: deletes an attached DC.
fn dc_dtor(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    if mem::r32(emu, this + DC_HDC) != 0 {
        let h = detach(emu, this);
        core(emu, "DeleteDC", &[h]);
    }
    done(0)
}

fn dc_deleting_dtor(emu: &mut Emu, a: &Args) -> Step {
    dc_dtor(emu, a);
    if a.r[1] & 1 != 0 {
        kernel::heap_free(emu, a.r[0]);
    }
    done(a.r[0])
}

/// ?Attach@CDC@@QAAHPAUHDC__@@@Z
fn attach(emu: &mut Emu, a: &Args) -> Step {
    let [this, h, _, _] = a.r;
    if h == 0 {
        return done(0);
    }
    mem::w32(emu, this + DC_HDC, h);
    if let Some(t) = emu.mfc.dc_temp.remove(&h) {
        kernel::heap_free(emu, t);
    }
    emu.mfc.dc_perm.insert(h, this);
    vcall(emu, this, VT_SET_ATTRIB_DC, &[h], |_, _| done(1))
}

/// ?DeleteDC@CDC@@QAAHXZ
fn delete_dc(emu: &mut Emu, a: &Args) -> Step {
    if mem::r32(emu, a.r[0] + DC_HDC) == 0 {
        return done(0);
    }
    let h = detach(emu, a.r[0]);
    done(core(emu, "DeleteDC", &[h]))
}

/// ?FromHandle@CDC@@SAPAV1@PAUHDC__@@@Z
fn dc_from_handle_native(emu: &mut Emu, a: &Args) -> Step {
    done(dc_from_handle(emu, a.r[0]))
}

fn set_attrib_dc(emu: &mut Emu, a: &Args) -> Step {
    mem::w32(emu, a.r[0] + DC_HATTRIB, a.r[1]);
    done(0)
}

fn set_output_dc(emu: &mut Emu, a: &Args) -> Step {
    mem::w32(emu, a.r[0] + DC_HDC, a.r[1]);
    done(0)
}

fn release_attrib_dc(emu: &mut Emu, a: &Args) -> Step {
    mem::w32(emu, a.r[0] + DC_HATTRIB, 0);
    done(0)
}

fn release_output_dc(emu: &mut Emu, a: &Args) -> Step {
    mem::w32(emu, a.r[0] + DC_HDC, 0);
    done(0)
}

/// ?SetBkColor@CDC@@UAAKK@Z / ?SetTextColor@CDC@@UAAKK@Z: on both DCs, the attribute DC's old value.
fn set_color(emu: &mut Emu, a: &Args, f: &str) -> Step {
    let (hdc, attr) = (mem::r32(emu, a.r[0] + DC_HDC), mem::r32(emu, a.r[0] + DC_HATTRIB));
    let mut old = 0;
    if hdc != 0 && hdc != attr {
        old = core(emu, f, &[hdc, a.r[1]]);
    }
    if attr != 0 {
        old = core(emu, f, &[attr, a.r[1]]);
    }
    done(old)
}

fn set_bk_color(emu: &mut Emu, a: &Args) -> Step {
    set_color(emu, a, "SetBkColor")
}

fn set_text_color(emu: &mut Emu, a: &Args) -> Step {
    set_color(emu, a, "SetTextColor")
}

/// ?GetClipBox@CDC@@UBAHPAUtagRECT@@@Z
fn get_clip_box(emu: &mut Emu, a: &Args) -> Step {
    let hdc = mem::r32(emu, a.r[0] + DC_HDC);
    done(core(emu, "GetClipBox", &[hdc, a.r[1]]))
}

/// ?RectVisible@CDC@@UBAHPBUtagRECT@@@Z
fn rect_visible(emu: &mut Emu, a: &Args) -> Step {
    let hdc = mem::r32(emu, a.r[0] + DC_HDC);
    done(core(emu, "RectVisible", &[hdc, a.r[1]]))
}

/// ?DrawTextW@CDC@@UAAHPBGHPAUtagRECT@@I@Z (this, text, count, rect, format)
fn draw_text(emu: &mut Emu, a: &Args) -> Step {
    let hdc = mem::r32(emu, a.r[0] + DC_HDC);
    let fmt = a.get(emu, 4);
    done(core(emu, "DrawTextW", &[hdc, a.r[1], a.r[2], a.r[3], fmt]))
}

/// ?ExtTextOutW@CDC@@UAAHHHIPBUtagRECT@@PBGIPAH@Z (this, x, y, options, rect, text, count, dx)
fn ext_text_out(emu: &mut Emu, a: &Args) -> Step {
    let hdc = mem::r32(emu, a.r[0] + DC_HDC);
    let rest: Vec<u32> = (4..8).map(|i| a.get(emu, i)).collect();
    done(core(emu, "ExtTextOutW", &[hdc, a.r[1], a.r[2], a.r[3], rest[0], rest[1], rest[2], rest[3]]))
}

/// ??0CPaintDC@@QAA@PAVCWnd@@@Z: BeginPaint into m_ps and attach.
fn paint_ctor(emu: &mut Emu, a: &Args) -> Step {
    let [this, wnd, _, _] = a.r;
    let vt = addr(emu, VT_PAINTDC);
    construct_dc(emu, this, vt);
    let h = hwnd_of(emu, wnd);
    mem::w32(emu, this + PDC_HWND, h);
    let hdc = core(emu, "BeginPaint", &[h, this + PDC_PS]);
    if hdc == 0 {
        super::warn(emu, "CPaintDC: BeginPaint failed");
        return done(this);
    }
    let s = attach(emu, &Args { r: [this, hdc, 0, 0], sp: 0 });
    super::cont::seq(emu, s, move |_, _| done(this))
}

/// ??1CPaintDC@@UAA@XZ: EndPaint and detach (the DC is not deleted).
fn paint_dtor(emu: &mut Emu, a: &Args) -> Step {
    let this = a.r[0];
    let h = mem::r32(emu, this + PDC_HWND);
    core(emu, "EndPaint", &[h, this + PDC_PS]);
    detach(emu, this);
    done(0)
}

fn paint_deleting_dtor(emu: &mut Emu, a: &Args) -> Step {
    paint_dtor(emu, a);
    if a.r[1] & 1 != 0 {
        kernel::heap_free(emu, a.r[0]);
    }
    done(a.r[0])
}

/// ?Attach@CGdiObject@@QAAHPAX@Z
fn gdi_attach(emu: &mut Emu, a: &Args) -> Step {
    if a.r[1] == 0 {
        return done(0);
    }
    mem::w32(emu, a.r[0] + GDI_HOBJECT, a.r[1]);
    done(1)
}

/// ?DeleteObject@CGdiObject@@QAAHXZ
fn gdi_delete_object(emu: &mut Emu, a: &Args) -> Step {
    let h = mem::r32(emu, a.r[0] + GDI_HOBJECT);
    if h == 0 {
        return done(0);
    }
    mem::w32(emu, a.r[0] + GDI_HOBJECT, 0);
    done(core(emu, "DeleteObject", &[h]))
}

/// ?wce_CreateFont@@YAPAUHFONT__@@HHHHHEEEEEEEEPBG@Z: CreateFont through a LOGFONTW.
fn wce_create_font(emu: &mut Emu, a: &Args) -> Step {
    let v: Vec<u32> = (0..14).map(|i| a.get(emu, i)).collect();
    let lf = kernel::heap_alloc(emu, SIZEOF_LOGFONTW, true);
    for i in 0..5 {
        mem::w32(emu, lf + 4 * i, v[i as usize]);
    }
    for i in 0..8 {
        mem::w8(emu, lf + 20 + i, v[5 + i as usize] & 0xff);
    }
    let face = super::wunits(emu, v[13]);
    let n = face.len().min(LF_FACESIZE as usize - 1);
    super::write_units(emu, lf + 28, &face[..n]);
    let h = core(emu, "CreateFontIndirectW", &[lf]);
    kernel::heap_free(emu, lf);
    done(h)
}

fn rect_region(emu: &mut Emu, l: u32, t: u32, r: u32, b: u32) -> u32 {
    let rc = kernel::heap_alloc(emu, 16, false);
    for (i, v) in [l, t, r, b].iter().enumerate() {
        mem::w32(emu, rc + 4 * i as u32, *v);
    }
    let h = core(emu, "CreateRectRgnIndirect", &[rc]);
    kernel::heap_free(emu, rc);
    h
}

/// ?wce_CreateRectRgn@@YAPAUHRGN__@@HHHH@Z
fn wce_create_rect_rgn(emu: &mut Emu, a: &Args) -> Step {
    done(rect_region(emu, a.r[0], a.r[1], a.r[2], a.r[3]))
}

/// ?wce_SetRectRgn@@YAHPAUHRGN__@@HHHH@Z (hrgn, l, t, r, b)
fn wce_set_rect_rgn(emu: &mut Emu, a: &Args) -> Step {
    let b = a.get(emu, 4);
    let tmp = rect_region(emu, a.r[1], a.r[2], a.r[3], b);
    if tmp == 0 {
        return done(0);
    }
    let r = core(emu, "CombineRgn", &[a.r[0], tmp, 0, RGN_COPY]);
    core(emu, "DeleteObject", &[tmp]);
    done(u32::from(r != ERROR_RGN))
}

/// ?wce_CreatePen@@YAPAUHPEN__@@HHK@Z (nPenStyle, nWidth, crColor): CreatePenIndirect, as the release DLL does it:
/// CE has no PS_DOT (a dotted pen becomes PS_DASH) and a zero width becomes 1.
fn wce_create_pen(emu: &mut Emu, a: &Args) -> Step {
    let [style, width, color, _] = a.r;
    let style = if style == PS_DOT { PS_DASH } else { style };
    let lp = kernel::heap_alloc(emu, SIZEOF_LOGPEN, true);
    mem::w32(emu, lp, style);
    mem::w32(emu, lp + LOGPEN_WIDTH, if width == 0 { 1 } else { width });
    mem::w32(emu, lp + LOGPEN_WIDTH + 4, 1);
    mem::w32(emu, lp + LOGPEN_COLOR, color);
    let h = core(emu, "CreatePenIndirect", &[lp]);
    kernel::heap_free(emu, lp);
    done(h)
}

/// ?FillSolidRect@CDC@@QAAXHHHHK@Z (this, x, y, cx, cy, clr): SetBkColor, then an opaque ExtTextOut of no text.
fn fill_solid_rect(emu: &mut Emu, a: &Args) -> Step {
    let [this, x, y, cx] = a.r;
    let (cy, clr) = (a.get(emu, 4), a.get(emu, 5));
    let hdc = mem::r32(emu, this + DC_HDC);
    core(emu, "SetBkColor", &[hdc, clr]);
    let rc = kernel::heap_alloc(emu, 16, false);
    for (i, v) in [x, y, x.wrapping_add(cx), y.wrapping_add(cy)].iter().enumerate() {
        mem::w32(emu, rc + 4 * i as u32, *v);
    }
    core(emu, "ExtTextOutW", &[hdc, 0, 0, ETO_OPAQUE, rc, 0, 0, 0]);
    kernel::heap_free(emu, rc);
    done(0)
}

/// ?SetBkMode@CDC@@QAAHH@Z: the output DC (when it differs) and the attribute DC; the attribute DC's old mode.
fn set_bk_mode(emu: &mut Emu, a: &Args) -> Step {
    let [this, mode, _, _] = a.r;
    let (out, attrib) = (mem::r32(emu, this + DC_HDC), mem::r32(emu, this + DC_HATTRIB));
    let mut old = 0;
    if out != attrib {
        old = core(emu, "SetBkMode", &[out, mode]);
    }
    if attrib != 0 {
        old = core(emu, "SetBkMode", &[attrib, mode]);
    }
    done(old)
}

/// ??0CImageList@@QAA@XZ
fn image_list_ctor(emu: &mut Emu, a: &Args) -> Step {
    let vt = addr(emu, VT_IMAGELIST);
    mem::w32(emu, a.r[0], vt);
    mem::w32(emu, a.r[0] + IL_HIMAGELIST, 0);
    done(a.r[0])
}

/// ?DeleteImageList@CImageList@@QAAHXZ: Detach, then ImageList_Destroy; FALSE when there is no image list.
fn delete_image_list(emu: &mut Emu, a: &Args) -> Step {
    let h = mem::r32(emu, a.r[0] + IL_HIMAGELIST);
    if h == 0 {
        return done(0);
    }
    mem::w32(emu, a.r[0] + IL_HIMAGELIST, 0);
    done(core(emu, "ImageList_Destroy", &[h]))
}

/// ??1CImageList@@UAA@XZ
fn image_list_dtor(emu: &mut Emu, a: &Args) -> Step {
    delete_image_list(emu, a);
    done(0)
}

fn image_list_deleting_dtor(emu: &mut Emu, a: &Args) -> Step {
    image_list_dtor(emu, a);
    if a.r[1] & 1 != 0 {
        kernel::heap_free(emu, a.r[0]);
    }
    done(a.r[0])
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (MFC, "?wce_CreatePen@@YAPAUHPEN__@@HHK@Z", wce_create_pen),
    (MFC, "?FillSolidRect@CDC@@QAAXHHHHK@Z", fill_solid_rect),
    (MFC, "?SetBkMode@CDC@@QAAHH@Z", set_bk_mode),
    (MFC, "??0CImageList@@QAA@XZ", image_list_ctor),
    (MFC, "??1CImageList@@UAA@XZ", image_list_dtor),
    (INTERNAL, "dtor:CImageList", image_list_deleting_dtor),
    (MFC, "?DeleteImageList@CImageList@@QAAHXZ", delete_image_list),
    (INTERNAL, "rtc:CImageList", rtc::<C_IMAGELIST>),
    (INTERNAL, "base:CImageList", base::<C_IMAGELIST>),
    (MFC, "?GetRuntimeClass@CImageList@@UBAPAUCRuntimeClass@@XZ", rtc::<C_IMAGELIST>),
    (MFC, "??0CDC@@QAA@XZ", dc_ctor),
    (MFC, "??1CDC@@UAA@XZ", dc_dtor),
    (INTERNAL, "dtor:CDC", dc_deleting_dtor),
    (MFC, "?Attach@CDC@@QAAHPAUHDC__@@@Z", attach),
    (MFC, "?DeleteDC@CDC@@QAAHXZ", delete_dc),
    (MFC, "?FromHandle@CDC@@SAPAV1@PAUHDC__@@@Z", dc_from_handle_native),
    (MFC, "?SetAttribDC@CDC@@UAAXPAUHDC__@@@Z", set_attrib_dc),
    (MFC, "?SetOutputDC@CDC@@UAAXPAUHDC__@@@Z", set_output_dc),
    (MFC, "?ReleaseAttribDC@CDC@@UAAXXZ", release_attrib_dc),
    (MFC, "?ReleaseOutputDC@CDC@@UAAXXZ", release_output_dc),
    (MFC, "?SetBkColor@CDC@@UAAKK@Z", set_bk_color),
    (MFC, "?SetTextColor@CDC@@UAAKK@Z", set_text_color),
    (MFC, "?GetClipBox@CDC@@UBAHPAUtagRECT@@@Z", get_clip_box),
    (MFC, "?RectVisible@CDC@@UBAHPBUtagRECT@@@Z", rect_visible),
    (MFC, "?DrawTextW@CDC@@UAAHPBGHPAUtagRECT@@I@Z", draw_text),
    (MFC, "?ExtTextOutW@CDC@@UAAHHHIPBUtagRECT@@PBGIPAH@Z", ext_text_out),
    (MFC, "??0CPaintDC@@QAA@PAVCWnd@@@Z", paint_ctor),
    (MFC, "??1CPaintDC@@UAA@XZ", paint_dtor),
    (INTERNAL, "dtor:CPaintDC", paint_deleting_dtor),
    (MFC, "?Attach@CGdiObject@@QAAHPAX@Z", gdi_attach),
    (MFC, "?DeleteObject@CGdiObject@@QAAHXZ", gdi_delete_object),
    (MFC, "?wce_CreateFont@@YAPAUHFONT__@@HHHHHEEEEEEEEPBG@Z", wce_create_font),
    (MFC, "?wce_CreateRectRgn@@YAPAUHRGN__@@HHHH@Z", wce_create_rect_rgn),
    (MFC, "?wce_SetRectRgn@@YAHPAUHRGN__@@HHHH@Z", wce_set_rect_rgn),
];
