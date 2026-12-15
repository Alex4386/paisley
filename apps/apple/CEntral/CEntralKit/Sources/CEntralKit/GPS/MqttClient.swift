import Foundation

/// MQTT 3.1.1 packets (OASIS specification, section 3), as far as the pairing relay needs them: QoS 0 only.
enum MqttPacket {
    /// Control packet types (high nibble of the fixed header).
    enum Kind {
        static let connect: UInt8 = 1
        static let connack: UInt8 = 2
        static let publish: UInt8 = 3
        static let subscribe: UInt8 = 8
        static let pingreq: UInt8 = 12
        static let disconnect: UInt8 = 14
    }

    /// SUBSCRIBE has the reserved flags 0b0010 (3.8.1).
    private static let subscribeFlags: UInt8 = 0b0010
    private static let protocolLevel311: UInt8 = 4
    private static let cleanSession: UInt8 = 0x02

    struct Parsed: Equatable {
        var type: UInt8
        var flags: UInt8
        var body: Data
    }

    private static func field(_ s: String) -> Data {
        let b = Data(s.utf8)
        return Data([UInt8(b.count >> 8), UInt8(b.count & 0xff)]) + b
    }

    static func make(_ type: UInt8, flags: UInt8 = 0, _ body: Data = Data()) -> Data {
        var out = Data([type << 4 | flags])
        var n = body.count
        repeat {
            let digit = UInt8(n % 128)
            n /= 128
            out.append(n > 0 ? digit | 0x80 : digit)
        } while n > 0
        return out + body
    }

    static func connect(clientID: String, keepAlive: Int) -> Data {
        make(Kind.connect, field("MQTT") + Data([protocolLevel311, cleanSession, UInt8(keepAlive >> 8), UInt8(keepAlive & 0xff)]) + field(clientID))
    }

    static func subscribe(id: UInt16, topic: String) -> Data {
        make(Kind.subscribe, flags: subscribeFlags, Data([UInt8(id >> 8), UInt8(id & 0xff)]) + field(topic) + Data([0]))
    }

    static func publish(topic: String, payload: Data) -> Data { make(Kind.publish, field(topic) + payload) }

    /// Takes the complete packets off the front of a byte stream.
    static func split(_ stream: inout Data) -> [Parsed] {
        var out: [Parsed] = []
        while true {
            let b = [UInt8](stream)
            var len = 0, shift = 0, i = 1
            var complete = false
            while i < b.count, i <= 4, !complete {
                len |= Int(b[i] & 0x7f) << shift
                shift += 7
                complete = b[i] & 0x80 == 0
                i += 1
            }
            guard complete, b.count - i >= len else { return out }
            out.append(Parsed(type: b[0] >> 4, flags: b[0] & 0x0f, body: Data(b[i..<(i + len)])))
            stream = Data(b[(i + len)...])
        }
    }

    /// The payload of a PUBLISH body (QoS 1 and 2 carry a packet id after the topic).
    static func payload(_ p: Parsed) -> Data? {
        let b = [UInt8](p.body)
        guard b.count >= 2 else { return nil }
        let start = 2 + (Int(b[0]) << 8 | Int(b[1])) + ((p.flags >> 1) & 0b11 > 0 ? 2 : 0)
        return start <= b.count ? Data(b[start...]) : nil
    }
}

/// A minimal MQTT client over WebSocket for one topic each way. Main thread; callbacks come on it too.
final class MqttClient {
    private let task: URLSessionWebSocketTask
    private let keepAlive: Int
    private var stream = Data()
    private var ping: Timer?
    private var timeout: Timer?
    private var connected: (() -> Void)?
    private var closed = false
    private var onMessage: ((Data) -> Void)?
    private var onClose: ((String) -> Void)?

    /// Connects to the broker and subscribes to `topic`. `onConnect` comes once the broker accepts; `onClose` once,
    /// with the reason, when it cannot be reached or the connection ends (not after close()).
    init(broker: URL, clientID: String, topic: String, keepAlive: Int, timeout seconds: TimeInterval, onConnect: @escaping () -> Void,
         onMessage: @escaping (Data) -> Void, onClose: @escaping (String) -> Void) {
        self.keepAlive = keepAlive
        self.onMessage = onMessage
        self.onClose = onClose
        task = URLSession.shared.webSocketTask(with: broker, protocols: ["mqtt"])
        connected = { [weak self] in
            self?.send(MqttPacket.subscribe(id: 1, topic: topic))
            onConnect()
        }
        timeout = .scheduledTimer(withTimeInterval: seconds, repeats: false) { [weak self] _ in self?.end("The relay server did not answer") }
        task.resume()
        send(MqttPacket.connect(clientID: clientID, keepAlive: keepAlive))
        receive()
    }

    deinit {
        ping?.invalidate()
        timeout?.invalidate()
        task.cancel(with: .goingAway, reason: nil)
    }

    func publish(topic: String, payload: Data) { send(MqttPacket.publish(topic: topic, payload: payload)) }

    func close() {
        guard !closed else { return }
        send(MqttPacket.make(MqttPacket.Kind.disconnect))
        end(nil)
    }

    private func send(_ d: Data) {
        guard !closed else { return }
        task.send(.data(d)) { _ in }
    }

    private func receive() {
        task.receive { [weak self] result in
            DispatchQueue.main.async {
                guard let self, !self.closed else { return }
                switch result {
                case let .success(.data(d)):
                    self.stream += d
                    for p in MqttPacket.split(&self.stream) { self.handle(p) }
                    self.receive()
                case .success:
                    self.receive()
                case .failure:
                    self.end(self.connected == nil ? "The relay connection closed" : "Could not reach the relay server")
                }
            }
        }
    }

    private func handle(_ p: MqttPacket.Parsed) {
        switch p.type {
        case MqttPacket.Kind.connack:
            // Body: acknowledge flags, return code (0 = accepted).
            let code = p.body.last ?? 0
            guard code == 0 else { return end("The relay server refused the connection (code \(code))") }
            timeout?.invalidate()
            ping = .scheduledTimer(withTimeInterval: TimeInterval(keepAlive) / 2, repeats: true) { [weak self] _ in
                self?.send(MqttPacket.make(MqttPacket.Kind.pingreq))
            }
            let then = connected
            connected = nil
            then?()
        case MqttPacket.Kind.publish:
            if let d = MqttPacket.payload(p) { onMessage?(d) }
        default:
            break
        }
    }

    private func end(_ reason: String?) {
        guard !closed else { return }
        closed = true
        ping?.invalidate()
        timeout?.invalidate()
        task.cancel(with: .normalClosure, reason: nil)
        let report = onClose
        onClose = nil
        onMessage = nil
        connected = nil
        if let reason { report?(reason) }
    }
}
