//! Archive extraction for archive mounts (the browser shell mounts the same kinds: zip, 7z and tar, the latter
//! optionally gzip-compressed). The host extracts an archive once into a folder and mounts that folder.
//!
//! Entry names are untrusted: each becomes a path of plain components under the destination ('\' and '/' both
//! separate; absolute paths, drive letters and '..' are refused), so nothing is written outside it.

use crate::constants::*;
use std::ffi::{CStr, c_char, c_void};
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Zip,
    SevenZip,
    Tar,
    TarGz,
}

/// The archive kind from its first bytes, None if it is none of the supported kinds.
pub fn detect(head: &[u8]) -> Option<Kind> {
    if head.starts_with(ZIP_LOCAL_SIG) || head.starts_with(ZIP_EMPTY_SIG) {
        Some(Kind::Zip)
    } else if head.starts_with(SEVEN_ZIP_SIG) {
        Some(Kind::SevenZip)
    } else if head.starts_with(GZIP_SIG) {
        Some(Kind::TarGz)
    } else if head.get(TAR_MAGIC_OFFSET..TAR_MAGIC_OFFSET + TAR_MAGIC.len()) == Some(TAR_MAGIC) {
        Some(Kind::Tar)
    } else {
        None
    }
}

/// `name` as a relative path of plain components, or None if it is empty, escapes the destination or is macOS
/// metadata (__MACOSX/, .DS_Store: skipped as the browser shell skips them).
pub fn safe_relative(name: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for part in name.split(['/', '\\']) {
        match part {
            "" | "." => continue,
            ".." => return None,
            p if p.contains(':') || p.contains('\0') => return None,
            p if out.as_os_str().is_empty() && p == IGNORED_TOP_DIR => return None,
            p => out.push(p),
        }
    }
    let ignored = out.file_name().is_some_and(|f| f == IGNORED_FILE_NAME);
    (!out.as_os_str().is_empty() && !ignored).then_some(out)
}

/// A zip entry name without the UTF-8 flag's guarantee, decoded as the browser shell does: UTF-8 (many tools write
/// it without setting the flag), then EUC-KR/CP949 (archives made on Korean Windows), then the zip default (CP437).
fn zip_name(raw: &[u8], fallback: impl FnOnce() -> Option<String>) -> Option<String> {
    if let Ok(s) = std::str::from_utf8(raw) {
        return Some(s.to_string());
    }
    let (s, _, bad) = encoding_rs::EUC_KR.decode(raw);
    if !bad {
        return Some(s.into_owned());
    }
    fallback()
}

/// If everything extracted lives in one top folder, moves its contents up (as the browser shell strips it).
fn hoist_single_top(dest: &Path) -> io::Result<()> {
    let entries: Vec<_> = fs::read_dir(dest)?.collect::<Result<_, _>>()?;
    let [only] = entries.as_slice() else { return Ok(()) };
    if !only.file_type()?.is_dir() {
        return Ok(());
    }
    let mut tmp = dest.as_os_str().to_owned();
    tmp.push(HOIST_SUFFIX);
    let tmp = PathBuf::from(tmp);
    let _ = fs::remove_dir_all(&tmp);
    fs::rename(only.path(), &tmp)?;
    fs::remove_dir(dest)?;
    fs::rename(&tmp, dest)
}

/// Reports extracted bytes against the archive's total (0 = unknown).
pub type Progress<'a> = dyn FnMut(u64, u64) + 'a;

struct Sink<'a, 'b> {
    dest: &'a Path,
    done: u64,
    total: u64,
    /// Most bytes to write (the free space the caller allows; 0 = no limit).
    limit: u64,
    progress: &'a mut Progress<'b>,
}

impl Sink<'_, '_> {
    /// Fails before anything is written when the archive's known size is over the limit.
    fn set_total(&mut self, total: u64) -> io::Result<()> {
        self.total = total;
        if self.limit > 0 && total > self.limit {
            return Err(too_big(total, self.limit));
        }
        Ok(())
    }

    fn dir(&self, name: &str) -> io::Result<()> {
        if let Some(rel) = safe_relative(name) {
            fs::create_dir_all(self.dest.join(rel))?;
        }
        Ok(())
    }

    fn file(&mut self, name: &str, data: &mut dyn Read) -> io::Result<()> {
        let Some(rel) = safe_relative(name) else { return Ok(()) };
        let path = self.dest.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = File::create(&path)?;
        let mut buf = vec![0u8; COPY_CHUNK];
        loop {
            let n = match data.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            self.done += n as u64;
            // A tar's size is only known by extracting it.
            if self.limit > 0 && self.done > self.limit {
                return Err(too_big(self.done, self.limit));
            }
            io::Write::write_all(&mut out, &buf[..n])?;
            (self.progress)(self.done, self.total);
        }
        Ok(())
    }
}

fn too_big(needed: u64, limit: u64) -> io::Error {
    other(format!("it needs {} MB, but only {} MB of disk space can be used", needed / MB, limit / MB))
}

