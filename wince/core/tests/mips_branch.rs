//! MIPS branches, jumps and delay slots; trap pages, fetch faults, breakpoints and the context.

#[path = "common/mips.rs"]
mod m;
use m::*;

#[test]
fn taken_branch_executes_delay_slot() {
    // beq taken over one instruction: the slot runs, the skipped instruction does not.
    let c = run_code(&[beq(ZERO, ZERO, 2), addiu(T0, ZERO, 1), addiu(T1, ZERO, 1), addiu(T2, ZERO, 1)]);
    assert_eq!((c.reg(T0 as usize), c.reg(T1 as usize), c.reg(T2 as usize)), (1, 0, 1));
}

#[test]
fn not_taken_branch_executes_delay_slot_and_falls_through() {
    let c = run_code(&[bne(ZERO, ZERO, 2), addiu(T0, ZERO, 1), addiu(T1, ZERO, 1), addiu(T2, ZERO, 1)]);
    assert_eq!((c.reg(T0 as usize), c.reg(T1 as usize), c.reg(T2 as usize)), (1, 1, 1));
}

#[test]
fn likely_branch_annuls_slot_only_when_not_taken() {
    let c = run_code(&[bnel(ZERO, ZERO, 2), addiu(T0, ZERO, 1), addiu(T1, ZERO, 1)]);
    assert_eq!((c.reg(T0 as usize), c.reg(T1 as usize)), (0, 1));
    let c = run_code(&[beql(ZERO, ZERO, 2), addiu(T0, ZERO, 1), addiu(T1, ZERO, 1), nop()]);
    assert_eq!((c.reg(T0 as usize), c.reg(T1 as usize)), (1, 0));
}

#[test]
fn blez_bgtz_and_regimm_branches_compare_64_bits() {
    // (branch, taken) for t0 = -1 (64-bit), t1 = 0, t2 = 0x1_0000_0000 (positive, low word 0).
    let cases = [
        (blez(T0, 2), true),
        (blez(T1, 2), true),
        (blez(T2, 2), false),
        (bgtz(T2, 2), true),
        (bgtz(T1, 2), false),
        (regimm(0x00, T0, 2), true),  // BLTZ
        (regimm(0x01, T1, 2), true),  // BGEZ
        (regimm(0x01, T0, 2), false), // BGEZ
        (regimm(0x02, T2, 2), false), // BLTZL
        (bne(T2, ZERO, 2), true),
    ];
    for (insn, taken) in cases {
        let c = run_with(&[insn, nop(), addiu(T3, ZERO, 1), nop()], |c| {
            c.set_reg(T0 as usize, 0xffff_ffff);
            set_gpr64(c, T2, 0x1_0000_0000);
        });
        assert_eq!(c.reg(T3 as usize), (!taken) as u32, "{insn:#x}");
    }
}

#[test]
fn branch_and_link_variants_link_even_when_not_taken() {
    let c = run_code(&[regimm(0x10, ZERO, 2), nop(), nop()]); // BLTZAL $0: not taken
    assert_eq!(c.reg(RA as usize), CODE + 8);
    let c = run_code(&[nop(), regimm(0x11, ZERO, 2), nop(), addiu(T0, ZERO, 1), nop()]); // BGEZAL: taken
    assert_eq!(c.reg(RA as usize), CODE + 12);
    assert_eq!(c.reg(T0 as usize), 0);
    // BLTZALL not taken: links, slot annulled.
    let c = run_code(&[regimm(0x12, ZERO, 2), addiu(T0, ZERO, 1), nop()]);
    assert_eq!((c.reg(RA as usize), c.reg(T0 as usize)), (CODE + 8, 0));
}

#[test]
fn jal_links_branch_address_plus_8_and_slot_sees_link() {
    let f = CODE + 0x100;
    let mut c = setup();
    load_at(&mut c, CODE, &[nop(), jal(f), alu(ADDU, T0, RA, ZERO), brk(END)]);
    load_at(&mut c, f, &[jr(RA), addiu(T1, ZERO, 5)]);
    c.branch_to(CODE);
    run_to_end(&mut c);
    assert_eq!(c.reg(RA as usize), CODE + 12);
    assert_eq!(c.reg(T0 as usize), CODE + 12, "delay slot sees the new $ra");
    assert_eq!(c.reg(T1 as usize), 5);
    assert_eq!(c.exit_args().0, CODE + 12);
}

