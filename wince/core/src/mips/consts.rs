//! MIPS instruction encodings: opcode and function field values from the MIPS IV Instruction Set (rev 3.2), the
//! MIPS32/MIPS64 Architecture Volume II and the MIPS16e ASE specification. Fields are named as in those manuals.
//! The tables are complete, so some values (handled by a default arm) are not referenced.
#![allow(dead_code)]

// ───────────── primary opcode (bits 31..26) ─────────────
pub const OP_SPECIAL: u32 = 0x00;
pub const OP_REGIMM: u32 = 0x01;
pub const OP_J: u32 = 0x02;
pub const OP_JAL: u32 = 0x03;
pub const OP_BEQ: u32 = 0x04;
pub const OP_BNE: u32 = 0x05;
pub const OP_BLEZ: u32 = 0x06;
pub const OP_BGTZ: u32 = 0x07;
pub const OP_ADDI: u32 = 0x08;
pub const OP_ADDIU: u32 = 0x09;
pub const OP_SLTI: u32 = 0x0a;
pub const OP_SLTIU: u32 = 0x0b;
pub const OP_ANDI: u32 = 0x0c;
pub const OP_ORI: u32 = 0x0d;
pub const OP_XORI: u32 = 0x0e;
pub const OP_LUI: u32 = 0x0f;
pub const OP_COP0: u32 = 0x10;
pub const OP_COP1: u32 = 0x11;
pub const OP_COP2: u32 = 0x12;
pub const OP_COP1X: u32 = 0x13;
pub const OP_BEQL: u32 = 0x14;
pub const OP_BNEL: u32 = 0x15;
pub const OP_BLEZL: u32 = 0x16;
pub const OP_BGTZL: u32 = 0x17;
pub const OP_DADDI: u32 = 0x18;
pub const OP_DADDIU: u32 = 0x19;
pub const OP_LDL: u32 = 0x1a;
pub const OP_LDR: u32 = 0x1b;
pub const OP_SPECIAL2: u32 = 0x1c;
pub const OP_JALX: u32 = 0x1d;
pub const OP_SPECIAL3: u32 = 0x1f;
pub const OP_LB: u32 = 0x20;
pub const OP_LH: u32 = 0x21;
pub const OP_LWL: u32 = 0x22;
pub const OP_LW: u32 = 0x23;
pub const OP_LBU: u32 = 0x24;
pub const OP_LHU: u32 = 0x25;
pub const OP_LWR: u32 = 0x26;
pub const OP_LWU: u32 = 0x27;
pub const OP_SB: u32 = 0x28;
pub const OP_SH: u32 = 0x29;
pub const OP_SWL: u32 = 0x2a;
pub const OP_SW: u32 = 0x2b;
pub const OP_SDL: u32 = 0x2c;
pub const OP_SDR: u32 = 0x2d;
pub const OP_SWR: u32 = 0x2e;
pub const OP_CACHE: u32 = 0x2f;
pub const OP_LL: u32 = 0x30;
pub const OP_LWC1: u32 = 0x31;
pub const OP_PREF: u32 = 0x33;
pub const OP_LLD: u32 = 0x34;
pub const OP_LDC1: u32 = 0x35;
pub const OP_LD: u32 = 0x37;
pub const OP_SC: u32 = 0x38;
pub const OP_SWC1: u32 = 0x39;
pub const OP_SCD: u32 = 0x3c;
pub const OP_SDC1: u32 = 0x3d;
pub const OP_SD: u32 = 0x3f;

/// J/JAL/JALX (and MIPS16 JAL/JALX): the target keeps the top 4 bits of the delay slot's address and takes a
/// 26-bit word index.
pub const JUMP_REGION: u32 = 0xf000_0000;
pub const JUMP_INDEX: u32 = 0x03ff_ffff;

