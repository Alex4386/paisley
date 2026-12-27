import Foundation
import WinceFFI

/// One emulated CE process on its own thread. The emulator is single-threaded (wince.h): only that thread calls
/// wce_emu_*; input and GPS fixes are queued here and delivered between steps.
final class WinceEmulator {
    enum Input {
        case pointer(action: Int32, x: Int32, y: Int32)
        case key(down: Bool, vk: UInt32, char: UInt32)
        /// This second's GPS position (nil = no fix) at `time` (ms since the Unix epoch).
        case gps(GpsFix?, time: Double)
        /// Mounts a host folder while the program runs; `done` gets whether it worked (emulator thread).
        case mount(Mount, done: (Bool) -> Void)
        /// Lists a guest directory (wce_emu_list); nil if it does not exist (emulator thread).
        case list(String, done: ([DirEntry]?) -> Void)
    }

    /// One entry of a guest directory listing.
    struct DirEntry: Hashable {
        var name: String
        var isDir: Bool
        var size: Double
        /// ms since the Unix epoch, 0 if unknown.
        var mtime: Double
    }

    struct Mount {
        var cePath: String
        var url: URL
    }

    /// Everything a launch needs.
    struct Launch {
        /// The emulator config (DeviceProfile.emulatorConfig()); its hostDlls are compiled on the emulator thread.
        var config: [String: Any]
        /// Profile script source, for host DLL functions.
        var script: String?
        var mounts: [Mount]
        var exe: String
        var args: String
    }

    /// Why the run loop ended (main thread).
    var onFinished: ((_ failure: String?) -> Void)?

    private let host: EmulatorHost
    private let cond = NSCondition()
    private var queue: [Input] = []
    private var cancelled = false
    private var thread: Thread?

    init(host: EmulatorHost) {
        self.host = host
    }

    func start(_ launch: Launch) {
        let t = Thread { [self] in
            let failure = run(launch)
            DispatchQueue.main.async { self.onFinished?(failure) }
        }
        t.name = "CEntral emulator"
        t.stackSize = HostConstants.emulatorStackBytes
        t.qualityOfService = .userInteractive
        thread = t
        t.start()
    }

    func send(_ input: Input) {
        cond.lock()
        queue.append(input)
        cond.signal()
        cond.unlock()
    }

    /// Terminates the process; onFinished follows once the thread is done.
    func stop() {
        cond.lock()
        cancelled = true
        cond.signal()
        cond.unlock()
    }

    private func apply(_ emu: OpaquePointer, _ input: Input) {
        switch input {
        case let .pointer(action, x, y):
            wce_emu_pointer(emu, action, x, y)
        case let .key(down, vk, ch):
            wce_emu_key(emu, down ? 1 : 0, vk, ch)
        case let .gps(fix, time):
            guard let f = fix else {
                wce_emu_set_gps_fix(emu, 0, time, .nan, .nan, .nan, .nan, .nan, .nan, HostConstants.gpsUnknownSatellites)
                return
            }
            wce_emu_set_gps_fix(emu, 1, f.time, f.lat, f.lon, f.alt ?? .nan, f.speed ?? .nan, f.heading ?? .nan,
                                f.accuracy ?? .nan, f.satellites.map { Int32(clamping: $0) } ?? HostConstants.gpsUnknownSatellites)
        case let .mount(m, done):
            done(wce_emu_mount(emu, m.cePath, host.fs.addRoot(m.url)) == 1)
        case let .list(path, done):
            done(Self.list(emu, path))
        }
    }

    /// wce_emu_list as entries.
    private static func list(_ emu: OpaquePointer, _ path: String) -> [DirEntry]? {
        let needed = Int(wce_emu_list(emu, path, nil, 0))
        guard needed >= 0 else { return nil }
        var buf = [CChar](repeating: 0, count: needed + 1)
        guard wce_emu_list(emu, path, &buf, buf.count) == needed else { return nil }
        let data = Data(buf.prefix(needed).map { UInt8(bitPattern: $0) })
        guard let items = (try? JSONSerialization.jsonObject(with: data)) as? [[String: Any]] else { return nil }
        return items.map {
            DirEntry(name: $0["name"] as? String ?? "", isDir: $0["isDir"] as? Bool ?? false,
                     size: ($0["size"] as? NSNumber)?.doubleValue ?? 0, mtime: ($0["mtime"] as? NSNumber)?.doubleValue ?? 0)
        }
    }

