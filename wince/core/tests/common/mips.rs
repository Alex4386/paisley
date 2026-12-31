//! MIPS test helpers: a guest memory layout, memory access through the page table, 64-bit state via the context,
//! and instruction encoders for MIPS32/MIPS IV, CP1 and MIPS16e. Included with `#[path]` by the tests/mips*.rs files.
#![allow(dead_code)]

pub use wince_core::Core;
pub use wince_core::abi::*;

pub const CODE: u32 = 0x0001_0000;
pub const DATA: u32 = 0x0002_0000;
pub const STACK_TOP: u32 = 0x0003_0000;
pub const RO: u32 = 0x0004_0000;
pub const TRAP: u32 = 0xF000_0000;
/// Page of the Windows CE implicit kernel calls (0xFFFFFC02 - n * 4).
pub const KPAGE: u32 = 0xFFFF_F000;
/// The BREAK code run_code appends.
pub const END: u32 = 0x3ff;

// o32 register numbers.
pub const ZERO: u32 = 0;
pub const AT: u32 = 1;
pub const V0: u32 = 2;
pub const V1: u32 = 3;
pub const A0: u32 = 4;
pub const A1: u32 = 5;
pub const A2: u32 = 6;
pub const A3: u32 = 7;
pub const T0: u32 = 8;
pub const T1: u32 = 9;
pub const T2: u32 = 10;
pub const T3: u32 = 11;
pub const S0: u32 = 16;
pub const S1: u32 = 17;
pub const S2: u32 = 18;
pub const T8: u32 = 24;
pub const T9: u32 = 25;
pub const SP: u32 = 29;
pub const FP: u32 = 30;
pub const RA: u32 = 31;

pub fn map(c: &mut Core, addr: u32, pages: u32, flags: u32) {
    for i in 0..pages {
        let f = c.alloc_frame();
        assert_ne!(f, 0);
        c.set_pte(addr + i * PAGE_SIZE, f | flags);
    }
}

fn host(c: &mut Core, addr: u32, len: usize) -> &mut [u8] {
    let pte = c.pte(addr);
    assert!(pte & PTE_PRESENT != 0, "test helper: {addr:#x} not mapped");
    c.host_slice((pte & PTE_FRAME_MASK) + (addr & PAGE_MASK), len)
}

pub fn w8(c: &mut Core, addr: u32, v: u8) {
    host(c, addr, 1)[0] = v;
}
pub fn w16(c: &mut Core, addr: u32, v: u16) {
    host(c, addr, 2).copy_from_slice(&v.to_le_bytes());
}
pub fn w32(c: &mut Core, addr: u32, v: u32) {
    host(c, addr, 4).copy_from_slice(&v.to_le_bytes());
}
pub fn w64(c: &mut Core, addr: u32, v: u64) {
    host(c, addr, 8).copy_from_slice(&v.to_le_bytes());
}
pub fn r8(c: &mut Core, addr: u32) -> u8 {
    host(c, addr, 1)[0]
}
pub fn r16(c: &mut Core, addr: u32) -> u16 {
    u16::from_le_bytes(host(c, addr, 2).try_into().unwrap())
}
pub fn r32(c: &mut Core, addr: u32) -> u32 {
    u32::from_le_bytes(host(c, addr, 4).try_into().unwrap())
}
pub fn r64(c: &mut Core, addr: u32) -> u64 {
    u64::from_le_bytes(host(c, addr, 8).try_into().unwrap())
}

/// A MIPS core with code (2 pages RWX) at CODE, data (2 pages RW) at DATA, a stack page below STACK_TOP, a
/// read-only page at RO and trap pages at TRAP and KPAGE.
pub fn setup() -> Core {
    let mut c = Core::with_arch(ARCH_MIPS);
    map(&mut c, CODE, 2, PTE_PRESENT | PTE_WRITE | PTE_EXEC);
    map(&mut c, DATA, 2, PTE_PRESENT | PTE_WRITE);
    map(&mut c, STACK_TOP - PAGE_SIZE, 1, PTE_PRESENT | PTE_WRITE);
    map(&mut c, RO, 1, PTE_PRESENT);
    c.set_pte(TRAP, PTE_TRAP);
    c.set_pte(KPAGE, PTE_TRAP);
    c.set_reg(SP as usize, STACK_TOP);
    c
}

/// Loads MIPS32 code at addr and points PC at it in MIPS32 mode.
pub fn load_at(c: &mut Core, addr: u32, code: &[u32]) {
    for (i, &w) in code.iter().enumerate() {
        w32(c, addr + 4 * i as u32, w);
    }
    c.branch_to(addr);
}

