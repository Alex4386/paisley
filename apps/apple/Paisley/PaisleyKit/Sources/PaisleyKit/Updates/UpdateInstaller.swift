#if os(macOS)
import AppKit
import CryptoKit
import Foundation
import Security

/// Installs a release in place of the running Paisley.app, as inaba's selfupdate does for Inaba.app: the disk image is
/// downloaded and checked against the release's SHA256SUMS, mounted, and the app on it must be Paisley (the same bundle
/// identifier) signed by the same team as the running app. It is copied next to the running one and swapped in; the
/// running app keeps running from memory until it relaunches.
enum UpdateInstaller {
    typealias Failure = UpdateFeed.Failure

    /// Why the running app cannot be replaced where it is, or nil when it can. macOS runs an app opened from where it
    /// was downloaded off a read-only copy (App Translocation), and a disk image is read-only.
    static func refusal(for bundle: URL = Bundle.main.bundleURL) -> String? {
        if bundle.path.contains("/AppTranslocation/") { return "Move Paisley to the Applications folder to update it." }
        if (try? bundle.resourceValues(forKeys: [.volumeIsReadOnlyKey]))?.volumeIsReadOnly == true {
            return "Copy Paisley to the Applications folder to update it: it runs from a read-only disk."
        }
        if !FileManager.default.isWritableFile(atPath: bundle.deletingLastPathComponent().path) {
            return "Paisley cannot write to \(bundle.deletingLastPathComponent().path), where it is installed."
        }
        return nil
    }

