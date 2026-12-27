import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

/// The last screen of each device, shown in the library as UTM shows a stopped VM's display. Kept as PNG files in
/// Application Support (never in the device's own folders), keyed by the profile's storage key. Main thread.
final class DeviceScreenshots: ObservableObject {
    static let shared = DeviceScreenshots()

    /// Bumped whenever a screenshot is written or removed, so the library redraws.
    @Published private(set) var revision = 0

    private static let folder: URL = {
        let url = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("Paisley/\(HostConstants.screenshotsFolder)", isDirectory: true)
        try? FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        return url
    }()

    private func url(for p: DeviceProfile) -> URL {
        Self.folder.appendingPathComponent("\(p.storageKey).png")
    }

    /// The device's last screen, if it has run.
    func image(for p: DeviceProfile) -> CGImage? {
        _ = revision
        guard let src = CGImageSourceCreateWithURL(url(for: p) as CFURL, nil) else { return nil }
        return CGImageSourceCreateImageAtIndex(src, 0, nil)
    }

    func save(_ image: CGImage, for p: DeviceProfile) {
        guard let dest = CGImageDestinationCreateWithURL(url(for: p) as CFURL, UTType.png.identifier as CFString, 1, nil) else { return }
        CGImageDestinationAddImage(dest, image, nil)
        if CGImageDestinationFinalize(dest) { revision += 1 }
    }

    func remove(for p: DeviceProfile) {
        try? FileManager.default.removeItem(at: url(for: p))
        revision += 1
    }
}
