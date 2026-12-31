//! x86: ModRM/SIB addressing, the stack (PUSH/POP/CALL/RET/PUSHAD/POPFD/ENTER/LEAVE/POP r/m), indirect branches,
//! LOOP/JECXZ, and every Jcc/SETcc/CMOVcc condition against every flag combination.

#[path = "common/x86.rs"]
mod x86h;
use x86h::*;

#[test]
fn initial_state() {
    let c = Core::with_arch(ARCH_X86);
    assert_eq!(c.reg(EFLAGS), 0x202);
    assert_eq!(c.arch(), ARCH_X86);
    for i in 0..=EIP {
        assert_eq!(c.reg(i), 0);
    }
    assert_eq!(c.reg(99), 0);
}

#[test]
fn addressing_modes() {
    #[rustfmt::skip]
    let code = [
        0xbb, 0x00, 0x00, 0x02, 0x00, // mov ebx, 0x20000
        0xbe, 0x04, 0x00, 0x00, 0x00, // mov esi, 0x4
        0xc7, 0x03, 0x11, 0x11, 0x11, 0x11, // mov dword ptr [ebx], 0x11111111
        0xc7, 0x43, 0x08, 0x22, 0x22, 0x22, 0x22, // mov dword ptr [ebx + 0x8], 0x22222222
        0xc7, 0x83, 0x00, 0x01, 0x00, 0x00, 0x33, 0x33, 0x33, 0x33, // mov dword ptr [ebx + 0x100], 0x33333333
        0xc7, 0x44, 0xb3, 0x10, 0x44, 0x44, 0x44, 0x44, // mov dword ptr [ebx + 4*esi + 0x10], 0x44444444
        0xc7, 0x04, 0xf5, 0x00, 0x02, 0x02, 0x00, 0x55, 0x55, 0x55, 0x55, // mov dword ptr [8*esi + 0x20200], 0x55555555
        0x3e, 0xc7, 0x05, 0x00, 0x03, 0x02, 0x00, 0x66, 0x66, 0x66, 0x66, // mov dword ptr ds:[0x20300], 0x66666666
        0xbd, 0x00, 0x01, 0x02, 0x00, // mov ebp, 0x20100
        0x8b, 0x45, 0x00, // mov eax, dword ptr [ebp]
        0x8b, 0x0c, 0x73, // mov ecx, dword ptr [ebx + 2*esi]
        0x68, 0x77, 0x77, 0x77, 0x77, // push 0x77777777
        0x8b, 0x14, 0x24, // mov edx, dword ptr [esp]
        0x8b, 0x7c, 0x34, 0xfc, // mov edi, dword ptr [esp + esi - 0x4]
        0x5f, // pop edi
        0x8d, 0x7c, 0x73, 0x7f, // lea edi, [ebx + 2*esi + 0x7f]
        0x8d, 0x34, 0xf6, // lea esi, [esi + 8*esi]
        0xcc, // int3
    ];
    let mut c = run(&code);
    for (a, v) in [
        (0x20000, 0x11111111),
        (0x20008, 0x22222222),
        (0x20100, 0x33333333),
        (0x20020, 0x44444444),
        (0x20220, 0x55555555),
        (0x20300, 0x66666666),
    ] {
        assert_eq!(r32(&mut c, a), v, "{a:#x}");
    }
    assert_eq!(c.reg(EAX), 0x33333333);
    assert_eq!(c.reg(ECX), 0x22222222);
    assert_eq!(c.reg(EDX), 0x77777777);
    assert_eq!(c.reg(EDI), 0x20087);
    assert_eq!(c.reg(ESI), 36);
    assert_eq!(c.reg(ESP), STACK_TOP);
    assert_eq!(c.exit_args(), (CODE + code.len() as u32 - 1, 3));
    assert_eq!(c.reg(EIP), CODE + code.len() as u32 - 1);
}

#[test]
fn push_pop_call_ret() {
    #[rustfmt::skip]
    let code = [
        0xb8, 0x78, 0x56, 0x34, 0x12, // mov eax, 0x12345678
        0x50, // push eax
        0x6a, 0x10, // push 0x10
        0x6a, 0xfe, // push -0x2
        0x5b, // pop ebx
        0x59, // pop ecx
        0x5a, // pop edx
        0xe8, 0x0a, 0x00, 0x00, 0x00, // call f (+0x1c)
        0xbe, 0x01, 0x00, 0x00, 0x00, // mov esi, 0x1
        0x89, 0xe5, // mov ebp, esp
        0x54, // push esp
        0x5f, // pop edi
        0xcc, // int3
        0x8b, 0x04, 0x24, // f: mov eax, dword ptr [esp]
        0xc3, // ret
    ];
    let c = run(&code);
    assert_eq!(c.reg(EBX), 0xFFFF_FFFE);
    assert_eq!(c.reg(ECX), 0x10);
    assert_eq!(c.reg(EDX), 0x12345678);
    assert_eq!(c.reg(EAX), CODE + 0x12, "return address");
    assert_eq!(c.reg(ESI), 1);
    assert_eq!(c.reg(EDI), STACK_TOP, "PUSH ESP pushes the old value");
    assert_eq!(c.reg(ESP), STACK_TOP);
}

