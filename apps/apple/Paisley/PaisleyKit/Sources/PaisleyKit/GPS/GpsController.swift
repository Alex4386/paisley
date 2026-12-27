import Combine
import Foundation

/// A device's GPS (the browser shell's gps/controller.ts): takes the position from the chosen source and hands this
/// second's fix to `sink` once a second. The simulator and a remote link run without a program too, so a route or a
/// phone can be set up first; this Mac's or iPhone's own location is used only while a program runs. Main thread.
final class GpsController: ObservableObject {
    @Published private(set) var mode = DeviceSettings.GpsMode.off
    /// The fix of this second, nil = none.
    @Published private(set) var fix: GpsFix?
    /// Fixes the emulator took so far.
    @Published private(set) var sent = 0
    @Published private(set) var simulator: GpsSimulator
    let remote = RemoteGpsLink()

    /// Takes this second's report (nil = no fix) at a time in ms; returns whether a program got it.
    var sink: ((GpsFix?, Double) -> Bool)?

    private let location = LocationFeed()
    private var timer: Timer?
    private var programRuns = false
    private var remoteFix: GpsFix?
    private var remoteFixAt = 0.0
    private var remoteChanges: AnyCancellable?

    init(position: LatLon) {
        simulator = GpsSimulator(position: position)
        location.onFix = { [weak self] fix, time in self?.report(fix, time) }
        remote.onFix = { [weak self] f in
            self?.remoteFix = f
            self?.remoteFixAt = Self.now
        }
        // Views watch the controller only.
        remoteChanges = remote.objectWillChange.sink { [weak self] in self?.objectWillChange.send() }
    }

    deinit {
        timer?.invalidate()
        location.stop()
    }

    private static var now: Double { Date().timeIntervalSince1970 * 1000 }

    /// Chooses the source.
    func setMode(_ m: DeviceSettings.GpsMode) {
        guard m != mode else { return }
        if mode == .remote { remote.stop() }
        mode = m
        remoteFix = nil
        fix = nil
        update()
    }

    /// A program started or ended.
    func setProgramRuns(_ on: Bool) {
        guard on != programRuns else { return }
        programRuns = on
        if on { sent = 0 }
        update()
    }

    /// Starts and stops the sources for the mode.
    private func update() {
        if mode == .device && programRuns { location.start() } else {
            location.stop()
            if mode == .device { fix = nil }
        }
        let ticking = mode == .simulator || mode == .remote
        if !ticking {
            timer?.invalidate()
            timer = nil
        } else if timer == nil {
            let t = Timer(timeInterval: HostConstants.gpsIntervalSeconds, repeats: true) { [weak self] _ in self?.tick() }
            RunLoop.main.add(t, forMode: .common)
            timer = t
        }
        if ticking { tick() }
    }

    private func tick() {
        let now = Self.now
        switch mode {
        case .simulator:
            report(simulator.fix(now: now), now)
        case .remote:
            // A receiver keeps reporting its last position with the current time, until it is stale.
            var f = now - remoteFixAt < HostConstants.remoteFixStaleMs ? remoteFix : nil
            f?.time = now
            report(f, now)
        case .off, .device:
            break
        }
    }

    private func report(_ f: GpsFix?, _ time: Double) {
        fix = f
        if sink?(f, time) == true { sent += 1 }
    }

    /// Changes the simulator; the panel and the device see it at once.
    func simulate(_ change: (inout GpsSimulator, _ now: Double) -> Void) {
        change(&simulator, Self.now)
        if mode == .simulator { tick() }
    }

    /// One or two words on the state ("GPS sim"), and how good it is.
    var badge: (text: String, level: Level) {
        switch mode {
        case .off: return ("GPS off", .off)
        case .device where !programRuns: return ("GPS ready", .off)
        case .device where location.denied: return ("GPS denied", .error)
        case .remote where fix == nil && remote.state == .failed: return ("GPS error", .error)
        default: break
        }
        guard fix != nil else { return ("GPS searching", .searching) }
        return (mode == .simulator ? "GPS sim" : mode == .remote ? "GPS remote" : "GPS fix", .good)
    }

    enum Level { case off, searching, good, error }

    /// Why this device's location cannot be used.
    var locationDenied: Bool { mode == .device && location.denied }
}
