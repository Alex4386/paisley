//! x87 FPU: arithmetic encodings (including the reversed SUB/DIV forms), comparisons through FNSTSW AX + SAHF and
//! FCOMI, rounding control in conversions, m80 round trips, unmasked exceptions, FNSTENV/FNSAVE/FRSTOR layouts,
//! integer and BCD conversions, transcendental sanity, stack faults and the host fpu_push/fpu_pop API.

#[path = "common/x86.rs"]
mod x86h;
use x86h::*;

fn wf(c: &mut Core, a: u32, v: f64) {
    w64(c, a, v.to_bits());
}

/// Status word (with TOP) from the saved context.
fn fsw(c: &Core) -> u32 {
    c.save_context()[13]
}

const IE: u32 = 1;
const ZE: u32 = 4;
const SFLT: u32 = 0x40;
const ES: u32 = 0x80;
const C0: u32 = 0x100;
const C1: u32 = 0x200;
const C3: u32 = 0x4000;
const B: u32 = 0x8000;

#[test]
fn arithmetic_forms() {
    #[rustfmt::skip]
    let code = [
        0xdd, 0x05, 0x00, 0x00, 0x02, 0x00, // fld qword ptr [0x20000]     (10)
        0xdd, 0x05, 0x08, 0x00, 0x02, 0x00, // fld qword ptr [0x20008]     (4)
        0xde, 0xc1, // faddp st(1), st
        0xdd, 0x1d, 0x00, 0x01, 0x02, 0x00, // fstp qword ptr [0x20100]
        0xdd, 0x05, 0x00, 0x00, 0x02, 0x00, // fld qword ptr [0x20000]
        0xdc, 0x25, 0x08, 0x00, 0x02, 0x00, // fsub qword ptr [0x20008]
        0xdd, 0x1d, 0x08, 0x01, 0x02, 0x00, // fstp qword ptr [0x20108]
        0xdd, 0x05, 0x00, 0x00, 0x02, 0x00, // fld qword ptr [0x20000]
        0xdc, 0x2d, 0x08, 0x00, 0x02, 0x00, // fsubr qword ptr [0x20008]
        0xdd, 0x1d, 0x10, 0x01, 0x02, 0x00, // fstp qword ptr [0x20110]
        0xdd, 0x05, 0x00, 0x00, 0x02, 0x00, // fld qword ptr [0x20000]
        0xdd, 0x05, 0x08, 0x00, 0x02, 0x00, // fld qword ptr [0x20008]
        0xde, 0xe9, // fsubp st(1), st        ST(1) = ST(1) - ST(0)
        0xdd, 0x1d, 0x18, 0x01, 0x02, 0x00, // fstp qword ptr [0x20118]
        0xdd, 0x05, 0x00, 0x00, 0x02, 0x00, // fld qword ptr [0x20000]
        0xdd, 0x05, 0x08, 0x00, 0x02, 0x00, // fld qword ptr [0x20008]
        0xde, 0xe1, // fsubrp st(1), st       ST(1) = ST(0) - ST(1)
        0xdd, 0x1d, 0x20, 0x01, 0x02, 0x00, // fstp qword ptr [0x20120]
        0xdd, 0x05, 0x00, 0x00, 0x02, 0x00, // fld qword ptr [0x20000]
        0xdd, 0x05, 0x08, 0x00, 0x02, 0x00, // fld qword ptr [0x20008]
        0xde, 0xf9, // fdivp st(1), st        ST(1) = ST(1) / ST(0)
        0xdd, 0x1d, 0x28, 0x01, 0x02, 0x00, // fstp qword ptr [0x20128]
        0xdd, 0x05, 0x00, 0x00, 0x02, 0x00, // fld qword ptr [0x20000]
        0xda, 0x35, 0x10, 0x00, 0x02, 0x00, // fidiv dword ptr [0x20010]
        0xdd, 0x1d, 0x30, 0x01, 0x02, 0x00, // fstp qword ptr [0x20130]
        0xdf, 0x05, 0x14, 0x00, 0x02, 0x00, // fild word ptr [0x20014]
        0xd8, 0x0d, 0x18, 0x00, 0x02, 0x00, // fmul dword ptr [0x20018]
        0xdd, 0x1d, 0x38, 0x01, 0x02, 0x00, // fstp qword ptr [0x20138]
        0xcc, // int3
    ];
    let mut c = run_with(&code, |c| {
        wf(c, DATA, 10.0);
        wf(c, DATA + 8, 4.0);
        w32(c, DATA + 0x10, 3);
        w16(c, DATA + 0x14, -7i16 as u16);
        w32(c, DATA + 0x18, 2.5f32.to_bits());
    });
    let want = [14.0, 6.0, -6.0, 6.0, -6.0, 2.5, 10.0 / 3.0, -17.5];
    for (i, w) in want.iter().enumerate() {
        assert_eq!(rf64(&mut c, DATA + 0x100 + 8 * i as u32), *w, "result {i}");
    }
    assert_eq!(fsw(&c), 0, "stack empty, no exceptions");
}