#[test]
fn indirect_call_jmp_and_ret_imm() {
    #[rustfmt::skip]
    let code = [
        0xe8, 0x00, 0x00, 0x00, 0x00, // 0x00: call base
        0x5d, // 0x05: base: pop ebp
        0x8d, 0x85, 0x23, 0x00, 0x00, 0x00, // 0x06: lea eax, [ebp + 0x23]  (g)
        0xa3, 0x00, 0x00, 0x02, 0x00, // 0x0c: mov dword ptr [0x20000], eax
        0x8d, 0x85, 0x29, 0x00, 0x00, 0x00, // 0x11: lea eax, [ebp + 0x29]  (h)
        0xff, 0x15, 0x00, 0x00, 0x02, 0x00, // 0x17: call dword ptr [0x20000]
        0xff, 0xd0, // 0x1d: call eax
        0x8d, 0x8d, 0x31, 0x00, 0x00, 0x00, // 0x1f: lea ecx, [ebp + 0x31]  (k)
        0xff, 0xe1, // 0x25: jmp ecx
        0xcc, // 0x27: int3 (not reached)
        0xbb, 0x01, 0x00, 0x00, 0x00, // 0x28: g: mov ebx, 0x1
        0xc3, // 0x2d: ret
        0xba, 0x02, 0x00, 0x00, 0x00, // 0x2e: h: mov edx, 0x2
        0xc2, 0x00, 0x00, // 0x33: ret 0x0
        0x6a, 0x08, // 0x36: k: push 0x8
        0xe8, 0x01, 0x00, 0x00, 0x00, // 0x38: call m
        0xcc, // 0x3d: int3
        0x8b, 0x74, 0x24, 0x04, // 0x3e: m: mov esi, dword ptr [esp + 0x4]
        0xc2, 0x04, 0x00, // 0x42: ret 0x4
    ];
    let c = run(&code);
    assert_eq!((c.reg(EBX), c.reg(EDX), c.reg(ESI)), (1, 2, 8));
    assert_eq!(c.reg(EBP), CODE + 5);
    assert_eq!(c.exit_args().0, CODE + 0x3d);
    assert_eq!(c.reg(ESP), STACK_TOP, "RET 4 released the argument");
}

#[test]
fn pushad_popad_pushfd_popfd() {
    #[rustfmt::skip]
    let code = [
        0xb8, 0x01, 0x00, 0x00, 0x00, // mov eax, 0x1
        0xb9, 0x02, 0x00, 0x00, 0x00, // mov ecx, 0x2
        0xba, 0x03, 0x00, 0x00, 0x00, // mov edx, 0x3
        0xbb, 0x04, 0x00, 0x00, 0x00, // mov ebx, 0x4
        0xbd, 0x06, 0x00, 0x00, 0x00, // mov ebp, 0x6
        0xbe, 0x07, 0x00, 0x00, 0x00, // mov esi, 0x7
        0xbf, 0x08, 0x00, 0x00, 0x00, // mov edi, 0x8
        0x60, // pushad
        0x8b, 0x44, 0x24, 0x0c, // mov eax, dword ptr [esp + 0xc]   (the saved ESP)
        0xc7, 0x04, 0x24, 0x88, 0x00, 0x00, 0x00, // mov dword ptr [esp], 0x88   (EDI slot)
        0xc7, 0x44, 0x24, 0x1c, 0x11, 0x00, 0x00, 0x00, // mov dword ptr [esp + 0x1c], 0x11   (EAX slot)
        0x61, // popad
        0x68, 0xd5, 0x08, 0x00, 0x00, // push 0x8d5
        0x9d, // popfd
        0x9c, // pushfd
        0x5b, // pop ebx
        0x6a, 0x00, // push 0x0
        0x9d, // popfd
        0x9c, // pushfd
        0x5a, // pop edx
        0xcc, // int3
    ];
    let mut c = setup();
    load(&mut c, &code);
    assert_eq!(c.run(9), EXIT_BUDGET);
    assert_eq!(c.reg(EAX), STACK_TOP, "PUSHAD stores the original ESP");
    assert_eq!(c.run(1000), EXIT_BKPT);
    assert_eq!(c.reg(EDI), 0x88);
    assert_eq!(c.reg(ESI), 7);
    assert_eq!(c.reg(EBP), 6);
    assert_eq!(c.reg(ECX), 2);
    assert_eq!(c.reg(EAX), 0x11);
    assert_eq!(c.reg(EBX), 0x8d5 | 0x202, "POPFD loads all arithmetic flags, IF and bit 1 stay");
    assert_eq!(c.reg(EDX), 0x202);
    assert_eq!(c.reg(ESP), STACK_TOP);
}

