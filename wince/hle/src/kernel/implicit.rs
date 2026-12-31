//! Implicit kernel calls. Code built with CE's private headers (psyscall.h) calls the kernel by jumping to
//! PRIV_IMPLICIT_CALL(hid, mid) = FIRST_METHOD - ((hid << HANDLE_SHIFT) | mid) * APICALL_SCALE instead of through a
//! coredll export: statically linked C runtimes end the process this way, with
//! TerminateProcess(GetCurrentProcess(), code) at IMPLICIT_CALL(SH_CURPROC, ID_PROC_TERMINATE). The kernel maps
//! each handle id to an API set whose methods are coredll exports with the same arguments, the handle first.

use super::arch::ArchLayout;
use super::constants::*;
use crate::api::ApiDef;
use crate::emu::Emu;

/// ProcMthds from ID_HCALL0 on (psyscall.h ID_PROC_*; ID_HCALL2 is unused).
const PROC_METHODS: &[Option<&str>] = &[
    Some("TerminateProcess"),
    Some("GetExitCodeProcess"),
    None,
    Some("FlushInstructionCache"),
    Some("ReadProcessMemory"),
    Some("WriteProcessMemory"),
    Some("DebugActiveProcess"),
    Some("GetModuleInformation"),
];

/// ThrdMthds from ID_HCALL0 on (psyscall.h ID_THREAD_*).
const THREAD_METHODS: &[Option<&str>] = &[
    Some("SuspendThread"),
    Some("ResumeThread"),
    Some("SetThreadPriority"),
    Some("GetThreadPriority"),
    Some("GetExitCodeThread"),
    Some("GetThreadContext"),
    Some("SetThreadContext"),
    Some("TerminateThread"),
    Some("CeGetThreadPriority"),
    Some("CeSetThreadPriority"),
    Some("CeGetThreadQuantum"),
    Some("CeSetThreadQuantum"),
];

/// True for an address in the implicit call or METHOD_CALL range of `l`.
pub fn is_kernel_call(l: &ArchLayout, pc: u32) -> bool {
    pc >= l.kernel_call_first_page() && (pc as u64) < l.kernel_call_end()
}

/// (hid, mid) of an implicit call address; None for METHOD_CALL addresses and misaligned ones.
pub fn decode(l: &ArchLayout, pc: u32) -> Option<(u32, u32)> {
    let (first, scale) = (l.first_method, l.apicall_scale);
    if pc >= first || !(first - pc).is_multiple_of(scale) {
        return None;
    }
    let index = (first - pc) / scale;
    let hid = index >> HANDLE_SHIFT;
    (hid <= HANDLE_MASK).then_some((hid, index & METHOD_MASK))
}

/// The coredll export an implicit call stands for.
pub fn api_name(hid: u32, mid: u32) -> Option<&'static str> {
    let table = match hid {
        SH_CURPROC => PROC_METHODS,
        SH_CURTHREAD => THREAD_METHODS,
        _ => return None,
    };
    if mid == ID_ALLHANDLE_FREE {
        return Some("CloseHandle");
    }
    table.get(mid.checked_sub(ID_HCALL0)? as usize).copied().flatten()
}

/// The HLE function behind a kernel call address, or a description of the unsupported call.
pub fn resolve(emu: &Emu, pc: u32) -> Result<ApiDef, String> {
    let l = emu.kernel.layout;
    let Some((hid, mid)) = decode(&l, pc) else {
        return Err(format!("unsupported handle method call 0x{pc:08x} (METHOD_CALL {})", method_index(&l, pc)));
    };
    let Some(name) = api_name(hid, mid) else {
        return Err(format!("unsupported implicit kernel call 0x{pc:08x} (API set {hid}, method {mid})"));
    };
    Ok(emu.api.get(COREDLL, name).unwrap_or(ApiDef { dll: COREDLL, name, func: crate::loader::unimplemented }))
}

fn method_index(l: &ArchLayout, pc: u32) -> u32 {
    pc.wrapping_sub(l.first_method) / l.apicall_scale
}

const COREDLL: &str = "coredll.dll";
