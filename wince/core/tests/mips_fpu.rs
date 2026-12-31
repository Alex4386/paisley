//! MIPS CP1: register files under FR = 0 / FR = 1, arithmetic, rounding modes, exceptions, compares and branches,
//! conversions, conditional moves and COP1X.

#[path = "common/mips.rs"]
mod m;
use m::*;

const FLAG_SHIFT: u32 = 2;
const CAUSE_SHIFT: u32 = 12;
const ENABLE_SHIFT: u32 = 7;
const I: u32 = 1;
const O: u32 = 4;
const Z: u32 = 8;
const V: u32 = 16;

/// A double in register i: FR = 0 uses the even/odd pair (low word in the even register).
fn set_d(c: &mut Core, fr: bool, i: usize, v: f64) {
    let b = v.to_bits();
    if fr {
        c.set_fpr(i, b);
    } else {
        c.set_fpr(i, b & 0xffff_ffff);
        c.set_fpr(i + 1, b >> 32);
    }
}
fn get_d(c: &Core, fr: bool, i: usize) -> f64 {
    if fr { f64::from_bits(c.fpr(i)) } else { f64::from_bits((c.fpr(i) & 0xffff_ffff) | (c.fpr(i + 1) << 32)) }
}
fn set_s(c: &mut Core, i: usize, v: f32) {
    c.set_fpr(i, v.to_bits() as u64);
}
fn get_s(c: &Core, i: usize) -> f32 {
    f32::from_bits(c.fpr(i) as u32)
}

fn run_fp(code: &[u32], fr: bool, prep: impl FnOnce(&mut Core)) -> Core {
    run_with(code, |c| {
        set_fr(c, fr);
        prep(c);
    })
}

#[test]
fn double_arithmetic_fr0_uses_register_pairs() {
    let c = run_fp(
        &[fop(FMT_D, F_ADD, 4, 0, 2), fop(FMT_D, F_MUL, 6, 0, 2), fop(FMT_D, F_DIV, 8, 2, 0), fop(FMT_D, F_SUB, 10, 0, 2)],
        false,
        |c| {
            set_d(c, false, 0, 1.5);
            set_d(c, false, 2, -4.25);
        },
    );
    assert_eq!(get_d(&c, false, 4), -2.75);
    assert_eq!(get_d(&c, false, 6), -6.375);
    assert_eq!(get_d(&c, false, 8), -4.25 / 1.5);
    assert_eq!(get_d(&c, false, 10), 5.75);
    assert_eq!(c.fpr(4) & 0xffff_ffff, (-2.75f64).to_bits() & 0xffff_ffff, "low word in the even register");
    assert_eq!(fcsr(&c) & (I << FLAG_SHIFT), I << FLAG_SHIFT, "the division was inexact");
}

#[test]
fn double_arithmetic_fr1_uses_odd_registers() {
    let c = run_fp(&[fop(FMT_D, F_ADD, 5, 1, 3), fop(FMT_D, F_SQRT, 7, 3, 0)], true, |c| {
        set_d(c, true, 1, 2.0);
        set_d(c, true, 3, 16.0);
        c.set_fpr(2, 0x5555);
    });
    assert_eq!(get_d(&c, true, 5), 18.0);
    assert_eq!(get_d(&c, true, 7), 4.0);
    assert_eq!(c.fpr(2), 0x5555, "untouched");
    assert_eq!(fcsr(&c), 0, "exact results raise nothing");
}

