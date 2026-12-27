#if os(macOS)
import AppKit
import SwiftUI

/// Paisley's main window, as UTM's: the device library. Starting a device opens its own window (or brings it forward
/// when it is open).
public struct LibraryWindow: View {
    @Environment(\.openWindow) private var openWindow
    @State private var creating: NewDeviceRequest?
    @ObservedObject private var requests = DeviceOpenRequests.shared

    public init() {}

    public var body: some View {
        DeviceLibraryView(creating: $creating, start: { p in
            openWindow(value: p.isDefaultDevice ? DeviceRef.defaultDevice : DeviceRef.path(p.folderURL.path))
        }) {
            Button("Open Device Folder or Archive…", systemImage: "folder") { DeviceOpenRequests.shared.open(DeviceOpenPanel.run()) }
            Button("Import Profile from File…", systemImage: "square.and.arrow.down") { ProfileFiles.importFromFile(openWindow) }
            Button("Import Profile from Text or Link…", systemImage: "doc.on.clipboard") { openWindow(id: ProfileWindows.importText) }
        }
        .frame(minWidth: 640, minHeight: 400)
        // A program's folder opened from the Finder: make a device from it.
        .onChange(of: requests.newDeviceFolder, initial: true) {
            guard let folder = requests.newDeviceFolder else { return }
            requests.newDeviceFolder = nil
            creating = NewDeviceRequest(folder: folder)
        }
    }
}
#endif
