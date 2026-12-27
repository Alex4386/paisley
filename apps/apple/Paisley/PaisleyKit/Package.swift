// swift-tools-version: 5.10
// Paisley's shared Swift code (the iOS and macOS app targets use it): the emulator host, device profiles, sessions
// and the SwiftUI views. The native library (Native/: libpaisley_native.a) is built by Scripts/build-native.sh in the
// app's build and linked by the app.
import PackageDescription

let package = Package(
    name: "PaisleyKit",
    platforms: [.iOS(.v17), .macOS(.v14)],
    products: [
        .library(name: "PaisleyKit", targets: ["PaisleyKit"]),
    ],
    targets: [
        // wince.h (the emulator) and paisley.h (plugins, archives, profiles) as a Clang module.
        .systemLibrary(name: "WinceFFI", path: "Sources/WinceFFI"),
        .target(name: "PaisleyKit", dependencies: ["WinceFFI"]),
        // README.md, "Building", says how to run them (they link the native library too).
        .testTarget(name: "PaisleyKitTests", dependencies: ["PaisleyKit"]),
    ]
)
