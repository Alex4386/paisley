//! x86 memory: string instructions (REP, DF = 1, overlap, segment override), page-crossing data and instructions,
//! and faults that must leave registers and memory unchanged.

#[path = "common/x86.rs"]
mod x86h;
use x86h::*;

#[test]
fn string_moves_stores_loads() {
    #[rustfmt::skip]
    let code = [
        0xfc, // cld
        0xbe, 0x00, 0x00, 0x02, 0x00, // mov esi, 0x20000
        0xbf, 0x00, 0x01, 0x02, 0x00, // mov edi, 0x20100
        0xb9, 0x05, 0x00, 0x00, 0x00, // mov ecx, 0x5
        0xf3, 0xa4, // rep movsb
        0xbe, 0x00, 0x00, 0x02, 0x00, // mov esi, 0x20000
        0xbf, 0x00, 0x02, 0x02, 0x00, // mov edi, 0x20200
        0xb9, 0x03, 0x00, 0x00, 0x00, // mov ecx, 0x3
        0xf3, 0xa5, // rep movsd
        0xbf, 0x00, 0x03, 0x02, 0x00, // mov edi, 0x20300
        0xb8, 0x44, 0x43, 0x42, 0x41, // mov eax, 0x41424344
        0xb9, 0x04, 0x00, 0x00, 0x00, // mov ecx, 0x4
        0xf3, 0x66, 0xab, // rep stosw
        0xbe, 0x00, 0x00, 0x02, 0x00, // mov esi, 0x20000
        0xad, // lodsd
        0x89, 0xc3, // mov ebx, eax
        0x66, 0xa5, // movsw
        0xcc, // int3
    ];
    let mut c = run_with(&code, |c| wbytes(c, DATA, &(1..=16).collect::<Vec<u8>>()));
    assert_eq!(rbytes(&mut c, DATA + 0x100, 6), [1, 2, 3, 4, 5, 0]);
    assert_eq!(rbytes(&mut c, DATA + 0x200, 13), [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 0]);
    assert_eq!(rbytes(&mut c, DATA + 0x300, 10), [0x44, 0x43, 0x44, 0x43, 0x44, 0x43, 0x44, 0x43, 5, 6]);
    assert_eq!(c.reg(EBX), 0x04030201);
    assert_eq!((c.reg(ECX), c.reg(ESI), c.reg(EDI)), (0, DATA + 6, DATA + 0x30A));
}

#[test]
fn string_moves_backwards_and_a_faulting_lods() {
    #[rustfmt::skip]
    let code = [
        0xfd, // std
        0xbe, 0x0c, 0x00, 0x02, 0x00, // mov esi, 0x2000c
        0xbf, 0x0c, 0x01, 0x02, 0x00, // mov edi, 0x2010c
        0xb9, 0x04, 0x00, 0x00, 0x00, // mov ecx, 0x4
        0xf3, 0xa5, // rep movsd     (backwards)
        0xac, // lodsb         (ESI = 0x1fffc: not mapped)
        0xfc, // cld
        0xcc, // int3
    ];
    let mut c = setup();
    load(&mut c, &code);
    wbytes(&mut c, DATA, &(1..=16).collect::<Vec<u8>>());
    assert_eq!(c.run(100), EXIT_FAULT);
    assert_eq!(c.exit_args(), (DATA - 4, 0));
    assert_eq!(c.reg(EIP), CODE + 0x12);
    assert_eq!(rbytes(&mut c, DATA + 0x100, 16), (1..=16).collect::<Vec<u8>>());
    assert_eq!((c.reg(ESI), c.reg(EDI), c.reg(ECX)), (DATA - 4, DATA + 0xFC, 0));
    assert_eq!(c.reg(EFLAGS) & DF, DF);
    // Map the page and resume: LODSB decrements ESI.
    map(&mut c, DATA - PAGE_SIZE, 1, PTE_PRESENT);
    wbytes(&mut c, DATA - 4, &[0x99]);
    assert_eq!(c.run(100), EXIT_BKPT);
    assert_eq!((c.reg(EAX) & 0xFF, c.reg(ESI)), (0x99, DATA - 5));
    assert_eq!(c.reg(EFLAGS) & DF, 0);
}

