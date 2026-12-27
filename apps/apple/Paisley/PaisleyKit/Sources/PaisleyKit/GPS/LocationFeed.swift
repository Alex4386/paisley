import CoreLocation
import Foundation

/// The device's location as a GPS receiver: once a second it reports the current fix (nil = no fix yet) to `onFix`.
/// The emulator turns it into the device's GPS outputs. Main thread.
final class LocationFeed: NSObject, CLLocationManagerDelegate {
    /// (fix or nil, report time in ms since the Unix epoch).
    var onFix: ((GpsFix?, Double) -> Void)?
    private(set) var lastFix: GpsFix?
    /// The user or a policy does not allow the location.
    private(set) var denied = false
    private let manager = CLLocationManager()
    private var timer: Timer?

    override init() {
        super.init()
        manager.delegate = self
        manager.desiredAccuracy = kCLLocationAccuracyBestForNavigation
        manager.distanceFilter = kCLDistanceFilterNone
    }

    func start() {
        guard timer == nil else { return }
        manager.requestWhenInUseAuthorization()
        manager.startUpdatingLocation()
        let t = Timer(timeInterval: HostConstants.gpsIntervalSeconds, repeats: true) { [weak self] _ in self?.tick() }
        RunLoop.main.add(t, forMode: .common)
        timer = t
    }

    func stop() {
        timer?.invalidate()
        timer = nil
        manager.stopUpdatingLocation()
        lastFix = nil
    }

    /// The last fix, re-stamped with the current time (a stationary device reports rarely).
    private func tick() {
        let now = Date().timeIntervalSince1970 * 1000
        var fix = lastFix
        fix?.time = now
        onFix?(fix, now)
    }

    func locationManager(_ manager: CLLocationManager, didUpdateLocations locations: [CLLocation]) {
        guard let l = locations.last, l.horizontalAccuracy >= 0 else { return }
        lastFix = GpsFix(
            time: l.timestamp.timeIntervalSince1970 * 1000,
            lat: l.coordinate.latitude,
            lon: l.coordinate.longitude,
            alt: l.verticalAccuracy >= 0 ? l.altitude : nil,
            speed: l.speed >= 0 ? l.speed : nil,
            heading: l.course >= 0 ? l.course : nil,
            accuracy: l.horizontalAccuracy,
            satellites: nil
        )
    }

    func locationManager(_ manager: CLLocationManager, didFailWithError error: Error) {
        if (error as? CLError)?.code == .denied { denied = true }
    }

    func locationManagerDidChangeAuthorization(_ manager: CLLocationManager) {
        denied = [.denied, .restricted].contains(manager.authorizationStatus)
    }
}