#[test]
fn enter_leave() {
    #[rustfmt::skip]
    let code = [
        0xbd, 0xf0, 0xff, 0x02, 0x00, // mov ebp, 0x2fff0
        0xc8, 0x10, 0x00, 0x00, // enter 0x10, 0x0
        0xc7, 0x45, 0xfc, 0x34, 0x12, 0x00, 0x00, // mov dword ptr [ebp - 0x4], 0x1234
        0x89, 0xe8, // mov eax, ebp
        0x89, 0xe1, // mov ecx, esp
        0xc9, // leave
        0x89, 0xea, // mov edx, ebp
        0x89, 0xe3, // mov ebx, esp
        0xcc, // int3
    ];
    let mut c = run(&code);
    assert_eq!((c.reg(EAX), c.reg(ECX)), (0x2fffc, 0x2ffec));
    assert_eq!((c.reg(EDX), c.reg(EBX)), (0x2fff0, STACK_TOP));
    assert_eq!(r32(&mut c, 0x2fffc), 0x2fff0);
    assert_eq!(r32(&mut c, 0x2fff8), 0x1234);

    #[rustfmt::skip]
    let nested = [
        0xbd, 0x00, 0xff, 0x02, 0x00, // mov ebp, 0x2ff00
        0xc7, 0x45, 0xfc, 0xaa, 0xaa, 0x00, 0x00, // mov dword ptr [ebp - 0x4], 0xaaaa
        0xc7, 0x45, 0xf8, 0xbb, 0xbb, 0x00, 0x00, // mov dword ptr [ebp - 0x8], 0xbbbb
        0xc8, 0x08, 0x00, 0x03, // enter 0x8, 0x3
        0x8b, 0x44, 0x24, 0x08, // mov eax, dword ptr [esp + 0x8]
        0x8b, 0x4c, 0x24, 0x0c, // mov ecx, dword ptr [esp + 0xc]
        0x8b, 0x54, 0x24, 0x10, // mov edx, dword ptr [esp + 0x10]
        0x8b, 0x5c, 0x24, 0x14, // mov ebx, dword ptr [esp + 0x14]
        0x89, 0xee, // mov esi, ebp
        0x89, 0xe7, // mov edi, esp
        0xcc, // int3
    ];
    let c = run(&nested);
    // Frame: old EBP, two outer frame pointers copied from the old frame, the new frame pointer, 8 bytes locals.
    assert_eq!(c.reg(EAX), 0x2fffc);
    assert_eq!(c.reg(ECX), 0xbbbb);
    assert_eq!(c.reg(EDX), 0xaaaa);
    assert_eq!(c.reg(EBX), 0x2ff00);
    assert_eq!(c.reg(ESI), 0x2fffc);
    assert_eq!(c.reg(EDI), 0x2ffe8);
}

#[test]
fn pop_to_memory_uses_incremented_esp() {
    #[rustfmt::skip]
    let code = [
        0xb8, 0x55, 0x55, 0x00, 0x00, // mov eax, 0x5555
        0x50, // push eax
        0x68, 0xf8, 0xff, 0x02, 0x00, // push 0x2fff8
        0x8f, 0x04, 0x24, // pop dword ptr [esp]
        0x5b, // pop ebx
        0x68, 0x99, 0x99, 0x00, 0x00, // push 0x9999
        0x8f, 0x05, 0x00, 0x00, 0x02, 0x00, // pop dword ptr [0x20000]
        0xff, 0x35, 0x00, 0x00, 0x02, 0x00, // push dword ptr [0x20000]
        0x59, // pop ecx
        0xcc, // int3
    ];
    let mut c = run(&code);
    assert_eq!(c.reg(EBX), 0x2fff8);
    assert_eq!(c.reg(ECX), 0x9999);
    assert_eq!(r32(&mut c, DATA), 0x9999);
    assert_eq!(c.reg(ESP), STACK_TOP);
}

#[test]
fn loop_loopne_jecxz() {
    #[rustfmt::skip]
    let code = [
        0x31, 0xc0, // xor eax, eax
        0xb9, 0x05, 0x00, 0x00, 0x00, // mov ecx, 0x5
        0x40, // l1: inc eax
        0xe2, 0xfd, // loop l1
        0x89, 0xcb, // mov ebx, ecx
        0xb9, 0x0a, 0x00, 0x00, 0x00, // mov ecx, 0xa
        0x31, 0xd2, // xor edx, edx
        0x42, // l2: inc edx
        0x83, 0xfa, 0x03, // cmp edx, 0x3
        0xe0, 0xfa, // loopne l2
        0x89, 0xce, // mov esi, ecx
        0x31, 0xc9, // xor ecx, ecx
        0xe3, 0x05, // jecxz l3
        0xbf, 0x01, 0x00, 0x00, 0x00, // mov edi, 0x1
        0xcc, // l3: int3
    ];
    let c = run(&code);
    assert_eq!((c.reg(EAX), c.reg(EBX)), (5, 0));
    assert_eq!((c.reg(EDX), c.reg(ESI)), (3, 7));
    assert_eq!(c.reg(EDI), 0, "JECXZ jumped");
}

