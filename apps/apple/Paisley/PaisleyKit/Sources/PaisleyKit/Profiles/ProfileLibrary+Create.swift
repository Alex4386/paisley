import Foundation

/// New devices made in the library (UTM's "create a new virtual machine"): a program's folder becomes a saved profile
/// that mounts it at \Storage Card and starts one of its programs.
extension ProfileLibrary {
    struct CreateError: LocalizedError {
        let errorDescription: String?
    }

    /// Saves a profile named `name` (made unique) for `folder`, which stays where it is: the profile's mount point
    /// asks for a folder, and the choice is remembered as a bookmark (MountChoices), so nothing is copied or written
    /// into the folder by this. `hardware`: the device's model string, GPS ports, registry, host DLLs and patches.
    @discardableResult
    func createDevice(name: String, folder: URL, program: String?, width: Int, height: Int,
                      hardware: DeviceSettings = DeviceSettings()) throws -> DeviceProfile {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        let unique = uniqueName(trimmed.isEmpty ? folder.lastPathComponent : trimmed)
        var doc: [String: Any] = [
            "name": unique, "screenWidth": width, "screenHeight": height,
            "mounts": [["cePath": HostConstants.defaultMountPath]],
        ]
        if let program, !program.isEmpty { doc["autorun"] = ["exe": program, "args": ""] }
        hardware.writeHardware(into: &doc)
        let data = try JSONSerialization.data(withJSONObject: doc, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes])
        let saved = try save(name: unique, document: data)
        // Settings saved for a deleted device of the same name would hide this one's.
        DeviceSettings.forget(for: saved)
        guard MountChoices.set(folder, for: saved, cePath: HostConstants.defaultMountPath) else {
            delete(saved)
            throw CreateError(errorDescription: "Paisley could not keep access to \(folder.lastPathComponent).")
        }
        return saved
    }

    /// Changes a saved device (UTM's "Edit"): its name, screen, program and hardware (model string, GPS ports,
    /// registry, host DLLs, patches), and the folder at \Storage Card when `folder` is not nil. The rest of its
    /// profile stays.
    @discardableResult
    func editDevice(_ profile: DeviceProfile, name: String, folder: URL?, program: String?, width: Int, height: Int,
                    hardware: DeviceSettings) throws -> DeviceProfile {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        let mountPath = HostConstants.defaultMountPath
        try update(profile) { obj in
            if !trimmed.isEmpty { obj["name"] = trimmed }
            obj["screenWidth"] = width
            obj["screenHeight"] = height
            if let program, !program.isEmpty {
                obj["autorun"] = ["exe": program, "args": program == profile.autorun?.exe ? profile.autorun?.args ?? "" : ""]
            } else {
                obj["autorun"] = nil
            }
            // A new folder replaces what \Storage Card had with a picked folder (remembered below).
            if folder != nil {
                let others = profile.mounts.filter { $0.cePath.caseInsensitiveCompare(mountPath) != .orderedSame }
                obj["mounts"] = others.map(\.entry) + [["cePath": mountPath]]
            }
            hardware.writeHardware(into: &obj, base: DeviceSettings.fromProfile(profile))
        }
        guard let edited = profiles.first(where: { $0.folderURL.standardizedFileURL == profile.folderURL.standardizedFileURL }) else {
            throw CreateError(errorDescription: "\(profile.name) could not be read back after the change.")
        }
        // Settings changed while running would hide what was chosen here: they take the screen and hardware too.
        var settings = DeviceSettings.load(for: edited)
        let before = settings
        settings.screenWidth = nil
        settings.screenHeight = nil
        settings.takeHardware(from: hardware)
        if settings != before { settings.save(for: edited) }
        if let folder, !MountChoices.set(folder, for: edited, cePath: mountPath) {
            throw CreateError(errorDescription: "Paisley could not keep access to \(folder.lastPathComponent).")
        }
        return edited
    }

    /// Edits the default device, which has no profile to write: its screen and hardware go to its settings, its folder
    /// at \Storage Card to the picked folders, and its program to the one selected first when it starts.
    func editDefaultDevice(_ profile: DeviceProfile, folder: URL?, program: String?, width: Int, height: Int,
                           hardware: DeviceSettings) throws {
        var settings = DeviceSettings.load(for: profile)
        settings.takeHardware(from: hardware)
        let isDefaultSize = width == profile.screenWidth && height == profile.screenHeight
        settings.screenWidth = isDefaultSize ? nil : width
        settings.screenHeight = isDefaultSize ? nil : height
        settings.save(for: profile)
        if let folder, !MountChoices.set(folder, for: profile, cePath: HostConstants.defaultMountPath) {
            throw CreateError(errorDescription: "Paisley could not keep access to \(folder.lastPathComponent).")
        }
        StartupChoices.set(program.flatMap { $0.isEmpty ? nil : DeviceProfile.Autorun(exe: $0, args: "") }, for: profile)
        objectWillChange.send()
    }

    /// The folder a device has at \Storage Card: the one picked for it, or the one its profile names.
    static func storageFolder(of profile: DeviceProfile) -> URL? {
        let mountPath = HostConstants.defaultMountPath
        if let chosen = MountChoices.url(for: profile, cePath: mountPath) { return chosen }
        guard let m = profile.allMounts.first(where: { $0.cePath.caseInsensitiveCompare(mountPath) == .orderedSame }) else { return nil }
        if case let .folder(u) = m.source { return u }
        return nil
    }

    /// `name`, or "name 2", "name 3"… if a saved profile has it.
    func uniqueName(_ name: String) -> String {
        let taken = Set(profiles.map { $0.name.lowercased() })
        guard taken.contains(name.lowercased()) else { return name }
        var n = 2
        while taken.contains("\(name) \(n)".lowercased()) { n += 1 }
        return "\(name) \(n)"
    }

    /// The programs of a folder, as CE paths once it is mounted at \Storage Card. Blocks while it walks the folder.
    static func programs(in folder: URL) -> [String] {
        let scoped = folder.startAccessingSecurityScopedResource()
        defer { if scoped { folder.stopAccessingSecurityScopedResource() } }
        return DeviceProfile.findExecutables(in: [WinceEmulator.Mount(cePath: HostConstants.defaultMountPath, url: folder)])
    }
}
