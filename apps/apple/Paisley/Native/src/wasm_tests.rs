//! WebAssembly plugins driven the way the emulator drives them: CHostDlls (wince-ffi) -> host_call -> paisley_wasm_call,
//! with guest memory through wce_guest_read / wce_guest_write.

use super::*;
use std::sync::Mutex;
use wince_ffi::chostdll::CHostDlls;
use wince_hle::host_dll::{GuestMem, HostCallResult, HostDlls};

const PLUGIN: &str = r#"
(module
  (import "env" "mem_read" (func $mr (param i32 i32 i32) (result i32)))
  (import "env" "mem_write" (func $mw (param i32 i32 i32) (result i32)))
  (import "env" "set_last_error" (func $sle (param i32)))
  (import "env" "data_size" (func $ds (result i32)))
  (import "env" "data_read" (func $dr (param i32 i32 i32) (result i32)))
  (import "env" "log" (func $log (param i32 i32)))
  (import "env" "not_in_the_api" (func $u (param i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 64) "hi")
  (func (export "Add") (param i32 i32) (result i32) local.get 0 local.get 1 i32.add)
  (func (export "Fail") (result i32) i32.const 5 call $sle i32.const 0)
  (func (export "Trap") (result i32) unreachable)
  (func (export "Sum") (param $p i32) (result i32) (local $s i32)
    (drop (call $mr (local.get $p) (i32.const 0) (i32.const 8)))
    (local.set $s (i32.add (i32.load (i32.const 0)) (i32.load (i32.const 4))))
    (i32.store (i32.const 16) (local.get $s))
    (drop (call $mw (i32.add (local.get $p) (i32.const 8)) (i32.const 16) (i32.const 4)))
    (local.get $s))
  (func (export "BadRead") (result i32) (call $mr (i32.const 0x9000) (i32.const 0) (i32.const 4)))
  (func (export "DataLen") (result i32) call $ds)
  (func (export "DataFirst") (result i32)
    (drop (call $dr (i32.const 0) (i32.const 32) (i32.const 1)))
    (i32.load8_u (i32.const 32)))
  (func (export "Log") (call $log (i32.const 64) (i32.const 2)))
  (func (export "Neg") (result i64) i64.const -1)
  (func (export "Stub") (result i32) (call $u (i32.const 1)))
)
"#;

/// 16 bytes of guest memory at 0x1000.
struct Mem([u8; 16]);
const BASE: u32 = 0x1000;

impl GuestMem for Mem {
    fn read(&mut self, addr: u32, out: &mut [u8]) -> bool {
        let Some(off) = addr.checked_sub(BASE).map(|o| o as usize) else { return false };
        let Some(src) = self.0.get(off..off + out.len()) else { return false };
        out.copy_from_slice(src);
        true
    }
    fn write(&mut self, addr: u32, data: &[u8]) -> bool {
        let Some(off) = addr.checked_sub(BASE).map(|o| o as usize) else { return false };
        let Some(dst) = self.0.get_mut(off..off + data.len()) else { return false };
        dst.copy_from_slice(data);
        true
    }
}

static LOGS: Mutex<Vec<String>> = Mutex::new(Vec::new());

unsafe extern "C" fn log(_: *mut c_void, p: *const c_char, n: usize) {
    let s = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(p.cast::<u8>(), n) }).into_owned();
    LOGS.lock().unwrap().push(s);
}

/// host_call: user is the plugin; the DLL name is not checked (one plugin).
unsafe extern "C" fn host_call(user: *mut c_void, _: *const c_char, _: usize, n: *const c_char, nl: usize, args: *const u32, out: *mut u32) -> i32 {
    unsafe { paisley_wasm_call(user.cast::<WasmPlugin>(), n, nl, args, out) }
}

fn plugin() -> *mut WasmPlugin {
    let name = c"probe.dll";
    let data = b"Zdata";
    let mut err = [0 as c_char; 256];
    let p = unsafe {
        paisley_wasm_new(PLUGIN.as_ptr(), PLUGIN.len(), name.as_ptr(), data.as_ptr(), data.len(), Some(log), std::ptr::null_mut(), err.as_mut_ptr(), err.len())
    };
    assert!(!p.is_null(), "{}", unsafe { CStr::from_ptr(err.as_ptr()) }.to_string_lossy());
    p
}

