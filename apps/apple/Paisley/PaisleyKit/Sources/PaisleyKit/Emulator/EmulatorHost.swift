import CoreGraphics
import Foundation

/// Everything a running emulator asks of its host (the WcePlatform services of wince.h). Its methods run on the
/// emulator thread; screen frames and notifications are forwarded to the main thread through the closures.
final class EmulatorHost {
    let fs = HostFileSystem()
    let fonts = FontRasterizer()
    let audio = AudioOutput()
    let store: KeyValueStore
    let logs: LogBuffer
    /// Plugin host DLLs of the running process (emulator thread).
    var hostDlls: HostDllRuntime?

    /// A new screen frame (main thread).
    var onFrame: ((CGImage) -> Void)?
    /// A UI notification from the emulator: the parsed `emit` JSON (main thread).
    var onEvent: (([String: Any]) -> Void)?

    private let clockOrigin = DispatchTime.now().uptimeNanoseconds
    private let frameLock = NSLock()
    private var pendingFrame: CGImage?
    private var frameScheduled = false
    /// Frames presented since the last statistics report (emulator thread).
    var presentedFrames = 0

    init(store: KeyValueStore, logs: LogBuffer) {
        self.store = store
        self.logs = logs
    }

    func log(level: Int32, source: String, message: String) {
        logs.append(level: level, source: source, text: message)
    }

    /// Monotonic milliseconds since the host was created.
    func nowMs() -> Double {
        Double(DispatchTime.now().uptimeNanoseconds - clockOrigin) / 1_000_000
    }

    func wallMs() -> Double {
        Date().timeIntervalSince1970 * 1000
    }

    func tzOffsetMin() -> Int32 {
        Int32(TimeZone.current.secondsFromGMT() / 60)
    }

    /// The whole screen, RGBA top-down. Only the newest frame is kept until the main thread picks it up.
    func present(width: Int, height: Int, rgba: UnsafePointer<UInt8>, count: Int) {
        let bytes = width * height * 4
        guard width > 0, height > 0, count >= bytes else { return }
        let data = Data(bytes: rgba, count: bytes) as CFData
        guard let provider = CGDataProvider(data: data),
              let image = CGImage(width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32,
                                  bytesPerRow: width * 4, space: CGColorSpaceCreateDeviceRGB(),
                                  bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue),
                                  provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
        else { return }
        presentedFrames += 1
        frameLock.lock()
        pendingFrame = image
        let schedule = !frameScheduled
        frameScheduled = true
        frameLock.unlock()
        guard schedule else { return }
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            self.frameLock.lock()
            let frame = self.pendingFrame
            self.pendingFrame = nil
            self.frameScheduled = false
            self.frameLock.unlock()
            if let frame { self.onFrame?(frame) }
        }
    }

    func emit(json: Data) {
        guard let obj = (try? JSONSerialization.jsonObject(with: json)) as? [String: Any] else { return }
        post(obj)
    }

    /// Hands an event to the main thread.
    func post(_ event: [String: Any]) {
        DispatchQueue.main.async { [weak self] in self?.onEvent?(event) }
    }
}
