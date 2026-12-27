import SwiftUI
import UniformTypeIdentifiers

/// "New Device" (UTM's new-VM wizard, on one page): a program's folder, the program to start, the screen, a name, and
/// the hardware the program expects (model string, GPS ports, registry, host DLLs, patches).
/// The folder is mounted at \Storage Card where it is (a bookmark), never copied: map packages run to gigabytes.
/// With `editing` it is the device's "Edit Device" page: the same choices, filled in from the device. The default
/// device is edited too, without a name (it has no profile): its program is the one selected first when it starts.
struct NewDeviceView: View {
    /// The device, once it is saved.
    var onSaved: (DeviceProfile) -> Void
    private let editing: DeviceProfile?
    /// The folder the device had when the page opened (a changed one is mounted in its place).
    private let originalFolder: URL?
    @Environment(\.dismiss) private var dismiss
    @State private var folder: URL?
    @State private var name = ""
    @State private var programs: [String] = []
    @State private var program = ""
    @State private var width = HostConstants.screenPresets[0].width
    @State private var height = HostConstants.screenPresets[0].height
    @State private var hardware = DeviceSettings()
    @State private var scanning = false
    @State private var picking = false
    @State private var error: String?

    init(folder: URL? = nil, onCreated: @escaping (DeviceProfile) -> Void) {
        onSaved = onCreated
        editing = nil
        originalFolder = nil
        _folder = State(initialValue: folder)
    }

