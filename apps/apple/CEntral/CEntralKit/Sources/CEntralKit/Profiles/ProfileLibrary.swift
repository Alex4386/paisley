import Foundation
import SwiftUI
import UniformTypeIdentifiers

/// Saved device profiles (the browser shell's profile library): every folder in the library with wince-profile.json (or
/// .js) at its root. On iOS the library is Documents, visible in the Files app (device folders can be copied in there
/// directly); on macOS it is Application Support/CEntral/Profiles. Main thread.
final class ProfileLibrary: ObservableObject {
    static let shared = ProfileLibrary()

    struct Broken: Identifiable {
        var id: String { folder.path }
        let folder: URL
        let reason: String
    }

    @Published private(set) var profiles: [DeviceProfile] = []
    @Published private(set) var broken: [Broken] = []
    /// Folders in the library without a profile (e.g. a program's package copied in with the Files app). They open on
    /// the default device, mounted where they are.
    @Published private(set) var plainFolders: [URL] = []
    @Published private(set) var importing: String?
    @Published var importError: String?

    /// Set only by tests.
    static var root: URL = {
        #if os(iOS)
        return FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
        #else
        let url = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("CEntral/\(HostConstants.profileLibraryFolder)", isDirectory: true)
        try? FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        return url
        #endif
    }()

    init() { reload() }

    /// Rescans the library.
    func reload() {
        let fm = FileManager.default
        let items = (try? fm.contentsOfDirectory(at: Self.root, includingPropertiesForKeys: [.isDirectoryKey],
                                                 options: [.skipsHiddenFiles])) ?? []
        var ok: [DeviceProfile] = []
        var bad: [Broken] = []
        var plain: [URL] = []
        for url in items where (try? url.resourceValues(forKeys: [.isDirectoryKey]))?.isDirectory == true {
            guard DeviceProfile.profileFile(in: url) != nil else {
                if url.lastPathComponent != HostConstants.documentsInboxFolder { plain.append(url) }
                continue
            }
            do {
                ok.append(try DeviceProfile.load(from: url))
            } catch {
                bad.append(Broken(folder: url, reason: error.localizedDescription))
            }
        }
        profiles = ok.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
        broken = bad
        plainFolders = plain.sorted { $0.lastPathComponent.localizedStandardCompare($1.lastPathComponent) == .orderedAscending }
    }

    /// Copies a picked device folder into Documents, or extracts a device archive there (in the background), and
    /// rescans.
    func importFolder(_ source: URL) {
        let scoped = source.startAccessingSecurityScopedResource()
        if ArchiveStore.isArchive(source) {
            importArchive(source, scoped: scoped)
            return
        }
        guard DeviceProfile.profileFile(in: source) != nil else {
            if scoped { source.stopAccessingSecurityScopedResource() }
            importError = "\(source.lastPathComponent) has no \(HostConstants.profileFileName) at its root."
            return
        }
        let dest = uniqueDestination(for: source.lastPathComponent)
        importing = source.lastPathComponent
        DispatchQueue.global(qos: .userInitiated).async {
            var failure: String?
            do {
                try FileManager.default.copyItem(at: source, to: dest)
            } catch {
                failure = error.localizedDescription
            }
            if scoped { source.stopAccessingSecurityScopedResource() }
            DispatchQueue.main.async {
                self.importing = nil
                self.importError = failure.map { "Import failed: \($0)" }
                self.reload()
            }
        }
    }

    private func importArchive(_ source: URL, scoped: Bool) {
        let dest = uniqueDestination(for: ArchiveStore.baseName(source))
        importing = source.lastPathComponent
        DispatchQueue.global(qos: .userInitiated).async {
            var failure: String?
            do {
                try ArchiveStore.extract(source, into: dest) { _ in }
                if DeviceProfile.profileFile(in: dest) == nil {
                    try? FileManager.default.removeItem(at: dest)
                    failure = "\(source.lastPathComponent) has no \(HostConstants.profileFileName) at its root."
                }
            } catch {
                failure = error.localizedDescription
            }
            if scoped { source.stopAccessingSecurityScopedResource() }
            DispatchQueue.main.async {
                self.importing = nil
                self.importError = failure
                self.reload()
            }
        }
    }

