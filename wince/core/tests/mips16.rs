//! MIPS16e: ALU, loads/stores, extended forms, SAVE/RESTORE, PC-relative operands, jumps with and without delay
//! slots, ISA mode switches with MIPS32 (JALX, JR) and the 64-bit MIPS16 instructions.

#[path = "common/mips.rs"]
mod m;
#[path = "common/mips16.rs"]
mod m16;
use m::{
    A0, A1, A2, A3, CODE, Core, DATA, END, RA, S0, S1, SP, STACK_TOP, T0, T1, TRAP, V0, V1, ZERO, addiu, brk, gpr64,
    jalx, load_at, load16_at, nop, r8, r16, r32, run_to_end, setup, w8, w32,
};
use m16::*;
use wince_core::abi::*;

/// The BREAK code run16 appends.
const STOP: u32 = 63;

fn run16_with(code: &[u16], prep: impl FnOnce(&mut Core)) -> Core {
    let mut c = setup();
    let mut v = code.to_vec();
    v.push(break16(STOP as u16));
    load16_at(&mut c, CODE, &v);
    prep(&mut c);
    let r = c.run(10_000);
    assert_eq!((r, c.exit_args().1), (EXIT_BKPT, STOP), "exit {r} args {:x?} pc {:#x}", c.exit_args(), c.pc());
    c
}

fn is_m16(c: &Core) -> bool {
    c.save_context()[58] & 1 != 0
}

#[test]
fn alu_basics_and_t8_compares() {
    let c = run16_with(
        &[
            li(R_A0, 200),
            addiu8(R_A0, -1),
            li(R_A1, 50),
            rrr(R_V0, R_A0, R_A1, 1), // addu
            rrr(R_V1, R_A1, R_A0, 3), // subu
            cmpi(R_A1, 50),           // t8 = 0
            bteqz(1),
            li(R_A2, 9), // skipped
            sltiu(R_A1, 51),
            movr32(R_A3, 24), // a3 = t8 = 1
            shift(R_S0, R_A0, 3, 0),
            shift(R_S1, R_V1, 0, 3), // sra by 8
            mov32r(9, R_A0),         // t1 = a0
            rria(R_A2, R_A0, -2, false),
        ],
        |_| {},
    );
    assert_eq!(c.reg(A0 as usize), 199);
    assert_eq!(c.reg(V0 as usize), 249);
    assert_eq!(gpr64(&c, V1), (-149i64) as u64);
    assert_eq!(c.reg(A3 as usize), 1);
    assert_eq!(c.reg(S0 as usize), 199 << 3);
    assert_eq!(c.reg(S1 as usize), (-1i32) as u32);
    assert_eq!(c.reg(T1 as usize), 199);
    assert_eq!(c.reg(A2 as usize), 197);
    assert!(is_m16(&c));
    assert_eq!(c.exit_args().0, CODE + 28);
}

#[test]
fn rr_group() {
    let c = run16_with(
        &[
            rr(R_A0, R_A1, 0x02), // slt a0, a1 -> t8 = 0
            movr32(R_V0, 24),
            rr(R_A1, R_A0, 0x02), // t8 = 1
            movr32(R_V1, 24),
            rr(R_S0, R_A1, 0x0b), // neg s0, a1
            rr(R_S1, R_A0, 0x0f), // not s1, a0
            rr(R_A0, R_A1, 0x18), // mult a0, a1
            rr(R_A2, 0, 0x12),    // mflo a2
            rr(R_A3, 4, 0x11),    // seb a3
            rr(R_A0, R_S0, 0x04), // sllv s0, a0
        ],
        |c| {
            c.set_reg(A0 as usize, 7);
            c.set_reg(A1 as usize, (-3i32) as u32);
            c.set_reg(A3 as usize, 0x1ff);
        },
    );
    assert_eq!((c.reg(V0 as usize), c.reg(V1 as usize)), (0, 1));
    assert_eq!(c.reg(S0 as usize), 3 << 7);
    assert_eq!(c.reg(S1 as usize), !7);
    assert_eq!(c.reg(A2 as usize), (-21i32) as u32);
    assert_eq!(gpr64(&c, A3), u64::MAX);
}

