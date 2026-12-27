#if os(macOS)
import AppKit
import SwiftUI

/// What a device window shows: the default device, or a device folder, profile file or device archive.
public enum DeviceRef: Codable, Hashable {
    case defaultDevice
    case path(String)
}

/// Loads the device behind a DeviceRef (a device archive is extracted first). Main thread.
final class DeviceLoader: ObservableObject {
    enum State {
        case loading(String, Double?)
        case failed(String)
        case ready(EmulatorSession)
    }

    @Published private(set) var state: State = .loading("Opening…", nil)

    init(_ ref: DeviceRef) {
        switch ref {
        case .defaultDevice:
            state = .ready(EmulatorSession(profile: .defaultDevice()))
        case let .path(path):
            let url = URL(fileURLWithPath: path)
            RecentDevices.shared.add(url)
            let profileFile = HostConstants.profileScriptExtensions.union(["json"]).contains(url.pathExtension.lowercased())
            if ArchiveStore.isArchive(url) && !profileFile {
                extract(url)
            } else {
                load(url)
            }
        }
    }

    private func load(_ url: URL) {
        // A plain folder (no profile at its root) or a program is not a device: the default device mounts or runs it,
        // as when it is dropped on a device window.
        var isDir: ObjCBool = false
        FileManager.default.fileExists(atPath: url.path, isDirectory: &isDir)
        let plainFolder = isDir.boolValue && DeviceProfile.profileFile(in: url) == nil
        if plainFolder || url.pathExtension.lowercased() == "exe" {
            let session = EmulatorSession(profile: .defaultDevice())
            state = .ready(session)
            session.take(dropped: [url])
            return
        }
        do {
            state = .ready(EmulatorSession(profile: try DeviceProfile.load(from: url)))
        } catch {
            state = .failed(error.localizedDescription)
        }
    }

    private func extract(_ archive: URL) {
        state = .loading("Extracting \(archive.lastPathComponent)…", nil)
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let result = Result {
                try ArchiveStore.folder(for: archive) { what, fraction in
                    DispatchQueue.main.async { self?.state = .loading(what, fraction) }
                }
            }
            DispatchQueue.main.async {
                switch result {
                case let .success(folder): self?.load(folder)
                case let .failure(error): self?.state = .failed(error.localizedDescription)
                }
            }
        }
    }
}

/// A device window's content.
public struct DeviceWindow: View {
    @StateObject private var loader: DeviceLoader

    public init(ref: DeviceRef) {
        _loader = StateObject(wrappedValue: DeviceLoader(ref))
    }

    public var body: some View {
        switch loader.state {
        case let .loading(what, fraction):
            VStack {
                if let fraction { ProgressView(value: fraction) { Text(what) } } else { ProgressView { Text(what) } }
            }
            .padding(40)
            .frame(minWidth: CGFloat(HostConstants.defaultScreenWidth), minHeight: CGFloat(HostConstants.defaultScreenHeight))
        case let .failed(message):
            ContentUnavailableView("Cannot Open Device", systemImage: "exclamationmark.triangle", description: Text(message))
                .frame(minWidth: CGFloat(HostConstants.defaultScreenWidth), minHeight: CGFloat(HostConstants.defaultScreenHeight))
        case let .ready(session):
            DeviceScreenView(session: session)
        }
    }
}

/// The device screen with its status, inspector, pickers and context menu.
struct DeviceScreenView: View {
    @ObservedObject var session: EmulatorSession
    @StateObject private var actions = DeviceActions()
    @State private var dropping = false
    /// The hosting window, for the title bar shown on hover.
    @State private var window: NSWindow?

