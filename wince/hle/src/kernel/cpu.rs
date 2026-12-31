//! The only place in the kernel that talks to wince-core. Everything goes through the public `Core` API; registers
//! are valid to read/write between runs.

use crate::emu::Emu;
use wince_core::abi::*;

pub fn reg(emu: &Emu, i: usize) -> u32 {
    emu.core.reg(i)
}

pub fn set_reg(emu: &mut Emu, i: usize, v: u32) {
    emu.core.set_reg(i, v);
}

pub fn cpsr(emu: &Emu) -> u32 {
    emu.core.cpsr()
}

pub fn set_cpsr(emu: &mut Emu, v: u32) {
    emu.core.set_cpsr(v);
}

/// ARM: sets PC with interworking (bit 0 = Thumb).
pub fn set_pc_interwork(emu: &mut Emu, addr: u32) {
    let c = cpsr(emu);
    if addr & 1 != 0 {
        set_cpsr(emu, c | CPSR_T);
        set_reg(emu, 15, addr & !1);
    } else {
        set_cpsr(emu, c & !CPSR_T);
        set_reg(emu, 15, addr & !3);
    }
}

pub fn run(emu: &mut Emu, n: u32) -> u32 {
    let Some(every) = emu.kernel.profile.as_ref().map(|p| p.every).filter(|_| n > 0) else { return emu.core.run(n) };
    // Sampling: run in slices and count the PC after every slice that used its whole budget.
    let mut left = n;
    loop {
        let slice = left.min(every);
        let exit = emu.core.run(slice);
        if exit != EXIT_BUDGET {
            return exit;
        }
        let pc = emu.core.pc();
        if let Some(p) = emu.kernel.profile.as_mut() {
            p.hit(pc);
        }
        left -= slice;
        if left == 0 {
            return EXIT_BUDGET;
        }
    }
}

pub fn exit_args(emu: &Emu) -> (u32, u32) {
    emu.core.exit_args()
}

pub fn insn_count(emu: &Emu) -> u64 {
    emu.core.insn_count()
}

pub fn pte(emu: &Emu, addr: u32) -> u32 {
    emu.core.pte(addr)
}

pub fn set_pte(emu: &mut Emu, addr: u32, v: u32) {
    emu.core.set_pte(addr, v);
}

/// One zeroed frame (host offset), 0 if out of memory.
pub fn alloc_frame(emu: &mut Emu) -> u32 {
    emu.core.alloc_frame()
}

/// `n` contiguous zeroed frames, 0 if out of memory.
pub fn alloc_frames(emu: &mut Emu, n: u32) -> u32 {
    emu.core.alloc_frames(n)
}

pub fn free_frame(emu: &mut Emu, off: u32) {
    emu.core.free_frame(off);
}

pub fn frames_in_use(emu: &Emu) -> u32 {
    emu.core.frames_in_use()
}

/// Host pointer of a host offset (frame base + offset).
pub fn host_ptr(emu: &Emu, off: u32) -> *mut u8 {
    emu.core.host_ptr(off)
}

/// Mutable view of `len` bytes at host offset `off`. The caller guarantees the range is owned frames.
pub fn host_bytes(emu: &mut Emu, off: u32, len: usize) -> &mut [u8] {
    emu.core.host_slice(off, len)
}
