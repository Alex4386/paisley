//! x86 run-loop exits: trap pages (CALL [IAT], implicit kernel calls), fetch faults, INT n / INT3 / INTO / UD2 and
//! other unsupported instructions, breakpoints, the budget, and save/restore of the whole context.

#[path = "common/x86.rs"]
mod x86h;
use x86h::*;

#[test]
fn call_through_iat_into_a_trap_page() {
    let mut c = setup();
    w32(&mut c, DATA, TRAP + 0x10);
    load(&mut c, &[0xff, 0x15, 0x00, 0x00, 0x02, 0x00, 0xcc]); // call dword ptr [0x20000]; int3
    assert_eq!(c.run(100), EXIT_TRAP);
    assert_eq!(c.exit_args(), (TRAP + 0x10, 0));
    assert_eq!(c.reg(EIP), TRAP + 0x10);
    assert_eq!(c.reg(ESP), STACK_TOP - 4);
    assert_eq!(r32(&mut c, STACK_TOP - 4), CODE + 6, "return address pushed");
    assert_eq!(c.insn_count(), 1, "the CALL completed");
    // Running again without moving EIP traps again at once.
    assert_eq!(c.run(100), EXIT_TRAP);
    assert_eq!(c.insn_count(), 1);
    // The host "returns" (pops the return address) and execution continues.
    c.set_reg(ESP, STACK_TOP);
    c.branch_to(CODE + 6);
    assert_eq!(c.run(100), EXIT_BKPT);
    assert_eq!(c.exit_args(), (CODE + 6, 3));
}

#[test]
fn implicit_kernel_call_and_jumps_into_trap_pages() {
    let mut c = setup();
    c.set_pte(0xFFFF_F000, PTE_TRAP);
    // mov eax, 0xFFFFFDFC; call eax
    load(&mut c, &[0xb8, 0xfc, 0xfd, 0xff, 0xff, 0xff, 0xd0]);
    assert_eq!(c.run(100), EXIT_TRAP);
    assert_eq!(c.exit_args(), (0xFFFF_FDFC, 0));
    assert_eq!(r32(&mut c, STACK_TOP - 4), CODE + 7);
    // jmp eax into the trap page.
    let mut c = setup();
    load(&mut c, &[0xb8, 0x00, 0x00, 0x00, 0xf0, 0xff, 0xe0]); // mov eax, TRAP; jmp eax
    assert_eq!(c.run(100), EXIT_TRAP);
    assert_eq!((c.exit_args(), c.reg(EIP), c.reg(ESP)), ((TRAP, 0), TRAP, STACK_TOP));
}

#[test]
fn fetch_from_a_page_that_is_not_present() {
    let mut c = setup();
    load(&mut c, &[0xb8, 0x00, 0x20, 0x02, 0x00, 0xff, 0xe0]); // mov eax, HOLE; jmp eax
    assert_eq!(c.run(100), EXIT_FAULT);
    assert_eq!(c.exit_args(), (HOLE, FAULT_EXEC));
    assert_eq!(c.reg(EIP), HOLE);
    assert_eq!(c.insn_count(), 2);
}

#[test]
fn software_interrupts_and_unsupported_instructions() {
    #[rustfmt::skip]
    let code = [
        0xcd, 0x2e, // 0x00: int 0x2e
        0xcc, // 0x02: int3
        0xce, // 0x03: into
        0x0f, 0x0b, // 0x04: ud2
        0xf4, // 0x06: hlt
        0xec, // 0x07: in al, dx
        0x66, 0x8e, 0xd8, // 0x08: mov ds, ax
        0xfa, // 0x0b: cli
        0x67, 0x8b, 0x07, // 0x0c: mov eax, [bx]  (address-size prefix)
        0x0f, 0x05, // 0x0f: syscall
        0xff, 0xf8, // 0x11: FF /7
        0x9a, 0, 0, 0, 0, 0, 0, // 0x13: call far
    ];
    let mut c = setup();
    load(&mut c, &code);
    let at = |c: &mut Core, off: u32| c.set_reg(EIP, CODE + off);
    assert_eq!(c.run(10), EXIT_SWI);
    assert_eq!((c.exit_args(), c.reg(EIP)), ((CODE, 0x2e), CODE));
    at(&mut c, 2);
    assert_eq!(c.run(10), EXIT_BKPT);
    assert_eq!((c.exit_args(), c.reg(EIP)), ((CODE + 2, 3), CODE + 2));
    // INTO with OF clear falls through to UD2.
    at(&mut c, 3);
    assert_eq!(c.run(10), EXIT_UNDEF);
    assert_eq!(c.exit_args(), (CODE + 4, 0xecf4_0b0f));
    assert_eq!(c.reg(EIP), CODE + 4);
    at(&mut c, 3);
    c.set_reg(EFLAGS, 0x202 | OF);
    assert_eq!(c.run(10), EXIT_ARITH);
    assert_eq!(c.exit_args(), (CODE + 3, ARITH_OVERFLOW));
    for (off, word) in [
        (6, 0x8e66_ecf4),
        (7, 0xd88e_66ec),
        (8, 0xfad8_8e66),
        (0xb, 0x078b_67fa),
        (0xc, 0x0f07_8b67),
        (0xf, 0xf8ff_050f),
        (0x11, 0x009a_f8ff),
        (0x13, 0x0000_009a),
    ] {
        at(&mut c, off);
        assert_eq!(c.run(10), EXIT_UNDEF, "offset {off:#x}");
        assert_eq!(c.exit_args(), (CODE + off, word), "offset {off:#x}");
        assert_eq!(c.reg(EIP), CODE + off);
    }
    assert_eq!(c.insn_count(), 1, "only the INTO with OF clear completed");
}

