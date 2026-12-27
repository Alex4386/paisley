//! DLL names: path parts, the HLE / built-in / host DLL a name stands for, and their pseudo-module handles.

use super::constants::*;
use crate::api::{BUILTIN_DLLS, HLE_DLLS};
use crate::emu::Emu;

pub fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// The directory part of a CE path ("" for files in the root).
pub fn dir_of(path: &str) -> &str {
    path.rfind(['\\', '/']).map_or("", |i| &path[..i])
}

/// Appends ".dll" when the file name has no extension (LoadLibrary's default extension). A trailing '.' means
/// "no extension" and is dropped instead.
pub fn with_dll_ext(name: &str) -> String {
    if let Some(stem) = name.strip_suffix('.') {
        return stem.to_string();
    }
    if file_name(name).contains('.') { name.to_string() } else { format!("{name}.dll") }
}

/// True if module file name `module` (lower-case, with extension) is what `query` names, with or without ".dll".
pub fn name_matches(module: &str, query: &str) -> bool {
    let q = file_name(query).to_lowercase();
    if let Some(stem) = q.strip_suffix('.') {
        // "foo." names exactly "foo": the trailing dot suppresses the default ".dll".
        return module == stem;
    }
    module == q || module.strip_suffix(".dll") == Some(q.as_str())
}

/// The HLE DLL `name` stands for, if any.
pub fn hle_dll(name: &str) -> Option<&'static str> {
    HLE_DLLS.iter().copied().find(|d| name_matches(d, name))
}

/// The host DLL (Config::host_dlls) `name` stands for, if any. Only a bare name or a path's file name counts.
pub fn host_dll(emu: &Emu, name: &str) -> Option<&'static str> {
    let file = file_name(&name.replace('/', "\\")).to_string();
    emu.loader.host_dlls.iter().copied().find(|d| name_matches(d, &file))
}

/// The built-in DLL (api::BUILTIN_DLLS) `name` stands for, if any.
pub fn builtin_dll(name: &str) -> Option<&'static str> {
    BUILTIN_DLLS.iter().copied().find(|d| name_matches(d, name))
}

/// Index of an HLE or built-in DLL among the pseudo-modules (HLE_DLLS, then BUILTIN_DLLS).
pub(super) fn hle_index(dll: &str) -> Option<usize> {
    HLE_DLLS.iter().chain(BUILTIN_DLLS).position(|d| *d == dll)
}

/// Fake HMODULE of an HLE, built-in or host DLL: built-in ones first, then Config::host_dlls in order.
pub(super) fn pseudo_handle(emu: &Emu, dll: &str) -> Option<u32> {
    let fixed = HLE_DLLS.len() + BUILTIN_DLLS.len();
    let i = hle_index(dll).or_else(|| emu.loader.host_dlls.iter().position(|d| *d == dll).map(|j| fixed + j))?;
    Some(HLE_HANDLE_BASE + i as u32 * HLE_HANDLE_STRIDE)
}

pub fn hle_handle(dll: &str) -> Option<u32> {
    hle_index(dll).map(|i| HLE_HANDLE_BASE + i as u32 * HLE_HANDLE_STRIDE)
}