    /// Deletes an imported device folder.
    func delete(_ profile: DeviceProfile) {
        let folder = profile.folderURL.standardizedFileURL
        guard folder.deletingLastPathComponent().path == Self.root.standardizedFileURL.path else { return }
        try? FileManager.default.removeItem(at: folder)
        DeviceScreenshots.shared.remove(for: profile)
        MountChoices.forgetAll(for: profile)
        DeviceSettings.forget(for: profile)
        reload()
    }

    /// Saves a profile document under `name`, replacing the saved profile with that name (as the browser does).
    @discardableResult
    func save(name: String, document: Data, script: Bool = false) throws -> DeviceProfile {
        let same = profiles.first { $0.name.caseInsensitiveCompare(name) == .orderedSame }
        let folder = same?.folderURL ?? uniqueDestination(for: Self.folderName(name))
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try write(document, to: folder, script: script)
        // What was changed on the profile this one replaces does not apply to it.
        if let same { DeviceSettings.forget(for: same) }
        reload()
        let saved = try DeviceProfile.load(from: folder)
        for m in saved.mounts {
            guard let chosen = MountChoices.url(for: saved, cePath: m.cePath) else { continue }
            switch m.source {
            case let .folder(u), let .archive(u): if u.standardizedFileURL.path != chosen.standardizedFileURL.path { MountChoices.set(nil, for: saved, cePath: m.cePath) }
            case .remote: MountChoices.set(nil, for: saved, cePath: m.cePath)
            case .ask: break
            }
        }
        return saved
    }

    /// Writes a profile document into a device folder in place of the one it has.
    private func write(_ document: Data, to folder: URL, script: Bool) throws {
        let name = script ? HostConstants.profileScriptFileNames[0] : HostConstants.profileFileName
        try document.write(to: folder.appendingPathComponent(name), options: .atomic)
        for old in [HostConstants.profileFileName] + HostConstants.profileScriptFileNames where old != name {
            try? FileManager.default.removeItem(at: folder.appendingPathComponent(old))
        }
    }

    /// Imports a profile from text: JSON, or a profile script (an ES module whose default export is the profile).
    /// It is checked by loading it first; a profile without a name is called `fallbackName`.
    @discardableResult
    func importText(_ text: String, fallbackName: String = HostConstants.importedProfileName) throws -> DeviceProfile {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        let isJSON = (try? JSONSerialization.jsonObject(with: Data(trimmed.utf8))) is [String: Any]
        let probe = FileManager.default.temporaryDirectory.appendingPathComponent("central-import-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: probe, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: probe) }
        try write(Data(trimmed.utf8), to: probe, script: !isJSON)
        let parsed = try DeviceProfile.load(from: probe)
        guard parsed.name == probe.lastPathComponent else { return try save(name: parsed.name, document: Data(trimmed.utf8), script: !isJSON) }
        return try save(name: fallbackName, document: try Self.document(of: parsed) { $0["name"] = fallbackName })
    }

    /// Imports a profile file. What it names relative to its own folder (mounts, DLL files) is kept: folders by their
    /// full path, DLLs by their contents.
    @discardableResult
    func importFile(_ file: URL) throws -> DeviceProfile {
        let p = try DeviceProfile.load(from: file)
        var name = p.name
        let document = try Self.document(of: p) { obj in
            // A profile without a name is called after its file, or its folder when the file has the standard name.
            let standard = ([HostConstants.profileFileName] + HostConstants.profileScriptFileNames).contains(file.lastPathComponent.lowercased())
            if obj["name"] as? String == nil, !standard { name = ProfileLink.name(ofFile: file.lastPathComponent) ?? name }
            obj["name"] = name
            if let dlls = try? p.emulatorConfig()["hostDlls"], obj["hostDlls"] != nil { obj["hostDlls"] = dlls }
            guard obj["mounts"] != nil else { return }
            obj["mounts"] = p.mounts.map(\.entry)
        }
        return try save(name: name, document: document)
    }

    /// A profile's document, changed: its file as a JSON object, with a profile script's source under "script" (as the
    /// browser saves a script).
    private static func document(of p: DeviceProfile, _ change: (inout [String: Any]) -> Void) throws -> Data {
        var obj: [String: Any]
        if HostConstants.profileScriptExtensions.contains(p.profileURL.pathExtension.lowercased()), let source = p.script {
            obj = try ProfileScript.plainProfile(source)
            obj["script"] = source
        } else {
            obj = (try JSONSerialization.jsonObject(with: Data(contentsOf: p.profileURL))) as? [String: Any] ?? [:]
        }
        change(&obj)
        return try JSONSerialization.data(withJSONObject: obj, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes])
    }

