import SwiftUI

/// What makes a device the device a program expects, besides its screen: its model string, GPS ports, registry,
/// OEM DLLs and binary patches. The same sections define a device (New/Edit Device) and adjust a running one (its
/// Settings tab).
struct DeviceHardwareSections: View {
    @Binding var settings: DeviceSettings
    /// The profile script, whose host DLLs are JavaScript functions.
    let script: String?

    var body: some View {
        Section {
            TextField("OEM Info", text: $settings.oemInfo, prompt: Text("Windows CE Device"))
        } header: {
            Text("Device Model")
        } footer: {
            Text("The OEM info string programs read with SystemParametersInfo(SPI_GETOEMINFO). Empty = default.")
        }
        Section {
            GpsOutputsEditor(outputs: $settings.gpsOutputs)
            Toggle("Provide gpsapi.dll (GPS Intermediate Driver)", isOn: $settings.gpsApi)
        } header: {
            Text("GPS Ports")
        } footer: {
            Text("The serial ports (COMn:) the device's GPS receiver is on, each in its own protocol.")
        }
        Section {
            RegistrySeedEditor(text: $settings.registrySeedText)
        } header: {
            Text("Registry")
        } footer: {
            Text("Values the device's firmware has in its registry, created before a program starts. Programs made for one device often check them (model, vendor, paths).")
        }
        Section {
            HostDllsEditor(text: $settings.hostDllsText, script: script)
        } header: {
            Text("Host DLLs")
        } footer: {
            Text("DLLs the device has that are not part of Windows CE: the DLL file itself, or a JavaScript/WebAssembly plugin implementing its exports (stream drivers load through RegisterDevice). A plugin named like a built-in DLL (coredll.dll) replaces the functions it implements; an async one reaches the built-in function with await ctx.next().")
        }
        Section {
            PatchesEditor(text: $settings.patchesText)
        } header: {
            Text("Binary Patches")
        } footer: {
            Text("Bytes written into an EXE or DLL as it loads (the files themselves are not changed). A profile can carry them.")
        }
    }
}
