import Foundation

/// A version as Paisley's release tags write it (v1.2.3, v1.2.3-rc.1), ordered as Semantic Versioning orders them:
/// numbers first, then a prerelease is older than the release, and prerelease identifiers compare numerically when
/// both are numbers.
struct ReleaseVersion: Comparable, CustomStringConvertible {
    /// Major, minor and patch (missing parts are 0).
    let core: [Int]
    /// Prerelease identifiers ("rc", "1"); empty for a release.
    let prerelease: [String]
    /// As written, the tag itself for a release build.
    let text: String

    init?(_ string: String) {
        var t = string.trimmingCharacters(in: .whitespaces)
        if t.first == "v" || t.first == "V" { t.removeFirst() }
        // Build metadata (+...) does not order.
        let withoutBuild = String(t.split(separator: "+", maxSplits: 1, omittingEmptySubsequences: false).first ?? "")
        let parts = withoutBuild.split(separator: "-", maxSplits: 1, omittingEmptySubsequences: false).map(String.init)
        let numbers = parts[0].split(separator: ".", omittingEmptySubsequences: false).map { Int($0) }
        guard (1...3).contains(numbers.count), numbers.allSatisfy({ ($0 ?? -1) >= 0 }) else { return nil }
        core = Array((numbers.compactMap { $0 } + [0, 0]).prefix(3))
        if parts.count > 1 {
            let ids = parts[1].split(separator: ".", omittingEmptySubsequences: false).map(String.init)
            guard !ids.contains(where: \.isEmpty) else { return nil }
            prerelease = ids
        } else {
            prerelease = []
        }
        text = string
    }

    var isPrerelease: Bool { !prerelease.isEmpty }
    var description: String { text }

    static func == (a: ReleaseVersion, b: ReleaseVersion) -> Bool {
        a.core == b.core && a.prerelease == b.prerelease
    }

    static func < (a: ReleaseVersion, b: ReleaseVersion) -> Bool {
        if a.core != b.core { return a.core.lexicographicallyPrecedes(b.core) }
        switch (a.prerelease.isEmpty, b.prerelease.isEmpty) {
        case (true, _): return false
        case (false, true): return true
        case (false, false): break
        }
        for (x, y) in zip(a.prerelease, b.prerelease) where x != y {
            switch (Int(x), Int(y)) {
            case let (i?, j?): return i < j
            case (.some, nil): return true
            case (nil, .some): return false
            case (nil, nil): return x < y
            }
        }
        return a.prerelease.count < b.prerelease.count
    }
}

extension ReleaseVersion {
    /// The running app's version: the release tag a tag's build carries in its Info.plist, or for any other build its
    /// marketing version marked as a development build, which a release of that same version is newer than.
    static let running: (version: ReleaseVersion, isRelease: Bool) = {
        let info = Bundle.main.infoDictionary ?? [:]
        if let tag = info[HostConstants.releaseTagInfoKey] as? String, let v = ReleaseVersion(tag) {
            return (v, true)
        }
        let marketing = info["CFBundleShortVersionString"] as? String ?? "0.0.0"
        let dev = ReleaseVersion("\(marketing)-\(HostConstants.devPrerelease)") ?? ReleaseVersion("0.0.0-\(HostConstants.devPrerelease)")!
        return (dev, false)
    }()
}
