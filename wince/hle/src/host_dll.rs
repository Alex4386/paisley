//! Host DLLs: DLLs a device has that are not part of CE (OEM drivers and libraries in its ROM), supplied by the
//! device profile (Config::host_dlls) in one of two forms:
//! - Image: the real DLL file. It is placed in \Windows at startup and loads like any other DLL.
//! - Plugin: exports implemented by the embedder (JavaScript or WebAssembly functions). The loader falls back to such
//!   a DLL when the name is not found on disk, as a pseudo-module whose exports call `HostDlls::call`
//!   (host_call.rs). A plugin named like a built-in DLL (coredll.dll, ...) instead takes the place of the exports it
//!   implements; the rest stay built in, and the plugin reaches the built-in implementation with `ctx.next()`.

use crate::api::ApiTable;
use crate::emu::Emu;
use crate::mem;
use crate::platform::LogLevel;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};

/// Words passed to a plugin export: R0..R3 and the first stack words (the callee's arity is unknown).
pub const HOST_CALL_ARGS: usize = 8;
const LOG_SRC: &str = "hostdll";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostDll {
    /// Lower-case file name with an extension, e.g. "oem.dll".
    pub name: String,
    pub kind: HostDllKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostDllKind {
    /// The DLL file's bytes.
    Image(Vec<u8>),
    /// Names of the exports the embedder implements.
    Plugin(Vec<String>),
}

/// Guest memory, as seen by a plugin call. Both return false if any byte is unmapped (or not writable).
pub trait GuestMem {
    fn read(&mut self, addr: u32, out: &mut [u8]) -> bool;
    fn write(&mut self, addr: u32, data: &[u8]) -> bool;
}

/// What a plugin export returned: R0, and the thread's last error if the plugin set one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HostCallResult {
    pub ret: u32,
    pub last_error: Option<u32>,
}

/// How a plugin export call started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostCallStatus {
    /// The host does not implement the export.
    Missing,
    /// The export returned at once.
    Done(HostCallResult),
    /// The export is asynchronous (it returned a promise): the host reports what it does with `HostEvent`s.
    Pending,
}

/// What a pending (asynchronous) plugin call did, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostEvent {
    /// It called `ctx.next()`: run the built-in implementation and hand its value back with `HostDlls::next_result`.
    Next,
    /// It finished.
    Settled(HostCallResult),
}

/// Runs plugin exports (set with `Emu::set_host_dlls`). Separate from Platform so a call can use guest memory, which
/// may page in mapped files through the Platform, while it runs. Calls may nest: `ctx.next()` can run guest code
/// that calls a plugin export again.
pub trait HostDlls {
    /// Starts export `name` of plugin DLL `dll` as call `id` (unique for the process) and runs it until it returns or,
    /// for an asynchronous export, until it waits.
    fn call(&self, id: u32, dll: &str, name: &str, args: &[u32; HOST_CALL_ARGS], mem: &mut dyn GuestMem) -> HostCallStatus;
    /// Gives pending call `id` the value of its `ctx.next()`. The host may run the plugin on from here, so `mem` is
    /// reachable while this runs.
    fn next_result(&self, _id: u32, _ret: u32, _mem: &mut dyn GuestMem) {}
    /// Takes the oldest event of pending call `id`.
    fn take_event(&self, _id: u32) -> Option<HostEvent> {
        None
    }
    /// True if pending call `id` has an event.
    fn has_event(&self, _id: u32) -> bool {
        false
    }
    /// Pending call `id` ended without its plugin (the built-in implementation ended the thread): drop its events.
    fn forget(&self, _id: u32) {}
}

/// Events of pending plugin calls, for HostDlls implementations whose host reports them through exported functions
/// (wce_host_next / wce_host_settle).
#[derive(Default)]
pub struct HostMailbox {
    events: RefCell<HashMap<u32, VecDeque<HostEvent>>>,
}

