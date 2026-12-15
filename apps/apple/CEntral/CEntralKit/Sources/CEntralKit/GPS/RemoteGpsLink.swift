import Foundation

/// A remote GPS link as the GPS panel shows it (the browser shell's RemoteStatus): the connection, and the pairing
/// room through which the other device gets the offer and returns its answer. When the relay is out of reach the codes
/// go by hand. Main thread.
final class RemoteGpsLink: ObservableObject {
    /// nil = no link was made.
    @Published private(set) var state: RemoteGpsReceiver.State?
    /// Why the link failed or closed, or the sender's reason for having no position.
    @Published private(set) var detail: String?
    /// Carried by the link to open by hand, while waiting for the other device.
    @Published private(set) var offerCode: String?
    /// Carried by the QR link, while the pairing room is open.
    @Published private(set) var pairCode: String?
    /// Why automatic pairing is not available.
    @Published private(set) var pairError: String?

    var onFix: ((GpsFix) -> Void)?

    private var receiver: RemoteGpsReceiver?
    private var relay: MqttClient?

    /// The other device can still join.
    var isPending: Bool { state == .preparing || state == .waiting }
    /// There is no link, or it is over.
    var isOver: Bool { state == nil || state == .closed || state == .failed }

    deinit {
        relay?.close()
        if let receiver { DispatchQueue.main.async { receiver.close() } }
    }

    /// Starts a new link (an earlier one is dropped).
    func start() {
        stop()
        state = .preparing
        MainActor.assumeIsolated {
            let r = RemoteGpsReceiver()
            receiver = r
            r.onState = { [weak self] s, detail in self?.changed(s, detail) }
            r.onMessage = { [weak self] m in self?.received(m) }
            let offer = Task { try await r.offer() }
            openRoom(r, offer)
            Task { [weak self] in
                do {
                    let code = try await offer.value
                    if self?.receiver === r { self?.offerCode = code }
                } catch {
                    if self?.receiver === r { self?.changed(.failed, error.localizedDescription) }
                }
            }
        }
    }

    /// Completes the link with the answer code the other device shows.
    @MainActor
    func accept(answer: String) async throws {
        guard let receiver else { throw RemoteGpsError("Create a connection link first") }
        try await receiver.accept(answer: answer)
    }

    /// Drops the link.
    func stop() {
        closeRoom()
        if let r = receiver { MainActor.assumeIsolated { r.close() } }
        receiver = nil
        state = nil
        detail = nil
        offerCode = nil
        pairError = nil
    }

    private func changed(_ s: RemoteGpsReceiver.State, _ why: String?) {
        state = s
        detail = why
        if s == .connected || s == .closed || s == .failed {
            offerCode = nil
            closeRoom()
        }
    }

    private func received(_ m: RemoteGpsMessage) {
        switch m {
        case let .fix(f):
            if detail != nil { detail = nil }
            onFix?(f)
        case let .noFix(reason):
            let why = reason.isEmpty ? "The other device has no position yet" : reason
            if detail != why { detail = why }
        }
    }

    /// Joins the pairing room: answers the other device's hello with the offer, and completes the link with its answer.
    @MainActor
    private func openRoom(_ r: RemoteGpsReceiver, _ offer: Task<String, Error>) {
        let pairing = RemotePairing()
        let send = { [weak self] (m: RemotePairing.Message) in
            guard let sealed = try? pairing.seal(m) else { return }
            self?.relay?.publish(topic: pairing.topic("phone"), payload: sealed)
        }
        relay = MqttClient(
            broker: HostConstants.pairBroker, clientID: "\(HostConstants.pairTopicRoot)-emu-\(UUID().uuidString.prefix(12).lowercased())",
            topic: pairing.topic("emu"), keepAlive: HostConstants.pairKeepAliveSeconds, timeout: HostConstants.pairConnectTimeout,
            onConnect: { [weak self] in self?.pairCode = pairing.code },
            onMessage: { [weak self] payload in
                guard let self, self.receiver === r else { return }
                switch pairing.open(payload) {
                case .hello?:
                    Task { if let code = try? await offer.value { send(.offer(code)) } }
                case let .answer(code)?:
                    Task { @MainActor [weak self] in
                        guard r.state == .waiting else { return }
                        do { try await r.accept(answer: code) } catch {
                            if self?.receiver === r { self?.detail = error.localizedDescription }
                        }
                    }
                default:
                    break
                }
            },
            onClose: { [weak self] reason in
                self?.relay = nil
                self?.pairCode = nil
                self?.pairError = reason
            }
        )
    }

    private func closeRoom() {
        relay?.close()
        relay = nil
        pairCode = nil
    }
}
