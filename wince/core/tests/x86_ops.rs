//! x86: lazy flags across INC/DEC, BCD adjustments, XLAT/SALC, read-modify-write memory operands, BT* with bit
//! offsets beyond the operand, CMPXCHG/CMPXCHG8B on memory, FS/GS-relative access, 16-bit operands, divide exits,
//! CPUID, RDTSC, hint NOPs and prefixes.

#[path = "common/x86.rs"]
mod x86h;
use x86h::*;

#[test]
fn inc_dec_preserve_a_lazily_computed_carry() {
    #[rustfmt::skip]
    let code = [
        0xb8, 0xff, 0xff, 0xff, 0xff, // mov eax, 0xffffffff
        0x83, 0xc0, 0x01, // add eax, 0x1      (CF = 1)
        0x40, // inc eax
        0x0f, 0x92, 0xc3, // setb bl
        0xb9, 0x00, 0x00, 0x00, 0x00, // mov ecx, 0x0
        0x83, 0xe9, 0x01, // sub ecx, 0x1      (CF = 1)
        0x49, // dec ecx
        0x0f, 0x92, 0xc7, // setb bh
        0xba, 0xff, 0xff, 0xff, 0x7f, // mov edx, 0x7fffffff
        0x42, // inc edx                (OF = 1, CF still 1)
        0x0f, 0x90, 0xc1, // seto cl
        0x0f, 0x92, 0xc5, // setb ch
        0xcc, // int3
    ];
    let c = run(&code);
    assert_eq!(c.reg(EAX), 1);
    assert_eq!(c.reg(EBX), 0x0101);
    assert_eq!(c.reg(ECX), 0xFFFF_0101);
    assert_eq!(c.reg(EDX), 0x8000_0000);
    assert_eq!(flags(&c) & (OF | SF | ZF | CF), OF | SF | CF);
}

#[test]
fn bcd_adjustments() {
    #[rustfmt::skip]
    let code = [
        0xb0, 0x79, // mov al, 0x79
        0x04, 0x35, // add al, 0x35
        0x27, // daa                    -> 0x14, CF (79 + 35 = 114)
        0x88, 0xc3, // mov bl, al
        0x0f, 0x92, 0xc7, // setb bh
        0xb0, 0x35, // mov al, 0x35
        0x2c, 0x47, // sub al, 0x47
        0x2f, // das                    -> 0x88, CF (35 - 47 = -12)
        0x88, 0xc1, // mov cl, al
        0x0f, 0x92, 0xc5, // setb ch
        0x66, 0xb8, 0x09, 0x00, // mov ax, 0x9
        0x04, 0x08, // add al, 0x8
        0x37, // aaa                    -> AX = 0x0107, CF
        0x66, 0x89, 0xc2, // mov dx, ax
        0x0f, 0x92, 0xc4, // setb ah
        0x88, 0x25, 0x00, 0x00, 0x02, 0x00, // mov byte ptr [0x20000], ah
        0x66, 0xb8, 0x02, 0x00, // mov ax, 0x2
        0x2c, 0x05, // sub al, 0x5
        0x3f, // aas                    -> AX = 0xFF07
        0x66, 0x89, 0xc6, // mov si, ax
        0xb0, 0x3f, // mov al, 0x3f
        0xd4, 0x0a, // aam                    -> AX = 0x0603
        0x66, 0x89, 0xc7, // mov di, ax
        0xd5, 0x0a, // aad                    -> AX = 0x003F
        0xcc, // int3
    ];
    let mut c = run(&code);
    assert_eq!(c.reg(EBX), 0x0114);
    assert_eq!(c.reg(ECX), 0x0188);
    assert_eq!(c.reg(EDX), 0x0107);
    assert_eq!(r8(&mut c, DATA), 1);
    assert_eq!(c.reg(ESI), 0xFF07);
    assert_eq!(c.reg(EDI), 0x0603);
    assert_eq!(c.reg(EAX), 0x003F);

    // AAM 0 is a divide error: nothing changes, EIP stays.
    let mut c = setup();
    load(&mut c, &[0xd4, 0x00]); // aam 0
    c.set_reg(EAX, 0x1234);
    assert_eq!(c.run(10), EXIT_ARITH);
    assert_eq!(c.exit_args(), (CODE, ARITH_DIV_ZERO));
    assert_eq!((c.reg(EAX), c.reg(EIP)), (0x1234, CODE));
}

