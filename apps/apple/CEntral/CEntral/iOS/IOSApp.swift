#if os(iOS)
import CEntralKit
import SwiftUI

/// iOS entry point: the device list; choosing a device boots it full screen.
@main
struct CEntralApp: App {
    @UIApplicationDelegateAdaptor(OrientationDelegate.self) private var orientation

    var body: some Scene {
        WindowGroup {
            ProfileListView()
        }
    }
}
#endif
