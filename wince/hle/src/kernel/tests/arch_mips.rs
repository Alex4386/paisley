//! A MIPS process through the kernel: o32 HLE calls ($a0-$a3, the home area, stack arguments from SP+16), results
//! in $v0/$v1 and $f0, guest callbacks, tail calls, setjmp/longjmp, threads and the KData page at 0x5800.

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

fn sum5(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    ApiResult::Ret((0..5).map(|i| c.arg(e, i)).sum())
}

fn half(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    ApiResult::f64(c.arg_f64(e, 0) / 2.0)
}

fn callback(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let f = c.arg(e, 0);
    ApiResult::Ret(kernel::call_guest(e, f, &[10, 20, 30, 40, 50]) + 1)
}

fn tail(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let f = c.arg(e, 0);
    kernel::tail_call(e, f, &[7, 8, 9, 10])
}

// MIPS GPRs used below.
const ZERO: u32 = 0;
const V0: u32 = 2;
const V1: u32 = 3;
const A0: u32 = 4;
const A1: u32 = 5;
const A2: u32 = 6;
const A3: u32 = 7;
const T0: u32 = 8;
const S0: u32 = 16;
const T9: u32 = 25;
const SP: u32 = 29;
const RA: u32 = 31;

/// A tiny MIPS assembler: just the encodings the tests use (MIPS I).
struct Mips(Vec<u32>);

impl Mips {
    fn w(&mut self, v: u32) -> &mut Self {
        self.0.push(v);
        self
    }
    fn addiu(&mut self, rt: u32, rs: u32, imm: i16) -> &mut Self {
        self.w(0x2400_0000 | (rs << 21) | (rt << 16) | imm as u16 as u32)
    }
    fn li(&mut self, rt: u32, v: u32) -> &mut Self {
        self.w(0x3C00_0000 | (rt << 16) | (v >> 16)).w(0x3400_0000 | (rt << 21) | (rt << 16) | (v & 0xFFFF))
    }
    fn sw(&mut self, rt: u32, off: i16, base: u32) -> &mut Self {
        self.w(0xAC00_0000 | (base << 21) | (rt << 16) | off as u16 as u32)
    }
    fn lw(&mut self, rt: u32, off: i16, base: u32) -> &mut Self {
        self.w(0x8C00_0000 | (base << 21) | (rt << 16) | off as u16 as u32)
    }
    fn addu(&mut self, rd: u32, rs: u32, rt: u32) -> &mut Self {
        self.w(0x0000_0021 | (rs << 21) | (rt << 16) | (rd << 11))
    }
    fn subu(&mut self, rd: u32, rs: u32, rt: u32) -> &mut Self {
        self.w(0x0000_0023 | (rs << 21) | (rt << 16) | (rd << 11))
    }
    /// li t9, addr; jalr t9; nop
    fn call(&mut self, addr: u32) -> &mut Self {
        self.li(T9, addr).w(0x0000_0009 | (T9 << 21) | (RA << 11)).w(0)
    }
    /// jr ra; nop
    fn ret(&mut self) -> &mut Self {
        self.w(0x0000_0008 | (RA << 21)).w(0)
    }
    /// bne rs, rt, +off instructions (from the delay slot); then a nop delay slot.
    fn bne(&mut self, rs: u32, rt: u32, off: i16) -> &mut Self {
        self.w(0x1400_0000 | (rs << 21) | (rt << 16) | off as u16 as u32).w(0)
    }
    fn record(&mut self, reg: u32, rec: u32) -> &mut Self {
        self.addu(A0, reg, ZERO).call(rec)
    }
    fn here(&self, base: u32) -> u32 {
        base + 4 * self.0.len() as u32
    }
    fn install(&self, emu: &mut Emu, base: u32) -> u32 {
        map(emu, base, 4 * self.0.len() as u32);
        let bytes: Vec<u8> = self.0.iter().flat_map(|v| v.to_le_bytes()).collect();
        crate::mem::write(emu, base, &bytes);
        base
    }
}

fn mips(fp_hard: bool) -> T {
    REC.with(|r| r.borrow_mut().clear());
    let mut t = setup(0.0);
    arch::set_arch(&mut t.emu, ARCH_MIPS, fp_hard).unwrap();
    t
}