/// EFLAGS combinations covering every condition: each of CF, ZF, SF, OF, PF alone, and mixes.
const FLAG_SETS: [u32; 12] = [
    0,
    CF,
    ZF,
    SF,
    OF,
    PF,
    CF | ZF,
    SF | OF,
    ZF | SF,
    ZF | OF,
    CF | SF | PF,
    CF | ZF | SF | OF | PF,
];

/// The condition cc (0..15) evaluated by the SDM's definition.
fn cond(cc: u32, f: u32) -> bool {
    let (c, z, s, o, p) = (f & CF != 0, f & ZF != 0, f & SF != 0, f & OF != 0, f & PF != 0);
    let r = match cc >> 1 {
        0 => o,
        1 => c,
        2 => z,
        3 => c || z,
        4 => s,
        5 => p,
        6 => s != o,
        _ => z || s != o,
    };
    r != (cc & 1 != 0)
}

#[test]
fn jcc_setcc_cmovcc_every_condition() {
    for cc in 0..16u32 {
        for &f in &FLAG_SETS {
            let want = cond(cc, f);
            let pf = |c: &mut Core| c.set_reg(EFLAGS, f | 0x202);
            // jcc rel8 over "inc eax"; then jcc rel32 over "inc ecx"; setcc dl; cmovcc ebx, esi.
            #[rustfmt::skip]
            let code = [
                0x70 + cc as u8, 0x01, // jcc +1
                0x40, // inc eax
                0x0f, 0x80 + cc as u8, 0x01, 0x00, 0x00, 0x00, // jcc +1 (rel32)
                0x41, // inc ecx
                0x0f, 0x90 + cc as u8, 0xc2, // setcc dl
                0x0f, 0x40 + cc as u8, 0xde, // cmovcc ebx, esi
                0xcc, // int3
            ];
            let mut c = setup();
            load(&mut c, &code);
            pf(&mut c);
            c.set_reg(EDX, 0xFFFF_FF55);
            c.set_reg(EBX, 1);
            c.set_reg(ESI, 2);
            assert_eq!(c.run(100), EXIT_BKPT);
            // INC changes the flags it sets, but not CF, and the jcc after it sees the INC's flags; so only
            // check the first jcc directly and use the rel32 one when the first was taken (flags unchanged).
            assert_eq!(c.reg(EAX), (!want) as u32, "jcc rel8 cc={cc:x} flags={f:#x}");
            if want {
                assert_eq!(c.reg(ECX), 0, "jcc rel32 cc={cc:x} flags={f:#x}");
                assert_eq!(c.reg(EDX), 0xFFFF_FF01, "setcc cc={cc:x}");
                assert_eq!(c.reg(EBX), 2, "cmovcc cc={cc:x}");
            }
            // Flags preserved: run the setcc/cmovcc alone.
            let mut c = setup();
            load(&mut c, &code[10..]);
            pf(&mut c);
            c.set_reg(EDX, 0xFFFF_FF55);
            c.set_reg(EBX, 1);
            c.set_reg(ESI, 2);
            assert_eq!(c.run(100), EXIT_BKPT);
            assert_eq!(c.reg(EDX), 0xFFFF_FF00 | want as u32, "setcc cc={cc:x} flags={f:#x}");
            assert_eq!(c.reg(EBX), if want { 2 } else { 1 }, "cmovcc cc={cc:x} flags={f:#x}");
            assert_eq!(c.reg(EFLAGS) & ARITH, f);
        }
    }
}

#[test]
fn jcc_backward_and_jmp_forms() {
    #[rustfmt::skip]
    let code = [
        0xb9, 0x03, 0x00, 0x00, 0x00, // mov ecx, 3
        0x40, // l: inc eax
        0x49, // dec ecx
        0x75, 0xfc, // jnz l
        0xe9, 0x02, 0x00, 0x00, 0x00, // jmp +2 (rel32)
        0x43, // inc ebx (skipped)
        0x43, // inc ebx (skipped)
        0xeb, 0x01, // jmp +1
        0x43, // inc ebx (skipped)
        0xcc, // int3
    ];
    let c = run(&code);
    assert_eq!((c.reg(EAX), c.reg(ECX), c.reg(EBX)), (3, 0, 0));
}
