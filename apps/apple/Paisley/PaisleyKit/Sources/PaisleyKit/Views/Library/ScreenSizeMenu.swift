import SwiftUI

extension DeviceProfile {
    /// The screen the device starts with: the size set in its settings, else its profile's.
    var effectiveScreen: (width: Int, height: Int) {
        let s = DeviceSettings.load(for: self)
        return (s.screenWidth ?? screenWidth, s.screenHeight ?? screenHeight)
    }
}

/// The Screen row of a device's page, which sets the size there: the profile's, a preset or a custom size, for every
/// device (the default device too, which has no Edit page). It is the device's setting (the running window's Settings
/// tab shows the same), used from the next start.
struct ScreenSizeMenu: View {
    let profile: DeviceProfile
    @ObservedObject private var library = ProfileLibrary.shared
    @State private var customizing = false
    @State private var customWidth = 0
    @State private var customHeight = 0

    var body: some View {
        let size = profile.effectiveScreen
        LabeledContent {
            Menu("\(size.width) × \(size.height)") {
                Button(profileLabel) { set(nil) }
                Divider()
                ForEach(HostConstants.screenPresets.indices, id: \.self) { i in
                    let p = HostConstants.screenPresets[i]
                    Button(p.label) { set((p.width, p.height)) }
                }
                Divider()
                Button("Custom…") {
                    customWidth = size.width
                    customHeight = size.height
                    customizing = true
                }
            }
            .menuStyle(.button)
            .fixedSize()
        } label: {
            Label("Screen", systemImage: "rectangle")
        }
        .padding(.vertical, 2)
        .alert("Screen Size", isPresented: $customizing) {
            TextField("Width", value: $customWidth, format: .number)
            TextField("Height", value: $customHeight, format: .number)
            Button("Cancel", role: .cancel) {}
            Button("Set") {
                let r = HostConstants.screenDimensionRange
                set((min(max(customWidth, r.lowerBound), r.upperBound), min(max(customHeight, r.lowerBound), r.upperBound)))
            }
        } message: {
            Text("Width and height in pixels, \(HostConstants.screenDimensionRange.lowerBound) to \(HostConstants.screenDimensionRange.upperBound).")
        }
    }

    private var profileLabel: String {
        let source = profile.isDefaultDevice ? "Default" : "Profile"
        return "\(source) (\(profile.screenWidth) × \(profile.screenHeight))"
    }

    /// Saves the size (nil = the profile's) and redraws the library, whose rows show it.
    private func set(_ size: (Int, Int)?) {
        var s = DeviceSettings.load(for: profile)
        s.screenWidth = size?.0
        s.screenHeight = size?.1
        s.save(for: profile)
        library.objectWillChange.send()
    }
}
