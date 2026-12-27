#if os(macOS)
import PaisleyKit
import SwiftUI

/// macOS entry point: the device library (as UTM's main window), and one window per running device. Device windows
/// use the system title bar hidden into the content, as QuickTime Player's do; the menu bar carries the device commands.
@main
struct PaisleyApp: App {
    @NSApplicationDelegateAdaptor(PaisleyAppDelegate.self) private var delegate

    var body: some Scene {
        // First, so it is the window the app opens with.
        Window("Paisley", id: ProfileWindows.library) { LibraryWindow() }
            .defaultSize(width: 860, height: 560)
            .commands {
                DeviceCommands()
                UpdateCommands()
            }

        WindowGroup("Device", for: DeviceRef.self) { $ref in
            DeviceWindow(ref: ref ?? .defaultDevice).id(ref)
        }
        .windowStyle(.hiddenTitleBar)
        .windowResizability(.contentMinSize)

        Window("Import Profile", id: ProfileWindows.importText) { ImportProfileWindow() }
            .windowResizability(.contentMinSize)

        Window("Software Update", id: UpdateWindow.id) { UpdateView() }
            .windowResizability(.contentSize)
    }
}
#endif
