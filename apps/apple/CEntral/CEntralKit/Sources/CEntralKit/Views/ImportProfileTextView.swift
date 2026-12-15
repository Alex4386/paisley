import SwiftUI

/// Profile > Import from Text or Link…: a profile pasted as JSON or as a profile script, or a link to one, saved in the
/// profile library.
struct ImportProfileTextView: View {
    /// Called with the imported profile.
    var imported: (DeviceProfile) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var text = ""
    @State private var error: String?
    @State private var busy = false

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextEditor(text: $text)
                        .font(.system(.caption, design: .monospaced))
                        .frame(minHeight: 220)
                        .autocorrectionDisabled()
                } footer: {
                    Text("A wince-profile.json, a profile script (an ES module whose default export is the profile), or a link to one: a gist, a GitHub file page, or any raw file URL. A script runs when it is imported, and its host DLLs run with the device: import only code you trust.")
                }
                if let error {
                    Text(error).foregroundStyle(.red).textSelection(.enabled)
                }
            }
            .formStyle(.grouped)
            .navigationTitle("Import Profile from Text or Link")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Import", action: importText)
                        .disabled(busy || text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }
        }
        .frame(minWidth: 480, minHeight: 400)
    }

    private func importText() {
        busy = true
        error = nil
        Task { @MainActor in
            defer { busy = false }
            do {
                var source = text
                var name = HostConstants.importedProfileName
                if let url = ProfileLink.url(from: text) {
                    source = try await ProfileLink.fetch(url)
                    name = ProfileLink.name(ofFile: url.lastPathComponent) ?? name
                }
                let p = try ProfileLibrary.shared.importText(source, fallbackName: name)
                // The Mac's import window keeps its state when it is closed.
                text = ""
                dismiss()
                imported(p)
            } catch {
                self.error = error.localizedDescription
            }
        }
    }
}
