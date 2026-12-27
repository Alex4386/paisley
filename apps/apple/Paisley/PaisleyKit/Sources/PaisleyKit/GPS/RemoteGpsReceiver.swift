import Foundation
import WebKit

/// The receiving side of the browser shell's remote GPS link (gps/remote.ts): makes the offer and the data channel,
/// takes the answer, and reports what the other device sends. Apple's systems have WebRTC only in WebKit, so the
/// connection lives in a web view that is never shown; it loads nothing from the network.
@MainActor
final class RemoteGpsReceiver: NSObject, WKNavigationDelegate, WKScriptMessageHandler {
    enum State: Equatable {
        case preparing
        /// The codes are out; waiting for the other device.
        case waiting
        case connecting
        case connected
        case closed
        case failed
    }

    private(set) var state = State.preparing
    var onState: ((State, String?) -> Void)?
    var onMessage: ((RemoteGpsMessage) -> Void)?

    private static let handlerName = "link"
    private let web: WKWebView
    private var loaded: CheckedContinuation<Void, Error>?

    override init() {
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        // The view is in no window, which would otherwise suspend its page and the link with it.
        config.preferences.inactiveSchedulingPolicy = .none
        web = WKWebView(frame: .zero, configuration: config)
        super.init()
        config.userContentController.add(WeakHandler(self), name: Self.handlerName)
        web.navigationDelegate = self
    }

    /// Makes the connection and returns its offer code.
    func offer() async throws -> String {
        try await withCheckedThrowingContinuation { c in
            loaded = c
            web.loadHTMLString(Self.page, baseURL: nil)
        }
        let args: [String: Any] = ["ice": HostConstants.stunServers, "label": HostConstants.remoteGpsChannel, "ms": HostConstants.iceGatherTimeoutMs]
        let sdp = try await web.callAsyncJavaScript("return await offer(ice, label, ms)", arguments: args, contentWorld: .page) as? String
        guard let sdp, state == .preparing else { throw RemoteGpsError("Cancelled") }
        set(.waiting)
        return try RemoteCode.encode(.offer, sdp: sdp)
    }

    /// Completes the connection with the sender's answer code.
    func accept(answer code: String) async throws {
        guard state == .waiting else { throw RemoteGpsError("Create a connection link first") }
        let sdp = try RemoteCode.decode(.answer, code: code)
        do {
            _ = try await web.callAsyncJavaScript("await accept(sdp); return true", arguments: ["sdp": sdp], contentWorld: .page)
        } catch {
            throw RemoteGpsError("The other device's answer was not accepted")
        }
        if state == .waiting { set(.connecting) }
    }

    /// Drops the connection without reporting it.
    func close() {
        onState = nil
        onMessage = nil
        state = .closed
        loaded?.resume(throwing: RemoteGpsError("Cancelled"))
        loaded = nil
        web.evaluateJavaScript("hangUp()") { [web] _, _ in
            // Keeps the view alive until the page has hung up.
            web.configuration.userContentController.removeScriptMessageHandler(forName: Self.handlerName)
        }
    }

    private func set(_ s: State, _ detail: String? = nil) {
        guard state != .closed, state != .failed else { return }
        state = s
        onState?(s, detail)
    }

    // MARK: WebKit

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        loaded?.resume()
        loaded = nil
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) { failLoad(error) }
    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) { failLoad(error) }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        failLoad(RemoteGpsError("The link's web process ended"))
        set(.failed, "The link's web process ended")
    }

    private func failLoad(_ error: Error) {
        loaded?.resume(throwing: error)
        loaded = nil
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard let m = message.body as? [String: String] else { return }
        switch m["event"] {
        case "open": set(.connected)
        case "message": m["data"].flatMap(RemoteGpsMessage.init).map { onMessage?($0) }
        case "channel-closed": set(.closed, "The other device closed the link")
        case "failed": set(.failed, "The devices could not reach each other (both behind strict NAT?)")
        case "disconnected": if state == .connected { set(.connecting, "Connection lost, retrying…") }
        // The connection can come back without the channel ever closing.
        case "reconnected": if state == .connecting { set(.connected) }
        default: break
        }
    }

    /// The content controller keeps its handlers; this one does not keep the receiver.
    private final class WeakHandler: NSObject, WKScriptMessageHandler {
        private weak var target: RemoteGpsReceiver?
        init(_ target: RemoteGpsReceiver) { self.target = target }

        func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
            target?.userContentController(controller, didReceive: message)
        }
    }

    /// Codes carry the whole SDP (no trickle ICE), so offer() waits for ICE gathering, at most `ms`.
    private static let page = """
        <!doctype html><script>
        let pc = null, ch = null;
        const post = (event, data = '') => window.webkit.messageHandlers.\(handlerName).postMessage({ event, data });
        async function offer(ice, label, ms) {
          pc = new RTCPeerConnection({ iceServers: [{ urls: ice }] });
          pc.onconnectionstatechange = () => {
            if (pc.connectionState === 'failed') post('failed');
            else if (pc.connectionState === 'disconnected') post('disconnected');
            else if (pc.connectionState === 'connected' && ch.readyState === 'open') post('reconnected');
          };
          ch = pc.createDataChannel(label);
          ch.onopen = () => post('open');
          ch.onclose = () => post('channel-closed');
          ch.onmessage = (e) => { if (typeof e.data === 'string') post('message', e.data); };
          await pc.setLocalDescription(await pc.createOffer());
          if (pc.iceGatheringState !== 'complete') {
            await new Promise((done) => {
              setTimeout(done, ms);
              pc.onicegatheringstatechange = () => { if (pc.iceGatheringState === 'complete') done(); };
            });
          }
          return pc.localDescription.sdp;
        }
        const accept = (sdp) => pc.setRemoteDescription({ type: 'answer', sdp });
        function hangUp() { if (ch) ch.onclose = null; if (pc) pc.close(); }
        </script>
        """
}
