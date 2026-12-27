import SwiftUI
import WinceFFI

/// A device's inspector (the browser shell's side panel): Files, Log, GPS, Stats and Settings.
struct InspectorView: View {
    @ObservedObject var session: EmulatorSession
    @ObservedObject var actions: DeviceActions

    var body: some View {
        VStack(spacing: 0) {
            Picker("Panel", selection: $actions.inspectorTab) {
                ForEach(DeviceActions.InspectorTab.allCases) { tab in
                    Label(tab.rawValue, systemImage: tab.symbol).tag(tab)
                }
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .padding(8)
            Divider()
            switch actions.inspectorTab {
            case .files: FilesTab(session: session, actions: actions)
            case .log: LogView(logs: session.logs)
            case .gps: GpsTab(session: session, gps: session.gps)
            case .stats: StatsTab(session: session)
            case .settings: SettingsTab(session: session)
            }
            Divider()
            DeviceStatusBar(session: session, gps: session.gps)
        }
    }
}

/// What the device is doing, at the foot of the inspector (the browser shell's badges).
struct DeviceStatusBar: View {
    @ObservedObject var session: EmulatorSession
    @ObservedObject var gps: GpsController

    var body: some View {
        HStack {
            Label(state, systemImage: session.phase == .running ? "play.fill" : "stop.fill")
                .lineLimit(1)
                .truncationMode(.middle)
            Spacer()
            Label(gps.badge.text, systemImage: "location.fill").foregroundStyle(gpsColor).lineLimit(1)
        }
        .font(.caption)
        .foregroundStyle(.secondary)
        .padding(.horizontal, 10)
        .padding(.vertical, 6)
    }

    private var state: String {
        switch session.phase {
        case .idle: return "Off"
        case .preparing: return "Preparing storage"
        case .ready: return "No program"
        case .booting: return "Starting \(EmulatorSession.fileName(session.runningProgram))"
        case .running: return EmulatorSession.fileName(session.runningProgram)
        }
    }

    private var gpsColor: Color {
        switch gps.badge.level {
        case .off: return .secondary
        case .searching: return .orange
        case .good: return .green
        case .error: return .red
        }
    }
}

/// Emulator statistics and the last crash.
struct StatsTab: View {
    @ObservedObject var session: EmulatorSession

    var body: some View {
        Form {
            Section {
                LabeledContent("MIPS", value: String(format: "%.2f", session.stats.mips))
                LabeledContent("Frames/s", value: "\(session.stats.fps)")
                LabeledContent("API calls/s", value: "\(session.stats.apiCalls)")
                TimelineView(.periodic(from: .now, by: 1)) { ctx in
                    LabeledContent("Uptime", value: session.stats.startedAt.map { Self.uptime(ctx.date.timeIntervalSince($0)) } ?? "–")
                }
                LabeledContent("Program", value: session.runningProgram ?? "none")
                LabeledContent("Screen", value: "\(Int(session.screenSize.width)) × \(Int(session.screenSize.height))")
            }
            if let crash = session.lastCrash {
                Section("Last Crash") {
                    Text(crash.text).font(.system(.caption, design: .monospaced)).textSelection(.enabled)
                    Button("Copy Crash Report") { Pasteboard.copy(crash.text) }
                }
            }
        }
        .formStyle(.grouped)
    }

    static func uptime(_ t: TimeInterval) -> String {
        let s = Int(t)
        return String(format: "%d:%02d:%02d", s / 3600, s / 60 % 60, s % 60)
    }
}
