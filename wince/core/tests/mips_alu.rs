//! MIPS integer arithmetic, logic, shifts, HI/LO, doubleword operations, SPECIAL2/3 and the arithmetic exits.

#[path = "common/mips.rs"]
mod m;
use m::*;

#[test]
fn addiu_lui_ori_and_sign_extension() {
    let c = run_code(&[
        addiu(T0, ZERO, -1),
        lui(T1, 0x8000),
        ori(T2, ZERO, 0xffff),
        addiu(T3, ZERO, 0x7fff),
        addiu(T3, T3, 0x7fff),
    ]);
    assert_eq!(gpr64(&c, T0), u64::MAX);
    assert_eq!(gpr64(&c, T1), 0xffff_ffff_8000_0000);
    assert_eq!(gpr64(&c, T2), 0xffff);
    assert_eq!(c.reg(T3 as usize), 0xfffe);
}

#[test]
fn addu_wraps_and_sign_extends_32_bit_results() {
    let mut code = li(T0, 0x7fff_ffff).to_vec();
    code.extend([addiu(T1, ZERO, 1), alu(ADDU, T2, T0, T1), alu(SUBU, T3, ZERO, T1)]);
    let c = run_code(&code);
    assert_eq!(gpr64(&c, T2), 0xffff_ffff_8000_0000);
    assert_eq!(gpr64(&c, T3), u64::MAX);
}

#[test]
fn writes_to_r0_are_discarded() {
    let c = run_code(&[addiu(ZERO, ZERO, 5), alu(ADDU, T0, ZERO, ZERO)]);
    assert_eq!(c.reg(0), 0);
    assert_eq!(c.reg(T0 as usize), 0);
}

#[test]
fn logic_and_compare() {
    let c = run_with(
        &[
            alu(AND, T2, T0, T1),
            alu(OR, T3, T0, T1),
            alu(XOR, A0, T0, T1),
            alu(NOR, A1, T0, T1),
            alu(SLT, A2, T0, T1),
            alu(SLTU, A3, T0, T1),
            slti(V0, T0, 0),
            sltiu(V1, T1, -1),
            andi(S0, T0, 0xf0f0),
            xori(S1, T1, 0xffff),
        ],
        |c| {
            c.set_reg(T0 as usize, 0xff00_ff00);
            c.set_reg(T1 as usize, 0x0ff0_0ff0);
        },
    );
    assert_eq!(c.reg(T2 as usize), 0x0f00_0f00);
    assert_eq!(c.reg(T3 as usize), 0xfff0_fff0);
    assert_eq!(c.reg(A0 as usize), 0xf0f0_f0f0);
    assert_eq!(gpr64(&c, A1), !0xffff_ffff_fff0_fff0u64);
    assert_eq!(c.reg(A2 as usize), 1, "T0 is negative (sign-extended)");
    assert_eq!(c.reg(A3 as usize), 0, "unsigned: T0 is huge");
    assert_eq!(c.reg(V0 as usize), 1);
    assert_eq!(c.reg(V1 as usize), 1, "SLTIU compares with the sign-extended immediate");
    assert_eq!(c.reg(S0 as usize), 0xf000);
    assert_eq!(c.reg(S1 as usize), 0x0ff0_f00f);
}

#[test]
fn shifts() {
    let c = run_with(
        &[
            sll(T1, T0, 4),
            srl(T2, T0, 4),
            sra(T3, T0, 4),
            addiu(A3, ZERO, 36),
            sllv(A0, T0, A3),
            srlv(A1, T0, A3),
            srav(A2, T0, A3),
            special(0x02, 1, T0, V0, 8), // ROTR v0, t0, 8
            sll(V1, T0, 1),
        ],
        |c| c.set_reg(T0 as usize, 0x8765_4321),
    );
    assert_eq!(c.reg(T1 as usize), 0x7654_3210);
    assert_eq!(gpr64(&c, T2), 0x0876_5432);
    assert_eq!(gpr64(&c, T3), 0xffff_ffff_f876_5432);
    assert_eq!(c.reg(A0 as usize), 0x7654_3210, "shift amount is rs & 31");
    assert_eq!(c.reg(A1 as usize), 0x0876_5432);
    assert_eq!(c.reg(A2 as usize), 0xf876_5432);
    assert_eq!(c.reg(V0 as usize), 0x2187_6543);
    assert_eq!(gpr64(&c, V1), 0x0000_0000_0eca_8642);
}

