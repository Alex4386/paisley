import Foundation
import WinceFFI

/// A WebAssembly host DLL plugin, run by the native library's interpreter (wasmi; Native/src/wasm.rs) with the same
/// "env" imports as the browser host. Used on the emulator thread.
final class WasmPlugin {
    typealias Log = (String) -> Void

    let exports: [String]
    private let handle: OpaquePointer
    /// Kept alive for the log callback's `user` pointer.
    private let logBox: LogBox

    private final class LogBox {
        let log: Log
        init(_ log: @escaping Log) { self.log = log }
    }

    enum Failure: LocalizedError {
        case rejected(String)
        var errorDescription: String? {
            switch self { case .rejected(let m): return m }
        }
    }

    /// `module`: the .wasm bytes; `name`: the DLL's file name; `data`: the entry's "data" as UTF-8.
    init(module: Data, name: String, data: Data, log: @escaping Log) throws {
        let box = LogBox(log)
        let user = Unmanaged.passUnretained(box).toOpaque()
        var err = [CChar](repeating: 0, count: HostConstants.nativeErrorCapacity)
        let onLog: CenLogFn = { user, text, len in
            guard let user, let text else { return }
            let line = String(decoding: UnsafeRawBufferPointer(start: text, count: len), as: UTF8.self)
            Unmanaged<LogBox>.fromOpaque(user).takeUnretainedValue().log(line)
        }
        let p = module.withUnsafeBytes { m in
            data.withUnsafeBytes { d in
                paisley_wasm_new(m.bindMemory(to: UInt8.self).baseAddress, m.count, name,
                             d.bindMemory(to: UInt8.self).baseAddress, d.count, onLog, user, &err, err.count)
            }
        }
        guard let p else { throw Failure.rejected(String(cString: err)) }
        handle = p
        logBox = box
        let needed = Int(paisley_wasm_exports(p, nil, 0))
        var json = [UInt8](repeating: 0, count: max(needed, 0))
        if needed > 0, paisley_wasm_exports(p, &json, json.count) == needed,
           let list = try? JSONSerialization.jsonObject(with: Data(json)) as? [String] {
            exports = list
        } else {
            exports = []
        }
    }

    deinit { paisley_wasm_free(handle) }

    /// host_call for one export: writes out[0] (and out[1]), returns WCE_HOST_CALL_*.
    func call(_ name: String, args: UnsafePointer<UInt32>, out: UnsafeMutablePointer<UInt32>) -> Int32 {
        var utf8 = Array(name.utf8)
        return utf8.withUnsafeMutableBufferPointer { n in
            guard let base = n.baseAddress else { return WCE_HOST_CALL_MISSING }
            return base.withMemoryRebound(to: CChar.self, capacity: n.count) {
                paisley_wasm_call(handle, $0, n.count, args, out)
            }
        }
    }
}