fn other(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}

/// Extracts the archive at `archive` into the folder `dest` (created if needed), writing at most `limit` bytes
/// (0 = no limit).
pub fn extract(archive: &Path, dest: &Path, limit: u64, progress: &mut Progress<'_>) -> io::Result<Kind> {
    let mut file = File::open(archive)?;
    let mut head = [0u8; SNIFF_BYTES];
    let n = read_up_to(&mut file, &mut head)?;
    let kind = detect(&head[..n]).ok_or_else(|| other("not a zip, 7z or tar archive"))?;
    file.seek(SeekFrom::Start(0))?;
    fs::create_dir_all(dest)?;
    let mut sink = Sink { dest, done: 0, total: 0, limit, progress };
    match kind {
        Kind::Zip => extract_zip(BufReader::new(file), &mut sink)?,
        Kind::SevenZip => extract_7z(BufReader::new(file), &mut sink)?,
        Kind::Tar => extract_tar(BufReader::new(file), &mut sink)?,
        Kind::TarGz => extract_tar(flate2::read::GzDecoder::new(BufReader::new(file)), &mut sink)?,
    }
    hoist_single_top(dest)?;
    Ok(kind)
}

fn read_up_to(r: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

fn extract_zip<R: Read + Seek>(r: R, sink: &mut Sink) -> io::Result<()> {
    let mut zip = zip::ZipArchive::new(r).map_err(other)?;
    sink.set_total((0..zip.len()).filter_map(|i| zip.by_index(i).ok().map(|f| f.size())).sum())?;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(other)?;
        let raw = f.name_raw().to_vec();
        let Some(name) = zip_name(&raw, || f.name().ok().map(|n| n.into_owned())) else { continue };
        if f.is_dir() {
            sink.dir(&name)?;
        } else {
            sink.file(&name, &mut f)?;
        }
    }
    Ok(())
}

fn extract_7z<R: Read + Seek>(r: R, sink: &mut Sink) -> io::Result<()> {
    let mut reader = sevenz_rust2::ArchiveReader::new(r, sevenz_rust2::Password::empty()).map_err(other)?;
    sink.set_total(reader.archive().files.iter().map(|e| e.size).sum())?;
    let mut failure: Option<io::Error> = None;
    reader
        .for_each_entries(|entry, data| {
            let r = if entry.is_directory { sink.dir(&entry.name) } else { sink.file(&entry.name, data) };
            match r {
                Ok(()) => Ok(true),
                Err(e) => {
                    failure = Some(e);
                    Ok(false)
                }
            }
        })
        .map_err(other)?;
    failure.map_or(Ok(()), Err)
}

fn extract_tar<R: Read>(r: R, sink: &mut Sink) -> io::Result<()> {
    let mut tar = tar::Archive::new(r);
    for entry in tar.entries()? {
        let mut entry = entry?;
        let name = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
        match entry.header().entry_type() {
            tar::EntryType::Directory => sink.dir(&name)?,
            tar::EntryType::Regular | tar::EntryType::Continuous => sink.file(&name, &mut entry)?,
            // Links, devices and metadata entries have no place on a CE file system.
            _ => {}
        }
    }
    Ok(())
}

// ── C API (include/paisley.h) ──

/// (user, extracted bytes, total bytes or 0 if unknown).
pub type ProgressFn = unsafe extern "C" fn(*mut c_void, u64, u64);

