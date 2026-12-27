import WinceFFI
import XCTest
@testable import PaisleyKit

/// Runs a real device program with a profile, as the app does (JavaScriptCore host DLLs included). Needs files that
/// are not in the repository, so it runs only when PAISLEY_DEVICE_TEST names a JSON file:
///     {"folder": "/path/to/card", "exe": "\\Storage Card\\App.exe", "profile": {...}, "seconds": 30,
///      "frame": "/path/to/last.png", "forbid": ["text that must not be logged"]}
/// The folder is mounted at \Storage Card as it is: give a copy.
final class DeviceProgramTests: XCTestCase {
    func testDeviceProgram() throws {
        guard let path = ProcessInfo.processInfo.environment["PAISLEY_DEVICE_TEST"] else {
            throw XCTSkip("PAISLEY_DEVICE_TEST is not set")
        }
        let spec = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: URL(fileURLWithPath: path))) as? [String: Any])
        let folder = URL(fileURLWithPath: try XCTUnwrap(spec["folder"] as? String))
        let exe = try XCTUnwrap(spec["exe"] as? String)
        let profile = spec["profile"] as? [String: Any] ?? [:]
        let seconds = (spec["seconds"] as? NSNumber)?.doubleValue ?? 30

        let temp = FileManager.default.temporaryDirectory.appendingPathComponent("paisley-device-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: temp, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: temp) }
        let logs = LogBuffer()
        let host = EmulatorHost(store: KeyValueStore(url: temp.appendingPathComponent("storage.json")), logs: logs)
        var lastFrame: CGImage?
        host.onFrame = { lastFrame = $0 }
        let emu = WinceEmulator(host: host)
        var finished = false
        var failure: String?
        emu.onFinished = {
            failure = $0
            finished = true
        }
        emu.start(.init(config: profile, script: nil, mounts: [.init(cePath: HostConstants.defaultMountPath, url: folder)], exe: exe, args: ""))
        // Let it run, then stop it (a program that ends by itself finishes earlier). onFinished comes on the main
        // thread: run its run loop meanwhile.
        let runUntil = { (deadline: Date) in
            while !finished && Date() < deadline { RunLoop.main.run(until: Date().addingTimeInterval(0.1)) }
        }
        runUntil(Date().addingTimeInterval(seconds))
        emu.stop()
        runUntil(Date().addingTimeInterval(10))
        XCTAssertTrue(finished, "the emulator thread did not stop")

        let lines = logs.snapshot()
        for l in lines where l.level >= Int32(WCE_LOG_WARN) || l.source == "hostdll" {
            print("[\(l.levelName)] \(l.source): \(l.text)")
        }
        print("finished: \(failure ?? "no failure")")
        if let out = spec["frame"] as? String, let frame = lastFrame {
            let dest = CGImageDestinationCreateWithURL(URL(fileURLWithPath: out) as CFURL, "public.png" as CFString, 1, nil)
            if let dest {
                CGImageDestinationAddImage(dest, frame, nil)
                CGImageDestinationFinalize(dest)
            }
        }
        for text in spec["forbid"] as? [String] ?? [] {
            XCTAssertFalse(lines.contains { $0.text.contains(text) }, "logged: \(text)")
        }
    }
}
