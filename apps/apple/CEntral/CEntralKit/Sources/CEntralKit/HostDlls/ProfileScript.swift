import Foundation
import JavaScriptCore

/// Profile scripts (the browser shell's wince-profile.js, src/shared/profile-script.ts): an ES module whose default
/// export is the profile object, or a (possibly async) function returning it. JavaScriptCore runs classic scripts,
/// so the module's `export` syntax is rewritten first; `import` is not available.
enum ProfileScript {
    enum Failure: LocalizedError {
        case unsupported(String)
        case failed(String)

        var errorDescription: String? {
            switch self {
            case let .unsupported(why): return "Profile script: \(why)"
            case let .failed(why): return "Profile script: \(why)"
            }
        }
    }

    /// Global the rewritten script stores its default export in.
    private static let exportsGlobal = "__wceExports"

    private static func regex(_ pattern: String) -> NSRegularExpression {
        // The patterns are constants: a failure here is a programming error.
        try! NSRegularExpression(pattern: pattern, options: [.anchorsMatchLines])
    }

    private static let importLine = regex(#"^\s*import\s+[\w{*'"]"#)
    private static let exportDefault = regex(#"^(\s*)export\s+default\s+"#)
    private static let exportAsDefault = regex(#"^(\s*)export\s*\{\s*([A-Za-z_$][\w$]*)\s+as\s+default\s*\}\s*;?"#)
    private static let exportList = regex(#"^(\s*)export\s*\{[^}]*\}\s*;?"#)
    private static let exportDecl = regex(#"^(\s*)export\s+(?=(const|let|var|function|async|class)\b)"#)

    /// The module as a classic script that leaves its default export in `__wceExports.default`.
    static func classicSource(_ module: String) throws -> String {
        let all = { (s: String) in NSRange(s.startIndex..., in: s) }
        if importLine.firstMatch(in: module, range: all(module)) != nil {
            throw Failure.unsupported("`import` is not supported in CEntral; put everything in the one file")
        }
        var s = module
        s = exportAsDefault.stringByReplacingMatches(in: s, range: all(s), withTemplate: "$1globalThis.\(exportsGlobal).default = $2;")
        s = exportList.stringByReplacingMatches(in: s, range: all(s), withTemplate: "$1")
        s = exportDefault.stringByReplacingMatches(in: s, range: all(s), withTemplate: "$1globalThis.\(exportsGlobal).default = ")
        s = exportDecl.stringByReplacingMatches(in: s, range: all(s), withTemplate: "$1")
        return "globalThis.\(exportsGlobal) = {};\n" + s
    }

    /// Runs the script in `ctx` and returns its profile object (functions called, promises awaited).
    static func evaluate(_ source: String, in ctx: JSContext) throws -> JSValue {
        var thrown: String?
        let previous = ctx.exceptionHandler
        ctx.exceptionHandler = { _, e in thrown = e?.toString() ?? "unknown error" }
        defer { ctx.exceptionHandler = previous }

        ctx.evaluateScript(try classicSource(source))
        if let thrown { throw Failure.failed(thrown) }
        guard var p = ctx.objectForKeyedSubscript(exportsGlobal)?.objectForKeyedSubscript("default") else {
            throw Failure.failed("no default export")
        }
        if isFunction(p, ctx) {
            p = p.call(withArguments: []) ?? JSValue(undefinedIn: ctx)
            if let thrown { throw Failure.failed(thrown) }
        }
        p = try settle(p, ctx)
        guard p.isObject, !p.isArray, !isFunction(p, ctx) else {
            throw Failure.failed("a profile script must `export default` a profile object (or a function returning one)")
        }
        return p
    }

    /// The plain data of a profile script (what the shell stores next to its source): every field but the host DLLs,
    /// whose functions stay in the script. Byte arrays become arrays of numbers.
    static func plainProfile(_ source: String) throws -> [String: Any] {
        guard let ctx = JSContext() else { throw Failure.failed("JavaScriptCore is unavailable") }
        let p = try evaluate(source, in: ctx)
        let stringify = ctx.evaluateScript("""
            (p) => {
              const { hostDlls, script, ...plain } = p;
              return JSON.stringify(plain, (k, v) => (ArrayBuffer.isView(v) ? Array.from(v) : v));
            }
            """)
        guard let text = stringify?.call(withArguments: [p])?.toString(),
              let data = text.data(using: .utf8),
              let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
        else { throw Failure.failed("the profile is not plain data") }
        return obj
    }

    static func isFunction(_ v: JSValue, _ ctx: JSContext) -> Bool {
        ctx.evaluateScript("(v) => typeof v === 'function'")?.call(withArguments: [v])?.toBool() ?? false
    }

    /// Awaits a thenable. JavaScriptCore runs pending promise jobs when each API call returns, so a promise that
    /// does not wait for timers or I/O has settled by the time `then` returns.
    private static func settle(_ v: JSValue, _ ctx: JSContext) throws -> JSValue {
        guard v.isObject, let then = v.objectForKeyedSubscript("then"), isFunction(then, ctx) else { return v }
        var value: JSValue?
        var error: String?
        let resolve: @convention(block) (JSValue) -> Void = { value = $0 }
        let reject: @convention(block) (JSValue) -> Void = { error = $0.toString() }
        v.invokeMethod("then", withArguments: [JSValue(object: resolve, in: ctx) as Any, JSValue(object: reject, in: ctx) as Any])
        if let error { throw Failure.failed(error) }
        guard let value else { throw Failure.failed("the profile promise did not settle (timers and network are not available)") }
        return value
    }
}
