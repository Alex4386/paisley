//! MIPS loads and stores: sizes and extension, unaligned pairs, alignment and page faults, LL/SC.

#[path = "common/mips.rs"]
mod m;
use m::*;

fn with_data(code: &[u32], prep: impl FnOnce(&mut Core)) -> Core {
    run_with(code, |c| {
        c.set_reg(S0 as usize, DATA);
        prep(c);
    })
}

#[test]
fn loads_extend_correctly() {
    let c = with_data(
        &[
            mem(LB, T0, 0, S0),
            mem(LBU, T1, 0, S0),
            mem(LH, T2, 2, S0),
            mem(LHU, T3, 2, S0),
            mem(LW, A0, 4, S0),
            mem(LWU, A1, 4, S0),
            mem(LD, A2, 8, S0),
            mem(LW, A3, -4, S1),
        ],
        |c| {
            w32(c, DATA, 0x8001_0080);
            w32(c, DATA + 4, 0x8765_4321);
            w64(c, DATA + 8, 0x0123_4567_89ab_cdef);
            c.set_reg(S1 as usize, DATA + 8);
        },
    );
    assert_eq!(gpr64(&c, T0), (-128i64) as u64);
    assert_eq!(gpr64(&c, T1), 0x80);
    assert_eq!(gpr64(&c, T2), 0xffff_ffff_ffff_8001);
    assert_eq!(gpr64(&c, T3), 0x8001);
    assert_eq!(gpr64(&c, A0), 0xffff_ffff_8765_4321);
    assert_eq!(gpr64(&c, A1), 0x8765_4321);
    assert_eq!(gpr64(&c, A2), 0x0123_4567_89ab_cdef);
    assert_eq!(c.reg(A3 as usize), 0x8765_4321);
}

#[test]
fn stores_of_every_size() {
    let mut c = with_data(
        &[mem(SB, T0, 0, S0), mem(SH, T0, 2, S0), mem(SW, T0, 4, S0), mem(SD, T1, 8, S0)],
        |c| {
            c.set_reg(T0 as usize, 0xa1b2_c3d4);
            set_gpr64(c, T1, 0x1122_3344_5566_7788);
        },
    );
    assert_eq!(r32(&mut c, DATA), 0xc3d4_00d4);
    assert_eq!(r32(&mut c, DATA + 4), 0xa1b2_c3d4);
    assert_eq!(r64(&mut c, DATA + 8), 0x1122_3344_5566_7788);
}

#[test]
fn lwl_lwr_unaligned_load_every_offset() {
    for off in 0..4u32 {
        let c = with_data(&[mem(LWL, T0, off as i32 + 3, S0), mem(LWR, T0, off as i32, S0)], |c| {
            for i in 0..8 {
                w8(c, DATA + i, 0x10 + i as u8);
            }
            set_gpr64(c, T0, 0xdead_beef_dead_beef);
        });
        let want = u32::from_le_bytes([0x10 + off as u8, 0x11 + off as u8, 0x12 + off as u8, 0x13 + off as u8]);
        assert_eq!(gpr64(&c, T0), want as i32 as i64 as u64, "offset {off}");
    }
}

#[test]
fn lwl_lwr_merge_single() {
    // LWR at byte 1 keeps the top byte of the old value; LWL at byte 1 keeps the low two bytes.
    let c = with_data(&[mem(LWR, T0, 1, S0), mem(LWL, T1, 1, S0)], |c| {
        w32(c, DATA, 0x4433_2211);
        c.set_reg(T0 as usize, 0xaabb_ccdd);
        c.set_reg(T1 as usize, 0xaabb_ccdd);
    });
    assert_eq!(c.reg(T0 as usize), 0xaa44_3322);
    assert_eq!(c.reg(T1 as usize), 0x2211_ccdd);
}

#[test]
fn swl_swr_unaligned_store_every_offset() {
    for off in 0..4u32 {
        let mut c = with_data(&[mem(SWL, T0, off as i32 + 3, S0), mem(SWR, T0, off as i32, S0)], |c| {
            w64(c, DATA, 0xffff_ffff_ffff_ffff);
            c.set_reg(T0 as usize, 0x4433_2211);
        });
        let mut want = [0xffu8; 8];
        want[off as usize..off as usize + 4].copy_from_slice(&[0x11, 0x22, 0x33, 0x44]);
        assert_eq!(r64(&mut c, DATA), u64::from_le_bytes(want), "offset {off}");
    }
}

#[test]
fn ldl_ldr_sdl_sdr_unaligned_doublewords() {
    for off in 0..8u32 {
        let mut c = with_data(
            &[
                mem(LDL, T0, off as i32 + 7, S0),
                mem(LDR, T0, off as i32, S0),
                mem(SDL, T0, off as i32 + 7, S1),
                mem(SDR, T0, off as i32, S1),
            ],
            |c| {
                for i in 0..16 {
                    w8(c, DATA + i, 0x10 + i as u8);
                }
                c.set_reg(S1 as usize, DATA + 0x100);
            },
        );
        let want = u64::from_le_bytes(core::array::from_fn(|i| 0x10 + off as u8 + i as u8));
        assert_eq!(gpr64(&c, T0), want, "offset {off}");
        assert_eq!(r64(&mut c, DATA + 0x100 + off), want);
        if off > 0 {
            assert_eq!(r8(&mut c, DATA + 0x100), 0, "bytes before the target stay");
        }
    }
}