/// Loads MIPS16e code at addr and points PC at it in MIPS16e mode.
pub fn load16_at(c: &mut Core, addr: u32, code: &[u16]) {
    for (i, &h) in code.iter().enumerate() {
        w16(c, addr + 2 * i as u32, h);
    }
    c.branch_to(addr | 1);
}

/// Runs until an exit; asserts it is the BREAK END and returns the core.
pub fn run_to_end(c: &mut Core) {
    let r = c.run(10_000);
    assert_eq!((r, c.exit_args().1), (EXIT_BKPT, END), "exit {r} args {:x?} pc {:#x}", c.exit_args(), c.pc());
}

/// Runs `code` + BREAK END on a fresh core prepared by `prep`.
pub fn run_with(code: &[u32], prep: impl FnOnce(&mut Core)) -> Core {
    let mut c = setup();
    let mut v = code.to_vec();
    v.push(brk(END));
    load_at(&mut c, CODE, &v);
    prep(&mut c);
    run_to_end(&mut c);
    c
}

pub fn run_code(code: &[u32]) -> Core {
    run_with(code, |_| {})
}

// ───────────── 64-bit state through the context ─────────────

fn ctx_gpr(i: usize) -> usize {
    if i < 26 { 2 * (i - 1) } else { 2 * (i - 3) }
}
pub fn gpr64(c: &Core, i: u32) -> u64 {
    if i == 0 {
        return 0;
    }
    let w = c.save_context();
    let k = ctx_gpr(i as usize);
    w[k] as u64 | (w[k + 1] as u64) << 32
}
pub fn set_gpr64(c: &mut Core, i: u32, v: u64) {
    let mut w = c.save_context();
    let k = ctx_gpr(i as usize);
    w[k] = v as u32;
    w[k + 1] = (v >> 32) as u32;
    c.restore_context(&w);
}
pub fn hi64(c: &Core) -> u64 {
    let w = c.save_context();
    w[60] as u64 | (w[61] as u64) << 32
}
pub fn lo64(c: &Core) -> u64 {
    let w = c.save_context();
    w[62] as u64 | (w[63] as u64) << 32
}
pub fn fcsr(c: &Core) -> u32 {
    c.save_context()[59] & !(1 << 18)
}
pub fn set_fcsr(c: &mut Core, v: u32) {
    let mut w = c.save_context();
    w[59] = (w[59] & (1 << 18)) | v;
    c.restore_context(&w);
}
/// Status.FR through the context's FCSR word bit 18.
pub fn set_fr(c: &mut Core, fr: bool) {
    let mut w = c.save_context();
    w[59] = (w[59] & !(1 << 18)) | if fr { 1 << 18 } else { 0 };
    c.restore_context(&w);
}

// ───────────── MIPS32 / MIPS IV encoders ─────────────