#[test]
fn j_and_jalr_targets() {
    let f = CODE + 0x200;
    let mut c = setup();
    load_at(&mut c, CODE, &[j(f), nop()]);
    load_at(&mut c, f, &[jalr(T9, S0), nop(), brk(END)]);
    load_at(&mut c, CODE + 0x300, &[jr(T9), addiu(T0, ZERO, 3)]);
    c.branch_to(CODE);
    c.set_reg(S0 as usize, CODE + 0x300);
    run_to_end(&mut c);
    assert_eq!(c.reg(T9 as usize), f + 8);
    assert_eq!(c.reg(T0 as usize), 3);
}

#[test]
fn branch_counts_as_one_instruction_with_its_slot() {
    let mut c = setup();
    load_at(&mut c, CODE, &[beq(ZERO, ZERO, 3), addiu(T0, ZERO, 1), nop(), nop(), addiu(T1, ZERO, 1)]);
    assert_eq!(c.run(1), EXIT_BUDGET);
    assert_eq!(c.pc(), CODE + 16);
    assert_eq!(c.reg(T0 as usize), 1);
    assert_eq!(c.insn_count(), 1);
    assert_eq!(c.run(1), EXIT_BUDGET);
    assert_eq!(c.reg(T1 as usize), 1);
}

#[test]
fn delay_slot_fault_leaves_pc_on_branch_and_ra_unchanged() {
    let mut c = setup();
    load_at(&mut c, CODE, &[nop(), jal(CODE + 0x100), mem(LW, T0, 0, S1)]);
    c.set_reg(S1 as usize, 0x0060_0000);
    c.set_reg(RA as usize, 0x1111);
    c.set_reg(T0 as usize, 0x2222);
    assert_eq!(c.run(10), EXIT_FAULT);
    assert_eq!(c.exit_args(), (0x0060_0000, 0));
    assert_eq!(c.pc(), CODE + 4);
    assert_eq!(c.reg(RA as usize), 0x1111);
    assert_eq!(c.reg(T0 as usize), 0x2222);
    assert_eq!(c.insn_count(), 1);
    // Mapping the page and resuming re-executes the whole jump.
    map(&mut c, 0x0060_0000, 1, PTE_PRESENT);
    w32(&mut c, 0x0060_0000, 77);
    load_at(&mut c, CODE + 0x100, &[brk(END)]);
    c.branch_to(CODE + 4);
    run_to_end(&mut c);
    assert_eq!((c.reg(RA as usize), c.reg(T0 as usize)), (CODE + 12, 77));
}

#[test]
fn delay_slot_exits_report_the_slot_instruction() {
    let mut c = setup();
    load_at(&mut c, CODE, &[beq(ZERO, ZERO, 4), syscall(9)]);
    assert_eq!(c.run(10), EXIT_SWI);
    assert_eq!(c.exit_args(), (CODE + 4, 9));
    assert_eq!(c.pc(), CODE);

    let mut c = setup();
    load_at(&mut c, CODE, &[jalr(RA, T0), alu(ADD, T1, T2, T2)]);
    c.set_reg(T2 as usize, 0x4000_0000);
    c.set_reg(T0 as usize, CODE + 0x40);
    assert_eq!(c.run(10), EXIT_ARITH);
    assert_eq!(c.exit_args(), (CODE + 4, ARITH_OVERFLOW));
    assert_eq!((c.pc(), c.reg(RA as usize)), (CODE, 0));
}

#[test]
fn branch_in_delay_slot_is_undefined() {
    let mut c = setup();
    load_at(&mut c, CODE, &[beq(ZERO, ZERO, 4), j(CODE)]);
    assert_eq!(c.run(10), EXIT_UNDEF);
    assert_eq!(c.exit_args(), (CODE + 4, j(CODE)));
    assert_eq!(c.pc(), CODE);
    let mut c = setup();
    load_at(&mut c, CODE, &[jal(CODE + 0x40), jr(RA)]);
    assert_eq!(c.run(10), EXIT_UNDEF);
    assert_eq!(c.reg(RA as usize), 0);
}

