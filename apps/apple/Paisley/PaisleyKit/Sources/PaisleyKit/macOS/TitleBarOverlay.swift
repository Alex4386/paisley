#if os(macOS)
import AppKit
import SwiftUI

/// The title bar of a device window, which QuickTime Player-style hides while the screen is used: it shows when the
/// pointer rests at the top of the window (after a moment, so a quick pass over it does not flash it) and hides when
/// the pointer leaves it. It takes the window's own title bar band, beside the window's buttons, which show with it;
/// while it shows it moves the window (double-click zooms, as the system's title bar does). The window's own controls
/// (`trailing`) sit at its end, over the screen (not over an inspector beside it).
struct TitleBarHover<Trailing: View>: ViewModifier {
    let title: String
    let window: NSWindow?
    let trailing: Trailing
    @State private var shown = false
    @State private var pending: DispatchWorkItem?

    func body(content: Content) -> some View {
        content
            // The whole window, so the bar and the pointer's position are in the title bar band.
            .ignoresSafeArea(edges: .top)
            .overlay(alignment: .top) {
                if shown {
                    ZStack {
                        WindowDragArea()
                        Text(title)
                            .font(.system(size: NSFont.systemFontSize, weight: .semibold))
                            .lineLimit(1)
                            .padding(.horizontal, HostConstants.titleBarButtonsWidth)
                            .allowsHitTesting(false)
                        HStack {
                            Spacer()
                            trailing
                        }
                        .padding(.trailing, HostConstants.titleBarTrailingPadding)
                    }
                    .frame(height: HostConstants.titleBarHeight)
                    .frame(maxWidth: .infinity)
                    .background(.bar)
                    .ignoresSafeArea(edges: .top)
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
    func titleBarOnHover<Trailing: View>(_ title: String, window: NSWindow?,
                                         @ViewBuilder trailing: () -> Trailing = { EmptyView() }) -> some View {
        modifier(TitleBarHover(title: title, window: window, trailing: trailing()))
    }
}
#endif
