import SwiftUI
import UniformTypeIdentifiers

/// GPS outputs: device, protocol, and the NMEA sentences of an NMEA output.
struct GpsOutputsEditor: View {
    @Binding var outputs: [DeviceSettings.GpsOutput]

    var body: some View {
        if outputs.isEmpty {
            Text("No outputs: every COMn: port carries NMEA.").foregroundStyle(.secondary)
        }
        ForEach(outputs.indices, id: \.self) { i in
            row(i)
        }
        let free = HostConstants.gpsDeviceSuggestions.first { d in !outputs.contains { $0.device == d } }
        Button("Add Output", systemImage: "plus") {
            if let free { outputs.append(.init(device: free, protocol: "nmea")) }
        }
        .disabled(free == nil)
    }

    @ViewBuilder
    private func row(_ i: Int) -> some View {
        let out = outputs[i]
        HStack {
            Picker("Device", selection: Binding(get: { out.device }, set: { outputs[i].device = $0 })) {
                ForEach(HostConstants.gpsDeviceSuggestions.filter { d in d == out.device || !outputs.contains { $0.device == d } }, id: \.self) {
                    Text($0).tag($0)
                }
                if !HostConstants.gpsDeviceSuggestions.contains(out.device) { Text(out.device).tag(out.device) }
            }
            Picker("Protocol", selection: Binding(get: { out.protocol }, set: {
                outputs[i].protocol = $0
                outputs[i].sentences = nil
            })) {
                ForEach(HostConstants.gpsProtocols, id: \.id) { Text($0.label).tag($0.id) }
            }
            .labelsHidden()
            Button("Remove \(out.device)", systemImage: "trash", role: .destructive) { outputs.remove(at: i) }
                .labelStyle(.iconOnly)
                .buttonStyle(.borderless)
        }
        if out.protocol == "nmea" {
            let on = out.sentences?.isEmpty == false ? out.sentences! : HostConstants.nmeaSentences
            HStack {
                ForEach(HostConstants.nmeaSentences, id: \.self) { s in
                    Toggle(s, isOn: Binding(get: { on.contains(s) }, set: { enabled in
                        let next = HostConstants.nmeaSentences.filter { $0 == s ? enabled : on.contains($0) }
                        // An NMEA output sends at least one sentence.
                        guard !next.isEmpty else { return }
                        outputs[i].sentences = next.count == HostConstants.nmeaSentences.count ? nil : next
                    }))
                    .toggleStyle(.button)
                    .font(.system(.caption, design: .monospaced))
                }
            }
        }
    }
}

/// Registry seed values as rows (hive, key, name, type, data), with the JSON on demand. Rows are saved once all of
/// them are valid (the emulator's parser decides).
struct RegistrySeedEditor: View {
    @Binding var text: String
    @State private var rows: [Row] = []
    @State private var loadedText: String?

    struct Row: Identifiable, Equatable {
        let id = UUID()
        var hive = HostConstants.registryHives[0]
        var path = ""
        var name = ""
        var type = HostConstants.registryTypes[0]
        var data = ""
    }

    var body: some View {
        Group {
            ForEach($rows) { $row in
                rowView($row)
            }
            Button("Add Value", systemImage: "plus") { rows.append(Row()) }
            JsonSection(key: "registrySeed", text: $text)
        }
        .onAppear(perform: load)
        .onChange(of: text) { if text != loadedText { load() } }
        .onChange(of: rows) { save() }
    }

    @ViewBuilder
    private func rowView(_ row: Binding<Row>) -> some View {
        VStack(alignment: .leading) {
            HStack {
                Picker("Hive", selection: row.hive) {
                    ForEach(HostConstants.registryHives, id: \.self) { Text($0).tag($0) }
                }
                .labelsHidden()
                .fixedSize()
                TextField("Key", text: row.path, prompt: Text("SOFTWARE\\Vendor\\Product"))
                    .labelsHidden()
                Button("Remove Value", systemImage: "trash", role: .destructive) { rows.removeAll { $0.id == row.wrappedValue.id } }
                    .labelStyle(.iconOnly)
                    .buttonStyle(.borderless)
            }
            HStack {
                TextField("Name", text: row.name, prompt: Text("(Default)")).labelsHidden()
                Picker("Type", selection: row.type) {
                    ForEach(HostConstants.registryTypes, id: \.self) { Text($0).tag($0) }
                }
                .labelsHidden()
                .fixedSize()
            }
            if row.wrappedValue.type == "REG_MULTI_SZ" {
                TextEditor(text: row.data).font(.system(.caption, design: .monospaced)).frame(minHeight: 48)
            } else {
                TextField("Data", text: row.data, prompt: Text(Self.placeholder(row.wrappedValue.type))).labelsHidden()
            }
            if let problem = DeviceSettings.problem(key: "registrySeed", value: [Self.entry(row.wrappedValue)]) {
                Text(problem).font(.caption).foregroundStyle(.red)
            }
        }
    }

    static func placeholder(_ type: String) -> String {
        switch type {
        case "REG_DWORD": return "4800 or 0x12C0"
        case "REG_BINARY": return "Hex bytes, e.g. 0A 1B FF"
        case "REG_MULTI_SZ": return "One string per line"
        default: return "String"
        }
    }

    /// A row as a registrySeed entry; the emulator parses the data (DWORD and hex strings included).
    static func entry(_ r: Row) -> [String: Any] {
        var e: [String: Any] = ["key": r.path.isEmpty ? "" : "\(r.hive)\\\(r.path)", "type": r.type]
        if !r.name.isEmpty { e["value"] = r.name }
        switch r.type {
        case "REG_MULTI_SZ": e["data"] = r.data.split(separator: "\n", omittingEmptySubsequences: false).map(String.init)
        default: e["data"] = r.data
        }
        return e
    }