    var body: some View {
        let d = session.rotation.displaySize(session.screenSize)
        ZStack {
            // The window's whole height, under the hidden title bar too: its safe area would push a fixed-size screen
            // down and cut off its bottom rows. Not under an open inspector (a trailing inset): the screen fits beside it.
            MacScreenRepresentable(session: session)
                .ignoresSafeArea(edges: .vertical)
            StatusOverlay(session: session, actions: actions)
            if dropping {
                Label("Drop a folder or archive to mount it, or a program to run it", systemImage: "externaldrive.badge.plus")
                    .multilineTextAlignment(.center)
                    .padding()
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(.regularMaterial)
                    .allowsHitTesting(false)
            }
        }
        .background(.black)
        .titleBarOnHover(session.profile.name, window: window) { InspectorToggle(actions: actions) }
        .dropDestination(for: URL.self) { urls, _ in
            let files = urls.filter(\.isFileURL)
            session.take(dropped: files)
            return !files.isEmpty
        } isTargeted: { dropping = $0 }
        .frame(minWidth: d.width / 2, idealWidth: d.width * HostConstants.initialZoom,
               minHeight: d.height / 2, idealHeight: d.height * HostConstants.initialZoom)
        .contextMenu { DeviceMenuItems(session: session, actions: actions) }
        .inspector(isPresented: $actions.showInspector) {
            InspectorView(session: session, actions: actions)
                .inspectorColumnWidth(min: 280, ideal: 340, max: 520)
        }
        .navigationTitle(session.profile.name)
        .deviceActions(session: session, actions: actions)
        .focusedSceneObject(session)
        .focusedSceneObject(actions)
        .background(WindowAccessor {
            actions.window = $0
            window = $0
            // A frame restored from another device (or a turned screen) has the wrong shape: snap it to a whole zoom.
            actions.zoom(to: session.settings.zoom.scale ?? actions.currentZoom(session), session: session)
        })
        .onAppear { session.boot() }
        .onDisappear { session.powerOff() }
        // Keeps the zoom the window had before the turn (measured against the screen as it was).
        .onChange(of: session.rotation) { old, _ in
            actions.zoom(to: session.settings.zoom.scale ?? actions.currentZoom(session, rotation: old), session: session)
        }
        // At a fixed size the window grows by the inspector instead of covering the screen with it.
        .onChange(of: actions.showInspector) {
            if let scale = session.settings.zoom.scale { actions.zoom(to: scale, session: session) }
        }
    }
}

/// The NSView of the CE screen.
struct MacScreenRepresentable: NSViewRepresentable {
    let session: EmulatorSession

    func makeNSView(context: Context) -> MacScreenView { MacScreenView(session: session) }

    func updateNSView(_ view: MacScreenView, context: Context) { view.relayout() }
}

/// Hands the hosting NSWindow to SwiftUI code (for what SwiftUI has no API for: sizing to a zoom, floating).
struct WindowAccessor: NSViewRepresentable {
    let found: (NSWindow?) -> Void

    func makeNSView(context: Context) -> NSView {
        let v = NSView()
        DispatchQueue.main.async { found(v.window) }
        return v
    }

    func updateNSView(_ view: NSView, context: Context) {}
}

extension DeviceActions {
    /// The current zoom: window content width over the CE screen's.
    func currentZoom(_ session: EmulatorSession, rotation: ScreenRotation? = nil) -> CGFloat {
        let d = (rotation ?? session.rotation).displaySize(session.screenSize)
        guard let window, d.width > 0 else { return HostConstants.initialZoom }
        let inspector = showInspector ? HostConstants.inspectorWidth : 0
        return max(1, ((window.contentLayoutRect.width - inspector) / d.width).rounded())
    }

    /// Sizes the window to the CE screen times `zoom` (View > Actual/Double/Triple Size).
    func zoom(to zoom: CGFloat, session: EmulatorSession) {
        guard let window else { return }
        let d = session.rotation.displaySize(session.screenSize)
        let inspector = showInspector ? HostConstants.inspectorWidth : 0
        var frame = window.frameRect(forContentRect: CGRect(origin: .zero, size: CGSize(width: d.width * zoom + inspector, height: d.height * zoom)))
        let old = window.frame
        frame.origin = CGPoint(x: old.midX - frame.width / 2, y: old.maxY - frame.height)
        window.setFrame(frame, display: true, animate: true)
    }

    var floats: Bool {
        get { window?.level == .floating }
        set { window?.level = newValue ? .floating : .normal }
    }
}
/// The title bar's inspector button.
private struct InspectorToggle: View {
    @ObservedObject var actions: DeviceActions

    var body: some View {
        Button {
            actions.showInspector.toggle()
        } label: {
            Image(systemName: "sidebar.trailing")
        }
        .buttonStyle(.borderless)
        .help(actions.showInspector ? "Hide Inspector" : "Show Inspector")
    }
}
#endif
