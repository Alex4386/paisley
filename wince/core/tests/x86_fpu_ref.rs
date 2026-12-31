//! x87 instructions (all escape opcodes, memory and register forms, random stack depths including empty and full
//! stacks, all rounding modes) against reference results recorded on a host x86 CPU (see common/x87_ref_data.rs).

#[path = "common/x86.rs"]
mod x86h;
#[path = "common/x87_ref_data.rs"]
mod x87_ref_data;

use x86h::*;
use x87_ref_data::X87_VECTORS;

/// Context words of the x87 control word, status word, tag word and the first register (see x86/mod.rs CTX_*).
const CTX_FCW: usize = 12;
const CTX_FSW: usize = 13;
const CTX_FTW: usize = 14;
const CTX_FPR: usize = 18;
const TAG_EMPTY: u32 = 3;

fn same(mine: f64, want: f64, approx: bool) -> bool {
    if want.is_nan() {
        mine.is_nan()
    } else if approx {
        (mine - want).abs() <= 1e-12 * want.abs().max(1.0)
    } else {
        mine.to_bits() == want.to_bits()
    }
}

#[test]
fn reference_vectors() {
    assert!(X87_VECTORS.len() > 200);
    let mut bad = Vec::new();
    for (k, v) in X87_VECTORS.iter().enumerate() {
        let &(code, mem, stack, cw, fl, sw, empty, st, omem, ofl, oax, swmask, approx) = v;
        let mut c = setup();
        let mut bytes = code.to_vec();
        bytes.push(0xCC); // int3
        load(&mut c, &bytes);
        wbytes(&mut c, DATA, &mem.to_le_bytes());
        let mut w = c.save_context();
        w[CTX_FCW] = cw as u32;
        c.restore_context(&w);
        for &x in stack.iter().rev() {
            c.fpu_push(f64::from_bits(x));
        }
        c.set_reg(ESI, DATA);
        c.set_reg(EAX, 0);
        c.set_reg(EFLAGS, fl);
        let exit = c.run(10);
        let mut why = Vec::new();
        if exit != EXIT_BKPT {
            why.push(format!("exit {exit} {:x?}", c.exit_args()));
        }
        let w = c.save_context();
        if (w[CTX_FSW] ^ sw as u32) & swmask as u32 != 0 {
            why.push(format!("status {:#x} want {sw:#x} (mask {swmask:#x})", w[CTX_FSW]));
        }
        let top = ((w[CTX_FSW] >> 11) & 7) as usize;
        let mut want_vals = st.iter();
        for i in 0..8 {
            let p = (top + i) & 7;
            let mine_empty = (w[CTX_FTW] >> (2 * p)) & 3 == TAG_EMPTY;
            let want_empty = empty & (1 << i) != 0;
            if mine_empty != want_empty {
                why.push(format!("ST({i}) empty: {mine_empty}, want {want_empty}"));
                break;
            }
            if want_empty {
                continue;
            }
            let mine = f64::from_bits(w[CTX_FPR + 2 * p] as u64 | (w[CTX_FPR + 2 * p + 1] as u64) << 32);
            let want = f64::from_bits(*want_vals.next().unwrap());
            if !same(mine, want, approx) {
                why.push(format!("ST({i}) = {mine:e}, want {want:e}"));
            }
        }
        let got_mem = u128::from_le_bytes(rbytes(&mut c, DATA, 16).try_into().unwrap());
        if got_mem != omem {
            why.push(format!("memory {got_mem:#x}, want {omem:#x}"));
        }
        if (c.reg(EFLAGS) ^ ofl) & ARITH != 0 {
            why.push(format!("EFLAGS {:#x}, want {ofl:#x}", c.reg(EFLAGS)));
        }
        if (c.reg(EAX) ^ oax as u32) & swmask as u32 != 0 {
            why.push(format!("AX {:#x}, want {oax:#x}", c.reg(EAX)));
        }
        if !why.is_empty() {
            bad.push(format!("#{k} {code:02x?} depth {}: {}", stack.len(), why.join("; ")));
        }
    }
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}
