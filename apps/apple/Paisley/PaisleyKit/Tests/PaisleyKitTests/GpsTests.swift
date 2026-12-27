import XCTest
@testable import PaisleyKit

/// The browser shell's simulator.test.ts.
final class GpsTests: XCTestCase {
    private let a = LatLon(lat: 37.0, lon: 127.0)
    private let b = LatLon(lat: 37.01, lon: 127.0)
    private let c = LatLon(lat: 37.01, lon: 127.01)

    func testGeodesy() {
        XCTAssertEqual(Geo.distance(LatLon(lat: 0, lon: 0), LatLon(lat: 1, lon: 0)), 111_195, accuracy: 5)
        XCTAssertEqual(Geo.bearing(a, LatLon(lat: 36, lon: 127)), 180, accuracy: 1e-6)
        XCTAssertEqual(Geo.bearing(a, LatLon(lat: 37, lon: 126.99)), 270, accuracy: 0.05)
        XCTAssertEqual(abs(Geo.interpolate(LatLon(lat: 0, lon: 179.5), LatLon(lat: 0, lon: -179.5), 0.5).lon), 180, accuracy: 1e-6)
    }

    func testWaypoints() {
        XCTAssertEqual(Geo.parse("-33.1 151.2"), LatLon(lat: -33.1, lon: 151.2))
        XCTAssertNil(Geo.parse("91, 0"))
        let r = Geo.parseWaypoints("# route\n37.5,127\n\nbogus\n37.6, 127.1")
        XCTAssertEqual(r.points.count, 2)
        XCTAssertEqual(r.errors, [4])
        XCTAssertEqual(Geo.parseWaypoints(HostConstants.defaultWaypoints).points.count, 4)
    }

    func testRouteEnds() throws {
        let r = try XCTUnwrap(GpsRoute([a, b, c]))
        let end = r.at(r.length + 500, loop: false)
        XCTAssertTrue(end.finished)
        XCTAssertEqual(end.pos.lon, c.lon, accuracy: 1e-6)
        let wrapped = r.at(r.length + 1, loop: true)
        XCTAssertFalse(wrapped.finished)
        XCTAssertEqual(Geo.distance(wrapped.pos, a), 1, accuracy: 1e-3)
        XCTAssertNil(GpsRoute([]))
        XCTAssertEqual(GpsRoute([a])?.at(100, loop: false), .init(pos: a, heading: nil, finished: true))
        let duplicates = try XCTUnwrap(GpsRoute([a, a, b, b]))
        XCTAssertEqual(try XCTUnwrap(duplicates.at(duplicates.length, loop: false).heading), 0, accuracy: 1e-3)
    }

    func testPlayback() throws {
        var s = GpsSimulator(position: a)
        XCTAssertEqual(s.fix(now: 0).speed, 0)
        s.start(try XCTUnwrap(GpsRoute([a, LatLon(lat: 37.1, lon: 127)])), speedKmh: 36, loop: false, now: 0)
        _ = s.fix(now: 10_000)
        XCTAssertEqual(s.distance, 100, accuracy: 1e-6)
        s.setPaused(true, now: 10_000)
        XCTAssertEqual(s.fix(now: 70_000).speed, 0)
        s.setPaused(false, now: 70_000)
        s.setSpeed(72, now: 80_000)
        let f = s.fix(now: 90_000)
        XCTAssertEqual(s.distance, 400, accuracy: 1e-6)
        XCTAssertEqual(try XCTUnwrap(f.speed), 20, accuracy: 1e-9)
        XCTAssertEqual(Geo.distance(a, LatLon(lat: f.lat, lon: f.lon)), 400, accuracy: 1e-3)
        _ = s.fix(now: 10_000_000)
        XCTAssertTrue(s.finished)
    }
}