// ───────────── SPECIAL function (bits 5..0) ─────────────
pub const SP_SLL: u32 = 0x00;
pub const SP_MOVCI: u32 = 0x01;
pub const SP_SRL: u32 = 0x02;
pub const SP_SRA: u32 = 0x03;
pub const SP_SLLV: u32 = 0x04;
pub const SP_SRLV: u32 = 0x06;
pub const SP_SRAV: u32 = 0x07;
pub const SP_JR: u32 = 0x08;
pub const SP_JALR: u32 = 0x09;
pub const SP_MOVZ: u32 = 0x0a;
pub const SP_MOVN: u32 = 0x0b;
pub const SP_SYSCALL: u32 = 0x0c;
pub const SP_BREAK: u32 = 0x0d;
pub const SP_SYNC: u32 = 0x0f;
pub const SP_MFHI: u32 = 0x10;
pub const SP_MTHI: u32 = 0x11;
pub const SP_MFLO: u32 = 0x12;
pub const SP_MTLO: u32 = 0x13;
pub const SP_DSLLV: u32 = 0x14;
pub const SP_DSRLV: u32 = 0x16;
pub const SP_DSRAV: u32 = 0x17;
pub const SP_MULT: u32 = 0x18;
pub const SP_MULTU: u32 = 0x19;
pub const SP_DIV: u32 = 0x1a;
pub const SP_DIVU: u32 = 0x1b;
pub const SP_DMULT: u32 = 0x1c;
pub const SP_DMULTU: u32 = 0x1d;
pub const SP_DDIV: u32 = 0x1e;
pub const SP_DDIVU: u32 = 0x1f;
pub const SP_ADD: u32 = 0x20;
pub const SP_ADDU: u32 = 0x21;
pub const SP_SUB: u32 = 0x22;
pub const SP_SUBU: u32 = 0x23;
pub const SP_AND: u32 = 0x24;
pub const SP_OR: u32 = 0x25;
pub const SP_XOR: u32 = 0x26;
pub const SP_NOR: u32 = 0x27;
pub const SP_SLT: u32 = 0x2a;
pub const SP_SLTU: u32 = 0x2b;
pub const SP_DADD: u32 = 0x2c;
pub const SP_DADDU: u32 = 0x2d;
pub const SP_DSUB: u32 = 0x2e;
pub const SP_DSUBU: u32 = 0x2f;
pub const SP_TGE: u32 = 0x30;
pub const SP_TGEU: u32 = 0x31;
pub const SP_TLT: u32 = 0x32;
pub const SP_TLTU: u32 = 0x33;
pub const SP_TEQ: u32 = 0x34;
pub const SP_TNE: u32 = 0x36;
pub const SP_DSLL: u32 = 0x38;
pub const SP_DSRL: u32 = 0x3a;
pub const SP_DSRA: u32 = 0x3b;
pub const SP_DSLL32: u32 = 0x3c;
pub const SP_DSRL32: u32 = 0x3e;
pub const SP_DSRA32: u32 = 0x3f;
/// SRL with this bit (the rs field's low bit) set is ROTR, SRLV with bit 6 (the sa field's low bit) set is ROTRV
/// (MIPS32 Release 2).
pub const SRL_ROTATE: u32 = 1 << 21;
pub const SRLV_ROTATE: u32 = 1 << 6;

// ───────────── REGIMM rt field (bits 20..16) ─────────────
pub const RI_BLTZ: u32 = 0x00;
pub const RI_BGEZ: u32 = 0x01;
pub const RI_BLTZL: u32 = 0x02;
pub const RI_BGEZL: u32 = 0x03;
pub const RI_TGEI: u32 = 0x08;
pub const RI_TGEIU: u32 = 0x09;
pub const RI_TLTI: u32 = 0x0a;
pub const RI_TLTIU: u32 = 0x0b;
pub const RI_TEQI: u32 = 0x0c;
pub const RI_TNEI: u32 = 0x0e;
pub const RI_BLTZAL: u32 = 0x10;
pub const RI_BGEZAL: u32 = 0x11;
pub const RI_BLTZALL: u32 = 0x12;
pub const RI_BGEZALL: u32 = 0x13;
pub const RI_SYNCI: u32 = 0x1f;

// ───────────── SPECIAL2 function (MIPS32) ─────────────
pub const S2_MADD: u32 = 0x00;
pub const S2_MADDU: u32 = 0x01;
pub const S2_MUL: u32 = 0x02;
pub const S2_MSUB: u32 = 0x04;
pub const S2_MSUBU: u32 = 0x05;
pub const S2_CLZ: u32 = 0x20;
pub const S2_CLO: u32 = 0x21;
pub const S2_DCLZ: u32 = 0x24;
pub const S2_DCLO: u32 = 0x25;