fn compare_case(a: f64, b: f64) -> (Core, [u32; 4]) {
    #[rustfmt::skip]
    let code = [
        0xdd, 0x05, 0x00, 0x00, 0x02, 0x00, // fld qword ptr [0x20000]
        0xdc, 0x1d, 0x08, 0x00, 0x02, 0x00, // fcomp qword ptr [0x20008]
        0xdf, 0xe0, // fnstsw ax
        0x9e, // sahf
        0x0f, 0x97, 0xc3, // seta bl
        0x0f, 0x92, 0xc7, // setb bh
        0x0f, 0x94, 0xc1, // sete cl
        0x0f, 0x9a, 0xc5, // setp ch
        0xcc, // int3
    ];
    let c = run_with(&code, |c| {
        wf(c, DATA, a);
        wf(c, DATA + 8, b);
    });
    let (bx, cx) = (c.reg(EBX), c.reg(ECX));
    (c, [bx & 0xFF, bx >> 8, cx & 0xFF, cx >> 8])
}

#[test]
fn fcom_fnstsw_sahf() {
    // [above, below, equal, parity(unordered)]
    assert_eq!(compare_case(2.0, 1.0).1, [1, 0, 0, 0]);
    assert_eq!(compare_case(1.0, 2.0).1, [0, 1, 0, 0]);
    assert_eq!(compare_case(2.0, 2.0).1, [0, 0, 1, 0]);
    assert_eq!(compare_case(-0.0, 0.0).1, [0, 0, 1, 0]);
    let (c, r) = compare_case(f64::NAN, 1.0);
    assert_eq!(r, [0, 1, 1, 1]);
    assert_eq!(fsw(&c) & IE, IE, "FCOM with a NaN is invalid (masked)");
    assert_eq!(c.reg(EAX) & (C0 | C3 | 0x400), C0 | C3 | 0x400);
}

#[test]
fn fcomi_and_fucomip() {
    #[rustfmt::skip]
    let code = [
        0xdd, 0x05, 0x08, 0x00, 0x02, 0x00, // fld qword ptr [0x20008]
        0xdd, 0x05, 0x00, 0x00, 0x02, 0x00, // fld qword ptr [0x20000]
        0xdb, 0xf1, // fcomi st, st(1)
        0x0f, 0x97, 0xc3, // seta bl
        0x0f, 0x92, 0xc7, // setb bh
        0x0f, 0x94, 0xc1, // sete cl
        0x0f, 0x9a, 0xc5, // setp ch
        0xdf, 0xe9, // fucomip st, st(1)
        0xdd, 0xd8, // fstp st(0)
        0xcc, // int3
    ];
    for (a, b, want, ie) in [
        (3.0, -1.0, [1, 0, 0, 0], 0),
        (-1.0, 3.0, [0, 1, 0, 0], 0),
        (5.5, 5.5, [0, 0, 1, 0], 0),
        (f64::NAN, 5.5, [0, 1, 1, 1], IE),
    ] {
        let c = run_with(&code, |c| {
            wf(c, DATA, a);
            wf(c, DATA + 8, b);
        });
        let (bx, cx) = (c.reg(EBX), c.reg(ECX));
        assert_eq!([bx & 0xFF, bx >> 8, cx & 0xFF, cx >> 8], want, "{a} vs {b}");
        assert_eq!(fsw(&c), ie, "stack empty again; IE only from FCOMI's NaN");
        assert_eq!(flags(&c) & (OF | SF | AF), 0);
    }
}

