//! CFrameWnd layout: RecalcLayout, CWnd::RepositionBars (control bars answer WM_SIZEPARENT, the pane with the
//! left-over ID fills the rest) and NegotiateBorderSpace, as in the release mfcce400.dll.
//!
//! Windows CE has no DeferWindowPos, so the left-over pane moves with SetWindowPos (what AfxRepositionWindow does
//! without a DeferWindowPos handle), and control bars see a null hDWP in AFX_SIZEPARENTPARAMS.

use super::cont::{api, core, done, seq, vcall, Step};
use super::layout::*;
use super::wndmap::{from_handle_permanent, hwnd_of, wnd_from_handle};
use super::{Args, Native, MFC};
use crate::emu::Emu;
use crate::{kernel, mem};

const RECT_MAX: u32 = 0x7fff;
const SIZEOF_RECT: u32 = 16;

fn rect(emu: &mut Emu, r: u32) -> [u32; 4] {
    [0, 4, 8, 12].map(|o| mem::r32(emu, r + o))
}

fn set_rect(emu: &mut Emu, r: u32, v: [u32; 4]) {
    for (i, x) in v.iter().enumerate() {
        mem::w32(emu, r + 4 * i as u32, *x);
    }
}

/// AfxRepositionWindow without a DeferWindowPos handle: SetWindowPos unless the window is already there.
fn reposition_window(emu: &mut Emu, h: u32, r: [u32; 4]) -> Step {
    let parent = core(emu, "GetParent", &[h]);
    let old = kernel::heap_alloc(emu, SIZEOF_RECT, true);
    core(emu, "GetWindowRect", &[h, old]);
    core(emu, "ScreenToClient", &[parent, old]);
    core(emu, "ScreenToClient", &[parent, old + 8]);
    let same = rect(emu, old) == r;
    kernel::heap_free(emu, old);
    if same {
        return done(0);
    }
    let (w, ht) = (r[2].wrapping_sub(r[0]), r[3].wrapping_sub(r[1]));
    api(emu, "SetWindowPos", vec![h, 0, r[0], r[1], w, ht, SWP_NOACTIVATE | SWP_NOZORDER], |_, _| done(0))
}

/// CWnd::RepositionBars(nIDFirst, nIDLast, nIDLeftOver, nFlags, lpRectParam, lpRectClient, bStretch).
pub fn reposition_bars(emu: &mut Emu, this: u32, ids: [u32; 3], flags: u32, param: u32, client: u32, stretch: u32) -> Step {
    let [first, last, left_over] = ids;
    let h = hwnd_of(emu, this);
    let layout = kernel::heap_alloc(emu, SIZEOF_SIZEPARENTPARAMS, true);
    if client != 0 {
        let r = rect(emu, client);
        set_rect(emu, layout + SPP_RECT, r);
    } else {
        core(emu, "GetClientRect", &[h, layout + SPP_RECT]);
    }
    mem::w32(emu, layout + SPP_HDWP, 0);
    mem::w32(emu, layout + SPP_STRETCH, stretch);
    let mut children = Vec::new();
    let mut c = core(emu, "GetWindow", &[h, GW_CHILD]);
    while c != 0 {
        children.push(c);
        c = core(emu, "GetWindow", &[c, GW_HWNDNEXT]);
    }
    children.reverse();
    size_parent(emu, this, children, 0, [first, last, left_over], layout, (flags, param, stretch))
}

/// WM_SIZEPARENT to each control bar in the ID range; remembers the left-over pane.
fn size_parent(emu: &mut Emu, this: u32, mut left: Vec<u32>, pane: u32, ids: [u32; 3], layout: u32, f: (u32, u32, u32)) -> Step {
    let [first, last, left_over] = ids;
    let Some(c) = left.pop() else { return place_pane(emu, pane, ids, layout, f) };
    let id = core(emu, "GetDlgCtrlID", &[c]) & 0xffff;
    if id == left_over {
        return size_parent(emu, this, left, c, ids, layout, f);
    }
    if id >= first && id <= last && from_handle_permanent(emu, c) != 0 {
        return api(emu, "SendMessageW", vec![c, WM_SIZEPARENT, 0, layout], move |e, _| {
            size_parent(e, this, left, pane, ids, layout, f)
        });
    }
    size_parent(emu, this, left, pane, ids, layout, f)
}

