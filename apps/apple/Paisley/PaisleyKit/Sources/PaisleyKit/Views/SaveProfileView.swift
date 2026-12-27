import SwiftUI

/// Profile > Save Current As… and Export Current…: the device's setup as a profile, with its name and the program to
/// start.
struct SaveProfileView: View {
    enum Mode: String, Identifiable {
        case save, export
        var id: String { rawValue }
    }

    @ObservedObject var session: EmulatorSession
    let mode: Mode
    /// Export: the document and its file name, for the system's exporter once this sheet is gone.
    var export: (Data, String) -> Void
    @ObservedObject private var library = ProfileLibrary.shared
    @Environment(\.dismiss) private var dismiss
    @State private var name = ""
    @State private var exe = ""
    @State private var args = ""
    @State private var error: String?

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Name", text: $name, prompt: Text("My device"))
                } footer: {
                    if mode == .save && library.profiles.contains(where: { $0.name.caseInsensitiveCompare(trimmedName) == .orderedSame }) {
                        Text("Replaces the saved profile with this name.")
                    }
                }
                Section {
                    TextField("Program", text: $exe, prompt: Text("\\Storage Card\\App.exe"))
                    TextField("Arguments", text: $args)
                } header: {
                    Text("Start Program (Optional)")
                } footer: {
                    if !exeIsValid { Text("A program is a CE path: it starts with a backslash.").foregroundStyle(.red) }
                }
                Section {
                    ForEach(session.currentMounts, id: \.cePath) { m in
                        LabeledContent(m.cePath, value: m.source.label).lineLimit(1)
                    }
                } header: {
                    Text("Mounts")
                } footer: {
                    Text("Saved with this device's screen, registry, GPS, DLL and patch settings. Folders and archives are saved by their place on this device.")
                }
                if let error { Text(error).foregroundStyle(.red) }
            }
            .formStyle(.grouped)
            .navigationTitle(mode == .save ? "Save Profile" : "Export Profile")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button(mode == .save ? "Save" : "Export…", action: finish)
                        .disabled(trimmedName.isEmpty || !exeIsValid)
                }
            }
        }
        .frame(minWidth: 440, minHeight: 420)
        .onAppear {
            name = session.profile.name
            exe = session.suggestedAutorun?.exe ?? ""
            args = session.suggestedAutorun?.args ?? ""
        }
    }

    private var trimmedName: String { name.trimmingCharacters(in: .whitespaces) }
    private var trimmedExe: String { exe.trimmingCharacters(in: .whitespaces) }
    private var exeIsValid: Bool { trimmedExe.isEmpty || trimmedExe.hasPrefix("\\") }

    private func finish() {
        let autorun = trimmedExe.isEmpty ? nil : DeviceProfile.Autorun(exe: trimmedExe, args: args.trimmingCharacters(in: .whitespaces))
        let document = session.currentProfileDocument(name: trimmedName, autorun: autorun)
        guard mode == .save else {
            dismiss()
            export(document, ProfileLibrary.exportFileName(trimmedName))
            return
        }
        do {
            try library.save(name: trimmedName, document: document)
            dismiss()
        } catch {
            self.error = error.localizedDescription
        }
    }
}

extension DeviceProfile.Mount.Source {
    /// The folder, archive or URL, for lists.
    var label: String {
        switch self {
        case let .folder(u), let .archive(u): return u.path
        case let .remote(u): return u.absoluteString
        case .ask: return "Asked for"
        }
    }
}
