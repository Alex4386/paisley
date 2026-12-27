import SwiftUI

/// A device in the library, as UTM shows a VM: its last screen with a big start button, and what it is made of.
struct DeviceDetailView: View {
    private let given: DeviceProfile
    /// Boots the device (a window on macOS, full screen on iOS).
    var start: (DeviceProfile) -> Void
    @ObservedObject private var screenshots = DeviceScreenshots.shared
    @ObservedObject private var library = ProfileLibrary.shared
    @State private var editing = false
    @State private var deleting = false
    @State private var error: String?

    init(profile: DeviceProfile, start: @escaping (DeviceProfile) -> Void) {
        given = profile
        self.start = start
    }

    /// The device as the library has it now: profiles are equal by id, so an edited one would not redraw the page.
    private var profile: DeviceProfile { library.profiles.first { $0.id == given.id } ?? given }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                preview
                facts
            }
            .padding()
            .frame(maxWidth: HostConstants.libraryDetailMaxWidth)
            .frame(maxWidth: .infinity)
        }
        .navigationTitle(profile.name)
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button("Start", systemImage: "play.fill") { start(profile) }
            }
            if library.contains(profile) {
                ToolbarItem(placement: .primaryAction) {
                    Button("Edit", systemImage: "slider.horizontal.3") { editing = true }
                }
                ToolbarItem(placement: .secondaryAction) {
                    Menu("More", systemImage: "ellipsis.circle") {
                        Button("Edit…", systemImage: "pencil") { editing = true }
                        #if os(macOS)
                        Button("Export…", systemImage: "square.and.arrow.up") { attempt { try ProfileFiles.export(profile) } }
                        Button("Show in Finder", systemImage: "folder") { NSWorkspace.shared.activateFileViewerSelecting([profile.folderURL]) }
                        #endif
                        Divider()
                        Button("Delete…", systemImage: "trash", role: .destructive) { deleting = true }
                    }
                }
            }
        }
        .sheet(isPresented: $editing) { NewDeviceView(editing: profile) { _ in } }
        .confirmationDialog("Delete \(profile.name)?", isPresented: $deleting, titleVisibility: .visible) {
            Button("Delete", role: .destructive) { library.delete(profile) }
        } message: {
            Text("The device's profile and what it saved in the library are removed. Folders and archives it mounts from elsewhere stay.")
        }
        .alert("Device Not Changed", isPresented: Binding(get: { error != nil }, set: { if !$0 { error = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(error ?? "")
        }
    }

    /// The last screen (or an empty screen of the right shape) with a start button over it.
    private var preview: some View {
        let ratio = CGFloat(profile.screenWidth) / CGFloat(max(profile.screenHeight, 1))
        let shape = RoundedRectangle(cornerRadius: 12)
        return Button { start(profile) } label: {
            ZStack {
                Rectangle().fill(Color.black)
                lastScreen
                playIcon
            }
            .aspectRatio(ratio, contentMode: .fit)
            .clipShape(shape)
            .contentShape(shape)
        }
        .buttonStyle(.plain)
        .frame(maxHeight: HostConstants.libraryPreviewMaxHeight)
        .frame(maxWidth: .infinity)
        .accessibilityLabel("Start \(profile.name)")
    }

    @ViewBuilder
    private var lastScreen: some View {
        if let image = screenshots.image(for: profile) {
            Image(decorative: image, scale: 1)
                .resizable()
                .interpolation(.none)
                .aspectRatio(contentMode: .fit)
                .opacity(0.75)
        }
    }

    private var playIcon: some View {
        Image(systemName: "play.circle.fill")
            .font(.system(size: 64))
            .symbolRenderingMode(.palette)
            .foregroundStyle(Color.white, Color.black.opacity(0.5))
            .shadow(radius: 8)
    }

    private var facts: some View {
        VStack(alignment: .leading, spacing: 8) {
            row("Screen", systemImage: "rectangle", "\(profile.screenWidth) × \(profile.screenHeight)")
            row("Program", systemImage: "app", profile.autorun.map { EmulatorSession.fileName($0.exe) } ?? "Chosen at start")
            ForEach(profile.allMounts, id: \.cePath) { m in
                row(m.cePath, systemImage: "externaldrive", mountLabel(m))
            }
            let extra = Array(profile.facts.dropFirst())
            if !extra.isEmpty { row("Profile", systemImage: "slider.horizontal.3", extra.joined(separator: ", ")) }
        }
    }

    private func row(_ title: String, systemImage: String, _ value: String) -> some View {
        LabeledContent {
            Text(value).lineLimit(2).truncationMode(.middle).multilineTextAlignment(.trailing)
        } label: {
            Label(title, systemImage: systemImage)
        }
        .padding(.vertical, 2)
    }

    /// What is mounted at a mount point: the folder picked for it, the profile's own, or nothing yet.
    private func mountLabel(_ m: DeviceProfile.Mount) -> String {
        if let url = MountChoices.url(for: profile, cePath: m.cePath) { return url.lastPathComponent }
        if m.source == .ask || m.missingPath != nil { return "Chosen at start" }
        return m.source.label
    }

    private func attempt(_ work: () throws -> Void) {
        do { try work() } catch { self.error = error.localizedDescription }
    }
}
