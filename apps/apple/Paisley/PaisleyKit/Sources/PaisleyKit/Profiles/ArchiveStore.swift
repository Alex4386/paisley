import Foundation
import UniformTypeIdentifiers
import WinceFFI

/// Archives (zip, 7z, tar, tar.gz) used as folders: a mount's hostDir or "url", a folder picked for a mount, or a
/// whole device. The native library (Native/src/archive.rs) extracts each one once into Application Support; the
/// copy is reused until the archive file changes (path, size or date), so what the device writes there is kept.
/// Like the browser shell, a single top-level folder is stripped and __MACOSX / .DS_Store are skipped.
/// Every function here blocks: call them off the main thread.
enum ArchiveStore {
    /// (what is happening, fraction done or nil when unknown). Called on the working thread.
    typealias Progress = (_ what: String, _ fraction: Double?) -> Void

    struct Failure: LocalizedError {
        let errorDescription: String?
        init(_ why: String) { errorDescription = why }
    }

    /// Content types a picker offers for archives.
    static var contentTypes: [UTType] {
        [.archive, .zip] + HostConstants.archiveExtensions.compactMap { UTType(filenameExtension: $0) }
    }

    /// Whether `url` is an archive rather than a folder: an existing file, or a missing path with an archive extension.
    static func isArchive(_ url: URL) -> Bool {
        var isDir: ObjCBool = false
        if FileManager.default.fileExists(atPath: url.path, isDirectory: &isDir) { return !isDir.boolValue }
        return HostConstants.archiveExtensions.contains(url.pathExtension.lowercased())
    }

    private static var root: URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        return base.appendingPathComponent("Paisley", isDirectory: true)
            .appendingPathComponent(HostConstants.archiveCacheFolder, isDirectory: true)
    }

    /// The archive's name without its archive extensions ("maps.tar.gz" -> "maps").
    static func baseName(_ url: URL) -> String {
        var u = url
        while HostConstants.archiveExtensions.contains(u.pathExtension.lowercased()) { u = u.deletingPathExtension() }
        let name = u.lastPathComponent
        return name.isEmpty ? "Archive" : name
    }

    /// The folder holding the archive's contents, extracting it first unless an up-to-date copy exists.
    static func folder(for archive: URL, progress: @escaping Progress) throws -> URL {
        let attrs = try FileManager.default.attributesOfItem(atPath: archive.path)
        let size = (attrs[.size] as? NSNumber)?.uint64Value ?? 0
        let mtime = (attrs[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0
        let slot = root.appendingPathComponent(fnv("\(archive.standardizedFileURL.path)|\(size)|\(mtime)"), isDirectory: true)
        let dest = slot.appendingPathComponent(baseName(archive), isDirectory: true)
        let done = slot.appendingPathComponent(HostConstants.archiveDoneMarker)
        let fm = FileManager.default
        if fm.fileExists(atPath: done.path) && fm.fileExists(atPath: dest.path) { return dest }

        try? fm.removeItem(at: slot)
        try fm.createDirectory(at: slot, withIntermediateDirectories: true)
        try extract(archive, into: dest) { progress("Extracting \(archive.lastPathComponent)…", $0) }
        fm.createFile(atPath: done.path, contents: Data())
        return dest
    }

    /// Extracts `archive` into the folder `dest` (created; it must not exist yet).
    static func extract(_ archive: URL, into dest: URL, progress: @escaping (Double?) -> Void) throws {
        final class Box {
            let report: (Double?) -> Void
            var lastPercent = -1
            init(_ report: @escaping (Double?) -> Void) { self.report = report }
        }
        let box = Box(progress)
        var err = [CChar](repeating: 0, count: HostConstants.nativeErrorCapacity)
        let onProgress: CenProgressFn = { user, done, total in
            guard let user else { return }
            let box = Unmanaged<Box>.fromOpaque(user).takeUnretainedValue()
            let percent = total > 0 ? Int(done * 100 / total) : -2
            guard percent != box.lastPercent else { return }
            box.lastPercent = percent
            box.report(total > 0 ? Double(done) / Double(total) : nil)
        }
        progress(nil)
        let ok = withExtendedLifetime(box) {
            paisley_archive_extract(archive.path, dest.path, writableBytes(at: dest), onProgress, Unmanaged.passUnretained(box).toOpaque(), &err, err.count)
        }
        guard ok == 1 else {
            try? FileManager.default.removeItem(at: dest)
            throw Failure("Cannot extract \(archive.lastPathComponent): \(String(cString: err))")
        }
    }

    /// Bytes an extraction may write on the volume of `dest`: its free space less a reserve, so that an archive
    /// never fills the disk (0 = unknown, no limit).
    private static func writableBytes(at dest: URL) -> UInt64 {
        let probe = dest.deletingLastPathComponent()
        guard let free = try? probe.resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey]).volumeAvailableCapacityForImportantUsage
        else { return 0 }
        return UInt64(max(free - HostConstants.diskReserveBytes, 1))
    }

    /// The archive at an http(s) URL, downloaded once and then kept.
    static func download(_ remote: URL, progress: @escaping Progress) throws -> URL {
        let dir = root.appendingPathComponent(HostConstants.archiveDownloadsFolder, isDirectory: true)
        let file = dir.appendingPathComponent(fnv(remote.absoluteString), isDirectory: true)
            .appendingPathComponent(remote.lastPathComponent.isEmpty ? "archive" : remote.lastPathComponent)
        let fm = FileManager.default
        if fm.fileExists(atPath: file.path) { return file }
        try fm.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)

        let what = "Downloading \(remote.host ?? remote.absoluteString)…"
        progress(what, nil)
        var outcome: Result<Void, Error> = .failure(Failure("The download did not finish."))
        let finished = DispatchSemaphore(value: 0)
        let task = URLSession.shared.downloadTask(with: remote) { tmp, response, error in
            defer { finished.signal() }
            if let error { outcome = .failure(error); return }
            if let http = response as? HTTPURLResponse, !(200..<300).contains(http.statusCode) {
                outcome = .failure(Failure("\(remote.absoluteString): HTTP \(http.statusCode)"))
                return
            }
            guard let tmp else { return }
            outcome = Result { try fm.moveItem(at: tmp, to: file) }
        }
        let watch = task.progress.observe(\.fractionCompleted) { p, _ in
            progress(what, p.totalUnitCount > 0 ? p.fractionCompleted : nil)
        }
        task.resume()
        finished.wait()
        watch.invalidate()
        try outcome.get()
        return file
    }

    /// A short, file-name-safe hash (FNV-1a, 64 bit).
    private static func fnv(_ text: String) -> String {
        var hash: UInt64 = 0xcbf2_9ce4_8422_2325
        for b in text.utf8 {
            hash ^= UInt64(b)
            hash = hash &* 0x0000_0100_0000_01b3
        }
        return String(hash, radix: 16)
    }
}
