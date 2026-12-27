import SwiftUI

/// The New Device sheet, for a folder already known or not.
struct NewDeviceRequest: Identifiable {
    let id = UUID()
    var folder: URL?
}

/// The device library, as UTM's main window: the devices in a sidebar with their last screens, the chosen one's page
/// beside it, and + to make a new device from a program's folder. On an iPhone it collapses to a list that pushes the
/// device's page. `start` boots a device; `importItems` are the platform's other ways to add one (the + menu).
struct DeviceLibraryView<ImportItems: View>: View {
    var start: (DeviceProfile) -> Void
    var importItems: () -> ImportItems
    @ObservedObject private var library = ProfileLibrary.shared
    @ObservedObject private var screenshots = DeviceScreenshots.shared
    /// The New Device sheet; the platform opens it too (for a folder opened from elsewhere).
    @Binding var creating: NewDeviceRequest?
    @State private var selection: DeviceProfile?
    @State private var editing: DeviceProfile?
    /// The chosen device, kept between launches (by its id).
    @AppStorage(HostConstants.librarySelectionKey) private var selectedID = ""
    private let defaultDevice = DeviceProfile.defaultDevice()

    init(creating: Binding<NewDeviceRequest?>, start: @escaping (DeviceProfile) -> Void,
         @ViewBuilder importItems: @escaping () -> ImportItems) {
        _creating = creating
        self.start = start
        self.importItems = importItems
    }

    var body: some View {
        NavigationSplitView {
            List(selection: $selection) {
                if let name = library.importing {
                    Label { Text("Importing \(name)…") } icon: { ProgressView() }.foregroundStyle(.secondary)
                }
                Section("Devices") {
                    ForEach(library.profiles) { p in
                        row(p).tag(p).contextMenu {
                            Button("Start", systemImage: "play.fill") { start(p) }
                            Button("Edit Device…", systemImage: "slider.horizontal.3") { editing = p }
                        }
                    }
                    row(defaultDevice).tag(defaultDevice).contextMenu {
                        Button("Start", systemImage: "play.fill") { start(defaultDevice) }
                        Button("Edit Device…", systemImage: "slider.horizontal.3") { editing = defaultDevice }
                    }
                    if library.profiles.isEmpty {
                        Text("Make a device from a program's folder with +: Paisley finds its programs and starts the one you choose. The folder stays where it is.")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .selectionDisabled()
                    }
                }
                if !unusedFolders.isEmpty {
                    Section {
                        ForEach(unusedFolders, id: \.self) { folder in
                            Button { creating = NewDeviceRequest(folder: folder) } label: {
                                Label(folder.lastPathComponent, systemImage: "folder.badge.plus")
                            }
                        }
                    } header: {
                        Text("Folders")
                    } footer: {
                        Text("Folders without \(HostConstants.profileFileName). Choose one to make a device from it.")
                    }
                }
                if !library.broken.isEmpty {
                    Section("Not Loaded") {
                        ForEach(library.broken) { b in
                            VStack(alignment: .leading) {
                                Text(b.folder.lastPathComponent)
                                Text(b.reason).font(.caption).foregroundStyle(.red)
                            }
                        }
                    }
                }
            }
            .navigationTitle("Paisley")
            #if os(macOS)
            .navigationSplitViewColumnWidth(min: 220, ideal: 260)
            #endif
            .toolbar {
                ToolbarItem(placement: .primaryAction) {
                    Menu {
                        Button("New Device from Folder…", systemImage: "folder.badge.plus") { creating = NewDeviceRequest() }
                        Divider()
                        importItems()
                    } label: {
                        Label("Add Device", systemImage: "plus")
                    } primaryAction: {
                        creating = NewDeviceRequest()
                    }
                    .disabled(library.importing != nil)
                }
            }
        } detail: {
            if let selected = current {
                DeviceDetailView(profile: selected, start: start).id(selected.id)
            } else {
                ContentUnavailableView {
                    Label("No Device Selected", systemImage: "rectangle.on.rectangle")
                } description: {
                    Text("Choose a device, or make one from a program's folder.")
                } actions: {
                    Button("New Device…") { creating = NewDeviceRequest() }
                }
            }
        }
        .sheet(item: $creating) { request in
            NewDeviceView(folder: request.folder) { selection = $0 }
        }
        .sheet(item: $editing) { p in
            NewDeviceView(editing: p) { selection = $0 }
        }
        .onChange(of: library.profiles) {
            // A deleted device leaves the page.
            if let s = selection, !s.isDefaultDevice, !library.profiles.contains(s) { selection = nil }
        }
        .onChange(of: selection) { selectedID = selection?.id ?? "" }
        .onAppear {
            library.reload()
            // On a Mac the page beside the list shows it again; an iPhone opens on the list.
            #if os(macOS)
            if selection == nil, !selectedID.isEmpty {
                selection = library.profiles.first { $0.id == selectedID } ?? (defaultDevice.id == selectedID ? defaultDevice : nil)
            }
            #endif
        }
    }

    /// Program folders in the library that no device uses yet.
    private var unusedFolders: [URL] {
        let used = Set(library.profiles.compactMap { ProfileLibrary.storageFolder(of: $0)?.resolvingSymlinksInPath().path })
        return library.plainFolders.filter { !used.contains($0.resolvingSymlinksInPath().path) }
    }

    /// The selected device as the library has it now (renamed, edited).
    private var current: DeviceProfile? {
        guard let selection else { return nil }
        return library.profiles.first { $0.id == selection.id } ?? (selection.isDefaultDevice ? selection : nil)
    }

    private func row(_ p: DeviceProfile) -> some View {
        HStack(spacing: 10) {
            thumbnail(p)
            VStack(alignment: .leading, spacing: 2) {
                Text(p.name).font(.headline).lineLimit(1)
                Text(subtitle(p)).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
            }
        }
        .padding(.vertical, 2)
    }

    private func subtitle(_ p: DeviceProfile) -> String {
        let program = p.autorun.map { EmulatorSession.fileName($0.exe) } ?? (p.isDefaultDevice ? "No profile" : "No program")
        let size = p.effectiveScreen
        return "\(size.width) × \(size.height) · \(program)"
    }

    /// The device's last screen, or the shape of its screen.
    private func thumbnail(_ p: DeviceProfile) -> some View {
        let size = HostConstants.libraryThumbnailWidth
        let screen = p.effectiveScreen
        let w = CGFloat(screen.width), h = CGFloat(max(screen.height, 1))
        return ZStack {
            RoundedRectangle(cornerRadius: 4).fill(.black)
            if let image = screenshots.image(for: p) {
                Image(decorative: image, scale: 1).resizable().interpolation(.medium).aspectRatio(contentMode: .fit)
            } else {
                Image(systemName: p.isDefaultDevice ? "rectangle.dashed" : "play.fill").foregroundStyle(.secondary)
            }
        }
        .frame(width: w >= h ? size : size * w / h, height: w >= h ? size * h / w : size)
        .clipShape(RoundedRectangle(cornerRadius: 4))
        .frame(width: size, height: size)
    }
}
