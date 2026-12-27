#if os(iOS)
import UIKit

/// Which interface orientations are allowed right now: any in the device list, the screen's own while running.
public final class OrientationDelegate: NSObject, UIApplicationDelegate {
    static var mask: UIInterfaceOrientationMask = .all

    override public init() { super.init() }

    public func application(_ application: UIApplication, supportedInterfaceOrientationsFor window: UIWindow?) -> UIInterfaceOrientationMask {
        Self.mask
    }

    /// Allows `mask` and turns the interface to `preferred` (e.g. landscape right when a landscape device boots).
    static func lock(_ mask: UIInterfaceOrientationMask, preferred: UIInterfaceOrientationMask? = nil) {
        Self.mask = mask
        for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
            scene.windows.first?.rootViewController?.setNeedsUpdateOfSupportedInterfaceOrientations()
            scene.requestGeometryUpdate(.iOS(interfaceOrientations: preferred ?? mask)) { _ in }
            if preferred != nil {
                // After turning, let the user flip to the other side of the same orientation.
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) {
                    scene.windows.first?.rootViewController?.setNeedsUpdateOfSupportedInterfaceOrientations()
                }
            }
        }
    }
}
#endif
