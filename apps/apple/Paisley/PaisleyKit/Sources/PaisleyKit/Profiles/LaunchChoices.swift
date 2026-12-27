import Foundation

/// The program the user ran last on a device without "autorun" (selected first in the program list).
enum StartupChoices {
    private static func key(_ p: DeviceProfile) -> String { "startup.\(p.storageKey)" }

    static func choice(for p: DeviceProfile) -> DeviceProfile.Autorun? {
        guard let d = UserDefaults.standard.data(forKey: key(p)) else { return nil }
        return try? JSONDecoder().decode(DeviceProfile.Autorun.self, from: d)
    }

    static func set(_ s: DeviceProfile.Autorun?, for p: DeviceProfile) {
        if let s, let d = try? JSONEncoder().encode(s) {
            UserDefaults.standard.set(d, forKey: key(p))
        } else {
            UserDefaults.standard.removeObject(forKey: key(p))
        }
    }
}

/// Host folders or archives the user picked for profile mounts without "hostDir" or "url", kept as bookmarks (on iOS
/// they are security-scoped items from the Files app, which stay reachable only through a bookmark).
enum MountChoices {
    private static func key(_ p: DeviceProfile, _ cePath: String) -> String {
        "mount.\(p.storageKey).\(cePath.lowercased())"
    }

    /// Folders whose security scope is open for this run of the app.
    private static var opened: Set<URL> = []

    static func url(for p: DeviceProfile, cePath: String) -> URL? {
        guard let data = UserDefaults.standard.data(forKey: key(p, cePath)) else { return nil }
        var stale = false
        guard let url = try? URL(resolvingBookmarkData: data, bookmarkDataIsStale: &stale) else { return nil }
        if !opened.contains(url), url.startAccessingSecurityScopedResource() { opened.insert(url) }
        if stale, let fresh = try? url.bookmarkData() { UserDefaults.standard.set(fresh, forKey: key(p, cePath)) }
        return url
    }

    /// Remembers `url` (a folder from a file picker) for the mount; nil forgets it.
    @discardableResult
    static func set(_ url: URL?, for p: DeviceProfile, cePath: String) -> Bool {
        guard let url else {
            UserDefaults.standard.removeObject(forKey: key(p, cePath))
            return true
        }
        if !opened.contains(url), url.startAccessingSecurityScopedResource() { opened.insert(url) }
        guard let data = try? url.bookmarkData() else { return false }
        UserDefaults.standard.set(data, forKey: key(p, cePath))
        return true
    }

    /// Forgets every folder picked for the profile's mounts.
    static func forgetAll(for p: DeviceProfile) {
        for m in p.allMounts where m.source == .ask { set(nil, for: p, cePath: m.cePath) }
    }
}

/// Mount points the user added to a device (CE paths; their folders are in MountChoices).
enum ExtraMounts {
    private static func key(_ p: DeviceProfile) -> String { "extraMounts.\(p.storageKey)" }

    static func list(for p: DeviceProfile) -> [String] {
        UserDefaults.standard.stringArray(forKey: key(p)) ?? []
    }

    static func add(_ cePath: String, for p: DeviceProfile) {
        let now = list(for: p)
        guard !now.contains(where: { $0.caseInsensitiveCompare(cePath) == .orderedSame }) else { return }
        UserDefaults.standard.set(now + [cePath], forKey: key(p))
    }

    static func remove(_ cePath: String, for p: DeviceProfile) {
        UserDefaults.standard.set(list(for: p).filter { $0.caseInsensitiveCompare(cePath) != .orderedSame }, forKey: key(p))
        MountChoices.set(nil, for: p, cePath: cePath)
    }
}