#[test]
fn conversions_follow_the_rounding_control() {
    #[rustfmt::skip]
    let code = [
        0xd9, 0x2d, 0x20, 0x00, 0x02, 0x00, // fldcw word ptr [0x20020]
        0xdd, 0x05, 0x00, 0x00, 0x02, 0x00, // fld qword ptr [0x20000]
        0xdb, 0x1d, 0x00, 0x01, 0x02, 0x00, // fistp dword ptr [0x20100]
        0xdd, 0x05, 0x08, 0x00, 0x02, 0x00, // fld qword ptr [0x20008]
        0xdb, 0x1d, 0x04, 0x01, 0x02, 0x00, // fistp dword ptr [0x20104]
        0xdd, 0x05, 0x00, 0x00, 0x02, 0x00, // fld qword ptr [0x20000]
        0xd9, 0xfc, // frndint
        0xdd, 0x1d, 0x08, 0x01, 0x02, 0x00, // fstp qword ptr [0x20108]
        0xdd, 0x05, 0x08, 0x00, 0x02, 0x00, // fld qword ptr [0x20008]
        0xdb, 0x0d, 0x10, 0x01, 0x02, 0x00, // fisttp dword ptr [0x20110]
        0xcc, // int3
    ];
    // (control word, x, y, round(x), round(y))
    for (cw, x, y, rx, ry) in [
        (0x037F, 2.5, -1.7, 2, -2),
        (0x037F, 3.5, -2.5, 4, -2),
        (0x077F, 2.5, -1.7, 2, -2),
        (0x0B7F, 2.5, -1.7, 3, -1),
        (0x0F7F, 2.5, -1.7, 2, -1),
        (0x0F7F, -3.9, 3.9, -3, 3),
    ] {
        let mut c = run_with(&code, |c| {
            wf(c, DATA, x);
            wf(c, DATA + 8, y);
            w16(c, DATA + 0x20, cw);
        });
        assert_eq!(r32(&mut c, DATA + 0x100) as i32, rx, "cw {cw:#x} x {x}");
        assert_eq!(r32(&mut c, DATA + 0x104) as i32, ry, "cw {cw:#x} y {y}");
        assert_eq!(rf64(&mut c, DATA + 0x108), rx as f64, "frndint cw {cw:#x}");
        assert_eq!(r32(&mut c, DATA + 0x110) as i32, y.trunc() as i32, "fisttp truncates");
    }
}

#[test]
fn m80_round_trips() {
    #[rustfmt::skip]
    let code = [
        0xdb, 0x2d, 0x00, 0x00, 0x02, 0x00, // fld tbyte ptr [0x20000]
        0xdb, 0x3d, 0x00, 0x01, 0x02, 0x00, // fstp tbyte ptr [0x20100]
        0xdd, 0x05, 0x10, 0x00, 0x02, 0x00, // fld qword ptr [0x20010]
        0xdb, 0x3d, 0x10, 0x01, 0x02, 0x00, // fstp tbyte ptr [0x20110]
        0xdb, 0x2d, 0x10, 0x01, 0x02, 0x00, // fld tbyte ptr [0x20110]
        0xdd, 0x1d, 0x20, 0x01, 0x02, 0x00, // fstp qword ptr [0x20120]
        0xcc, // int3
    ];
    // The extended-precision pi rounds to the double pi.
    let pi80 = [0x35, 0xc2, 0x68, 0x21, 0xa2, 0xda, 0x0f, 0xc9, 0x00, 0x40];
    let values = [1.0, -2.5, 0.1, 1e300, -1e-300, 5e-324, 0.0, -0.0, f64::INFINITY, f64::MAX, f64::MIN_POSITIVE];
    for v in values {
        let mut c = run_with(&code, |c| {
            wbytes(c, DATA, &pi80);
            wf(c, DATA + 0x10, v);
        });
        assert_eq!(rbytes(&mut c, DATA + 0x100, 10), [0x00, 0xc0, 0x68, 0x21, 0xa2, 0xda, 0x0f, 0xc9, 0x00, 0x40]);
        assert_eq!(r64(&mut c, DATA + 0x120), v.to_bits(), "{v:e}");
        if v == 1.0 {
            assert_eq!(rbytes(&mut c, DATA + 0x110, 10), [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f]);
        }
        if v == -2.5 {
            assert_eq!(rbytes(&mut c, DATA + 0x110, 10), [0, 0, 0, 0, 0, 0, 0, 0xa0, 0x00, 0xc0]);
        }
    }
    let mut c = run_with(&code, |c| wf(c, DATA + 0x10, f64::NAN));
    assert!(rf64(&mut c, DATA + 0x120).is_nan());
}