#[test]
fn repne_scasb_strlen_and_repe_cmpsb() {
    #[rustfmt::skip]
    let strlen = [
        0xbf, 0x00, 0x00, 0x02, 0x00, // mov edi, 0x20000
        0x31, 0xc0, // xor eax, eax
        0xb9, 0xff, 0xff, 0xff, 0xff, // mov ecx, 0xffffffff
        0xf2, 0xae, // repne scasb
        0xf7, 0xd1, // not ecx
        0x49, // dec ecx
        0xcc, // int3
    ];
    let c = run_with(&strlen, |c| wbytes(c, DATA, b"hello\0"));
    assert_eq!((c.reg(ECX), c.reg(EDI)), (5, DATA + 6));

    #[rustfmt::skip]
    let cmps = [
        0xbe, 0x00, 0x00, 0x02, 0x00, // mov esi, 0x20000
        0xbf, 0x00, 0x01, 0x02, 0x00, // mov edi, 0x20100
        0xb9, 0x08, 0x00, 0x00, 0x00, // mov ecx, 0x8
        0xf3, 0xa6, // repe cmpsb
        0x0f, 0x92, 0xc0, // setb al
        0xcc, // int3
    ];
    let c = run_with(&cmps, |c| {
        wbytes(c, DATA, b"abcdefgh");
        wbytes(c, DATA + 0x100, b"abcdXfgh");
    });
    assert_eq!((c.reg(ECX), c.reg(ESI), c.reg(EDI)), (3, DATA + 5, DATA + 0x105));
    assert_eq!(flags(&c) & ZF, 0);
    assert_eq!(c.reg(EAX) & 0xFF, 0, "'e' - 'X' does not borrow");
    // Equal strings run out the count with ZF = 1.
    let c = run_with(&cmps, |c| {
        wbytes(c, DATA, b"abcdefgh");
        wbytes(c, DATA + 0x100, b"abcdefgh");
    });
    assert_eq!((c.reg(ECX), flags(&c) & ZF), (0, ZF));
}

#[test]
fn overlapping_rep_movs_repeats_the_pattern() {
    #[rustfmt::skip]
    let code = [
        0xbe, 0x00, 0x00, 0x02, 0x00, // mov esi, 0x20000
        0xbf, 0x01, 0x00, 0x02, 0x00, // mov edi, 0x20001
        0xb9, 0x64, 0x00, 0x00, 0x00, // mov ecx, 100
        0xf3, 0xa4, // rep movsb
        0xbe, 0x00, 0x02, 0x02, 0x00, // mov esi, 0x20200
        0xbf, 0x02, 0x02, 0x02, 0x00, // mov edi, 0x20202
        0xb9, 0x0a, 0x00, 0x00, 0x00, // mov ecx, 10
        0xf3, 0x66, 0xa5, // rep movsw
        0xcc, // int3
    ];
    let mut c = run_with(&code, |c| {
        w8(c, DATA, 0x5A);
        w16(c, DATA + 0x200, 0x1234);
    });
    assert_eq!(rbytes(&mut c, DATA, 101), vec![0x5A; 101]);
    assert_eq!(r8(&mut c, DATA + 101), 0);
    for i in 0..11 {
        assert_eq!(r16(&mut c, DATA + 0x200 + 2 * i), 0x1234);
    }
    assert_eq!(r16(&mut c, DATA + 0x216), 0);
}

#[test]
fn string_source_honours_fs() {
    #[rustfmt::skip]
    let code = [
        0xbe, 0x10, 0x00, 0x00, 0x00, // mov esi, 0x10
        0xbf, 0x00, 0x00, 0x02, 0x00, // mov edi, 0x20000
        0xb9, 0x02, 0x00, 0x00, 0x00, // mov ecx, 0x2
        0xf3, 0x64, 0xa5, // rep movsd es:[edi], fs:[esi]
        0xcc, // int3
    ];
    let mut c = run_with(&code, |c| {
        w32(c, TIB + 0x10, 0xAAAA_AAAA);
        w32(c, TIB + 0x14, 0xBBBB_BBBB);
    });
    assert_eq!((r32(&mut c, DATA), r32(&mut c, DATA + 4)), (0xAAAA_AAAA, 0xBBBB_BBBB));
    assert_eq!((c.reg(ESI), c.reg(EDI)), (0x18, DATA + 8));
}

#[test]
fn rep_runs_in_chunks_against_the_budget() {
    let mut c = setup();
    load(&mut c, &[0xf3, 0xaa, 0xcc]); // rep stosb; int3
    c.set_reg(EAX, 0x77);
    c.set_reg(ECX, 6000);
    c.set_reg(EDI, DATA);
    assert_eq!(c.run(1), EXIT_BUDGET);
    assert_eq!((c.reg(ECX), c.reg(EDI), c.reg(EIP)), (6000 - 4096, DATA + 4096, CODE));
    assert_eq!(c.insn_count(), 1);
    assert_eq!(c.run(1), EXIT_BUDGET);
    assert_eq!((c.reg(ECX), c.reg(EIP)), (0, CODE + 2));
    assert_eq!(rbytes(&mut c, DATA, 6001)[..6000], vec![0x77; 6000][..]);
    assert_eq!(r8(&mut c, DATA + 6000), 0);
    // ECX = 0: nothing happens.
    c.set_reg(EIP, CODE);
    c.set_reg(EDI, DATA + 0x1F00);
    assert_eq!(c.run(10), EXIT_BKPT);
    assert_eq!(c.reg(EDI), DATA + 0x1F00);
}

