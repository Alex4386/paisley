import CoreGraphics
import Foundation

/// Constants of the Paisley host. Emulator ABI values (WCE_*) come from wince.h through `import WinceFFI`;
/// Win32 values are from the CE SDK headers named next to each one.
enum HostConstants {
    /// Guest time slice per wce_emu_step call (the headless runner uses the same).
    static let stepBudgetMs: Double = 16
    /// Longest wait while every guest thread is idle, so input and GPS stay responsive.
    static let maxIdleSleepMs: Double = 50
    /// The emulator nests guest callbacks on the host stack (kernel::call_guest), so give its thread room.
    static let emulatorStackBytes = 16 << 20
    /// How often the run loop reports statistics (MIPS, frames, API calls per second), as the browser shell does.
    static let statsIntervalMs: Double = 1000
    /// While a program runs, its screen is kept for the library every this many statistics reports (seconds).
    static let screenshotEveryStats = 15
    /// How the screen is scaled until the user picks a size: whole multiples on the Mac (sharp pixels in a window that
    /// is sized to them); on iOS as large as fits, as a whole multiple of a phone's landscape height is often just 1.
    #if os(iOS)
    static let defaultZoom = DeviceSettings.Zoom.fill
    #else
    static let defaultZoom = DeviceSettings.Zoom.fit
    #endif

    /// fs_stat output: u32 is_dir, u32 attributes, f64 size, f64 ctime, f64 mtime, f64 atime (wince.h WceStat).
    static let statBytes = 40
    static let statOffsetIsDir = 0
    static let statOffsetAttributes = 4
    static let statOffsetSize = 8
    static let statOffsetCtime = 16
    static let statOffsetMtime = 24
    static let statOffsetAtime = 32

    /// font_glyph answer: WceGlyphHeader (5 x int32) followed by width*height alpha bytes.
    static let glyphHeaderBytes = 20
    /// font_metrics output: 5 x int32 (WceFontMetrics).
    static let fontMetricsCount = 5

    /// winnt.h FILE_ATTRIBUTE_READONLY.
    static let fileAttributeReadOnly: UInt32 = 0x0000_0001
    /// wingdi.h FW_SEMIBOLD: weights at or above it are drawn bold.
    static let fwSemibold: Int32 = 600

    /// <sys/stat.h> UTIME_OMIT: utimensat leaves this time unchanged.
    static let utimeOmit = -2

    /// The device profile at the root of a device folder (the same name the runner and browser shell use).
    static let profileFileName = "wince-profile.json"
    /// A profile written as an ES module (the browser shell's profile scripts), looked for after the JSON one.
    static let profileScriptFileNames = ["wince-profile.js", "wince-profile.mjs"]
    /// File extensions of profile scripts.
    static let profileScriptExtensions: Set<String> = ["js", "mjs"]
    /// Folder of the profile library on macOS (in Application Support/Paisley).
    static let profileLibraryFolder = "Profiles"
    /// The folder iOS puts files opened with "Copy to" into, in Documents (not a device).
    static let documentsInboxFolder = "Inbox"
    /// Last screens of the devices, for the library (in Application Support/Paisley).
    static let screenshotsFolder = "Screenshots"
    /// Widest the library's device page gets (its preview and facts).
    static let libraryDetailMaxWidth: CGFloat = 640
    /// Tallest the device page's last-screen preview gets, so what the device is made of stays in view.
    static let libraryPreviewMaxHeight: CGFloat = 320
    /// The round buttons beside a running screen on iOS: their size, symbol size and disc opacity (on black).
    static let runningControlSize: CGFloat = 48
    static let runningControlSymbolSize: CGFloat = 19
    static let runningControlFillOpacity = 0.22
    /// UserDefaults key of the device chosen in the library.
    static let librarySelectionKey = "library.selection"
    /// iOS: wait after a change in Documents before rescanning the library, so a burst of changes is one rescan.
    static let libraryReloadDelay: TimeInterval = 0.5
    /// Size of a device's screen in the library's sidebar.
    static let libraryThumbnailWidth: CGFloat = 48
    /// Ends the name of an exported profile file, before its extension ("<name>.wince-profile.json").
    static let profileNameSuffix = ".wince-profile"
    /// Profiles larger than this are not downloaded.
    static let maxProfileBytes = 1 << 20
    /// Name of an imported profile that has none.
    static let importedProfileName = "Imported profile"

