import Foundation

/// The device's current setup as a profile (the browser's Profile > Save current as… / Export current…).
extension EmulatorSession {
    /// The profile's config with this device's settings, its mounts as they are chosen now (absolute host paths, so
    /// the profile works from anywhere), the program to start, its rotation and profile script.
    func currentProfileDocument(name: String, autorun: DeviceProfile.Autorun?) -> Data {
        var obj = (try? profile.emulatorConfig()) ?? [:]
        obj["screenWidth"] = profile.screenWidth
        obj["screenHeight"] = profile.screenHeight
        settings.apply(to: &obj)
        obj["name"] = name
        obj["mounts"] = currentMounts.map(\.entry)
        if let autorun { obj["autorun"] = ["exe": autorun.exe, "args": autorun.args] } else { obj.removeValue(forKey: "autorun") }
        if rotation != .none { obj["rotation"] = rotation.rawValue }
        if let script = profile.script { obj["script"] = script }
        return (try? JSONSerialization.data(withJSONObject: obj, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes])) ?? Data()
    }

    /// The mount points with the folders and archives chosen for them.
    var currentMounts: [DeviceProfile.Mount] {
        profile.allMounts.map { m in
            guard let chosen = MountChoices.url(for: profile, cePath: m.cePath) else { return m }
            return .init(cePath: m.cePath, source: .local(chosen))
        }
    }

    /// The program a profile of this device would start: the profile's, else the one running or run last.
    var suggestedAutorun: DeviceProfile.Autorun? { profile.autorun ?? StartupChoices.choice(for: profile) }
}
