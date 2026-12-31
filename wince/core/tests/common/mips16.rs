//! MIPS16e instruction encoders for the tests. Register operands are the 3-bit codes (R_S0..R_A3) unless named r32.
#![allow(dead_code)]

pub const R_S0: u16 = 0;
pub const R_S1: u16 = 1;
pub const R_V0: u16 = 2;
pub const R_V1: u16 = 3;
pub const R_A0: u16 = 4;
pub const R_A1: u16 = 5;
pub const R_A2: u16 = 6;
pub const R_A3: u16 = 7;

/// move $0, $16: the canonical MIPS16 NOP.
pub const NOP16: u16 = 0x6500;

fn major(op: u16) -> u16 {
    op << 11
}
pub fn addiusp(rx: u16, words: u16) -> u16 {
    major(0x00) | (rx << 8) | words
}
pub fn addiupc(rx: u16, words: u16) -> u16 {
    major(0x01) | (rx << 8) | words
}
/// B with an offset in halfwords from the next instruction.
pub fn b(off: i16) -> u16 {
    major(0x02) | (off as u16 & 0x7ff)
}
pub fn beqz(rx: u16, off: i8) -> u16 {
    major(0x04) | (rx << 8) | (off as u8 as u16)
}
pub fn bnez(rx: u16, off: i8) -> u16 {
    major(0x05) | (rx << 8) | (off as u8 as u16)
}
/// SHIFT: f = 0 SLL, 1 DSLL, 2 SRL, 3 SRA; rx = ry shifted by sa (1..8; 8 encodes as 0).
pub fn shift(rx: u16, ry: u16, sa: u16, f: u16) -> u16 {
    major(0x06) | (rx << 8) | (ry << 5) | ((sa & 7) << 2) | f
}
/// ADDIU ry, rx, imm4 (DADDIU when d).
pub fn rria(ry: u16, rx: u16, imm: i8, d: bool) -> u16 {
    major(0x08) | (rx << 8) | (ry << 5) | ((d as u16) << 4) | (imm as u16 & 0xf)
}
pub fn addiu8(rx: u16, imm: i8) -> u16 {
    major(0x09) | (rx << 8) | (imm as u8 as u16)
}
pub fn slti(rx: u16, imm: u16) -> u16 {
    major(0x0a) | (rx << 8) | imm
}
pub fn sltiu(rx: u16, imm: u16) -> u16 {
    major(0x0b) | (rx << 8) | imm
}
pub fn i8(funct: u16, low: u16) -> u16 {
    major(0x0c) | (funct << 8) | low
}
pub fn bteqz(off: i8) -> u16 {
    i8(0, off as u8 as u16)
}
pub fn btnez(off: i8) -> u16 {
    i8(1, off as u8 as u16)
}
pub fn swrasp(words: u16) -> u16 {
    i8(2, words)
}
pub fn adjsp(dwords: i8) -> u16 {
    i8(3, dwords as u8 as u16)
}
/// SAVE (save = true) / RESTORE with ra, s0, s1 and a frame of `frame8` * 8 bytes (0 = 128).
pub fn svrs(save: bool, ra: bool, s0: bool, s1: bool, frame8: u16) -> u16 {
    i8(4, ((save as u16) << 7) | ((ra as u16) << 6) | ((s0 as u16) << 5) | ((s1 as u16) << 4) | frame8)
}
pub fn mov32r(r32: u16, rz: u16) -> u16 {
    i8(5, ((r32 & 7) << 5) | ((r32 >> 3) << 3) | rz)
}
pub fn movr32(ry: u16, r32: u16) -> u16 {
    i8(7, (ry << 5) | r32)
}
pub fn li(rx: u16, imm: u16) -> u16 {
    major(0x0d) | (rx << 8) | imm
}
pub fn cmpi(rx: u16, imm: u16) -> u16 {
    major(0x0e) | (rx << 8) | imm
}
/// Loads/stores with base rx, data ry and a 5-bit offset in access units: LD 0x07, SD 0x0f, LB 0x10, LH 0x11,
/// LW 0x13, LBU 0x14, LHU 0x15, LWU 0x17, SB 0x18, SH 0x19, SW 0x1b.
pub fn mem16(op: u16, ry: u16, rx: u16, units: u16) -> u16 {
    major(op) | (rx << 8) | (ry << 5) | units
}
pub fn lwsp(rx: u16, words: u16) -> u16 {
    major(0x12) | (rx << 8) | words
}
pub fn lwpc(rx: u16, words: u16) -> u16 {
    major(0x16) | (rx << 8) | words
}
pub fn swsp(rx: u16, words: u16) -> u16 {
    major(0x1a) | (rx << 8) | words
}
/// RRR: f = 1 ADDU, 3 SUBU, 0 DADDU, 2 DSUBU: rz = rx op ry.
pub fn rrr(rz: u16, rx: u16, ry: u16, f: u16) -> u16 {
    major(0x1c) | (rx << 8) | (ry << 5) | (rz << 2) | f
}
pub fn rr(rx: u16, ry: u16, funct: u16) -> u16 {
    major(0x1d) | (rx << 8) | (ry << 5) | funct
}
pub fn jr(rx: u16) -> u16 {
    rr(rx, 0, 0)
}
pub fn jr_ra() -> u16 {
    rr(0, 1, 0)
}
pub fn jalr(rx: u16) -> u16 {
    rr(rx, 2, 0)
}
pub fn jrc(rx: u16) -> u16 {
    rr(rx, 4, 0)
}
pub fn jalrc(rx: u16) -> u16 {
    rr(rx, 6, 0)
}
pub fn break16(code: u16) -> u16 {
    rr(0, 0, 5) | (code << 5)
}
pub fn i64op(funct: u16, ry: u16, low5: u16) -> u16 {
    major(0x1f) | (funct << 8) | (ry << 5) | low5
}
/// JAL (or JALX) to a word-aligned target in the same 256 MiB region.
pub fn jal16(target: u32, x: bool) -> [u16; 2] {
    let idx = target >> 2;
    let h = major(0x03) | ((x as u16) << 10) | ((((idx >> 16) & 0x1f) as u16) << 5) | (((idx >> 21) & 0x1f) as u16);
    [h, idx as u16]
}
/// EXTEND + insn with a 16-bit immediate (insn's low 5 bits must be zero).
pub fn ext16(insn: u16, imm: u16) -> [u16; 2] {
    [major(0x1e) | ((imm >> 11) & 0x1f) | (imm & 0x7e0), insn | (imm & 0x1f)]
}
/// EXTEND with explicit extension bits (SAVE/RESTORE, RRI-A, shifts).
pub fn ext_raw(ext: u16, insn: u16) -> [u16; 2] {
    [major(0x1e) | (ext & 0x7ff), insn]
}
