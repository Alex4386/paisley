import Foundation
import JavaScriptCore
import WinceFFI

/// Host DLLs of one emulator process (config "hostDlls", as in src/host/host-dlls.ts):
/// - `image`: the DLL file (base64, or bytes from a profile script). Passed to the emulator, which puts it in \Windows.
/// - `exports`: a JavaScript plugin, run here in JavaScriptCore. Each export is source text (JSON profiles) or a
///   function (profile scripts), called as `(ctx, a0, a1, ...)`; the emulator gets the export names and calls back
///   through host_call. An async export is pending until its promise settles; `await ctx.next()` runs the built-in
///   implementation (for a plugin over a built-in DLL). JavaScriptCore runs promise jobs before a call into it
///   returns, so such a call usually finishes inside host_call / host_next.
/// - `wasm`: a WebAssembly plugin (base64 module, or bytes from a profile script), run by the native library's
///   interpreter (WasmPlugin) with the browser's "env" imports; its exported functions are the DLL's exports.
/// Created and used on the emulator thread.
final class HostDllRuntime {
    typealias Log = (_ level: Int32, _ text: String) -> Void

    /// What the emulator config's "hostDlls" becomes.
    private(set) var emulatorConfig: [[String: Any]] = []
    private let ctx: JSContext
    private var plugins: [String: [String: JSValue]] = [:]
    private var wasmPlugins: [String: WasmPlugin] = [:]
    private let log: Log
    private var thrown: String?

    /// `specs`: the profile's hostDlls (JSON objects; "path" entries already read into "image"). `script`: profile
    /// script source, whose hostDlls replace specs of the same name.
    init(specs: [[String: Any]], script: String?, log: @escaping Log) {
        self.log = log
        ctx = JSContext()
        ctx.name = "Paisley host DLLs"
        ctx.exceptionHandler = { [weak self] _, e in self?.thrown = e?.toString() ?? "unknown error" }
        installNatives()
        ctx.evaluateScript(HostDllPrelude.source)

        var entries: [JSValue] = specs.compactMap { JSValue(object: $0, in: ctx) }
        if let script, !script.isEmpty {
            do {
                let p = try ProfileScript.evaluate(script, in: ctx)
                let extra = p.objectForKeyedSubscript("hostDlls")
                if let extra, !extra.isUndefined, !extra.isNull {
                    guard extra.isArray else { throw ProfileScript.Failure.failed("\"hostDlls\" must be an array") }
                    let items = (0..<length(extra)).compactMap { extra.atIndex($0) }
                    let names = Set(items.map { Self.normalize($0.objectForKeyedSubscript("name")?.toString() ?? "") })
                    entries = entries.filter { !names.contains(Self.normalize($0.objectForKeyedSubscript("name")?.toString() ?? "")) } + items
                }
            } catch {
                log(WCE_LOG_ERROR, error.localizedDescription)
            }
        }
        for spec in entries { add(spec) }
    }

    /// Lower-case file name with ".dll" added when there is no extension (as the emulator normalizes it).
    static func normalize(_ name: String) -> String {
        let n = name.trimmingCharacters(in: .whitespaces).lowercased()
        return n.contains(".") ? n : "\(n).dll"
    }

