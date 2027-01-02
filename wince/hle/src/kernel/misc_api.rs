//! Debug output, the OS version, process creation (unsupported: one process) and exit, and the SEH helpers.

use super::constants::*;
use crate::api::{ApiCall, ApiResult, ApiTable};
use crate::emu::Emu;
use crate::mem;
use crate::platform::LogLevel;

/// SHELLEXECUTEINFO.lpFile offset (cbSize, fMask, hwnd, lpVerb, lpFile).
const SEI_LP_FILE: u32 = 16;

pub fn register(t: &mut ApiTable) {
    const D: &str = "coredll.dll";
    t.def(D, "OutputDebugStringW", output_debug_string);
    t.def(D, "GetVersionExW", get_version_ex);
    t.def(D, "CreateProcessW", create_process);
    t.def(D, "TerminateProcess", terminate_process);
    t.def(D, "GetExitCodeProcess", get_exit_code_process);
    t.def(D, "ShellExecuteEx", shell_execute_ex);
    t.def(D, "_XcptFilter", xcpt_filter);
    t.def(D, "__C_specific_handler", c_specific_handler);
}

fn output_debug_string(emu: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let p = c.arg(emu, 0);
    if p != 0 {
        let s = mem::wstr(emu, p, Some(4096));
        emu.log(LogLevel::Info, "debug", s.trim_end_matches(['\r', '\n']));
    }
    ApiResult::Void
}

/// GetVersionExW(lpVersionInformation): Windows CE 5.0. The caller sets dwOSVersionInfoSize; a smaller buffer fails
/// with ERROR_INSUFFICIENT_BUFFER.
fn get_version_ex(emu: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let p = c.arg(emu, 0);
    if p == 0 {
        c.set_last_error(emu, ERROR_INVALID_PARAMETER);
        return ApiResult::Ret(0);
    }
    if mem::r32(emu, p) < SIZEOF_OSVERSIONINFOW {
        c.set_last_error(emu, ERROR_INSUFFICIENT_BUFFER);
        return ApiResult::Ret(0);
    }
    mem::w32(emu, p + OSVI_MAJOR, CE_MAJOR_VERSION);
    mem::w32(emu, p + OSVI_MINOR, CE_MINOR_VERSION);
    mem::w32(emu, p + OSVI_BUILD, CE_BUILD_NUMBER);
    mem::w32(emu, p + OSVI_PLATFORM, VER_PLATFORM_WIN32_CE);
    mem::fill(emu, p + OSVI_CSD, (SIZEOF_OSVERSIONINFOW - OSVI_CSD) as usize, 0);
    ApiResult::Ret(1)
}

/// CreateProcessW(lpApplicationName, lpCommandLine, ...): only one process is emulated.
fn create_process(emu: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let (app, cmd) = (c.arg(emu, 0), c.arg(emu, 1));
    let app = if app != 0 { mem::wstr(emu, app, Some(260)) } else { String::new() };
    let cmd = if cmd != 0 { mem::wstr(emu, cmd, Some(1024)) } else { String::new() };
    emu.log(LogLevel::Warn, "kernel", &format!("CreateProcessW(\"{app}\", \"{cmd}\") is not supported"));
    c.set_last_error(emu, ERROR_FILE_NOT_FOUND);
    ApiResult::Ret(0)
}

/// The emulated process: GetCurrentProcess()'s pseudo handle, or its id (a CE 5 process id is its handle).
fn is_own_process(h: u32) -> bool {
    h == CURRENT_PROCESS_HANDLE || h == PROCESS_ID
}

/// TerminateProcess(hProcess, uExitCode): only the emulated process exists, so this ends it.
fn terminate_process(emu: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let (h, code) = (c.arg(emu, 0), c.arg(emu, 1));
    if !is_own_process(h) {
        c.set_last_error(emu, ERROR_INVALID_HANDLE);
        return ApiResult::Ret(0);
    }
    super::exit_process(emu, code);
    ApiResult::NoReturn
}

/// GetExitCodeProcess(hProcess, lpExitCode): the caller's own process is still running.
fn get_exit_code_process(emu: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let (h, out) = (c.arg(emu, 0), c.arg(emu, 1));
    if !is_own_process(h) || out == 0 {
        c.set_last_error(emu, if out == 0 { ERROR_INVALID_PARAMETER } else { ERROR_INVALID_HANDLE });
        return ApiResult::Ret(0);
    }
    mem::w32(emu, out, STILL_ACTIVE);
    ApiResult::Ret(1)
}

fn shell_execute_ex(emu: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let p = c.arg(emu, 0);
    let file = if p != 0 {
        let f = mem::r32(emu, p + SEI_LP_FILE);
        if f != 0 { mem::wstr(emu, f, Some(260)) } else { String::new() }
    } else {
        String::new()
    };
    emu.log(LogLevel::Warn, "kernel", &format!("ShellExecuteEx(\"{file}\") is not supported"));
    c.set_last_error(emu, ERROR_FILE_NOT_FOUND);
    ApiResult::Ret(0)
}

/// _XcptFilter(code, EXCEPTION_POINTERS*): no exceptions are raised into the guest, so let them propagate.
fn xcpt_filter(emu: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let code = c.arg(emu, 0);
    emu.log(LogLevel::Warn, "kernel", &format!("_XcptFilter(0x{code:08x}): continuing search"));
    ApiResult::Ret(EXCEPTION_CONTINUE_SEARCH)
}

/// __C_specific_handler(ExceptionRecord, EstablisherFrame, ContextRecord, DispatcherContext)
fn c_specific_handler(emu: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let rec = c.arg(emu, 0);
    let code = if rec != 0 { mem::r32(emu, rec) } else { 0 };
    emu.log(LogLevel::Warn, "kernel", &format!("__C_specific_handler(code 0x{code:08x}): continuing search"));
    ApiResult::Ret(EXCEPTION_DISPOSITION_CONTINUE_SEARCH)
}