    init(editing profile: DeviceProfile, onSaved: @escaping (DeviceProfile) -> Void) {
        self.onSaved = onSaved
        editing = profile
        let folder = ProfileLibrary.storageFolder(of: profile)
        originalFolder = folder
        _folder = State(initialValue: folder)
        _name = State(initialValue: profile.name)
        _program = State(initialValue: (profile.autorun ?? (profile.isDefaultDevice ? StartupChoices.choice(for: profile) : nil))?.exe ?? "")
        let size = profile.effectiveScreen
        _width = State(initialValue: size.width)
        _height = State(initialValue: size.height)
        _hardware = State(initialValue: DeviceSettings.load(for: profile))
    }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    LabeledContent("Folder") {
                        Button(folder?.lastPathComponent ?? "Choose…") { picking = true }
                    }
                } header: {
                    Text("Storage Card")
                } footer: {
                    Text("The folder with the program and its data. It is used where it is, not copied, and appears to the device as \(HostConstants.defaultMountPath).")
                }
                Section("Program") {
                    if scanning {
                        ProgressView()
                    } else if programs.isEmpty && program.isEmpty {
                        Text(folder == nil ? "Choose a folder first." : "No programs (.exe) in this folder.").foregroundStyle(.secondary)
                    } else {
                        Picker(isDefault ? "Selected at Start" : "Start", selection: $program) {
                            Text(isDefault ? "None" : "None (choose at start)").tag("")
                            ForEach(programChoices, id: \.self) { Text(Self.shortName($0)).tag($0) }
                        }
                    }
                }
                Section {
                    if !isDefault {
                        TextField("Name", text: $name, prompt: Text(folder?.lastPathComponent ?? "Name"))
                    }
                    Picker("Screen", selection: preset) {
                        ForEach(HostConstants.screenPresets.indices, id: \.self) { Text(HostConstants.screenPresets[$0].label).tag($0) }
                        Text("Custom").tag(-1)
                    }
                    ScreenSizeFields(width: $width, height: $height)
                } header: {
                    Text("Device")
                } footer: {
                    Text("The screen the program draws on, in pixels. Programs made for one device often expect its exact size.")
                }
                DeviceHardwareSections(settings: $hardware, script: editing?.script)
            }
            .formStyle(.grouped)
            .navigationTitle(editing == nil ? "New Device" : "Edit Device: \(editing?.name ?? "")")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button(editing == nil ? "Create" : "Save") { save() }.disabled(!canSave)
                }
            }
        }
        #if os(macOS)
        // Short enough to fit a small library window (a sheet cannot be taller than its window): the form scrolls.
        .frame(minWidth: 520, minHeight: 360, idealHeight: 560)
        #endif
        .fileImporter(isPresented: $picking, allowedContentTypes: [.folder]) { result in
            if case let .success(url) = result { folder = url }
        }
        .onChange(of: folder, initial: true) { scan() }
        .alert(editing == nil ? "Device Not Created" : "Device Not Changed",
               isPresented: Binding(get: { error != nil }, set: { if !$0 { error = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(error ?? "")
        }
    }

    private var isDefault: Bool { editing?.isDefaultDevice == true }

    private var canSave: Bool {
        let sizeOK = HostConstants.screenDimensionRange.contains(width) && HostConstants.screenDimensionRange.contains(height)
        return sizeOK && !scanning && (folder != nil || editing != nil)
    }

    /// The folder's programs, and the device's own program when the folder (not reachable yet) did not list it.
    private var programChoices: [String] {
        program.isEmpty || programs.contains(program) ? programs : [program] + programs
    }

    /// The preset the size is, or -1 (Custom). Choosing a preset sets the size.
    private var preset: Binding<Int> {
        Binding {
            HostConstants.screenPresets.firstIndex { $0.width == width && $0.height == height } ?? -1
        } set: { i in
            guard HostConstants.screenPresets.indices.contains(i) else { return }
            width = HostConstants.screenPresets[i].width
            height = HostConstants.screenPresets[i].height
        }
    }

    /// "\\Storage Card\\Bin\\App.exe" → "Bin\\App.exe" (the mount point is the same for all).
    static func shortName(_ cePath: String) -> String {
        let prefix = HostConstants.defaultMountPath + "\\"
        return cePath.hasPrefix(prefix) ? String(cePath.dropFirst(prefix.count)) : cePath
    }

    /// Finds the folder's programs. A new device starts the first; a device being edited keeps its own if it is there.
    private func scan() {
        guard let folder else { return }
        scanning = true
        DispatchQueue.global(qos: .userInitiated).async {
            let found = ProfileLibrary.programs(in: folder)
            DispatchQueue.main.async {
                guard folder == self.folder else { return }
                programs = found
                let keep = editing != nil && folder == originalFolder
                if !keep || (!program.isEmpty && !found.isEmpty && !found.contains(program)) { program = found.first ?? "" }
                scanning = false
            }
        }
    }

    private func save() {
        let chosen = program.isEmpty ? nil : program
        do {
            let p: DeviceProfile
            if let editing, editing.isDefaultDevice {
                let changed = folder.map { $0.standardizedFileURL != originalFolder?.standardizedFileURL } ?? false
                try ProfileLibrary.shared.editDefaultDevice(editing, folder: changed ? folder : nil, program: chosen,
                                                            width: width, height: height, hardware: hardware)
                p = editing
            } else if let editing {
                let changed = folder.map { $0.standardizedFileURL != originalFolder?.standardizedFileURL } ?? false
                p = try ProfileLibrary.shared.editDevice(editing, name: name, folder: changed ? folder : nil, program: chosen,
                                                         width: width, height: height, hardware: hardware)
            } else {
                guard let folder else { return }
                p = try ProfileLibrary.shared.createDevice(name: name, folder: folder, program: chosen, width: width, height: height,
                                                           hardware: hardware)
            }
            dismiss()
            onSaved(p)
        } catch {
            self.error = error.localizedDescription
        }
    }
}

/// Width × height of a screen, typed in.
private struct ScreenSizeFields: View {
    @Binding var width: Int
    @Binding var height: Int

    var body: some View {
        LabeledContent("Size") {
            HStack(spacing: 6) {
                field("Width", $width)
                Text("×").foregroundStyle(.secondary)
                field("Height", $height)
            }
            #if os(iOS)
            // A tap puts the caret before the digits: select them, so typing replaces the size.
            .onReceive(NotificationCenter.default.publisher(for: UITextField.textDidBeginEditingNotification)) { note in
                guard let field = note.object as? UITextField, field.keyboardType == .numberPad else { return }
                DispatchQueue.main.async { field.selectAll(nil) }
            }
            #endif
        }
    }

    /// A plain text field (digits only): typed text reaches the size at once, with no number formatter to commit.
    private func field(_ title: String, _ value: Binding<Int>) -> some View {
        let text = Binding<String> {
            String(value.wrappedValue)
        } set: { typed in
            value.wrappedValue = Int(typed.filter(\.isNumber)) ?? 0
        }
        return TextField(title, text: text, prompt: Text(title))
            .labelsHidden()
            .accessibilityLabel(title)
            .multilineTextAlignment(.trailing)
            .frame(width: 64)
            #if os(iOS)
            .keyboardType(.numberPad)
            #endif
    }
}
