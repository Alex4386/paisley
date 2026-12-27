import WebKit
import XCTest
@testable import PaisleyKit

final class RemoteGpsTests: XCTestCase {
    private let sdp = ["v=0", "o=- 4611731400430051336 2 IN IP4 127.0.0.1", "s=-", "t=0 0", "a=ice-ufrag:abcd",
                       "a=candidate:1 1 udp 2122260223 192.168.0.10 50000 typ host", ""].joined(separator: "\r\n")

    func testCodes() throws {
        let code = try RemoteCode.encode(.offer, sdp: sdp)
        XCTAssertEqual(try RemoteCode.decode(.offer, code: "\(code.prefix(20))\n \(code.dropFirst(20))"), sdp)
        let answer = try RemoteCode.encode(.answer, sdp: sdp)
        for (kind, text, why) in [(RemoteCode.Kind.offer, answer, "an answer code"), (.answer, code, "a connection link"),
                                  (.answer, String(answer.prefix(30)), "damaged"), (.answer, "  ", "empty"), (.answer, "hello", "not a GPS link code")] {
            XCTAssertThrowsError(try RemoteCode.decode(kind, code: text)) { XCTAssertTrue($0.localizedDescription.contains(why), $0.localizedDescription) }
        }
    }

    /// Values made with the browser shell's fflate and WebCrypto.
    func testReadsTheBrowsersCodes() throws {
        XCTAssertEqual(try RemoteCode.decode(.offer, code: "OFYxBDoMgEEX3JNzhXwAzMyC2JhzATdMrULCtm2oqmnh78f_dS97bA2k1BwPnmTvLjshZopat9RAMDwxPB5auoXrWag1GqxII1YthSqPZ3v_46eMr5Yuk-MtTjmXsGYwtLxAWEU8iFnyXhv3tKhFaqkM5FnzntWh1Ag"), sdp)
        let p = try XCTUnwrap(RemotePairing(code: "Pq6urq6urq6urq6urq6urqwcHBwcHBwcHBwcHBwcHBwc"))
        XCTAssertEqual(p.topic("emu"), "wce-gps-pair/\(String(repeating: "ab", count: 16))/emu")
        XCTAssertEqual(p.code, "Pq6urq6urq6urq6urq6urqwcHBwcHBwcHBwcHBwcHBwc")
        let sealed = try XCTUnwrap(Data(base64Url: "CQkJCQkJCQkJCQkJ2Ywec2P3o81sBCoi5W3XH11AUxK_dnNQbT6r7wX3ZOT0rYvCkMyUIYaIVg"))
        XCTAssertEqual(p.open(sealed), .offer("O123"))
    }

    func testPairing() throws {
        let p = RemotePairing()
        let sealed = try p.seal(.answer("A1"))
        XCTAssertEqual(try XCTUnwrap(RemotePairing(code: p.code)).open(sealed), .answer("A1"))
        XCTAssertNil(RemotePairing().open(sealed))
        XCTAssertNil(p.open(Data(count: 4)))
        XCTAssertNil(RemotePairing(code: "Oabc"))
        XCTAssertNil(RemotePairing(code: "Pabc"))
    }

    func testSenderLink() {
        let page = URL(string: "https://example.test/app/?x=1#old")!
        XCTAssertEqual(RemoteCode.senderLink(page: page, code: "Oabc_-")?.absoluteString, "https://example.test/app/?x=1#gps-send=Oabc_-")
    }

    func testMessages() {
        guard case let .fix(f)? = RemoteGpsMessage(#"{"t":"fix","fix":{"lat":1,"lon":2,"speed":"fast","alt":null,"heading":90}}"#) else { return XCTFail() }
        XCTAssertEqual([f.lat, f.lon, f.heading], [1, 2, 90])
        XCTAssertNil(f.speed)
        XCTAssertNil(RemoteGpsMessage(#"{"t":"fix","fix":{"lat":91,"lon":0}}"#))
        XCTAssertNil(RemoteGpsMessage("not json"))
        guard case .noFix("denied")? = RemoteGpsMessage(#"{"t":"nofix","reason":"denied"}"#) else { return XCTFail() }
    }

    func testMqttPackets() throws {
        let packet = MqttPacket.publish(topic: "room", payload: Data(repeating: 7, count: 300))
        var stream = packet + packet.prefix(5)
        let got = MqttPacket.split(&stream)
        XCTAssertEqual(got.count, 1)
        XCTAssertEqual(stream, packet.prefix(5))
        XCTAssertEqual(MqttPacket.payload(try XCTUnwrap(got.first)), Data(repeating: 7, count: 300))
        XCTAssertEqual([UInt8](MqttPacket.subscribe(id: 1, topic: "t")), [0x82, 6, 0, 1, 0, 1, 0x74, 0])
    }

    /// The whole link against the browser shell's own sender page, over the real relay. Runs only with
    /// PAISLEY_SENDER_PAGE set to where the shell is served (npm run dev in wince/).
    @MainActor
    func testLinkWithTheSenderPage() async throws {
        guard let page = ProcessInfo.processInfo.environment["PAISLEY_SENDER_PAGE"].flatMap(URL.init(string:)) else {
            throw XCTSkip("PAISLEY_SENDER_PAGE is not set")
        }
        let gps = GpsController(position: LatLon(lat: 0, lon: 0))
        gps.setMode(.remote)
        gps.remote.start()
        try await wait("a pairing code") { gps.remote.pairCode != nil || gps.remote.pairError != nil }
        let code = try XCTUnwrap(gps.remote.pairCode, gps.remote.pairError ?? "")

        let config = WKWebViewConfiguration()
        config.preferences.inactiveSchedulingPolicy = .none
        config.userContentController.addUserScript(WKUserScript(source: """
            const position = { timestamp: Date.now(), coords: { latitude: 37.5, longitude: 127.25, altitude: null, speed: 10, heading: 45, accuracy: 5 } };
            Object.defineProperty(navigator, 'geolocation', { value: {
              getCurrentPosition: (ok) => ok(position), clearWatch() {},
              watchPosition: (ok) => { ok(position); return 1; } } });
            """, injectionTime: .atDocumentStart, forMainFrameOnly: true))
        let phone = WKWebView(frame: .zero, configuration: config)
        phone.load(URLRequest(url: try XCTUnwrap(RemoteCode.senderLink(page: page, code: code))))

        try await wait("a position") { gps.fix != nil }
        XCTAssertEqual(gps.remote.state, .connected)
        XCTAssertEqual(gps.fix?.lat, 37.5)
        XCTAssertEqual(gps.fix?.lon, 127.25)
        XCTAssertNil(gps.remote.pairCode)

        // The phone's page goes away: the link reports it.
        phone.load(URLRequest(url: URL(string: "about:blank")!))
        try await wait("the link to end") { gps.remote.state != .connected }
        gps.setMode(.off)
        XCTAssertNil(gps.remote.state)
    }

    @MainActor
    private func wait(_ what: String, _ done: () -> Bool) async throws {
        for _ in 0..<300 {
            if done() { return }
            try await Task.sleep(for: .milliseconds(100))
        }
        throw RemoteGpsError("Timed out waiting for \(what)")
    }
}