    static func row(_ e: [String: Any]) -> Row {
        var r = Row()
        let key = e["key"] as? String ?? ""
        if let i = key.firstIndex(of: "\\"), HostConstants.registryHives.contains(String(key[..<i]).uppercased()) {
            r.hive = String(key[..<i]).uppercased()
            r.path = String(key[key.index(after: i)...])
        } else {
            r.path = key
        }
        r.name = e["value"] as? String ?? ""
        r.type = e["type"] as? String ?? HostConstants.registryTypes[0]
        switch e["data"] {
        case let s as String: r.data = s
        case let a as [String]: r.data = a.joined(separator: "\n")
        case let a as [NSNumber]: r.data = a.map { String(format: "%02X", $0.intValue) }.joined(separator: " ")
        case let n as NSNumber: r.data = n.stringValue
        default: r.data = ""
        }
        return r
    }

    private func load() {
        loadedText = text
        rows = (DeviceSettings.list(text) as? [[String: Any]])?.map(Self.row) ?? []
    }

    private func save() {
        let entries = rows.map(Self.entry)
        guard DeviceSettings.problem(key: "registrySeed", value: entries) == nil else { return }
        let t = DeviceSettings.text(entries)
        guard t != text else { return }
        loadedText = t
        text = t
    }
}

/// Host DLLs: the list (name, kind), DLL files to add, and the JSON.
struct HostDllsEditor: View {
    @Binding var text: String
    /// The profile script, whose host DLLs are JavaScript functions.
    let script: String?
    @State private var picking = false
    @State private var addError: String?

    var body: some View {
        let list = (DeviceSettings.list(text) as? [[String: Any]]) ?? []
        if script != nil {
            Label("Profile script: its JavaScript plugins run in JavaScriptCore.", systemImage: "curlybraces")
                .foregroundStyle(.secondary)
        }
        if list.isEmpty { Text("No host DLLs.").foregroundStyle(.secondary) }
        ForEach(list.indices, id: \.self) { i in
            HStack {
                Text(list[i]["name"] as? String ?? "unnamed").font(.system(.body, design: .monospaced))
                Spacer()
                Text(Self.kind(list[i])).foregroundStyle(.secondary)
                Button("Remove", systemImage: "trash", role: .destructive) {
                    var l = list
                    l.remove(at: i)
                    text = DeviceSettings.text(l)
                }
                .labelStyle(.iconOnly)
                .buttonStyle(.borderless)
            }
        }
        Button("Add DLL File…", systemImage: "plus") { picking = true }
            .fileImporter(isPresented: $picking, allowedContentTypes: [UTType(filenameExtension: "dll") ?? .data, .data],
                          allowsMultipleSelection: true) { result in
                guard case let .success(urls) = result else { return }
                add(urls, to: list)
            }
        if let addError { Text(addError).font(.caption).foregroundStyle(.red) }
        JsonSection(key: "hostDlls", text: $text)
    }

    static func kind(_ d: [String: Any]) -> String {
        if d["wasm"] != nil { return "WebAssembly plugin" }
        if d["exports"] != nil { return "JavaScript plugin" }
        if let image = d["image"] as? String { return ByteCountFormatter.string(fromByteCount: Int64(image.count * 3 / 4), countStyle: .file) }
        return "DLL"
    }

    /// DLL files as {"name", "image"} entries (the browser's "Add DLL file").
    private func add(_ urls: [URL], to list: [[String: Any]]) {
        var l = list
        addError = nil
        for url in urls {
            let scoped = url.startAccessingSecurityScopedResource()
            defer { if scoped { url.stopAccessingSecurityScopedResource() } }
            guard let data = try? Data(contentsOf: url) else {
                addError = "\(url.lastPathComponent) could not be read."
                continue
            }
            let name = url.lastPathComponent.lowercased()
            l.removeAll { ($0["name"] as? String)?.lowercased() == name }
            l.append(["name": url.lastPathComponent, "image": data.base64EncodedString()])
        }
        text = DeviceSettings.text(l)
    }
}

/// Binary patches: the list (name, place, size) and the JSON.
struct PatchesEditor: View {
    @Binding var text: String

    var body: some View {
        let list = (DeviceSettings.list(text) as? [[String: Any]]) ?? []
        if list.isEmpty { Text("No patches.").foregroundStyle(.secondary) }
        ForEach(list.indices, id: \.self) { i in
            let p = list[i]
            HStack {
                VStack(alignment: .leading) {
                    Text(p["name"] as? String ?? "Patch \(i + 1)")
                    Text(Self.place(p)).font(.system(.caption, design: .monospaced)).foregroundStyle(.secondary)
                }
                Spacer()
                if p["expect"] != nil { Text("checked").font(.caption).foregroundStyle(.secondary) }
                Button("Remove", systemImage: "trash", role: .destructive) {
                    var l = list
                    l.remove(at: i)
                    text = DeviceSettings.text(l)
                }
                .labelStyle(.iconOnly)
                .buttonStyle(.borderless)
            }
        }
        JsonSection(key: "patches", text: $text)
    }

    /// "module.exe +0x1234 (4 bytes)".
    static func place(_ p: [String: Any]) -> String {
        let module = p["module"] as? String ?? "?"
        let at = (p["rva"]).map { "+\($0)" } ?? (p["addr"]).map { "@\($0)" } ?? ""
        let bytes = (p["bytes"] as? String).map { $0.filter(\.isHexDigit).count / 2 } ?? (p["bytes"] as? [Any])?.count ?? 0
        return "\(module) \(at) (\(bytes) bytes)"
    }
}
