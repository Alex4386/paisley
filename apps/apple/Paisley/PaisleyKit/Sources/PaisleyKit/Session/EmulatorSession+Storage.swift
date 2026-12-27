import Foundation
import WinceFFI

/// Storage of a device: mounting folders and archives (also while a program runs, as the browser shell does),
/// running a program picked as a host file, and browsing the device's file system.
extension EmulatorSession {
    /// One entry of a device directory.
    struct FileEntry: Identifiable, Hashable {
        var name: String
        var isDir: Bool
        var size: Double
        /// When it was last changed, nil if unknown.
        var modified: Date?
        var id: String { name }
    }

    /// Mounts a host folder or archive at `cePath` (default: the next free mount point) and remembers it for this
    /// device. Only this item is prepared (an archive is extracted); the other mounts are left as they are. While a
    /// program runs, it is mounted into it at once. `then` gets whether it worked.
    func mount(_ item: URL, at cePath: String? = nil, then: ((Bool) -> Void)? = nil) {
        let ce = cePath ?? freeMountPoint()
        let source = DeviceProfile.Mount(cePath: ce, source: .local(item))
        let showProgress = !phase.isActive && DeviceProfile.needsPreparing([source])
        if showProgress { phase = .preparing("Extracting \(item.lastPathComponent)…", nil) }
        let report = progressReporter()
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let result = Result { try DeviceProfile.prepare([source], progress: report) }
            DispatchQueue.main.async {
                guard let self else { return }
                if showProgress, case .preparing = self.phase { self.phase = .ready }
                let failed = { (reason: String) in
                    self.problem = Problem(title: "\(item.lastPathComponent) could not be mounted", message: EmulatorSession.sentence(reason))
                    then?(false)
                }
                let mounted = { (m: WinceEmulator.Mount) in
                    self.install(m)
                    if self.profile.isDefaultDevice && DeviceProfile.profileFile(in: m.url) != nil {
                        self.foundProfile = FoundProfile(item: item, name: item.lastPathComponent)
                    }
                    then?(true)
                }
                guard case let .success(ready) = result, let m = ready.first else {
                    if case let .failure(error) = result { failed(error.localizedDescription) }
                    return
                }
                guard self.remember(item, at: ce) else {
                    failed("Paisley could not keep access to it")
                    return
                }
                guard self.phase.isActive, let emulator = self.emulator else {
                    mounted(m)
                    return
                }
                emulator.send(.mount(m) { ok in
                    DispatchQueue.main.async { if ok { mounted(m) } else { failed("The device refused the mount point \(ce)") } }
                })
            }
        }
    }

    /// Takes files dropped on the device: folders and archives are mounted one after the other, a program is run.
    func take(dropped items: [URL]) {
        guard let item = items.first else { return }
        let rest = Array(items.dropFirst())
        var isDir: ObjCBool = false
        FileManager.default.fileExists(atPath: item.path, isDirectory: &isDir)
        if isDir.boolValue || HostConstants.archiveExtensions.contains(item.pathExtension.lowercased()) {
            mount(item) { [weak self] _ in self?.take(dropped: rest) }
        } else if item.pathExtension.lowercased() == "exe" {
            if phase.isActive { problem = Problem(title: "A program is running", message: "Stop it before you run \(item.lastPathComponent).") } else { runFile(item) }
        } else {
            problem = Problem(title: "\(item.lastPathComponent) cannot be used", message: "Drop a folder, a zip, 7z or tar archive, or an .exe file.")
        }
    }

    /// The next mount point to fill: the first of the profile's that is empty, else "\\Storage Card", then
    /// "\\Storage Card2", "\\Storage Card3"... (the browser shell's nextMountPath).
    func freeMountPoint() -> String {
        let mounted = Set(prepared.map { $0.cePath.lowercased() })
        if let p = profile.mounts.first(where: { !mounted.contains($0.cePath.lowercased()) }) { return p.cePath }
        var name = HostConstants.defaultMountPath
        var n = 2
        while mounted.contains(name.lowercased()) {
            name = "\(HostConstants.defaultMountPath)\(n)"
            n += 1
        }
        return name
    }

    /// Remembers the item for the mount point (and the mount point, if the profile does not have it).
    private func remember(_ item: URL, at ce: String) -> Bool {
        if !profile.allMounts.contains(where: { $0.cePath.caseInsensitiveCompare(ce) == .orderedSame }) {
            ExtraMounts.add(ce, for: profile)
        }
        return MountChoices.set(item, for: profile, cePath: ce)
    }

    /// Makes a prepared mount current (replacing what was at its mount point).
    private func install(_ m: WinceEmulator.Mount) {
        prepared.removeAll { $0.cePath.caseInsensitiveCompare(m.cePath) == .orderedSame }
        prepared.append(m)
        updateMountStates()
        autorunIfReady()
    }

    /// Forgets the user's choice for a mount point (a mount point the user added goes away with it).
    func forgetChoice(_ cePath: String) {
        if ExtraMounts.list(for: profile).contains(where: { $0.caseInsensitiveCompare(cePath) == .orderedSame }) {
            ExtraMounts.remove(cePath, for: profile)
        }
        MountChoices.set(nil, for: profile, cePath: cePath)
    }

    /// Downloads an archive (once) and mounts it at the first empty mount point.
    func mountRemote(_ url: URL) {
        let wasActive = phase.isActive
        if !wasActive { phase = .preparing("Downloading \(url.lastPathComponent)…", nil) }
        let report = progressReporter()
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let result = Result { try ArchiveStore.download(url, progress: report) }
            DispatchQueue.main.async {
                guard let self else { return }
                switch result {
                case let .success(file):
                    if !wasActive { self.phase = .ready }
                    self.mount(file)
                case let .failure(error):
                    if !wasActive { self.phase = .ready }
                    self.problem = Problem(title: "\(url.lastPathComponent) could not be downloaded",
                                           message: EmulatorSession.sentence(error.localizedDescription))
                }
            }
        }
    }

    /// Unmounts a mount point and forgets it. Only while no program runs (as in the browser shell). The other mounts
    /// are left as they are.
    func clearMount(_ cePath: String) {
        guard !phase.isActive else { return }
        forgetChoice(cePath)
        prepared.removeAll { $0.cePath.caseInsensitiveCompare(cePath) == .orderedSame }
        updateMountStates()
    }

    /// Runs a program picked as a host file: from its mount when it is on one, else its folder is mounted first.
    func runFile(_ file: URL, args: String = "") {
        if let ce = cePath(forHost: file) {
            run(ce, args: args)
            return
        }
        let point = freeMountPoint()
        mount(file.deletingLastPathComponent(), at: point) { [weak self] ok in
            if ok { self?.run("\(point)\\\(file.lastPathComponent)", args: args) }
        }
    }

    /// The CE path of a host file inside a mounted folder.
    func cePath(forHost file: URL) -> String? {
        let path = file.standardizedFileURL.resolvingSymlinksInPath().path
        for m in prepared {
            let root = m.url.standardizedFileURL.resolvingSymlinksInPath().path
            guard path.hasPrefix(root + "/") else { continue }
            let rel = path.dropFirst(root.count + 1).split(separator: "/").joined(separator: "\\")
            return "\(m.cePath)\\\(rel)"
        }
        return nil
    }

    /// Lists a device directory: the running program's file system, or with no program running the mounted folders
    /// ("\" lists the mount points). nil if it does not exist. `done` runs on the main thread.
    func list(_ cePath: String, done: @escaping ([FileEntry]?) -> Void) {
        if phase == .running, let emulator {
            emulator.send(.list(cePath) { entries in
                let out = entries?.map { FileEntry(name: $0.name, isDir: $0.isDir, size: $0.size, modified: $0.mtime > 0 ? Date(timeIntervalSince1970: $0.mtime / 1000) : nil) }
                DispatchQueue.main.async { done(out) }
            })
            return
        }
        done(listMounted(cePath))
    }

    private func listMounted(_ cePath: String) -> [FileEntry]? {
        let path = cePath.hasSuffix("\\") && cePath.count > 1 ? String(cePath.dropLast()) : cePath
        if path == "\\" || path.isEmpty {
            return prepared.map { FileEntry(name: String($0.cePath.dropFirst()), isDir: true, size: 0) }
        }
        let lower = path.lowercased()
        guard let m = prepared.first(where: { lower == $0.cePath.lowercased() || lower.hasPrefix($0.cePath.lowercased() + "\\") }) else {
            return nil
        }
        let rel = path.dropFirst(m.cePath.count).split(separator: "\\").map(String.init)
        let dir = rel.reduce(m.url) { $0.appendingPathComponent($1) }
        let keys: [URLResourceKey] = [.isDirectoryKey, .fileSizeKey, .contentModificationDateKey]
        guard let items = try? FileManager.default.contentsOfDirectory(at: dir, includingPropertiesForKeys: keys) else { return nil }
        return items.map { u in
            let v = try? u.resourceValues(forKeys: Set(keys))
            return FileEntry(name: u.lastPathComponent, isDir: v?.isDirectory ?? false, size: Double(v?.fileSize ?? 0),
                             modified: v?.contentModificationDate)
        }
    }
}