    /// host_call: runs an export as call `id`. Writes out[0] (and out[1]) and returns WCE_HOST_CALL_*.
    func call(id: UInt32, dll: String, name: String, args: UnsafePointer<UInt32>, out: UnsafeMutablePointer<UInt32>) -> Int32 {
        if let wasm = wasmPlugins[dll] { return wasm.call(name, args: args, out: out) }
        guard let fn = plugins[dll]?[name] else { return WCE_HOST_CALL_MISSING }
        let words = (0..<Int(WCE_HOST_CALL_ARGS)).map { NSNumber(value: args[$0]) }
        thrown = nil
        let r = fn.call(withArguments: [NSNumber(value: id), words])
        if let thrown {
            log(WCE_LOG_ERROR, "\(dll)!\(name) threw: \(thrown)")
            out[0] = 0
            out[1] = HostConstants.errorGenFailure
            return WCE_HOST_CALL_SET_ERROR
        }
        if r?.atIndex(3)?.toInt32() == 1 { return WCE_HOST_CALL_PENDING }
        out[0] = r?.atIndex(0)?.toUInt32() ?? 0
        guard r?.atIndex(1)?.toInt32() == 1 else { return WCE_HOST_CALL_OK }
        out[1] = r?.atIndex(2)?.toUInt32() ?? 0
        return WCE_HOST_CALL_SET_ERROR
    }

    /// host_next: the value of pending call `id`'s ctx.next(). The plugin runs on before this returns.
    func next(id: UInt32, ret: UInt32) {
        _ = call("__wceResolveNext", NSNumber(value: id), NSNumber(value: ret))
        if let thrown { log(WCE_LOG_ERROR, "host DLL call \(id): \(thrown)") }
    }

    // MARK: - Building

    private func add(_ spec: JSValue) {
        let name = Self.normalize(spec.objectForKeyedSubscript("name")?.toString() ?? "")
        guard name != ".dll", !name.contains(where: { "\\/:".contains($0) }) else {
            log(WCE_LOG_ERROR, "host DLL: every entry needs a file name like \"oem.dll\"")
            return
        }
        guard !emulatorConfig.contains(where: { $0["name"] as? String == name }) else {
            log(WCE_LOG_ERROR, "host DLL \(name): listed twice")
            return
        }
        if let image = present(spec, "image") {
            if image.isString, let b64 = image.toString() {
                emulatorConfig.append(["name": name, "image": b64])
            } else if let bytes = call("__wceBytes", image)?.toArray() as? [NSNumber] {
                emulatorConfig.append(["name": name, "image": Data(bytes.map(\.uint8Value)).base64EncodedString()])
            } else {
                log(WCE_LOG_ERROR, "host DLL \(name): \"image\" must be base64 or bytes")
            }
        } else if let wasm = present(spec, "wasm") {
            addWasm(name, module: wasm, data: present(spec, "data"))
        } else if let exports = present(spec, "exports"), exports.isObject {
            addPlugin(name, exports: exports, data: present(spec, "data") ?? JSValue(newObjectIn: ctx))
        } else {
            log(WCE_LOG_ERROR, "host DLL \(name): needs \"image\", \"exports\" or \"wasm\"")
        }
    }

    private func addPlugin(_ dll: String, exports: JSValue, data: JSValue) {
        let keys = (call("Object.keys", exports)?.toArray() as? [String]) ?? []
        var table: [String: JSValue] = [:]
        for exp in keys {
            thrown = nil
            guard let impl = exports.objectForKeyedSubscript(exp) else { continue }
            var fn: JSValue? = impl
            if impl.isString {
                let src = impl.toString() ?? ""
                if src.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { continue } // declared only
                fn = call("__wceCompile", impl)
            } else if !ProfileScript.isFunction(impl, ctx) {
                thrown = "not a function"
            }
            if let error = thrown {
                log(WCE_LOG_ERROR, "host DLL \(dll): \(exp): \(error)")
                continue
            }
            if let fn, let wrapped = call("__wceExport", dll, exp, fn, data) {
                table[exp] = wrapped
            }
        }
        plugins[dll] = table
        // Declared exports without code are still exported (they report "not implemented" when called).
        emulatorConfig.append(["name": dll, "exports": keys])
    }

