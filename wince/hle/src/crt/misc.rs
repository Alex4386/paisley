//! Heap (malloc/new), the C++ array constructor/destructor iterators, _purecall, rand/srand and the sscanf entry point.

use super::constants::*;
use super::scanf::{scan, ScanArgs, ScanVal};
use super::util::{astr_bytes, def, write_units};
use crate::api::{ApiCall, ApiResult, ApiTable};
use crate::emu::Emu;
use crate::{kernel, mem};

// ── heap ──

/// malloc(0) returns a unique pointer, as in the MS CRT.
fn h_malloc(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    ApiResult::Ret(kernel::heap_alloc(e, c.regs[0].max(1), false))
}

fn h_calloc(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    match c.regs[0].checked_mul(c.regs[1]) {
        Some(n) => ApiResult::Ret(kernel::heap_alloc(e, n.max(1), true)),
        None => ApiResult::Ret(0),
    }
}

fn h_free(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    if c.regs[0] != 0 {
        kernel::heap_free(e, c.regs[0]);
    }
    ApiResult::Void
}

/// realloc(NULL, n) = malloc(n); realloc(p, 0) frees p and returns NULL.
fn h_realloc(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let (p, n) = (c.regs[0], c.regs[1]);
    if p == 0 {
        return ApiResult::Ret(kernel::heap_alloc(e, n.max(1), false));
    }
    if n == 0 {
        kernel::heap_free(e, p);
        return ApiResult::Ret(0);
    }
    ApiResult::Ret(kernel::heap_realloc(e, p, n))
}

fn h_msize(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    ApiResult::Ret(kernel::heap_size(e, c.regs[0]))
}

fn purecall(e: &mut Emu, _: &mut ApiCall) -> ApiResult {
    kernel::crash(e, "_purecall: pure virtual function call");
    ApiResult::NoReturn
}

// ── rand ──

/// One step of the MS LCG: (new seed, result).
pub fn rand_step(seed: u32) -> (u32, u32) {
    let s = seed.wrapping_mul(RAND_MUL).wrapping_add(RAND_ADD);
    (s, (s >> 16) & RAND_MAX)
}

fn r_srand(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    e.crt.rand.insert(c.tid, c.regs[0]);
    ApiResult::Void
}

fn r_rand(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let seed = e.crt.rand.get(&c.tid).copied().unwrap_or(1);
    let (s, r) = rand_step(seed);
    e.crt.rand.insert(c.tid, s);
    ApiResult::Ret(r)
}

// ── sscanf ──

struct EmuScan<'a> {
    e: &'a mut Emu,
    c: &'a ApiCall,
    idx: usize,
}

impl ScanArgs for EmuScan<'_> {
    fn next_ptr(&mut self) -> u32 {
        let v = self.c.arg(self.e, self.idx);
        self.idx += 1;
        v
    }
    fn store(&mut self, p: u32, v: ScanVal) {
        match v {
            ScanVal::Int { value, size } => match size {
                1 => mem::w8(self.e, p, value as u32),
                2 => mem::w16(self.e, p, value as u32),
                8 => mem::w64(self.e, p, value),
                _ => mem::w32(self.e, p, value as u32),
            },
            ScanVal::F32(f) => mem::w32(self.e, p, f.to_bits()),
            ScanVal::F64(f) => mem::w64(self.e, p, f.to_bits()),
            ScanVal::Bytes(b) => mem::write(self.e, p, &b),
            ScanVal::Wide(w) => write_units(self.e, p, &w),
        }
    }
}

/// sscanf(input, fmt, ...)
fn s_sscanf(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let input = astr_bytes(e, c.regs[0], None);
    let fmt = astr_bytes(e, c.regs[1], None);
    let mut a = EmuScan { e, c, idx: 2 };
    ApiResult::Ret(scan(&input, &fmt, &mut a, CP_ACP) as u32)
}

// ── C++ arrays ──

/// `eh vector constructor iterator'(ptr, size, count, ctor, dtor): ctor(ptr + i * size) for each element in order.
/// (A constructor that throws would destroy the built ones with dtor; CE exceptions do not unwind through HLE calls.)
fn eh_vector_ctor(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let (p, size, count, ctor) = (c.arg(e, 0), c.arg(e, 1), c.arg(e, 2) as i32, c.arg(e, 3));
    for i in 0..count.max(0) as u32 {
        kernel::call_guest(e, ctor, &[p.wrapping_add(i.wrapping_mul(size))]);
    }
    ApiResult::Void
}

/// `eh vector destructor iterator'(ptr, size, count, dtor): dtor for each element, last first.
fn eh_vector_dtor(e: &mut Emu, c: &mut ApiCall) -> ApiResult {
    let (p, size, count, dtor) = (c.arg(e, 0), c.arg(e, 1), c.arg(e, 2) as i32, c.arg(e, 3));
    for i in (0..count.max(0) as u32).rev() {
        kernel::call_guest(e, dtor, &[p.wrapping_add(i.wrapping_mul(size))]);
    }
    ApiResult::Void
}

pub fn register(t: &mut ApiTable) {
    def(t, "malloc", h_malloc);
    def(t, "calloc", h_calloc);
    def(t, "free", h_free);
    def(t, "realloc", h_realloc);
    def(t, "_msize", h_msize);
    def(t, "??2@YAPAXI@Z", h_malloc);
    def(t, "??3@YAXPAX@Z", h_free);
    // operator new[] / delete[], and their nothrow forms (malloc already returns NULL on failure).
    def(t, "??_U@YAPAXI@Z", h_malloc);
    def(t, "??_V@YAXPAX@Z", h_free);
    def(t, "??_U@YAPAXIABUnothrow_t@std@@@Z", h_malloc);
    def(t, "??_V@YAXPAXABUnothrow_t@std@@@Z", h_free);
    def(t, "??_L@YAXPAXIHP6AX0@Z1@Z", eh_vector_ctor);
    def(t, "??_M@YAXPAXIHP6AX0@Z@Z", eh_vector_dtor);
    def(t, "_purecall", purecall);
    def(t, "setjmp", super::setjmp::setjmp);
    def(t, "longjmp", super::setjmp::longjmp);
    def(t, "srand", r_srand);
    def(t, "rand", r_rand);
    def(t, "sscanf", s_sscanf);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ms_lcg_sequence() {
        // The MS CRT with the default seed 1 yields 41, 18467, 6334, 26500, 19169.
        let mut s = 1;
        let mut got = vec![];
        for _ in 0..5 {
            let (ns, r) = rand_step(s);
            s = ns;
            got.push(r);
        }
        assert_eq!(got, vec![41, 18467, 6334, 26500, 19169]);
    }
}
