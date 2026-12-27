import Foundation

/// Profiles shared as a link (the browser shell's profile-url.ts): a raw file URL, or a gist / GitHub file page, which
/// is turned into its raw URL.
enum ProfileLink {
    struct Failure: LocalizedError {
        let errorDescription: String?
        init(_ why: String) { errorDescription = why }
    }

    /// The pasted text when it is a single http(s) URL, else nil.
    static func url(from text: String) -> URL? {
        let t = text.trimmingCharacters(in: .whitespacesAndNewlines)
        let lower = t.lowercased()
        guard lower.hasPrefix("http://") || lower.hasPrefix("https://"), !t.contains(where: \.isWhitespace) else { return nil }
        return URL(string: t)
    }

    /// The URL the profile text is fetched from.
    static func raw(_ url: URL) -> URL {
        let parts = url.pathComponents.filter { $0 != "/" }
        func on(_ host: String, _ path: [String]) -> URL {
            path.reduce(URL(string: "https://\(host)")!) { $0.appendingPathComponent($1) }
        }
        // gist.github.com/<user>/<id>[/<revision>]: the raw of the gist's first file.
        if url.host == "gist.github.com", parts.count >= 2 {
            return on("gist.githubusercontent.com", [parts[0], parts[1], "raw"] + parts.dropFirst(2).prefix(1))
        }
        // github.com/<owner>/<repo>/blob/<ref>/<path>
        if url.host == "github.com", parts.count >= 5, parts[2] == "blob" {
            return on("raw.githubusercontent.com", Array(parts.prefix(2) + parts.dropFirst(3)))
        }
        return url
    }

    /// A profile name from a file name ("v5w.wince-profile.js" -> "v5w"); nil for a name that is not a profile file's.
    static func name(ofFile file: String) -> String? {
        let ext = (file as NSString).pathExtension.lowercased()
        guard ext == "json" || HostConstants.profileScriptExtensions.contains(ext) else { return nil }
        var base = (file as NSString).deletingPathExtension
        if base.lowercased().hasSuffix(HostConstants.profileNameSuffix) { base.removeLast(HostConstants.profileNameSuffix.count) }
        return base.isEmpty ? nil : base
    }

    /// Downloads the profile text.
    static func fetch(_ url: URL) async throws -> String {
        let raw = raw(url)
        let request = URLRequest(url: raw, cachePolicy: .reloadIgnoringLocalCacheData)
        let (data, response): (Data, URLResponse)
        do { (data, response) = try await URLSession.shared.data(for: request) } catch {
            throw Failure("Could not fetch \(raw.absoluteString): \(error.localizedDescription)")
        }
        if let http = response as? HTTPURLResponse, !(200..<300).contains(http.statusCode) {
            throw Failure("Could not fetch \(raw.absoluteString): HTTP \(http.statusCode)")
        }
        guard data.count <= HostConstants.maxProfileBytes else { throw Failure("\(raw.absoluteString) is too large for a profile") }
        guard let text = String(data: data, encoding: .utf8) else { throw Failure("\(raw.absoluteString) is not UTF-8 text") }
        return text
    }
}