    /// `module`: base64 text or bytes. `data`: a string as is, anything else as JSON (as the browser host passes it).
    private func addWasm(_ dll: String, module: JSValue, data: JSValue?) {
        let bytes: Data?
        if module.isString {
            bytes = Data(base64Encoded: module.toString() ?? "", options: .ignoreUnknownCharacters)
        } else {
            bytes = (call("__wceBytes", module)?.toArray() as? [NSNumber]).map { Data($0.map(\.uint8Value)) }
        }
        guard let bytes, !bytes.isEmpty else {
            log(WCE_LOG_ERROR, "host DLL \(dll): \"wasm\" must be base64 or bytes")
            return
        }
        var text = ""
        if let data {
            text = data.isString ? (data.toString() ?? "") : (call("JSON.stringify", data)?.toString() ?? "")
        }
        do {
            let plugin = try WasmPlugin(module: bytes, name: dll, data: Data(text.utf8)) { [weak self] line in
                self?.log(WCE_LOG_INFO, line)
            }
            wasmPlugins[dll] = plugin
            emulatorConfig.append(["name": dll, "exports": plugin.exports])
        } catch {
            log(WCE_LOG_ERROR, "host DLL \(dll): \(error.localizedDescription)")
        }
    }

    /// The property, or nil when it is missing, undefined or null.
    private func present(_ v: JSValue, _ key: String) -> JSValue? {
        guard let p = v.objectForKeyedSubscript(key), !p.isUndefined, !p.isNull else { return nil }
        return p
    }

    private func length(_ array: JSValue) -> Int {
        Int(array.objectForKeyedSubscript("length")?.toInt32() ?? 0)
    }

    /// Calls a global function (or `Object.keys`). Leaves `thrown` set if it threw; nil then.
    private func call(_ function: String, _ args: Any...) -> JSValue? {
        thrown = nil
        let r = ctx.evaluateScript(function)?.call(withArguments: args)
        return thrown == nil ? r : nil
    }

    private func installNatives() {
        let read: @convention(block) (JSValue, JSValue) -> Any = { addr, len in
            let n = Int(len.toUInt32())
            guard n <= HostConstants.maxGuestTransfer else { return NSNull() }
            var buf = [UInt8](repeating: 0, count: n)
            let ok = buf.withUnsafeMutableBufferPointer { wce_guest_read(addr.toUInt32(), $0.baseAddress, n) }
            return ok == 1 ? buf.map { NSNumber(value: $0) } : NSNull()
        }
        let write: @convention(block) (JSValue, JSValue) -> Bool = { addr, data in
            guard let list = data.toArray() as? [NSNumber], list.count <= HostConstants.maxGuestTransfer else { return false }
            let bytes = list.map(\.uint8Value)
            return bytes.withUnsafeBufferPointer { wce_guest_write(addr.toUInt32(), $0.baseAddress, bytes.count) } == 1
        }
        let logText: @convention(block) (String) -> Void = { [weak self] text in self?.log(WCE_LOG_INFO, text) }
        let requestNext: @convention(block) (JSValue) -> Void = { id in _ = wce_host_next(id.toUInt32()) }
        let settle: @convention(block) (JSValue, JSValue, JSValue, JSValue) -> Void = { id, ret, hasError, error in
            _ = wce_host_settle(id.toUInt32(), ret.toUInt32(), error.toUInt32(), hasError.toInt32())
        }
        let fail: @convention(block) (JSValue, String) -> Void = { [weak self] id, text in
            self?.log(WCE_LOG_ERROR, text)
            _ = wce_host_settle(id.toUInt32(), 0, HostConstants.errorGenFailure, 1)
        }
        ctx.setObject(read, forKeyedSubscript: "__wceRead" as NSString)
        ctx.setObject(write, forKeyedSubscript: "__wceWrite" as NSString)
        ctx.setObject(logText, forKeyedSubscript: "__wceLog" as NSString)
        ctx.setObject(requestNext, forKeyedSubscript: "__wceRequestNext" as NSString)
        ctx.setObject(settle, forKeyedSubscript: "__wceSettle" as NSString)
        ctx.setObject(fail, forKeyedSubscript: "__wceFail" as NSString)
    }
}
