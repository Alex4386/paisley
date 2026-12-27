# Paisley

A native Windows CE device app for macOS and iOS on top of the `wince` emulator (`wince/ffi`, C API in
`wince/ffi/include/wince.h`). It is linked as one static library together with `Native/`, which adds what the browser
gets from the web platform: a WebAssembly runtime for plugins and archive extraction (C API in
`Native/include/paisley.h`).

- **Without a profile** the app starts the default device (the emulator's defaults, nothing mounted). A device is on
  with no program running until you run one: Run > Run Program… picks an `.exe` (its folder is mounted if it is not
  on a mount yet), and Storage > Mount Folder or Archive… mounts a folder, zip, 7z or tar at the first empty mount
  point. Empty mount points never stop a device from starting; a profile's program starts once its mount is filled. When
  a folder or archive mounted on the default device has a profile in it, Paisley offers to open it as a device (macOS).
- **The device library** is the main screen, as in UTM: the saved devices with their last screens (taken while a
  device runs and when it stops), the chosen one's page with a large start button and what it is made of, and + to make
  a new device. New Device takes a program's folder (used where it is, through a bookmark: nothing is copied, so
  multi-gigabyte map packages are fine), lists its `.exe` files to choose the one to start, and asks for a name and a
  screen size (a preset, or any width × height: programs made for one device often expect its exact screen). Edit
  (on the device's page, or the device's context menu) changes the same things later; the device keeps its registry
  and settings. Opening a folder without a profile (from the Finder, or under Folders on iOS) opens New Device for it.
