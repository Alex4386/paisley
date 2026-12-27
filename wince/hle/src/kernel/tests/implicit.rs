//! Implicit kernel calls: guest code that jumps to PRIV_IMPLICIT_CALL(hid, mid) instead of a coredll import.

use super::util::*;
use crate::kernel::implicit;
use crate::kernel::{self, constants::*};

/// psyscall.h PRIV_IMPLICIT_CALL(hid, mid).
fn implicit_call(hid: u32, mid: u32) -> u32 {
    FIRST_METHOD - ((hid << HANDLE_SHIFT) | mid) * APICALL_SCALE
}

/// ID_PROC_TERMINATE and ID_THREAD_GETTHREADPRIO (psyscall.h).
const ID_PROC_TERMINATE: u32 = ID_HCALL0;
const ID_THREAD_GETTHREADPRIO: u32 = ID_HCALL0 + 3;

#[test]
fn decodes_the_crt_exit_address() {
    // A statically linked CE C runtime ends the process with a jump to 0xF000F7F8.
    let pc = implicit_call(SH_CURPROC, ID_PROC_TERMINATE);
    assert_eq!(pc, 0xF000_F7F8);
    assert!(implicit::is_kernel_call(pc));
    assert_eq!(implicit::decode(pc), Some((SH_CURPROC, ID_PROC_TERMINATE)));
    assert_eq!(implicit::api_name(SH_CURPROC, ID_PROC_TERMINATE), Some("TerminateProcess"));
    assert_eq!(implicit::api_name(SH_CURTHREAD, ID_THREAD_GETTHREADPRIO), Some("GetThreadPriority"));
    assert_eq!(implicit::api_name(SH_CURPROC, ID_ALLHANDLE_FREE), Some("CloseHandle"));
    assert_eq!(implicit::api_name(SH_WIN32, ID_HCALL0), None);
    // HLE thunks start above the kernel call range.
    assert!(!implicit::is_kernel_call(crate::loader::constants::THUNK_BASE));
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
