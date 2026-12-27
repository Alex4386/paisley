#if os(iOS)
import SwiftUI
import UniformTypeIdentifiers

/// The default device and the imported ones. Import a device folder or archive (wince-profile.json at its root), then
/// tap one to boot it; the default device needs no profile.
public struct ProfileListView: View {
    @ObservedObject private var library = ProfileLibrary.shared
    @State private var picking = false
    @State private var running: EmulatorSession?
    @State private var pendingDelete: DeviceProfile?
    @Environment(\.scenePhase) private var scenePhase

    public init() {}

    public var body: some View {
        NavigationStack {
            List {
                if let name = library.importing {
                    HStack {
                        ProgressView()
                        Text("Importing \(name)…").foregroundStyle(.secondary)
                    }
                }
                Section {
                    let d = DeviceProfile.defaultDevice()
                    Button { running = EmulatorSession(profile: d) } label: { row(d) }
                }
                Section {
                    ForEach(library.profiles) { p in
                        Button { running = EmulatorSession(profile: p) } label: { row(p) }
                            .swipeActions {
                                Button("Delete", role: .destructive) { pendingDelete = p }
                            }
                    }
                } header: {
                    Text("Devices")
                } footer: {
                    if library.profiles.isEmpty {
                        Text("Import a device folder or archive (zip, 7z, tar) with \(HostConstants.profileFileName) at its root, or copy folders into CEntral with the Files app. A folder without a profile, such as a program's package, opens on the default device where it is, without a copy.")
                    }
                }
                if !library.plainFolders.isEmpty {
                    Section {
                        ForEach(library.plainFolders, id: \.self) { folder in
                            Button { open(folder) } label: {
                                Label(folder.lastPathComponent, systemImage: "folder")
                                    .foregroundStyle(.primary)
                            }
                        }
                    } header: {
                        Text("Folders")
                    } footer: {
                        Text("Folders without \(HostConstants.profileFileName) open on the default device, at \(HostConstants.defaultMountPath).")
                    }
                }
                if !library.broken.isEmpty {
                    Section("Not loaded") {
                        ForEach(library.broken) { b in
                            VStack(alignment: .leading) {
                                Text(b.folder.lastPathComponent)
                                Text(b.reason).font(.caption).foregroundStyle(.red)
                            }
                        }
                    }
                }
            }
            .navigationTitle("CEntral")
            .toolbar {
                ToolbarItem(placement: .primaryAction) {
                    Button { picking = true } label: { Label("Import Device", systemImage: "plus") }
                        .disabled(library.importing != nil)
                }
            }
            .refreshable { library.reload() }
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
        .confirmationDialog("Delete \(pendingDelete?.name ?? "")?", isPresented: Binding(get: { pendingDelete != nil }, set: { if !$0 { pendingDelete = nil } }), titleVisibility: .visible) {
            Button("Delete Device Folder", role: .destructive) {
                if let p = pendingDelete { library.delete(p) }
                pendingDelete = nil
            }
        } message: {
            Text("The folder and every file the device saved in it are removed from this iPhone.")
        }
        .fullScreenCover(item: $running) { session in
            RunningView(session: session) { running = nil }
        }
        .onAppear { library.reload() }
        .onChange(of: scenePhase) { if scenePhase == .active { library.reload() } }
    }

    /// A picked or opened item: a device folder or archive is imported into the library; a plain folder (a program's
    /// package, no profile) is not copied, which for a map package of several GB would double it: the default device
    /// mounts it where it is, at \Storage Card, through a bookmark, and boots.
    private func open(_ url: URL) {
        let scoped = url.startAccessingSecurityScopedResource()
        let plain = !ArchiveStore.isArchive(url) && DeviceProfile.profileFile(in: url) == nil
        if scoped { url.stopAccessingSecurityScopedResource() }
        guard plain else {
            library.importFolder(url)
            return
        }
        let session = EmulatorSession(profile: DeviceProfile.defaultDevice())
        session.mount(url, at: HostConstants.defaultMountPath)
        running = session
    }

    private func row(_ p: DeviceProfile) -> some View {
        HStack(spacing: 12) {
            Image(systemName: p.screenWidth >= p.screenHeight ? "rectangle" : "rectangle.portrait")
                .font(.title2)
                .foregroundStyle(.tint)
                .frame(width: 32)
            VStack(alignment: .leading, spacing: 2) {
                Text(p.name).font(.headline).foregroundStyle(.primary)
                Text("\(p.screenWidth) × \(p.screenHeight)  ·  \(p.autorun?.exe ?? (p.isDefaultDevice ? "no profile" : "choose a program"))")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .truncationMode(.middle)
            }
        }
    }
}
#endif