#[test]
fn misaligned_accesses_exit_align_before_translation() {
    let cases = [
        (mem(LW, T0, 2, S0), DATA + 2, 0),
        (mem(LH, T0, 1, S0), DATA + 1, 0),
        (mem(LD, T0, 4, S0), DATA + 4, 0),
        (mem(SW, T0, 1, S0), DATA + 1, FAULT_WRITE),
        (mem(SH, T0, 3, S0), DATA + 3, FAULT_WRITE),
        (mem(SD, T0, 4, S0), DATA + 4, FAULT_WRITE),
        (mem(LWC1, 0, 2, S0), DATA + 2, 0),
        (mem(SDC1, 0, 4, S0), DATA + 4, FAULT_WRITE),
        (mem(SC, T0, 2, S0), DATA + 2, FAULT_WRITE),
        // An unmapped but misaligned address reports the alignment error.
        (mem(LW, T0, 2, S1), 0x10_0002, 0),
    ];
    for (insn, addr, flags) in cases {
        let mut c = setup();
        load_at(&mut c, CODE, &[insn]);
        c.set_reg(S0 as usize, DATA);
        c.set_reg(S1 as usize, 0x10_0000);
        c.set_reg(T0 as usize, 0x55);
        assert_eq!(c.run(10), EXIT_ALIGN, "{insn:#x}");
        assert_eq!(c.exit_args(), (addr, flags));
        assert_eq!(c.pc(), CODE);
        assert_eq!(c.reg(T0 as usize), 0x55);
    }
}

#[test]
fn page_faults() {
    let cases = [
        (mem(LW, T0, 0, S1), 0x0050_0000, 0),
        (mem(SW, T0, 0, S1), 0x0050_0000, FAULT_WRITE),
        (mem(SW, T0, 0, S2), RO, FAULT_WRITE),
        (mem(SWL, T0, 1, S2), RO + 1, FAULT_WRITE),
        (mem(LWR, T0, 3, S1), 0x0050_0003, 0),
    ];
    for (insn, addr, flags) in cases {
        let mut c = setup();
        load_at(&mut c, CODE, &[insn]);
        c.set_reg(S1 as usize, 0x0050_0000);
        c.set_reg(S2 as usize, RO);
        c.set_reg(T0 as usize, 0x55);
        assert_eq!(c.run(10), EXIT_FAULT, "{insn:#x}");
        assert_eq!(c.exit_args(), (addr, flags));
        assert_eq!(c.pc(), CODE);
        assert_eq!(c.reg(T0 as usize), 0x55);
    }
    // Reading the read-only page works.
    let c = run_with(&[mem(LW, T0, 0, S2)], |c| c.set_reg(S2 as usize, RO));
    assert_eq!(c.reg(T0 as usize), 0);
}

#[test]
fn ll_sc_pairs() {
    let mut c = with_data(
        &[
            mem(LL, T0, 0, S0),
            addiu(T1, T0, 1),
            mem(SC, T1, 0, S0), // succeeds: t1 = 1
            addiu(T2, ZERO, 9),
            mem(SC, T2, 0, S0), // no LL since: fails, t2 = 0
        ],
        |c| w32(c, DATA, 41),
    );
    assert_eq!(r32(&mut c, DATA), 42);
    assert_eq!(c.reg(T1 as usize), 1);
    assert_eq!(c.reg(T2 as usize), 0);

    let mut c = with_data(&[mem(LLD, T0, 8, S0), daddiu(T0, T0, 1), mem(SCD, T0, 8, S0)], |c| {
        w64(c, DATA + 8, 0xffff_ffff);
    });
    assert_eq!(r64(&mut c, DATA + 8), 0x1_0000_0000);
    assert_eq!(c.reg(T0 as usize), 1);
}

#[test]
fn restore_context_clears_llbit() {
    let mut c = setup();
    load_at(&mut c, CODE, &[mem(LL, T0, 0, S0), mem(SC, T1, 0, S0), brk(END)]);
    c.set_reg(S0 as usize, DATA);
    c.set_reg(T1 as usize, 7);
    assert_eq!(c.run(1), EXIT_BUDGET);
    let ctx = c.save_context();
    c.restore_context(&ctx);
    run_to_end(&mut c);
    assert_eq!(c.reg(T1 as usize), 0);
    assert_eq!(r32(&mut c, DATA), 0);
}

#[test]
fn ll_sc_across_run_boundary_succeeds() {
    let mut c = setup();
    load_at(&mut c, CODE, &[mem(LL, T0, 0, S0), mem(SC, T1, 0, S0), brk(END)]);
    c.set_reg(S0 as usize, DATA);
    c.set_reg(T1 as usize, 7);
    assert_eq!(c.run(1), EXIT_BUDGET);
    run_to_end(&mut c);
    assert_eq!(c.reg(T1 as usize), 1);
    assert_eq!(r32(&mut c, DATA), 7);
}

#[test]
fn accessed_and_dirty_bits() {
    let mut c = with_data(&[mem(SW, ZERO, 0, S0)], |_| {});
    let pte = c.pte(DATA);
    assert_eq!(pte & (PTE_ACCESSED | PTE_DIRTY), PTE_ACCESSED | PTE_DIRTY);
    let _ = r32(&mut c, DATA);
}
