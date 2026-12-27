#if os(macOS)
import AppKit
import SwiftUI
import UniformTypeIdentifiers

/// The menu bar: File (devices), Storage, Run, Profile, View and Debug, acting on the key device window.
public struct DeviceCommands: Commands {
    @FocusedObject private var session: EmulatorSession?
    @FocusedObject private var actions: DeviceActions?
    @Environment(\.openWindow) private var openWindow
    @ObservedObject private var recents = RecentDevices.shared
    @ObservedObject private var library = ProfileLibrary.shared

    public init() {}

    public var body: some Commands {
        let _ = DeviceOpenRequests.shared.attach { openWindow(value: $0) }
        CommandGroup(replacing: .newItem) {
            Button("New Default Device") { openWindow(value: DeviceRef.defaultDevice) }
                .keyboardShortcut("n")
            Button("Open Device…") { DeviceOpenPanel.run().forEach { openWindow(value: $0) } }
                .keyboardShortcut("o")
            Menu("Open Recent") {
                ForEach(recents.paths, id: \.self) { path in
                    Button((path as NSString).lastPathComponent) { openWindow(value: DeviceRef.path(path)) }
                }
                Divider()
                Button("Clear Menu") { recents.clear() }
            }
        }
        CommandMenu("Storage") {
            Group {
                Button("Mount Folder or Archive…") { actions?.picker = .mount(nil) }
                    .keyboardShortcut("m", modifiers: [.command, .shift])
                Button("Mount Archive from URL…") { actions?.prompt = .mountURL }
                Divider()
                Menu("Eject") {
                    ForEach(session?.mountStates.filter { $0.item != nil } ?? []) { m in
                        Button("\(m.cePath) (\(m.item ?? ""))") { session?.clearMount(m.cePath) }
                    }
                }
                .disabled(session?.phase.isActive ?? true)
            }
            .disabled(session == nil)
        }
        CommandMenu("Run") {
            Group {
                Button("Run Program…") { actions?.picker = .program }
                    .keyboardShortcut("o", modifiers: [.command, .shift])
                Button("Run Command…") { actions?.prompt = .runCommand }
                if let autorun = session?.profile.autorun {
                    Button("Start \(autorun.exe.components(separatedBy: "\\").last ?? autorun.exe)") { session?.startAutorun() }
                }
                Divider()
                Button("Stop") { session?.shutdown() }
                    .keyboardShortcut(".")
                    .disabled(!(session?.phase.isActive ?? false))
                Button("Restart Device") { session?.restart() }
                    .keyboardShortcut("r", modifiers: [.command, .shift])
                Divider()
                Picker("GPS", selection: Binding(get: { session?.settings.gpsMode ?? .off },
                                                 set: { session?.settings.gpsMode = $0 })) {
                    ForEach(DeviceSettings.GpsMode.allCases) { Text($0.label).tag($0) }
                }
            }
            .disabled(session == nil)
        }
        CommandMenu("Profile") {
            Menu("Open") {
                ForEach(library.profiles) { p in
                    Button(p.name) { openWindow(value: DeviceRef.path(p.folderURL.path)) }
                }
            }
            .disabled(library.profiles.isEmpty)
            Button("Save Current As…") { actions?.savingProfile = .save }
                .keyboardShortcut("s")
                .disabled(session == nil)
            Button("Manage Profiles…") { openWindow(id: ProfileWindows.library) }
                .keyboardShortcut("p", modifiers: [.command, .shift])
            Divider()
            Button("Import from File…") { ProfileFiles.importFromFile(openWindow) }
            Button("Import from Text or Link…") { openWindow(id: ProfileWindows.importText) }
            Button("Export Current…") { actions?.savingProfile = .export }
                .disabled(session == nil)
        }
        // The View menu, as the README describes (the window menu has the system's own Zoom).
        CommandGroup(after: .toolbar) {
            Picker("Screen Size", selection: Binding(get: { session?.settings.zoom ?? .fit }, set: { zoom in
                guard let session else { return }
                session.settings.zoom = zoom
                if let scale = zoom.scale { actions?.zoom(to: scale, session: session) }
            })) {
                ForEach(DeviceSettings.Zoom.allCases) { z in
                    if let scale = z.scale {
                        Text(z.label).tag(z).keyboardShortcut(KeyEquivalent(Character("\(Int(scale))")))
                    } else {
                        Text(z.label).tag(z)
                    }
                }
            }
            .pickerStyle(.inline)
            .disabled(session == nil)
            Divider()
            Button("Rotate Left") { session?.rotation = session?.rotation.rotatedLeft ?? .none }
                .keyboardShortcut("l")
            Button("Rotate Right") { session?.rotation = session?.rotation.rotatedRight ?? .none }
                .keyboardShortcut("r")
            Toggle("Float on Top", isOn: Binding(get: { actions?.floats ?? false }, set: { actions?.floats = $0 }))
            Divider()
        }
        CommandMenu("Debug") {
            Group {
                Toggle("Trace Every API Call", isOn: Binding(get: { session?.settings.traceApi ?? false },
                                                           set: { session?.settings.traceApi = $0 }))
                Divider()
                Button("Show Files") { actions?.show(.files) }
                Button("Show Log") { actions?.show(.log) }
                    .keyboardShortcut("l", modifiers: [.command, .option])
                Button("Show GPS") { actions?.show(.gps) }
                Button("Show Stats") { actions?.show(.stats) }
                Button("Device Settings") { actions?.show(.settings) }
                Divider()
                Button("Copy Crash Report") { session?.lastCrash.map { Pasteboard.copy($0.text) } }
                    .disabled(session?.lastCrash == nil)
            }
            .disabled(session == nil)
        }
        InspectorCommands()
    }
}