    /// Downloads, checks and installs the release; `progress` gets the download's fraction (0...1).
    static func install(_ release: AppRelease, progress: @escaping @Sendable (Double) -> Void) async throws {
        let bundle = Bundle.main.bundleURL
        if let why = refusal(for: bundle) { throw Failure(why) }
        guard let sumsURL = release.sums else { throw Failure("The release has no \(HostConstants.updateSumsAsset): not installing it.") }

        let work = FileManager.default.temporaryDirectory.appendingPathComponent("paisley-update-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: work, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: work) }

        let sums = try await URLSession.shared.data(from: sumsURL).0
        guard let expected = hash(of: release.dmgName, in: sums) else {
            throw Failure("\(HostConstants.updateSumsAsset) does not list \(release.dmgName).")
        }
        let image = work.appendingPathComponent(release.dmgName)
        let digest = try await download(release.dmg, to: image, progress: progress)
        guard digest == expected else { throw Failure("The downloaded disk image does not match its SHA-256 in the release.") }

        let mount = work.appendingPathComponent("mount")
        try FileManager.default.createDirectory(at: mount, withIntermediateDirectories: true)
        try run("/usr/bin/hdiutil", ["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint", mount.path, image.path])
        defer { try? run("/usr/bin/hdiutil", ["detach", "-force", mount.path]) }

        let candidate = mount.appendingPathComponent(bundle.lastPathComponent)
        guard let id = Bundle(url: candidate)?.bundleIdentifier, id == Bundle.main.bundleIdentifier else {
            throw Failure("The disk image does not hold \(bundle.lastPathComponent).")
        }
        try checkSignature(of: candidate)

        // Staged on the same volume as the app, so the swap is a rename.
        let staged = bundle.deletingLastPathComponent().appendingPathComponent(".\(bundle.lastPathComponent).update-\(UUID().uuidString)")
        try run("/usr/bin/ditto", [candidate.path, staged.path])
        do {
            _ = try FileManager.default.replaceItemAt(bundle, withItemAt: staged)
        } catch {
            try? FileManager.default.removeItem(at: staged)
            throw Failure("Paisley could not be replaced: \(error.localizedDescription)")
        }
    }

    /// Opens the app again once this process has quit, then quits.
    @MainActor static func relaunch() {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/bin/sh")
        p.arguments = ["-c", "while kill -0 \"$0\" 2>/dev/null; do sleep 0.2; done; /usr/bin/open \"$1\"",
                       String(ProcessInfo.processInfo.processIdentifier), Bundle.main.bundleURL.path]
        try? p.run()
        NSApp.terminate(nil)
    }

    /// The hash sha256sum gives `name`, in its "<hex>  <name>" lines.
    static func hash(of name: String, in sums: Data) -> String? {
        for line in String(decoding: sums, as: UTF8.self).split(whereSeparator: \.isNewline) {
            let fields = line.split(separator: " ", omittingEmptySubsequences: true)
            guard fields.count >= 2 else { continue }
            var file = String(fields[fields.count - 1])
            if file.hasPrefix("*") { file.removeFirst() }
            if file == name { return fields[0].lowercased() }
        }
        return nil
    }

    /// Streams the file to disk, hashing it on the way.
    private static func download(_ url: URL, to file: URL, progress: @escaping @Sendable (Double) -> Void) async throws -> String {
        let (bytes, response) = try await URLSession.shared.bytes(from: url)
        guard (response as? HTTPURLResponse)?.statusCode == 200 else { throw Failure("The disk image could not be downloaded.") }
        let total = response.expectedContentLength
        FileManager.default.createFile(atPath: file.path, contents: nil)
        let out = try FileHandle(forWritingTo: file)
        defer { try? out.close() }
        var hasher = SHA256()
        var buffer = Data()
        buffer.reserveCapacity(1 << 16)
        var written: Int64 = 0
        for try await byte in bytes {
            buffer.append(byte)
            if buffer.count == 1 << 16 {
                hasher.update(data: buffer)
                try out.write(contentsOf: buffer)
                written += Int64(buffer.count)
                buffer.removeAll(keepingCapacity: true)
                if total > 0 { progress(Double(written) / Double(total)) }
            }
        }
        hasher.update(data: buffer)
        try out.write(contentsOf: buffer)
        progress(1)
        return hasher.finalize().map { String(format: "%02x", $0) }.joined()
    }

    /// The new app must be validly signed, and when the running app is signed by a team (a release build), by that
    /// same team with Apple's certificate chain.
    private static func checkSignature(of app: URL) throws {
        var code: SecStaticCode?
        guard SecStaticCodeCreateWithPath(app as CFURL, [], &code) == errSecSuccess, let code else {
            throw Failure("The new app's signature could not be read.")
        }
        var requirement: SecRequirement?
        if let team = runningTeam() {
            let id = Bundle.main.bundleIdentifier ?? ""
            let text = "anchor apple generic and identifier \"\(id)\" and certificate leaf[subject.OU] = \"\(team)\""
            guard SecRequirementCreateWithString(text as CFString, [], &requirement) == errSecSuccess else {
                throw Failure("The signature requirement could not be made.")
            }
        }
        let flags = SecCSFlags(rawValue: kSecCSCheckAllArchitectures | kSecCSStrictValidate | kSecCSCheckNestedCode)
        let status = SecStaticCodeCheckValidity(code, flags, requirement)
        guard status == errSecSuccess else {
            throw Failure("The new app is not signed as this Paisley is (\(status)): not installing it.")
        }
    }

    /// The team that signed the running app, or nil for an ad hoc (development) build.
    private static func runningTeam() -> String? {
        var me: SecCode?
        guard SecCodeCopySelf([], &me) == errSecSuccess, let me else { return nil }
        var staticMe: SecStaticCode?
        guard SecCodeCopyStaticCode(me, [], &staticMe) == errSecSuccess, let staticMe else { return nil }
        var info: CFDictionary?
        guard SecCodeCopySigningInformation(staticMe, SecCSFlags(rawValue: kSecCSSigningInformation), &info) == errSecSuccess,
              let dict = info as? [String: Any] else { return nil }
        return dict[kSecCodeInfoTeamIdentifier as String] as? String
    }

    /// Runs a tool and waits, failing with its output when it fails or takes too long.
    private static func run(_ tool: String, _ args: [String]) throws {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: tool)
        p.arguments = args
        let pipe = Pipe()
        p.standardOutput = pipe
        p.standardError = pipe
        try p.run()
        let deadline = Date().addingTimeInterval(HostConstants.updateToolTimeout)
        while p.isRunning && Date() < deadline { Thread.sleep(forTimeInterval: 0.1) }
        if p.isRunning {
            p.terminate()
            throw Failure("\((tool as NSString).lastPathComponent) did not finish.")
        }
        let output = String(decoding: pipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
        guard p.terminationStatus == 0 else {
            throw Failure("\((tool as NSString).lastPathComponent) failed: \(output.trimmingCharacters(in: .whitespacesAndNewlines))")
        }
    }
}
#endif
