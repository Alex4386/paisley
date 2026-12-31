//! Implicit kernel calls: guest code that jumps to PRIV_IMPLICIT_CALL(hid, mid) instead of a coredll import.

use super::util::*;
use crate::kernel::arch::ArchLayout;
use crate::kernel::implicit;
use crate::kernel::{self, constants::*};
use wince_core::abi::{ARCH_ARM, ARCH_MIPS, ARCH_X86};

/// psyscall.h PRIV_IMPLICIT_CALL(hid, mid) on ARM.
fn implicit_call(hid: u32, mid: u32) -> u32 {
    FIRST_METHOD_ARM - ((hid << HANDLE_SHIFT) | mid) * APICALL_SCALE_ARM
}

fn arm() -> ArchLayout {
    ArchLayout::new(ARCH_ARM, false)
}

#[test]
fn kernel_call_ranges_follow_the_cpu() {
    // psyscall.h: MIPS FIRST_METHOD 0xFFFFFC02 / scale 4, x86 0xFFFFFE00 / scale 2.
    let mips = ArchLayout::new(ARCH_MIPS, false);
    let terminate = FIRST_METHOD_MIPS - ((SH_CURPROC << HANDLE_SHIFT) | ID_PROC_TERMINATE) * APICALL_SCALE_MIPS;
    assert!(implicit::is_kernel_call(&mips, terminate));
    assert_eq!(implicit::decode(&mips, terminate), Some((SH_CURPROC, ID_PROC_TERMINATE)));
    let x86 = ArchLayout::new(ARCH_X86, false);
    let terminate = FIRST_METHOD_X86 - ((SH_CURPROC << HANDLE_SHIFT) | ID_PROC_TERMINATE) * APICALL_SCALE_X86;
    assert!(implicit::is_kernel_call(&x86, terminate));
    assert_eq!(implicit::decode(&x86, terminate), Some((SH_CURPROC, ID_PROC_TERMINATE)));
    // The x86 range runs to the end of the address space; ARM's ends at its METHOD_CALL page.
    assert!(implicit::is_kernel_call(&x86, 0xFFFF_FFFE));
    assert_eq!(x86.kernel_call_end(), 1 << 32);
    assert!(!implicit::is_kernel_call(&arm(), 0xFFFF_FFFE));
    // KData: 0xFFFFC800 on ARM, 0x5800 elsewhere (kfuncs.h).
    assert_eq!(arm().kdata, 0xFFFF_C800);
    assert_eq!(mips.kdata, 0x5800);
    assert_eq!(x86.kdata_tid(), 0x5808);
}

/// ID_PROC_TERMINATE and ID_THREAD_GETTHREADPRIO (psyscall.h).
const ID_PROC_TERMINATE: u32 = ID_HCALL0;
const ID_THREAD_GETTHREADPRIO: u32 = ID_HCALL0 + 3;

#[test]
fn decodes_the_crt_exit_address() {
    // A statically linked CE C runtime ends the process with a jump to 0xF000F7F8.
    let pc = implicit_call(SH_CURPROC, ID_PROC_TERMINATE);
    assert_eq!(pc, 0xF000_F7F8);
    assert!(implicit::is_kernel_call(&arm(), pc));
    assert_eq!(implicit::decode(&arm(), pc), Some((SH_CURPROC, ID_PROC_TERMINATE)));
    assert_eq!(implicit::api_name(SH_CURPROC, ID_PROC_TERMINATE), Some("TerminateProcess"));
    assert_eq!(implicit::api_name(SH_CURTHREAD, ID_THREAD_GETTHREADPRIO), Some("GetThreadPriority"));
    assert_eq!(implicit::api_name(SH_CURPROC, ID_ALLHANDLE_FREE), Some("CloseHandle"));
    assert_eq!(implicit::api_name(SH_WIN32, ID_HCALL0), None);
    // HLE thunks start above the kernel call range.
    assert!(!implicit::is_kernel_call(&arm(), crate::loader::constants::THUNK_BASE));
}

#[test]
fn terminate_process_through_the_kernel_ends_the_process() {
    let mut t = setup(0.0);
    let code = Asm::new(CODE_BASE)
        .mov_imm(0, CURRENT_PROCESS_HANDLE)
        .mov_imm(1, 7)
        .call(implicit_call(SH_CURPROC, ID_PROC_TERMINATE))
        // Never reached: TerminateProcess on the own process does not return.
        .mov_imm(0, 99)
        .bx_lr()
        .install(&mut t.emu);
    kernel::create_thread(&mut t.emu, code, &[], 0, false);
    run_until_exit(&mut t.emu, 10);
    assert_eq!(crash_reason(&t.log), None);
    assert_eq!(exit_detail(&t.log).as_deref(), Some("exit code 0x7"));
}

#[test]
fn implicit_thread_call_returns_to_the_caller() {
    let mut t = setup(0.0);
    let code = Asm::new(CODE_BASE)
        .push_r4_lr()
        .mov_imm(0, CURRENT_THREAD_HANDLE)
        .call(implicit_call(SH_CURTHREAD, ID_THREAD_GETTHREADPRIO))
        .pop_r4_pc()
        .install(&mut t.emu);
    kernel::create_thread(&mut t.emu, code, &[], 0, false);
    run_until_exit(&mut t.emu, 10);
    assert_eq!(crash_reason(&t.log), None);
    assert_eq!(exit_detail(&t.log), Some(format!("exit code 0x{:x}", THREAD_PRIORITY_NORMAL)));
}

#[test]
fn unsupported_kernel_call_crashes_with_its_api_set() {
    let mut t = setup(0.0);
    let code = Asm::new(CODE_BASE).call(implicit_call(SH_WIN32, 5)).bx_lr().install(&mut t.emu);
    kernel::create_thread(&mut t.emu, code, &[], 0, false);
    run_until_exit(&mut t.emu, 10);
    let reason = crash_reason(&t.log).expect("crashed");
    assert!(reason.contains("API set 0, method 5"), "{reason}");
}

#[test]
fn process_exit_code_and_foreign_handles() {
    let mut t = setup(0.0);
    let out = 0x0030_0000;
    map(&mut t.emu, out, 4);
    assert_eq!(ret(api(&mut t.emu, "GetExitCodeProcess", &[CURRENT_PROCESS_HANDLE, out])), 1);
    assert_eq!(crate::mem::r32(&mut t.emu, out), STILL_ACTIVE);
    assert_eq!(ret(api(&mut t.emu, "GetExitCodeProcess", &[PROCESS_ID, out])), 1);
    assert_eq!(ret(api(&mut t.emu, "TerminateProcess", &[0x1234, 0])), 0);
    assert!(!kernel::exited(&t.emu));
}