#[test]
fn xlat_salc() {
    #[rustfmt::skip]
    let code = [
        0xbb, 0x00, 0x00, 0x02, 0x00, // mov ebx, 0x20000
        0xc7, 0x43, 0x05, 0x11, 0x22, 0x33, 0x44, // mov dword ptr [ebx + 0x5], 0x44332211
        0xb0, 0x06, // mov al, 0x6
        0xd7, // xlatb
        0x89, 0xc1, // mov ecx, eax
        0xf9, // stc
        0xd6, // salc
        0xcc, // int3
    ];
    let c = run(&code);
    assert_eq!((c.reg(ECX), c.reg(EAX)), (0x22, 0xFF));
}

#[test]
fn read_modify_write_memory() {
    #[rustfmt::skip]
    let code = [
        0xbb, 0x00, 0x00, 0x02, 0x00, // mov ebx, 0x20000
        0xc7, 0x03, 0x10, 0x00, 0x00, 0x00, // mov dword ptr [ebx], 0x10
        0x83, 0x03, 0x22, // add dword ptr [ebx], 0x22
        0x80, 0x6b, 0x01, 0x01, // sub byte ptr [ebx + 0x1], 0x1
        0x66, 0xf7, 0x5b, 0x04, // neg word ptr [ebx + 0x4]
        0xff, 0x43, 0x08, // inc dword ptr [ebx + 0x8]
        0xf6, 0x53, 0x0c, // not byte ptr [ebx + 0xc]
        0xc1, 0x63, 0x10, 0x04, // shl dword ptr [ebx + 0x10], 0x4
        0xc7, 0x43, 0x14, 0x01, 0x00, 0x00, 0x80, // mov dword ptr [ebx + 0x14], 0x80000001
        0xd1, 0x4b, 0x14, // ror dword ptr [ebx + 0x14], 1
        0x66, 0xc7, 0x43, 0x18, 0x34, 0x12, // mov word ptr [ebx + 0x18], 0x1234
        0xb8, 0x78, 0x56, 0x00, 0x00, // mov eax, 0x5678
        0x66, 0x0f, 0xa4, 0x43, 0x18, 0x04, // shld word ptr [ebx + 0x18], ax, 0x4
        0x0f, 0xb6, 0x4b, 0x17, // movzx ecx, byte ptr [ebx + 0x17]
        0x0f, 0xbf, 0x53, 0x18, // movsx edx, word ptr [ebx + 0x18]
        0x87, 0x73, 0x1c, // xchg dword ptr [ebx + 0x1c], esi
        0xb8, 0x03, 0x00, 0x00, 0x00, // mov eax, 0x3
        0x0f, 0xc1, 0x43, 0x20, // xadd dword ptr [ebx + 0x20], eax
        0xcc, // int3
    ];
    let mut c = run_with(&code, |c| {
        c.set_reg(ESI, 0xABCD);
        w32(c, DATA + 0x20, 0x40);
    });
    assert_eq!(r32(&mut c, DATA), 0xFF32);
    assert_eq!(r32(&mut c, DATA + 4), 0);
    assert_eq!(r32(&mut c, DATA + 8), 1);
    assert_eq!(r8(&mut c, DATA + 0xC), 0xFF);
    assert_eq!(r32(&mut c, DATA + 0x14), 0xC000_0000);
    assert_eq!(r16(&mut c, DATA + 0x18), 0x2345);
    assert_eq!(c.reg(ECX), 0xC0);
    assert_eq!(c.reg(EDX), 0x2345);
    assert_eq!(r32(&mut c, DATA + 0x1C), 0xABCD);
    assert_eq!(c.reg(ESI), 0);
    assert_eq!(r32(&mut c, DATA + 0x20), 0x43);
    assert_eq!(c.reg(EAX), 0x40);
}

