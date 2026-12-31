//! ABI constants of wince-core. Mirrored by `include/wince_core.h` (WCE_* defines): change both or neither.
#![allow(dead_code)]

/// Version of the core ABI (constants, C API and run/exit semantics). Bump on any incompatible change.
pub const ABI_VERSION: u32 = 2;

pub const PAGE_SHIFT: u32 = 12;
pub const PAGE_SIZE: u32 = 1 << PAGE_SHIFT;
pub const PAGE_MASK: u32 = PAGE_SIZE - 1;
pub const PAGE_COUNT: u32 = 1 << (32 - PAGE_SHIFT);

// Page table entry: bits 31..12 = host offset of the frame, bits 11..0 = flags.
/// Page is backed by a frame and may be read (and executed).
pub const PTE_PRESENT: u32 = 1 << 0;
/// Page may be written.
pub const PTE_WRITE: u32 = 1 << 1;
/// Informational for the HLE: the core does not enforce execute permission (the ARM920T has no NX).
pub const PTE_EXEC: u32 = 1 << 2;
/// Fetching an instruction from this page exits with EXIT_TRAP (HLE thunks). Checked before PTE_PRESENT.
pub const PTE_TRAP: u32 = 1 << 3;
/// Set by the core on the first write through a fresh translation.
pub const PTE_DIRTY: u32 = 1 << 4;
/// Set by the core on the first access through a fresh translation.
pub const PTE_ACCESSED: u32 = 1 << 5;
/// HLE-only markers; the core treats them as plain flag bits.
pub const PTE_LAZY: u32 = 1 << 6;
pub const PTE_RESERVED: u32 = 1 << 7;
pub const PTE_FLAGS_MASK: u32 = 0xfff;
pub const PTE_FRAME_MASK: u32 = 0xffff_f000;

// Instruction set architectures (Core::with_arch). Each runs 32-bit little-endian user-mode code.
/// ARMv4T: ARM and Thumb.
pub const ARCH_ARM: u32 = 0;
/// MIPS (MIPS I-IV with 64-bit GPRs, CP1 FPU, MIPS16e), little-endian.
pub const ARCH_MIPS: u32 = 1;
/// IA-32 (i486/Pentium integer ISA, CMOV, x87 FPU) in a flat 32-bit address space.
pub const ARCH_X86: u32 = 2;

/// Words of a saved CPU context (save_context / restore_context): registers, flags and FPU state of any
/// architecture. The layout inside is the architecture's own.
pub const CONTEXT_WORDS: usize = 128;

// MIPS register indices for reg/set_reg: 0..=31 are the GPRs (low 32 bits; set_reg sign-extends to 64).
pub const MIPS_PC: usize = 32;
pub const MIPS_HI: usize = 33;
pub const MIPS_LO: usize = 34;
/// MIPS GPR numbers of the o32 calling convention.
pub const MIPS_V0: usize = 2;
pub const MIPS_V1: usize = 3;
pub const MIPS_A0: usize = 4;
pub const MIPS_T9: usize = 25;
pub const MIPS_GP: usize = 28;
pub const MIPS_SP: usize = 29;
pub const MIPS_RA: usize = 31;

// x86 register indices for reg/set_reg: 0..=7 in instruction-encoding order.
pub const X86_EAX: usize = 0;
pub const X86_ECX: usize = 1;
pub const X86_EDX: usize = 2;
pub const X86_EBX: usize = 3;
pub const X86_ESP: usize = 4;
pub const X86_EBP: usize = 5;
pub const X86_ESI: usize = 6;
pub const X86_EDI: usize = 7;
pub const X86_EIP: usize = 8;
pub const X86_EFLAGS: usize = 9;
/// Base address of the FS segment (the only non-flat segment; ES/CS/SS/DS have base 0, GS likewise).
pub const X86_FS_BASE: usize = 10;
pub const X86_GS_BASE: usize = 11;

// ARM register indices (reg/set_reg). ST_CPSR and above are only meaningful to front ends that keep a flat state array.
pub const STATE_WORDS: usize = 32;
pub const ST_R0: usize = 0;
pub const ST_SP: usize = 13;
pub const ST_LR: usize = 14;
pub const ST_PC: usize = 15;
pub const ST_CPSR: usize = 16;
pub const ST_EXIT_REASON: usize = 17;
pub const ST_EXIT_ARG0: usize = 18;
pub const ST_EXIT_ARG1: usize = 19;
pub const ST_INSN_LO: usize = 20;
pub const ST_INSN_HI: usize = 21;
pub const ST_BREAKPOINT: usize = 22;

pub const CPSR_N: u32 = 1 << 31;
pub const CPSR_Z: u32 = 1 << 30;
pub const CPSR_C: u32 = 1 << 29;
pub const CPSR_V: u32 = 1 << 28;
pub const CPSR_T: u32 = 1 << 5;
pub const CPSR_MODE_USER: u32 = 0x10;
pub const CPSR_MODE_SYSTEM: u32 = 0x1f;

/// No breakpoint (no instruction address can equal it).
pub const BREAKPOINT_NONE: u32 = 0xffff_ffff;

// Exit reasons of run(). exit_args() gives (arg0, arg1):
/// The instruction budget is used up. (0, 0)
pub const EXIT_BUDGET: u32 = 0;
/// Fetch from a PTE_TRAP page. (pc, 0); PC = the trap address, T as the branch set it.
pub const EXIT_TRAP: u32 = 1;
/// Data or fetch access to a page that is not present (or not writable). (address, FAULT_* flags)
pub const EXIT_FAULT: u32 = 2;
/// Undefined or unsupported instruction, including coprocessor instructions. (pc, instruction)
pub const EXIT_UNDEF: u32 = 3;
/// System call instruction: ARM SWI (pc, imm24 / Thumb imm8), MIPS SYSCALL (pc, code), x86 INT n (pc, n).
pub const EXIT_SWI: u32 = 4;
/// Breakpoint instruction: ARM BKPT (pc, instruction), MIPS BREAK (pc, code), x86 INT3 (pc, 3).
pub const EXIT_BKPT: u32 = 5;
/// PC reached the address set with set_breakpoint. (pc, 0)
pub const EXIT_BREAKPOINT: u32 = 6;
/// An arithmetic exception the hardware raises: (pc, ARITH_*). PC stays on the instruction.
pub const EXIT_ARITH: u32 = 7;
/// A misaligned data access on an architecture that faults on it (MIPS): (address, FAULT_* flags).
pub const EXIT_ALIGN: u32 = 8;

/// Integer division by zero (x86 DIV/IDIV).
pub const ARITH_DIV_ZERO: u32 = 1;
/// Integer overflow: x86 DIV/IDIV quotient overflow and INTO, MIPS ADD/SUB/ADDI and the trap instructions.
pub const ARITH_OVERFLOW: u32 = 2;
/// MIPS TEQ/TNE/TGE/... trap instructions: (pc, ARITH_TRAP).
pub const ARITH_TRAP: u32 = 3;
/// An unmasked floating-point exception (x87 or MIPS CP1).
pub const ARITH_FLOAT: u32 = 4;

pub const FAULT_WRITE: u32 = 1 << 0;
pub const FAULT_EXEC: u32 = 1 << 1;
