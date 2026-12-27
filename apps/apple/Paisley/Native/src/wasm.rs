//! WebAssembly host DLL plugins (config `hostDlls` entries with `"wasm"`), as the browser host runs them
//! (src/host/host-dlls.ts): the module's exported functions are the DLL's exports, called with the guest's argument
//! words, and it imports the plugin API from module "env":
//!
//!   mem_read(addr, ptr, len) -> i32      guest -> plugin memory; 1 = done
//!   mem_write(addr, ptr, len) -> i32     plugin -> guest memory; 1 = done
//!   set_last_error(code)
//!   data_size() -> i32                   the entry's "data" (a string, or JSON), UTF-8
//!   data_read(off, ptr, len) -> i32      copies part of it; returns the bytes copied
//!   log(ptr, len)
//!
//! Other function imports are stubs returning 0 (logged). Guest memory is reached through wce_guest_read /
//! wce_guest_write, so calls must come from inside a host_call callback. wasmi is an interpreter: no JIT, so plugins
//! run on iOS too.

use crate::constants::*;
use std::ffi::{CStr, c_char, c_void};
use wasmi::{Caller, Engine, Extern, ExternType, Func, Instance, Linker, Module, Store, Val, ValType};
use wince_ffi::chostdll::{wce_guest_read, wce_guest_write};
use wince_ffi::constants::{HOST_CALL_MISSING, HOST_CALL_OK, HOST_CALL_SET_ERROR};
use wince_hle::host_dll::HOST_CALL_ARGS;

/// (user, UTF-8 text, length).
pub type LogFn = unsafe extern "C" fn(*mut c_void, *const c_char, usize);

struct State {
    name: String,
    data: Vec<u8>,
    last_error: Option<u32>,
    log: Option<LogFn>,
    user: *mut c_void,
}

impl State {
    fn log(&self, text: &str) {
        if let Some(f) = self.log {
            let line = format!("{}: {text}", self.name);
            unsafe { f(self.user, line.as_ptr().cast(), line.len()) }
        }
    }
}

/// One instantiated plugin.
pub struct WasmPlugin {
    store: Store<State>,
    instance: Instance,
    exports: Vec<String>,
}

/// What a call returned: R0, and the last error if the plugin set one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallResult {
    pub ret: u32,
    pub last_error: Option<u32>,
}

fn memory(caller: &Caller<'_, State>) -> Option<wasmi::Memory> {
    caller.get_export(PLUGIN_MEMORY_EXPORT).and_then(Extern::into_memory)
}

fn len_of(v: i32) -> Option<usize> {
    let n = v as u32 as usize;
    (n <= MAX_GUEST_TRANSFER).then_some(n)
}

fn define_api(linker: &mut Linker<State>) -> Result<(), String> {
    let e = |r: Result<&mut Linker<State>, wasmi::errors::LinkerError>| r.map(|_| ()).map_err(|e| e.to_string());
    e(linker.func_wrap(PLUGIN_IMPORT_MODULE, "mem_read", |mut c: Caller<'_, State>, addr: i32, ptr: i32, len: i32| -> i32 {
        let (Some(n), Some(mem)) = (len_of(len), memory(&c)) else { return 0 };
        let mut buf = vec![0u8; n];
        if unsafe { wce_guest_read(addr as u32, buf.as_mut_ptr(), n) } != 1 {
            return 0;
        }
        mem.write(&mut c, ptr as u32 as usize, &buf).is_ok() as i32
    }))?;
    e(linker.func_wrap(PLUGIN_IMPORT_MODULE, "mem_write", |c: Caller<'_, State>, addr: i32, ptr: i32, len: i32| -> i32 {
        let (Some(n), Some(mem)) = (len_of(len), memory(&c)) else { return 0 };
        let mut buf = vec![0u8; n];
        if mem.read(&c, ptr as u32 as usize, &mut buf).is_err() {
            return 0;
        }
        unsafe { wce_guest_write(addr as u32, buf.as_ptr(), n) }
    }))?;
    e(linker.func_wrap(PLUGIN_IMPORT_MODULE, "set_last_error", |mut c: Caller<'_, State>, code: i32| {
        c.data_mut().last_error = Some(code as u32);
    }))?;
    e(linker.func_wrap(PLUGIN_IMPORT_MODULE, "data_size", |c: Caller<'_, State>| -> i32 { c.data().data.len() as i32 }))?;
    e(linker.func_wrap(PLUGIN_IMPORT_MODULE, "data_read", |mut c: Caller<'_, State>, off: i32, ptr: i32, len: i32| -> i32 {
        let Some(mem) = memory(&c) else { return 0 };
        let data = &c.data().data;
        let start = (off as u32 as usize).min(data.len());
        let end = start.saturating_add(len as u32 as usize).min(data.len());
        let part = data[start..end].to_vec();
        if mem.write(&mut c, ptr as u32 as usize, &part).is_err() {
            return 0;
        }
        part.len() as i32
    }))?;
    e(linker.func_wrap(PLUGIN_IMPORT_MODULE, "log", |c: Caller<'_, State>, ptr: i32, len: i32| {
        let (Some(n), Some(mem)) = (len_of(len), memory(&c)) else { return };
        let mut buf = vec![0u8; n];
        if mem.read(&c, ptr as u32 as usize, &mut buf).is_ok() {
            c.data().log(&String::from_utf8_lossy(&buf));
        }
    }))?;
    Ok(())
}