impl HostMailbox {
    pub fn push(&self, id: u32, e: HostEvent) {
        self.events.borrow_mut().entry(id).or_default().push_back(e);
    }
    pub fn take(&self, id: u32) -> Option<HostEvent> {
        let mut m = self.events.borrow_mut();
        let q = m.get_mut(&id)?;
        let e = q.pop_front();
        if q.is_empty() {
            m.remove(&id);
        }
        e
    }
    pub fn has(&self, id: u32) -> bool {
        self.events.borrow().contains_key(&id)
    }
    pub fn forget(&self, id: u32) {
        self.events.borrow_mut().remove(&id);
    }
}

/// Normalizes a DLL file name: lower-case, ".dll" added when there is no extension. None if it is not a bare name.
pub fn normalize_name(name: &str) -> Option<String> {
    let n = name.trim().to_ascii_lowercase();
    if n.is_empty() || n.contains(['\\', '/', ':']) {
        return None;
    }
    Some(if n.contains('.') { n } else { format!("{n}.dll") })
}

fn intern(s: &str) -> &'static str {
    Box::leak(s.to_string().into_boxed_str())
}

/// The built-in DLL (HLE or redistributable) a host DLL name stands for, if any.
pub fn builtin_name(name: &str) -> Option<&'static str> {
    crate::loader::modules::hle_dll(name).or_else(|| crate::loader::modules::builtin_dll(name))
}

/// Registers every plugin export; returns the interned names of the plugin DLLs the loader falls back to. A plugin
/// over a built-in DLL is not one of them: its exports take the place of the built-in ones.
pub fn register(t: &mut ApiTable, dlls: &[HostDll]) -> Vec<&'static str> {
    let mut names = Vec::new();
    for d in dlls {
        let HostDllKind::Plugin(exports) = &d.kind else { continue };
        if let Some(dll) = builtin_name(&d.name) {
            for e in exports {
                t.replace(dll, intern(e), crate::host_call::call);
            }
            continue;
        }
        let dll = intern(&d.name);
        for e in exports {
            if t.get(dll, e).is_none() {
                t.def(dll, intern(e), crate::host_call::call);
            }
        }
        names.push(dll);
    }
    names
}

/// Guest memory over the emulator (no fault side effects).
pub(crate) struct EmuMem<'a> {
    pub emu: &'a mut Emu,
}

impl GuestMem for EmuMem<'_> {
    fn read(&mut self, addr: u32, out: &mut [u8]) -> bool {
        read_guest(self.emu, addr, out)
    }
    fn write(&mut self, addr: u32, data: &[u8]) -> bool {
        write_guest(self.emu, addr, data)
    }
}

/// Copies guest memory for a host (a plugin between calls); false if any byte is unmapped. No fault side effects.
pub fn read_guest(emu: &mut Emu, addr: u32, out: &mut [u8]) -> bool {
    if !mem::is_accessible(emu, addr, out.len(), false) {
        return false;
    }
    mem::read_into(emu, addr, out);
    true
}

/// Writes guest memory for a host; false if any byte is unmapped or read-only. No fault side effects.
pub fn write_guest(emu: &mut Emu, addr: u32, data: &[u8]) -> bool {
    if !mem::is_accessible(emu, addr, data.len(), true) {
        return false;
    }
    mem::write(emu, addr, data);
    true
}

/// Puts the image-form host DLLs into \Windows (called once the file system exists).
pub fn install_images(emu: &mut Emu) {
    let images: Vec<(String, Vec<u8>)> = emu
        .cfg
        .host_dlls
        .iter()
        .filter_map(|d| match &d.kind {
            HostDllKind::Image(b) => Some((d.name.clone(), b.clone())),
            HostDllKind::Plugin(_) => None,
        })
        .collect();
    for (name, bytes) in images {
        if !crate::fs::write_windows_file(emu, &name, &bytes) {
            emu.log(LogLevel::Error, LOG_SRC, &format!("cannot place {name} in \\Windows"));
        }
    }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 (padding optional, whitespace ignored).
pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for ch in s.bytes().filter(|b| !b.is_ascii_whitespace()) {
        if ch == b'=' {
            break;
        }
        let v = B64.iter().position(|&b| b == ch)? as u32;
        acc = acc << 6 | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |a, (i, &b)| a | (b as u32) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}