/// Extracts `archive_path` into the folder `dest_dir`, writing at most `max_bytes` (0 = no limit). Returns 1 on
/// success; else 0 with a message in `err`.
///
/// # Safety
/// The paths must be NULL or NUL-terminated; `err` must be NULL or valid for `err_cap` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn paisley_archive_extract(
    archive_path: *const c_char,
    dest_dir: *const c_char,
    max_bytes: u64,
    progress: Option<ProgressFn>,
    user: *mut c_void,
    err: *mut c_char,
    err_cap: usize,
) -> i32 {
    let path = |p: *const c_char| (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_str().ok()).flatten();
    let (Some(src), Some(dst)) = (path(archive_path), path(dest_dir)) else {
        crate::write_c_string("bad path", err, err_cap);
        return 0;
    };
    let mut report = |done: u64, total: u64| {
        if let Some(f) = progress {
            unsafe { f(user, done, total) }
        }
    };
    match extract(Path::new(src), Path::new(dst), max_bytes, &mut report) {
        Ok(_) => 1,
        Err(e) => {
            crate::write_c_string(&e.to_string(), err, err_cap);
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("paisley-archive-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn names_stay_inside_the_destination() {
        assert_eq!(safe_relative("Bin\\App.exe"), Some(PathBuf::from("Bin/App.exe")));
        assert_eq!(safe_relative("/abs/./x"), Some(PathBuf::from("abs/x")));
        assert_eq!(safe_relative("a/../../etc"), None);
        assert_eq!(safe_relative("C:\\Windows"), None);
        assert_eq!(safe_relative(""), None);
    }

    #[test]
    fn detects_kinds() {
        assert_eq!(detect(b"PK\x03\x04rest"), Some(Kind::Zip));
        assert_eq!(detect(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C, 0, 4]), Some(Kind::SevenZip));
        assert_eq!(detect(&[0x1F, 0x8B, 8]), Some(Kind::TarGz));
        assert_eq!(detect(b"MZ"), None);
    }

    #[test]
    fn zip_roundtrip_with_hostile_names() {
        let d = temp("zip");
        let archive = d.join("a.zip");
        {
            let mut w = zip::ZipWriter::new(File::create(&archive).unwrap());
            let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            w.add_directory("Bin/", o).unwrap();
            w.start_file("Bin\\App.exe", o).unwrap();
            w.write_all(b"MZ app").unwrap();
            w.start_file("../evil.txt", o).unwrap();
            w.write_all(b"no").unwrap();
            w.start_file("__MACOSX/._App.exe", o).unwrap();
            w.write_all(b"meta").unwrap();
            w.start_file("readme.txt", o).unwrap();
            w.write_all(b"r").unwrap();
            w.finish().unwrap();
        }
        let out = d.join("out");
        let mut last = (0, 0);
        assert_eq!(extract(&archive, &out, 0, &mut |a, b| last = (a, b)).unwrap(), Kind::Zip);
        assert_eq!(fs::read(out.join("Bin/App.exe")).unwrap(), b"MZ app");
        assert!(!d.join("evil.txt").exists());
        assert!(!out.join("__MACOSX").exists());
        assert_eq!(last.0, 7);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn zip_names_fall_back_to_cp949() {
        // "한글.exe" in EUC-KR.
        let raw = [0xC7, 0xD1, 0xB1, 0xDB, b'.', b'e', b'x', b'e'];
        assert_eq!(zip_name(&raw, || None).as_deref(), Some("한글.exe"));
        assert_eq!(zip_name("ü.txt".as_bytes(), || None).as_deref(), Some("ü.txt"));
        assert_eq!(zip_name(&[0xFF, 0xFF], || Some("cp437".into())).as_deref(), Some("cp437"));
    }

    #[test]
    fn tar_gz_roundtrip_strips_the_single_top_folder() {
        let d = temp("tgz");
        let archive = d.join("a.tar.gz");
        {
            let gz = flate2::write::GzEncoder::new(File::create(&archive).unwrap(), flate2::Compression::default());
            let mut t = tar::Builder::new(gz);
            let mut h = tar::Header::new_gnu();
            h.set_size(3);
            h.set_mode(0o644);
            h.set_cksum();
            t.append_data(&mut h, "Storage/x.txt", &b"abc"[..]).unwrap();
            t.into_inner().unwrap().finish().unwrap();
        }
        let out = d.join("out");
        assert_eq!(extract(&archive, &out, 0, &mut |_, _| {}).unwrap(), Kind::TarGz);
        assert_eq!(fs::read(out.join("x.txt")).unwrap(), b"abc");
        assert!(!out.join("Storage").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn seven_zip_roundtrip() {
        let d = temp("7z");
        let src = d.join("src");
        fs::create_dir_all(src.join("Bin")).unwrap();
        fs::write(src.join("Bin/App.exe"), b"MZ seven").unwrap();
        fs::write(src.join("readme.txt"), b"hello").unwrap();
        let archive = d.join("a.7z");
        sevenz_rust2::compress_to_path(&src, &archive).unwrap();
        let out = d.join("out");
        assert_eq!(extract(&archive, &out, 0, &mut |_, _| {}).unwrap(), Kind::SevenZip);
        assert_eq!(fs::read(out.join("Bin/App.exe")).unwrap(), b"MZ seven");
        assert_eq!(fs::read(out.join("readme.txt")).unwrap(), b"hello");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn refuses_archives_bigger_than_the_limit() {
        let d = temp("limit");
        let archive = d.join("big.zip");
        {
            let mut w = zip::ZipWriter::new(File::create(&archive).unwrap());
            w.start_file("a.bin", zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(&[0u8; 4096]).unwrap();
            w.finish().unwrap();
        }
        let out = d.join("out");
        let e = extract(&archive, &out, 1024, &mut |_, _| {}).unwrap_err();
        assert!(e.to_string().contains("disk space"), "{e}");
        assert!(!out.join("a.bin").exists());
        assert_eq!(extract(&archive, &d.join("ok"), 8192, &mut |_, _| {}).unwrap(), Kind::Zip);
    }

    #[test]
    fn rejects_other_files() {
        let d = temp("bad");
        let f = d.join("x.bin");
        fs::write(&f, b"MZ not an archive").unwrap();
        assert!(extract(&f, &d.join("out"), 0, &mut |_, _| {}).is_err());
        let _ = fs::remove_dir_all(&d);
    }
}
