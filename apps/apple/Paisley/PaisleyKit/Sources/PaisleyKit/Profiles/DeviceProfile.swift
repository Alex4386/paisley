import Foundation
import WinceFFI

/// A device profile: the same document the runner (`wince-run --profile`) and the browser shell use. It is an
/// EmulatorConfig (screen, registrySeed, gpsOutputs, gpsApi, hostDlls, patches, oemInfo; passed to wce_emu_new)
/// plus front-end keys:
///
///     "name":     "My device"
///     "mounts":   [{"cePath": "\\Storage Card", "hostDir": "card"}]   a folder or an archive (zip, 7z, tar),
///                                                                     relative to the profile; "url": an archive
///                                                                     to download; neither = ask
///     "autorun":  {"exe": "\\Storage Card\\Bin\\App.exe", "args": ""}
///     "hostDlls": [{"name": "oem.dll", "path": "dlls/oem.dll"}, ...]  "path" as in the runner, or inline "image"
///     "script":   "<profile script source>"                          as the browser shell exports it
///     "rotation": 0 | 90 | 180 | 270                                   Paisley only: initial rotation, clockwise
///
/// A profile is a folder with wince-profile.json (or wince-profile.js) at its root, or the file itself. A profile
/// script is an ES module whose default export is the profile; its hostDlls may hold functions.
/// Without "mounts" the profile's folder is mounted at \Storage Card. Mounts without a folder stay empty until one is
/// picked; they never keep the device from starting. Without "autorun" the device starts with no program running and
/// Paisley lists the programs it can run. With no profile at all there is the default device (`defaultDevice`).
struct DeviceProfile: Identifiable, Hashable {
    struct Autorun: Hashable, Codable {
        var exe: String
        var args: String
    }

    struct Mount: Hashable {
        enum Source: Hashable {
            case folder(URL)
            /// A zip / 7z / tar file, extracted by ArchiveStore.
            case archive(URL)
            /// An archive at an http(s) URL (the browser shell's mount "url"), downloaded by ArchiveStore.
            case remote(URL)
            /// None given: ask the user for a folder or archive (remembered in MountChoices).
            case ask

            /// A local folder or archive picked or named for a mount.
            static func local(_ url: URL) -> Source { ArchiveStore.isArchive(url) ? .archive(url) : .folder(url) }
        }

        var cePath: String
        var source: Source

        /// As an entry of a profile's "mounts" (local paths in full).
        var entry: [String: Any] {
            switch source {
            case let .folder(u), let .archive(u): return ["cePath": cePath, "hostDir": u.path]
            case let .remote(u): return ["cePath": cePath, "url": u.absoluteString]
            case .ask: return ["cePath": cePath]
            }
        }

        /// The profile's local folder or archive, when it does not exist on this machine.
        var missingPath: String? {
            switch source {
            case let .folder(u), let .archive(u):
                return FileManager.default.fileExists(atPath: u.path) ? nil : u.path
            case .remote, .ask:
                return nil
            }
        }
    }

    /// Stable identity, used for per-device storage and preferences.
    let id: String
    let folderURL: URL
    let profileURL: URL
    let name: String
    let screenWidth: Int
    let screenHeight: Int
    let mounts: [Mount]
    let autorun: Autorun?
    let rotation: ScreenRotation
    /// The plain profile document (JSON object).
    let document: Data
    /// Profile script source, if the profile is (or carries) one.
    let script: String?

    static func == (a: DeviceProfile, b: DeviceProfile) -> Bool { a.id == b.id }
    func hash(into h: inout Hasher) { h.combine(id) }

    enum LoadError: LocalizedError {
        case noProfile(URL)
        case invalid(URL, String)

        var errorDescription: String? {
            switch self {
            case let .noProfile(u): return "\(u.lastPathComponent) has no \(HostConstants.profileFileName)."
            case let .invalid(u, why): return "\(u.lastPathComponent) is not a valid device profile: \(why)"
            }
        }
    }

    /// The profile file of a device folder, if it has one.
    static func profileFile(in folder: URL) -> URL? {
        let names = [HostConstants.profileFileName] + HostConstants.profileScriptFileNames
        return names.map { folder.appendingPathComponent($0) }.first { FileManager.default.fileExists(atPath: $0.path) }
    }

    /// Loads a profile from a device folder or from the profile file itself. The document
    /// is read by the emulator's own parser (paisley_profile_load: wince_hle::device_profile, as the runner reads it);
    /// a profile script is evaluated first, and its default export is that document.
    static func load(from url: URL) throws -> DeviceProfile {
        var isDir: ObjCBool = false
        FileManager.default.fileExists(atPath: url.path, isDirectory: &isDir)
        let folder = isDir.boolValue ? url : url.deletingLastPathComponent()
        guard let profileURL = isDir.boolValue ? profileFile(in: url) : url,
              let data = try? Data(contentsOf: profileURL)
        else { throw LoadError.noProfile(folder) }

        var obj: [String: Any]
        var script: String?
        if HostConstants.profileScriptExtensions.contains(profileURL.pathExtension.lowercased()) {
            guard let source = String(data: data, encoding: .utf8) else { throw LoadError.invalid(profileURL, "not UTF-8 text") }
            do { obj = try ProfileScript.plainProfile(source) } catch { throw LoadError.invalid(profileURL, error.localizedDescription) }
            script = source
        } else {
            guard let o = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
                throw LoadError.invalid(profileURL, "not a JSON object")
            }
            obj = o
            script = (o["script"] as? String).flatMap { $0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? nil : $0 }
        }
        obj.removeValue(forKey: "script")
        // Paisley's own key (the initial rotation); the emulator does not know it.
        let rotation = ScreenRotation(degrees: (obj.removeValue(forKey: "rotation") as? NSNumber)?.intValue ?? 0)
        guard let plain = try? JSONSerialization.data(withJSONObject: obj) else { throw LoadError.invalid(profileURL, "not plain data") }

