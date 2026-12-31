import CoreGraphics
import Foundation
import WinceFFI

/// Where frames go: the platform's screen view.
protocol ScreenSurface: AnyObject {
    func show(_ frame: CGImage)
    /// The screen's size, rotation or zoom changed.
    func relayout()
}

/// One device: its profile, mounts, the emulator thread of the running program, GPS, and the state the UI shows.
/// The CE emulator has no shell of its own: the device is on with no program, and each program runs as a fresh
/// process (as in the browser shell). Main thread.
final class EmulatorSession: ObservableObject, Identifiable {
    enum Phase: Equatable {
        case idle
        /// Extracting or downloading archive mounts: what is happening, and the fraction done if known.
        case preparing(String, Double?)
        /// On with no program running.
        case ready
        case booting
        case running

        var isActive: Bool { self == .booting || self == .running }
    }

    /// A mount point of the device and what is mounted there.
    struct MountState: Identifiable, Equatable {
        let cePath: String
        /// The folder or archive (file name), nil while nothing is mounted.
        let item: String?
        /// The profile's folder or archive when it does not exist on this machine.
        let missing: String?
        /// Added by the user (it can be removed).
        let added: Bool
        var id: String { cePath.lowercased() }
    }

    /// The emulator's statistics ({"type":"stats"} events, once a second).
    struct Stats: Equatable {
        var mips: Double = 0
        var fps = 0
        var apiCalls = 0
        var startedAt: Date?
    }

    /// The last crash ({"type":"crash"}): the CPU's registers with their names, and the guest backtrace.
    struct CrashReport: Equatable {
        let program: String
        let reason: String
        let pc: UInt32
        let regs: [UInt32]
        /// "regNames" of the event; empty from an older core, whose registers are ARM's R0..R15 and CPSR.
        var regNames: [String] = []
        let backtrace: [String]

        var text: String {
            let arm = (0..<HostConstants.crashRegisterCount).map { $0 == HostConstants.crashRegisterCount - 1 ? "CPSR" : "R\($0)" }
            let names = regNames.isEmpty ? arm : regNames.map { $0.uppercased() }
            let regLines = zip(names, regs).map { String(format: "%@\t0x%08X", $0, $1) }
            return ([ "\(program): \(reason)", String(format: "PC\t0x%08X", pc), "" ] + regLines
                    + (backtrace.isEmpty ? [] : ["", "Backtrace:"] + backtrace)).joined(separator: "\n")
        }
    }

    /// Something the user has to read: a crash, a program that could not start, a mount that failed. Shown as an
    /// alert, not over the screen.
    struct Problem: Identifiable, Equatable {
        let id = UUID()
        let title: String
        let message: String
        /// The crash has a report (registers, backtrace) in lastCrash.
        var hasCrashReport = false
    }

    /// A folder or archive with a device profile at its root, just mounted on the default device.
    struct FoundProfile: Equatable {
        let item: URL
        let name: String
    }

    let profile: DeviceProfile
    let logs = LogBuffer()
    @Published var foundProfile: FoundProfile?
    @Published var problem: Problem?
    /// Set only by the session and its extensions.
    @Published var phase: Phase = .idle
    @Published var mountStates: [MountState] = []
    /// The .exe files of the mounted folders (CE paths).
    @Published var programs: [String] = []
    @Published private(set) var runningProgram: String?
    @Published private(set) var stats = Stats()
    @Published private(set) var lastCrash: CrashReport?
    /// How the last program ended, when it ended by itself ("App.exe exited. ..."); nil once another starts.
    @Published private(set) var lastExit: String?
    @Published var rotation: ScreenRotation
    /// Size of the CE screen in pixels (the profile's until the first frame arrives).
    @Published private(set) var screenSize: CGSize
    /// This device's settings; they apply when the next program starts (GPS and zoom at once).
    @Published var settings: DeviceSettings {
        didSet {
            settings.save(for: profile)
            if settings.gpsMode != oldValue.gpsMode && phase != .idle { gps.setMode(settings.gpsMode) }
            if settings.zoom != oldValue.zoom { surface?.relayout() }
        }
    }
    let gps: GpsController

