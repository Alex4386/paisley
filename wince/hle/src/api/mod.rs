//! HLE call plumbing shared by every module: the API table, the per-call context and results.
//! Owner: loader agent (may add helpers; must not change the signatures below).

pub mod ordinals;
pub mod ordinals_mangled;
pub mod ordinals_mips;

use crate::emu::Emu;

/// Export name for (dll, ordinal): `ordinals::ordinal_name`, then the C++-mangled exports (operator new/delete,
/// type_info, ...) that the generated table lacks. Use this instead of `ordinals::ordinal_name`.
pub fn export_name(dll: &str, ordinal: u16) -> Option<&'static str> {
    ordinals::ordinal_name(dll, ordinal).or_else(|| {
        let (_, t) = mangled_tables().find(|(d, _)| d.eq_ignore_ascii_case(dll))?;
        t.binary_search_by_key(&ordinal, |e| e.0).ok().map(|i| t[i].1)
    })
}

/// `export_name` for an image of CPU `arch` (wince_core::abi::ARCH_*): MIPS coredll numbers its runtime helpers
/// differently (`ordinals_mips`).
pub fn export_name_for(arch: u32, dll: &str, ordinal: u16) -> Option<&'static str> {
    if arch == wince_core::abi::ARCH_MIPS && dll.eq_ignore_ascii_case("coredll.dll") {
        if let Some(n) = ordinals_mips::mips_coredll(ordinal) {
            return n;
        }
    }
    export_name(dll, ordinal)
}

/// The ordinal tables of C++ DLLs: the libce .def ones and the recovered MFC ones.
fn mangled_tables() -> impl Iterator<Item = &'static (&'static str, &'static [(u16, &'static str)])> {
    ordinals_mangled::MANGLED_ORDINAL_TABLES.iter().chain(crate::mfc::ordinals::MFC_ORDINAL_TABLES)
}

/// True if `name` is a known export of HLE DLL `dll` (lower-case with ".dll") in the ordinal tables.
pub fn is_known_export(dll: &str, name: &str) -> bool {
    ordinals::ORDINAL_TABLES
        .iter()
        .chain(mangled_tables())
        .any(|(d, t)| d.eq_ignore_ascii_case(dll) && t.iter().any(|(_, n)| *n == name))
}
use crate::kernel::ThreadId;
use std::collections::HashMap;

/// An HLE implementation. Read arguments with `c.arg(emu, i)`.
pub type ApiFn = fn(&mut Emu, &mut ApiCall) -> ApiResult;

/// A predicate the scheduler polls while a thread is blocked. Capture plain data (handles, ids) only.
pub type WaitPred = Box<dyn Fn(&Emu) -> bool>;

pub struct WaitSpec {
    /// Wake when this returns true. None = wake only on timeout.
    pub until: Option<WaitPred>,
    /// Wake after this many ms even if `until` is still false. None = no timeout.
    pub timeout_ms: Option<u32>,
}

pub enum ApiResult {
    /// R0 = value.
    Ret(u32),
    /// R0 = lo, R1 = hi (__int64; doubles of ARM runtime helpers that work on raw bits).
    Ret64(u32, u32),
    /// A float (`single`) or double result, returned where the CPU's convention puts one (R0/R1, $v0/$v1 or $f0,
    /// ST(0)).
    RetFloat { v: f64, single: bool },
    /// void: R0 = 0.
    Void,
    /// Suspend the thread; the trap re-executes when it wakes, with `retry + 1` and `timed_out` set.
    /// Implementations must therefore be idempotent until they commit.
    Block(WaitSpec),
    /// The implementation already set PC and registers (longjmp, ExitThread, ...).
    NoReturn,
}

impl ApiResult {
    pub fn bool(b: bool) -> ApiResult {
        ApiResult::Ret(b as u32)
    }
    pub fn f64(v: f64) -> ApiResult {
        ApiResult::RetFloat { v, single: false }
    }
    pub fn f32(v: f32) -> ApiResult {
        ApiResult::RetFloat { v: v as f64, single: true }
    }
    /// The words a 32-bit-register convention returns (R0, R1): (lo, hi). Non-value results give (0, None).
    pub fn words(&self) -> (u32, Option<u32>) {
        match *self {
            ApiResult::Ret(v) => (v, None),
            ApiResult::Ret64(lo, hi) => (lo, Some(hi)),
            ApiResult::RetFloat { v, single: true } => ((v as f32).to_bits(), None),
            ApiResult::RetFloat { v, single: false } => (v.to_bits() as u32, Some((v.to_bits() >> 32) as u32)),
            _ => (0, None),
        }
    }
}

/// Context of one HLE invocation.
pub struct ApiCall {
    pub dll: &'static str,
    pub name: &'static str,
    pub tid: ThreadId,
    /// 0 on the first invocation, +1 on each re-invocation after Block.
    pub retry: u32,
    /// The re-invocation happened because the WaitSpec timeout elapsed.
    pub timed_out: bool,
    /// Address of the fifth argument word: ARM SP, MIPS SP + 16 (past the home area), x86 ESP + 20.
    pub sp: u32,
    /// The first four argument words (ARM R0..R3, MIPS $a0..$a3, x86 [ESP + 4..20]).
    pub regs: [u32; 4],
}