pub fn r_type(op: u32, rs: u32, rt: u32, rd: u32, sa: u32, funct: u32) -> u32 {
    (op << 26) | (rs << 21) | (rt << 16) | (rd << 11) | (sa << 6) | funct
}
pub fn i_type(op: u32, rs: u32, rt: u32, imm: i32) -> u32 {
    (op << 26) | (rs << 21) | (rt << 16) | (imm as u32 & 0xffff)
}
pub fn special(funct: u32, rs: u32, rt: u32, rd: u32, sa: u32) -> u32 {
    r_type(0, rs, rt, rd, sa, funct)
}
pub fn nop() -> u32 {
    0
}
pub fn sll(rd: u32, rt: u32, sa: u32) -> u32 {
    special(0x00, 0, rt, rd, sa)
}
pub fn srl(rd: u32, rt: u32, sa: u32) -> u32 {
    special(0x02, 0, rt, rd, sa)
}
pub fn sra(rd: u32, rt: u32, sa: u32) -> u32 {
    special(0x03, 0, rt, rd, sa)
}
pub fn sllv(rd: u32, rt: u32, rs: u32) -> u32 {
    special(0x04, rs, rt, rd, 0)
}
pub fn srlv(rd: u32, rt: u32, rs: u32) -> u32 {
    special(0x06, rs, rt, rd, 0)
}
pub fn srav(rd: u32, rt: u32, rs: u32) -> u32 {
    special(0x07, rs, rt, rd, 0)
}
pub fn jr(rs: u32) -> u32 {
    special(0x08, rs, 0, 0, 0)
}
pub fn jalr(rd: u32, rs: u32) -> u32 {
    special(0x09, rs, 0, rd, 0)
}
pub fn movz(rd: u32, rs: u32, rt: u32) -> u32 {
    special(0x0a, rs, rt, rd, 0)
}
pub fn movn(rd: u32, rs: u32, rt: u32) -> u32 {
    special(0x0b, rs, rt, rd, 0)
}
pub fn syscall(code: u32) -> u32 {
    (code << 6) | 0x0c
}
pub fn brk(code: u32) -> u32 {
    (code << 6) | 0x0d
}
pub fn mfhi(rd: u32) -> u32 {
    special(0x10, 0, 0, rd, 0)
}
pub fn mthi(rs: u32) -> u32 {
    special(0x11, rs, 0, 0, 0)
}
pub fn mflo(rd: u32) -> u32 {
    special(0x12, 0, 0, rd, 0)
}
pub fn mtlo(rs: u32) -> u32 {
    special(0x13, rs, 0, 0, 0)
}
/// Two-register SPECIAL ops writing HI/LO (MULT 0x18 .. DDIVU 0x1f).
pub fn hilo_op(funct: u32, rs: u32, rt: u32) -> u32 {
    special(funct, rs, rt, 0, 0)
}
pub const MULT: u32 = 0x18;
pub const MULTU: u32 = 0x19;
pub const DIV: u32 = 0x1a;
pub const DIVU: u32 = 0x1b;
pub const DMULT: u32 = 0x1c;
pub const DMULTU: u32 = 0x1d;
pub const DDIV: u32 = 0x1e;
pub const DDIVU: u32 = 0x1f;
/// Three-register SPECIAL ALU ops: rd = rs op rt.
pub fn alu(funct: u32, rd: u32, rs: u32, rt: u32) -> u32 {
    special(funct, rs, rt, rd, 0)
}
pub const ADD: u32 = 0x20;
pub const ADDU: u32 = 0x21;
pub const SUB: u32 = 0x22;
pub const SUBU: u32 = 0x23;
pub const AND: u32 = 0x24;
pub const OR: u32 = 0x25;
pub const XOR: u32 = 0x26;
pub const NOR: u32 = 0x27;
pub const SLT: u32 = 0x2a;
pub const SLTU: u32 = 0x2b;
pub const DADD: u32 = 0x2c;
pub const DADDU: u32 = 0x2d;
pub const DSUB: u32 = 0x2e;
pub const DSUBU: u32 = 0x2f;
pub const DSLLV: u32 = 0x14;
pub const DSRLV: u32 = 0x16;
pub const DSRAV: u32 = 0x17;
/// Trap on register compare: TGE 0x30, TGEU, TLT, TLTU, TEQ 0x34, TNE 0x36.
pub fn trap_r(funct: u32, rs: u32, rt: u32) -> u32 {
    special(funct, rs, rt, 0, 0)
}
/// Doubleword shifts by immediate: DSLL 0x38, DSRL 0x3a, DSRA 0x3b, DSLL32 0x3c, DSRL32 0x3e, DSRA32 0x3f.
pub fn dshift(funct: u32, rd: u32, rt: u32, sa: u32) -> u32 {
    special(funct, 0, rt, rd, sa)
}
pub fn regimm(code: u32, rs: u32, off: i32) -> u32 {
    i_type(0x01, rs, code, off)
}
pub fn j(target: u32) -> u32 {
    (0x02 << 26) | ((target >> 2) & 0x03ff_ffff)
}
pub fn jal(target: u32) -> u32 {
    (0x03 << 26) | ((target >> 2) & 0x03ff_ffff)
}
pub fn jalx(target: u32) -> u32 {
    (0x1d << 26) | ((target >> 2) & 0x03ff_ffff)
}
/// Branches take the offset in instructions from the delay slot.
pub fn beq(rs: u32, rt: u32, off: i32) -> u32 {
    i_type(0x04, rs, rt, off)
}
pub fn bne(rs: u32, rt: u32, off: i32) -> u32 {
    i_type(0x05, rs, rt, off)
}
pub fn blez(rs: u32, off: i32) -> u32 {
    i_type(0x06, rs, 0, off)
}
pub fn bgtz(rs: u32, off: i32) -> u32 {
    i_type(0x07, rs, 0, off)
}
pub fn beql(rs: u32, rt: u32, off: i32) -> u32 {
    i_type(0x14, rs, rt, off)
}
pub fn bnel(rs: u32, rt: u32, off: i32) -> u32 {
    i_type(0x15, rs, rt, off)
}
pub fn addi(rt: u32, rs: u32, imm: i32) -> u32 {
    i_type(0x08, rs, rt, imm)
}
pub fn addiu(rt: u32, rs: u32, imm: i32) -> u32 {
    i_type(0x09, rs, rt, imm)
}
pub fn slti(rt: u32, rs: u32, imm: i32) -> u32 {
    i_type(0x0a, rs, rt, imm)
}
pub fn sltiu(rt: u32, rs: u32, imm: i32) -> u32 {
    i_type(0x0b, rs, rt, imm)
}
pub fn andi(rt: u32, rs: u32, imm: u32) -> u32 {
    i_type(0x0c, rs, rt, imm as i32)
}
pub fn ori(rt: u32, rs: u32, imm: u32) -> u32 {
    i_type(0x0d, rs, rt, imm as i32)
}
pub fn xori(rt: u32, rs: u32, imm: u32) -> u32 {
    i_type(0x0e, rs, rt, imm as i32)
}
pub fn lui(rt: u32, imm: u32) -> u32 {
    i_type(0x0f, 0, rt, imm as i32)
}
pub fn daddi(rt: u32, rs: u32, imm: i32) -> u32 {
    i_type(0x18, rs, rt, imm)
}
pub fn daddiu(rt: u32, rs: u32, imm: i32) -> u32 {
    i_type(0x19, rs, rt, imm)
}
/// rt = v (LUI + ORI).
pub fn li(rt: u32, v: u32) -> [u32; 2] {
    [lui(rt, v >> 16), ori(rt, rt, v & 0xffff)]
}
/// Loads and stores: op rt, off(base).
pub fn mem(op: u32, rt: u32, off: i32, base: u32) -> u32 {
    i_type(op, base, rt, off)
}
pub const LB: u32 = 0x20;
pub const LH: u32 = 0x21;
pub const LWL: u32 = 0x22;
pub const LW: u32 = 0x23;
pub const LBU: u32 = 0x24;
pub const LHU: u32 = 0x25;
pub const LWR: u32 = 0x26;
pub const LWU: u32 = 0x27;
pub const SB: u32 = 0x28;
pub const SH: u32 = 0x29;
pub const SWL: u32 = 0x2a;
pub const SW: u32 = 0x2b;
pub const SDL: u32 = 0x2c;
pub const SDR: u32 = 0x2d;
pub const SWR: u32 = 0x2e;
pub const CACHE: u32 = 0x2f;
pub const LL: u32 = 0x30;
pub const LWC1: u32 = 0x31;
pub const PREF: u32 = 0x33;
pub const LLD: u32 = 0x34;
pub const LDC1: u32 = 0x35;
pub const LD: u32 = 0x37;
pub const SC: u32 = 0x38;
pub const SWC1: u32 = 0x39;
pub const SCD: u32 = 0x3c;
pub const SDC1: u32 = 0x3d;
pub const SD: u32 = 0x3f;
pub const LDL: u32 = 0x1a;
pub const LDR: u32 = 0x1b;
/// SPECIAL2 (MIPS32): MADD 0, MADDU 1, MUL 2, MSUB 4, MSUBU 5, CLZ 0x20, CLO 0x21.
pub fn special2(funct: u32, rd: u32, rs: u32, rt: u32) -> u32 {
    r_type(0x1c, rs, rt, rd, 0, funct)
}
/// SPECIAL3 EXT rt, rs, pos, size / INS rt, rs, pos, size.
pub fn ext(rt: u32, rs: u32, pos: u32, size: u32) -> u32 {
    r_type(0x1f, rs, rt, size - 1, pos, 0x00)
}
pub fn ins(rt: u32, rs: u32, pos: u32, size: u32) -> u32 {
    r_type(0x1f, rs, rt, pos + size - 1, pos, 0x04)
}
/// BSHFL: WSBH 0x02, SEB 0x10, SEH 0x18.
pub fn bshfl(op: u32, rd: u32, rt: u32) -> u32 {
    r_type(0x1f, 0, rt, rd, op, 0x20)
}
pub fn cop0(rs: u32, rt: u32, rd: u32) -> u32 {
    r_type(0x10, rs, rt, rd, 0, 0)
}

