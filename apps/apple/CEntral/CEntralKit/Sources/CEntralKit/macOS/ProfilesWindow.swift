#if os(macOS)
import AppKit
import SwiftUI

/// The windows that belong to no device (CEntralApp declares them).
public enum ProfileWindows {
    /// The device library (CEntral's main window).
    public static let library = "library"
    public static let importText = "import-profile"
}

/// Profile > Import from Text or Link….
public struct ImportProfileWindow: View {
    @Environment(\.openWindow) private var openWindow

    public init() {}

    public var body: some View {
        ImportProfileTextView { _ in openWindow(id: ProfileWindows.library) }
            .notRestored()
    }
}

private extension View {
    /// Keeps the window out of the next launch: the app would start with it alone, and no device.
    func notRestored() -> some View { background(WindowAccessor { $0?.isRestorable = false }) }
}

/// Profile files through the system's panels.
enum ProfileFiles {
    /// Saves the chosen profile files in the library and shows it.
    static func importFromFile(_ openWindow: OpenWindowAction) {
        let panel = NSOpenPanel()
        panel.title = "Import Profile"
        panel.message = "Choose profile files (\(HostConstants.profileFileName)) or profile scripts. A script runs when it is imported: import only code you trust."
        panel.allowsMultipleSelection = true
        panel.allowedContentTypes = [.json, .javaScript]
        guard panel.runModal() == .OK else { return }
        var failures: [String] = []
        for url in panel.urls {
            do { try ProfileLibrary.shared.importFile(url) } catch { failures.append(error.localizedDescription) }
        }
        openWindow(id: ProfileWindows.library)
        guard !failures.isEmpty else { return }
        let alert = NSAlert()
        alert.messageText = failures.count == 1 ? "A profile could not be imported" : "\(failures.count) profiles could not be imported"
        alert.informativeText = failures.joined(separator: "\n")
        alert.runModal()
    }

    static func export(_ p: DeviceProfile) throws {
        let document = try ProfileLibrary.shared.exportDocument(of: p)
        let panel = NSSavePanel()
        panel.nameFieldStringValue = ProfileLibrary.exportFileName(p.name)
        panel.allowedContentTypes = [.json]
        guard panel.runModal() == .OK, let url = panel.url else { return }
        try document.write(to: url, options: .atomic)
    }
}
#endif