#[test]
fn single_arithmetic_and_moves() {
    let c = run_fp(
        &[
            fop(FMT_S, F_ADD, 2, 0, 1),
            fop(FMT_S, F_MUL, 3, 0, 1),
            fop(FMT_S, F_ABS, 4, 1, 0),
            fop(FMT_S, F_NEG, 5, 0, 0),
            fop(FMT_S, F_MOV, 6, 1, 0),
            fop(FMT_S, F_RECIP, 7, 8, 0),
            fop(FMT_S, F_RSQRT, 9, 10, 0),
            mfc1(T0, 1),
            addiu(T1, ZERO, 0x40),
            sll(T1, T1, 24),
            mtc1(T1, 11),
        ],
        false,
        |c| {
            set_s(c, 0, 2.5);
            set_s(c, 1, -0.5);
            set_s(c, 8, 4.0);
            set_s(c, 10, 16.0);
        },
    );
    assert_eq!(get_s(&c, 2), 2.0);
    assert_eq!(get_s(&c, 3), -1.25);
    assert_eq!(get_s(&c, 4), 0.5);
    assert_eq!(get_s(&c, 5), -2.5);
    assert_eq!(get_s(&c, 6), -0.5);
    assert_eq!(get_s(&c, 7), 0.25);
    assert_eq!(get_s(&c, 9), 0.25);
    assert_eq!(gpr64(&c, T0), (-0.5f32).to_bits() as i32 as i64 as u64, "MFC1 sign-extends");
    assert_eq!(get_s(&c, 11), 2.0);
}

#[test]
fn rounding_modes() {
    // 1/3 and -1/3 in single precision under RN, RZ, RP, RM.
    let want: [(u32, u32); 4] =
        [(0x3eaa_aaab, 0xbeaa_aaab), (0x3eaa_aaaa, 0xbeaa_aaaa), (0x3eaa_aaab, 0xbeaa_aaaa), (0x3eaa_aaaa, 0xbeaa_aaab)];
    for (rm, (pos, neg)) in want.into_iter().enumerate() {
        let c = run_fp(&[fop(FMT_S, F_DIV, 2, 0, 1), fop(FMT_S, F_DIV, 3, 4, 1)], false, |c| {
            set_fcsr(c, rm as u32);
            set_s(c, 0, 1.0);
            set_s(c, 1, 3.0);
            set_s(c, 4, -1.0);
        });
        assert_eq!((c.fpr(2) as u32, c.fpr(3) as u32), (pos, neg), "rm {rm}");
    }
    // Doubles: 0.1 + 0.2 rounds up to nearest; RZ gives the value below.
    let c = run_fp(&[fop(FMT_D, F_ADD, 4, 0, 2)], false, |c| {
        set_fcsr(c, 1);
        set_d(c, false, 0, 0.1);
        set_d(c, false, 2, 0.2);
    });
    assert_eq!(get_d(&c, false, 4), (0.1f64 + 0.2).next_down());
    // Overflow under RZ gives the largest finite value.
    let c = run_fp(&[fop(FMT_S, F_MUL, 2, 0, 0)], false, |c| {
        set_fcsr(c, 1);
        set_s(c, 0, f32::MAX);
    });
    assert_eq!(get_s(&c, 2), f32::MAX);
    assert_eq!((fcsr(&c) >> CAUSE_SHIFT) & 0x3f, O | I);
}

#[test]
fn division_by_zero_and_invalid_set_flags_with_defaults() {
    let c = run_fp(&[fop(FMT_D, F_DIV, 4, 0, 2), fop(FMT_D, F_DIV, 6, 2, 2), fop(FMT_S, F_SQRT, 8, 9, 0)], false, |c| {
        set_d(c, false, 0, -3.0);
        set_d(c, false, 2, 0.0);
        set_s(c, 9, -1.0);
    });
    assert_eq!(get_d(&c, false, 4), f64::NEG_INFINITY);
    assert_eq!(get_d(&c, false, 6).to_bits(), 0x7ff7_ffff_ffff_ffff, "MIPS default quiet NaN");
    assert_eq!(c.fpr(8) as u32, 0x7fbf_ffff);
    assert_eq!((fcsr(&c) >> FLAG_SHIFT) & 0x1f, Z | V);
    assert_eq!((fcsr(&c) >> CAUSE_SHIFT) & 0x3f, V, "Cause holds the last operation only");
}