    weak var surface: ScreenSurface?
    private(set) var lastFrame: CGImage?
    var emulator: WinceEmulator?
    private var host: EmulatorHost?
    private var stopping = false
    /// The autorun program starts once its storage is mounted.
    private var autorunArmed = false
    /// The running program reported its crash already (a "crash" event comes before its "crashed" state).
    private var crashReported = false
    /// Statistics reports since the screenshot was last saved.
    private var statsSinceScreenshot = 0
    /// Host folders of the mounts, ready for the next program.
    var prepared: [WinceEmulator.Mount] = []

    var id: String { profile.id }
    /// Mount points of the profile with nothing mounted.
    var emptyMounts: [String] { mountStates.filter { $0.item == nil && !$0.added }.map(\.cePath) }

    init(profile: DeviceProfile) {
        self.profile = profile
        let settings = DeviceSettings.load(for: profile)
        self.settings = settings
        rotation = profile.rotation
        screenSize = CGSize(width: settings.screenWidth ?? profile.screenWidth, height: settings.screenHeight ?? profile.screenHeight)
        gps = GpsController(position: LatLon(lat: settings.fixedLat, lon: settings.fixedLon))
        gps.sink = { [weak self] fix, time in
            guard let emulator = self?.emulator else { return false }
            emulator.send(.gps(fix, time: time))
            return true
        }
    }

    deinit {
        emulator?.stop()
    }

    /// Turns the device on: mounts what has a folder or archive (empty mount points never block it), then runs the
    /// profile's autorun program, or stays on with no program running.
    func boot() {
        if phase.isActive { return }
        if case .preparing = phase { return }
        gps.setMode(settings.gpsMode)
        prepareMounts { [weak self] notes in
            guard let self else { return }
            self.report(mountErrors: notes)
            guard let autorun = self.profile.autorun else {
                self.phase = .ready
                return
            }
            guard self.isMounted(autorun.exe) else {
                // The empty screen says what to mount; the program starts then.
                self.autorunArmed = true
                self.phase = .ready
                return
            }
            self.launch(autorun)
        }
    }

    /// Starts an autorun program that was waiting for its storage.
    func autorunIfReady() {
        guard autorunArmed, phase == .ready, let autorun = profile.autorun, isMounted(autorun.exe) else { return }
        launch(autorun)
    }

    /// Turns the device off (its window closed): the program and the GPS source end.
    func powerOff() {
        saveScreenshot()
        shutdown()
        gps.setMode(.off)
    }

    /// Runs the profile's autorun program.
    func startAutorun() {
        guard let autorun = profile.autorun, !phase.isActive else { return }
        launch(autorun)
    }

    /// Runs a program (a CE path) in a fresh process, with the mounts as they are now.
    func run(_ exe: String, args: String = "") {
        guard !phase.isActive else { return }
        let s = DeviceProfile.Autorun(exe: exe, args: args)
        StartupChoices.set(s, for: profile)
        launch(s)
    }

    /// Leaves the preparing phase (its work finishes in the background and is dropped).
    func cancelPreparing() {
        if case .preparing = phase { phase = .ready }
    }

    /// Stops the running program. The device stays on (.ready) once the thread is done.
    func shutdown() {
        guard let emulator else { return }
        stopping = true
        emulator.stop()
    }

    /// Turns the device off and on again (the autorun program runs again).
    func restart() {
        dropEmulator()
        phase = .idle
        boot()
    }

    func pointer(_ action: Int32, _ p: (x: Int32, y: Int32)) {
        guard phase == .running else { return }
        emulator?.send(.pointer(action: action, x: p.x, y: p.y))
    }

    func key(down: Bool, vk: UInt32, char: UInt32) {
        guard phase == .running else { return }
        emulator?.send(.key(down: down, vk: vk, char: char))
    }

    // MARK: Mounts

