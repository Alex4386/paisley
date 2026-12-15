import Foundation

/// A polyline of waypoints with precomputed cumulative distances.
struct GpsRoute {
    struct Position: Equatable {
        var pos: LatLon
        /// Heading along the route (degrees), nil for a route without length.
        var heading: Double?
        /// A route that does not loop has reached its last waypoint.
        var finished: Bool
    }

    let points: [LatLon]
    /// cum[i] = distance from points[0] to points[i].
    private let cum: [Double]

    /// nil without any waypoint.
    init?(_ points: [LatLon]) {
        guard !points.isEmpty else { return nil }
        self.points = points
        var c = [0.0]
        for (a, b) in zip(points, points.dropFirst()) { c.append(c[c.count - 1] + Geo.distance(a, b)) }
        cum = c
    }

    var length: Double { cum[cum.count - 1] }

    /// Position at a distance along the route. Looping routes wrap; others clamp at the ends.
    func at(_ distance: Double, loop: Bool) -> Position {
        guard points.count > 1, length > 0 else { return Position(pos: points[0], heading: nil, finished: !loop) }
        var d = distance
        var finished = false
        if loop {
            d = d.truncatingRemainder(dividingBy: length)
            if d < 0 { d += length }
        } else {
            finished = d >= length
            d = min(max(d, 0), length)
        }
        // Last segment whose start is <= d, skipping zero-length segments.
        var i = 0
        while i < points.count - 2 && cum[i + 1] <= d { i += 1 }
        while i > 0 && cum[i + 1] - cum[i] <= 0 { i -= 1 }
        let segment = cum[i + 1] - cum[i]
        let t = segment > 0 ? min(1, max(0, (d - cum[i]) / segment)) : 0
        let a = points[i], b = points[i + 1]
        let pos = Geo.interpolate(a, b, t)
        // Toward the segment's end from here (the great-circle course changes along the segment).
        let heading = t < 1 - 1e-9 && Geo.distance(pos, b) > 0.01 ? Geo.bearing(pos, b) : Geo.bearing(a, b)
        return Position(pos: pos, heading: heading, finished: finished)
    }
}

/// GPS simulator (the browser shell's gps/simulator.ts): a fixed position, or playback along a route at a set speed
/// with pause and resume. Pure logic: the time (ms) is passed in.
struct GpsSimulator {
    private(set) var position: LatLon
    private(set) var route: GpsRoute?
    private(set) var loop = false
    private(set) var speedKmh = 0.0
    private(set) var paused = false
    /// Metres travelled along the route.
    private(set) var distance = 0.0
    /// Time up to which `distance` has been integrated.
    private var lastMs: Double?

    init(position: LatLon) { self.position = position }

    var finished: Bool {
        guard let route else { return false }
        return !loop && distance >= route.length
    }

    /// Stays at a position (a route being played ends).
    mutating func setPosition(_ p: LatLon) {
        position = p
        route = nil
    }

    /// Starts playback of a route from its first waypoint.
    mutating func start(_ route: GpsRoute, speedKmh: Double, loop: Bool, now: Double) {
        self.route = route
        self.loop = loop
        self.speedKmh = max(0, speedKmh)
        distance = 0
        paused = false
        lastMs = now
        position = route.points[0]
    }

    /// Changes the speed; the way so far is integrated at the old speed first.
    mutating func setSpeed(_ kmh: Double, now: Double) {
        advance(now)
        speedKmh = max(0, kmh)
    }

    mutating func setLoop(_ on: Bool, now: Double) {
        advance(now)
        loop = on
    }

    mutating func setPaused(_ on: Bool, now: Double) {
        advance(now)
        paused = on
    }

    private mutating func advance(_ now: Double) {
        guard let route else { return }
        if let lastMs, !paused, now > lastMs {
            distance += speedKmh / HostConstants.kmhPerMps * (now - lastMs) / 1000
            if !loop { distance = min(distance, route.length) } else if route.length > 0 {
                distance = distance.truncatingRemainder(dividingBy: route.length)
            }
        }
        lastMs = now
    }

    /// Advances to `now` and returns the fix there.
    mutating func fix(now: Double) -> GpsFix {
        advance(now)
        var heading: Double?
        var speed = 0.0
        if let route {
            let r = route.at(distance, loop: loop)
            position = r.pos
            heading = r.heading
            speed = paused || r.finished ? 0 : speedKmh / HostConstants.kmhPerMps
        }
        return GpsFix(time: now, lat: position.lat, lon: position.lon, alt: HostConstants.simulatorAltitudeM, speed: speed,
                      heading: heading, accuracy: HostConstants.simulatorAccuracyM, satellites: nil)
    }
}