// ───────────── CP1 encoders ─────────────

pub const FMT_S: u32 = 0x10;
pub const FMT_D: u32 = 0x11;
pub const FMT_W: u32 = 0x14;
pub const FMT_L: u32 = 0x15;
pub fn cop1(rs: u32, rt: u32, fs: u32) -> u32 {
    r_type(0x11, rs, rt, fs, 0, 0)
}
pub fn mfc1(rt: u32, fs: u32) -> u32 {
    cop1(0x00, rt, fs)
}
pub fn dmfc1(rt: u32, fs: u32) -> u32 {
    cop1(0x01, rt, fs)
}
pub fn cfc1(rt: u32, fs: u32) -> u32 {
    cop1(0x02, rt, fs)
}
pub fn mtc1(rt: u32, fs: u32) -> u32 {
    cop1(0x04, rt, fs)
}
pub fn dmtc1(rt: u32, fs: u32) -> u32 {
    cop1(0x05, rt, fs)
}
pub fn ctc1(rt: u32, fs: u32) -> u32 {
    cop1(0x06, rt, fs)
}
/// fd = fs op ft in format fmt.
pub fn fop(fmt: u32, funct: u32, fd: u32, fs: u32, ft: u32) -> u32 {
    r_type(0x11, fmt, ft, fs, fd, funct)
}
pub const F_ADD: u32 = 0x00;
pub const F_SUB: u32 = 0x01;
pub const F_MUL: u32 = 0x02;
pub const F_DIV: u32 = 0x03;
pub const F_SQRT: u32 = 0x04;
pub const F_ABS: u32 = 0x05;
pub const F_MOV: u32 = 0x06;
pub const F_NEG: u32 = 0x07;
pub const F_ROUND_L: u32 = 0x08;
pub const F_TRUNC_L: u32 = 0x09;
pub const F_ROUND_W: u32 = 0x0c;
pub const F_TRUNC_W: u32 = 0x0d;
pub const F_CEIL_W: u32 = 0x0e;
pub const F_FLOOR_W: u32 = 0x0f;
pub const F_MOVCF: u32 = 0x11;
pub const F_MOVZ: u32 = 0x12;
pub const F_MOVN: u32 = 0x13;
pub const F_RECIP: u32 = 0x15;
pub const F_RSQRT: u32 = 0x16;
pub const F_CVT_S: u32 = 0x20;
pub const F_CVT_D: u32 = 0x21;
pub const F_CVT_W: u32 = 0x24;
pub const F_CVT_L: u32 = 0x25;
/// C.cond.fmt fs, ft into condition code cc (cond 0..15: F UN EQ UEQ OLT ULT OLE ULE SF NGLE SEQ NGL LT NGE LE NGT).
pub fn c_cond(fmt: u32, cond: u32, fs: u32, ft: u32, cc: u32) -> u32 {
    r_type(0x11, fmt, ft, fs, cc << 2, 0x30 | cond)
}
pub const C_EQ: u32 = 2;
pub const C_UN: u32 = 1;
pub const C_OLT: u32 = 4;
pub const C_ULT: u32 = 5;
pub const C_LT: u32 = 12;
pub const C_LE: u32 = 14;
/// BC1F (tf false) / BC1T, likely when nd, on condition code cc.
pub fn bc1(tf: bool, nd: bool, cc: u32, off: i32) -> u32 {
    i_type(0x11, 0x08, (cc << 2) | ((nd as u32) << 1) | tf as u32, off)
}
/// MOVF.fmt / MOVT.fmt fd, fs, cc.
pub fn movcf_fmt(fmt: u32, tf: bool, fd: u32, fs: u32, cc: u32) -> u32 {
    fop(fmt, F_MOVCF, fd, fs, (cc << 2) | tf as u32)
}
/// MOVF / MOVT rd, rs, cc (SPECIAL MOVCI).
pub fn movci(tf: bool, rd: u32, rs: u32, cc: u32) -> u32 {
    special(0x01, rs, (cc << 2) | tf as u32, rd, 0)
}
/// COP1X MADD (4) / MSUB (5) / NMADD (6) / NMSUB (7) .fmt (0 = S, 1 = D): fd = fs * ft +- fr.
pub fn madd_fmt(op3: u32, fmt3: u32, fd: u32, fr: u32, fs: u32, ft: u32) -> u32 {
    r_type(0x13, fr, ft, fs, fd, (op3 << 3) | fmt3)
}
/// COP1X indexed load (LWXC1 0, LDXC1 1): fd = mem[base + index].
pub fn lxc1(funct: u32, fd: u32, index: u32, base: u32) -> u32 {
    r_type(0x13, base, index, 0, fd, funct)
}
/// COP1X indexed store (SWXC1 8, SDXC1 9): mem[base + index] = fs.
pub fn sxc1(funct: u32, fs: u32, index: u32, base: u32) -> u32 {
    r_type(0x13, base, index, fs, 0, funct)
}