#[test]
fn quiet_nan_operands_propagate() {
    let qnan = 0x7f80_0001u32; // MIPS legacy: quiet bit (22) clear
    let c = run_fp(&[fop(FMT_S, F_ADD, 2, 0, 1)], false, |c| {
        c.set_fpr(0, qnan as u64);
        set_s(c, 1, 1.0);
    });
    assert_eq!(c.fpr(2) as u32, qnan);
    assert_eq!(fcsr(&c), 0);
    let c = run_fp(&[fop(FMT_S, F_ADD, 2, 0, 1)], false, |c| {
        c.set_fpr(0, 0x7fc0_0000); // signaling in the MIPS encoding
        set_s(c, 1, 1.0);
    });
    assert_eq!(c.fpr(2) as u32, 0x7fbf_ffff);
    assert_eq!((fcsr(&c) >> CAUSE_SHIFT) & 0x3f, V);
}

#[test]
fn enabled_exception_exits_without_writing() {
    let mut c = setup();
    load_at(&mut c, CODE, &[nop(), fop(FMT_D, F_DIV, 4, 0, 2), brk(END)]);
    set_d(&mut c, false, 0, 1.0);
    set_d(&mut c, false, 2, 0.0);
    c.set_fpr(4, 0x1234);
    set_fcsr(&mut c, Z << ENABLE_SHIFT);
    assert_eq!(c.run(10), EXIT_ARITH);
    assert_eq!(c.exit_args(), (CODE + 4, ARITH_FLOAT));
    assert_eq!(c.pc(), CODE + 4);
    assert_eq!(c.fpr(4), 0x1234);
    assert_eq!(fcsr(&c), (Z << ENABLE_SHIFT) | (Z << CAUSE_SHIFT), "Cause set, Flags not");
}

#[test]
fn compare_and_branch_on_condition_codes() {
    // c.lt.d f0, f2 -> cc 0; c.eq.s f4, f5 -> cc 3; bc1t (cc 0) taken; bc1f cc 3 not taken.
    let c = run_fp(
        &[
            c_cond(FMT_D, C_LT, 0, 2, 0),
            c_cond(FMT_S, C_EQ, 4, 5, 3),
            bc1(true, false, 0, 2),
            addiu(T0, ZERO, 1), // delay slot
            addiu(T1, ZERO, 1), // skipped
            bc1(false, false, 3, 2),
            addiu(T2, ZERO, 1), // delay slot
            addiu(T3, ZERO, 1), // fall through
            bc1(false, true, 0, 2),
            addiu(A0, ZERO, 1), // annulled: likely, not taken
            nop(),
        ],
        false,
        |c| {
            set_d(c, false, 0, -1.0);
            set_d(c, false, 2, 1.0);
            set_s(c, 4, 7.0);
            set_s(c, 5, 7.0);
        },
    );
    assert_eq!(
        (c.reg(T0 as usize), c.reg(T1 as usize), c.reg(T2 as usize), c.reg(T3 as usize), c.reg(A0 as usize)),
        (1, 0, 1, 1, 0)
    );
    assert_eq!(fcsr(&c), (1 << 23) | (1 << 27));
}

#[test]
fn unordered_compares() {
    let c = run_fp(
        &[c_cond(FMT_S, C_UN, 0, 1, 1), c_cond(FMT_S, C_ULT, 0, 1, 2), c_cond(FMT_S, C_OLT, 0, 1, 4)],
        false,
        |c| {
            c.set_fpr(0, 0x7f80_0001);
            set_s(c, 1, 1.0);
        },
    );
    assert_eq!(fcsr(&c) & 0xfe80_0000, (1 << 25) | (1 << 26));
    assert_eq!(fcsr(&c) & (V << FLAG_SHIFT), 0, "quiet compares do not signal");
    // C.LT (signaling) on a NaN raises Invalid.
    let c = run_fp(&[c_cond(FMT_S, C_LT, 0, 1, 0)], false, |c| c.set_fpr(0, 0x7f80_0001));
    assert_eq!((fcsr(&c) >> CAUSE_SHIFT) & 0x3f, V);
}

