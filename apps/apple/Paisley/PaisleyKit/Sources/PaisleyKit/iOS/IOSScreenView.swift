#if os(iOS)
import SwiftUI
import UIKit
import WinceFFI

/// The CE screen on iOS: the latest frame in a nearest-neighbour layer, rotated and aspect-fitted. The first touch
/// is the stylus; a hardware keyboard types into the device.
final class IOSScreenView: UIView, ScreenSurface {
    let session: EmulatorSession
    private let screenLayer = CALayer()
    private weak var stylus: UITouch?

    init(session: EmulatorSession) {
        self.session = session
        super.init(frame: .zero)
        backgroundColor = .black
        isMultipleTouchEnabled = false
        screenLayer.magnificationFilter = .nearest
        screenLayer.contentsGravity = .resize
        screenLayer.backgroundColor = UIColor.black.cgColor
        layer.addSublayer(screenLayer)
        session.surface = self
        if let f = session.lastFrame { show(f) }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    override var canBecomeFirstResponder: Bool { true }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window != nil { becomeFirstResponder() }
    }

    func show(_ frame: CGImage) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        screenLayer.contents = frame
        CATransaction.commit()
    }

    func relayout() {
        setNeedsLayout()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let rect = session.rotation.fitRect(screen: session.screenSize, in: bounds, zoom: session.settings.zoom)
        let s = session.screenSize
        let scale = session.rotation.swapsAxes ? rect.width / max(s.height, 1) : rect.width / max(s.width, 1)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        screenLayer.bounds = CGRect(x: 0, y: 0, width: s.width * scale, height: s.height * scale)
        screenLayer.position = CGPoint(x: rect.midX, y: rect.midY)
        screenLayer.setAffineTransform(CGAffineTransform(rotationAngle: session.rotation.radians))
        CATransaction.commit()
    }

    private func point(_ t: UITouch) -> (x: Int32, y: Int32) {
        let rect = session.rotation.fitRect(screen: session.screenSize, in: bounds, zoom: session.settings.zoom)
        return session.rotation.screenPoint(t.location(in: self), rect: rect, screen: session.screenSize)
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard stylus == nil, let t = touches.first else { return }
        stylus = t
        session.pointer(Int32(WCE_POINTER_DOWN), point(t))
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let t = stylus, touches.contains(t) else { return }
        session.pointer(Int32(WCE_POINTER_MOVE), point(t))
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let t = stylus, touches.contains(t) else { return }
        stylus = nil
        session.pointer(Int32(WCE_POINTER_UP), point(t))
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        touchesEnded(touches, with: event)
    }

    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        var handled = false
        for p in presses {
            guard let key = p.key, let vk = IOSKeyMap.vk(key.keyCode) else { continue }
            let modified = !key.modifierFlags.intersection([.command, .control, .alternate]).isEmpty
            session.key(down: true, vk: vk, char: VK.character(vk: vk, typed: key.characters, modified: modified))
            handled = true
        }
        if !handled { super.pressesBegan(presses, with: event) }
    }

    override func pressesEnded(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        var handled = false
        for p in presses {
            guard let key = p.key, let vk = IOSKeyMap.vk(key.keyCode) else { continue }
            session.key(down: false, vk: vk, char: 0)
            handled = true
        }
        if !handled { super.pressesEnded(presses, with: event) }
    }

    override func pressesCancelled(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        pressesEnded(presses, with: event)
    }
}

/// IOSScreenView in SwiftUI; re-lays out when the rotation or screen size changes.
struct ScreenViewRepresentable: UIViewRepresentable {
    @ObservedObject var session: EmulatorSession

    func makeUIView(context: Context) -> IOSScreenView { IOSScreenView(session: session) }

    func updateUIView(_ view: IOSScreenView, context: Context) {
        _ = (session.rotation, session.screenSize)
        view.setNeedsLayout()
    }
}
#endif
