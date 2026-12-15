#if os(macOS)
import CEntralKit
import SwiftUI

/// macOS entry point: one window per device, opened on the default device (no profile needed). The windows use the
/// system title bar hidden into the content, as QuickTime Player's do; the menu bar carries the device commands.
@main
struct CEntralApp: App {
    @NSApplicationDelegateAdaptor(CEntralAppDelegate.self) private var delegate

    var body: some Scene {
        WindowGroup("Device", for: DeviceRef.self) { $ref in
            // A window can be made with the default device before it gets its own (seen when windows are restored).
            DeviceWindow(ref: ref).id(ref)
        } defaultValue: {
            .defaultDevice
        }
        .windowStyle(.hiddenTitleBar)
        .windowResizability(.contentMinSize)
        .commands { DeviceCommands() }

        Window("Profiles", id: ProfileWindows.library) { ProfilesWindow() }
        Window("Import Profile", id: ProfileWindows.importText) { ImportProfileWindow() }
            .windowResizability(.contentMinSize)
    }
}
#endif