#[test]
fn conversions() {
    let c = run_fp(
        &[
            fop(FMT_D, F_CVT_W, 4, 0, 0),   // 2.5 -> 2 (ties to even)
            fop(FMT_D, F_ROUND_W, 5, 2, 0), // 3.5 -> 4
            fop(FMT_D, F_TRUNC_W, 6, 8, 0), // -2.7 -> -2
            fop(FMT_D, F_CEIL_W, 7, 8, 0),  // -2.7 -> -2
            fop(FMT_D, F_FLOOR_W, 17, 8, 0), // -2.7 -> -3
            fop(FMT_S, F_CVT_D, 10, 12, 0), // 0.1f -> exact double
            fop(FMT_D, F_CVT_S, 13, 8, 0),
            fop(FMT_W, F_CVT_D, 14, 16, 0), // -7 -> -7.0
            fop(FMT_D, F_CVT_L, 18, 20, 0), // -2^40 - 0.5 -> nearest even
            fop(FMT_L, F_CVT_S, 22, 18, 0),
            fop(FMT_D, F_TRUNC_L, 24, 26, 0),
        ],
        false,
        |c| {
            set_d(c, false, 0, 2.5);
            set_d(c, false, 2, 3.5);
            set_d(c, false, 8, -2.7);
            set_s(c, 12, 0.1);
            c.set_fpr(16, (-7i32) as u32 as u64);
            set_d(c, false, 20, -1099511627776.5);
            set_d(c, false, 26, 1e300);
        },
    );
    let w = |i: usize| c.fpr(i) as u32 as i32;
    assert_eq!((w(4), w(5), w(6), w(7), w(17)), (2, 4, -2, -2, -3));
    assert_eq!(get_d(&c, false, 10), 0.1f32 as f64);
    assert_eq!(get_s(&c, 13), -2.7f32);
    assert_eq!(get_d(&c, false, 14), -7.0);
    let l = (c.fpr(18) & 0xffff_ffff) | (c.fpr(19) << 32);
    assert_eq!(l as i64, -1099511627776);
    assert_eq!(get_s(&c, 22), -1099511627776.0);
    let inv = (c.fpr(24) & 0xffff_ffff) | (c.fpr(25) << 32);
    assert_eq!(inv, 0x7fff_ffff_ffff_ffff, "out of range: default result");
    assert_eq!((fcsr(&c) >> CAUSE_SHIFT) & 0x3f, V);
    assert_eq!((fcsr(&c) >> FLAG_SHIFT) & 0x1f, V | I);
}

#[test]
fn nan_to_word_is_invalid() {
    let c = run_fp(&[fop(FMT_S, F_CVT_W, 1, 0, 0)], false, |c| c.set_fpr(0, 0x7fbf_ffff));
    assert_eq!(c.fpr(1) as u32, 0x7fff_ffff);
}

#[test]
fn conditional_moves() {
    let c = run_fp(
        &[
            c_cond(FMT_S, C_EQ, 0, 0, 2), // cc 2 = true
            movcf_fmt(FMT_S, true, 3, 1, 2),
            movcf_fmt(FMT_S, false, 4, 1, 2),
            fop(FMT_D, F_MOVZ, 6, 8, ZERO),
            fop(FMT_D, F_MOVN, 10, 8, ZERO),
            movci(true, T0, T1, 2),
            movci(false, T2, T1, 2),
        ],
        false,
        |c| {
            set_s(c, 0, 1.0);
            set_s(c, 1, 9.0);
            set_d(c, false, 8, 3.25);
            c.set_reg(T1 as usize, 5);
        },
    );
    assert_eq!((get_s(&c, 3), c.fpr(4)), (9.0, 0));
    assert_eq!((get_d(&c, false, 6), get_d(&c, false, 10)), (3.25, 0.0));
    assert_eq!((c.reg(T0 as usize), c.reg(T2 as usize)), (5, 0));
}