#[test]
fn bit_ops_on_memory_with_large_offsets() {
    #[rustfmt::skip]
    let code = [
        0xbb, 0x10, 0x00, 0x02, 0x00, // mov ebx, 0x20010
        0xc7, 0x43, 0x08, 0x00, 0x01, 0x00, 0x00, // mov dword ptr [ebx + 0x8], 0x100
        0xb9, 0x48, 0x00, 0x00, 0x00, // mov ecx, 72
        0x0f, 0xa3, 0x0b, // bt dword ptr [ebx], ecx       -> bit 8 of [ebx + 8]
        0x0f, 0x92, 0xc0, // setb al
        0xb9, 0xff, 0xff, 0xff, 0xff, // mov ecx, -1
        0x0f, 0xab, 0x0b, // bts dword ptr [ebx], ecx      -> bit 31 of [ebx - 4]
        0xba, 0xe0, 0xff, 0xff, 0xff, // mov edx, -32
        0x0f, 0xb3, 0x53, 0x08, // btr dword ptr [ebx + 0x8], edx -> bit 0 of [ebx + 4]
        0x0f, 0xba, 0x3b, 0x03, // btc dword ptr [ebx], 0x3
        0x0f, 0x92, 0xc4, // setb ah
        0x0f, 0xbc, 0x73, 0x08, // bsf esi, dword ptr [ebx + 0x8]
        0xcc, // int3
    ];
    let mut c = run_with(&code, |c| w32(c, DATA + 0x14, 0xFFFF_FFFF));
    assert_eq!(c.reg(EAX) & 0xFFFF, 0x0001);
    assert_eq!(r32(&mut c, DATA + 0xC), 0x8000_0000);
    assert_eq!(r32(&mut c, DATA + 0x14), 0xFFFF_FFFE);
    assert_eq!(r32(&mut c, DATA + 0x10), 8);
    assert_eq!(c.reg(ESI), 8);
}

#[test]
fn cmpxchg_and_cmpxchg8b_on_memory() {
    #[rustfmt::skip]
    let code = [
        0xbb, 0x00, 0x00, 0x02, 0x00, // mov ebx, 0x20000
        0xc7, 0x03, 0x01, 0x00, 0x00, 0x00, // mov dword ptr [ebx], 0x1
        0xc7, 0x43, 0x04, 0x02, 0x00, 0x00, 0x00, // mov dword ptr [ebx + 0x4], 0x2
        0xb8, 0x01, 0x00, 0x00, 0x00, // mov eax, 0x1
        0xba, 0x02, 0x00, 0x00, 0x00, // mov edx, 0x2
        0xb9, 0x44, 0x00, 0x00, 0x00, // mov ecx, 0x44
        0xbb, 0x33, 0x00, 0x00, 0x00, // mov ebx, 0x33
        0xbe, 0x00, 0x00, 0x02, 0x00, // mov esi, 0x20000
        0x0f, 0xc7, 0x0e, // cmpxchg8b qword ptr [esi]   (equal: store ECX:EBX)
        0x0f, 0x94, 0x05, 0x10, 0x00, 0x02, 0x00, // sete byte ptr [0x20010]
        0x0f, 0xc7, 0x0e, // cmpxchg8b qword ptr [esi]   (differs: load EDX:EAX)
        0x0f, 0x94, 0x05, 0x11, 0x00, 0x02, 0x00, // sete byte ptr [0x20011]
        0xb9, 0x05, 0x00, 0x00, 0x00, // mov ecx, 0x5
        0xb8, 0x33, 0x00, 0x00, 0x00, // mov eax, 0x33
        0x0f, 0xb1, 0x0e, // cmpxchg dword ptr [esi], ecx  (equal: store 5)
        0x0f, 0x94, 0x05, 0x12, 0x00, 0x02, 0x00, // sete byte ptr [0x20012]
        0x0f, 0xb1, 0x0e, // cmpxchg dword ptr [esi], ecx  (differs: EAX = 5)
        0xcc, // int3
    ];
    let mut c = run(&code);
    assert_eq!(r32(&mut c, DATA), 5);
    assert_eq!(r32(&mut c, DATA + 4), 0x44);
    assert_eq!(rbytes(&mut c, DATA + 0x10, 3), [1, 0, 1]);
    assert_eq!((c.reg(EAX), c.reg(EDX)), (5, 0x44));
    assert_eq!(flags(&c) & ZF, 0);
    // CMPXCHG compares like CMP EAX, dest: 0x33 - 5 has no borrow.
    assert_eq!(flags(&c) & CF, 0);
}