// ───────────── SPECIAL3 function (MIPS32 Release 2) ─────────────
pub const S3_EXT: u32 = 0x00;
pub const S3_INS: u32 = 0x04;
pub const S3_BSHFL: u32 = 0x20;
/// BSHFL sa field.
pub const BSHFL_WSBH: u32 = 0x02;
pub const BSHFL_SEB: u32 = 0x10;
pub const BSHFL_SEH: u32 = 0x18;

// ───────────── COP1 rs field (fmt or move/branch sub-opcode) ─────────────
pub const C1_MFC1: u32 = 0x00;
pub const C1_DMFC1: u32 = 0x01;
pub const C1_CFC1: u32 = 0x02;
pub const C1_MFHC1: u32 = 0x03;
pub const C1_MTC1: u32 = 0x04;
pub const C1_DMTC1: u32 = 0x05;
pub const C1_CTC1: u32 = 0x06;
pub const C1_MTHC1: u32 = 0x07;
pub const C1_BC: u32 = 0x08;
pub const FMT_S: u32 = 0x10;
pub const FMT_D: u32 = 0x11;
pub const FMT_W: u32 = 0x14;
pub const FMT_L: u32 = 0x15;
/// BC1F/BC1T fields: bit 16 = tf (branch on true), bit 17 = nd (likely), bits 20..18 = cc.
pub const BC_TF: u32 = 1 << 16;
pub const BC_ND: u32 = 1 << 17;
pub const BC_CC_SHIFT: u32 = 18;

// ───────────── COP1 function (fmt = S, D, W, L) ─────────────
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
pub const F_CEIL_L: u32 = 0x0a;
pub const F_FLOOR_L: u32 = 0x0b;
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
/// C.cond.fmt: function 0x30..0x3f, the low 4 bits are the condition.
pub const F_C_FIRST: u32 = 0x30;
pub const F_C_LAST: u32 = 0x3f;
/// C.cond condition bits: unordered, equal, less than, signal invalid on unordered.
pub const COND_UN: u32 = 1 << 0;
pub const COND_EQ: u32 = 1 << 1;
pub const COND_LT: u32 = 1 << 2;
pub const COND_SIGNAL: u32 = 1 << 3;
/// C.cond cc field and MOVF/MOVT (GPR and .fmt) cc / tf fields.
pub const C_CC_SHIFT: u32 = 8;
pub const MOVCF_CC_SHIFT: u32 = 18;
pub const MOVCF_TF: u32 = 1 << 16;

// ───────────── COP1X function (MIPS IV) ─────────────
pub const X_LWXC1: u32 = 0x00;
pub const X_LDXC1: u32 = 0x01;
pub const X_SWXC1: u32 = 0x08;
pub const X_SDXC1: u32 = 0x09;
pub const X_PREFX: u32 = 0x0f;
/// MADD/MSUB/NMADD/NMSUB.fmt: function bits 5..3, the fmt in bits 2..0 (0 = S, 1 = D).
pub const X_MADD: u32 = 0x4;
pub const X_MSUB: u32 = 0x5;
pub const X_NMADD: u32 = 0x6;
pub const X_NMSUB: u32 = 0x7;
pub const X_FMT_S: u32 = 0;
pub const X_FMT_D: u32 = 1;

