#if os(macOS)
import AppKit
import WinceFFI

/// The CE screen: the latest frame in a nearest-neighbour layer, rotated and aspect-fitted, with mouse and keyboard
/// forwarded to the emulator. ⌘-drag moves the window.
final class MacScreenView: NSView, ScreenSurface {
    let session: EmulatorSession
    private let screenLayer = CALayer()
    private var pressed = false
    private var heldModifiers: NSEvent.ModifierFlags = []

    init(session: EmulatorSession) {
        self.session = session
        super.init(frame: .zero)
        wantsLayer = true
        layer?.backgroundColor = NSColor.black.cgColor
        screenLayer.magnificationFilter = .nearest
        screenLayer.minificationFilter = .linear
        screenLayer.contentsGravity = .resize
        screenLayer.backgroundColor = NSColor.black.cgColor
        layer?.addSublayer(screenLayer)
        session.surface = self
        if let f = session.lastFrame { show(f) }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    override var acceptsFirstResponder: Bool { true }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override var mouseDownCanMoveWindow: Bool { false }

    func show(_ frame: CGImage) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        screenLayer.contents = frame
        CATransaction.commit()
    }

    /// Full screen fills the display, whatever the window's zoom is.
    private var zoom: DeviceSettings.Zoom { window?.styleMask.contains(.fullScreen) == true ? .fill : session.settings.zoom }

    /// Lays the screen layer out for the current size and rotation.
    func relayout() {
        needsLayout = true
    }

    override func layout() {
        super.layout()
        let rect = session.rotation.fitRect(screen: session.screenSize, in: bounds, zoom: zoom)
        let s = session.screenSize
        let scale = session.rotation.swapsAxes ? rect.width / max(s.height, 1) : rect.width / max(s.width, 1)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        screenLayer.bounds = CGRect(x: 0, y: 0, width: s.width * scale, height: s.height * scale)
        screenLayer.position = CGPoint(x: rect.midX, y: rect.midY)
        // The view's layer is y-up, so a clockwise turn is a negative angle.
        screenLayer.setAffineTransform(CGAffineTransform(rotationAngle: -session.rotation.radians))
        screenLayer.contentsScale = window?.backingScaleFactor ?? 2
        CATransaction.commit()
    }

    /// CE pixel under the event, in a top-left-origin space.
    private func screenPoint(_ e: NSEvent) -> (x: Int32, y: Int32) {
        let p = convert(e.locationInWindow, from: nil)
        let topLeft = CGPoint(x: p.x, y: bounds.height - p.y)
        let r = session.rotation.fitRect(screen: session.screenSize, in: bounds, zoom: zoom)
        let flipped = CGRect(x: r.minX, y: bounds.height - r.maxY, width: r.width, height: r.height)
        return session.rotation.screenPoint(topLeft, rect: flipped, screen: session.screenSize)
    }

    override func mouseDown(with e: NSEvent) {
        window?.makeFirstResponder(self)
        if e.modifierFlags.contains(.command) {
            window?.performDrag(with: e)
            return
        }
        pressed = true
        session.pointer(Int32(WCE_POINTER_DOWN), screenPoint(e))
    }

    override func mouseDragged(with e: NSEvent) {
        if pressed { session.pointer(Int32(WCE_POINTER_MOVE), screenPoint(e)) }
    }

    override func mouseUp(with e: NSEvent) {
        guard pressed else { return }
        pressed = false
        session.pointer(Int32(WCE_POINTER_UP), screenPoint(e))
    }

    override func keyDown(with e: NSEvent) {
        guard let vk = MacKeyMap.vk(keyCode: e.keyCode) else { return super.keyDown(with: e) }
        let modified = !e.modifierFlags.intersection([.command, .control, .option]).isEmpty
        session.key(down: true, vk: vk, char: VK.character(vk: vk, typed: e.characters, modified: modified))
    }

    override func keyUp(with e: NSEvent) {
        guard let vk = MacKeyMap.vk(keyCode: e.keyCode) else { return super.keyUp(with: e) }
        session.key(down: false, vk: vk, char: 0)
    }

    override func flagsChanged(with e: NSEvent) {
        guard let flag = MacKeyMap.modifierFlag(keyCode: e.keyCode), let vk = MacKeyMap.vk(keyCode: e.keyCode) else {
            return super.flagsChanged(with: e)
        }
        let down = e.modifierFlags.contains(flag)
        if down == heldModifiers.contains(flag) { return }
        if down { heldModifiers.insert(flag) } else { heldModifiers.remove(flag) }
        session.key(down: down, vk: vk, char: 0)
    }
}
#endif
