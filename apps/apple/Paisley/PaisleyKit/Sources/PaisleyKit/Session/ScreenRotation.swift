import CoreGraphics

/// Clockwise rotation of the emulated screen on the host display, and the mapping of host points back to
/// CE screen pixels.
enum ScreenRotation: Int, CaseIterable {
    case none = 0
    case right = 90
    case upsideDown = 180
    case left = 270

    init(degrees: Int) {
        let d = ((degrees % 360) + 360) % 360
        self = ScreenRotation(rawValue: (d / 90) * 90) ?? .none
    }

    var radians: CGFloat { CGFloat(rawValue) * .pi / 180 }
    var swapsAxes: Bool { self == .right || self == .left }

    var rotatedRight: ScreenRotation { ScreenRotation(degrees: rawValue + 90) }
    var rotatedLeft: ScreenRotation { ScreenRotation(degrees: rawValue + 270) }

    /// Size of a w x h screen once rotated.
    func displaySize(_ s: CGSize) -> CGSize {
        swapsAxes ? CGSize(width: s.height, height: s.width) : s
    }

    /// The rotated screen's rect centred in `bounds` for a zoom: a fixed scale, the largest whole-number scale that
    /// fits (at least 1), or the largest scale that fits.
    func fitRect(screen: CGSize, in bounds: CGRect, zoom: DeviceSettings.Zoom = .fill) -> CGRect {
        let d = displaySize(screen)
        guard d.width > 0, d.height > 0 else { return .zero }
        let fit = min(bounds.width / d.width, bounds.height / d.height)
        let scale: CGFloat
        switch zoom {
        case .fill: scale = fit
        case .fit: scale = max(1, fit.rounded(.down))
        // A fixed size larger than the window (made smaller by hand, or a bigger screen chosen) fits instead of being
        // cut off.
        default: scale = min(zoom.scale ?? fit, fit)
        }
        let w = d.width * scale, h = d.height * scale
        return CGRect(x: bounds.midX - w / 2, y: bounds.midY - h / 2, width: w, height: h)
    }

    /// CE screen pixel under `p`, a point in a top-left-origin space where the rotated screen fills `rect`.
    func screenPoint(_ p: CGPoint, rect: CGRect, screen: CGSize) -> (x: Int32, y: Int32) {
        let d = displaySize(screen)
        let u = (p.x - rect.minX) / rect.width * d.width
        let v = (p.y - rect.minY) / rect.height * d.height
        let (x, y): (CGFloat, CGFloat)
        switch self {
        case .none: (x, y) = (u, v)
        case .right: (x, y) = (v, screen.height - u)
        case .upsideDown: (x, y) = (screen.width - u, screen.height - v)
        case .left: (x, y) = (screen.width - v, u)
        }
        let cx = min(max(x.rounded(.down), 0), max(screen.width - 1, 0))
        let cy = min(max(y.rounded(.down), 0), max(screen.height - 1, 0))
        return (Int32(cx), Int32(cy))
    }
}