/// The device window's context menu.
struct DeviceMenuItems: View {
    @ObservedObject var session: EmulatorSession
    @ObservedObject var actions: DeviceActions

    var body: some View {
        Button("Run Program…") { actions.picker = .program }
            .disabled(session.phase.isActive)
        Button("Mount Folder or Archive…") { actions.picker = .mount(nil) }
        Divider()
        Button("Stop") { session.shutdown() }
            .disabled(!session.phase.isActive)
        Button("Restart Device") { session.restart() }
        Divider()
        Button("Rotate Left") { session.rotation = session.rotation.rotatedLeft }
        Button("Rotate Right") { session.rotation = session.rotation.rotatedRight }
        Divider()
        Button("Show Inspector") { actions.showInspector = true }
    }
}

/// File > Open Device…: the system open panel.
enum DeviceOpenPanel {
    static func run() -> [DeviceRef] {
        let panel = NSOpenPanel()
        panel.title = "Open Device"
        panel.message = "Choose a device folder or archive (with \(HostConstants.profileFileName) at its root), a profile file or a profile script."
        panel.canChooseDirectories = true
        panel.canChooseFiles = true
        panel.allowsMultipleSelection = true
        panel.allowedContentTypes = [.folder, .json, .javaScript] + ArchiveStore.contentTypes
        guard panel.runModal() == .OK else { return [] }
        return panel.urls.map { .path($0.path) }
    }
}

/// Devices opened recently (File > Open Recent).
final class RecentDevices: ObservableObject {
    static let shared = RecentDevices()
    @Published private(set) var paths: [String] = UserDefaults.standard.stringArray(forKey: key) ?? []
    private static let key = "recentDevices"

    func add(_ url: URL) {
        paths = Array(([url.path] + paths.filter { $0 != url.path }).prefix(HostConstants.maxRecentDevices))
        UserDefaults.standard.set(paths, forKey: Self.key)
    }

    func clear() {
        paths = []
        UserDefaults.standard.removeObject(forKey: Self.key)
    }
}

/// Devices to open that arrive outside SwiftUI (the Finder, the command line). The menu bar opens them, as there may be
/// no window: an app started by opening a document does not show its default one. Main thread.
public final class DeviceOpenRequests {
    public static let shared = DeviceOpenRequests()
    private var pending: [DeviceRef] = []
    private var opener: ((DeviceRef) -> Void)?

    public func open(_ urls: [URL]) {
        pending += urls.map { .path($0.path) }
        DispatchQueue.main.async { self.drain() }
    }

    /// Gives the way to open a window, which only SwiftUI has.
    func attach(_ opener: @escaping (DeviceRef) -> Void) {
        self.opener = opener
        DispatchQueue.main.async { self.drain() }
    }

    private func drain() {
        guard let opener else { return }
        let refs = pending
        pending = []
        refs.forEach(opener)
    }
}

/// Receives documents opened from the Finder (application(_:open:)) and paths given on the command line.
public final class CEntralAppDelegate: NSObject, NSApplicationDelegate {
    override public init() { super.init() }

    public func applicationDidFinishLaunching(_ notification: Notification) {
        // Skips option values such as "-NSDocumentRevisionsDebugMode YES" by requiring an existing absolute path.
        let paths = CommandLine.arguments.dropFirst().filter { $0.hasPrefix("/") && FileManager.default.fileExists(atPath: $0) }
        DeviceOpenRequests.shared.open(paths.map { URL(fileURLWithPath: $0) })
    }

    public func application(_ application: NSApplication, open urls: [URL]) {
        DeviceOpenRequests.shared.open(urls)
    }
}
#endif
