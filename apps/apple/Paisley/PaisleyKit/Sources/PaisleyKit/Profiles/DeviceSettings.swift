import Foundation
import WinceFFI

/// A device's settings (the browser shell's Settings and GPS panels), kept per device. They start as the profile's
/// and apply when the next program starts. The list sections are kept as JSON text, as the browser keeps them, so a
/// draft that does not parse is not lost; the emulator's own parser (paisley_config_check) decides what is valid.
struct DeviceSettings: Codable, Equatable {
    enum Zoom: String, Codable, CaseIterable, Identifiable {
        case one = "1", two = "2", three = "3", fit, fill
        var id: String { rawValue }

        var label: String {
            switch self {
            case .one: return "Actual Size"
            case .two: return "Double Size"
            case .three: return "Triple Size"
            case .fit: return "Fit to Window (Integer)"
            case .fill: return "Fit Screen"
            }
        }

        /// The fixed scale, nil for the fitting modes.
        var scale: CGFloat? { Int(rawValue).map { CGFloat($0) } }
    }

    enum GpsMode: String, Codable, CaseIterable, Identifiable {
        case off, device, remote
        /// A position or a route. Stored as "fixed", its name when it was only a position.
        case simulator = "fixed"
        var id: String { rawValue }

        var label: String {
            switch self {
            case .off: return "Off"
            case .device: return "This Device's Location"
            case .remote: return "Another Device"
            case .simulator: return "Simulator"
            }
        }
    }

    struct GpsOutput: Codable, Equatable, Identifiable {
        var device: String
        var `protocol`: String
        /// NMEA only; nil = the emulator's default sentences.
        var sentences: [String]?
        var id: String { device }
    }

    /// nil = the profile's screen size.
    var screenWidth: Int?
    var screenHeight: Int?
    /// SPI_GETOEMINFO; "" = the emulator's default.
    var oemInfo = ""
    /// Empty = every COMn: port carries NMEA.
    var gpsOutputs: [GpsOutput] = []
    /// Provide gpsapi.dll (GPS Intermediate Driver).
    var gpsApi = false
    var registrySeedText = "[]"
    var hostDllsText = "[]"
    var patchesText = "[]"
    var traceApi = false
    var zoom: Zoom = HostConstants.defaultZoom
    var gpsMode: GpsMode = .device
    /// The simulator's position, and its route (one "lat, lon" per line).
    var fixedLat = HostConstants.defaultFixedPosition.lat
    var fixedLon = HostConstants.defaultFixedPosition.lon
    var waypointsText = HostConstants.defaultWaypoints
    var speedKmh = HostConstants.defaultRouteSpeedKmh
    var loopRoute = true

    init() {}

