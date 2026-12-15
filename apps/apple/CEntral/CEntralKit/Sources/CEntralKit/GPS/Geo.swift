import Foundation

/// A position in degrees.
struct LatLon: Equatable {
    var lat: Double
    var lon: Double
}

/// Spherical-earth geodesy helpers (the browser shell's gps/geo.ts). Angles in degrees, distances in metres.
enum Geo {
    private static let rad = Double.pi / 180
    private static let deg = 180 / Double.pi

    /// Great-circle distance (haversine).
    static func distance(_ a: LatLon, _ b: LatLon) -> Double {
        let dLat = (b.lat - a.lat) * rad
        let dLon = (b.lon - a.lon) * rad
        let h = pow(sin(dLat / 2), 2) + cos(a.lat * rad) * cos(b.lat * rad) * pow(sin(dLon / 2), 2)
        return 2 * HostConstants.earthRadiusM * asin(min(1, h.squareRoot()))
    }

    /// Initial bearing from a to b, 0..<360 clockwise from true north.
    static func bearing(_ a: LatLon, _ b: LatLon) -> Double {
        let f1 = a.lat * rad, f2 = b.lat * rad
        let dl = (b.lon - a.lon) * rad
        let y = sin(dl) * cos(f2)
        let x = cos(f1) * sin(f2) - sin(f1) * cos(f2) * cos(dl)
        let d = (atan2(y, x) * deg).truncatingRemainder(dividingBy: 360)
        return d < 0 ? d + 360 : d
    }

    /// Point at fraction t (0...1) along the great circle from a to b.
    static func interpolate(_ a: LatLon, _ b: LatLon, _ t: Double) -> LatLon {
        let d = distance(a, b) / HostConstants.earthRadiusM
        if d < 1e-12 { return a }
        let wa = sin((1 - t) * d) / sin(d)
        let wb = sin(t * d) / sin(d)
        let f1 = a.lat * rad, f2 = b.lat * rad, l1 = a.lon * rad, l2 = b.lon * rad
        let x = wa * cos(f1) * cos(l1) + wb * cos(f2) * cos(l2)
        let y = wa * cos(f1) * sin(l1) + wb * cos(f2) * sin(l2)
        let z = wa * sin(f1) + wb * sin(f2)
        return LatLon(lat: atan2(z, (x * x + y * y).squareRoot()) * deg, lon: atan2(y, x) * deg)
    }

    /// Parses "lat, lon" (or "lat lon"); nil if invalid or out of range.
    static func parse(_ text: String) -> LatLon? {
        let parts = text.split(whereSeparator: { $0 == "," || $0.isWhitespace })
        guard parts.count == 2, let lat = Double(parts[0]), let lon = Double(parts[1]),
              (-90...90).contains(lat), (-180...180).contains(lon) else { return nil }
        return LatLon(lat: lat, lon: lon)
    }

    /// Parses one waypoint per line; blank lines and lines starting with # are ignored. `errors`: the numbers of the
    /// lines that are not a position.
    static func parseWaypoints(_ text: String) -> (points: [LatLon], errors: [Int]) {
        var points: [LatLon] = []
        var errors: [Int] = []
        for (i, line) in text.components(separatedBy: .newlines).enumerated() {
            let t = line.trimmingCharacters(in: .whitespaces)
            if t.isEmpty || t.hasPrefix("#") { continue }
            if let p = parse(t) { points.append(p) } else { errors.append(i + 1) }
        }
        return (points, errors)
    }
}
