import Darwin
import Foundation
import WinceFFI

/// stat(2) (inside HostFileSystem the name `stat` means the method).
private func posixStat(_ path: String, _ st: inout stat) -> Int32 {
    stat(path, &st)
}

/// The fs_* services of WcePlatform over POSIX: every mount id maps to a host directory, and relative paths are
/// validated so the guest can never leave its mount. Descriptors handed to the emulator are POSIX descriptors.
/// Used only from the emulator thread.
final class HostFileSystem {
    private var roots: [URL] = []
    private var open: Set<Int32> = []
    /// The last fs_list answer, reused when the emulator asks again with a bigger buffer.
    private var lastList: (key: String, json: Data)?

    struct Stat {
        var isDir: Bool
        var attributes: UInt32
        var size: Double
        var ctime: Double
        var mtime: Double
        var atime: Double
    }

    /// Adds a mount and returns its id.
    func addRoot(_ url: URL) -> UInt32 {
        roots.append(url)
        return UInt32(roots.count - 1)
    }

    deinit { closeAll() }

    func closeAll() {
        for fd in open { Darwin.close(fd) }
        open.removeAll()
    }

    /// One path segment is safe to append: not only dots/spaces (Win32 strips those, so ".." could appear), no
    /// separators, drive or stream colons, NULs or control characters.
    private static func validSegment(_ s: Substring) -> Bool {
        if s.allSatisfy({ $0 == "." || $0 == " " }) { return false }
        return !s.unicodeScalars.contains { $0 == "\\" || $0 == ":" || $0.value < 0x20 }
    }

    /// Host path of `rel` ('/'-separated, "" = root) under mount `mount`, or nil if invalid.
    func resolve(_ mount: UInt32, _ rel: String) -> String? {
        guard Int(mount) < roots.count else { return nil }
        var url = roots[Int(mount)]
        let trimmed = rel.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        if trimmed.isEmpty { return url.path }
        for seg in trimmed.split(separator: "/", omittingEmptySubsequences: false) {
            guard Self.validSegment(seg) else { return nil }
            url.appendPathComponent(String(seg))
        }
        return url.path
    }

    private static func ms(_ t: timespec) -> Double {
        Double(t.tv_sec) * 1000 + Double(t.tv_nsec) / 1_000_000
    }

    private static func stat(path: String) -> Stat? {
        var st = Darwin.stat()
        guard posixStat(path, &st) == 0 else { return nil }
        let isDir = (st.st_mode & S_IFMT) == S_IFDIR
        let readOnly = access(path, W_OK) != 0
        return Stat(
            isDir: isDir,
            attributes: readOnly ? HostConstants.fileAttributeReadOnly : 0,
            size: isDir ? 0 : Double(st.st_size),
            ctime: ms(st.st_birthtimespec),
            mtime: ms(st.st_mtimespec),
            atime: ms(st.st_atimespec)
        )
    }

    func stat(_ mount: UInt32, _ rel: String) -> Stat? {
        resolve(mount, rel).flatMap { Self.stat(path: $0) }
    }

    /// The JSON array fs_list answers with, or nil when `rel` is not a directory.
    func listJSON(_ mount: UInt32, _ rel: String) -> Data? {
        let key = "\(mount)|\(rel)"
        if let l = lastList, l.key == key { return l.json }
        guard let dir = resolve(mount, rel), let names = try? FileManager.default.contentsOfDirectory(atPath: dir) else {
            return nil
        }
        var entries: [[String: Any]] = []
        for name in names.sorted() {
            guard let s = Self.stat(path: (dir as NSString).appendingPathComponent(name)) else { continue }
            entries.append([
                "name": name, "isDir": s.isDir, "size": s.size, "attributes": s.attributes,
                "ctime": s.ctime, "mtime": s.mtime, "atime": s.atime,
            ])
        }
        guard let json = try? JSONSerialization.data(withJSONObject: entries) else { return nil }
        lastList = (key, json)
        return json
    }

    /// Anything that changes a directory makes the cached listing stale.
    private func changed() { lastList = nil }