#[test]
fn loads_and_stores_scale_offsets() {
    let mut c = run16_with(
        &[
            mem16(0x10, R_A0, R_S0, 1), // lb
            mem16(0x14, R_A1, R_S0, 1), // lbu
            mem16(0x11, R_A2, R_S0, 1), // lh (offset 2)
            mem16(0x15, R_A3, R_S0, 1), // lhu
            mem16(0x13, R_V0, R_S0, 0), // lw
            mem16(0x1b, R_V0, R_S0, 2), // sw (offset 8)
            mem16(0x19, R_V0, R_S0, 6), // sh (offset 12)
            mem16(0x18, R_V0, R_S0, 14), // sb (offset 14)
            swsp(R_V0, 1),
            lwsp(R_V1, 1),
            addiusp(R_S1, 4),
        ],
        |c| {
            c.set_reg(S0 as usize, DATA);
            c.set_reg(SP as usize, STACK_TOP - 0x40);
            w32(c, DATA, 0x8081_8283);
        },
    );
    assert_eq!(gpr64(&c, A0), (-126i64) as u64);
    assert_eq!(c.reg(A1 as usize), 0x82);
    assert_eq!(gpr64(&c, A2), 0xffff_ffff_ffff_8081);
    assert_eq!(c.reg(A3 as usize), 0x8081);
    assert_eq!(r32(&mut c, DATA + 8), 0x8081_8283);
    assert_eq!(r16(&mut c, DATA + 12), 0x8283);
    assert_eq!(r8(&mut c, DATA + 14), 0x83);
    assert_eq!(r32(&mut c, STACK_TOP - 0x3c), 0x8081_8283);
    assert_eq!(c.reg(V1 as usize), 0x8081_8283);
    assert_eq!(c.reg(S1 as usize), STACK_TOP - 0x30);
}

#[test]
fn extended_instructions() {
    let v = (-5000i32 as u32 & 0x7fff) as u16;
    let rria_ext = ((v >> 11) & 0xf) | (((v >> 4) & 0x7f) << 4);
    let mut code = Vec::new();
    code.extend(ext16(li(R_A0, 0), 0x1234));
    code.extend(ext16(addiu8(R_A0, 0), (-1000i16) as u16));
    code.extend(ext16(li(R_A1, 0), 0xffff));
    code.extend(ext16(mem16(0x1b, R_A0, R_S0, 0), 0x0104)); // sw a0, 0x104(s0)
    code.extend(ext16(mem16(0x13, R_A3, R_S0, 0), 0x0104)); // lw a3
    code.extend(ext16(mem16(0x10, R_V1, R_S1, 0), (-0x100i16) as u16)); // lb v1, -0x100(s1)
    code.extend(ext16(b(0), 2));
    code.push(li(R_V0, 1)); // skipped
    code.push(li(R_V0, 2)); // skipped
    code.extend(ext_raw(rria_ext, rria(R_A2, R_A0, (v & 0xf) as i8, false)));
    code.extend(ext16(cmpi(R_A1, 0), 0xffff));
    code.push(movr32(R_S1, 24));
    code.extend(ext16(i8(3, 0), (-16i16) as u16)); // adjsp -16
    let c = run16_with(&code, |c| {
        c.set_reg(S0 as usize, DATA);
        c.set_reg(S1 as usize, DATA + 0x200);
        w8(c, DATA + 0x100, 0x80);
    });
    assert_eq!(c.reg(A0 as usize), 0x1234 - 1000);
    assert_eq!(c.reg(A1 as usize), 0xffff, "LI zero-extends");
    assert_eq!(c.reg(A3 as usize), 0x1234 - 1000);
    assert_eq!(gpr64(&c, V1), (-128i64) as u64);
    assert_eq!(c.reg(V0 as usize), 0);
    assert_eq!(c.reg(A2 as usize), (0x1234 - 1000 - 5000) as u32);
    assert_eq!(c.reg(S1 as usize), 0);
    assert_eq!(c.reg(SP as usize), STACK_TOP - 16);
}

