import XCTest
@testable import PaisleyKit

final class ProfileTests: XCTestCase {
    private var temp: URL!

    override func setUpWithError() throws {
        temp = FileManager.default.temporaryDirectory.appendingPathComponent("paisley-tests-\(UUID().uuidString)", isDirectory: true)
        ProfileLibrary.root = temp.appendingPathComponent("Library", isDirectory: true)
        try FileManager.default.createDirectory(at: ProfileLibrary.root, withIntermediateDirectories: true)
    }

    override func tearDownWithError() throws { try FileManager.default.removeItem(at: temp) }

    /// The browser shell's profile-url.test.ts.
    func testLinks() throws {
        XCTAssertNil(ProfileLink.url(from: #"{"screenWidth":320}"#))
        XCTAssertNil(ProfileLink.url(from: #"export default { url: "https://example.com" }"#))
        XCTAssertNil(ProfileLink.url(from: "ftp://example.com/p.json"))
        let raw = { (s: String) in ProfileLink.raw(ProfileLink.url(from: s)!).absoluteString }
        XCTAssertEqual(raw(" https://gist.github.com/someone/0123abcd\n"), "https://gist.githubusercontent.com/someone/0123abcd/raw")
        XCTAssertEqual(raw("https://gist.github.com/someone/0123abcd/rev1#file-p-js"), "https://gist.githubusercontent.com/someone/0123abcd/raw/rev1")
        XCTAssertEqual(raw("https://github.com/o/r/blob/main/dir/p.wince-profile.js"), "https://raw.githubusercontent.com/o/r/main/dir/p.wince-profile.js")
        XCTAssertEqual(raw("https://example.com/p.json?a=1"), "https://example.com/p.json?a=1")
        XCTAssertEqual(ProfileLink.name(ofFile: URL(string: "https://x.test/raw/my%20device.wince-profile.js")!.lastPathComponent), "my device")
        XCTAssertEqual(ProfileLink.name(ofFile: "p.json"), "p")
        XCTAssertNil(ProfileLink.name(ofFile: "raw"))
    }

    func testImportRenameAndReplace() throws {
        let library = ProfileLibrary()
        let a = try library.importText(#"{"screenWidth":480,"screenHeight":272,"mounts":[{"cePath":"\\SD"}]}"#, fallbackName: "Car")
        XCTAssertEqual([a.name, a.id], ["Car", "library/Car"])
        XCTAssertEqual(a.screenWidth, 480)

        // A new name keeps the device's identity, and with it its registry and settings.
        try library.rename(a, to: "Truck")
        let truck = try XCTUnwrap(library.profiles.first)
        XCTAssertEqual([truck.name, truck.id], ["Truck", "library/Car"])

        // The same name replaces the profile and the settings changed on it; another name is another device.
        var s = DeviceSettings()
        s.oemInfo = "changed"
        s.save(for: truck)
        let again = try library.importText(#"{"name":"truck","oemInfo":"new"}"#)
        XCTAssertEqual(again.id, truck.id)
        XCTAssertEqual(DeviceSettings.load(for: again).oemInfo, "new")
        XCTAssertEqual(try library.importText(#"{"name":"Car"}"#).id, "library/Car 2")
        XCTAssertEqual(library.profiles.map(\.name), ["Car", "truck"])

        try library.setMounts([.init(cePath: "\\Maps", source: .remote(URL(string: "https://x.test/m.7z")!))], of: again)
        XCTAssertEqual(library.profiles.last?.mounts.map(\.cePath), ["\\Maps"])
        XCTAssertThrowsError(try library.importText("{ not a profile"))
        XCTAssertEqual(library.profiles.count, 2)
    }

    func testScriptKeepsItsCode() throws {
        let library = ProfileLibrary()
        let source = "export default { screenWidth: 320, screenHeight: 240, hostDlls: [{ name: 'a.dll', exports: { F: () => 1 } }] };"
        let p = try library.importText(source, fallbackName: "Script")
        XCTAssertEqual([p.name, p.script], ["Script", source])
        try library.rename(p, to: "Renamed")
        let r = try XCTUnwrap(library.profiles.first)
        XCTAssertEqual([r.name, r.script], ["Renamed", source])
    }

    /// Folders and DLLs a profile file names next to itself still work from the library.
    func testImportFile() throws {
        let dir = temp.appendingPathComponent("Device", isDirectory: true)
        try FileManager.default.createDirectory(at: dir.appendingPathComponent("card"), withIntermediateDirectories: true)
        try Data("MZ\0".utf8).write(to: dir.appendingPathComponent("oem.dll"))
        let file = dir.appendingPathComponent("navi.wince-profile.json")
        try Data(#"{"mounts":[{"cePath":"\\Storage Card","hostDir":"card"}],"hostDlls":[{"name":"oem.dll","path":"oem.dll"}]}"#.utf8).write(to: file)
        let p = try ProfileLibrary().importFile(file)
        XCTAssertEqual(p.name, "navi")
        guard case let .folder(card)? = p.mounts.first?.source else { return XCTFail() }
        XCTAssertEqual(card.resolvingSymlinksInPath().path, dir.appendingPathComponent("card").resolvingSymlinksInPath().path)
        XCTAssertEqual((try p.emulatorConfig()["hostDlls"] as? [[String: Any]])?.first?["image"] as? String, "TVoA")
    }

    /// A device made in New Device carries its hardware in its profile, and Edit Device changes it there.
    func testNewDeviceKeepsItsHardware() throws {
        let card = temp.appendingPathComponent("Navi", isDirectory: true)
        try FileManager.default.createDirectory(at: card, withIntermediateDirectories: true)
        let library = ProfileLibrary()
        var hw = DeviceSettings()
        hw.oemInfo = "AN-3500"
        hw.gpsOutputs = [.init(device: "COM2:", protocol: "nmea")]
        hw.registrySeedText = #"[{"key":"HKEY_LOCAL_MACHINE\\SOFTWARE\\ROUSEN","value":"MODEL","type":"REG_SZ","data":"AN-3500"}]"#
        let p = try library.createDevice(name: "NOVA", folder: card, program: nil, width: 320, height: 240, hardware: hw)
        let config = try p.emulatorConfig()
        XCTAssertEqual(config["oemInfo"] as? String, "AN-3500")
        XCTAssertEqual((config["gpsOutputs"] as? [[String: Any]])?.first?["device"] as? String, "COM2:")
        XCTAssertEqual((config["registrySeed"] as? [[String: Any]])?.first?["data"] as? String, "AN-3500")
        XCTAssertEqual(DeviceSettings.load(for: p).oemInfo, "AN-3500")

        // Edit Device: a cleared list leaves the profile, a changed value replaces it, settings follow.
        hw.gpsOutputs = []
        hw.oemInfo = "AN-3500 4G"
        let edited = try library.editDevice(p, name: "NOVA", folder: nil, program: nil, width: 320, height: 240, hardware: hw)
        let after = try edited.emulatorConfig()
        XCTAssertNil(after["gpsOutputs"])
        XCTAssertEqual(after["oemInfo"] as? String, "AN-3500 4G")
        XCTAssertEqual((after["registrySeed"] as? [[String: Any]])?.count, 1)
        XCTAssertEqual(DeviceSettings.load(for: edited).oemInfo, "AN-3500 4G")
    }

    func testSettingsOfAnOlderVersion() throws {
        let old = #"{"gpsMode":"fixed","fixedLat":1.5,"fixedLon":2.5,"zoom":"fill","oemInfo":"X","gpsOutputs":[]}"#
        let s = try JSONDecoder().decode(DeviceSettings.self, from: Data(old.utf8))
        XCTAssertEqual(s.gpsMode, .simulator)
        XCTAssertEqual(s.zoom, .fill)
        XCTAssertEqual([s.fixedLat, s.speedKmh], [1.5, HostConstants.defaultRouteSpeedKmh])
        XCTAssertEqual(try JSONDecoder().decode(DeviceSettings.self, from: JSONEncoder().encode(s)), s)
    }
}
