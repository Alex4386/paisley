import Foundation
import os
import WinceFFI

/// Emulator log lines (thread-safe ring) for the log viewer. Warnings and errors also go to the unified log.
final class LogBuffer {
    struct Line: Identifiable {
        let id: Int
        let time: Date
        let level: Int32
        let source: String
        let text: String

        var levelName: String {
            switch level {
            case Int32(WCE_LOG_DEBUG): return "debug"
            case Int32(WCE_LOG_INFO): return "info"
            case Int32(WCE_LOG_WARN): return "warn"
            default: return "error"
            }
        }
    }

    private let lock = NSLock()
    private var lines: [Line] = []
    private var nextId = 0
    private let logger = Logger(subsystem: "io.github.alex4386.CEntral", category: "emulator")

    func append(level: Int32, source: String, text: String) {
        if level >= Int32(WCE_LOG_WARN) {
            logger.log(level: level >= Int32(WCE_LOG_ERROR) ? .error : .default, "\(source, privacy: .public): \(text, privacy: .public)")
        }
        lock.lock()
        lines.append(Line(id: nextId, time: Date(), level: level, source: source, text: text))
        nextId += 1
        if lines.count > HostConstants.maxLogLines { lines.removeFirst(lines.count - HostConstants.maxLogLines) }
        lock.unlock()
    }

    func snapshot() -> [Line] {
        lock.lock()
        defer { lock.unlock() }
        return lines
    }

    func clear() {
        lock.lock()
        lines.removeAll()
        lock.unlock()
    }
}
