import SwiftUI
import UniformTypeIdentifiers
#if os(macOS)
import AppKit
#endif

/// What a device's window (or full-screen view on iOS) is asking for: pickers, prompts and the inspector. Shared by
/// the views, the context menu and the menu bar commands. Main thread.
final class DeviceActions: ObservableObject {
    enum Picker: Equatable {
        /// An .exe to run.
        case program
        /// A folder or archive to mount at this CE path (nil = the first empty mount point).
        case mount(String?)
    }

    enum Prompt: Equatable {
        /// A CE command line to run.
        case runCommand
        /// Arguments to run this program (a CE path) with.
        case runWithArguments(String)
        /// An archive URL to mount.
        case mountURL
    }

    enum InspectorTab: String, CaseIterable, Identifiable {
        case files = "Files"
        case log = "Log"
        case gps = "GPS"
        case stats = "Stats"
        case settings = "Settings"
        var id: String { rawValue }

        var symbol: String {
            switch self {
            case .files: return "folder"
            case .log: return "text.alignleft"
            case .gps: return "location"
            case .stats: return "gauge.with.dots.needle.33percent"
            case .settings: return "gearshape"
            }
        }
    }

    @Published var picker: Picker?
    @Published var prompt: Prompt?
    @Published var showInspector = false
    /// Profile > Save Current As… or Export Current… is open.
    @Published var savingProfile: SaveProfileView.Mode?
    @Published var inspectorTab: InspectorTab = .files
    /// The directory the Files tab shows.
    @Published var browsePath = "\\"
    #if os(macOS)
    /// The device's window (for sizing it to a zoom and floating it, which SwiftUI has no API for).
    weak var window: NSWindow?
    #endif

    /// Opens the inspector at a tab.
    func show(_ tab: InspectorTab) {
        inspectorTab = tab
        showInspector = true
    }

    /// Content types the program picker offers.
    static var programTypes: [UTType] {
        [UTType(filenameExtension: "exe"), .executable].compactMap { $0 }
    }
}

/// The pickers and prompts of DeviceActions, attached to a device's root view.
struct DeviceActionsModifier: ViewModifier {
    @ObservedObject var session: EmulatorSession
    @ObservedObject var actions: DeviceActions
    @State private var commandLine = ""
    @State private var url = ""
    @State private var arguments = ""
    /// The profile document and file name on their way to the system's exporter.
    @State private var exported: (document: Data, name: String)?
    @State private var exporting = false
    #if os(macOS)
    @Environment(\.openWindow) private var openWindow
    #endif
    /// The picker request being answered (actions.picker is cleared when the panel closes, before the result).
    @State private var pending: DeviceActions.Picker?

