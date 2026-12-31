//! Shared helpers of the x86 tests: a guest memory layout, memory access through the page table, flag bits.
//! Included with `#[path = "common/x86.rs"] mod x86h;` by the tests/x86_*.rs files only.
#![allow(dead_code)]

pub use wince_core::Core;
pub use wince_core::abi::*;

pub const CODE: u32 = 0x0001_0000;
pub const DATA: u32 = 0x0002_0000;
pub const STACK_TOP: u32 = 0x0003_0000;
pub const RO: u32 = 0x0004_0000;
/// A page used as the FS segment (a thread information block).
pub const TIB: u32 = 0x0005_0000;
/// A page left unmapped (after the data pages).
pub const HOLE: u32 = DATA + 2 * PAGE_SIZE;
pub const TRAP: u32 = 0xF000_0000;

// EFLAGS bits.
pub const CF: u32 = 1 << 0;
pub const PF: u32 = 1 << 2;
pub const AF: u32 = 1 << 4;
pub const ZF: u32 = 1 << 6;
pub const SF: u32 = 1 << 7;
pub const DF: u32 = 1 << 10;
pub const OF: u32 = 1 << 11;
pub const ARITH: u32 = CF | PF | AF | ZF | SF | OF;

pub const EAX: usize = X86_EAX;
pub const ECX: usize = X86_ECX;
pub const EDX: usize = X86_EDX;
pub const EBX: usize = X86_EBX;
pub const ESP: usize = X86_ESP;
pub const EBP: usize = X86_EBP;
pub const ESI: usize = X86_ESI;
pub const EDI: usize = X86_EDI;
pub const EIP: usize = X86_EIP;
pub const EFLAGS: usize = X86_EFLAGS;

/// Maps `pages` fresh frames at addr with `flags`.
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
    assert!((addr & PAGE_MASK) as usize + len <= PAGE_SIZE as usize, "test helper: {addr:#x}+{len} crosses a page");
    c.host_slice((pte & PTE_FRAME_MASK) + (addr & PAGE_MASK), len)
}

/// Writes bytes (may cross pages).
pub fn wbytes(c: &mut Core, addr: u32, data: &[u8]) {
    for (i, &b) in data.iter().enumerate() {
        host(c, addr + i as u32, 1)[0] = b;
    }
}

/// Reads bytes (may cross pages).
pub fn rbytes(c: &mut Core, addr: u32, len: usize) -> Vec<u8> {
    (0..len).map(|i| host(c, addr + i as u32, 1)[0]).collect()
}

pub fn w8(c: &mut Core, addr: u32, v: u8) {
    wbytes(c, addr, &[v]);
}
pub fn w16(c: &mut Core, addr: u32, v: u16) {
    wbytes(c, addr, &v.to_le_bytes());
}
pub fn w32(c: &mut Core, addr: u32, v: u32) {
    wbytes(c, addr, &v.to_le_bytes());
}
pub fn w64(c: &mut Core, addr: u32, v: u64) {
    wbytes(c, addr, &v.to_le_bytes());
}
pub fn r8(c: &mut Core, addr: u32) -> u8 {
    rbytes(c, addr, 1)[0]
}
pub fn r16(c: &mut Core, addr: u32) -> u16 {
    u16::from_le_bytes(rbytes(c, addr, 2).try_into().unwrap())
}
pub fn r32(c: &mut Core, addr: u32) -> u32 {
    u32::from_le_bytes(rbytes(c, addr, 4).try_into().unwrap())
}
pub fn r64(c: &mut Core, addr: u32) -> u64 {
    u64::from_le_bytes(rbytes(c, addr, 8).try_into().unwrap())
}
pub fn rf64(c: &mut Core, addr: u32) -> f64 {
    f64::from_bits(r64(c, addr))
}

/// An x86 core with code (2 pages, RWX) at CODE, data (2 pages RW) at DATA, a stack page below STACK_TOP, a
/// read-only page at RO, a TIB page as FS, and a trap page at TRAP. ESP = STACK_TOP.
pub fn setup() -> Core {
    let mut c = Core::with_arch(ARCH_X86);
    map(&mut c, CODE, 2, PTE_PRESENT | PTE_WRITE | PTE_EXEC);
    map(&mut c, DATA, 2, PTE_PRESENT | PTE_WRITE);
    map(&mut c, STACK_TOP - PAGE_SIZE, 1, PTE_PRESENT | PTE_WRITE);
    map(&mut c, RO, 1, PTE_PRESENT);
    map(&mut c, TIB, 1, PTE_PRESENT | PTE_WRITE);
    c.set_pte(TRAP, PTE_TRAP);
    c.set_reg(ESP, STACK_TOP);
    c.set_reg(X86_FS_BASE, TIB);
    c
}

/// Loads code at addr and points EIP at it.
pub fn load_at(c: &mut Core, addr: u32, code: &[u8]) {
    wbytes(c, addr, code);
    c.set_reg(EIP, addr);
}

pub fn load(c: &mut Core, code: &[u8]) {
    load_at(c, CODE, code);
}

/// Runs code that ends with INT3 (0xCC) on a fresh core prepared by `prep`; asserts it reached the INT3.
pub fn run_with(code: &[u8], prep: impl FnOnce(&mut Core)) -> Core {
    let mut c = setup();
    load(&mut c, code);
    prep(&mut c);
    let r = c.run(100_000);
    assert_eq!(r, EXIT_BKPT, "exit {r} args {:x?} eip {:#x}", c.exit_args(), c.reg(EIP));
    assert_eq!(c.exit_args().1, 3);
    c
}

/// Runs code that ends with INT3 on a fresh core.
pub fn run(code: &[u8]) -> Core {
    run_with(code, |_| {})
}

pub fn flags(c: &Core) -> u32 {
    c.reg(EFLAGS) & ARITH
}

/// All registers and the arithmetic flags.
pub fn regs(c: &Core) -> Vec<u32> {
    (0..=EFLAGS).map(|i| c.reg(i)).collect()
}
