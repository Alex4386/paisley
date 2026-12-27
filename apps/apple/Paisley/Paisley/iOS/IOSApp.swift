#if os(iOS)
import PaisleyKit
import SwiftUI

/// iOS entry point: the device list; choosing a device boots it full screen.
@main
struct PaisleyApp: App {
    @UIApplicationDelegateAdaptor(OrientationDelegate.self) private var orientation

    var body: some Scene {
        WindowGroup {
            ProfileListView()
        }
    }
}
#endif