    func open(_ mount: UInt32, _ rel: String, flags: UInt32) -> Int32 {
        guard let path = resolve(mount, rel) else { return -1 }
        if let s = Self.stat(path: path), s.isDir { return -1 }
        let write = flags & UInt32(WCE_OPEN_WRITE) != 0
        let create = flags & UInt32(WCE_OPEN_CREATE) != 0
        let truncate = flags & UInt32(WCE_OPEN_TRUNCATE) != 0
        var oflag = (write || create || truncate) ? O_RDWR : O_RDONLY
        if create { oflag |= O_CREAT }
        if truncate { oflag |= O_TRUNC }
        let fd = Darwin.open(path, oflag | O_CLOEXEC, 0o644)
        guard fd >= 0 else { return -1 }
        if create { changed() }
        open.insert(fd)
        return fd
    }

    func read(_ fd: Int32, pos: Double, into buf: UnsafeMutablePointer<UInt8>, count: Int) -> Int32 {
        guard open.contains(fd), pos >= 0 else { return -1 }
        var done = 0
        while done < count {
            let n = pread(fd, buf + done, count - done, off_t(pos) + off_t(done))
            if n > 0 { done += n } else if n < 0 && errno == EINTR { continue } else { break }
        }
        return Int32(clamping: done)
    }

    func write(_ fd: Int32, pos: Double, from buf: UnsafePointer<UInt8>, count: Int) -> Int32 {
        guard open.contains(fd), pos >= 0 else { return -1 }
        var done = 0
        while done < count {
            let n = pwrite(fd, buf + done, count - done, off_t(pos) + off_t(done))
            if n > 0 { done += n } else if n < 0 && errno == EINTR { continue } else { break }
        }
        return Int32(clamping: done)
    }

    func size(_ fd: Int32) -> Double {
        var st = Darwin.stat()
        guard open.contains(fd), fstat(fd, &st) == 0 else { return 0 }
        return Double(st.st_size)
    }

    func truncate(_ fd: Int32, length: Double) -> Bool {
        open.contains(fd) && length >= 0 && ftruncate(fd, off_t(length)) == 0
    }

    func flush(_ fd: Int32) {
        if open.contains(fd) { fsync(fd) }
    }

    func close(_ fd: Int32) {
        if open.remove(fd) != nil { Darwin.close(fd) }
    }

    func mkdir(_ mount: UInt32, _ rel: String) -> Bool {
        guard let p = resolve(mount, rel) else { return false }
        changed()
        return Darwin.mkdir(p, 0o755) == 0
    }

    func remove(_ mount: UInt32, _ rel: String) -> Bool {
        guard let p = resolve(mount, rel), let s = Self.stat(path: p), !s.isDir else { return false }
        changed()
        return unlink(p) == 0
    }

    func rmdir(_ mount: UInt32, _ rel: String) -> Bool {
        guard let p = resolve(mount, rel) else { return false }
        changed()
        return Darwin.rmdir(p) == 0
    }

    /// MoveFile semantics: fails if the destination exists as a different file; a case-only rename of the same
    /// file on a case-insensitive volume is allowed.
    func rename(_ mount: UInt32, from: String, to: String) -> Bool {
        guard let f = resolve(mount, from), let t = resolve(mount, to) else { return false }
        var a = Darwin.stat()
        var b = Darwin.stat()
        guard posixStat(f, &a) == 0 else { return false }
        if posixStat(t, &b) == 0 && (a.st_dev != b.st_dev || a.st_ino != b.st_ino) { return false }
        changed()
        return Darwin.rename(f, t) == 0
    }

    /// NaN leaves a time unchanged. ctime is the birth time.
    func setTimes(_ mount: UInt32, _ rel: String, ctime: Double, atime: Double, mtime: Double) -> Bool {
        guard let p = resolve(mount, rel) else { return false }
        func spec(_ v: Double) -> timespec {
            guard v.isFinite, v >= 0 else { return timespec(tv_sec: 0, tv_nsec: HostConstants.utimeOmit) }
            let secs = (v / 1000).rounded(.down)
            return timespec(tv_sec: Int(secs), tv_nsec: Int((v - secs * 1000) * 1_000_000))
        }
        var times = [spec(atime), spec(mtime)]
        guard utimensat(AT_FDCWD, p, &times, 0) == 0 else { return false }
        if ctime.isFinite, ctime >= 0 {
            try? FileManager.default.setAttributes([.creationDate: Date(timeIntervalSince1970: ctime / 1000)], ofItemAtPath: p)
        }
        changed()
        return true
    }
}
