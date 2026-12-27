import Foundation

/// storage_get / storage_set: the emulator's small persistent key/value store (registry hive, settings), one
/// property list per device. Thread-safe; writes are coalesced and saved shortly after the last change.
final class KeyValueStore {
    private let url: URL
    private let lock = NSLock()
    private var values: [String: Data]
    private var dirty = false
    private let queue = DispatchQueue(label: "Paisley.KeyValueStore")
    private static let saveDelay: TimeInterval = 1

    init(url: URL) {
        self.url = url
        if let data = try? Data(contentsOf: url),
           let dict = try? PropertyListSerialization.propertyList(from: data, format: nil) as? [String: Data] {
            values = dict
        } else {
            values = [:]
        }
    }

    /// Application Support/Paisley/Storage/<key>.plist
    static func forDevice(key: String) -> KeyValueStore {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("Paisley/Storage", isDirectory: true)
        try? FileManager.default.createDirectory(at: base, withIntermediateDirectories: true)
        return KeyValueStore(url: base.appendingPathComponent("\(key).plist"))
    }

    func get(_ key: String) -> Data? {
        lock.lock()
        defer { lock.unlock() }
        return values[key]
    }

    func set(_ key: String, _ value: Data) {
        lock.lock()
        values[key] = value
        let schedule = !dirty
        dirty = true
        lock.unlock()
        if schedule {
            queue.asyncAfter(deadline: .now() + Self.saveDelay) { [weak self] in self?.save() }
        }
    }

    /// Writes pending changes now.
    func save() {
        lock.lock()
        guard dirty else { lock.unlock(); return }
        dirty = false
        let snapshot = values
        lock.unlock()
        if let data = try? PropertyListSerialization.data(fromPropertyList: snapshot, format: .binary, options: 0) {
            try? data.write(to: url, options: .atomic)
        }
    }
}