/// The query answer, or the left-over pane moved into what the bars left.
fn place_pane(emu: &mut Emu, pane: u32, ids: [u32; 3], layout: u32, f: (u32, u32, u32)) -> Step {
    let (flags, param, stretch) = f;
    if flags == REPOS_QUERY {
        let r = if stretch != 0 {
            rect(emu, layout + SPP_RECT)
        } else {
            [0, 0, mem::r32(emu, layout + SPP_SIZE), mem::r32(emu, layout + SPP_SIZE + 4)]
        };
        set_rect(emu, param, r);
        kernel::heap_free(emu, layout);
        return done(0);
    }
    if ids[2] == 0 || pane == 0 {
        kernel::heap_free(emu, layout);
        return done(0);
    }
    let wnd = wnd_from_handle(emu, pane);
    if flags == REPOS_EXTRA {
        let [l, t, r, b] = rect(emu, layout + SPP_RECT);
        let [pl, pt, pr, pb] = rect(emu, param);
        let v = [l.wrapping_add(pl), t.wrapping_add(pt), r.wrapping_sub(pr), b.wrapping_sub(pb)];
        set_rect(emu, layout + SPP_RECT, v);
    }
    vcall(emu, wnd, VT_CALC_WINDOW_RECT, &[layout + SPP_RECT, 0], move |e, _| {
        let r = rect(e, layout + SPP_RECT);
        kernel::heap_free(e, layout);
        reposition_window(e, pane, r)
    })
}

/// ?RepositionBars@CWnd@@QAAXIIIIPAUtagRECT@@PBU2@H@Z
fn reposition_bars_native(emu: &mut Emu, a: &Args) -> Step {
    let [this, first, last, left_over] = a.r;
    let (flags, param, client, stretch) = (a.get(emu, 4), a.get(emu, 5), a.get(emu, 6), a.get(emu, 7));
    reposition_bars(emu, this, [first, last, left_over], flags, param, client, stretch)
}

const BARS: [u32; 3] = [0, 0xffff, AFX_IDW_PANE_FIRST];

/// CFrameWnd::RecalcLayout(bNotify): bars and pane inside the border; with FWS_SNAPTOBARS the frame is sized to
/// its bars.
pub fn recalc_layout(emu: &mut Emu, this: u32) -> Step {
    if mem::r32(emu, this + FRAME_IN_RECALC) != 0 {
        return done(0);
    }
    mem::w32(emu, this + FRAME_IN_RECALC, 1);
    let f = mem::r32(emu, this + FRAME_IDLE_FLAGS);
    mem::w32(emu, this + FRAME_IDLE_FLAGS, f & !(IDLE_LAYOUT | IDLE_NOTIFY));
    let h = hwnd_of(emu, this);
    let border = this + FRAME_RECT_BORDER;
    let s = if core(emu, "GetWindowLongW", &[h, GWL_STYLE]) & FWS_SNAPTOBARS != 0 {
        let r = kernel::heap_alloc(emu, SIZEOF_RECT, true);
        set_rect(emu, r, [0, 0, RECT_MAX, RECT_MAX]);
        let s = reposition_bars(emu, this, BARS, REPOS_QUERY, r, r, 0);
        seq(emu, s, move |e, _| {
            let s = reposition_bars(e, this, BARS, REPOS_EXTRA, border, r, 1);
            seq(e, s, move |e, _| {
                vcall(e, this, VT_CALC_WINDOW_RECT, &[r, 0], move |e, _| {
                    let [l, t, rt, b] = rect(e, r);
                    kernel::heap_free(e, r);
                    let swp = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER;
                    api(e, "SetWindowPos", vec![h, 0, 0, 0, rt.wrapping_sub(l), b.wrapping_sub(t), swp], |_, _| done(0))
                })
            })
        })
    } else {
        reposition_bars(emu, this, BARS, REPOS_EXTRA, border, 0, 1)
    };
    seq(emu, s, move |e, _| {
        mem::w32(e, this + FRAME_IN_RECALC, 0);
        done(0)
    })
}

/// ?RecalcLayout@CFrameWnd@@UAAXH@Z
fn recalc_layout_native(emu: &mut Emu, a: &Args) -> Step {
    recalc_layout(emu, a.r[0])
}

/// ?NegotiateBorderSpace@CFrameWnd@@UAAHIPAUtagRECT@@@Z (this, nBorderCmd, lpRectBorder)
fn negotiate_border_space(emu: &mut Emu, a: &Args) -> Step {
    let [this, cmd, r, _] = a.r;
    let border = this + FRAME_RECT_BORDER;
    match cmd {
        BORDER_GET => {
            let s = reposition_bars(emu, this, BARS, REPOS_QUERY, r, 0, 1);
            seq(emu, s, |_, _| done(1))
        }
        BORDER_SET if r == 0 => {
            if rect(emu, border) == [0; 4] {
                return done(0);
            }
            set_rect(emu, border, [0; 4]);
            done(1)
        }
        BORDER_SET => {
            let v = rect(emu, r);
            if rect(emu, border) == v {
                return done(0);
            }
            set_rect(emu, border, v);
            done(1)
        }
        _ => done(1),
    }
}

pub const FUNCS: &[(&str, &str, Native)] = &[
    (MFC, "?RepositionBars@CWnd@@QAAXIIIIPAUtagRECT@@PBU2@H@Z", reposition_bars_native),
    (MFC, "?RecalcLayout@CFrameWnd@@UAAXH@Z", recalc_layout_native),
    (MFC, "?NegotiateBorderSpace@CFrameWnd@@UAAHIPAUtagRECT@@@Z", negotiate_border_space),
];
