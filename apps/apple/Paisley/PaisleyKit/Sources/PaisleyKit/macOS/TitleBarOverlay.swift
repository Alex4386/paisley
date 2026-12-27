#if os(macOS)
import AppKit
import SwiftUI

/// The title bar of a device window, which QuickTime Player-style hides while the screen is used: it shows when the
/// pointer rests at the top of the window (after a moment, so a quick click on the top of the CE screen still reaches
/// the program) and hides when the pointer leaves it. While it shows, it moves the window (double-click zooms, as
/// the system's title bar does) and the window's buttons show with it.
struct TitleBarHover: ViewModifier {
    let title: String
    let window: NSWindow?
    @State private var shown = false
    @State private var pending: DispatchWorkItem?

    func body(content: Content) -> some View {
        content
            .overlay(alignment: .top) {
                if shown {
                    ZStack {
                        WindowDragArea()
                        Text(title)
                            .font(.system(size: NSFont.systemFontSize, weight: .semibold))
                            .lineLimit(1)
                            .padding(.horizontal, HostConstants.titleBarButtonsWidth)
                            .allowsHitTesting(false)
                    }
                    .frame(height: HostConstants.titleBarHeight)
                    .frame(maxWidth: .infinity)
                    .background(.bar)
                    .transition(.opacity)
                }
            }
            .onContinuousHover { phase in
                switch phase {
                case let .active(p): schedule(p.y < HostConstants.titleBarHeight)
                case .ended: schedule(false)
                }
            }
            .onChange(of: shown, initial: true) { setButtons(hidden: !shown) }
            .onChange(of: window) { setButtons(hidden: !shown) }
    }

    /// Shows the bar after the reveal delay, or hides it after the hide delay; a change of mind cancels the other.
    private func schedule(_ show: Bool) {
        guard show != shown else {
            pending?.cancel()
            pending = nil
            return
        }
        guard pending == nil else { return }
        let work = DispatchWorkItem {
            pending = nil
            if window?.styleMask.contains(.fullScreen) == true && show { return }
            withAnimation(.easeInOut(duration: 0.15)) { shown = show }
        }
        pending = work
        let delay = show ? HostConstants.titleBarRevealDelay : HostConstants.titleBarHideDelay
        DispatchQueue.main.asyncAfter(deadline: .now() + delay, execute: work)
    }

    private func setButtons(hidden: Bool) {
        for b: NSWindow.ButtonType in [.closeButton, .miniaturizeButton, .zoomButton] {
            window?.standardWindowButton(b)?.isHidden = hidden
        }
    }
}

/// Moves the window when dragged, and zooms or minimizes it on a double-click as the user's setting says.
private struct WindowDragArea: NSViewRepresentable {
    final class DragView: NSView {
        override var mouseDownCanMoveWindow: Bool { true }

        override func mouseDown(with event: NSEvent) {
            guard let window else { return }
            if event.clickCount == 2 {
                let action = UserDefaults.standard.string(forKey: "AppleActionOnDoubleClick")
                if action == "Minimize" { window.performMiniaturize(nil) } else if action != "None" { window.performZoom(nil) }
                return
            }
            window.performDrag(with: event)
        }
    }

    func makeNSView(context: Context) -> DragView { DragView() }
    func updateNSView(_ view: DragView, context: Context) {}
}

extension View {
    func titleBarOnHover(_ title: String, window: NSWindow?) -> some View {
        modifier(TitleBarHover(title: title, window: window))
    }
}
#endif
