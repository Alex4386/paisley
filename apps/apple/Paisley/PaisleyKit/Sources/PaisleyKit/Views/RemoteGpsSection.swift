import CoreImage.CIFilterBuiltins
import SwiftUI

/// GPS from another device (the browser shell's Remote source): a phone opens the sender page from a QR code and its
/// position comes over WebRTC. The codes by hand remain for when the pairing relay is out of reach.
struct RemoteGpsSection: View {
    @ObservedObject var link: RemoteGpsLink
    @AppStorage(HostConstants.senderPageKey) private var senderPage = HostConstants.defaultSenderPage
    @State private var answer = ""
    @State private var error: String?

    var body: some View {
        Section {
            LabeledContent("Link", value: status)
            if let detail = link.detail { Text(detail).foregroundStyle(link.state == .failed ? .red : .secondary) }
            if link.isOver {
                Button(link.state == nil ? "Link a Device" : "Link Again") {
                    error = nil
                    answer = ""
                    link.start()
                }
                .disabled(page == nil)
            } else {
                Button("Unlink") { link.stop() }
            }
            if link.isPending {
                if let url = url(link.pairCode) {
                    Text("Scan this with the phone, or open the link on any device with GPS, and allow location access there. It connects by itself.")
                    linkRows(url)
                    if link.offerCode != nil {
                        DisclosureGroup("Not connecting? Link by hand") { byHand }
                    }
                } else if let why = link.pairError {
                    Text("Automatic pairing is not available: \(why).").foregroundStyle(.orange)
                    byHand
                } else {
                    ProgressView("Preparing the link…").controlSize(.small)
                }
            }
            if let error { Text(error).foregroundStyle(.red) }
        } header: {
            Text("Another Device")
        } footer: {
            Text("The devices talk directly (WebRTC; Google's STUN server only tells each its public address). To pair, they swap their connection details through a public MQTT relay (broker.emqx.io), encrypted with a key only the QR code holds. Keep the page open on the other device, with its screen on.")
        }
        Section {
            TextField("Sender Page", text: $senderPage, prompt: Text(HostConstants.defaultSenderPage))
                .autocorrectionDisabled()
            if page == nil { Text("Enter the https address of the browser shell.").foregroundStyle(.red) }
        } footer: {
            Text("The address the browser shell (wince/dist) is served at. The other device opens it; phones give their location to https pages only.")
        }
    }

    private var status: String {
        switch link.state {
        case nil: return "Not linked"
        case .preparing?: return "Preparing"
        case .waiting?: return "Waiting for the other device"
        case .connecting?: return "Connecting"
        case .connected?: return "Linked"
        case .closed?: return "Closed"
        case .failed?: return "Failed"
        }
    }

    private var page: URL? {
        guard let u = URL(string: senderPage.trimmingCharacters(in: .whitespaces)), ["http", "https"].contains(u.scheme?.lowercased() ?? ""), u.host != nil
        else { return nil }
        return u
    }

    private func url(_ code: String?) -> URL? {
        guard let code, let page else { return nil }
        return RemoteCode.senderLink(page: page, code: code)
    }

    @ViewBuilder
    private func linkRows(_ url: URL) -> some View {
        QrCode(text: url.absoluteString)
            .frame(maxWidth: 220)
            .frame(maxWidth: .infinity)
        HStack {
            Button("Copy Link") { Pasteboard.copy(url.absoluteString) }
            ShareLink(item: url)
        }
    }

    @ViewBuilder
    private var byHand: some View {
        if let url = url(link.offerCode) {
            Text("Open this link on the other device and allow location access there:")
            linkRows(url)
            Text("It shows an answer code. Bring it back here:")
            TextField("Answer Code", text: $answer, prompt: Text("A…"))
                .font(.system(.caption, design: .monospaced))
                .autocorrectionDisabled()
            Button("Connect", action: connect)
                .disabled(answer.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        } else {
            ProgressView().controlSize(.small)
        }
    }

    private func connect() {
        error = nil
        Task { @MainActor in
            do {
                try await link.accept(answer: answer)
                answer = ""
            } catch {
                self.error = error.localizedDescription
            }
        }
    }
}

/// A QR code, dark on white in both appearances so that phones read it.
struct QrCode: View {
    let text: String

    var body: some View {
        if let image = Self.image(text) {
            Image(decorative: image, scale: 1)
                .interpolation(.none)
                .resizable()
                .aspectRatio(1, contentMode: .fit)
                .padding(12)
                .background(.white)
                .accessibilityLabel("QR code of the link")
        }
    }

    private static func image(_ text: String) -> CGImage? {
        let f = CIFilter.qrCodeGenerator()
        f.message = Data(text.utf8)
        f.correctionLevel = "L"
        guard let out = f.outputImage else { return nil }
        return CIContext().createCGImage(out, from: out.extent)
    }
}