#[test]
fn over_long_instruction_is_undefined() {
    let mut c = setup();
    let mut code = vec![0x66; 15];
    code.push(0x90);
    load(&mut c, &code);
    assert_eq!(c.run(10), EXIT_UNDEF);
    assert_eq!(c.exit_args(), (CODE, 0x6666_6666));
    // 14 prefixes + NOP = 15 bytes is fine.
    load(&mut c, &code[1..]);
    assert_eq!(c.run(1), EXIT_BUDGET);
    assert_eq!(c.reg(EIP), CODE + 15);
}

#[test]
fn breakpoint_stops_before_the_instruction() {
    let mut c = setup();
    load(&mut c, &[0x40, 0x40, 0x40, 0x40, 0xcc]); // inc eax x4; int3
    c.set_breakpoint(CODE + 2);
    assert_eq!(c.run(100), EXIT_BREAKPOINT);
    assert_eq!(c.exit_args(), (CODE + 2, 0));
    assert_eq!((c.reg(EAX), c.reg(EIP), c.insn_count()), (2, CODE + 2, 2));
    // The next run starts at the breakpoint and goes on.
    assert_eq!(c.run(100), EXIT_BKPT);
    assert_eq!(c.reg(EAX), 4);
    // A loop through the breakpoint stops every time round.
    load(&mut c, &[0x40, 0xeb, 0xfd]); // l: inc eax; jmp l
    c.set_breakpoint(CODE);
    c.set_reg(EAX, 0);
    assert_eq!(c.run(100), EXIT_BREAKPOINT);
    assert_eq!(c.run(100), EXIT_BREAKPOINT);
    assert_eq!(c.reg(EAX), 2);
    c.set_breakpoint(BREAKPOINT_NONE);
    assert_eq!(c.run(100), EXIT_BUDGET);
}

#[test]
fn budget_counts_instructions() {
    let mut c = setup();
    load(&mut c, &[0xeb, 0xfe]); // jmp $
    assert_eq!(c.run(1000), EXIT_BUDGET);
    assert_eq!(c.exit_args(), (0, 0));
    assert_eq!(c.insn_count(), 1000);
    assert_eq!(c.run(0), EXIT_BUDGET);
    assert_eq!(c.insn_count(), 1000);
}

#[test]
fn context_save_restore_round_trip() {
    let mut c = setup();
    // add eax, ebx leaves lazily computed flags; then two FPU values.
    load(&mut c, &[0x01, 0xd8, 0xcc]);
    for (i, r) in [EAX, ECX, EDX, EBX, ESP, EBP, ESI, EDI].into_iter().enumerate() {
        c.set_reg(r, 0x1000_0000 * (i as u32 + 1) + 0x0F0F);
    }
    c.set_reg(EAX, 0xFFFF_FFFF);
    c.set_reg(EBX, 1);
    c.set_reg(X86_GS_BASE, 0x1234_5000);
    assert_eq!(c.run(10), EXIT_BKPT);
    c.fpu_push(1.5);
    c.fpu_push(-2.0);
    let w = c.save_context();
    assert_eq!(w[0..8].to_vec(), (0..8).map(|i| c.reg(i)).collect::<Vec<_>>());
    assert_eq!(w[8], CODE + 2);
    assert_eq!(w[9], 0x202 | CF | ZF | PF | AF);
    assert_eq!((w[10], w[11]), (TIB, 0x1234_5000));
    assert_eq!(w[12], 0x037F, "control word");
    assert_eq!(w[13], 6 << 11, "status word: TOP = 6");
    assert_eq!(w[14], 0x0FFF, "tag word: R6, R7 valid, the rest empty");
    assert_eq!(w[18 + 14] as u64 | (w[18 + 15] as u64) << 32, 1.5f64.to_bits(), "R7");
    assert_eq!(w[18 + 12] as u64 | (w[18 + 13] as u64) << 32, (-2.0f64).to_bits(), "R6");

    let mut d = Core::with_arch(ARCH_X86);
    d.restore_context(&w);
    for i in 0..=X86_GS_BASE {
        assert_eq!(d.reg(i), c.reg(i), "register {i}");
    }
    assert_eq!(d.save_context(), w);
    assert_eq!(d.fpu_pop(), -2.0);
    assert_eq!(d.fpu_pop(), 1.5);
    // The restored flags drive conditions: jc taken.
    assert_eq!(d.reg(EFLAGS) & CF, CF);
}

#[test]
fn independent_cores() {
    let mut a = setup();
    let mut b = setup();
    load(&mut a, &[0x40, 0xcc]);
    load(&mut b, &[0x48, 0xcc]);
    assert_eq!(a.run(10), EXIT_BKPT);
    assert_eq!(b.run(10), EXIT_BKPT);
    assert_eq!((a.reg(EAX), b.reg(EAX)), (1, 0xFFFF_FFFF));
}