#[test]
fn exports_are_listed() {
    let p = plugin();
    let n = unsafe { paisley_wasm_exports(p, std::ptr::null_mut(), 0) };
    let mut buf = vec![0u8; n as usize];
    assert_eq!(unsafe { paisley_wasm_exports(p, buf.as_mut_ptr(), buf.len()) }, n);
    let names: Vec<String> = serde_json::from_slice(&buf).unwrap();
    assert!(names.contains(&"Add".to_string()) && names.contains(&"Sum".to_string()));
    assert!(!names.contains(&"memory".to_string()));
    unsafe { paisley_wasm_free(p) };
}

#[test]
fn calls_through_the_emulator_path() {
    let p = plugin();
    let mut h = CHostDlls::new(host_call, p.cast());
    let mut mem = Mem([0; 16]);
    mem.0[..8].copy_from_slice(&[2, 0, 0, 0, 40, 0, 0, 0]);
    let call = |h: &mut CHostDlls, mem: &mut Mem, name: &str, a: &[u32]| {
        let mut args = [0u32; HOST_CALL_ARGS];
        args[..a.len()].copy_from_slice(a);
        h.call("probe.dll", name, &args, mem)
    };
    let ok = |ret| Some(HostCallResult { ret, last_error: None });

    assert_eq!(call(&mut h, &mut mem, "Add", &[6, 7]), ok(13));
    assert_eq!(call(&mut h, &mut mem, "Add", &[u32::MAX, 2]), ok(1));
    assert_eq!(call(&mut h, &mut mem, "Sum", &[BASE]), ok(42));
    assert_eq!(&mem.0[8..12], &42u32.to_le_bytes());
    assert_eq!(call(&mut h, &mut mem, "BadRead", &[]), ok(0));
    assert_eq!(call(&mut h, &mut mem, "Fail", &[]), Some(HostCallResult { ret: 0, last_error: Some(5) }));
    assert_eq!(call(&mut h, &mut mem, "Add", &[1, 1]), ok(2), "last error is per call");
    assert_eq!(call(&mut h, &mut mem, "Trap", &[]), Some(HostCallResult { ret: 0, last_error: Some(ERROR_GEN_FAILURE) }));
    assert_eq!(call(&mut h, &mut mem, "DataLen", &[]), ok(5));
    assert_eq!(call(&mut h, &mut mem, "DataFirst", &[]), ok(b'Z' as u32));
    assert_eq!(call(&mut h, &mut mem, "Neg", &[]), ok(u32::MAX));
    assert_eq!(call(&mut h, &mut mem, "Stub", &[]), ok(0));
    assert_eq!(call(&mut h, &mut mem, "Log", &[]), ok(0));
    assert_eq!(call(&mut h, &mut mem, "Missing", &[]), None);

    let logs = LOGS.lock().unwrap().clone();
    assert!(logs.iter().any(|l| l == "probe.dll: hi"), "{logs:?}");
    assert!(logs.iter().any(|l| l.contains("not_in_the_api")), "{logs:?}");
    assert!(logs.iter().any(|l| l.contains("Trap trapped")), "{logs:?}");
    unsafe { paisley_wasm_free(p) };
}

#[test]
fn bad_modules_are_refused() {
    let mut err = [0 as c_char; 128];
    let junk = b"\0asm\x01\0\0\0\xFF";
    let p = unsafe { paisley_wasm_new(junk.as_ptr(), junk.len(), std::ptr::null(), std::ptr::null(), 0, None, std::ptr::null_mut(), err.as_mut_ptr(), err.len()) };
    assert!(p.is_null());
    assert!(!unsafe { CStr::from_ptr(err.as_ptr()) }.to_bytes().is_empty());
    assert!(unsafe { paisley_wasm_new(std::ptr::null(), 0, std::ptr::null(), std::ptr::null(), 0, None, std::ptr::null_mut(), err.as_mut_ptr(), err.len()) }.is_null());
}
