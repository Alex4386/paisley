//! Device profiles through the shared parser (wince_hle::device_profile, as the runner reads them): Paisley gets the
//! parsed result instead of applying the profile rules itself.

use std::ffi::{CStr, c_char};
use std::path::Path;
use wince_hle::device_profile::{inline_host_dll_paths, parse_profile};

/// Reads a profile document (JSON; a profile script's default export already turned into JSON) whose file lives in
/// `base`. The result, as JSON:
///
///   {"name": string|null,
///    "screenWidth": n, "screenHeight": n,
///    "mounts": [{"cePath": string, "hostDir": absolute path|null, "url": string|null}],
///    "autorun": {"exe": string, "args": string}|null,
///    "config": the document with host DLL "path"s read into "image" (what wce_emu_new takes)}
pub fn load(json: &[u8], base: &Path) -> Result<serde_json::Value, String> {
    let inlined = inline_host_dll_paths(json, base)?;
    let p = parse_profile(&inlined)?;
    let config: serde_json::Value = if inlined.iter().all(u8::is_ascii_whitespace) {
        serde_json::json!({})
    } else {
        serde_json::from_slice(&inlined).map_err(|e| e.to_string())?
    };
    let mounts: Vec<_> = p
        .mounts
        .iter()
        .map(|m| {
            let dir = m.host_dir.as_ref().map(|d| base.join(d.replace('\\', "/")).to_string_lossy().into_owned());
            serde_json::json!({ "cePath": m.ce_path, "hostDir": dir, "url": m.url })
        })
        .collect();
    let autorun = p.autorun.map(|a| serde_json::json!({ "exe": a.exe, "args": a.args }));
    Ok(serde_json::json!({
        "name": p.name,
        "screenWidth": p.config.screen_width,
        "screenHeight": p.config.screen_height,
        "mounts": mounts,
        "autorun": autorun,
        "config": config,
    }))
}

/// paisley_profile_load: `load` into `out`. Returns the result's length (copied only if it fits in `cap`), or -1 with
/// the reason in `err`.
///
/// # Safety
/// `json` valid for `len` bytes; `base` NUL-terminated; `out` / `err` NULL or valid for their capacities.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn paisley_profile_load(
    json: *const u8,
    len: usize,
    base: *const c_char,
    out: *mut u8,
    cap: usize,
    err: *mut c_char,
    err_cap: usize,
) -> i32 {
    let bytes = if json.is_null() { &[][..] } else { unsafe { std::slice::from_raw_parts(json, len) } };
    let base = if base.is_null() { "" } else { unsafe { CStr::from_ptr(base) }.to_str().unwrap_or("") };
    let text = match load(bytes, Path::new(base)) {
        Ok(v) => v.to_string(),
        Err(e) => {
            crate::write_c_string(&e, err, err_cap);
            return -1;
        }
    };
    if !out.is_null() && text.len() <= cap {
        unsafe { std::ptr::copy_nonoverlapping(text.as_ptr(), out, text.len()) };
    }
    text.len() as i32
}

/// Checks an emulator config (the shared parser's rules: screen, registry seed, host DLLs, patches, GPS outputs...).
/// Returns 1 if valid; else 0 with the reason in `err`.
///
/// # Safety
/// `json` must be NULL or valid for `len` bytes; `err` must be NULL or valid for `err_cap` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn paisley_config_check(json: *const u8, len: usize, err: *mut c_char, err_cap: usize) -> i32 {
    let bytes = if json.is_null() { &[][..] } else { unsafe { std::slice::from_raw_parts(json, len) } };
    match wince_hle::config_json::parse_config(bytes) {
        Ok(_) => 1,
        Err(e) => {
            crate::write_c_string(&e, err, err_cap);
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_paths_and_inlines_dlls() {
        let d = std::env::temp_dir().join(format!("paisley-profile-{}", std::process::id()));
        std::fs::create_dir_all(d.join("dlls")).unwrap();
        std::fs::write(d.join("dlls/oem.dll"), b"MZ").unwrap();
        let v = load(
            br#"{"name":"X","screenWidth":480,"mounts":[{"cePath":"\\Storage Card","hostDir":"card"},{"cePath":"\\SDMMC"}],
                "hostDlls":[{"name":"oem.dll","path":"dlls/oem.dll"}],"autorun":{"exe":"\\Storage Card\\A.exe"}}"#,
            &d,
        )
        .unwrap();
        assert_eq!(v["name"], "X");
        assert_eq!(v["screenWidth"], 480);
        assert_eq!(v["mounts"][0]["hostDir"], d.join("card").to_string_lossy().as_ref());
        assert!(v["mounts"][1]["hostDir"].is_null());
        assert_eq!(v["autorun"]["args"], "");
        assert_eq!(v["config"]["hostDlls"][0]["image"], "TVo=");
        assert!(load(br#"{"autorun":{"exe":"A.exe"}}"#, &d).is_err());
        assert!(load(b"", &d).unwrap()["mounts"].as_array().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn checks_configs_with_the_shared_parser() {
        let mut err = [0 as c_char; 256];
        let ok = br#"{"registrySeed":[{"key":"HKEY_LOCAL_MACHINE\\SOFTWARE\\A","value":"V","type":"REG_DWORD","data":1}]}"#;
        assert_eq!(unsafe { paisley_config_check(ok.as_ptr(), ok.len(), err.as_mut_ptr(), err.len()) }, 1);
        let bad = br#"{"patches":[{"module":"a.exe"}]}"#;
        assert_eq!(unsafe { paisley_config_check(bad.as_ptr(), bad.len(), err.as_mut_ptr(), err.len()) }, 0);
        let msg = unsafe { CStr::from_ptr(err.as_ptr()) }.to_string_lossy();
        assert!(msg.contains("patches"), "{msg}");
    }
}