// ───────────── FCSR (CP1 control register 31) ─────────────
pub const FCSR_RM: u32 = 0x3;
pub const RM_RN: u32 = 0;
pub const RM_RZ: u32 = 1;
pub const RM_RP: u32 = 2;
pub const RM_RM: u32 = 3;
pub const FCSR_FLAGS_SHIFT: u32 = 2;
pub const FCSR_ENABLES_SHIFT: u32 = 7;
pub const FCSR_CAUSE_SHIFT: u32 = 12;
/// Exception bits inside the Flags / Enables / Cause fields: Inexact, Underflow, Overflow, Divide by zero, Invalid
/// and (Cause only) unimplemented operation.
pub const FP_I: u32 = 1 << 0;
pub const FP_U: u32 = 1 << 1;
pub const FP_O: u32 = 1 << 2;
pub const FP_Z: u32 = 1 << 3;
pub const FP_V: u32 = 1 << 4;
pub const FP_E: u32 = 1 << 5;
pub const FP_IEEE: u32 = 0x1f;
pub const FCSR_CAUSE_MASK: u32 = 0x3f << FCSR_CAUSE_SHIFT;
/// Condition code 0 is FCSR bit 23, condition codes 1..7 are bits 25..31.
pub const FCSR_FCC0: u32 = 23;
pub const FCSR_FCC1: u32 = 25;
pub const FCSR_FS: u32 = 1 << 24;
/// FCSR bits 22..18 are reserved (read as zero, writes ignored).
pub const FCSR_WRITABLE: u32 = !(0x1f << 18);
/// CP1 control registers (CFC1 / CTC1 fs): implementation, condition codes, exceptions, enables, FCSR.
pub const FCR_FIR: usize = 0;
pub const FCR_FCCR: usize = 25;
pub const FCR_FEXR: usize = 26;
pub const FCR_FENR: usize = 28;
pub const FCR_FCSR: usize = 31;
/// FIR bits: single, double, word, long formats implemented, and 64-bit FPRs (F64).
pub const FIR_S: u32 = 1 << 16;
pub const FIR_D: u32 = 1 << 17;
pub const FIR_W: u32 = 1 << 20;
pub const FIR_L: u32 = 1 << 21;
pub const FIR_F64: u32 = 1 << 22;
/// FEXR holds the Cause and Flags fields, FENR the Enables field, FS (moved to bit 2) and RM.
pub const FEXR_MASK: u32 = (0x3f << FCSR_CAUSE_SHIFT) | (FP_IEEE << FCSR_FLAGS_SHIFT);
pub const FENR_ENABLES: u32 = FP_IEEE << FCSR_ENABLES_SHIFT;
pub const FENR_FS: u32 = 1 << 2;

// ───────────── MIPS legacy NaN encodings (quiet NaNs have the fraction MSB clear) ─────────────
pub const S_QNAN: u32 = 0x7fbf_ffff;
pub const D_QNAN: u64 = 0x7ff7_ffff_ffff_ffff;
pub const S_QUIET_BIT: u32 = 1 << 22;
pub const D_QUIET_BIT: u64 = 1 << 51;
/// Default results of a float-to-integer conversion that is invalid (NaN, infinity or out of range).
pub const W_INVALID: u32 = 0x7fff_ffff;
pub const L_INVALID: u64 = 0x7fff_ffff_ffff_ffff;

// ───────────── MIPS16e major opcode (bits 15..11) ─────────────
pub const M16_ADDIUSP: u32 = 0x00;
pub const M16_ADDIUPC: u32 = 0x01;
pub const M16_B: u32 = 0x02;
pub const M16_JAL: u32 = 0x03;
pub const M16_BEQZ: u32 = 0x04;
pub const M16_BNEZ: u32 = 0x05;
pub const M16_SHIFT: u32 = 0x06;
pub const M16_LD: u32 = 0x07;
pub const M16_RRIA: u32 = 0x08;
pub const M16_ADDIU8: u32 = 0x09;
pub const M16_SLTI: u32 = 0x0a;
pub const M16_SLTIU: u32 = 0x0b;
pub const M16_I8: u32 = 0x0c;
pub const M16_LI: u32 = 0x0d;
pub const M16_CMPI: u32 = 0x0e;
pub const M16_SD: u32 = 0x0f;
pub const M16_LB: u32 = 0x10;
pub const M16_LH: u32 = 0x11;
pub const M16_LWSP: u32 = 0x12;
pub const M16_LW: u32 = 0x13;
pub const M16_LBU: u32 = 0x14;
pub const M16_LHU: u32 = 0x15;
pub const M16_LWPC: u32 = 0x16;
pub const M16_LWU: u32 = 0x17;
pub const M16_SB: u32 = 0x18;
pub const M16_SH: u32 = 0x19;
pub const M16_SWSP: u32 = 0x1a;
pub const M16_SW: u32 = 0x1b;
pub const M16_RRR: u32 = 0x1c;
pub const M16_RR: u32 = 0x1d;
pub const M16_EXTEND: u32 = 0x1e;
pub const M16_I64: u32 = 0x1f;
/// JAL/JALX (32-bit form): bit 10 of the first halfword selects JALX.
pub const M16_JALX_BIT: u32 = 1 << 10;