#[test]
fn fs_and_gs_relative_access() {
    #[rustfmt::skip]
    let code = [
        0x64, 0xa1, 0x18, 0x00, 0x00, 0x00, // mov eax, dword ptr fs:[0x18]
        0x64, 0xc7, 0x05, 0x04, 0x00, 0x00, 0x00, 0x34, 0x12, 0x00, 0x00, // mov dword ptr fs:[0x4], 0x1234
        0xbb, 0x08, 0x00, 0x00, 0x00, // mov ebx, 0x8
        0x64, 0x8b, 0x4b, 0x04, // mov ecx, dword ptr fs:[ebx + 0x4]
        0x64, 0x8b, 0x15, 0x00, 0x00, 0x00, 0x00, // mov edx, dword ptr fs:[0x0]
        0x65, 0xc7, 0x05, 0x10, 0x00, 0x00, 0x00, 0xcd, 0xab, 0x00, 0x00, // mov dword ptr gs:[0x10], 0xabcd
        0x64, 0x8d, 0x73, 0x04, // lea esi, fs:[ebx + 0x4]   (LEA ignores the segment)
        0x64, 0x66, 0x8b, 0x3d, 0x1a, 0x00, 0x00, 0x00, // mov di, word ptr fs:[0x1a]
        0xcc, // int3
    ];
    let mut c = run_with(&code, |c| {
        w32(c, TIB + 0x18, TIB);
        w32(c, TIB + 0xC, 0x7777);
        w32(c, TIB, 0xFFFF_FFFF);
        c.set_reg(X86_GS_BASE, DATA);
        c.set_reg(EDI, 0xFFFF_FFFF);
    });
    assert_eq!(c.reg(EAX), TIB);
    assert_eq!(r32(&mut c, TIB + 4), 0x1234);
    assert_eq!(c.reg(ECX), 0x7777);
    assert_eq!(c.reg(EDX), 0xFFFF_FFFF);
    assert_eq!(r32(&mut c, DATA + 0x10), 0xabcd);
    assert_eq!(c.reg(ESI), 0xC);
    assert_eq!(c.reg(EDI), 0xFFFF_0005);
    assert_eq!((c.reg(X86_FS_BASE), c.reg(X86_GS_BASE)), (TIB, DATA));
}

#[test]
fn sixteen_bit_operands() {
    #[rustfmt::skip]
    let code = [
        0xb8, 0x78, 0x56, 0x34, 0x12, // mov eax, 0x12345678
        0xbb, 0x01, 0x00, 0xff, 0xff, // mov ebx, 0xffff0001
        0x66, 0x01, 0xd8, // add ax, bx
        0x89, 0xc1, // mov ecx, eax
        0x66, 0xc7, 0x05, 0x00, 0x00, 0x02, 0x00, 0x00, 0x80, // mov word ptr [0x20000], 0x8000
        0x66, 0xff, 0x0d, 0x00, 0x00, 0x02, 0x00, // dec word ptr [0x20000]
        0x66, 0x50, // push ax
        0x66, 0x5a, // pop dx
        0x68, 0x34, 0x12, 0x00, 0x00, // push 0x1234 (4 bytes)
        0x66, 0x5e, // pop si (2 bytes)
        0x66, 0x98, // cbw
        0x98, // cwde
        0xcc, // int3
    ];
    let mut c = run(&code);
    assert_eq!(c.reg(ECX), 0x12345679);
    assert_eq!(r16(&mut c, DATA), 0x7FFF);
    assert_eq!(flags(&c) & OF, OF, "DEC 0x8000 overflows");
    assert_eq!(c.reg(EDX), 0x5679);
    assert_eq!(c.reg(ESI), 0x1234);
    assert_eq!(c.reg(ESP), STACK_TOP - 2);
    assert_eq!(c.reg(EAX), 0x79);
}

