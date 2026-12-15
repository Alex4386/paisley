#if os(macOS)
import AppKit
import SwiftUI

/// The windows that belong to no device (CEntralApp declares them).
public enum ProfileWindows {
    public static let library = "profiles"
    public static let importText = "import-profile"
}

/// Profile > Manage Profiles…: the saved profiles (open, rename, export, delete, edit their mounts).
public struct ProfilesWindow: View {
    @ObservedObject private var library = ProfileLibrary.shared
    @Environment(\.openWindow) private var openWindow
    @State private var renaming: DeviceProfile?
    @State private var newName = ""
    @State private var deleting: DeviceProfile?
    @State private var error: String?

    public init() {}

    public var body: some View {
        List {
            ForEach(library.profiles) { row($0) }
            if !library.broken.isEmpty {
                Section("Not Loaded") {
                    ForEach(library.broken) { b in
                        LabeledContent {
                            Button("Show in Finder") { NSWorkspace.shared.activateFileViewerSelecting([b.folder]) }
                        } label: {
                            Text(b.folder.lastPathComponent)
                            Text(b.reason)
                        }
                    }
                }
            }
        }
        .overlay {
            if library.profiles.isEmpty && library.broken.isEmpty {
                ContentUnavailableView("No Saved Profiles", systemImage: "books.vertical",
                                       description: Text("Save a device's current setup, or import a profile."))
            }
        }
        .toolbar {
            Button("Import from File…", systemImage: "square.and.arrow.down") { ProfileFiles.importFromFile(openWindow) }
            Button("Import from Text or Link…", systemImage: "doc.on.clipboard") { openWindow(id: ProfileWindows.importText) }
        }
        .frame(minWidth: 480, minHeight: 320)
        .notRestored()
        .onAppear { library.reload() }
        .alert("Rename Profile", isPresented: Binding(get: { renaming != nil }, set: { if !$0 { renaming = nil } })) {
            TextField("Name", text: $newName)
            Button("Rename") { if let p = renaming { attempt { try library.rename(p, to: newName) } } }
            Button("Cancel", role: .cancel) {}
        }
        .confirmationDialog("Delete \(deleting?.name ?? "")?", isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } })) {
            Button("Delete", role: .destructive) { if let p = deleting { library.delete(p) } }
        } message: {
            Text("The profile and everything in its folder in the library are removed. Folders and archives it mounts from elsewhere stay.")
        }
        .alert("Profile Not Changed", isPresented: Binding(get: { error != nil }, set: { if !$0 { error = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(error ?? "")
        }
    }

    private func row(_ p: DeviceProfile) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack {
                Text(p.name).font(.headline).lineLimit(1)
                Spacer()
                Button("Open") { openWindow(value: DeviceRef.path(p.folderURL.path)) }
                Menu {
                    Button("Rename…") {
                        newName = p.name
                        renaming = p
                    }
                    Button("Export…") { attempt { try ProfileFiles.export(p) } }
                    Button("Show in Finder") { NSWorkspace.shared.activateFileViewerSelecting([p.folderURL]) }
                    Divider()
                    Button("Delete…", role: .destructive) { deleting = p }
                } label: {
                    Label("More", systemImage: "ellipsis.circle").labelStyle(.iconOnly)
                }
                .menuStyle(.borderlessButton)
                .menuIndicator(.hidden)
                .fixedSize()
            }
            Text(p.facts.joined(separator: " · ")).font(.caption).foregroundStyle(.secondary)
            ForEach(p.mounts, id: \.cePath) { mountRow($0, of: p) }
            if let a = p.autorun {
                Label("\(a.exe) \(a.args)", systemImage: "play.fill").font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
            }
        }
        .padding(.vertical, 4)
    }

    private func mountRow(_ m: DeviceProfile.Mount, of p: DeviceProfile) -> some View {
        HStack {
            Label("\(m.cePath)  \(m.source.label)", systemImage: "externaldrive").lineLimit(1).truncationMode(.middle)
                .help(m.source.label)
            Spacer()
            Menu {
                if m.source != .ask {
                    Button("Ask for a Folder or Archive Instead") {
                        setMounts(p.mounts.map { $0.cePath == m.cePath ? .init(cePath: m.cePath, source: .ask) : $0 }, of: p)
                    }
                }
                Button("Remove Mount", role: .destructive) { setMounts(p.mounts.filter { $0.cePath != m.cePath }, of: p) }
            } label: {
                Label("Mount \(m.cePath)", systemImage: "ellipsis").labelStyle(.iconOnly)
            }
            .menuStyle(.borderlessButton)
            .menuIndicator(.hidden)
            .fixedSize()
        }
        .font(.caption)
        .foregroundStyle(.secondary)
    }

    private func setMounts(_ mounts: [DeviceProfile.Mount], of p: DeviceProfile) {
        attempt { try library.setMounts(mounts, of: p) }
    }

    private func attempt(_ work: () throws -> Void) {
        do { try work() } catch { self.error = error.localizedDescription }
    }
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
