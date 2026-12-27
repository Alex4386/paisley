#if os(iOS)
import SwiftUI
import UniformTypeIdentifiers

/// The iOS app's root: the device library (DeviceLibraryView). Starting a device boots it full screen. Besides New
/// Device, + imports a device folder or archive (wince-profile.json at its root) into the library; a picked or opened
/// folder without a profile, such as a program's package, goes to New Device instead and stays where it is.
public struct ProfileListView: View {
    @ObservedObject private var library = ProfileLibrary.shared
    @State private var picking = false
    @State private var creating: NewDeviceRequest?
    @State private var running: EmulatorSession?
    @Environment(\.scenePhase) private var scenePhase

    public init() {}

    public var body: some View {
        DeviceLibraryView(creating: $creating, start: { running = EmulatorSession(profile: $0) }) {
            Button("Import Device Folder or Archive…", systemImage: "square.and.arrow.down") { picking = true }
        }
        .fileImporter(isPresented: $picking, allowedContentTypes: [.folder] + ArchiveStore.contentTypes) { result in
            if case let .success(url) = result { open(url) }
        }
        .onOpenURL { url in
            // Device folders and archives; a bare profile file has no device files to import with it.
            let profileFile = HostConstants.profileScriptExtensions.union(["json"]).contains(url.pathExtension.lowercased())
            if url.isFileURL && !profileFile { open(url) }
        }
        .alert("Import", isPresented: Binding(get: { library.importError != nil }, set: { if !$0 { library.importError = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(library.importError ?? "")
        }
        .fullScreenCover(item: $running) { session in
            RunningView(session: session) { running = nil }
        }
        .onChange(of: scenePhase) { if scenePhase == .active { library.reload() } }
        .onAppear { LibraryWatcher.shared.start() }
    }

    /// A picked or opened item: a device folder or archive is imported into the library; a plain folder (a program's
    /// package, no profile) is not copied, which for a map package of several GB would double it: New Device makes a
    /// device that mounts it where it is.
    private func open(_ url: URL) {
        let scoped = url.startAccessingSecurityScopedResource()
        let plain = !ArchiveStore.isArchive(url) && DeviceProfile.profileFile(in: url) == nil
        if scoped { url.stopAccessingSecurityScopedResource() }
        if plain { creating = NewDeviceRequest(folder: url) } else { library.importFolder(url) }
    }
}
#endif
