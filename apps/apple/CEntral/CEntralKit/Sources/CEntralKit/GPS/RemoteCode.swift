import Compression
import CryptoKit
import Foundation

/// Why a remote GPS link could not be made; the text is for the user.
struct RemoteGpsError: LocalizedError, Equatable {
    let errorDescription: String?
    init(_ why: String) { errorDescription = why }
}

extension Data {
    /// base64url without padding (RFC 4648 section 5).
    var base64Url: String {
        base64EncodedString().replacingOccurrences(of: "+", with: "-").replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "=", with: "")
    }

    init?(base64Url s: String) {
        let b64 = s.replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        self.init(base64Encoded: b64 + String(repeating: "=", count: (4 - b64.count % 4) % 4))
    }
}

/// The codes of the browser shell's remote GPS link (gps/remote-code.ts): a side's SDP, with all its ICE candidates,
/// deflated (raw) and base64url-encoded behind a one-letter kind.
enum RemoteCode {
    enum Kind: String {
        case offer = "O", answer = "A"

        var label: String { self == .offer ? "a connection link code" : "an answer code" }
    }

    static func encode(_ kind: Kind, sdp: String) throws -> String {
        guard let z = run(COMPRESSION_STREAM_ENCODE, Data(sdp.utf8)) else { throw RemoteGpsError("The code could not be made") }
        return kind.rawValue + z.base64Url
    }

    /// The SDP in a code of the given kind. Whitespace (line breaks from chat apps) is ignored.
    static func decode(_ kind: Kind, code: String) throws -> String {
        let c = code.filter { !$0.isWhitespace }
        guard let first = c.first else { throw RemoteGpsError("The code is empty") }
        guard String(first) == kind.rawValue else {
            let got = Kind(rawValue: String(first))?.label ?? "not a GPS link code"
            throw RemoteGpsError("This is \(got), not \(kind.label)")
        }
        guard let z = Data(base64Url: String(c.dropFirst())), let raw = run(COMPRESSION_STREAM_DECODE, z),
              let sdp = String(data: raw, encoding: .utf8), sdp.hasPrefix("v=0")
        else { throw RemoteGpsError("The code is damaged (copy all of it)") }
        return sdp
    }

    /// The link the other device opens: the sender page with a pairing or offer code in its fragment, which browsers
    /// do not send to the server.
    static func senderLink(page: URL, code: String) -> URL? {
        var c = URLComponents(url: page, resolvingAgainstBaseURL: false)
        c?.percentEncodedFragment = "\(HostConstants.remoteGpsHash)=\(code)"
        return c?.url
    }

    /// Raw deflate (COMPRESSION_ZLIB is RFC 1951 without the zlib header); nil for damaged or truncated input.
    private static func run(_ op: compression_stream_operation, _ input: Data) -> Data? {
        guard !input.isEmpty else { return nil }
        let chunk = UnsafeMutablePointer<UInt8>.allocate(capacity: HostConstants.codeChunkBytes)
        defer { chunk.deallocate() }
        var stream = compression_stream(dst_ptr: chunk, dst_size: 0, src_ptr: UnsafePointer(chunk), src_size: 0, state: nil)
        guard compression_stream_init(&stream, op, COMPRESSION_ZLIB) == COMPRESSION_STATUS_OK else { return nil }
        defer { compression_stream_destroy(&stream) }
        return input.withUnsafeBytes { (src: UnsafeRawBufferPointer) -> Data? in
            stream.src_ptr = src.bindMemory(to: UInt8.self).baseAddress!
            stream.src_size = input.count
            var out = Data()
            while true {
                stream.dst_ptr = chunk
                stream.dst_size = HostConstants.codeChunkBytes
                let before = stream.src_size
                let status = compression_stream_process(&stream, Int32(COMPRESSION_STREAM_FINALIZE.rawValue))
                let produced = HostConstants.codeChunkBytes - stream.dst_size
                out.append(chunk, count: produced)
                switch status {
                case COMPRESSION_STATUS_END: return out
                // Truncated input makes no progress; a code never expands past the limit.
                case COMPRESSION_STATUS_OK where (produced > 0 || stream.src_size < before) && out.count <= HostConstants.maxSdpBytes: continue
                default: return nil
                }
            }
        }
    }
}

