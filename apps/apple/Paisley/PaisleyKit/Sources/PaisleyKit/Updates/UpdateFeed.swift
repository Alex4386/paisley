#if os(macOS)
import Foundation

/// A release of the Mac app on GitHub: its tag, notes and the disk image to install.
struct AppRelease: Equatable {
    let tag: String
    let version: ReleaseVersion
    let name: String
    let notes: String
    let page: URL
    let dmgName: String
    let dmg: URL
    /// SHA256SUMS of the release; an update is not installed without it.
    let sums: URL?
}

/// Reads the repository's releases from GitHub's REST API (unauthenticated: the repository is public). GitHub sees
/// the address a check comes from, and nothing else is sent.
enum UpdateFeed {
    private struct Release: Decodable {
        let tag_name: String
        let name: String?
        let body: String?
        let html_url: URL
        let draft: Bool
        let prerelease: Bool
        let assets: [Asset]
    }

    private struct Asset: Decodable {
        let name: String
        let browser_download_url: URL
    }

    struct Failure: LocalizedError {
        let errorDescription: String?
        init(_ message: String) { errorDescription = message }
    }

    /// The newest release with a Mac disk image, prereleases too when `prereleases` is set. GitHub lists releases by
    /// creation, which is not always the order of their versions, so the versions decide.
    static func latest(prereleases: Bool) async throws -> AppRelease? {
        var request = URLRequest(url: URL(string: "https://api.github.com/repos/\(HostConstants.updateRepo)/releases?per_page=\(HostConstants.updateReleasesPerPage)")!)
        request.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        request.setValue("Paisley/\(ReleaseVersion.running.version)", forHTTPHeaderField: "User-Agent")
        let (data, response) = try await URLSession.shared.data(for: request)
        guard let http = response as? HTTPURLResponse else { throw Failure("GitHub did not answer.") }
        guard http.statusCode == 200 else { throw Failure("GitHub answered \(http.statusCode) for the releases.") }
        let releases = try JSONDecoder().decode([Release].self, from: data)
        let candidates: [AppRelease] = releases.compactMap { r in
            guard !r.draft, prereleases || !r.prerelease, let version = ReleaseVersion(r.tag_name),
                  let dmg = r.assets.first(where: { $0.name.hasPrefix(HostConstants.updateAssetPrefix) && $0.name.hasSuffix(HostConstants.updateAssetSuffix) })
            else { return nil }
            let sums = r.assets.first { $0.name == HostConstants.updateSumsAsset }?.browser_download_url
            return AppRelease(tag: r.tag_name, version: version, name: r.name ?? r.tag_name, notes: r.body ?? "",
                              page: r.html_url, dmgName: dmg.name, dmg: dmg.browser_download_url, sums: sums)
        }
        return candidates.max { $0.version < $1.version }
    }
}
#endif