#[test]
fn save_restore_short_form() {
    let sp = STACK_TOP - 0x100;
    let mut c = run16_with(
        &[
            svrs(true, true, true, true, 4),
            li(R_S0, 0),
            li(R_S1, 0),
            mov32r(31, R_S0),
            movr32(R_A0, 29), // a0 = sp after SAVE
            svrs(false, true, true, true, 4),
        ],
        |c| {
            c.set_reg(SP as usize, sp);
            c.set_reg(RA as usize, 0x1111);
            c.set_reg(S0 as usize, 0x2222);
            c.set_reg(S1 as usize, 0x3333);
        },
    );
    assert_eq!(r32(&mut c, sp - 4), 0x1111);
    assert_eq!(r32(&mut c, sp - 8), 0x3333);
    assert_eq!(r32(&mut c, sp - 12), 0x2222);
    assert_eq!(c.reg(A0 as usize), sp - 32);
    assert_eq!((c.reg(RA as usize), c.reg(S0 as usize), c.reg(S1 as usize)), (0x1111, 0x2222, 0x3333));
    assert_eq!(c.reg(SP as usize), sp);
}

#[test]
fn save_restore_extended_with_args_and_extra_statics() {
    let sp = STACK_TOP - 0x100;
    // xsregs = 2 (s2, s3), aregs = 0b1001 (a0, a1 as arguments, a3 static), frame = 3 * 8.
    let ext = (2 << 8) | 9;
    let mut code = Vec::new();
    code.extend(ext_raw(ext, svrs(true, true, true, false, 3)));
    code.extend([li(R_A0, 0), li(R_A3, 0), li(R_S0, 0), mov32r(18, R_A0), mov32r(19, R_A0), mov32r(31, R_A0)]);
    code.push(movr32(R_V0, 29));
    code.extend(ext_raw(ext, svrs(false, true, true, false, 3)));
    let mut c = run16_with(&code, |c| {
        c.set_reg(SP as usize, sp);
        for (r, v) in [(A0, 0xa0), (A1, 0xa1), (A3, 0xa3), (18, 0x52), (19, 0x53), (RA, 0x31), (S0, 0x50)] {
            c.set_reg(r as usize, v);
        }
    });
    let words: Vec<u32> = (0..7).map(|k| r32(&mut c, sp - 20 + 4 * k)).collect();
    // sp-20: a3, sp-16: s0, sp-12: s2, sp-8: s3, sp-4: ra, sp+0: a0, sp+4: a1
    assert_eq!(words, [0xa3, 0x50, 0x52, 0x53, 0x31, 0xa0, 0xa1]);
    assert_eq!(c.reg(V0 as usize), sp - 24);
    assert_eq!(c.reg(SP as usize), sp);
    for (r, v) in [(A3, 0xa3), (18, 0x52), (19, 0x53), (RA, 0x31), (S0, 0x50), (A0, 0)] {
        assert_eq!(c.reg(r as usize), v, "r{r}");
    }
}

#[test]
fn save_fault_changes_nothing() {
    let mut c = setup();
    load16_at(&mut c, CODE, &[svrs(true, true, true, true, 4)]);
    c.set_reg(SP as usize, STACK_TOP - PAGE_SIZE + 8); // s0's slot (sp - 12) is below the stack page
    assert_eq!(c.run(10), EXIT_FAULT);
    assert_eq!(c.exit_args(), (STACK_TOP - PAGE_SIZE - 4, FAULT_WRITE));
    assert_eq!(c.reg(SP as usize), STACK_TOP - PAGE_SIZE + 8);
    assert_eq!(r32(&mut c, STACK_TOP - PAGE_SIZE + 4), 0, "ra not stored");
}

#[test]
fn pc_relative_operands() {
    let mut c = setup();
    load16_at(&mut c, CODE, &[lwpc(R_A0, 2), addiupc(R_A1, 1), break16(STOP as u16), NOP16, 0xbeef, 0xdead]);
    assert_eq!(c.run(100), EXIT_BKPT);
    assert_eq!(gpr64(&c, A0), 0xffff_ffff_dead_beef);
    assert_eq!(c.reg(A1 as usize), CODE + 4);
    // In a delay slot the base is the jump's address.
    let mut c = setup();
    load16_at(&mut c, CODE, &[NOP16, jalr(R_A2), addiupc(R_A1, 0)]);
    load16_at(&mut c, CODE + 0x40, &[break16(STOP as u16)]);
    c.branch_to(CODE | 1);
    c.set_reg(A2 as usize, (CODE + 0x40) | 1);
    assert_eq!(c.run(100), EXIT_BKPT);
    assert_eq!(c.reg(A1 as usize), CODE);
    assert_eq!(c.reg(RA as usize), (CODE + 6) | 1);
}