/// The API's own import names (the rest are stubbed).
const API: [&str; 6] = ["mem_read", "mem_write", "set_last_error", "data_size", "data_read", "log"];

impl WasmPlugin {
    /// Compiles and instantiates `module`. `name` is the DLL's name (for log lines), `data` the entry's data.
    pub fn new(module: &[u8], name: &str, data: Vec<u8>, log: Option<LogFn>, user: *mut c_void) -> Result<Self, String> {
        let engine = Engine::default();
        let module = Module::new(&engine, module).map_err(|e| format!("not a WebAssembly module: {e}"))?;
        let state = State { name: name.to_string(), data, last_error: None, log, user };
        let mut store = Store::new(&engine, state);
        let mut linker = Linker::new(&engine);
        define_api(&mut linker)?;
        for imp in module.imports() {
            let ExternType::Func(ty) = imp.ty() else { continue };
            if imp.module() == PLUGIN_IMPORT_MODULE && API.contains(&imp.name()) {
                continue;
            }
            store.data().log(&format!("import {}.{} is not provided (returns 0)", imp.module(), imp.name()));
            linker
                .func_new(imp.module(), imp.name(), ty.clone(), |_, _, results| {
                    for r in results.iter_mut() {
                        *r = Val::default_for_ty(r.ty());
                    }
                    Ok(())
                })
                .map_err(|e| e.to_string())?;
        }
        let instance = linker.instantiate_and_start(&mut store, &module).map_err(|e| e.to_string())?;
        let exports = instance
            .exports(&store)
            .filter(|e| e.clone().into_func().is_some())
            .map(|e| e.name().to_string())
            .collect();
        Ok(WasmPlugin { store, instance, exports })
    }

    pub fn exports(&self) -> &[String] {
        &self.exports
    }

    /// Runs export `name` with the guest's argument words. None if there is no such export. A trap fails the call
    /// with ERROR_GEN_FAILURE (as a throwing export does in the browser).
    pub fn call(&mut self, name: &str, args: &[u32; HOST_CALL_ARGS]) -> Option<CallResult> {
        let func: Func = self.instance.get_func(&self.store, name)?;
        let ty = func.ty(&self.store);
        // The browser passes `a | 0` for each word.
        let inputs: Vec<Val> = ty
            .params()
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let a = args.get(i).copied().unwrap_or(0) as i32;
                match t {
                    ValType::I32 => Val::I32(a),
                    ValType::I64 => Val::I64(a as i64),
                    ValType::F32 => Val::F32((a as f32).into()),
                    ValType::F64 => Val::F64((a as f64).into()),
                    other => Val::default_for_ty(*other),
                }
            })
            .collect();
        let mut outputs: Vec<Val> = ty.results().iter().map(|t| Val::default_for_ty(*t)).collect();
        self.store.data_mut().last_error = None;
        if let Err(e) = func.call(&mut self.store, &inputs, &mut outputs) {
            self.store.data().log(&format!("{name} trapped: {e}"));
            return Some(CallResult { ret: 0, last_error: Some(ERROR_GEN_FAILURE) });
        }
        let ret = outputs.first().map_or(0, to_u32);
        Some(CallResult { ret, last_error: self.store.data().last_error })
    }
}

