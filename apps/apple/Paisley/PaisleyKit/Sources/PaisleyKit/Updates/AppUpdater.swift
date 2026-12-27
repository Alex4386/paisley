#if os(macOS)
import AppKit
import Foundation

/// Keeps the Mac app up to date with the repository's releases: checks GitHub once a day (a release build only, and
/// only while "Check Automatically" is on) and on demand, and installs what it found when asked. A build that is not
/// a release (made from main, or locally) checks only when asked, and is offered the newest release.
@MainActor
public final class AppUpdater: ObservableObject {
    public static let shared = AppUpdater()

    public enum Channel: String, CaseIterable, Identifiable {
        case releases, prereleases
        public var id: String { rawValue }
        public var label: String { self == .releases ? "Releases" : "Releases and Prereleases" }
    }

    public enum State: Equatable {
        case idle, checking, upToDate, available, downloading(Double), installed
        case failed(String)
    }

    @Published public private(set) var state: State = .idle
    @Published private(set) var found: AppRelease?
    @Published public var autoCheck: Bool { didSet { defaults.set(autoCheck, forKey: HostConstants.updateAutoCheckKey) } }
    @Published public var channel: Channel { didSet { defaults.set(channel.rawValue, forKey: HostConstants.updateChannelKey) } }
    @Published public private(set) var lastCheck: Date?

    let running = ReleaseVersion.running
    private let defaults = UserDefaults.standard
    private var showWindow: (() -> Void)?
    private var timer: Timer?

    private init() {
        autoCheck = defaults.object(forKey: HostConstants.updateAutoCheckKey) as? Bool ?? true
        // A prerelease build follows prereleases until told otherwise.
        channel = Channel(rawValue: defaults.string(forKey: HostConstants.updateChannelKey) ?? "")
            ?? (ReleaseVersion.running.version.isPrerelease && ReleaseVersion.running.isRelease ? .prereleases : .releases)
        lastCheck = defaults.object(forKey: HostConstants.updateLastCheckKey) as? Date
    }

    /// Called by the menu commands with a way to show the Software Update window; starts the automatic checks once.
    public func attach(showWindow: @escaping () -> Void) {
        self.showWindow = showWindow
        guard timer == nil else { return }
        timer = Timer.scheduledTimer(withTimeInterval: HostConstants.updateTimerInterval, repeats: true) { _ in
            Task { @MainActor in await AppUpdater.shared.checkIfDue() }
        }
        Task {
            try? await Task.sleep(nanoseconds: UInt64(HostConstants.updateFirstCheckDelay * 1_000_000_000))
            await checkIfDue()
        }
    }

    /// What the running app is, for the window.
    public var runningDescription: String {
        running.isRelease ? "Paisley \(running.version)" : "Paisley \(running.version) (development build)"
    }

    private func checkIfDue() async {
        guard autoCheck, running.isRelease, state == .idle || state == .upToDate else { return }
        if let lastCheck, Date().timeIntervalSince(lastCheck) < HostConstants.updateCheckInterval { return }
        await check(userInitiated: false)
    }

    /// Asks GitHub for the newest release of the channel. An automatic check that finds one not skipped shows the
    /// window; one that finds nothing or fails says nothing.
    public func check(userInitiated: Bool) async {
        if case .downloading = state { return }
        state = .checking
        do {
            let latest = try await UpdateFeed.latest(prereleases: channel == .prereleases)
            lastCheck = Date()
            defaults.set(lastCheck, forKey: HostConstants.updateLastCheckKey)
            let skipped = defaults.string(forKey: HostConstants.updateSkippedKey)
            if let latest, latest.version > running.version, userInitiated || latest.tag != skipped {
                found = latest
                state = .available
                if !userInitiated { showWindow?() }
            } else {
                found = nil
                state = userInitiated ? .upToDate : .idle
            }
        } catch {
            state = userInitiated ? .failed(error.localizedDescription) : .idle
        }
    }

    /// Not offered again by the automatic checks (asking still offers it).
    public func skipFound() {
        if let found { defaults.set(found.tag, forKey: HostConstants.updateSkippedKey) }
        found = nil
        state = .idle
    }

    /// Downloads and installs what the last check found; the app relaunches with relaunch().
    public func install() {
        guard let release = found else { return }
        if let why = UpdateInstaller.refusal() {
            state = .failed(why)
            return
        }
        state = .downloading(0)
        Task.detached {
            do {
                try await UpdateInstaller.install(release) { fraction in
                    Task { @MainActor in
                        if case .downloading = AppUpdater.shared.state { AppUpdater.shared.state = .downloading(fraction) }
                    }
                }
                await MainActor.run { AppUpdater.shared.state = .installed }
            } catch {
                await MainActor.run { AppUpdater.shared.state = .failed(error.localizedDescription) }
            }
        }
    }

    public func relaunch() { UpdateInstaller.relaunch() }

    /// The release found, for the window: its title, notes and page.
    var foundTitle: String? { found.map { "Paisley \($0.version) is available" } }
    var foundVersionText: String { found.map { "Paisley \($0.version)" } ?? "the update" }
    var foundNotes: String { found?.notes ?? "" }
    var foundPage: URL? { found?.page }
}
#endif
