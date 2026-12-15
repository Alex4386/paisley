//! Device profiles (`wince-profile.json`): an EmulatorConfig document (screen size, registry seed, GPS ports) plus
//! what a front end needs to start the device's app without questions:
//!
//! ```json
//! {
//!   "name": "My device",
//!   "screenWidth": 320, "screenHeight": 240,
//!   "registrySeed": [{ "key": "HKEY_LOCAL_MACHINE\\SOFTWARE\\Vendor", "value": "Model", "type": "REG_SZ", "data": "X" }],
//!   "mounts": [{ "cePath": "\\Storage Card", "hostDir": "D:/device-card" }],
//!   "autorun": { "exe": "\\Storage Card\\Bin\\App.exe", "args": "" }
//! }
//! ```
//!
//! `hostDir` is for native front ends only (relative paths are relative to the profile file); a front end that cannot
//! name host folders (the browser) asks the user for each mount instead, or mounts the zip/7z archive at the
//! mount's `"url"` (an http(s) URL; front ends that cannot download ask instead). A host DLL may name its file with
//! `"path"` (relative to the profile) instead of an inline `"image"`: `inline_host_dll_paths` reads them. Profiles hold
//! device-specific values such as model ids: they are local files, never part of the repository.

use crate::config_json::parse_config;
use crate::emu::Config;
use serde::Deserialize;
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct ProfileMount {
    /// CE path the folder appears at, e.g. "\\Storage Card".
    pub ce_path: String,
    /// Host folder (native front ends); None = ask the user.
    pub host_dir: Option<String>,
    /// Archive to download and mount (http or https).
    pub url: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Autorun {
    pub exe: String,
    pub args: String,
}

#[derive(Clone, Debug)]
pub struct DeviceProfile {
    pub name: Option<String>,
    pub config: Config,
    pub mounts: Vec<ProfileMount>,
    pub autorun: Option<Autorun>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ProfileJson {
    name: Option<String>,
    mounts: Option<Vec<MountJson>>,
    autorun: Option<AutorunJson>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MountJson {
    ce_path: String,
    #[serde(default)]
    host_dir: Option<String>,
    #[serde(default)]
    url: Option<String>,
}

#[derive(Deserialize)]
struct AutorunJson {
    exe: String,
    #[serde(default)]
    args: Option<String>,
}

/// Parses a device profile. The EmulatorConfig fields follow `parse_config`.
pub fn parse_profile(json: &[u8]) -> Result<DeviceProfile, String> {
    let config = parse_config(json)?;
    let j: ProfileJson = if json.iter().all(|b| b.is_ascii_whitespace()) {
        ProfileJson::default()
    } else {
        serde_json::from_slice(json).map_err(|e| format!("profile: {e}"))?
    };
    let mut mounts = Vec::new();
    for m in j.mounts.unwrap_or_default() {
        if !m.ce_path.starts_with('\\') || m.ce_path.len() < 2 {
            return Err(format!("profile: mount cePath {:?} must be an absolute CE path like \"\\\\Storage Card\"", m.ce_path));
        }
        if mounts.iter().any(|x: &ProfileMount| x.ce_path.eq_ignore_ascii_case(&m.ce_path)) {
            return Err(format!("profile: mount {:?} is listed twice", m.ce_path));
        }
        let host_dir = m.host_dir.filter(|h| !h.trim().is_empty());
        let url = m.url.map(|u| u.trim().to_string()).filter(|u| !u.is_empty());
        if let Some(u) = &url {
            let lower = u.to_ascii_lowercase();
            if !lower.starts_with("http://") && !lower.starts_with("https://") {
                return Err(format!("profile: mount {:?}: \"url\" must be an http(s) URL", m.ce_path));
            }
        }
        mounts.push(ProfileMount { ce_path: m.ce_path, host_dir, url });
    }
    let autorun = match j.autorun {
        Some(a) if !a.exe.starts_with('\\') => {
            return Err(format!("profile: autorun exe {:?} must be an absolute CE path", a.exe));
        }
        Some(a) => Some(Autorun { exe: a.exe, args: a.args.unwrap_or_default() }),
        None => None,
    };
    Ok(DeviceProfile { name: j.name.filter(|n| !n.trim().is_empty()), config, mounts, autorun })
}

/// Replaces each hostDlls entry's "path" (relative to `base`, the profile's folder) with the file's bytes as "image".
/// Documents without such entries (or that are not JSON; parse_profile reports that) come back unchanged.
pub fn inline_host_dll_paths(json: &[u8], base: &Path) -> Result<Vec<u8>, String> {
    let Ok(mut v) = serde_json::from_slice::<serde_json::Value>(json) else { return Ok(json.to_vec()) };
    let Some(dlls) = v.get_mut("hostDlls").and_then(serde_json::Value::as_array_mut) else { return Ok(json.to_vec()) };
    let mut changed = false;
    for d in dlls.iter_mut().filter_map(serde_json::Value::as_object_mut) {
        let Some(rel) = d.get("path").and_then(serde_json::Value::as_str).map(str::to_string) else { continue };
        if d.contains_key("image") {
            return Err(format!("hostDlls: {rel}: give \"path\" or \"image\", not both"));
        }
        let file = base.join(&rel);
        let data = std::fs::read(&file).map_err(|e| format!("hostDlls: {}: {e}", file.display()))?;
        d.remove("path");
        d.insert("image".into(), crate::host_dll::base64_encode(&data).into());
        changed = true;
    }
    Ok(if changed { serde_json::to_vec(&v).map_err(|e| e.to_string())? } else { json.to_vec() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mounts_and_autorun() {
        let p = parse_profile(
            br#"{"name":"Dev","screenWidth":320,"screenHeight":240,
                "mounts":[{"cePath":"\\Storage Card","hostDir":"card"},{"cePath":"\\SDMMC"}],
                "autorun":{"exe":"\\Storage Card\\Bin\\App.exe"}}"#,
        )
        .unwrap();
        assert_eq!(p.name.as_deref(), Some("Dev"));
        assert_eq!((p.config.screen_width, p.config.screen_height), (320, 240));
        assert_eq!(p.mounts[0], ProfileMount { ce_path: "\\Storage Card".into(), host_dir: Some("card".into()), url: None });
        assert_eq!(p.mounts[1].host_dir, None);
        assert_eq!(p.autorun, Some(Autorun { exe: "\\Storage Card\\Bin\\App.exe".into(), args: String::new() }));
    }

    #[test]
    fn plain_config_is_a_profile() {
        let p = parse_profile(br#"{"screenWidth":480}"#).unwrap();
        assert!(p.mounts.is_empty() && p.autorun.is_none() && p.name.is_none());
        assert_eq!(p.config.oem_info, crate::emu::DEFAULT_OEM_INFO);
        assert_eq!(parse_profile(br#"{"oemInfo":"Model X"}"#).unwrap().config.oem_info, "Model X");
        assert_eq!(parse_profile(br#"{"oemInfo":"  "}"#).unwrap().config.oem_info, crate::emu::DEFAULT_OEM_INFO);
        assert!(parse_profile(b"").unwrap().mounts.is_empty());
    }

    #[test]
    fn rejects_bad_paths() {
        assert!(parse_profile(br#"{"mounts":[{"cePath":"Storage Card"}]}"#).is_err());
        assert!(parse_profile(br#"{"mounts":[{"cePath":"\\A"},{"cePath":"\\a"}]}"#).is_err());
        assert!(parse_profile(br#"{"autorun":{"exe":"App.exe"}}"#).is_err());
        assert!(parse_profile(br#"{"mounts":[{"hostDir":"x"}]}"#).is_err());
        assert!(parse_profile(br#"{"mounts":[{"cePath":"\\A","url":"ftp://x/a.zip"}]}"#).is_err());
    }

    #[test]
    fn reads_archive_urls() {
        let p = parse_profile(br#"{"mounts":[{"cePath":"\\Maps","url":" https://example.com/m.7z "}]}"#).unwrap();
        assert_eq!(p.mounts[0].url.as_deref(), Some("https://example.com/m.7z"));
        assert_eq!(p.mounts[0].host_dir, None);
    }
}