#[test]
fn control_registers() {
    let mut code = li(T0, 0x0100_0f83).to_vec();
    code.extend([ctc1(T0, 31), cfc1(T1, 31), cfc1(T2, 0), cfc1(T3, 25), cfc1(A0, 28), addiu(A1, ZERO, 0xfe), ctc1(A1, 25)]);
    let c = run_code(&code);
    assert_eq!(c.reg(T1 as usize), 0x0100_0f83);
    assert_eq!(c.reg(T2 as usize) & 0x0033_0000, 0x0033_0000, "FIR: S, D, W, L");
    assert_eq!(c.reg(T3 as usize), 0);
    assert_eq!(c.reg(A0 as usize), 0x0f83 | 4, "FENR: enables, FS, RM");
    assert_eq!(fcsr(&c), 0xff00_0f83);
    // Reserved bits 22..18 are not writable.
    let c = run_code(&[addiu(T0, ZERO, -1), ctc1(T0, 31), cfc1(T1, 31)]);
    assert_eq!(c.reg(T1 as usize), 0xff83_ffff);
}

#[test]
fn madd_family_and_indexed_access() {
    let c = run_with(
        &[
            madd_fmt(4, 1, 6, 0, 2, 4),  // madd.d f6 = f2 * f4 + f0
            madd_fmt(7, 0, 8, 9, 10, 11), // nmsub.s f8 = -(f10 * f11 - f9)
            lxc1(1, 12, T0, S0),          // ldxc1 f12, t0(s0)
            sxc1(8, 10, T1, S0),          // swxc1 f10, t1(s0)
        ],
        |c| {
            set_d(c, false, 0, 1.0);
            set_d(c, false, 2, 3.0);
            set_d(c, false, 4, 0.5);
            set_s(c, 9, 10.0);
            set_s(c, 10, 2.0);
            set_s(c, 11, 3.0);
            c.set_reg(S0 as usize, DATA);
            c.set_reg(T0 as usize, 8);
            c.set_reg(T1 as usize, 0x20);
            w64(c, DATA + 8, 6.5f64.to_bits());
        },
    );
    assert_eq!(get_d(&c, false, 6), 2.5);
    assert_eq!(get_s(&c, 8), 4.0);
    assert_eq!(get_d(&c, false, 12), 6.5);
    let mut c = c;
    assert_eq!(r32(&mut c, DATA + 0x20), 2.0f32.to_bits());
}

#[test]
fn loads_stores_and_64_bit_moves_fr0_fr1() {
    for fr in [false, true] {
        let mut c = run_fp(
            &[
                mem(LDC1, 2, 0, S0),
                mem(LWC1, 5, 8, S0),
                mem(SDC1, 2, 16, S0),
                mem(SWC1, 5, 24, S0),
                dmfc1(T0, 2),
                dmtc1(T0, 6),
                mfc1(T1, 3),
            ],
            fr,
            |c| {
                c.set_reg(S0 as usize, DATA);
                w64(c, DATA, 0x1122_3344_5566_7788);
                w32(c, DATA + 8, 0x3f80_0000);
            },
        );
        assert_eq!(r64(&mut c, DATA + 16), 0x1122_3344_5566_7788);
        assert_eq!(r32(&mut c, DATA + 24), 0x3f80_0000);
        assert_eq!(gpr64(&c, T0), 0x1122_3344_5566_7788);
        assert_eq!(get_d(&c, fr, 6).to_bits(), 0x1122_3344_5566_7788);
        if fr {
            assert_eq!(c.fpr(2), 0x1122_3344_5566_7788);
            assert_eq!(c.reg(T1 as usize), 0, "FR = 1: f3 is its own register");
        } else {
            assert_eq!((c.fpr(2), c.fpr(3)), (0x5566_7788, 0x1122_3344));
            assert_eq!(c.reg(T1 as usize), 0x1122_3344, "FR = 0: f3 is the high word of the pair");
        }
    }
}

#[test]
fn bc1_in_delay_slot_and_cop1_undefined() {
    let mut c = setup();
    load_at(&mut c, CODE, &[beq(ZERO, ZERO, 2), bc1(true, false, 0, 1)]);
    assert_eq!(c.run(10), EXIT_UNDEF);
    assert_eq!(c.pc(), CODE);
    let mut c = setup();
    let bad = fop(FMT_S, F_CVT_S, 0, 0, 0);
    load_at(&mut c, CODE, &[bad]);
    assert_eq!(c.run(10), EXIT_UNDEF);
    assert_eq!(c.exit_args(), (CODE, bad));
}