#[test]
fn unmasked_exception_exits_before_the_result() {
    #[rustfmt::skip]
    let code = [
        0xd9, 0x2d, 0x20, 0x00, 0x02, 0x00, // fldcw word ptr [0x20020]
        0xd9, 0xe8, // fld1
        0xd9, 0xee, // fldz
        0xde, 0xf9, // fdivp st(1), st       1 / 0
        0xdd, 0x1d, 0x00, 0x01, 0x02, 0x00, // fstp qword ptr [0x20100]
        0xcc, // int3
    ];
    // Zero-divide unmasked (control word 0x037B).
    let mut c = setup();
    load(&mut c, &code);
    w16(&mut c, DATA + 0x20, 0x037B);
    assert_eq!(c.run(100), EXIT_ARITH);
    assert_eq!(c.exit_args(), (CODE + 0xa, ARITH_FLOAT));
    assert_eq!(c.reg(EIP), CODE + 0xa);
    assert_eq!(fsw(&c), (6 << 11) | ZE | ES | B, "TOP unchanged (two values), ZE, ES, B");
    // Both operands are still on the stack.
    assert_eq!(c.fpu_pop(), 0.0);
    assert_eq!(c.fpu_pop(), 1.0);

    // Masked: infinity and the ZE flag.
    let mut c = run_with(&code, |c| w16(c, DATA + 0x20, 0x037F));
    assert_eq!(rf64(&mut c, DATA + 0x100), f64::INFINITY);
    assert_eq!(fsw(&c), ZE);
}

#[test]
fn fnstenv_fnsave_frstor_layout() {
    #[rustfmt::skip]
    let code = [
        0xd9, 0x2d, 0x20, 0x00, 0x02, 0x00, // 0x00: fldcw word ptr [0x20020]
        0xd9, 0xe8, // 0x06: fld1
        0xd9, 0xeb, // 0x08: fldpi
        0xd8, 0xc1, // 0x0a: fadd st, st(1)
        0xd9, 0x35, 0x00, 0x01, 0x02, 0x00, // 0x0c: fnstenv [0x20100]
        0xd9, 0x3d, 0x00, 0x02, 0x02, 0x00, // 0x12: fnstcw word ptr [0x20200]
        0xdd, 0x35, 0x00, 0x03, 0x02, 0x00, // 0x18: fnsave [0x20300]
        0xd9, 0x3d, 0x02, 0x02, 0x02, 0x00, // 0x1e: fnstcw word ptr [0x20202]
        0xdd, 0x3d, 0x04, 0x02, 0x02, 0x00, // 0x24: fnstsw word ptr [0x20204]
        0xdd, 0x25, 0x00, 0x03, 0x02, 0x00, // 0x2a: frstor [0x20300]
        0xdd, 0x1d, 0x08, 0x02, 0x02, 0x00, // 0x30: fstp qword ptr [0x20208]
        0xdd, 0x1d, 0x10, 0x02, 0x02, 0x00, // 0x36: fstp qword ptr [0x20210]
        0xcc, // 0x3c: int3
    ];
    let mut c = run_with(&code, |c| w16(c, DATA + 0x20, 0x0270)); // all exceptions unmasked, double precision
    let env: Vec<u32> = (0..7).map(|i| r32(&mut c, DATA + 0x100 + 4 * i)).collect();
    assert_eq!(env[0] & 0xFFFF, 0x0270, "control word");
    assert_eq!(env[1] & 0xFFFF, 6 << 11, "status word with TOP = 6");
    assert_eq!(env[2] & 0xFFFF, 0x0FFF, "tag word: R6 and R7 valid");
    assert_eq!(env[3], CODE + 0xa, "last instruction: the FADD");
    assert_eq!(env[4] >> 16, 0x0C1, "its opcode: D8 C1 -> 0x0C1");
    assert_eq!(r16(&mut c, DATA + 0x200), 0x027F, "FNSTENV masked all exceptions");
    // FNSAVE stored the masked control word, then initialised the FPU.
    assert_eq!(r16(&mut c, DATA + 0x300), 0x027F);
    assert_eq!(r16(&mut c, DATA + 0x202), 0x037F);
    assert_eq!(r16(&mut c, DATA + 0x204), 0);
    let pi1 = std::f64::consts::PI + 1.0;
    let st0 = rbytes(&mut c, DATA + 0x300 + 28, 10);
    let mant = u64::from_le_bytes(st0[..8].try_into().unwrap());
    assert_eq!(u16::from_le_bytes([st0[8], st0[9]]), 0x4001, "pi + 1 = 1.03 * 4");
    assert_eq!(mant, (1 << 63) | ((pi1.to_bits() & ((1 << 52) - 1)) << 11));
    assert_eq!(rbytes(&mut c, DATA + 0x300 + 38, 10), [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f], "ST(1) = 1.0");
    // FRSTOR brought everything back.
    assert_eq!(rf64(&mut c, DATA + 0x208), pi1);
    assert_eq!(rf64(&mut c, DATA + 0x210), 1.0);
    assert_eq!(c.save_context()[12], 0x027F);
}