    /// Seconds between GPS fixes handed to the emulator (wce_emu_set_gps_fix: "about once per second").
    static let gpsIntervalSeconds: TimeInterval = 1
    /// wce_emu_set_gps_fix: satellites < 0 = unknown.
    static let gpsUnknownSatellites: Int32 = -1

    /// winerror.h ERROR_GEN_FAILURE: the last error of a plugin export that threw (as the browser host does).
    static let errorGenFailure: UInt32 = 31
    /// Longest NUL-terminated string a plugin's GuestView reads (src/host/constants.ts HOST_STRING_MAX).
    static let hostStringMax = 4096
    /// Largest single guest memory read or write a plugin may ask for.
    static let maxGuestTransfer = 16 << 20

    /// Buffer for an error message from the native library (paisley.h err/err_cap).
    static let nativeErrorCapacity = 512

    /// Archives a mount or an import may be (Native/src/archive.rs reads them by content, not by name).
    static let archiveExtensions: Set<String> = ["zip", "7z", "tar", "tgz", "gz"]
    /// Folder (in Application Support/Paisley) that extracted archives live in.
    static let archiveCacheFolder = "Archives"
    /// Its subfolder for archives downloaded from a mount's "url".
    static let archiveDownloadsFolder = "Downloads"
    /// File written next to an extracted folder once it is complete.
    static let archiveDoneMarker = ".extracted"
    /// Disk space an archive extraction always leaves free.
    static let diskReserveBytes: Int64 = 1 << 30

    /// waveOut streams: interleaved signed 16-bit little-endian PCM.
    static let waveBytesPerSample = 2
    /// The device used without a profile: its identity, name and folder (in Application Support/Paisley).
    static let defaultDeviceID = "default-device"
    static let defaultDeviceName = "Windows CE"
    static let defaultDeviceFolder = "Default Device"

    /// CE path the profile folder is mounted at when the profile names no mounts.
    static let defaultMountPath = "\\Storage Card"

    /// Default CE screen when a profile gives none (wince-hle Config::default()).
    static let defaultScreenWidth = 320
    static let defaultScreenHeight = 240

    /// A device window's title bar, shown on hover (macOS): its height (the system's), the width its buttons take, and
    /// how long the pointer rests at the top before it shows and how long after it leaves before it hides.
    static let titleBarHeight: CGFloat = 28
    static let titleBarButtonsWidth: CGFloat = 78
    /// Space between the hover title bar's own controls and the window's edge.
    static let titleBarTrailingPadding: CGFloat = 10
    static let titleBarRevealDelay: TimeInterval = 0.35
    static let titleBarHideDelay: TimeInterval = 0.8

    /// Zoom of a new device window (the CE screen at twice its pixel size).
    static let initialZoom: CGFloat = 2
    /// Width the inspector adds to a window sized to a zoom.
    static let inspectorWidth: CGFloat = 340
    /// Entries in File > Open Recent.
    static let maxRecentDevices = 10

    /// GPS fixed position when none was set (the browser's default: Seoul City Hall).
    static let defaultFixedPosition = (lat: 37.5663, lon: 126.9779)

    /// m/s to km/h, for showing GPS speed.
    static let kmhPerMps = 3.6
    /// Mean Earth radius (IUGG), metres.
    static let earthRadiusM = 6_371_008.8
    /// What the GPS simulator reports (the browser's SIM_ACCURACY_M and SIM_ALTITUDE_M), metres.
    static let simulatorAccuracyM = 4.0
    static let simulatorAltitudeM = 38.0
    /// The browser's default route: City Hall, Gwanghwamun, Jongno 1-ga, City Hall.
    static let defaultWaypoints = "37.5663, 126.9779\n37.5710, 126.9769\n37.5702, 126.9831\n37.5663, 126.9779"
    static let defaultRouteSpeedKmh = 40.0
    static let routeSpeedRange = 0.0...400.0