#[test]
fn add_sub_addi_overflow_exit_without_writing() {
    for (insn, a, b) in [
        (alu(ADD, T2, T0, T1), 0x7fff_ffffu32, 1u32),
        (alu(SUB, T2, T0, T1), 0x8000_0000, 1),
        (addi(T2, T0, 1), 0x7fff_ffff, 0),
    ] {
        let mut c = setup();
        load_at(&mut c, CODE, &[insn]);
        c.set_reg(T0 as usize, a);
        c.set_reg(T1 as usize, b);
        c.set_reg(T2 as usize, 0x1234);
        assert_eq!(c.run(10), EXIT_ARITH);
        assert_eq!(c.exit_args(), (CODE, ARITH_OVERFLOW));
        assert_eq!(c.pc(), CODE);
        assert_eq!(c.reg(T2 as usize), 0x1234);
    }
    // No overflow: the result is written.
    let c = run_with(&[alu(ADD, T2, T0, T1)], |c| {
        c.set_reg(T0 as usize, 0x7fff_fffe);
        c.set_reg(T1 as usize, 1);
    });
    assert_eq!(c.reg(T2 as usize), 0x7fff_ffff);
}

#[test]
fn mult_div_hi_lo() {
    let c = run_with(
        &[
            hilo_op(MULT, T0, T1),
            mflo(A0),
            mfhi(A1),
            hilo_op(MULTU, T0, T1),
            mflo(A2),
            mfhi(A3),
            hilo_op(DIV, T2, T3),
            mflo(V0),
            mfhi(V1),
            hilo_op(DIVU, T2, T3),
            mflo(S0),
            mfhi(S1),
        ],
        |c| {
            c.set_reg(T0 as usize, 0xffff_fffe); // -2
            c.set_reg(T1 as usize, 3);
            c.set_reg(T2 as usize, (-7i32) as u32);
            c.set_reg(T3 as usize, 2);
        },
    );
    assert_eq!(gpr64(&c, A0), (-6i64) as u64);
    assert_eq!(gpr64(&c, A1), u64::MAX);
    assert_eq!(c.reg(A2 as usize), 0xffff_fffa);
    assert_eq!(c.reg(A3 as usize), 2);
    assert_eq!(c.reg(V0 as usize), (-3i32) as u32);
    assert_eq!(c.reg(V1 as usize), (-1i32) as u32);
    assert_eq!(c.reg(S0 as usize), 0x7fff_fffc);
    assert_eq!(c.reg(S1 as usize), 1);
}

#[test]
fn div_by_zero_and_overflow_do_not_exit() {
    let c = run_with(&[mtlo(T2), mthi(T2), hilo_op(DIV, T0, ZERO), hilo_op(DIV, T1, T3), mflo(A0), mfhi(A1)], |c| {
        c.set_reg(T0 as usize, 5);
        c.set_reg(T1 as usize, 0x8000_0000);
        c.set_reg(T3 as usize, 0xffff_ffff);
        c.set_reg(T2 as usize, 77);
    });
    assert_eq!(c.reg(A0 as usize), 0x8000_0000);
    assert_eq!(c.reg(A1 as usize), 0);
    let c = run_with(&[mtlo(T2), mthi(T2), hilo_op(DIVU, T0, ZERO), mflo(A0), mfhi(A1)], |c| {
        c.set_reg(T0 as usize, 5);
        c.set_reg(T2 as usize, 77);
    });
    assert_eq!((c.reg(A0 as usize), c.reg(A1 as usize)), (77, 77), "HI/LO unchanged");
}

#[test]
fn doubleword_arithmetic_and_shifts() {
    let mut code = li(T0, 0x1234_5678).to_vec();
    code.extend([
        dshift(0x3c, T1, T0, 0),  // DSLL32 t1, t0, 0
        alu(DADDU, T1, T1, T0),   // t1 = 0x12345678_12345678
        dshift(0x38, T2, T1, 4),  // DSLL
        dshift(0x3a, T3, T1, 4),  // DSRL
        dshift(0x3e, A0, T1, 0),  // DSRL32
        daddiu(A1, ZERO, -1),
        dshift(0x3a, A1, A1, 1),  // DSRL: 0x7fff...
        dshift(0x3f, A2, T2, 4),  // DSRA32 of 0x23456781_23456780 by 36
        alu(DSUBU, A3, ZERO, T1), // -t1
        addiu(V0, ZERO, 8),
        special(DSLLV, V0, T1, V1, 0), // V1 = t1 << 8
    ]);
    let c = run_code(&code);
    assert_eq!(gpr64(&c, T1), 0x1234_5678_1234_5678);
    assert_eq!(gpr64(&c, T2), 0x2345_6781_2345_6780);
    assert_eq!(gpr64(&c, T3), 0x0123_4567_8123_4567);
    assert_eq!(gpr64(&c, A0), 0x1234_5678);
    assert_eq!(gpr64(&c, A1), 0x7fff_ffff_ffff_ffff);
    assert_eq!(gpr64(&c, A2), 0x0234_5678);
    assert_eq!(gpr64(&c, A3), 0x1234_5678_1234_5678u64.wrapping_neg());
    assert_eq!(gpr64(&c, V1), 0x3456_7812_3456_7800);
}