impl ApiCall {
    /// i-th 32-bit argument word: regs[0..4], then [sp + 4*(i-4)].
    pub fn arg(&self, emu: &mut Emu, i: usize) -> u32 {
        if i < 4 { self.regs[i] } else { crate::mem::r32(emu, self.sp.wrapping_add(4 * (i as u32 - 4))) }
    }
    pub fn arg_i(&self, emu: &mut Emu, i: usize) -> i32 {
        self.arg(emu, i) as i32
    }
    /// A double in words i (low) and i+1 (high). WinCE ARM does not align doubles to an even word. MIPS
    /// hardware-FPU images pass a leading one in $f12/$f14.
    pub fn arg_f64(&self, emu: &mut Emu, i: usize) -> f64 {
        if let Some(v) = crate::kernel::callconv::mips_fp_arg(emu, i, false) {
            return v;
        }
        let lo = self.arg(emu, i) as u64;
        let hi = self.arg(emu, i + 1) as u64;
        f64::from_bits(lo | (hi << 32))
    }
    pub fn arg_f32(&self, emu: &mut Emu, i: usize) -> f32 {
        if let Some(v) = crate::kernel::callconv::mips_fp_arg(emu, i, true) {
            return v as f32;
        }
        f32::from_bits(self.arg(emu, i))
    }
    pub fn set_last_error(&self, emu: &mut Emu, code: u32) {
        crate::kernel::set_last_error(emu, self.tid, code);
    }
}

#[derive(Clone, Copy)]
pub struct ApiDef {
    pub dll: &'static str,
    pub name: &'static str,
    pub func: ApiFn,
}

/// All HLE exports, keyed by (lower-case dll with ".dll", export name).
#[derive(Default)]
pub struct ApiTable {
    map: HashMap<(&'static str, &'static str), ApiDef>,
    /// Implementations `replace` took the place of.
    originals: HashMap<(&'static str, &'static str), ApiDef>,
}

impl ApiTable {
    /// Registers an export. Panics on duplicates: every API has exactly one owner (docs/api-owners.md).
    pub fn def(&mut self, dll: &'static str, name: &'static str, func: ApiFn) {
        let prev = self.map.insert((dll, name), ApiDef { dll, name, func });
        assert!(prev.is_none(), "duplicate HLE definition {dll}!{name}");
    }
    /// Puts `func` in place of an export (a host DLL plugin over a built-in DLL); the implementation it replaces, if
    /// any, stays reachable through `original`.
    pub fn replace(&mut self, dll: &'static str, name: &'static str, func: ApiFn) {
        if let Some(prev) = self.map.insert((dll, name), ApiDef { dll, name, func }) {
            self.originals.entry((dll, name)).or_insert(prev);
        }
    }
    /// The implementation `replace` took the place of.
    pub fn original(&self, dll: &str, name: &str) -> Option<ApiDef> {
        self.originals.iter().find(|((d, n), _)| *d == dll && *n == name).map(|(_, def)| *def)
    }
    pub fn get(&self, dll: &str, name: &str) -> Option<ApiDef> {
        self.map.get(&(dll, name)).copied().or_else(|| {
            // Keys are &'static str; fall back to a scan for borrowed lookups.
            self.map.values().find(|d| d.dll == dll && d.name == name).copied()
        })
    }
    pub fn len(&self) -> usize {
        self.map.len()
    }
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
    pub fn iter(&self) -> impl Iterator<Item = &ApiDef> {
        self.map.values()
    }
}

/// DLLs implemented in HLE: no guest image is loaded for them.
pub const HLE_DLLS: &[&str] = &["coredll.dll", "commctrl.dll", "ws2.dll", "winsock.dll", "aygshell.dll", "gpsapi.dll"];

/// Redistributable DLLs with a built-in implementation: used when the file is missing, or always with
/// `Config::native_mfc`. Otherwise the guest image on disk is loaded as usual.
pub const BUILTIN_DLLS: &[&str] = &["mfcce400.dll", "olece400.dll"];

/// Guest address of a data export (a variable, not a function) of an HLE or built-in DLL, if it has one.
pub fn data_export(emu: &mut Emu, dll: &str, name: &str) -> Option<u32> {
    crate::mfc::data_export(emu, dll, name)
}

/// Registers every module's APIs. Called once by `Emu::new`.
pub fn register_all(t: &mut ApiTable) {
    crate::loader::register(t);
    crate::kernel::register(t);
    crate::fs::register(t);
    crate::gwes::user::register(t);
    crate::gwes::gdi::register(t);
    crate::crt::register(t);
    crate::gps::register(t);
    crate::mfc::register(t);
}