#[test]
fn page_crossing_data_access() {
    #[rustfmt::skip]
    let code = [
        0xb8, 0x11, 0x22, 0x33, 0x44, // mov eax, 0x44332211
        0xa3, 0xfe, 0x0f, 0x02, 0x00, // mov dword ptr [0x20ffe], eax
        0x8b, 0x1d, 0xfe, 0x0f, 0x02, 0x00, // mov ebx, dword ptr [0x20ffe]
        0x66, 0xc7, 0x05, 0xff, 0x0f, 0x02, 0x00, 0xbb, 0xaa, // mov word ptr [0x20fff], 0xaabb
        0x0f, 0xb7, 0x0d, 0xff, 0x0f, 0x02, 0x00, // movzx ecx, word ptr [0x20fff]
        0xff, 0x05, 0xfd, 0x0f, 0x02, 0x00, // inc dword ptr [0x20ffd]
        0x8b, 0x15, 0xfd, 0x0f, 0x02, 0x00, // mov edx, dword ptr [0x20ffd]
        0xcc, // int3
    ];
    let mut c = run(&code);
    assert_eq!(c.reg(EBX), 0x44332211);
    assert_eq!(c.reg(ECX), 0xaabb);
    assert_eq!(c.reg(EDX), 0xaabb1101);
    assert_eq!(rbytes(&mut c, 0x20ffd, 5), [0x01, 0x11, 0xbb, 0xaa, 0x44]);
}

#[test]
fn instruction_straddling_two_pages() {
    let mut c = setup();
    // mov eax, 0x12345678 with 3 bytes on the first code page and 2 on the second; int3.
    load_at(&mut c, CODE + 0xFFD, &[0xb8, 0x78, 0x56, 0x34, 0x12, 0xcc]);
    assert_eq!(c.run(10), EXIT_BKPT);
    assert_eq!(c.reg(EAX), 0x12345678);
    assert_eq!(c.exit_args().0, CODE + 0x1002);

    // The second page is not mapped: a fetch fault on it, EIP on the instruction, nothing executed.
    let mut c = setup();
    let page = 0x60000;
    map(&mut c, page, 1, PTE_PRESENT | PTE_EXEC);
    load_at(&mut c, page + 0xFFD, &[0xb8, 0x78, 0x56]);
    assert_eq!(c.run(10), EXIT_FAULT);
    assert_eq!(c.exit_args(), (page + PAGE_SIZE, FAULT_EXEC));
    assert_eq!((c.reg(EIP), c.reg(EAX), c.insn_count()), (page + 0xFFD, 0, 0));

    // An instruction that ends exactly at the page end runs; the next fetch faults on the next page.
    load_at(&mut c, page + 0xFFE, &[0x40, 0x40]); // inc eax; inc eax
    assert_eq!(c.run(10), EXIT_FAULT);
    assert_eq!(c.exit_args(), (page + PAGE_SIZE, FAULT_EXEC));
    assert_eq!((c.reg(EIP), c.reg(EAX)), (page + PAGE_SIZE, 2));

    // Straddling into a trap page is a fetch fault too (traps only happen at instruction starts).
    c.set_pte(page + PAGE_SIZE, PTE_TRAP);
    load_at(&mut c, page + 0xFFF, &[0xb8]);
    assert_eq!(c.run(10), EXIT_FAULT);
    assert_eq!(c.exit_args(), (page + PAGE_SIZE, FAULT_EXEC));
    assert_eq!(c.reg(EIP), page + 0xFFF);
}

/// Runs code that must fault at `addr` with `flags`; checks that registers did not change and EIP is CODE.
fn faults(c: &mut Core, code: &[u8], addr: u32, flags: u32) {
    load(c, code);
    let before = regs(c);
    assert_eq!(c.run(10), EXIT_FAULT, "exit args {:x?}", c.exit_args());
    assert_eq!(c.exit_args(), (addr, flags));
    assert_eq!(regs(c), before);
    assert_eq!(c.insn_count(), 0);
}

