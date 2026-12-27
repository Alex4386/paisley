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
        let buttons = Group {
            Button("Close", systemImage: "xmark", action: close)
            Button("Rotate Right", systemImage: "rotate.right") { session.rotation = session.rotation.rotatedRight }
            Button("Panels", systemImage: "sidebar.right") { actions.showInspector.toggle() }
            Menu {
                deviceMenu
            } label: {
                Label("More", systemImage: "ellipsis")
            }
        }
        .labelStyle(.iconOnly)
        .buttonStyle(.bordered)
        .buttonBorderShape(.circle)
        .controlSize(.large)
        .tint(.white)
        if vertical {
            VStack(spacing: 14) { buttons }.padding(.horizontal, 8)
        } else {
            HStack(spacing: 14) { buttons }.padding(.vertical, 8)
        }
    }

    @ViewBuilder
    private var deviceMenu: some View {
        Section {
            Button("Run Program…", systemImage: "app") { actions.picker = .program }
                .disabled(session.phase.isActive)
            Button("Run Command…", systemImage: "terminal") { actions.prompt = .runCommand }
                .disabled(session.phase.isActive)
            Button("Stop", systemImage: "stop.fill") { session.shutdown() }
                .disabled(!session.phase.isActive)
            Button("Restart Device", systemImage: "arrow.clockwise") { session.restart() }
        }
        Section {
            Button("Mount Folder or Archive…", systemImage: "externaldrive.badge.plus") { actions.picker = .mount(nil) }
            Button("Mount Archive from URL…", systemImage: "globe") { actions.prompt = .mountURL }
        }
        Section {
            Button("Rotate Left", systemImage: "rotate.left") { session.rotation = session.rotation.rotatedLeft }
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
#endif
