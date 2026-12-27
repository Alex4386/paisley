#if os(iOS)
import SwiftUI
import UIKit

/// A booted device, full screen. The interface turns to the screen's orientation (landscape right for a landscape
/// device); controls sit beside the screen.
struct RunningView: View {
    @ObservedObject var session: EmulatorSession
    var onClose: () -> Void
    @StateObject private var actions = DeviceActions()

    /// The rotated CE screen is wider than tall.
    private var landscape: Bool {
        let d = session.rotation.displaySize(session.screenSize)
        return d.width >= d.height
    }

    var body: some View {
        GeometryReader { geo in
            let wide = geo.size.width >= geo.size.height
            ZStack {
                Color.black.ignoresSafeArea()
                if wide {
                    HStack(spacing: 0) {
                        screen
                        controls(vertical: true)
                    }
                } else {
                    VStack(spacing: 0) {
                        screen
                        controls(vertical: false)
                    }
                }
            }
        }
        .inspector(isPresented: $actions.showInspector) {
            NavigationStack {
                InspectorView(session: session, actions: actions)
                    .toolbar { Button("Done") { actions.showInspector = false } }
            }
        }
        .deviceActions(session: session, actions: actions)
        // Black around the screen: menus, sheets and the panels are dark too, so they read against it.
        .preferredColorScheme(.dark)
        .statusBarHidden()
        .persistentSystemOverlays(.hidden)
        .onAppear {
            UIApplication.shared.isIdleTimerDisabled = true
            applyOrientation()
            session.boot()
        }
        .onDisappear {
            UIApplication.shared.isIdleTimerDisabled = false
            session.powerOff()
            OrientationDelegate.lock(.all)
        }
        .onChange(of: session.rotation) { applyOrientation() }
        .onChange(of: session.screenSize) { applyOrientation() }
    }

    /// The CE screen with the status over it (only over it: the controls beside it stay usable).
    private var screen: some View {
        ScreenViewRepresentable(session: session)
            .overlay { StatusOverlay(session: session, actions: actions) }
    }

    private func applyOrientation() {
        if landscape {
            OrientationDelegate.lock(.landscape, preferred: .landscapeRight)
        } else {
            OrientationDelegate.lock(.portrait, preferred: .portrait)
        }
    }

    private func close() {
        session.shutdown()
        onClose()
    }

    /// System buttons beside the screen: close, rotate, the panels (the inspector, with its own tabs), and a menu with
    /// the rest of the macOS menu bar's commands, short enough to fit beside a landscape screen.
    @ViewBuilder
    private func controls(vertical: Bool) -> some View {
        // Drawn by RoundControl, not tinted: a tint would reach into the menu and wash out its icons and text.
        let buttons = Group {
            Button(action: close) { RoundControl(title: "Close", systemImage: "xmark") }
            Button { session.rotation = session.rotation.rotatedRight } label: {
                RoundControl(title: "Rotate Right", systemImage: "rotate.right")
            }
            Button { actions.showInspector.toggle() } label: { RoundControl(title: "Panels", systemImage: "sidebar.right") }
            Menu {
                deviceMenu
            } label: {
                RoundControl(title: "More", systemImage: "ellipsis")
            }
            .menuStyle(.button)
        }
        .buttonStyle(.plain)
        if vertical {
            VStack(spacing: 14) { buttons }.padding(.horizontal, 8)
        } else {
            HStack(spacing: 14) { buttons }.padding(.vertical, 8)
        }
    }

    /// Short enough to fit above the button in landscape: only what applies now (no greyed-out rows), the storage
    /// commands in a submenu, and no Rotate Left (the rotate button is beside it).
    @ViewBuilder
    private var deviceMenu: some View {
        Section {
            if session.phase.isActive {
                Button("Stop", systemImage: "stop.fill") { session.shutdown() }
            } else {
                Button("Run Program…", systemImage: "app") { actions.picker = .program }
                Button("Run Command…", systemImage: "terminal") { actions.prompt = .runCommand }
            }
            Button("Restart Device", systemImage: "arrow.clockwise") { session.restart() }
        }
        Section {
            Menu {
                Button("Mount Folder or Archive…", systemImage: "externaldrive.badge.plus") { actions.picker = .mount(nil) }
                Button("Mount Archive from URL…", systemImage: "globe") { actions.prompt = .mountURL }
            } label: {
                Label("Storage", systemImage: "externaldrive")
            }
            Button("Device Settings", systemImage: "slider.horizontal.3") { actions.show(.settings) }
            Picker(selection: $session.settings.gpsMode) {
                ForEach(DeviceSettings.GpsMode.allCases) { Text($0.label).tag($0) }
            } label: {
                Label("GPS", systemImage: "location")
            }
            .pickerStyle(.menu)
            Picker(selection: $session.settings.zoom) {
                ForEach(DeviceSettings.Zoom.allCases) { Text($0.label).tag($0) }
            } label: {
                Label("Zoom", systemImage: "plus.magnifyingglass")
            }
            .pickerStyle(.menu)
        }
    }
}

/// A round button beside the screen: a white symbol on a light disc, readable on black.
private struct RoundControl: View {
    let title: String
    let systemImage: String

    var body: some View {
        Image(systemName: systemImage)
            .font(.system(size: HostConstants.runningControlSymbolSize, weight: .semibold))
            .foregroundStyle(.white)
            .frame(width: HostConstants.runningControlSize, height: HostConstants.runningControlSize)
            .background(Circle().fill(.white.opacity(HostConstants.runningControlFillOpacity)))
            .contentShape(Circle())
            .accessibilityLabel(title)
    }
}
#endif