#[test]
fn dadd_overflow_and_daddi() {
    let mut c = setup();
    load_at(&mut c, CODE, &[alu(DADD, T2, T0, T1)]);
    set_gpr64(&mut c, T0, i64::MAX as u64);
    set_gpr64(&mut c, T1, 1);
    assert_eq!(c.run(10), EXIT_ARITH);
    assert_eq!(c.exit_args(), (CODE, ARITH_OVERFLOW));
    let mut c = setup();
    load_at(&mut c, CODE, &[daddi(T2, T0, -1), brk(END)]);
    set_gpr64(&mut c, T0, i64::MIN as u64);
    assert_eq!(c.run(10), EXIT_ARITH);
    let c = run_with(&[daddi(T2, T0, -1)], |c| set_gpr64(c, T0, 0x1_0000_0000));
    assert_eq!(gpr64(&c, T2), 0xffff_ffff);
}

#[test]
fn dmult_ddiv() {
    let c = run_with(&[hilo_op(DMULT, T0, T1), hilo_op(DDIVU, T2, T3), mflo(A0), mfhi(A1)], |c| {
        set_gpr64(c, T0, (-3i64) as u64);
        set_gpr64(c, T1, 0x4000_0000_0000_0000);
        set_gpr64(c, T2, 1000);
        set_gpr64(c, T3, 7);
    });
    assert_eq!(gpr64(&c, A0), 142);
    assert_eq!(gpr64(&c, A1), 6);
    let c = run_with(&[hilo_op(DMULT, T0, T1)], |c| {
        set_gpr64(c, T0, (-3i64) as u64);
        set_gpr64(c, T1, 0x4000_0000_0000_0000);
    });
    let p = (-3i128) * 0x4000_0000_0000_0000i128;
    assert_eq!(lo64(&c), p as u64);
    assert_eq!(hi64(&c), (p >> 64) as u64);
    let c = run_with(&[hilo_op(DMULTU, T0, T0), hilo_op(DDIV, T1, T2)], |c| {
        set_gpr64(c, T0, u64::MAX);
        set_gpr64(c, T1, (-100i64) as u64);
        set_gpr64(c, T2, 7);
    });
    assert_eq!(lo64(&c) as i64, -14);
    assert_eq!(hi64(&c) as i64, -2);
}

#[test]
fn movz_movn() {
    let c = run_with(&[movz(A0, T0, ZERO), movz(A1, T0, T1), movn(A2, T0, T1), movn(A3, T0, ZERO)], |c| {
        c.set_reg(T0 as usize, 11);
        c.set_reg(T1 as usize, 1);
        c.set_reg(A1 as usize, 22);
        c.set_reg(A3 as usize, 33);
    });
    assert_eq!(c.reg(A0 as usize), 11);
    assert_eq!(c.reg(A1 as usize), 22);
    assert_eq!(c.reg(A2 as usize), 11);
    assert_eq!(c.reg(A3 as usize), 33);
}

#[test]
fn special2_mul_madd_clz() {
    let c = run_with(
        &[
            special2(2, A0, T0, T1), // MUL
            mtlo(T2),
            mthi(ZERO),
            special2(0, 0, T0, T1),  // MADD: acc = 10 + (-6)
            mflo(A1),
            mfhi(A2),
            special2(4, 0, T1, T1),  // MSUB: 4 - 9
            mflo(A3),
            mfhi(V0),
            special2(0x20, V1, T3, T3), // CLZ
            special2(0x21, S0, T0, T0), // CLO
            mtlo(T0),
            mthi(ZERO),
            special2(1, 0, T0, T1), // MADDU: 0x00000000_fffffffe + 0xfffffffe * 3
            mflo(S1),
            mfhi(S2),
        ],
        |c| {
            c.set_reg(T0 as usize, (-2i32) as u32);
            c.set_reg(T1 as usize, 3);
            c.set_reg(T2 as usize, 10);
            c.set_reg(T3 as usize, 0x0000_8000);
        },
    );
    assert_eq!(c.reg(A0 as usize), (-6i32) as u32);
    assert_eq!((c.reg(A1 as usize), c.reg(A2 as usize)), (4, 0));
    assert_eq!((c.reg(A3 as usize), c.reg(V0 as usize)), ((-5i32) as u32, 0xffff_ffff));
    assert_eq!(c.reg(V1 as usize), 16);
    assert_eq!(c.reg(S0 as usize), 31);
    let r = 0xffff_fffeu64 + 0xffff_fffeu64 * 3;
    assert_eq!((c.reg(S1 as usize), c.reg(S2 as usize)), (r as u32, (r >> 32) as u32));
}