/// JavaScript's `>>> 0` of what the export returned (an i64 arrives as a BigInt: its low 32 bits).
fn to_u32(v: &Val) -> u32 {
    let from_float = |f: f64| if f.is_finite() { f.trunc().rem_euclid(4_294_967_296.0) as u32 } else { 0 };
    match v {
        Val::I32(x) => *x as u32,
        Val::I64(x) => *x as u32,
        Val::F32(x) => from_float(f32::from(*x) as f64),
        Val::F64(x) => from_float(f64::from(*x)),
        _ => 0,
    }
}

// ── C API (include/paisley.h) ──

/// Creates a plugin. Returns NULL with a message in `err` if the module does not compile or instantiate.
///
/// # Safety
/// Pointers must be NULL or valid for their lengths; `name` NULL or NUL-terminated; `user` is passed to `log` as is.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn paisley_wasm_new(
    module: *const u8,
    module_len: usize,
    name: *const c_char,
    data: *const u8,
    data_len: usize,
    log: Option<LogFn>,
    user: *mut c_void,
    err: *mut c_char,
    err_cap: usize,
) -> *mut WasmPlugin {
    if module.is_null() || module_len == 0 {
        crate::write_c_string("empty module", err, err_cap);
        return std::ptr::null_mut();
    }
    let bytes = unsafe { std::slice::from_raw_parts(module, module_len) };
    let name = if name.is_null() { String::new() } else { unsafe { CStr::from_ptr(name) }.to_string_lossy().into_owned() };
    let data = if data.is_null() { Vec::new() } else { unsafe { std::slice::from_raw_parts(data, data_len) }.to_vec() };
    match WasmPlugin::new(bytes, &name, data, log, user) {
        Ok(p) => Box::into_raw(Box::new(p)),
        Err(e) => {
            crate::write_c_string(&e, err, err_cap);
            std::ptr::null_mut()
        }
    }
}

/// The export names as a UTF-8 JSON array. Returns the length it needs (copied only if it fits in `cap`), or -1.
///
/// # Safety
/// `p` from paisley_wasm_new; `out` NULL or valid for `cap` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn paisley_wasm_exports(p: *const WasmPlugin, out: *mut u8, cap: usize) -> i32 {
    let Some(p) = (unsafe { p.as_ref() }) else { return -1 };
    let json = serde_json::to_string(p.exports()).unwrap_or_else(|_| "[]".into());
    if json.len() > MAX_JSON_BYTES {
        return -1;
    }
    if !out.is_null() && json.len() <= cap {
        unsafe { std::ptr::copy_nonoverlapping(json.as_ptr(), out, json.len()) };
    }
    json.len() as i32
}

/// Runs an export with WCE_HOST_CALL_ARGS argument words, writing out[0] (and out[1]). Returns WCE_HOST_CALL_*.
/// Must run inside a host_call callback (for guest memory).
///
/// # Safety
/// `p` from paisley_wasm_new; `name` valid for `name_len` bytes; `args` for HOST_CALL_ARGS words; `out` for 2 words.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn paisley_wasm_call(p: *mut WasmPlugin, name: *const c_char, name_len: usize, args: *const u32, out: *mut u32) -> i32 {
    let Some(p) = (unsafe { p.as_mut() }) else { return HOST_CALL_MISSING };
    if name.is_null() || args.is_null() || out.is_null() {
        return HOST_CALL_MISSING;
    }
    let Ok(name) = std::str::from_utf8(unsafe { std::slice::from_raw_parts(name.cast::<u8>(), name_len) }) else {
        return HOST_CALL_MISSING;
    };
    let mut words = [0u32; HOST_CALL_ARGS];
    words.copy_from_slice(unsafe { std::slice::from_raw_parts(args, HOST_CALL_ARGS) });
    let Some(r) = p.call(name, &words) else { return HOST_CALL_MISSING };
    let out = unsafe { std::slice::from_raw_parts_mut(out, 2) };
    out[0] = r.ret;
    match r.last_error {
        Some(e) => {
            out[1] = e;
            HOST_CALL_SET_ERROR
        }
        None => HOST_CALL_OK,
    }
}

/// # Safety
/// `p` NULL or from paisley_wasm_new, not freed yet.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn paisley_wasm_free(p: *mut WasmPlugin) {
    if !p.is_null() {
        drop(unsafe { Box::from_raw(p) });
    }
}

#[cfg(test)]
#[path = "wasm_tests.rs"]
mod tests;