#[test]
fn integer_and_bcd_conversions() {
    #[rustfmt::skip]
    let code = [
        0xdf, 0x2d, 0x00, 0x00, 0x02, 0x00, // fild qword ptr [0x20000]
        0xdf, 0x3d, 0x00, 0x01, 0x02, 0x00, // fistp qword ptr [0x20100]
        0xdb, 0x05, 0x08, 0x00, 0x02, 0x00, // fild dword ptr [0x20008]
        0xd9, 0xe0, // fchs
        0xdf, 0x1d, 0x08, 0x01, 0x02, 0x00, // fistp word ptr [0x20108]
        0xdf, 0x25, 0x10, 0x00, 0x02, 0x00, // fbld tbyte ptr [0x20010]
        0xdf, 0x35, 0x10, 0x01, 0x02, 0x00, // fbstp tbyte ptr [0x20110]
        0xdd, 0x05, 0x20, 0x00, 0x02, 0x00, // fld qword ptr [0x20020]
        0xdf, 0x15, 0x20, 0x01, 0x02, 0x00, // fist word ptr [0x20120]
        0xdd, 0xd8, // fstp st(0)
        0xcc, // int3
    ];
    let bcd = [0x21, 0x43, 0x65, 0x87, 0x09, 0, 0, 0, 0, 0x80]; // -987654321
    let mut c = run_with(&code, |c| {
        w64(c, DATA, (1u64 << 53) - 1);
        w32(c, DATA + 8, 1234);
        wbytes(c, DATA + 0x10, &bcd);
        wf(c, DATA + 0x20, 40000.0);
    });
    assert_eq!(r64(&mut c, DATA + 0x100), (1 << 53) - 1);
    assert_eq!(r16(&mut c, DATA + 0x108), -1234i16 as u16);
    assert_eq!(rbytes(&mut c, DATA + 0x110, 10), bcd);
    assert_eq!(r16(&mut c, DATA + 0x120), 0x8000, "out of range: integer indefinite");
    assert_eq!(fsw(&c), IE, "masked invalid operation, stack empty");
}