// MIPS16e I8 function (bits 10..8).
pub const I8_BTEQZ: u32 = 0x0;
pub const I8_BTNEZ: u32 = 0x1;
pub const I8_SWRASP: u32 = 0x2;
pub const I8_ADJSP: u32 = 0x3;
pub const I8_SVRS: u32 = 0x4;
pub const I8_MOV32R: u32 = 0x5;
pub const I8_MOVR32: u32 = 0x7;
/// SAVE/RESTORE fields: bit 7 = SAVE, bit 6 = ra, bit 5 = s0, bit 4 = s1, bits 3..0 = frame size / 8.
pub const SVRS_SAVE: u32 = 1 << 7;
pub const SVRS_RA: u32 = 1 << 6;
pub const SVRS_S0: u32 = 1 << 5;
pub const SVRS_S1: u32 = 1 << 4;

// MIPS16e RRR function (bits 1..0).
pub const RRR_DADDU: u32 = 0x0;
pub const RRR_ADDU: u32 = 0x1;
pub const RRR_DSUBU: u32 = 0x2;
pub const RRR_SUBU: u32 = 0x3;

// MIPS16e RR function (bits 4..0). MULT..DDIVU (0x18..0x1f) equal the SPECIAL function codes.
pub const RR_JR: u32 = 0x00;
pub const RR_SDBBP: u32 = 0x01;
pub const RR_SLT: u32 = 0x02;
pub const RR_SLTU: u32 = 0x03;
pub const RR_SLLV: u32 = 0x04;
pub const RR_BREAK: u32 = 0x05;
pub const RR_SRLV: u32 = 0x06;
pub const RR_SRAV: u32 = 0x07;
pub const RR_DSRL: u32 = 0x08;
pub const RR_CMP: u32 = 0x0a;
pub const RR_NEG: u32 = 0x0b;
pub const RR_AND: u32 = 0x0c;
pub const RR_OR: u32 = 0x0d;
pub const RR_XOR: u32 = 0x0e;
pub const RR_NOT: u32 = 0x0f;
pub const RR_MFHI: u32 = 0x10;
pub const RR_CNVT: u32 = 0x11;
pub const RR_MFLO: u32 = 0x12;
pub const RR_DSRA: u32 = 0x13;
pub const RR_DSLLV: u32 = 0x14;
pub const RR_DSRLV: u32 = 0x16;
pub const RR_DSRAV: u32 = 0x17;
pub const RR_MULT: u32 = 0x18;
pub const RR_DDIVU: u32 = 0x1f;
/// RR_JR ry field: bit 7 = no delay slot (JRC/JALRC), bit 6 = link (JALR), bit 5 = jump to ra.
pub const JR_ND: u32 = 1 << 7;
pub const JR_LINK: u32 = 1 << 6;
pub const JR_RA: u32 = 1 << 5;
/// RR_CNVT ry field (MIPS16e): zero / sign extend byte, halfword, word.
pub const CNVT_ZEB: u32 = 0x0;
pub const CNVT_ZEH: u32 = 0x1;
pub const CNVT_ZEW: u32 = 0x2;
pub const CNVT_SEB: u32 = 0x4;
pub const CNVT_SEH: u32 = 0x5;
pub const CNVT_SEW: u32 = 0x6;

// MIPS16 I64 function (bits 10..8): the 64-bit instructions.
pub const I64_LDSP: u32 = 0x0;
pub const I64_SDSP: u32 = 0x1;
pub const I64_SDRASP: u32 = 0x2;
pub const I64_DADJSP: u32 = 0x3;
pub const I64_LDPC: u32 = 0x4;
pub const I64_DADDIU5: u32 = 0x5;
pub const I64_DADDIUPC: u32 = 0x6;
pub const I64_DADDIUSP: u32 = 0x7;