- **macOS**: the library window (File > Device Library ⌘0) and one SwiftUI window per device, with the system title bar hidden into the content (the system window
  buttons stay). The menu bar carries the commands: File (New Default Device ⌘N, Open Device… ⌘O, Open Recent),
  Storage (mount, mount from URL, eject), Run (Run Program… ⇧⌘O, Run Command…, Stop ⌘., Restart Device, GPS),
  Profile (Open, Save Current As… ⌘S, Import from File…, Import from Text or Link…, Export
  Current…), View (Screen Size: Actual/Double/Triple ⌘1–3, Rotate Left/Right ⌘L/⌘R, Float on Top, Device Settings… ⌥⌘, for the screen resolution; a device window opens at a whole zoom
  and keeps it when the screen turns) and Debug (Trace Every API Call, the
  inspector's panels, Copy Crash Report). The inspector (⌃⌘I) has the browser shell's panels: Files (mounts and the
  device's file system; double-click or Return opens a folder or runs an `.exe`, with Shift it asks for arguments, and
  Delete goes up), Log, GPS, Stats (MIPS, frames/s, API calls, the last
  crash's registers and backtrace) and Settings (screen size, API tracing). ⌘-drag on the screen moves the window. Dropping a
  folder or archive on a device window mounts it, and dropping an `.exe` runs it.
- **iOS**: import device folders or archives (or copy folders into the app's folder with the Files app), choose a device,
  then start it full screen. Landscape devices turn to landscape-right. Beside the screen: close, rotate, the panels, and a menu (run or stop, storage, device settings, GPS, zoom) with
  the same commands as on macOS.

Code layout: `Paisley/` holds only the two app entry points; everything else is the `PaisleyKit` Swift package
(`PaisleyKit/`), whose `WinceFFI` module exposes `wince.h` and `paisley.h`.

## Device profiles

These are the same documents `wince-run --profile` and the browser shell use. A device is a folder with
`wince-profile.json` (or a `wince-profile.js` profile script) at its root, a zip/7z/tar archive of such a folder, or
the profile file itself:

```json
{
  "name": "My device",
  "screenWidth": 320, "screenHeight": 240,
  "registrySeed": [{ "key": "HKEY_LOCAL_MACHINE\\SOFTWARE\\Vendor", "value": "Model", "type": "REG_SZ", "data": "X" }],
  "gpsOutputs": [{ "device": "COM2:", "protocol": "nmea" }],
  "oemInfo": "Model string",
  "patches": [{ "module": "app.exe", "rva": 4096, "bytes": "00bf", "expect": "01bf" }],
  "hostDlls": [{ "name": "oem.dll", "path": "dlls/oem.dll" },
               { "name": "gps.dll", "exports": { "GetFix": "(ctx, p) => { ctx.mem.writeU32(p, 1); return 1; }" } }],
  "mounts": [{ "cePath": "\\Storage Card", "hostDir": "card" },
             { "cePath": "\\Maps", "hostDir": "maps.7z" },
             { "cePath": "\\Extra", "url": "https://example.com/extra.zip" },
             { "cePath": "\\SDMMC" }],
  "autorun": { "exe": "\\Storage Card\\Bin\\App.exe", "args": "" },
  "rotation": 90
}
```

- `mounts`: `hostDir` is a folder or an archive (zip, 7z, tar, tar.gz), relative to the profile. `url` is an archive to
  download (once). A mount with neither asks for a folder or archive at boot, and Paisley remembers the choice. Without
  `mounts`, the profile's folder is mounted at `\Storage Card`.
- Archives are extracted once into Application Support (`Paisley/Archives`) and reused until the archive file
  changes, so what the device writes there is kept. An extraction never leaves less than 1 GB of disk free: a zip or
  7z bigger than that fails before anything is written. As in the browser, a single top-level folder is stripped,
  `__MACOSX`/`.DS_Store` are skipped, and zip names that are not UTF-8 are read as CP949, then CP437.
- `autorun`: started when the device starts, if its mount is there. Without it the device waits with no program.
- `hostDlls`: `image` (base64) or `path` entries are DLL files. `exports` entries are JavaScript plugins, run in
  JavaScriptCore with the same `ctx` as the browser (`data`, `mem`, `setLastError`, `log`). `wasm` entries
  (base64) are WebAssembly plugins, run by [wasmi](https://github.com/wasmi-labs/wasmi) (an interpreter, so it works
  on iOS) with the browser's `env` imports: `mem_read`, `mem_write`, `set_last_error`, `data_size`, `data_read`, `log`.
- Profile scripts (`.js`/`.mjs`, or a JSON profile exported by the browser with its source in `"script"`) are ES
  modules whose default export is the profile, so their `hostDlls` may be real functions. Paisley runs them in
  JavaScriptCore, which does not support `import`.
- `rotation` is Paisley's own key: the initial screen rotation, clockwise.

Saved profiles are folders in the profile library. Saving under an existing name replaces that profile; renaming one
keeps its registry and settings. An imported link is a gist, a GitHub file page or a raw file URL.

## GPS

The GPS panel (and Run > GPS) chooses where positions come from; they go to the emulator as fixes once a second
(`wce_emu_set_gps_fix`), which writes them to each `gpsOutputs` device in its protocol.

- **This Device's Location**: Core Location, while a program runs.
- **Another Device**: a phone's browser sends its position over WebRTC, as with the browser shell. The panel shows a QR
  code and a link to the browser shell's sender page; the two pair through a public MQTT relay that sees only encrypted
  messages, or by hand with the answer code. *Sender Page* is the address of a browser shell the phone can open; it has
  to be HTTPS for the phone to give its location.
- **Simulator**: a fixed position, or a route of waypoints (`lat, lon` per line) at a speed, once or in a loop.

## Building

Requirements: Xcode, [XcodeGen](https://github.com/yonaskolb/XcodeGen) and Rust (rustup) with the Apple targets:

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin aarch64-apple-ios aarch64-apple-ios-sim
xcodegen generate        # writes Paisley.xcodeproj from project.yml
open Paisley.xcodeproj
```

A build phase (`Scripts/build-native.sh`) builds `Native` (which includes `wince-ffi`) for the platform and
architectures being built, into `wince/target`, and links it. It finds `cargo` in `~/.cargo/bin` or Homebrew's
`rustup`. `cargo test --manifest-path Native/Cargo.toml` runs the plugin and archive tests.

The Swift tests link the native library too, so build the Mac app first (in any configuration). From `PaisleyKit/`:

```sh
swift test -Xlinker -L../../../../wince/target/aarch64-apple-darwin/release
```

`PAISLEY_SENDER_PAGE=http://127.0.0.1:5173/` (where `npm run dev` in `wince/` serves the browser shell) adds a test of
the whole remote GPS link, which uses the network.

## Releases

`.github/workflows/apple.yml` builds Paisley.app for every Mac (Apple silicon and Intel) on each push to `main` that
touches the app or the emulator, and puts it in a disk image (`Scripts/make-dmg.sh`, laid out by
[dmgbuild](https://github.com/dmgbuild/dmgbuild) from `Scripts/dmg.py`), an artifact of the run. A `v*` tag
(`apple-release.yml`) also makes a GitHub release with that image and uploads the iOS app to TestFlight; the version
is the tag's (`v1.2.3-rc.1` is 1.2.3) and the build number the run's.

Signing comes from repository secrets, the same names as in inaba:

| Secret | What |
|---|---|
| `MACOS_CERT_P12`, `MACOS_CERT_PASSWORD` | Developer ID Application certificate with its key (.p12, base64) |
| `NOTARY_KEY`, `NOTARY_KEY_ID`, `NOTARY_ISSUER` | App Store Connect API key (.p8, base64): notarization and the TestFlight upload |
| `IOS_CERT_P12`, `IOS_CERT_PASSWORD` | Apple Distribution certificate with its key (.p12, base64) |
| `PAISLEY_IOS_PROFILE` | App Store provisioning profile for `me.alex4386.paisley` (base64); renew it yearly |

Without the Developer ID the Mac app is signed ad hoc and not notarized; without the iOS ones the TestFlight upload
is skipped. The app icon is drawn from `Icon/motif.svg` by `Scripts/make-icons.py` into `Paisley/Assets.xcassets`.
