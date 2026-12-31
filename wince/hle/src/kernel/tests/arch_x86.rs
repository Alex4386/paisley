//! An x86 process through the kernel: cdecl HLE calls with stack arguments, results in EAX and ST(0), guest
//! callbacks, tail calls, setjmp/longjmp, threads and the KData page at 0x5800.

use super::util::*;
use crate::api::{ApiCall, ApiResult};
use crate::emu::Emu;
use crate::kernel::{self, arch};
use std::cell::RefCell;
use wince_core::abi::*;

thread_local! {
    static REC: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

fn recorded() -> Vec<u32> {
    REC.with(|r| r.borrow().clone())
}

fn record(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let v = c.arg(e, 0);
    REC.with(|r| r.borrow_mut().push(v));
    ApiResult::Void
}

/// Records a double argument times 1000.
fn record_f64(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let v = c.arg_f64(e, 0);
    REC.with(|r| r.borrow_mut().push((v * 1000.0) as u32));
    ApiResult::Void
}

fn sum5(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    ApiResult::Ret((0..5).map(|i| c.arg(e, i)).sum())
}

fn half(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    ApiResult::f64(c.arg_f64(e, 0) / 2.0)
}

/// cb(fn): calls fn(10, 20, 30, 40, 50) and returns its result + 1.
fn callback(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let f = c.arg(e, 0);
    ApiResult::Ret(kernel::call_guest(e, f, &[10, 20, 30, 40, 50]) + 1)
}

/// tc(fn): ends the call by jumping to fn(7, 8, 9, 10).
fn tail(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let f = c.arg(e, 0);
    assert!(kernel::is_direct_trap(e, c));
    kernel::tail_call(e, f, &[7, 8, 9, 10])
}

/// A tiny x86 assembler: just the encodings the tests use.
struct X86(Vec<u8>);

impl X86 {
    fn b(&mut self, bytes: &[u8]) -> &mut Self {
        self.0.extend_from_slice(bytes);
        self
    }
    fn push_imm(&mut self, v: u32) -> &mut Self {
        self.b(&[0x68]).b(&v.to_le_bytes())
    }
    /// mov eax, imm32; call eax
    fn call(&mut self, addr: u32) -> &mut Self {
        self.b(&[0xB8]).b(&addr.to_le_bytes()).b(&[0xFF, 0xD0])
    }
    /// add esp, n
    fn pop_args(&mut self, n: u8) -> &mut Self {
        self.b(&[0x83, 0xC4, n])
    }
    /// push eax; call record; add esp, 4
    fn record_eax(&mut self, rec: u32) -> &mut Self {
        self.b(&[0x50]).call(rec).pop_args(4)
    }
    fn here(&self, base: u32) -> u32 {
        base + self.0.len() as u32
    }
    fn install(&self, emu: &mut Emu, base: u32) -> u32 {
        map(emu, base, self.0.len() as u32);
        crate::mem::write(emu, base, &self.0);
        base
    }
}

fn x86() -> T {
    REC.with(|r| r.borrow_mut().clear());
    let mut t = setup(0.0);
    arch::set_arch(&mut t.emu, ARCH_X86, false).unwrap();
    t
}

#[test]
fn cdecl_calls_results_and_callbacks() {
    let mut t = x86();
    let rec = thunk_fn("record", record);
    let rec_f = thunk_fn("record_f64", record_f64);
    let s5 = thunk_fn("sum5", sum5);
    let hf = thunk_fn("half", half);
    let cb = thunk_fn("cb", callback);
    let tc = thunk_fn("tc", tail);
    // Guest functions: fn(a..e) = a + e (cdecl), g(a, b, c, d) = a + d.
    let fns = 0x0003_0000;
    let mut f = X86(Vec::new());
    f.b(&[0x8B, 0x44, 0x24, 0x04, 0x03, 0x44, 0x24, 0x14, 0xC3]); // mov eax,[esp+4]; add eax,[esp+20]; ret
    let g = f.here(fns);
    f.b(&[0x8B, 0x44, 0x24, 0x04, 0x03, 0x44, 0x24, 0x10, 0xC3]); // mov eax,[esp+4]; add eax,[esp+16]; ret
    f.install(&mut t.emu, fns);

    let mut a = X86(Vec::new());
    a.b(&[0x89, 0xE3]); // mov ebx, esp
    for v in [5, 4, 3, 2, 1] {
        a.push_imm(v);
    }
    a.call(s5).pop_args(20).record_eax(rec);
    // half(3.0): the double goes low word first; the result comes back in ST(0).
    a.push_imm((3.0f64.to_bits() >> 32) as u32).push_imm(3.0f64.to_bits() as u32).call(hf).pop_args(8);
    a.b(&[0x83, 0xEC, 0x08, 0xDD, 0x1C, 0x24]); // sub esp, 8; fstp qword [esp]
    a.call(rec_f).pop_args(8);
    a.push_imm(fns).call(cb).pop_args(4).record_eax(rec);
    a.push_imm(g).call(tc).pop_args(4).record_eax(rec);
    a.b(&[0xA1]).b(&0x5808u32.to_le_bytes()).record_eax(rec); // mov eax, [PUserKData + 8] (thread id)
    a.b(&[0x29, 0xE3, 0x53]).call(rec).pop_args(4); // sub ebx, esp; push ebx; call record (ESP balance: 0)
    a.b(&[0x31, 0xC0, 0xC3]); // xor eax, eax; ret
    let entry = a.install(&mut t.emu, CODE_BASE);

    let tid = kernel::create_thread(&mut t.emu, entry, &[], 0, false);
    run_until_exit(&mut t.emu, 20);
    assert_eq!(crash_reason(&t.log), None);
    assert_eq!(recorded(), vec![15, 1500, 61, 17, tid, 0]);
}

#[test]
fn setjmp_longjmp_and_thread_arguments() {
    let mut t = x86();
    let rec = thunk_fn("record", record);
    let setjmp = thunk("setjmp");
    let longjmp = thunk("longjmp");
    let buf = 0x0004_0000;
    map(&mut t.emu, buf, 0x100);
    let mut a = X86(Vec::new());
    // The thread's argument: [esp+4].
    a.b(&[0x8B, 0x44, 0x24, 0x04]).record_eax(rec); // mov eax, [esp+4]
    a.b(&[0xBE]).b(&0x1234u32.to_le_bytes()); // mov esi, 0x1234 (callee-saved, restored by longjmp)
    a.push_imm(buf).call(setjmp).pop_args(4);
    a.b(&[0x85, 0xC0]); // test eax, eax
    let jnz = a.0.len();
    a.b(&[0x75, 0x00]); // jnz after
    a.b(&[0xBE]).b(&0x9999u32.to_le_bytes()); // mov esi, 0x9999
    a.push_imm(42).push_imm(buf).call(longjmp);
    let after = a.0.len();
    a.0[jnz + 1] = (after - jnz - 2) as u8;
    a.record_eax(rec);
    a.b(&[0x56]).call(rec).pop_args(4); // push esi; call record
    a.b(&[0xC3]); // ret (EAX = 42 from setjmp)
    let entry = a.install(&mut t.emu, CODE_BASE);
    kernel::create_thread(&mut t.emu, entry, &[0x77], 0, false);
    run_until_exit(&mut t.emu, 20);
    assert_eq!(crash_reason(&t.log), None);
    assert_eq!(recorded(), vec![0x77, 42, 0x1234]);
}

#[test]
fn system_info_reports_a_pentium() {
    let mut t = x86();
    host_thread_x86(&mut t.emu);
    map(&mut t.emu, 0x0005_0000, 0x100);
    api(&mut t.emu, "GetSystemInfo", &[0x0005_0000]);
    assert_eq!(crate::mem::r16(&mut t.emu, 0x0005_0000), crate::kernel::constants::PROCESSOR_ARCHITECTURE_INTEL as u32);
    assert_eq!(crate::mem::r32(&mut t.emu, 0x0005_0018), crate::kernel::constants::PROCESSOR_INTEL_PENTIUM);
}

/// A parked x86 thread (jmp $) so the API helpers have a current thread.
fn host_thread_x86(emu: &mut Emu) -> u32 {
    let code = X86(vec![0xEB, 0xFE]).install(emu, 0x0002_0000);
    kernel::create_thread(emu, code, &[], 0, true)
}
