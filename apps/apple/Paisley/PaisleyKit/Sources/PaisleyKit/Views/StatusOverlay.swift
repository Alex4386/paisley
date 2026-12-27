import SwiftUI

/// Covers the screen while no program runs: starting, preparing archive mounts, or on with no program. Its background
/// is opaque (the system's material over the last frame), so text never sits on the CE screen. Problems (crashes,
/// failures) are alerts.
struct StatusOverlay: View {
    @ObservedObject var session: EmulatorSession
    @ObservedObject var actions: DeviceActions

    var body: some View {
        content
            .alert(item: $session.problem) { problem in
                if problem.hasCrashReport {
                    return Alert(title: Text(problem.title), message: Text(problem.message),
                                 primaryButton: .default(Text("Show Details")) { actions.show(.stats) },
                                 secondaryButton: .cancel(Text("OK")))
                }
                return Alert(title: Text(problem.title), message: Text(problem.message), dismissButton: .default(Text("OK")))
            }
    }

    @ViewBuilder
    private var content: some View {
        switch session.phase {
        case .running, .idle:
            Color.clear.allowsHitTesting(false)
        case .booting:
            ProgressView()
                .controlSize(.large)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(.regularMaterial)
                .allowsHitTesting(false)
        case let .preparing(what, fraction):
            VStack(spacing: 12) {
                if let fraction {
                    ProgressView(value: fraction) { Text(what).lineLimit(2) }.frame(maxWidth: 280)
                } else {
                    ProgressView { Text(what).lineLimit(2) }
                }
                Button("Skip") { session.cancelPreparing() }
            }
            .padding()
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(.regularMaterial)
        case .ready:
            NoProgramView(session: session, actions: actions)
                .background(.regularMaterial)
        }
    }
}

/// The device is on with no program running.
struct NoProgramView: View {
    @ObservedObject var session: EmulatorSession
    @ObservedObject var actions: DeviceActions

    var body: some View {
        ViewThatFits(in: .vertical) {
            full
            compact
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    /// With the explanation, when the window is tall enough.
    private var full: some View {
        ContentUnavailableView {
            Label(waiting == nil ? "No Program Running" : "Storage Needed", systemImage: waiting == nil ? "app.dashed" : "externaldrive.badge.questionmark")
        } description: {
            if let exit = session.lastExit { Text(exit) }
            if let waiting {
                Text("\(session.profile.name) needs a folder or archive at \(waiting)." + (session.profile.autorun == nil ? "" : " Its program starts then."))
            } else {
                Text(Self.hint)
            }
        } actions: {
            // One below the other beside an open inspector.
            ViewThatFits(in: .horizontal) {
                HStack { buttons }.padding(.horizontal)
                VStack { buttons }
            }
        }
    }

    #if os(macOS)
    private static let hint = "Run a program, or mount a folder or archive first. You can also drop one here."
    #else
    private static let hint = "Run a program, or mount a folder or archive first."
    #endif

    /// The profile's mount point to fill first: its program's, else any empty one of a profile.
    private var waiting: String? {
        guard !session.profile.isDefaultDevice else { return nil }
        guard let exe = session.profile.autorun?.exe else { return session.emptyMounts.first }
        return session.isMounted(exe) ? nil : session.emptyMounts.first { exe.lowercased().hasPrefix($0.lowercased() + "\\") }
    }

    /// Only the buttons, for a small window.
    private var compact: some View {
        VStack(spacing: 8) { buttons }
            .padding(8)
    }

    @ViewBuilder
    private var buttons: some View {
        if let autorun = session.profile.autorun, waiting == nil {
            Button("Start \(EmulatorSession.fileName(autorun.exe))") { session.startAutorun() }
                .buttonStyle(.borderedProminent)
        }
        if session.programs.isEmpty {
            Button("Choose Program…") { actions.picker = .program }
        } else {
            Menu("Run Program") {
                ForEach(session.programs, id: \.self) { exe in
                    Button(exe) { session.run(exe) }
                }
                Divider()
                Button("Choose Program…") { actions.picker = .program }
            }
            .fixedSize()
        }
        Button("Mount Folder or Archive…") { actions.picker = .mount(waiting) }
        Button("Mount Archive from URL…") { actions.prompt = .mountURL }
    }
}
