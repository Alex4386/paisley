import SwiftUI

/// The GPS panel: where the position comes from (off, this device's location, another device, the simulator) and what
/// is sent.
struct GpsTab: View {
    @ObservedObject var session: EmulatorSession
    @ObservedObject var gps: GpsController

    var body: some View {
        Form {
            Section {
                Picker("Source", selection: $session.settings.gpsMode) {
                    ForEach(DeviceSettings.GpsMode.allCases) { Text($0.label).tag($0) }
                }
                .pickerStyle(.inline)
                .labelsHidden()
            } header: {
                Text("GPS Source")
            } footer: {
                switch session.settings.gpsMode {
                case .off: Text("GPS is off; the COM port delivers no data.")
                case .device where !session.phase.isActive: Text("The location is used while a program runs.")
                default: EmptyView()
                }
            }
            switch session.settings.gpsMode {
            case .remote: RemoteGpsSection(link: gps.remote)
            case .simulator: SimulatorSections(session: session, gps: gps)
            case .off, .device: EmptyView()
            }
            Section("Current Fix") {
                LabeledContent("Status", value: gps.badge.text)
                if gps.locationDenied {
                    Text("Paisley may not use the location. Allow it in System Settings, Privacy & Security, Location Services.")
                        .foregroundStyle(.red)
                }
                if let f = gps.fix {
                    LabeledContent("Position", value: String(format: "%.6f, %.6f", f.lat, f.lon))
                    LabeledContent("Speed", value: f.speed.map { String(format: "%.1f km/h", $0 * HostConstants.kmhPerMps) } ?? "–")
                    LabeledContent("Heading", value: f.heading.map { String(format: "%.0f°", $0) } ?? "–")
                    LabeledContent("Accuracy", value: f.accuracy.map { String(format: "%.0f m", $0) } ?? "–")
                } else if session.settings.gpsMode != .off && session.phase.isActive {
                    Text("No fix (sending empty sentences)").foregroundStyle(.secondary)
                }
                LabeledContent("Sent", value: "\(gps.sent)")
            }
            Section("Outputs") {
                if session.settings.gpsOutputs.isEmpty {
                    Text("Every COMn: port carries NMEA.").foregroundStyle(.secondary)
                }
                ForEach(session.settings.gpsOutputs) { o in
                    LabeledContent(o.device, value: HostConstants.gpsProtocols.first { $0.id == o.protocol }?.label ?? o.protocol)
                }
            }
        }
        .formStyle(.grouped)
    }
}

/// The simulator's fixed position and route playback.
private struct SimulatorSections: View {
    @ObservedObject var session: EmulatorSession
    @ObservedObject var gps: GpsController
    @State private var lat = ""
    @State private var lon = ""

    var body: some View {
        Section("Fixed Position") {
            TextField("Latitude", text: $lat)
            TextField("Longitude", text: $lon)
            Button("Set Position", action: setPosition)
                .disabled(position == nil)
        }
        .onAppear {
            lat = String(session.settings.fixedLat)
            lon = String(session.settings.fixedLon)
        }
        Section {
            TextEditor(text: $session.settings.waypointsText)
                .font(.system(.caption, design: .monospaced))
                .frame(minHeight: 80)
                .autocorrectionDisabled()
            let wp = Geo.parseWaypoints(session.settings.waypointsText)
            if !wp.errors.isEmpty {
                Text("Invalid waypoint on line \(wp.errors.map(String.init).joined(separator: ", "))").foregroundStyle(.red)
            }
            TextField("Speed (km/h)", value: speed, format: .number)
            Toggle("Loop", isOn: loop)
            HStack {
                Button(gps.simulator.route == nil ? "Start Route" : "Restart Route") { start(wp.points) }
                    .disabled(wp.points.isEmpty || !wp.errors.isEmpty)
                if gps.simulator.route != nil {
                    Button(gps.simulator.paused ? "Resume" : "Pause") {
                        gps.simulate { sim, now in sim.setPaused(!sim.paused, now: now) }
                    }
                }
            }
            if let route = gps.simulator.route {
                let km = String(format: "%.2f / %.2f km", gps.simulator.distance / 1000, route.length / 1000)
                Text(km + (gps.simulator.finished ? " (finished)" : gps.simulator.paused ? " (paused)" : ""))
                    .monospacedDigit()
                    .foregroundStyle(.secondary)
            }
        } header: {
            Text("Route")
        } footer: {
            Text("One “latitude, longitude” per line.")
        }
    }

    private var speed: Binding<Double> {
        Binding(get: { session.settings.speedKmh }, set: { v in
            let kmh = min(max(v, HostConstants.routeSpeedRange.lowerBound), HostConstants.routeSpeedRange.upperBound)
            session.settings.speedKmh = kmh
            gps.simulate { sim, now in sim.setSpeed(kmh, now: now) }
        })
    }

    private var loop: Binding<Bool> {
        Binding(get: { session.settings.loopRoute }, set: { on in
            session.settings.loopRoute = on
            gps.simulate { sim, now in sim.setLoop(on, now: now) }
        })
    }

    /// The typed position, if it is a valid one.
    private var position: LatLon? { Geo.parse("\(lat), \(lon)") }

    private func setPosition() {
        guard let p = position else { return }
        session.settings.fixedLat = p.lat
        session.settings.fixedLon = p.lon
        gps.simulate { sim, _ in sim.setPosition(p) }
    }

    private func start(_ points: [LatLon]) {
        guard let route = GpsRoute(points) else { return }
        let s = session.settings
        gps.simulate { sim, now in sim.start(route, speedKmh: s.speedKmh, loop: s.loopRoute, now: now) }
    }
}