fn div_exit(code: &[u8], div_at: u32, why: u32) {
    let mut c = setup();
    load(&mut c, code);
    assert_eq!(c.run(100), EXIT_ARITH);
    assert_eq!(c.exit_args(), (CODE + div_at, why));
    assert_eq!(c.reg(EIP), CODE + div_at);
    let before = regs(&c);
    // Running again exits again without changes.
    assert_eq!(c.run(100), EXIT_ARITH);
    assert_eq!(regs(&c), before);
}

#[test]
fn divide_errors_leave_everything_unchanged() {
    #[rustfmt::skip]
    let zero = [
        0xb8, 0x64, 0x00, 0x00, 0x00, // mov eax, 100
        0xba, 0x00, 0x00, 0x00, 0x00, // mov edx, 0
        0xb9, 0x00, 0x00, 0x00, 0x00, // mov ecx, 0
        0xf7, 0xf1, // div ecx
    ];
    div_exit(&zero, 0xf, ARITH_DIV_ZERO);
    let mut c = setup();
    load(&mut c, &zero);
    c.run(100);
    assert_eq!((c.reg(EAX), c.reg(EDX), c.reg(ECX)), (100, 0, 0));
    assert_eq!(c.insn_count(), 3);
    #[rustfmt::skip]
    let idiv = [
        0xb8, 0x00, 0x00, 0x00, 0x80, // mov eax, 0x80000000
        0xba, 0xff, 0xff, 0xff, 0xff, // mov edx, 0xffffffff
        0xb9, 0xff, 0xff, 0xff, 0xff, // mov ecx, 0xffffffff
        0xf7, 0xf9, // idiv ecx              (-2^31 / -1)
    ];
    div_exit(&idiv, 0xf, ARITH_OVERFLOW);
    #[rustfmt::skip]
    let div = [
        0xb8, 0x00, 0x00, 0x00, 0x00, // mov eax, 0
        0xba, 0x01, 0x00, 0x00, 0x00, // mov edx, 1
        0xb9, 0x01, 0x00, 0x00, 0x00, // mov ecx, 1
        0xf7, 0xf1, // div ecx               (2^32 / 1)
    ];
    div_exit(&div, 0xf, ARITH_OVERFLOW);
    #[rustfmt::skip]
    let div8 = [
        0x66, 0xb8, 0x00, 0x04, // mov ax, 0x400
        0xb3, 0x02, // mov bl, 2
        0xf6, 0xf3, // div bl                (0x200 does not fit AL)
    ];
    div_exit(&div8, 6, ARITH_OVERFLOW);
    let mut c = setup();
    load(&mut c, &[0xf6, 0xfb]); // idiv bl with BL = 0
    assert_eq!(c.run(10), EXIT_ARITH);
    assert_eq!(c.exit_args(), (CODE, ARITH_DIV_ZERO));
}

#[test]
fn cpuid_reports_a_pentium() {
    #[rustfmt::skip]
    let code = [
        0x31, 0xc0, // xor eax, eax
        0x0f, 0xa2, // cpuid
        0x89, 0xde, // mov esi, ebx
        0x89, 0xcf, // mov edi, ecx
        0x89, 0xd5, // mov ebp, edx
        0xb8, 0x01, 0x00, 0x00, 0x00, // mov eax, 0x1
        0x0f, 0xa2, // cpuid
        0xcc, // int3
    ];
    let c = run(&code);
    let mut vendor = Vec::new();
    for r in [ESI, EBP, EDI] {
        vendor.extend_from_slice(&c.reg(r).to_le_bytes());
    }
    assert_eq!(&vendor, b"GenuineIntel");
    assert_eq!((c.reg(EAX) >> 8) & 0xF, 5, "family 5");
    let fpu_tsc_cx8_cmov = (1 << 0) | (1 << 4) | (1 << 8) | (1 << 15);
    assert_eq!(c.reg(EDX), fpu_tsc_cx8_cmov);
    assert_eq!((c.reg(EBX), c.reg(ECX)), (0, 0));
}