    /// Resolves and prepares (extracts, downloads) the mounts, then calls `then` on the main thread with notes about
    /// mounts that could not be prepared.
    func prepareMounts(then: @escaping (String?) -> Void) {
        let (sources, _) = profile.resolveMounts()
        let finish: ([WinceEmulator.Mount], [String]) -> Void = { [weak self] ready, errors in
            guard let self else { return }
            self.prepared = ready
            self.updateMountStates()
            then(errors.isEmpty ? nil : errors.joined(separator: "\n"))
        }
        guard DeviceProfile.needsPreparing(sources) else {
            finish((try? DeviceProfile.prepare(sources) { _, _ in }) ?? [], [])
            return
        }
        phase = .preparing("Preparing \(profile.name)…", nil)
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            // One archive that cannot be read leaves only its own mount point empty.
            var ready: [WinceEmulator.Mount] = []
            var errors: [String] = []
            var failed: [String] = []
            for m in sources {
                do { ready += try DeviceProfile.prepare([m], progress: self?.progressReporter() ?? { _, _ in }) } catch {
                    errors.append("\(m.cePath): \(error.localizedDescription)")
                    failed.append(m.cePath)
                }
            }
            DispatchQueue.main.async {
                guard let self else { return }
                // A choice of the user's that cannot be mounted is forgotten, so it is not tried again.
                for ce in failed where MountChoices.url(for: self.profile, cePath: ce) != nil { self.forgetChoice(ce) }
                // Cancelled (the window closed or the phase moved on) while working.
                guard case .preparing = self.phase else { return }
                finish(ready, errors)
            }
        }
    }

    /// Progress of archive work for the preparing phase (called on a worker thread).
    func progressReporter() -> ArchiveStore.Progress {
        { [weak self] what, fraction in
            DispatchQueue.main.async {
                guard let self, case .preparing = self.phase else { return }
                self.phase = .preparing(what, fraction)
            }
        }
    }

    /// Shows mounts that could not be prepared ("\\Storage Card: reason" lines).
    func report(mountErrors: String?) {
        guard let mountErrors else { return }
        let count = mountErrors.split(separator: "\n").count
        problem = Problem(title: count == 1 ? "Storage could not be mounted" : "\(count) storage items could not be mounted",
                          message: mountErrors)
    }

    func updateMountStates() {
        let added = Set(ExtraMounts.list(for: profile).map { $0.lowercased() })
        let chosen = profile.resolveMounts().mounts
        mountStates = profile.allMounts.map { m in
            let mounted = prepared.contains { $0.cePath.caseInsensitiveCompare(m.cePath) == .orderedSame }
            var item: String?
            switch chosen.first(where: { $0.cePath.caseInsensitiveCompare(m.cePath) == .orderedSame })?.source {
            case let .folder(u)?, let .archive(u)?, let .remote(u)?: item = u.lastPathComponent
            default: item = nil
            }
            let missing = MountChoices.url(for: profile, cePath: m.cePath) == nil ? m.missingPath : nil
            return MountState(cePath: m.cePath, item: mounted ? item : nil, missing: missing, added: added.contains(m.cePath.lowercased()))
        }
        programs = DeviceProfile.findExecutables(in: prepared)
    }

    /// Whether a CE path lies on a mounted folder.
    func isMounted(_ cePath: String) -> Bool {
        let p = cePath.lowercased()
        return prepared.contains { p.hasPrefix($0.cePath.lowercased() + "\\") }
    }

    // MARK: Running

    private func launch(_ s: DeviceProfile.Autorun) {
        var config: [String: Any]
        do {
            config = try profile.emulatorConfig()
        } catch {
            phase = .ready
            problem = Problem(title: "\(Self.fileName(s.exe)) could not start", message: Self.sentence(error.localizedDescription))
            return
        }
        settings.apply(to: &config)
        dropEmulator()
        let host = EmulatorHost(store: KeyValueStore.forDevice(key: profile.storageKey), logs: logs)
        host.onFrame = { [weak self] frame in self?.deliver(frame) }
        host.onEvent = { [weak self] e in self?.handle(e) }
        let emu = WinceEmulator(host: host)
        emu.onFinished = { [weak self, weak emu] failure in
            guard let self, let emu, emu === self.emulator else { return }
            self.finished(failure)
        }
        self.host = host
        emulator = emu
        stopping = false
        autorunArmed = false
        crashReported = false
        lastExit = nil
        runningProgram = s.exe
        stats = Stats(startedAt: Date())
        phase = .booting
        emu.start(.init(config: config, script: profile.script, mounts: prepared, exe: s.exe, args: s.args))
        gps.setProgramRuns(true)
    }

    /// Stops and forgets the current process without reporting its end.
    private func dropEmulator() {
        if let old = emulator {
            old.onFinished = nil
            old.stop()
        }
        host?.onFrame = nil
        host?.onEvent = nil
        emulator = nil
        host = nil
        gps.setProgramRuns(false)
    }

    private func deliver(_ frame: CGImage) {
        lastFrame = frame
        let size = CGSize(width: frame.width, height: frame.height)
        if size != screenSize { screenSize = size }
        if phase == .booting { phase = .running }
        surface?.show(frame)
    }

    private func handle(_ e: [String: Any]) {
        switch e["type"] as? String {
        case "state":
            let detail = e["detail"] as? String ?? ""
            switch e["state"] as? String {
            case "running": if phase == .booting { phase = .running }
            case "exited":
                lastExit = "\(Self.fileName(runningProgram)) exited." + (detail.isEmpty ? "" : " \(Self.sentence(detail))")
            case "crashed": if !crashReported { crashed(detail) }
            default: break
            }
        case "crash":
            let reason = e["reason"] as? String ?? "unknown"
            let pc = (e["pc"] as? NSNumber)?.uint32Value ?? 0
            crashReported = true
            lastCrash = CrashReport(program: runningProgram ?? "", reason: reason, pc: pc,
                                    regs: (e["regs"] as? [NSNumber] ?? []).map(\.uint32Value),
                                    regNames: e["regNames"] as? [String] ?? [],
                                    backtrace: e["backtrace"] as? [String] ?? [])
            crashed(String(format: "%@ at address 0x%08X", reason, pc))
        case "stats":
            stats.mips = (e["mips"] as? NSNumber)?.doubleValue ?? 0
            stats.fps = (e["frames"] as? NSNumber)?.intValue ?? 0
            stats.apiCalls = (e["apiCalls"] as? NSNumber)?.intValue ?? 0
            // The library shows the last screen; refresh it now and then too, as quitting the app may skip powerOff.
            statsSinceScreenshot += 1
            if statsSinceScreenshot >= HostConstants.screenshotEveryStats { saveScreenshot() }
        default:
            break
        }
    }

    private func crashed(_ reason: String) {
        let program = Self.fileName(runningProgram)
        dropEmulator()
        runningProgram = nil
        stats.startedAt = nil
        phase = .ready
        problem = Problem(title: "\(program) crashed", message: Self.sentence(reason), hasCrashReport: lastCrash != nil)
    }

    /// Keeps the last frame as the device's picture in the library.
    func saveScreenshot() {
        statsSinceScreenshot = 0
        if let lastFrame { DeviceScreenshots.shared.save(lastFrame, for: profile) }
    }

    /// "\\Storage Card\\App.exe" → "App.exe".
    static func fileName(_ cePath: String?) -> String {
        guard let cePath, !cePath.isEmpty else { return "The program" }
        return cePath.components(separatedBy: "\\").last ?? cePath
    }

    /// An emulator message as a sentence: capitalized, ending with a period.
    static func sentence(_ text: String) -> String {
        let t = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let first = t.first else { return "" }
        let s = first.uppercased() + t.dropFirst()
        return s.hasSuffix(".") ? s : s + "."
    }

    private func finished(_ failure: String?) {
        saveScreenshot()
        emulator = nil
        host = nil
        gps.setProgramRuns(false)
        if stopping { lastExit = nil }
        let program = Self.fileName(runningProgram)
        runningProgram = nil
        stats.startedAt = nil
        phase = .ready
        if let failure {
            problem = Problem(title: "\(program) could not start", message: Self.sentence(failure))
        }
    }
}
