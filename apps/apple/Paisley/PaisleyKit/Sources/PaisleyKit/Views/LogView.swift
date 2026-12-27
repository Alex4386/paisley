import SwiftUI
import WinceFFI

/// The emulator's log (the browser shell's Log panel): level and source filters, search, autoscroll, copy and clear.
/// Refreshed while visible.
struct LogView: View {
    let logs: LogBuffer
    @State private var lines: [LogBuffer.Line] = []
    @State private var levels: Set<Int32> = [Int32(WCE_LOG_INFO), Int32(WCE_LOG_WARN), Int32(WCE_LOG_ERROR)]
    @State private var source = ""
    @State private var search = ""
    @State private var follows = true
    private let refresh = Timer.publish(every: 1, on: .main, in: .common).autoconnect()

    private static let allLevels: [(level: Int32, label: String)] = [
        (Int32(WCE_LOG_DEBUG), "Debug"), (Int32(WCE_LOG_INFO), "Info"), (Int32(WCE_LOG_WARN), "Warn"), (Int32(WCE_LOG_ERROR), "Error"),
    ]

    private static let time: DateFormatter = {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "HH:mm:ss.SSS"
        return f
    }()

    private var sources: [String] { Array(Set(lines.map(\.source))).sorted() }

    var body: some View {
        let shown = lines.filter { l in
            levels.contains(l.level) && (source.isEmpty || l.source == source)
                && (search.isEmpty || l.text.localizedCaseInsensitiveContains(search) || l.source.localizedCaseInsensitiveContains(search))
        }
        VStack(spacing: 0) {
            VStack(spacing: 6) {
                HStack {
                    ForEach(Self.allLevels, id: \.level) { l in
                        Toggle(l.label, isOn: Binding(get: { levels.contains(l.level) },
                                                      set: { if $0 { levels.insert(l.level) } else { levels.remove(l.level) } }))
                            .toggleStyle(.button)
                    }
                    Spacer()
                    Picker("Source", selection: $source) {
                        Text("All Sources").tag("")
                        ForEach(sources, id: \.self) { Text($0).tag($0) }
                    }
                    .labelsHidden()
                    .fixedSize()
                }
                TextField("Search", text: $search, prompt: Text("Search"))
                    .textFieldStyle(.roundedBorder)
                HStack {
                    Toggle("Autoscroll", isOn: $follows)
                        #if os(macOS)
                        .toggleStyle(.checkbox)
                        #endif
                        .fixedSize()
                    Text("\(shown.count) / \(lines.count) lines").monospacedDigit().foregroundStyle(.secondary).lineLimit(1)
                    Spacer()
                    Button("Copy", systemImage: "doc.on.doc") { Pasteboard.copy(shown.map(Self.format).joined(separator: "\n")) }
                        .disabled(shown.isEmpty)
                    Button("Clear", systemImage: "trash") {
                        logs.clear()
                        lines = []
                    }
                }
                .labelStyle(.iconOnly)
                .font(.caption)
            }
            .controlSize(.small)
            .padding(8)
            ScrollViewReader { proxy in
                List(shown) { line in
                    Text(Self.format(line))
                        .font(.system(.caption, design: .monospaced))
                        .foregroundStyle(color(line.level))
                        .textSelection(.enabled)
                        .id(line.id)
                }
                .listStyle(.plain)
                .onAppear { if let last = shown.last { proxy.scrollTo(last.id, anchor: .bottom) } }
                .onChange(of: shown.last?.id) { if follows, let last = shown.last { proxy.scrollTo(last.id, anchor: .bottom) } }
                .onChange(of: follows) { if follows, let last = shown.last { proxy.scrollTo(last.id, anchor: .bottom) } }
            }
        }
        .onAppear { lines = logs.snapshot() }
        .onReceive(refresh) { _ in lines = logs.snapshot() }
    }

    /// "12:34:56.789 WARN  [source] text", as the browser shell writes it.
    static func format(_ line: LogBuffer.Line) -> String {
        "\(time.string(from: line.time)) \(line.levelName.uppercased().padding(toLength: 5, withPad: " ", startingAt: 0)) [\(line.source)] \(line.text)"
    }

    private func color(_ level: Int32) -> Color {
        if level >= Int32(WCE_LOG_ERROR) { return .red }
        if level >= Int32(WCE_LOG_WARN) { return .orange }
        return level <= Int32(WCE_LOG_DEBUG) ? .secondary : .primary
    }
}