    /// The config as wce_emu_new takes it, with the host DLLs compiled (on this thread) into `host.hostDlls`.
    private func prepareConfig(_ launch: Launch) -> String? {
        var config = launch.config
        let specs = config["hostDlls"] as? [[String: Any]] ?? []
        if !specs.isEmpty || launch.script != nil {
            let runtime = HostDllRuntime(specs: specs, script: launch.script) { [host] level, text in
                host.log(level: level, source: "hostdll", message: text)
            }
            host.hostDlls = runtime
            config["hostDlls"] = runtime.emulatorConfig
        }
        guard let data = try? JSONSerialization.data(withJSONObject: config) else { return nil }
        return String(data: data, encoding: .utf8)
    }

    /// The run loop. Returns nil when the process ended or was stopped, else why it could not start.
    private func run(_ launch: Launch) -> String? {
        defer { host.hostDlls = nil }
        guard let configJSON = prepareConfig(launch) else { return "The device profile is not plain data." }
        var platform = makePlatform(for: host)
        // `host` is retained by `self` for as long as this thread runs.
        guard let emu = wce_emu_new(&platform, configJSON) else {
            return "The device profile was rejected by the emulator. See the log for the reason."
        }
        defer {
            wce_emu_free(emu)
            host.fs.closeAll()
            host.store.save()
            host.audio.stop(id: nil)
            host.audio.streams.closeAll()
        }
        for m in launch.mounts {
            let id = host.fs.addRoot(m.url)
            if wce_emu_mount(emu, m.cePath, id) == 0 {
                return "Cannot mount \(m.url.path) at \(m.cePath)."
            }
        }
        if wce_emu_run(emu, launch.exe, launch.args) == 0 {
            return "Cannot start \(launch.exe). See the log for the reason."
        }
        var meter = StatsMeter(at: host.nowMs(), insns: wce_emu_insn_count(emu), apiCalls: wce_emu_api_calls(emu))
        while true {
            if let stats = meter.report(at: host.nowMs(), insns: wce_emu_insn_count(emu), apiCalls: wce_emu_api_calls(emu),
                                        frames: &host.presentedFrames) {
                host.post(stats)
            }
            cond.lock()
            let inputs = queue
            queue.removeAll()
            let stop = cancelled
            cond.unlock()
            if stop {
                wce_emu_stop(emu)
                return nil
            }
            for i in inputs { apply(emu, i) }
            let r = wce_emu_step(emu, HostConstants.stepBudgetMs)
            if r == WCE_STEP_EXITED || r == WCE_INVALID { return nil }
            if r == WCE_STEP_IDLE {
                let wait = min(max(wce_emu_next_wake(emu) - host.nowMs(), 0), HostConstants.maxIdleSleepMs)
                guard wait > 0 else { continue }
                cond.lock()
                if queue.isEmpty && !cancelled {
                    cond.wait(until: Date(timeIntervalSinceNow: wait / 1000))
                }
                cond.unlock()
            }
        }
    }
}

/// Statistics of a running process, reported once per HostConstants.statsIntervalMs as the {"type":"stats"} event
/// (the emulator only counts; rates are the host's, as in the browser shell).
struct StatsMeter {
    private var since: Double
    private var insns: Double
    private var apiCalls: Double

    init(at now: Double, insns: Double, apiCalls: Double) {
        since = now
        self.insns = insns
        self.apiCalls = apiCalls
    }

    /// The event once an interval has passed (and resets `frames`, the frames presented in it), else nil.
    mutating func report(at now: Double, insns: Double, apiCalls: Double, frames: inout Int) -> [String: Any]? {
        let elapsed = now - since
        guard elapsed >= HostConstants.statsIntervalMs else { return nil }
        let seconds = elapsed / 1000
        let event: [String: Any] = [
            "type": "stats",
            "mips": max(insns - self.insns, 0) / seconds / 1_000_000,
            "frames": Int((Double(frames) / seconds).rounded()),
            "apiCalls": Int((max(apiCalls - self.apiCalls, 0) / seconds).rounded()),
        ]
        since = now
        self.insns = insns
        self.apiCalls = apiCalls
        frames = 0
        return event
    }
}
