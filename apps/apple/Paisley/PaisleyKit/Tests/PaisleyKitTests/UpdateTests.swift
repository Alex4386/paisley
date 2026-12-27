import XCTest
@testable import PaisleyKit

final class UpdateTests: XCTestCase {
    private func v(_ s: String) -> ReleaseVersion { ReleaseVersion(s)! }

    func testParsing() {
        XCTAssertEqual(v("v1.2.3").core, [1, 2, 3])
        XCTAssertEqual(v("1.2").core, [1, 2, 0])
        XCTAssertEqual(v("v1.2.3-rc.1").prerelease, ["rc", "1"])
        XCTAssertEqual(v("v1.2.3+build.5"), v("1.2.3"))
        XCTAssertNil(ReleaseVersion(""))
        XCTAssertNil(ReleaseVersion("main-12"))
        XCTAssertNil(ReleaseVersion("v1.2.3.4"))
        XCTAssertNil(ReleaseVersion("v1.2.3-"))
        XCTAssertNil(ReleaseVersion("v1..3"))
    }

    /// semver.org's example ordering, and a development build of a version before its release.
    func testOrdering() {
        let ordered = ["1.0.0-alpha", "1.0.0-alpha.1", "1.0.0-alpha.beta", "1.0.0-beta", "1.0.0-beta.2",
                       "1.0.0-beta.11", "1.0.0-rc.1", "1.0.0", "1.0.1-dev", "1.0.1", "1.1.0", "2.0.0"].map(v)
        for (a, b) in zip(ordered, ordered.dropFirst()) {
            XCTAssertLessThan(a, b, "\(a) < \(b)")
            XCTAssertFalse(b < a, "not \(b) < \(a)")
        }
        XCTAssertFalse(v("v1.0.0") < v("1.0.0"))
    }

    func testChecksumLookup() {
        let sums = Data("""
        0123abcd  Paisley_v1.0.0_macos_universal.dmg
        ffff0000 *other.zip

        """.utf8)
        XCTAssertEqual(UpdateInstaller.hash(of: "Paisley_v1.0.0_macos_universal.dmg", in: sums), "0123abcd")
        XCTAssertEqual(UpdateInstaller.hash(of: "other.zip", in: sums), "ffff0000")
        XCTAssertNil(UpdateInstaller.hash(of: "missing.dmg", in: sums))
    }
}