    /// Fields missing from saved settings (written by an older version) keep their defaults.
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        func get<T: Decodable>(_ key: CodingKeys, _ fallback: T) -> T { (try? c.decodeIfPresent(T.self, forKey: key)) ?? fallback }
        screenWidth = get(.screenWidth, nil)
        screenHeight = get(.screenHeight, nil)
        oemInfo = get(.oemInfo, oemInfo)
        gpsOutputs = get(.gpsOutputs, gpsOutputs)
        gpsApi = get(.gpsApi, gpsApi)
        registrySeedText = get(.registrySeedText, registrySeedText)
        hostDllsText = get(.hostDllsText, hostDllsText)
        patchesText = get(.patchesText, patchesText)
        traceApi = get(.traceApi, traceApi)
        zoom = get(.zoom, zoom)
        gpsMode = get(.gpsMode, gpsMode)
        fixedLat = get(.fixedLat, fixedLat)
        fixedLon = get(.fixedLon, fixedLon)
        waypointsText = get(.waypointsText, waypointsText)
        speedKmh = get(.speedKmh, speedKmh)
        loopRoute = get(.loopRoute, loopRoute)
    }

    private static func key(_ p: DeviceProfile) -> String { "settings.v2.\(p.storageKey)" }

    /// The saved settings of a device, else the profile's.
    static func load(for p: DeviceProfile) -> DeviceSettings {
        if let d = UserDefaults.standard.data(forKey: key(p)), let s = try? JSONDecoder().decode(DeviceSettings.self, from: d) {
            return s
        }
        return fromProfile(p)
    }

    /// The settings a profile's config gives.
    static func fromProfile(_ p: DeviceProfile) -> DeviceSettings {
        var s = DeviceSettings()
        let c = (try? p.emulatorConfig()) ?? [:]
        s.oemInfo = c["oemInfo"] as? String ?? ""
        if let outs = c["gpsOutputs"], let d = try? JSONSerialization.data(withJSONObject: outs),
           let list = try? JSONDecoder().decode([GpsOutput].self, from: d) {
            s.gpsOutputs = list
        }
        s.gpsApi = c["gpsApi"] as? Bool ?? false
        s.registrySeedText = Self.text(c["registrySeed"])
        s.hostDllsText = Self.text(c["hostDlls"])
        s.patchesText = Self.text(c["patches"])
        s.traceApi = c["traceApi"] as? Bool ?? false
        return s
    }

    /// Forgets the saved settings: the device takes its profile's again.
    static func forget(for p: DeviceProfile) { UserDefaults.standard.removeObject(forKey: key(p)) }

    func save(for p: DeviceProfile) {
        if let d = try? JSONEncoder().encode(self) { UserDefaults.standard.set(d, forKey: Self.key(p)) }
    }

    /// Pretty JSON text of a list ("[]" if absent).
    static func text(_ value: Any?) -> String {
        guard let value, JSONSerialization.isValidJSONObject(value),
              let d = try? JSONSerialization.data(withJSONObject: value, options: [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes])
        else { return "[]" }
        return String(decoding: d, as: UTF8.self)
    }

    /// A list section parsed, or nil if its text is not a JSON array.
    static func list(_ text: String) -> [Any]? {
        (try? JSONSerialization.jsonObject(with: Data(text.utf8))) as? [Any]
    }

    /// Why a config section is invalid (the emulator's parser), nil if it is valid.
    static func problem(key: String, value: Any) -> String? {
        guard let d = try? JSONSerialization.data(withJSONObject: [key: value]) else { return "not JSON" }
        var err = [CChar](repeating: 0, count: HostConstants.nativeErrorCapacity)
        let ok = d.withUnsafeBytes { paisley_config_check($0.bindMemory(to: UInt8.self).baseAddress, d.count, &err, err.count) }
        return ok == 1 ? nil : String(cString: err).replacingOccurrences(of: "config: ", with: "")
    }

    /// Why a list section's text cannot be used, nil if it can.
    static func problem(key: String, text: String) -> String? {
        guard let list = list(text) else { return "The text is not a JSON array." }
        return problem(key: key, value: list)
    }

    /// Takes another's device definition: model string, GPS ports, registry, host DLLs and patches (not the screen,
    /// zoom, GPS source or debugging).
    mutating func takeHardware(from o: DeviceSettings) {
        oemInfo = o.oemInfo
        gpsOutputs = o.gpsOutputs
        gpsApi = o.gpsApi
        registrySeedText = o.registrySeedText
        hostDllsText = o.hostDllsText
        patchesText = o.patchesText
    }

    /// Writes the device definition into a profile document. With `base` (the profile's own settings) only what
    /// differs is written, so an unchanged list keeps its form (host DLL "path"s stay paths). A list that is not
    /// valid is not written.
    func writeHardware(into obj: inout [String: Any], base: DeviceSettings? = nil) {
        let same = { (a: String, b: String?) in b.map { Self.text(Self.list(a)) == Self.text(Self.list($0)) } ?? false }
        if base?.oemInfo != oemInfo {
            let model = oemInfo.trimmingCharacters(in: .whitespaces)
            obj["oemInfo"] = model.isEmpty ? nil : model
        }
        if base?.gpsOutputs != gpsOutputs {
            let list = (try? JSONEncoder().encode(gpsOutputs)).flatMap { try? JSONSerialization.jsonObject(with: $0) }
            obj["gpsOutputs"] = gpsOutputs.isEmpty ? nil : list
        }
        if base?.gpsApi != gpsApi { obj["gpsApi"] = gpsApi ? true : nil }
        for (key, text, old) in [("registrySeed", registrySeedText, base?.registrySeedText),
                                 ("hostDlls", hostDllsText, base?.hostDllsText),
                                 ("patches", patchesText, base?.patchesText)] where !same(text, old) {
            guard let v = Self.list(text), Self.problem(key: key, value: v) == nil else { continue }
            obj[key] = v.isEmpty ? nil : v
        }
    }

    /// Puts the settings into an emulator config (wince.h's EmulatorConfig). A list section that is not valid is left
    /// out ("invalid, not used", as in the browser).
    func apply(to config: inout [String: Any]) {
        if let w = screenWidth, let h = screenHeight {
            config["screenWidth"] = w
            config["screenHeight"] = h
        }
        if oemInfo.trimmingCharacters(in: .whitespaces).isEmpty { config.removeValue(forKey: "oemInfo") } else { config["oemInfo"] = oemInfo }
        if gpsOutputs.isEmpty {
            config.removeValue(forKey: "gpsOutputs")
        } else if let d = try? JSONEncoder().encode(gpsOutputs), let v = try? JSONSerialization.jsonObject(with: d) {
            config["gpsOutputs"] = v
        }
        config["gpsApi"] = gpsApi
        for (key, text) in [("registrySeed", registrySeedText), ("hostDlls", hostDllsText), ("patches", patchesText)] {
            if let v = Self.list(text), !v.isEmpty, Self.problem(key: key, value: v) == nil { config[key] = v } else { config.removeValue(forKey: key) }
        }
        config["traceApi"] = traceApi
    }
}