        let parsed: [String: Any]
        do { parsed = try parse(plain, base: folder) } catch { throw LoadError.invalid(profileURL, error.localizedDescription) }
        let width = (parsed["screenWidth"] as? NSNumber)?.intValue ?? HostConstants.defaultScreenWidth
        let height = (parsed["screenHeight"] as? NSNumber)?.intValue ?? HostConstants.defaultScreenHeight
        var mounts: [Mount] = (parsed["mounts"] as? [[String: Any]] ?? []).map { m in
            let ce = m["cePath"] as? String ?? ""
            if let dir = m["hostDir"] as? String { return Mount(cePath: ce, source: .local(URL(fileURLWithPath: dir).standardizedFileURL)) }
            if let u = (m["url"] as? String).flatMap(URL.init(string:)) { return Mount(cePath: ce, source: .remote(u)) }
            return Mount(cePath: ce, source: .ask)
        }
        // A profile without mounts is a device folder: it is the storage card (as the runner finds a profile at the
        // root of a mounted folder).
        if obj["mounts"] == nil { mounts = [Mount(cePath: HostConstants.defaultMountPath, source: .folder(folder))] }
        let autorun = (parsed["autorun"] as? [String: Any]).map {
            Autorun(exe: $0["exe"] as? String ?? "", args: $0["args"] as? String ?? "")
        }
        let config = (parsed["config"] as? [String: Any]) ?? [:]
        return DeviceProfile(
            id: ProfileLibrary.id(folder), folderURL: folder, profileURL: profileURL,
            name: (parsed["name"] as? String) ?? folder.lastPathComponent,
            screenWidth: width, screenHeight: height, mounts: mounts, autorun: autorun, rotation: rotation,
            document: (try? JSONSerialization.data(withJSONObject: config)) ?? Data("{}".utf8), script: script
        )
    }

    private struct Invalid: LocalizedError {
        let errorDescription: String?
        init(_ why: String) { errorDescription = why }
    }

    /// paisley_profile_load.
    private static func parse(_ json: Data, base: URL) throws -> [String: Any] {
        var err = [CChar](repeating: 0, count: HostConstants.nativeErrorCapacity)
        let call = { (out: UnsafeMutablePointer<UInt8>?, cap: Int) -> Int32 in
            json.withUnsafeBytes { j in
                paisley_profile_load(j.bindMemory(to: UInt8.self).baseAddress, j.count, base.path, out, cap, &err, err.count)
            }
        }
        let needed = Int(call(nil, 0))
        guard needed >= 0 else { throw Invalid(String(cString: err)) }
        var out = [UInt8](repeating: 0, count: needed)
        guard out.withUnsafeMutableBufferPointer({ call($0.baseAddress, needed) }) == needed,
              let obj = (try? JSONSerialization.jsonObject(with: Data(out))) as? [String: Any]
        else { throw Invalid(String(cString: err)) }
        return obj
    }

    /// How many entries the profile's config has under `key` (an array: registrySeed, hostDlls, patches...).
    func count(of key: String) -> Int {
        ((try? emulatorConfig())?[key] as? [Any])?.count ?? 0
    }

    /// The profile's GPS outputs, as "COM2: NMEA".
    var gpsOutputs: [String] {
        ((try? emulatorConfig())?["gpsOutputs"] as? [[String: Any]] ?? []).map {
            "\($0["device"] as? String ?? "?") \(($0["protocol"] as? String ?? "nmea").uppercased())"
        }
    }

    /// What the profile sets, in a few words each, for lists (the browser's profileFacts).
    var facts: [String] {
        var out = ["\(screenWidth) × \(screenHeight)"]
        let counted = { (n: Int, what: String) in if n > 0 { out.append("\(n) \(what)\(n == 1 ? "" : "s")") } }
        counted(count(of: "registrySeed"), "registry value")
        if !gpsOutputs.isEmpty { out.append("GPS " + gpsOutputs.joined(separator: ", ")) }
        if (try? emulatorConfig())?["gpsApi"] as? Bool == true { out.append("gpsapi.dll") }
        if script != nil { out.append("script") }
        counted(count(of: "hostDlls"), "host DLL")
        counted(count(of: "patches"), "patch".appending(count(of: "patches") == 1 ? "" : "e"))
        return out
    }

    /// The emulator config for a launch (host DLL "path"s already read into "image" by the parser).
    func emulatorConfig() throws -> [String: Any] {
        guard let obj = (try? JSONSerialization.jsonObject(with: document)) as? [String: Any] else {
            throw LoadError.invalid(profileURL, "not a JSON object")
        }
        return obj
    }

    /// A short, file-name-safe key derived from `id` (FNV-1a, 64 bit).
    var storageKey: String {
        var hash: UInt64 = 0xcbf2_9ce4_8422_2325
        for b in id.utf8 {
            hash ^= UInt64(b)
            hash = hash &* 0x0000_0100_0000_01b3
        }
        let safe = folderURL.lastPathComponent.filter { $0.isLetter || $0.isNumber || $0 == "-" || $0 == "_" }
        return "\(safe.prefix(32))-\(String(hash, radix: 16))"
    }

    /// The device used without a profile: the emulator's default settings and an empty \Storage Card.
    static func defaultDevice() -> DeviceProfile {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        let folder = base.appendingPathComponent("Paisley", isDirectory: true)
            .appendingPathComponent(HostConstants.defaultDeviceFolder, isDirectory: true)
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return DeviceProfile(
            id: HostConstants.defaultDeviceID, folderURL: folder,
            profileURL: folder.appendingPathComponent(HostConstants.profileFileName),
            name: HostConstants.defaultDeviceName,
            screenWidth: HostConstants.defaultScreenWidth, screenHeight: HostConstants.defaultScreenHeight,
            mounts: [Mount(cePath: HostConstants.defaultMountPath, source: .ask)], autorun: nil, rotation: .none,
            document: Data("{}".utf8), script: nil
        )
    }

    var isDefaultDevice: Bool { id == HostConstants.defaultDeviceID }

    /// The profile's mounts and the ones the user added.
    var allMounts: [Mount] {
        mounts + ExtraMounts.list(for: self)
            .filter { ce in !mounts.contains { $0.cePath.caseInsensitiveCompare(ce) == .orderedSame } }
            .map { Mount(cePath: $0, source: .ask) }
    }

    /// What is mounted at each mount point: the folder or archive the user picked for it, else the profile's
    /// (when it exists here). `missing`: mount points left empty (they are left out of the device; nothing waits
    /// for them).
    func resolveMounts() -> (mounts: [Mount], missing: [String]) {
        var out: [Mount] = []
        var missing: [String] = []
        for m in allMounts {
            if let url = MountChoices.url(for: self, cePath: m.cePath) {
                out.append(Mount(cePath: m.cePath, source: .local(url)))
            } else if m.source != .ask && m.missingPath == nil {
                out.append(m)
            } else {
                missing.append(m.cePath)
            }
        }
        return (out, missing)
    }

    /// Host folders for the mounts: archives are extracted (and downloaded) first. Blocks: call it off the main thread.
    static func prepare(_ mounts: [Mount], progress: @escaping ArchiveStore.Progress) throws -> [WinceEmulator.Mount] {
        try mounts.map { m in
            switch m.source {
            case let .folder(url):
                return .init(cePath: m.cePath, url: url)
            case let .archive(url):
                return .init(cePath: m.cePath, url: try ArchiveStore.folder(for: url, progress: progress))
            case let .remote(url):
                let file = try ArchiveStore.download(url, progress: progress)
                return .init(cePath: m.cePath, url: try ArchiveStore.folder(for: file, progress: progress))
            case .ask:
                throw Invalid("mount \(m.cePath) has no folder")
            }
        }
    }

    /// Whether preparing the mounts has work to do (archives to extract or download).
    static func needsPreparing(_ mounts: [Mount]) -> Bool {
        mounts.contains { if case .folder = $0.source { return false } else { return true } }
    }

    /// Normalizes a CE mount path the user typed ("SDMMC", "\\SDMMC\\"): nil if it cannot be one.
    static func normalizeCePath(_ text: String) -> String? {
        var ce = text.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: "/", with: "\\")
        if !ce.hasPrefix("\\") { ce = "\\" + ce }
        while ce.count > 1 && ce.hasSuffix("\\") { ce.removeLast() }
        return ce.count >= 2 ? ce : nil
    }

    /// Every .exe in the given mounts (CE paths), for choosing a program.
    static func findExecutables(in mounts: [WinceEmulator.Mount], maxDepth: Int = 5) -> [String] {
        var found: [String] = []
        for m in mounts {
            let base = m.url.standardizedFileURL
            guard let e = FileManager.default.enumerator(at: base, includingPropertiesForKeys: [.isRegularFileKey],
                                                         options: [.skipsHiddenFiles, .skipsPackageDescendants])
            else { continue }
            for case let u as URL in e {
                if e.level > maxDepth { e.skipDescendants(); continue }
                guard u.pathExtension.lowercased() == "exe" else { continue }
                let rel = u.standardizedFileURL.path.dropFirst(base.path.count).split(separator: "/")
                found.append(([m.cePath] + rel.map(String.init)).joined(separator: "\\"))
            }
        }
        return found.sorted { $0.localizedStandardCompare($1) == .orderedAscending }
    }
}
