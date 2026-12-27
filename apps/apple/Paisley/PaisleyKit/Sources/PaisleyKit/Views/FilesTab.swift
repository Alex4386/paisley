import SwiftUI
#if os(macOS)
import AppKit
#endif

/// Storage (mount points) and the device's files. A double click (a tap on iOS) or Return opens a folder or runs a
/// program, with Shift it asks for arguments first; Delete goes up a folder.
struct FilesTab: View {
    private enum Item: Hashable {
        case mount(String)
        case entry(EmulatorSession.FileEntry)
    }

    @ObservedObject var session: EmulatorSession
    @ObservedObject var actions: DeviceActions
    @State private var entries: [EmulatorSession.FileEntry] = []
    @State private var missing = false
    @State private var address = "\\"
    @State private var selection: Item?

    var body: some View {
        VStack(spacing: 0) {
            List(selection: $selection) {
                Section("Storage") {
                    ForEach(session.mountStates) { m in mountRow(m).tag(Item.mount(m.cePath)) }
                    Button("Mount Folder or Archive…", systemImage: "externaldrive.badge.plus") { actions.picker = .mount(nil) }
                    Button("Mount Archive from URL…", systemImage: "globe") { actions.prompt = .mountURL }
                }
                Section {
                    if missing {
                        Text("This folder does not exist.").foregroundStyle(.secondary)
                    } else if entries.isEmpty {
                        Text("This folder is empty.").foregroundStyle(.secondary)
                    }
                    ForEach(entries) { e in entryRow(e).tag(Item.entry(e)) }
                } header: {
                    pathBar
                }
            }
            .contextMenu(forSelectionType: Item.self) { items in
                if let item = items.first { menu(item) }
            } primaryAction: { items in
                if let item = items.first { open(item, askArguments: Self.shiftHeld) }
            }
            .onKeyPress(.delete) {
                actions.browsePath = Self.parent(actions.browsePath)
                return .handled
            }
            Divider()
            Text(summary)
                .font(.caption)
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .truncationMode(.middle)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 10)
                .padding(.vertical, 4)
        }
        .onAppear(perform: load)
        .onChange(of: actions.browsePath) { load() }
        .onChange(of: session.phase) { load() }
        .onChange(of: session.mountStates) { old, new in
            // A fresh mount is where the user wants to look next.
            let before = Set(old.filter { $0.item != nil }.map(\.id))
            if let fresh = new.last(where: { $0.item != nil && !before.contains($0.id) }), !old.isEmpty { actions.browsePath = fresh.cePath }
            load()
        }
    }

    private var pathBar: some View {
        HStack(spacing: 6) {
            Button("Up", systemImage: "arrow.up") { actions.browsePath = Self.parent(actions.browsePath) }
                .disabled(actions.browsePath == "\\")
            TextField("Path", text: $address)
                .labelsHidden()
                .textFieldStyle(.roundedBorder)
                .font(.system(.caption, design: .monospaced))
                .textCase(nil)
                .autocorrectionDisabled()
                .onSubmit { actions.browsePath = DeviceProfile.normalizeCePath(address) ?? "\\" }
            Button("Refresh", systemImage: "arrow.clockwise", action: load)
            Button("Run Command…", systemImage: "terminal") { actions.prompt = .runCommand }
                .disabled(session.phase.isActive)
        }
        .labelStyle(.iconOnly)
        .buttonStyle(.borderless)
    }

    private var summary: String {
        var s = entries.count == 1 ? "1 item" : "\(entries.count) items"
        guard case let .entry(e)? = selection, entries.contains(e) else { return s }
        s += " · \(e.name)"
        if !e.isDir { s += " \(Self.size(e))" }
        if let d = e.modified { s += " · \(d.formatted(date: .abbreviated, time: .shortened))" }
        return s
    }

    private func mountRow(_ m: EmulatorSession.MountState) -> some View {
        Label {
            Text(m.cePath)
            Text(m.item ?? m.missing.map { "Not found: \($0)" } ?? "Empty")
        } icon: {
            Image(systemName: m.item == nil ? "externaldrive.badge.xmark" : "externaldrive.fill")
        }
    }

    private func entryRow(_ e: EmulatorSession.FileEntry) -> some View {
        LabeledContent {
            if !e.isDir { Text(Self.size(e)) }
        } label: {
            Label(e.name, systemImage: e.isDir ? "folder" : Self.isProgram(e) ? "app" : "doc").lineLimit(1)
        }
    }

    @ViewBuilder
    private func menu(_ item: Item) -> some View {
        switch item {
        case let .mount(ce):
            let m = session.mountStates.first { $0.cePath == ce }
            if m?.item != nil { Button("Browse") { actions.browsePath = ce } }
            Button(m?.item == nil ? "Choose…" : "Change…") { actions.picker = .mount(ce) }
            if let m, m.item != nil || m.added {
                Button(m.added ? "Remove" : "Eject", role: .destructive) { session.clearMount(ce) }
                    .disabled(session.phase.isActive)
            }
        case let .entry(e):
            if e.isDir { Button("Open") { open(item) } }
            if Self.isProgram(e) {
                Button("Run") { open(item) }.disabled(session.phase.isActive)
                Button("Run with Arguments…") { open(item, askArguments: true) }.disabled(session.phase.isActive)
            }
            Button("Copy Path") { Pasteboard.copy(Self.join(actions.browsePath, e.name)) }
        }
    }

    private func open(_ item: Item, askArguments: Bool = false) {
        switch item {
        case let .mount(ce):
            if session.mountStates.contains(where: { $0.cePath == ce && $0.item != nil }) { actions.browsePath = ce } else { actions.picker = .mount(ce) }
        case let .entry(e):
            let path = Self.join(actions.browsePath, e.name)
            if e.isDir { actions.browsePath = path } else if Self.isProgram(e), !session.phase.isActive {
                if askArguments { actions.prompt = .runWithArguments(path) } else { session.run(path) }
            }
        }
    }

    private func load() {
        let path = actions.browsePath
        address = path
        session.list(path) { result in
            guard path == actions.browsePath else { return }
            entries = (result ?? []).sorted(by: Self.order)
            missing = result == nil
        }
    }

    private static var shiftHeld: Bool {
        #if os(macOS)
        NSEvent.modifierFlags.contains(.shift)
        #else
        false
        #endif
    }

    private static func isProgram(_ e: EmulatorSession.FileEntry) -> Bool { !e.isDir && e.name.lowercased().hasSuffix(".exe") }

    private static func size(_ e: EmulatorSession.FileEntry) -> String {
        ByteCountFormatter.string(fromByteCount: Int64(e.size), countStyle: .file)
    }

    private static func order(_ a: EmulatorSession.FileEntry, _ b: EmulatorSession.FileEntry) -> Bool {
        a.isDir != b.isDir ? a.isDir : a.name.localizedStandardCompare(b.name) == .orderedAscending
    }

    static func join(_ dir: String, _ name: String) -> String {
        dir.hasSuffix("\\") ? dir + name : "\(dir)\\\(name)"
    }

    static func parent(_ path: String) -> String {
        guard let i = path.lastIndex(of: "\\"), i != path.startIndex else { return "\\" }
        return String(path[..<i])
    }
}
