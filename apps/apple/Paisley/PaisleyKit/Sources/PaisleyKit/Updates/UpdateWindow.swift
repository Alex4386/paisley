#if os(macOS)
import SwiftUI

/// The Software Update window and its menu item (Paisley > Check for Updates…).
public enum UpdateWindow {
    public static let id = "software-update"
}

public struct UpdateCommands: Commands {
    @Environment(\.openWindow) private var openWindow

    public init() {}

    public var body: some Commands {
        let _ = AppUpdater.shared.attach(showWindow: { openWindow(id: UpdateWindow.id) })
        CommandGroup(after: .appInfo) {
            Button("Check for Updates…") {
                openWindow(id: UpdateWindow.id)
                Task { await AppUpdater.shared.check(userInitiated: true) }
            }
        }
    }
}

public struct UpdateView: View {
    @ObservedObject private var updater = AppUpdater.shared
    @Environment(\.openURL) private var openURL

    public init() {}

    public var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            status
            Divider()
            Form {
                Toggle("Check Automatically", isOn: $updater.autoCheck)
                Picker("Updates From", selection: $updater.channel) {
                    ForEach(AppUpdater.Channel.allCases) { Text($0.label).tag($0) }
                }
            }
            Text(footnote)
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(20)
        .frame(width: 460)
    }

    @ViewBuilder private var status: some View {
        switch updater.state {
        case .idle:
            Label(updater.runningDescription, systemImage: "app.badge")
            Button("Check Now") { Task { await updater.check(userInitiated: true) } }
        case .checking:
            HStack { ProgressView().controlSize(.small); Text("Checking for updates…") }
        case .upToDate:
            Label("\(updater.runningDescription) is up to date.", systemImage: "checkmark.circle")
            Button("Check Again") { Task { await updater.check(userInitiated: true) } }
        case .available:
            Text(updater.foundTitle ?? "").font(.headline)
            Text("You have \(updater.runningDescription).").foregroundStyle(.secondary)
            if !updater.foundNotes.isEmpty {
                ScrollView { Text(updater.foundNotes).frame(maxWidth: .infinity, alignment: .leading).textSelection(.enabled) }
                    .frame(maxHeight: 180)
            }
            HStack {
                if let page = updater.foundPage { Button("Release Page") { openURL(page) } }
                Spacer()
                Button("Skip This Version") { updater.skipFound() }
                Button("Install and Relaunch") { updater.install() }.keyboardShortcut(.defaultAction)
            }
        case .downloading(let fraction):
            Text("Downloading \(updater.foundVersionText)…")
            ProgressView(value: fraction)
        case .installed:
            Label("The update is installed.", systemImage: "checkmark.circle")
            HStack {
                Spacer()
                Button("Relaunch Paisley") { updater.relaunch() }.keyboardShortcut(.defaultAction)
            }
        case .failed(let message):
            Label(message, systemImage: "exclamationmark.triangle").foregroundStyle(.orange)
            Button("Try Again") { Task { await updater.check(userInitiated: true) } }
        }
    }

    private var footnote: String {
        var s = "Updates come from Paisley's releases on GitHub, which sees the address a check comes from. "
        s += "A downloaded update is installed only if it matches its release's checksum and is signed as this Paisley is."
        if !updater.running.isRelease { s += " This build is not a release, so it checks only when asked." }
        if let last = updater.lastCheck { s += " Last checked \(last.formatted(date: .abbreviated, time: .shortened))." }
        return s
    }
}
#endif
