import Foundation

/// One position report for wce_emu_set_gps_fix. The emulator encodes it in each GPS output's protocol (NMEA, SiRF,
/// UBX) and reports it through GPSID; nil fields are unknown.
struct GpsFix {
    /// ms since the Unix epoch (UTC).
    var time: Double
    var lat: Double
    var lon: Double
    /// m above mean sea level; nil = 2D fix.
    var alt: Double?
    /// m/s.
    var speed: Double?
    /// Degrees true.
    var heading: Double?
    /// Horizontal accuracy, m.
    var accuracy: Double?
    var satellites: Int?
}