#[test]
fn data_faults_change_nothing() {
    let mut c = setup();
    c.set_reg(EAX, 0x11223344);
    faults(&mut c, &[0xa1, 0x00, 0x20, 0x02, 0x00], HOLE, 0); // mov eax, [HOLE]
    faults(&mut c, &[0xa3, 0x00, 0x00, 0x04, 0x00], RO, FAULT_WRITE); // mov [RO], eax
    faults(&mut c, &[0x01, 0x05, 0x00, 0x00, 0x04, 0x00], RO, FAULT_WRITE); // add [RO], eax
    // A write whose second half lands on the unmapped page: the first half is not written either.
    wbytes(&mut c, HOLE - 2, &[0xEE, 0xEE]);
    faults(&mut c, &[0xa3, 0xfe, 0x1f, 0x02, 0x00], HOLE, FAULT_WRITE); // mov [HOLE - 2], eax
    assert_eq!(rbytes(&mut c, HOLE - 2, 2), [0xEE, 0xEE]);
    // A read whose first half is unmapped reports the operand address.
    faults(&mut c, &[0xa1, 0xfe, 0xff, 0x01, 0x00], DATA - 2, 0); // mov eax, [DATA - 2]
    // FS-relative.
    c.set_reg(X86_FS_BASE, HOLE);
    faults(&mut c, &[0x64, 0xa1, 0x08, 0x00, 0x00, 0x00], HOLE + 8, 0); // mov eax, fs:[8]
}

#[test]
fn stack_faults_change_nothing() {
    let bottom = STACK_TOP - PAGE_SIZE;
    let mut c = setup();
    c.set_reg(ESP, bottom);
    faults(&mut c, &[0x50], bottom - 4, FAULT_WRITE); // push eax
    faults(&mut c, &[0xe8, 0x00, 0x00, 0x00, 0x00], bottom - 4, FAULT_WRITE); // call +0
    w32(&mut c, DATA, CODE + 0x40);
    faults(&mut c, &[0xff, 0x15, 0x00, 0x00, 0x02, 0x00], bottom - 4, FAULT_WRITE); // call [DATA]
    // PUSHAD needs 32 bytes: 16 below the page, 16 on it. Nothing is written on the mapped page.
    c.set_reg(ESP, bottom + 16);
    wbytes(&mut c, bottom, &[0xEE; 16]);
    faults(&mut c, &[0x60], bottom - 16, FAULT_WRITE);
    assert_eq!(rbytes(&mut c, bottom, 16), [0xEE; 16]);
    // A push that straddles the page bottom.
    c.set_reg(ESP, bottom + 2);
    faults(&mut c, &[0x50], bottom - 2, FAULT_WRITE);
    assert_eq!(rbytes(&mut c, bottom, 2), [0xEE; 2]);
    // POP from an unmapped stack.
    c.set_reg(ESP, HOLE);
    faults(&mut c, &[0x58], HOLE, 0); // pop eax
    faults(&mut c, &[0xc3], HOLE, 0); // ret
}

#[test]
fn movs_faults_at_an_iteration_boundary() {
    let mut c = setup();
    load(&mut c, &[0xf3, 0xa5, 0xcc]); // rep movsd; int3
    wbytes(&mut c, DATA, &(1..=16).collect::<Vec<u8>>());
    c.set_reg(ESI, DATA);
    c.set_reg(EDI, HOLE - 8);
    c.set_reg(ECX, 4);
    assert_eq!(c.run(10), EXIT_FAULT);
    assert_eq!(c.exit_args(), (HOLE, FAULT_WRITE));
    assert_eq!((c.reg(ECX), c.reg(ESI), c.reg(EDI), c.reg(EIP)), (2, DATA + 8, HOLE, CODE));
    assert_eq!(rbytes(&mut c, HOLE - 8, 8), (1..=8).collect::<Vec<u8>>());
    // Map the page and resume: the instruction completes.
    map(&mut c, HOLE, 1, PTE_PRESENT | PTE_WRITE);
    assert_eq!(c.run(10), EXIT_BKPT);
    assert_eq!((c.reg(ECX), c.reg(EDI)), (0, HOLE + 8));
    assert_eq!(rbytes(&mut c, HOLE, 8), (9..=16).collect::<Vec<u8>>());

    // A single MOVSD whose destination straddles into an unmapped page changes nothing.
    let mut c = setup();
    wbytes(&mut c, HOLE - 2, &[0xEE, 0xEE]);
    c.set_reg(ESI, DATA);
    c.set_reg(EDI, HOLE - 2);
    faults(&mut c, &[0xa5], HOLE, FAULT_WRITE);
    assert_eq!(rbytes(&mut c, HOLE - 2, 2), [0xEE, 0xEE]);
    // CMPXCHG8B on a read-only page.
    c.set_reg(ESI, RO);
    faults(&mut c, &[0x0f, 0xc7, 0x0e], RO, FAULT_WRITE); // cmpxchg8b [esi]
}