#[test]
fn special3_ext_ins_seb_seh_wsbh() {
    let c = run_with(
        &[
            ext(A0, T0, 4, 8),
            ins(A1, T0, 8, 12),
            bshfl(0x10, A2, T0),
            bshfl(0x18, A3, T0),
            bshfl(0x02, V0, T0),
        ],
        |c| {
            c.set_reg(T0 as usize, 0x1234_8681);
            c.set_reg(A1 as usize, 0xffff_ffff);
        },
    );
    assert_eq!(c.reg(A0 as usize), 0x68);
    assert_eq!(c.reg(A1 as usize), 0xfff6_81ff);
    assert_eq!(gpr64(&c, A2), (-127i64) as u64);
    assert_eq!(gpr64(&c, A3), 0xffff_ffff_ffff_8681);
    assert_eq!(c.reg(V0 as usize), 0x3412_8186);
}

#[test]
fn traps_fire_only_when_the_condition_holds() {
    // (instruction, fires) with t0 = 5, t1 = 5, t2 = -1.
    let cases = [
        (trap_r(0x34, T0, T1), true),  // TEQ
        (trap_r(0x36, T0, T1), false), // TNE
        (trap_r(0x30, T2, T0), false), // TGE (signed)
        (trap_r(0x31, T2, T0), true),  // TGEU
        (trap_r(0x32, T2, T0), true),  // TLT
        (trap_r(0x33, T2, T0), false), // TLTU
        (regimm(0x0c, T0, 5), true),   // TEQI
        (regimm(0x0e, T0, 5), false),  // TNEI
        (regimm(0x08, T2, 0), false),  // TGEI
        (regimm(0x0b, T0, -1), true),  // TLTIU against 0xffff...ffff
    ];
    for (insn, fires) in cases {
        let mut c = setup();
        load_at(&mut c, CODE, &[insn, brk(END)]);
        c.set_reg(T0 as usize, 5);
        c.set_reg(T1 as usize, 5);
        c.set_reg(T2 as usize, 0xffff_ffff);
        let r = c.run(10);
        if fires {
            assert_eq!((r, c.exit_args(), c.pc()), (EXIT_ARITH, (CODE, ARITH_TRAP), CODE), "{insn:#x}");
        } else {
            assert_eq!((r, c.exit_args()), (EXIT_BKPT, (CODE + 4, END)), "{insn:#x}");
        }
    }
}

#[test]
fn syscall_break_and_undefined() {
    let mut c = setup();
    load_at(&mut c, CODE, &[nop(), syscall(0x12345)]);
    assert_eq!(c.run(10), EXIT_SWI);
    assert_eq!(c.exit_args(), (CODE + 4, 0x12345));
    assert_eq!(c.pc(), CODE + 4);
    assert_eq!(c.insn_count(), 1);

    let mut c = setup();
    load_at(&mut c, CODE, &[brk(0xabcde)]);
    assert_eq!(c.run(10), EXIT_BKPT);
    assert_eq!(c.exit_args(), (CODE, 0xabcde));

    for insn in [cop0(0x00, T0, 12), cop0(0x10, 0, 0) | 0x18, mem(CACHE, 0, 0, T0), 0x7c03_e83b /* RDHWR */] {
        let mut c = setup();
        load_at(&mut c, CODE, &[insn]);
        assert_eq!(c.run(10), EXIT_UNDEF, "{insn:#x}");
        assert_eq!(c.exit_args(), (CODE, insn));
    }
    // PREF, SYNC and SYNCI are no-ops.
    run_code(&[mem(PREF, 0, 0, T0), special(0x0f, 0, 0, 0, 0), regimm(0x1f, T0, 0)]);
}

#[test]
fn reg_set_reg_and_hi_lo_indices() {
    let mut c = setup();
    c.set_reg(MIPS_HI, 0x8000_0001);
    c.set_reg(MIPS_LO, 7);
    c.set_reg(0, 99);
    assert_eq!((c.reg(MIPS_HI), c.reg(MIPS_LO), c.reg(0)), (0x8000_0001, 7, 0));
    assert_eq!(hi64(&c), 0xffff_ffff_8000_0001);
    assert_eq!(c.reg(40), 0);
}