    // Remote GPS: the browser shell's gps/constants.ts, which the sender page follows.
    /// The page the other device opens: the browser shell, wherever it is served (Settings can name another).
    static let defaultSenderPage = "https://paisley.alex4386.me/"
    static let senderPageKey = "remoteGps.senderPage"
    /// URL fragment key of the sender page: `#gps-send=<code>`.
    static let remoteGpsHash = "gps-send"
    static let remoteGpsChannel = "gps"
    static let stunServers = ["stun:stun.l.google.com:19302", "stun:stun1.l.google.com:19302"]
    static let iceGatherTimeoutMs = 4000
    /// A remote position older than this is no longer reported.
    static let remoteFixStaleMs = 30_000.0
    static let maxRemoteReasonLength = 200
    /// Pairing: the public MQTT broker, and the sizes of a pairing code's room id and AES-GCM key.
    static let pairBroker = URL(string: "wss://broker.emqx.io:8084/mqtt")!
    static let pairTopicRoot = "wce-gps-pair"
    static let pairKeepAliveSeconds = 60
    static let pairConnectTimeout: TimeInterval = 8
    static let pairRoomBytes = 16
    static let pairKeyBytes = 16
    /// Working buffer for a code's deflate, and the longest SDP a code may hold.
    static let codeChunkBytes = 16 << 10
    static let maxSdpBytes = 256 << 10

    /// {"type":"crash"} "regs" without "regNames": ARM's R0..R15 and CPSR (wince.h).
    static let crashRegisterCount = 17
    /// Screen sizes offered in a device's settings (the browser shell's RESOLUTION_PRESETS) and the limits of a custom
    /// size (MIN_SCREEN_DIM / MAX_SCREEN_DIM).
    static let screenPresets: [(width: Int, height: Int, label: String)] = [
        (320, 240, "320 × 240 (QVGA)"), (480, 272, "480 × 272 (WQVGA)"),
        (480, 800, "480 × 800 (WVGA portrait)"), (800, 480, "800 × 480 (WVGA)"),
    ]

    /// GPS outputs (the browser's GPS_DEVICE_SUGGESTIONS, GPS_PROTOCOLS and NMEA_SENTENCES).
    static let gpsDeviceSuggestions = (1...9).map { "COM\($0):" } + ["GPD0:"]
    static let gpsProtocols: [(id: String, label: String)] = [("nmea", "NMEA 0183"), ("sirf", "SiRF binary"), ("ubx", "u-blox UBX")]
    static let nmeaSentences = ["RMC", "GGA", "GSA", "GSV", "VTG", "ZDA"]

    /// Registry seed hives and types (the browser's REGISTRY_HIVES and REG_TYPES).
    static let registryHives = ["HKEY_LOCAL_MACHINE", "HKEY_CURRENT_USER", "HKEY_CLASSES_ROOT", "HKEY_USERS"]
    static let registryTypes = ["REG_SZ", "REG_DWORD", "REG_BINARY", "REG_MULTI_SZ"]
    static let screenDimensionRange = 64...2048

    /// Log lines kept for the log viewer.
    static let maxLogLines = 4000

    // Updates of the Mac app (Updates/): GitHub releases of this repository, made by .github/workflows/apple.yml.
    /// The repository whose releases carry the Mac app.
    static let updateRepo = "Alex4386/paisley"
    /// Release assets: Paisley_<tag>_macos_universal.dmg, and SHA256SUMS with every asset's hash.
    static let updateAssetPrefix = "Paisley_"
    static let updateAssetSuffix = "_macos_universal.dmg"
    static let updateSumsAsset = "SHA256SUMS"
    /// Releases asked for in one check (GitHub lists them newest first by creation).
    static let updateReleasesPerPage = 30
    /// Info.plist key with the release tag a build was made from (empty for any other build).
    static let releaseTagInfoKey = "PaisleyReleaseTag"
    /// Prerelease label of a build not made from a tag: older than a release of the same version.
    static let devPrerelease = "dev"
    /// Automatic checks: the first a while after launch, then once a day; the timer looks every hour.
    static let updateFirstCheckDelay: TimeInterval = 10
    static let updateCheckInterval: TimeInterval = 24 * 60 * 60
    static let updateTimerInterval: TimeInterval = 60 * 60
    /// UserDefaults keys of the update settings.
    static let updateAutoCheckKey = "updates.autoCheck"
    static let updateChannelKey = "updates.channel"
    static let updateLastCheckKey = "updates.lastCheck"
    static let updateSkippedKey = "updates.skipped"
    /// Longest wait for hdiutil and ditto while installing.
    static let updateToolTimeout: TimeInterval = 120
}