#[test]
fn jump_to_trap_page_at_odd_address_exits_trap() {
    // Windows CE implicit kernel call: jalr to 0xFFFFFC02 - 4 * n (not word aligned, bit 0 clear).
    let target = 0xFFFF_FC02 - 4 * 3;
    let mut c = setup();
    load_at(&mut c, CODE, &[jalr(RA, T9), nop()]);
    c.set_reg(T9 as usize, target);
    assert_eq!(c.run(10), EXIT_TRAP);
    assert_eq!(c.exit_args(), (target, 0));
    assert_eq!(c.pc(), target);
    assert_eq!(c.reg(RA as usize), CODE + 8);
    // An API thunk on a trap page in the same 256 MiB region, called with JAL.
    let mut c = setup();
    c.set_pte(CODE + 0x8000, PTE_TRAP);
    load_at(&mut c, CODE, &[jal(CODE + 0x8040), nop()]);
    assert_eq!(c.run(10), EXIT_TRAP);
    assert_eq!((c.exit_args(), c.pc()), ((CODE + 0x8040, 0), CODE + 0x8040));
    assert_eq!(c.reg(RA as usize), CODE + 8);
}

#[test]
fn misaligned_and_unmapped_fetch() {
    let mut c = setup();
    load_at(&mut c, CODE, &[jr(T0), nop()]);
    c.set_reg(T0 as usize, CODE + 0x42);
    assert_eq!(c.run(10), EXIT_ALIGN);
    assert_eq!((c.exit_args(), c.pc()), ((CODE + 0x42, FAULT_EXEC), CODE + 0x42));
    let mut c = setup();
    load_at(&mut c, CODE, &[jr(T0), nop()]);
    c.set_reg(T0 as usize, 0x0070_0000);
    assert_eq!(c.run(10), EXIT_FAULT);
    assert_eq!((c.exit_args(), c.pc()), ((0x0070_0000, FAULT_EXEC), 0x0070_0000));
}

#[test]
fn breakpoint_stops_before_but_not_as_first_instruction() {
    let mut c = setup();
    load_at(&mut c, CODE, &[nop(), addiu(T0, ZERO, 1), addiu(T0, T0, 1), brk(END)]);
    c.set_breakpoint(CODE + 4);
    assert_eq!(c.run(100), EXIT_BREAKPOINT);
    assert_eq!((c.exit_args(), c.pc(), c.reg(T0 as usize)), ((CODE + 4, 0), CODE + 4, 0));
    run_to_end(&mut c);
    assert_eq!(c.reg(T0 as usize), 2);
    // A breakpoint on a branch target is hit after the branch.
    let mut c = setup();
    load_at(&mut c, CODE, &[beq(ZERO, ZERO, 2), nop(), nop(), brk(END)]);
    c.set_breakpoint(CODE + 12);
    assert_eq!(c.run(100), EXIT_BREAKPOINT);
    assert_eq!(c.pc(), CODE + 12);
}

#[test]
fn context_save_restore_round_trip() {
    let mut a = setup();
    for i in 1..32u32 {
        if i != 26 && i != 27 {
            set_gpr64(&mut a, i, 0x0101_0101_0000_0000 * i as u64 + i as u64);
        }
    }
    load_at(&mut a, CODE, &[mthi(T0), mtlo(T1), brk(END)]);
    run_to_end(&mut a);
    for i in 0..32 {
        a.set_fpr(i, 0xf0f0_0000_0000_0000 | i as u64);
    }
    set_fcsr(&mut a, 0x0180_0003);
    a.branch_to(0x1234_5679);
    set_fr(&mut a, true);
    let w = a.save_context();
    let mut b = setup();
    b.restore_context(&w);
    assert_eq!(b.save_context(), w);
    for i in 1..32u32 {
        if i != 26 && i != 27 {
            assert_eq!(gpr64(&b, i), gpr64(&a, i));
        }
    }
    assert_eq!((hi64(&b), lo64(&b)), (gpr64(&a, T0), gpr64(&a, T1)));
    assert_eq!(b.pc(), 0x1234_5678);
    assert_eq!(w[58], 0x1234_5679, "bit 0 of the PC word = MIPS16e");
    assert_eq!(fcsr(&b), 0x0180_0003);
    assert_eq!(w[59] & (1 << 18), 1 << 18);
    for i in 0..32 {
        assert_eq!(b.fpr(i), 0xf0f0_0000_0000_0000 | i as u64);
    }
}

#[test]
fn trap_check_precedes_alignment_check_for_any_trap_page() {
    let mut c = setup();
    load_at(&mut c, CODE, &[jr(T0), nop()]);
    c.set_reg(T0 as usize, TRAP + 6);
    assert_eq!(c.run(10), EXIT_TRAP);
    assert_eq!(c.exit_args(), (TRAP + 6, 0));
}