#[test]
fn transcendentals_and_constants() {
    #[rustfmt::skip]
    let code = [
        0xdd, 0x05, 0x00, 0x00, 0x02, 0x00, // fld qword ptr [0x20000]  (pi/6)
        0xd9, 0xfe, // fsin
        0xdd, 0x1d, 0x00, 0x01, 0x02, 0x00, // fstp qword ptr [0x20100]
        0xdd, 0x05, 0x00, 0x00, 0x02, 0x00, // fld qword ptr [0x20000]
        0xd9, 0xfb, // fsincos
        0xdd, 0x1d, 0x08, 0x01, 0x02, 0x00, // fstp qword ptr [0x20108]  (cos)
        0xdd, 0x1d, 0x10, 0x01, 0x02, 0x00, // fstp qword ptr [0x20110]  (sin)
        0xdd, 0x05, 0x00, 0x00, 0x02, 0x00, // fld qword ptr [0x20000]
        0xd9, 0xf2, // fptan
        0xdd, 0x1d, 0x18, 0x01, 0x02, 0x00, // fstp qword ptr [0x20118]  (1.0)
        0xdd, 0x1d, 0x20, 0x01, 0x02, 0x00, // fstp qword ptr [0x20120]  (tan)
        0xd9, 0xe8, // fld1
        0xd9, 0xe8, // fld1
        0xd9, 0xf3, // fpatan
        0xdd, 0x1d, 0x28, 0x01, 0x02, 0x00, // fstp qword ptr [0x20128]
        0xdd, 0x05, 0x08, 0x00, 0x02, 0x00, // fld qword ptr [0x20008]  (0.5)
        0xd9, 0xf0, // f2xm1
        0xdd, 0x1d, 0x30, 0x01, 0x02, 0x00, // fstp qword ptr [0x20130]
        0xdd, 0x05, 0x10, 0x00, 0x02, 0x00, // fld qword ptr [0x20010]  (3)
        0xdd, 0x05, 0x18, 0x00, 0x02, 0x00, // fld qword ptr [0x20018]  (8)
        0xd9, 0xf1, // fyl2x                  3 * log2(8)
        0xdd, 0x1d, 0x38, 0x01, 0x02, 0x00, // fstp qword ptr [0x20138]
        0xdd, 0x05, 0x10, 0x00, 0x02, 0x00, // fld qword ptr [0x20010]  (3)
        0xdd, 0x05, 0x20, 0x00, 0x02, 0x00, // fld qword ptr [0x20020]  (12)
        0xd9, 0xfd, // fscale                 12 * 2^3
        0xdd, 0x1d, 0x40, 0x01, 0x02, 0x00, // fstp qword ptr [0x20140]
        0xdd, 0xd8, // fstp st(0)
        0xdd, 0x05, 0x20, 0x00, 0x02, 0x00, // fld qword ptr [0x20020]  (12)
        0xd9, 0xf4, // fxtract
        0xdd, 0x1d, 0x48, 0x01, 0x02, 0x00, // fstp qword ptr [0x20148]  (significand)
        0xdd, 0x1d, 0x50, 0x01, 0x02, 0x00, // fstp qword ptr [0x20150]  (exponent)
        0xdd, 0x05, 0x10, 0x00, 0x02, 0x00, // fld qword ptr [0x20010]  (3)
        0xdd, 0x05, 0x28, 0x00, 0x02, 0x00, // fld qword ptr [0x20028]  (17.5)
        0xd9, 0xf8, // fprem
        0xdf, 0xe0, // fnstsw ax
        0xdd, 0x1d, 0x58, 0x01, 0x02, 0x00, // fstp qword ptr [0x20158]
        0xdd, 0xd8, // fstp st(0)
        0xdd, 0x05, 0x10, 0x00, 0x02, 0x00, // fld qword ptr [0x20010]
        0xd9, 0xfa, // fsqrt
        0xdd, 0x1d, 0x60, 0x01, 0x02, 0x00, // fstp qword ptr [0x20160]
        0xd9, 0xea, // fldl2e
        0xdd, 0x1d, 0x68, 0x01, 0x02, 0x00, // fstp qword ptr [0x20168]
        0xd9, 0xe9, // fldl2t
        0xdd, 0x1d, 0x70, 0x01, 0x02, 0x00, // fstp qword ptr [0x20170]
        0xd9, 0xec, // fldlg2
        0xdd, 0x1d, 0x78, 0x01, 0x02, 0x00, // fstp qword ptr [0x20178]
        0xd9, 0xed, // fldln2
        0xdd, 0x1d, 0x80, 0x01, 0x02, 0x00, // fstp qword ptr [0x20180]
        0xcc, // int3
    ];
    use std::f64::consts::*;
    let mut c = run_with(&code, |c| {
        wf(c, DATA, PI / 6.0);
        wf(c, DATA + 8, 0.5);
        wf(c, DATA + 0x10, 3.0);
        wf(c, DATA + 0x18, 8.0);
        wf(c, DATA + 0x20, 12.0);
        wf(c, DATA + 0x28, 17.5);
    });
    let mut at = |off: u32| rf64(&mut c, DATA + 0x100 + off);
    let close = |a: f64, b: f64| (a - b).abs() < 1e-15;
    assert!(close(at(0x00), 0.5), "fsin");
    assert!(close(at(0x08), 3f64.sqrt() / 2.0), "fsincos cos");
    assert!(close(at(0x10), 0.5), "fsincos sin");
    assert_eq!(at(0x18), 1.0, "fptan pushes 1.0");
    assert!(close(at(0x20), 1.0 / 3f64.sqrt()), "fptan");
    assert!(close(at(0x28), FRAC_PI_4), "fpatan");
    assert!(close(at(0x30), SQRT_2 - 1.0), "f2xm1");
    assert_eq!(at(0x38), 9.0, "fyl2x");
    assert_eq!(at(0x40), 96.0, "fscale");
    assert_eq!((at(0x48), at(0x50)), (1.5, 3.0), "fxtract");
    assert_eq!(at(0x58), 2.5, "fprem");
    assert_eq!(at(0x60), 3f64.sqrt(), "fsqrt");
    assert_eq!([at(0x68), at(0x70), at(0x78), at(0x80)], [LOG2_E, LOG2_10, LOG10_2, LN_2]);
    // FPREM: 17.5 = 5 * 3 + 2.5, quotient 0b101 -> C0 = Q2 = 1, C3 = Q1 = 0, C1 = Q0 = 1; C2 = 0 (complete).
    assert_eq!(c.reg(EAX) & 0xFFFF, (6 << 11) | C0 | C1);
    // Later instructions clear C1; C0 (undefined for them) keeps its value.
    assert_eq!(fsw(&c), C0);
}