#[test]
fn jal_and_jr_ra_within_mips16() {
    let f = CODE + 0x40;
    let mut c = setup();
    let [h0, h1] = jal16(f, false);
    load16_at(&mut c, f, &[li(R_V0, 42), jr_ra(), NOP16]);
    load16_at(&mut c, CODE, &[h0, h1, li(R_A1, 1), break16(STOP as u16)]);
    assert_eq!(c.run(100), EXIT_BKPT);
    assert_eq!(c.exit_args(), (CODE + 6, STOP));
    assert_eq!(c.reg(RA as usize), (CODE + 6) | 1);
    assert_eq!((c.reg(V0 as usize), c.reg(A1 as usize)), (42, 1));
}

#[test]
fn jalx_from_mips32_and_jr_back() {
    let f16 = CODE + 0x100;
    let mut c = setup();
    load16_at(&mut c, f16, &[li(R_A0, 5), jr_ra(), li(R_A1, 7)]);
    load_at(&mut c, CODE, &[jalx(f16), nop(), addiu(T0, A0, 1), brk(END)]);
    run_to_end(&mut c);
    assert_eq!(c.reg(RA as usize), CODE + 8);
    assert_eq!((c.reg(A0 as usize), c.reg(A1 as usize), c.reg(T0 as usize)), (5, 7, 6));
    assert!(!is_m16(&c));
}

#[test]
fn jalx_from_mips16_and_jr_back_from_mips32() {
    let f32 = CODE + 0x80;
    let mut c = setup();
    load_at(&mut c, f32, &[addiu(V0, ZERO, 9), m::jr(RA), nop()]);
    let [h0, h1] = jal16(f32, true);
    load16_at(&mut c, CODE, &[h0, h1, NOP16, break16(STOP as u16)]);
    assert_eq!(c.run(100), EXIT_BKPT);
    assert_eq!(c.exit_args(), (CODE + 6, STOP));
    assert_eq!(c.reg(V0 as usize), 9);
    assert!(is_m16(&c));
}

#[test]
fn jr_from_mips32_with_bit0_enters_mips16() {
    let mut c = setup();
    load16_at(&mut c, CODE + 0x40, &[li(R_V1, 3), break16(STOP as u16)]);
    load_at(&mut c, CODE, &[m::jr(T0), nop()]);
    c.set_reg(T0 as usize, (CODE + 0x40) | 1);
    assert_eq!(c.run(100), EXIT_BKPT);
    assert_eq!(c.reg(V1 as usize), 3);
}

#[test]
fn compact_jumps_have_no_delay_slot() {
    let mut c = setup();
    load16_at(&mut c, CODE + 0x40, &[li(R_V1, 2), rr(0, 5, 0) /* jrc ra */, li(R_V1, 9)]);
    load16_at(&mut c, CODE, &[jalrc(R_A2), break16(STOP as u16), li(R_V0, 1)]);
    c.set_reg(A2 as usize, (CODE + 0x40) | 1);
    assert_eq!(c.run(100), EXIT_BKPT);
    assert_eq!(c.exit_args().0, CODE + 2);
    assert_eq!(c.reg(RA as usize), (CODE + 2) | 1);
    assert_eq!((c.reg(V0 as usize), c.reg(V1 as usize)), (0, 2));
}

#[test]
fn delay_slot_fault_leaves_jump_unexecuted() {
    let mut c = setup();
    load16_at(&mut c, CODE, &[NOP16, jalr(R_A2), mem16(0x13, R_A0, R_S0, 0)]);
    c.set_reg(A2 as usize, (CODE + 0x40) | 1);
    c.set_reg(S0 as usize, 0x0060_0000);
    c.set_reg(RA as usize, 0x77);
    assert_eq!(c.run(100), EXIT_FAULT);
    assert_eq!(c.exit_args(), (0x0060_0000, 0));
    assert_eq!((c.pc(), c.reg(RA as usize)), (CODE + 2, 0x77));
    assert!(is_m16(&c));
}