#[test]
fn rdtsc_counts_instructions() {
    let code = [0x90, 0x90, 0x0f, 0x31, 0xcc]; // nop; nop; rdtsc; int3
    let mut c = setup();
    load(&mut c, &code);
    assert_eq!(c.run(100), EXIT_BKPT);
    assert_eq!((c.reg(EAX), c.reg(EDX)), (2, 0));
    assert_eq!(c.insn_count(), 3);
    c.set_reg(EIP, CODE);
    assert_eq!(c.run(100), EXIT_BKPT);
    assert_eq!(c.reg(EAX), 5);
}

#[test]
fn hint_nops_lock_and_rep_ret() {
    #[rustfmt::skip]
    let code = [
        0x90, // nop
        0x0f, 0x1f, 0x04, 0x00, // nop dword ptr [eax + eax]
        0x66, 0x0f, 0x1f, 0x04, 0x00, // nop word ptr [eax + eax]
        0xf3, 0x90, // pause
        0xf0, 0x83, 0x05, 0x00, 0x00, 0x02, 0x00, 0x01, // lock add dword ptr [0x20000], 0x1
        0xf3, 0xc3, // rep ret
    ];
    let mut c = setup();
    load(&mut c, &code);
    w8(&mut c, CODE + 0x100, 0xcc);
    c.set_reg(ESP, STACK_TOP - 4);
    w32(&mut c, STACK_TOP - 4, CODE + 0x100);
    c.set_reg(EAX, 0xDEAD_0000); // the NOPs' memory operands are not accessed
    assert_eq!(c.run(100), EXIT_BKPT);
    assert_eq!(c.exit_args(), (CODE + 0x100, 3));
    assert_eq!(r32(&mut c, DATA), 1);
    assert_eq!(c.insn_count(), 6);
}

#[test]
fn shifts_on_memory_mask_the_count() {
    #[rustfmt::skip]
    let code = [
        0xc7, 0x05, 0x00, 0x00, 0x02, 0x00, 0x81, 0x00, 0x00, 0x00, // mov dword ptr [0x20000], 0x81
        0xb1, 0x21, // mov cl, 33
        0xd3, 0x2d, 0x00, 0x00, 0x02, 0x00, // shr dword ptr [0x20000], cl  (count 1)
        0xd0, 0x15, 0x00, 0x00, 0x02, 0x00, // rcl byte ptr [0x20000], 1
        0xc0, 0x3d, 0x00, 0x00, 0x02, 0x00, 0x07, // sar byte ptr [0x20000], 0x7
        0xcc, // int3
    ];
    let mut c = run(&code);
    assert_eq!(r32(&mut c, DATA), 0xFF);
    assert_eq!(flags(&c) & (CF | SF | ZF), SF);
}

#[test]
fn eflags_register_access() {
    let mut c = setup();
    c.set_reg(EFLAGS, 0xFFFF_FFFF);
    // Reserved bits read 0, bit 1 reads 1.
    assert_eq!(c.reg(EFLAGS), 0x003F_7FD7);
    c.set_reg(EFLAGS, 0);
    assert_eq!(c.reg(EFLAGS), 0x2);
    // Lazily computed flags are materialised on read.
    load(&mut c, &[0x31, 0xc0, 0xcc]); // xor eax, eax; int3
    c.set_reg(EFLAGS, 0x202 | CF | OF);
    assert_eq!(c.run(10), EXIT_BKPT);
    assert_eq!(c.reg(EFLAGS), 0x202 | ZF | PF);
    // CLD/STD and CMC.
    load(&mut c, &[0xfd, 0xf5, 0xcc]); // std; cmc; int3
    assert_eq!(c.run(10), EXIT_BKPT);
    assert_eq!(c.reg(EFLAGS), 0x202 | ZF | PF | DF | CF);
    load(&mut c, &[0xfc, 0xf8, 0xcc]); // cld; clc; int3
    assert_eq!(c.run(10), EXIT_BKPT);
    assert_eq!(c.reg(EFLAGS), 0x202 | ZF | PF);
}
