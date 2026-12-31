//! What the kernel lays out differently per CPU: the PUserKData page, the implicit kernel call range and whether
//! MIPS floating-point values travel in CP1 registers. The process's architecture comes from the executable's PE
//! machine type (`set_arch`, called by the loader before any guest code runs); until then the kernel is ARM.

use super::constants::*;
use super::{cpu, threads};
use crate::emu::Emu;
use wince_core::abi::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArchLayout {
    /// wince_core ARCH_*.
    pub arch: u32,
    /// PUserKData.
    pub kdata: u32,
    pub first_method: u32,
    pub apicall_scale: u32,
    /// MIPS images built for a hardware FPU pass and return floating-point values in CP1 registers.
    pub fp_hard: bool,
}

impl ArchLayout {
    pub fn new(arch: u32, fp_hard: bool) -> ArchLayout {
        let (kdata, first_method, apicall_scale) = match arch {
            ARCH_MIPS => (PUSER_KDATA_OTHER, FIRST_METHOD_MIPS, APICALL_SCALE_MIPS),
            ARCH_X86 => (PUSER_KDATA_OTHER, FIRST_METHOD_X86, APICALL_SCALE_X86),
            _ => (PUSER_KDATA_ARM, FIRST_METHOD_ARM, APICALL_SCALE_ARM),
        };
        ArchLayout { arch, kdata, first_method, apicall_scale, fp_hard: arch == ARCH_MIPS && fp_hard }
    }

    pub fn kdata_page(&self) -> u32 {
        self.kdata & !(PAGE - 1)
    }

    pub fn kdata_tls(&self) -> u32 {
        self.kdata + KDATA_TLS_OFS
    }

    pub fn kdata_tid(&self) -> u32 {
        self.kdata + KDATA_TID_OFS
    }

    pub fn kdata_pid(&self) -> u32 {
        self.kdata + KDATA_PID_OFS
    }

    /// First page of the implicit call range (its lowest address is hid HANDLE_MASK, method METHOD_MASK).
    pub fn kernel_call_first_page(&self) -> u32 {
        let span = ((HANDLE_MASK << HANDLE_SHIFT) | METHOD_MASK) * self.apicall_scale;
        self.first_method.wrapping_sub(span) & !(PAGE - 1)
    }

    /// End (exclusive, may be 2^32) of the METHOD_CALL range: the end of the page that holds FIRST_METHOD.
    pub fn kernel_call_end(&self) -> u64 {
        ((self.first_method & !(PAGE - 1)) as u64 + PAGE as u64).min(1 << 32)
    }

    /// Every page of the implicit and METHOD_CALL range.
    pub fn kernel_call_pages(&self) -> impl Iterator<Item = u32> {
        (self.kernel_call_first_page() as u64..self.kernel_call_end()).step_by(PAGE as usize).map(|p| p as u32)
    }
}

impl Default for ArchLayout {
    fn default() -> Self {
        ArchLayout::new(ARCH_ARM, false)
    }
}

/// The process's layout.
pub fn layout(emu: &Emu) -> ArchLayout {
    emu.kernel.layout
}

/// Maps the KData page and the trap pages of the kernel call range for `l`.
pub(super) fn map_pages(emu: &mut Emu, l: &ArchLayout) {
    let kdata = emu.kernel.threads.kdata_frame;
    cpu::set_pte(emu, l.kdata_page(), kdata | PTE_PRESENT);
    // Implicit kernel calls trap on fetch; their pages hold no data, so they share the kernel trap page's frame.
    let trap = cpu::pte(emu, KTRAP_PAGE) & PTE_FRAME_MASK;
    for page in l.kernel_call_pages() {
        cpu::set_pte(emu, page, trap | PTE_PRESENT | PTE_TRAP);
    }
}

fn unmap_pages(emu: &mut Emu, l: &ArchLayout) {
    cpu::set_pte(emu, l.kdata_page(), 0);
    for page in l.kernel_call_pages() {
        cpu::set_pte(emu, page, 0);
    }
}

/// Makes the process run on `arch` (from the executable's machine type). Only valid before the first thread exists:
/// it resets the CPU registers and moves the KData page and the kernel call range.
pub fn set_arch(emu: &mut Emu, arch: u32, fp_hard: bool) -> Result<(), String> {
    let new = ArchLayout::new(arch, fp_hard);
    let old = emu.kernel.layout;
    if new == old {
        return Ok(());
    }
    if threads::any(emu) {
        return Err("the CPU architecture cannot change once a thread exists".into());
    }
    unmap_pages(emu, &old);
    emu.core.set_arch(arch);
    emu.kernel.layout = new;
    map_pages(emu, &new);
    threads::update_kdata(emu);
    Ok(())
}