#[test]
fn o32_calls_results_and_callbacks() {
    let mut t = mips(false);
    let rec = thunk_fn("record", record);
    let s5 = thunk_fn("sum5", sum5);
    let hf = thunk_fn("half", half);
    let cb = thunk_fn("cb", callback);
    let tc = thunk_fn("tc", tail);
    // Guest functions: f(a..e) = a + e (e at SP+16), g(a, b, c, d) = a + d.
    let fns = 0x0003_0000;
    let mut f = Mips(Vec::new());
    f.lw(T0, 16, SP).addu(V0, A0, T0).ret();
    let g = f.here(fns);
    f.addu(V0, A0, A3).ret();
    f.install(&mut t.emu, fns);

    let mut a = Mips(Vec::new());
    a.addiu(SP, SP, -32).sw(RA, 28, SP).addu(S0, SP, ZERO);
    a.addiu(A0, ZERO, 1).addiu(A1, ZERO, 2).addiu(A2, ZERO, 3).addiu(A3, ZERO, 4).addiu(T0, ZERO, 5).sw(T0, 16, SP);
    a.call(s5).record(V0, rec);
    // half(3.0) without a hardware FPU: the double in $a0/$a1, the result in $v0/$v1.
    a.li(A0, 3.0f64.to_bits() as u32).li(A1, (3.0f64.to_bits() >> 32) as u32).call(hf);
    a.record(V1, rec);
    a.li(A0, fns).call(cb).record(V0, rec);
    a.li(A0, g).call(tc).record(V0, rec);
    a.lw(T0, 0x5808, ZERO).record(T0, rec); // [PUserKData + 8]: the thread id
    a.subu(T0, S0, SP).record(T0, rec); // SP balance: 0
    a.lw(RA, 28, SP).addiu(SP, SP, 32).addu(V0, ZERO, ZERO).ret();
    let entry = a.install(&mut t.emu, CODE_BASE);

    let tid = kernel::create_thread(&mut t.emu, entry, &[], 0, false);
    run_until_exit(&mut t.emu, 20);
    assert_eq!(crash_reason(&t.log), None);
    assert_eq!(recorded(), vec![15, (1.5f64.to_bits() >> 32) as u32, 61, 17, tid, 0]);
}

#[test]
fn setjmp_longjmp_and_thread_arguments() {
    let mut t = mips(false);
    let rec = thunk_fn("record", record);
    let setjmp = thunk("setjmp");
    let longjmp = thunk("longjmp");
    let buf = 0x0004_0000;
    map(&mut t.emu, buf, 0x100);
    let mut a = Mips(Vec::new());
    a.addiu(SP, SP, -32).sw(RA, 28, SP);
    a.record(A0, rec); // the thread argument
    a.li(S0, 0x1234).li(A0, buf).call(setjmp);
    // To `after`: the offset counts from the delay slot, past it and the 9 instructions of the longjmp call.
    a.bne(V0, ZERO, 10);
    a.li(S0, 0x9999).addiu(A1, ZERO, 42).li(A0, buf).call(longjmp);
    a.record(V0, rec).record(S0, rec);
    a.lw(RA, 28, SP).addiu(SP, SP, 32).ret();
    let entry = a.install(&mut t.emu, CODE_BASE);
    kernel::create_thread(&mut t.emu, entry, &[0x77], 0, false);
    run_until_exit(&mut t.emu, 20);
    assert_eq!(crash_reason(&t.log), None);
    assert_eq!(recorded(), vec![0x77, 42, 0x1234]);
}

#[test]
fn hardware_fpu_images_use_cp1_registers() {
    let mut t = mips(true);
    let code = Mips(vec![0x1000_FFFF, 0]).install(&mut t.emu, 0x0002_0000); // b . ; nop
    kernel::create_thread(&mut t.emu, code, &[], 0, true);
    // A leading double argument travels in $f12/$f13 (FR = 0 pair).
    let b = 5.0f64.to_bits();
    t.emu.core.set_fpr(12, b & 0xFFFF_FFFF);
    t.emu.core.set_fpr(13, b >> 32);
    let def = crate::api::ApiDef { dll: "test.dll", name: "half", func: half };
    let r = call_def(&mut t.emu, def, &[0, 0, 0, 0], 0, false);
    assert!(matches!(r, ApiResult::RetFloat { v, single: false } if v == 2.5));
}
