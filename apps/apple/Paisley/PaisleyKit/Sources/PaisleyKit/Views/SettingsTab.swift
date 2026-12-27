import SwiftUI
import UniformTypeIdentifiers

/// A device's settings (the browser shell's Settings panel): screen, device model, GPS outputs, registry seed, host
/// DLLs, binary patches and debugging. They start as the profile's and apply when the next program starts.
struct SettingsTab: View {
    @ObservedObject var session: EmulatorSession

    var body: some View {
        Form {
            if session.phase.isActive {
                Label("Changes apply when the next program starts.", systemImage: "exclamationmark.triangle")
                    .foregroundStyle(.secondary)
            }
            Section("Screen") { ScreenSizePicker(session: session) }
            Section {
                TextField("OEM Info", text: $session.settings.oemInfo, prompt: Text("Windows CE Device"))
            } header: {
                Text("Device Model")
            } footer: {
                Text("The OEM info string programs read with SystemParametersInfo(SPI_GETOEMINFO). Empty = default.")
            }
            Section {
                GpsOutputsEditor(outputs: $session.settings.gpsOutputs)
                Toggle("Provide gpsapi.dll (GPS Intermediate Driver)", isOn: $session.settings.gpsApi)
            } header: {
                Text("GPS Outputs")
            } footer: {
                Text("Serial devices that carry the position, each in its own protocol.")
            }
            Section {
                RegistrySeedEditor(text: $session.settings.registrySeedText)
            } header: {
                Text("Registry Seed")
            } footer: {
                Text("Values created in the registry before a program starts.")
            }
            Section {
                HostDllsEditor(text: $session.settings.hostDllsText, script: session.profile.script)
            } header: {
                Text("Host DLLs")
            } footer: {
                Text("DLLs the device has that are not part of Windows CE: the DLL file itself, or a JavaScript/WebAssembly plugin implementing its exports (stream drivers load through RegisterDevice).")
            }
            Section {
                PatchesEditor(text: $session.settings.patchesText)
            } header: {
                Text("Binary Patches")
            } footer: {
                Text("Bytes written into an EXE or DLL as it loads (the files themselves are not changed). A profile can carry them.")
            }
            Section("Debugging") {
                Toggle("Trace every API call (very slow; set the log to Debug)", isOn: $session.settings.traceApi)
            }
            Section {
                Button("Revert to Profile") { session.settings = DeviceSettings.fromProfile(session.profile) }
            } footer: {
                Text("Takes the settings of \(session.profile.name) again.")
            }
        }
        .formStyle(.grouped)
    }
}

/// The screen size: the profile's, the browser's presets, or a custom size.
struct ScreenSizePicker: View {
    @ObservedObject var session: EmulatorSession
    @State private var customWidth = HostConstants.defaultScreenWidth
    @State private var customHeight = HostConstants.defaultScreenHeight

    private enum Choice: Hashable {
        case profile
        case preset(Int)
        case custom
    }

    var body: some View {
        Picker("Resolution", selection: choice) {
            Text("Profile (\(session.profile.screenWidth) × \(session.profile.screenHeight))").tag(Choice.profile)
            ForEach(HostConstants.screenPresets.indices, id: \.self) { i in
                let p = HostConstants.screenPresets[i]
                Text(p.label).tag(Choice.preset(i))
            }
            Text("Custom").tag(Choice.custom)
        }
        if choice.wrappedValue == .custom {
            LabeledContent("Width") {
                TextField("Width", value: $customWidth, format: .number).labelsHidden()
                    .onSubmit(applyCustom)
            }
            LabeledContent("Height") {
                TextField("Height", value: $customHeight, format: .number).labelsHidden()
                    .onSubmit(applyCustom)
            }
        }
    }

    private func applyCustom() {
        let r = HostConstants.screenDimensionRange
        customWidth = min(max(customWidth, r.lowerBound), r.upperBound)
        customHeight = min(max(customHeight, r.lowerBound), r.upperBound)
        session.settings.screenWidth = customWidth
        session.settings.screenHeight = customHeight
    }

    private var choice: Binding<Choice> {
        Binding(get: {
            guard let w = session.settings.screenWidth, let h = session.settings.screenHeight else { return .profile }
            if let i = HostConstants.screenPresets.firstIndex(where: { $0.width == w && $0.height == h }) { return .preset(i) }
            return .custom
        }, set: { c in
            switch c {
            case .profile:
                session.settings.screenWidth = nil
                session.settings.screenHeight = nil
            case let .preset(i):
                session.settings.screenWidth = HostConstants.screenPresets[i].width
                session.settings.screenHeight = HostConstants.screenPresets[i].height
            case .custom:
                customWidth = session.settings.screenWidth ?? session.profile.screenWidth
                customHeight = session.settings.screenHeight ?? session.profile.screenHeight
                applyCustom()
            }
        })
    }
}

/// A list section's JSON, shown on demand, with the emulator's verdict on it.
struct JsonSection: View {
    let key: String
    @Binding var text: String
    @State private var open = false

    var body: some View {
        if let problem = DeviceSettings.problem(key: key, text: text) {
            Label("Invalid, not used: \(problem)", systemImage: "exclamationmark.octagon")
                .foregroundStyle(.red)
                .font(.callout)
        }
        DisclosureGroup("JSON", isExpanded: $open) {
            TextEditor(text: $text)
                .font(.system(.caption, design: .monospaced))
                .frame(minHeight: 120)
                .autocorrectionDisabled()
        }
    }
}
