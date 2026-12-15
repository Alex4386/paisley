// swift-tools-version: 5.10
// CEntral's shared Swift code (the iOS and macOS app targets use it): the emulator host, device profiles, sessions
// and the SwiftUI views. The native library (Native/: libcentral_native.a) is built by Scripts/build-native.sh in the
// app's build and linked by the app.
import PackageDescription

let package = Package(
    name: "CEntralKit",
    platforms: [.iOS(.v17), .macOS(.v14)],
    products: [
        .library(name: "CEntralKit", targets: ["CEntralKit"]),
    ],
    targets: [
        // wince.h (the emulator) and central.h (plugins, archives, profiles) as a Clang module.
        .systemLibrary(name: "WinceFFI", path: "Sources/WinceFFI"),
        .target(name: "CEntralKit", dependencies: ["WinceFFI"]),
        // README.md, "Building", says how to run them (they link the native library too).
        .testTarget(name: "CEntralKitTests", dependencies: ["CEntralKit"]),
    ]
)