    /// Changes a saved profile's document. Its folder stays, as the device's registry and settings belong to it.
    func update(_ profile: DeviceProfile, _ change: (inout [String: Any]) -> Void) throws {
        guard contains(profile) else { return }
        try write(Self.document(of: profile, change), to: profile.folderURL, script: false)
        reload()
    }

    /// Renames a saved profile.
    func rename(_ profile: DeviceProfile, to name: String) throws {
        let trimmed = name.trimmingCharacters(in: .whitespaces)
        guard !trimmed.isEmpty else { return }
        try update(profile) { $0["name"] = trimmed }
    }

    /// Replaces a saved profile's mounts.
    func setMounts(_ mounts: [DeviceProfile.Mount], of profile: DeviceProfile) throws {
        try update(profile) { $0["mounts"] = mounts.map(\.entry) }
    }

    /// The document Export writes for a saved profile.
    func exportDocument(of profile: DeviceProfile) throws -> Data { try Self.document(of: profile) { $0["name"] = profile.name } }

    /// "<name>.wince-profile.json".
    static func exportFileName(_ name: String) -> String { "\(folderName(name))\(HostConstants.profileNameSuffix).json" }

    /// The identity of the device in a folder: its path, or for a saved profile its folder's name (on iOS the
    /// library's path changes between installs).
    static func id(_ folder: URL) -> String {
        let f = folder.standardizedFileURL
        return f.deletingLastPathComponent().path == root.standardizedFileURL.path ? "library/\(f.lastPathComponent)" : f.path
    }

    /// Whether a profile is one of the library's.
    func contains(_ profile: DeviceProfile) -> Bool {
        profile.folderURL.standardizedFileURL.deletingLastPathComponent().path == Self.root.standardizedFileURL.path
    }

    /// A folder name for a profile name (no path separators).
    static func folderName(_ name: String) -> String {
        let cleaned = name.replacingOccurrences(of: "/", with: "-").replacingOccurrences(of: ":", with: "-")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        return cleaned.isEmpty ? HostConstants.importedProfileName : cleaned
    }

    private func uniqueDestination(for name: String) -> URL {
        var url = Self.root.appendingPathComponent(name, isDirectory: true)
        var n = 2
        while FileManager.default.fileExists(atPath: url.path) {
            url = Self.root.appendingPathComponent("\(name) \(n)", isDirectory: true)
            n += 1
        }
        return url
    }
}

/// A profile document for the system's file exporter (Export Current…, Export).
struct ProfileDocument: FileDocument {
    static var readableContentTypes: [UTType] { [.json] }
    let data: Data

    init(data: Data) { self.data = data }

    init(configuration: ReadConfiguration) throws {
        data = configuration.file.regularFileContents ?? Data()
    }

    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper {
        FileWrapper(regularFileWithContents: data)
    }
}