#[test]
fn extended_instruction_or_branch_in_delay_slot_is_undefined() {
    let mut c = setup();
    let [e, i] = ext16(li(R_A0, 0), 0x1234);
    load16_at(&mut c, CODE, &[jr(R_A2), e, i]);
    c.set_reg(A2 as usize, (CODE + 0x40) | 1);
    assert_eq!(c.run(100), EXIT_UNDEF);
    assert_eq!((c.exit_args(), c.pc()), ((CODE + 2, e as u32), CODE));
    let mut c = setup();
    load16_at(&mut c, CODE, &[jr(R_A2), b(4)]);
    assert_eq!(c.run(100), EXIT_UNDEF);
    assert_eq!(c.pc(), CODE);
}

#[test]
fn jump_to_trap_page_from_mips16() {
    let mut c = setup();
    load16_at(&mut c, CODE, &[NOP16, jalr(R_A2), NOP16, break16(STOP as u16)]);
    c.set_reg(A2 as usize, (TRAP + 0x10) | 1);
    assert_eq!(c.run(100), EXIT_TRAP);
    assert_eq!((c.exit_args(), c.pc()), ((TRAP + 0x10, 0), TRAP + 0x10));
    let ra = c.reg(RA as usize);
    assert_eq!(ra, (CODE + 6) | 1);
    // The HLE returns like JR ra.
    c.branch_to(ra);
    assert_eq!(c.run(100), EXIT_BKPT);
    assert_eq!(c.exit_args(), (CODE + 6, STOP));
}

#[test]
fn branches_without_delay_slot() {
    let c = run16_with(
        &[
            beqz(R_A0, 1),
            li(R_V0, 1), // skipped: a0 == 0
            bnez(R_A0, 1),
            li(R_V1, 1), // runs
            b(1),
            li(R_S0, 1), // skipped
            li(R_S1, 1),
        ],
        |_| {},
    );
    assert_eq!((c.reg(V0 as usize), c.reg(V1 as usize), c.reg(S0 as usize), c.reg(S1 as usize)), (0, 1, 0, 1));
}

#[test]
fn mips16_64_bit_instructions() {
    let sa40 = (8 << 6) | (1 << 5);
    let mut code = vec![li(R_A0, 1), shift(R_A1, R_A0, 0, 1)];
    code.extend(ext_raw(sa40, shift(R_A2, R_A0, 0, 1)));
    code.extend([
        rria(R_A3, R_A2, -1, true),
        mem16(0x0f, R_A3, R_S0, 1), // sd a3, 8(s0)
        mem16(0x07, R_V0, R_S0, 1), // ld v0, 8(s0)
        i64op(5, R_V1, 0x1f),       // daddiu v1, -1
        rrr(R_S1, R_A2, R_A2, 0),   // daddu s1 = 2^41
        rr(1, R_S1, 0x08),          // dsrl s1, 1
    ]);
    let c = run16_with(&code, |c| c.set_reg(S0 as usize, DATA));
    assert_eq!(gpr64(&c, A1), 256);
    assert_eq!(gpr64(&c, A2), 1 << 40);
    assert_eq!(gpr64(&c, A3), (1 << 40) - 1);
    assert_eq!(gpr64(&c, V0), (1 << 40) - 1);
    assert_eq!(gpr64(&c, V1), u64::MAX);
    assert_eq!(gpr64(&c, S1), 1 << 40);
}

#[test]
fn break_and_breakpoint_in_mips16() {
    let mut c = setup();
    load16_at(&mut c, CODE, &[NOP16, li(R_A0, 1), break16(17)]);
    c.set_breakpoint(CODE + 2);
    assert_eq!(c.run(100), EXIT_BREAKPOINT);
    assert_eq!(c.pc(), CODE + 2);
    assert_eq!(c.run(100), EXIT_BKPT);
    assert_eq!(c.exit_args(), (CODE + 4, 17));
    assert_eq!(c.reg(A0 as usize), 1);
}