#[test]
fn stack_overflow_and_underflow() {
    #[rustfmt::skip]
    let code = [
        0xd9, 0xe8, 0xd9, 0xe8, 0xd9, 0xe8, 0xd9, 0xe8, // fld1 x4
        0xd9, 0xe8, 0xd9, 0xe8, 0xd9, 0xe8, 0xd9, 0xe8, // fld1 x4
        0xd9, 0xe8, // fld1 (overflow)
        0xdf, 0xe0, // fnstsw ax
        0x66, 0x89, 0xc3, // mov bx, ax
        0xdd, 0x1d, 0x00, 0x01, 0x02, 0x00, // fstp qword ptr [0x20100]
        0xdb, 0xe3, // fninit
        0xd8, 0xc1, // fadd st, st(1)    (underflow)
        0xdf, 0xe0, // fnstsw ax
        0xdd, 0x1d, 0x08, 0x01, 0x02, 0x00, // fstp qword ptr [0x20108]
        0xdd, 0x3d, 0x10, 0x01, 0x02, 0x00, // fnstsw word ptr [0x20110]
        0xdb, 0xe2, // fnclex
        0xdd, 0x3d, 0x12, 0x01, 0x02, 0x00, // fnstsw word ptr [0x20112]
        0xcc, // int3
    ];
    let mut c = run(&code);
    assert_eq!(c.reg(EBX) & 0xFFFF, (7 << 11) | C1 | SFLT | IE);
    assert_eq!(r64(&mut c, DATA + 0x100), 0xFFF8_0000_0000_0000, "QNaN indefinite");
    assert_eq!(c.reg(EAX) & 0xFFFF, SFLT | IE, "underflow: C1 = 0");
    assert_eq!(r64(&mut c, DATA + 0x108), 0xFFF8_0000_0000_0000);
    assert_eq!(r16(&mut c, DATA + 0x110) as u32, (1 << 11) | SFLT | IE);
    assert_eq!(r16(&mut c, DATA + 0x112) as u32, 1 << 11);
}

#[test]
fn host_push_and_pop() {
    // The HLE returns a double in ST(0); guest code adds 1 and stores it; then pushes a result for the host.
    #[rustfmt::skip]
    let code = [
        0xd9, 0xe8, // fld1
        0xde, 0xc1, // faddp st(1), st
        0xdd, 0x1d, 0x00, 0x00, 0x02, 0x00, // fstp qword ptr [0x20000]
        0xdd, 0x05, 0x08, 0x00, 0x02, 0x00, // fld qword ptr [0x20008]
        0xcc, // int3
    ];
    let mut c = setup();
    load(&mut c, &code);
    wf(&mut c, DATA + 8, -0.125);
    c.fpu_push(2.5);
    assert_eq!(c.run(100), EXIT_BKPT);
    assert_eq!(rf64(&mut c, DATA), 3.5);
    assert_eq!(c.fpu_pop(), -0.125);
    assert_eq!(fsw(&c), 0);
    // Popping an empty stack gives the default NaN and records the underflow.
    assert!(c.fpu_pop().is_nan());
    assert_eq!(fsw(&c) & (IE | SFLT), IE | SFLT);
    // Other architectures ignore the FPU API.
    let mut arm = Core::new();
    arm.fpu_push(1.0);
    assert_eq!(arm.fpu_pop(), 0.0);
}