/// A message on the link's data channel (JSON).
enum RemoteGpsMessage {
    case fix(GpsFix)
    case noFix(String)

    /// nil when the text is not one of them.
    init?(_ text: String) {
        guard let m = (try? JSONSerialization.jsonObject(with: Data(text.utf8))) as? [String: Any] else { return nil }
        switch m["t"] as? String {
        case "nofix":
            self = .noFix(String((m["reason"] as? String ?? "").prefix(HostConstants.maxRemoteReasonLength)))
        case "fix":
            guard let f = m["fix"] as? [String: Any] else { return nil }
            let num = { (k: String) in (f[k] as? NSNumber)?.doubleValue }
            guard let lat = num("lat"), let lon = num("lon"), abs(lat) <= 90, abs(lon) <= 180 else { return nil }
            self = .fix(GpsFix(time: num("time") ?? Date().timeIntervalSince1970 * 1000, lat: lat, lon: lon, alt: num("alt"),
                               speed: num("speed"), heading: num("heading"), accuracy: num("accuracy"), satellites: nil))
        default:
            return nil
        }
    }
}

/// A pairing room (the browser shell's gps/pairing.ts): a random room id and the AES-GCM key of its messages, which
/// only the QR code carries.
struct RemotePairing {
    enum Message: Equatable {
        case hello
        case offer(String)
        case answer(String)
    }

    let room: Data
    let key: SymmetricKey

    init() {
        room = SymmetricKey(size: .bits128).withUnsafeBytes { Data($0) }
        key = SymmetricKey(size: .bits128)
    }

    /// The pairing in a code ("P" and base64url of room and key), nil when it is not one.
    init?(code: String) {
        let c = code.filter { !$0.isWhitespace }
        guard c.hasPrefix(Self.prefix), let b = Data(base64Url: String(c.dropFirst())), b.count == HostConstants.pairRoomBytes + HostConstants.pairKeyBytes
        else { return nil }
        room = Data(b.prefix(HostConstants.pairRoomBytes))
        key = SymmetricKey(data: b.suffix(HostConstants.pairKeyBytes))
    }

    private static let prefix = "P"

    var code: String { Self.prefix + (room + key.withUnsafeBytes { Data($0) }).base64Url }

    /// The topic a side ("emu" or "phone") listens on.
    func topic(_ side: String) -> String {
        "\(HostConstants.pairTopicRoot)/\(room.map { String(format: "%02x", $0) }.joined())/\(side)"
    }

    /// nonce, ciphertext, tag: the layout WebCrypto's AES-GCM gives the browser shell.
    func seal(_ m: Message) throws -> Data {
        let obj: [String: String]
        switch m {
        case .hello: obj = ["t": "hello"]
        case let .offer(code): obj = ["t": "offer", "code": code]
        case let .answer(code): obj = ["t": "answer", "code": code]
        }
        guard let sealed = try AES.GCM.seal(JSONEncoder().encode(obj), using: key).combined else { throw RemoteGpsError("The message could not be sealed") }
        return sealed
    }

    /// nil when the payload does not decrypt (someone else's, or tampered with) or is not a message.
    func open(_ payload: Data) -> Message? {
        guard let box = try? AES.GCM.SealedBox(combined: payload), let text = try? AES.GCM.open(box, using: key),
              let o = (try? JSONSerialization.jsonObject(with: text)) as? [String: Any] else { return nil }
        switch (o["t"] as? String, o["code"] as? String) {
        case ("hello", _): return .hello
        case let ("offer", code?): return .offer(code)
        case let ("answer", code?): return .answer(code)
        default: return nil
        }
    }
}