    func body(content: Content) -> some View {
        content
            // One importer: a view honours only one fileImporter.
            .fileImporter(isPresented: picking, allowedContentTypes: pickerTypes) { result in
                let request = pending
                guard case let .success(url) = result else { return }
                switch request {
                case .program?: session.runFile(url)
                case let .mount(ce)?: session.mount(url, at: ce)
                case nil: break
                }
            }
            .onChange(of: actions.picker) { if let p = actions.picker { pending = p } }
            .alert("Run Command", isPresented: prompting(.runCommand)) {
                TextField("\\Storage Card\\App.exe /arg", text: $commandLine)
                Button("Run") { runCommandLine() }
                Button("Cancel", role: .cancel) {}
            } message: {
                Text("A CE path, optionally followed by arguments.")
            }
            .alert("Run with Arguments", isPresented: Binding(get: { argumentsProgram != nil }, set: { if !$0 { actions.prompt = nil } }),
                   presenting: argumentsProgram) { exe in
                TextField("Arguments", text: $arguments)
                Button("Run") { session.run(exe, args: arguments.trimmingCharacters(in: .whitespaces)) }
                Button("Cancel", role: .cancel) {}
            } message: { exe in
                Text(exe)
            }
            // The exporter opens once the sheet is gone: a window shows one of them at a time.
            .sheet(item: $actions.savingProfile, onDismiss: { exporting = exported != nil }) { mode in
                SaveProfileView(session: session, mode: mode) { exported = ($0, $1) }
            }
            .fileExporter(isPresented: $exporting, document: exported.map { ProfileDocument(data: $0.document) }, contentType: .json,
                          defaultFilename: exported?.name) { result in
                exported = nil
                if case let .failure(error) = result {
                    session.problem = .init(title: "The profile could not be exported", message: error.localizedDescription)
                }
            }
            #if os(macOS)
            .alert("“\(session.foundProfile?.name ?? "")” has a device profile",
                   isPresented: Binding(get: { session.foundProfile != nil }, set: { if !$0 { session.foundProfile = nil } }),
                   presenting: session.foundProfile) { found in
                Button("Open as Device") { openWindow(value: DeviceRef.path(found.item.path)) }
                Button("Not Now", role: .cancel) {}
            } message: { _ in
                Text("Opens a new device with the profile's screen, registry, GPS and program. A profile can run code of its own: open it only if you trust it.")
            }
            #endif
            .onChange(of: actions.prompt) {
                switch actions.prompt {
                case .runCommand?: if commandLine.isEmpty { commandLine = session.mountStates.first { $0.item != nil }.map { "\"\($0.cePath)\\\"" } ?? "" }
                case .runWithArguments?: arguments = ""
                default: break
                }
            }
            .alert("Mount Archive from URL", isPresented: prompting(.mountURL)) {
                TextField("https://example.com/card.zip", text: $url)
                Button("Mount") { mountURL() }
                Button("Cancel", role: .cancel) {}
            } message: {
                Text("A zip, 7z or tar archive. It is downloaded once and mounted at the first empty mount point.")
            }
    }

    private var picking: Binding<Bool> {
        Binding(get: { actions.picker != nil }, set: { if !$0 { actions.picker = nil } })
    }

    private var pickerTypes: [UTType] {
        actions.picker == .program ? DeviceActions.programTypes : [.folder] + ArchiveStore.contentTypes
    }

    private func prompting(_ p: DeviceActions.Prompt) -> Binding<Bool> {
        Binding(get: { actions.prompt == p }, set: { if !$0 { actions.prompt = nil } })
    }

    private var argumentsProgram: String? {
        if case let .runWithArguments(exe)? = actions.prompt { return exe }
        return nil
    }

    /// "\Path\App.exe args" or "\"\Path With Spaces\App.exe\" args".
    private func runCommandLine() {
        let text = commandLine.trimmingCharacters(in: .whitespaces)
        var exe = text
        var args = ""
        if text.hasPrefix("\""), let end = text.dropFirst().firstIndex(of: "\"") {
            exe = String(text[text.index(after: text.startIndex)..<end])
            args = String(text[text.index(after: end)...]).trimmingCharacters(in: .whitespaces)
        } else if let lower = text.lowercased().range(of: ".exe") {
            exe = String(text[..<lower.upperBound])
            args = String(text[lower.upperBound...]).trimmingCharacters(in: .whitespaces)
        }
        guard exe.hasPrefix("\\"), exe.lowercased().hasSuffix(".exe") else {
            session.problem = .init(title: "This is not a program", message: "Enter a CE path such as \\Storage Card\\App.exe, in quotation marks if arguments follow.")
            return
        }
        session.run(exe, args: args)
    }

    private func mountURL() {
        guard let u = URL(string: url.trimmingCharacters(in: .whitespaces)), ["http", "https"].contains(u.scheme?.lowercased() ?? "")
        else {
            session.problem = .init(title: "This is not an archive URL", message: "Enter an http or https address.")
            return
        }
        session.mountRemote(u)
    }
}

extension View {
    func deviceActions(session: EmulatorSession, actions: DeviceActions) -> some View {
        modifier(DeviceActionsModifier(session: session, actions: actions))
    }
}
