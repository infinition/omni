import Foundation

public struct TrackedGitHubApp: Codable, Identifiable, Equatable, Sendable {
    public var id: String { repoSlug.lowercased() }
    public var repoSlug: String          // e.g. "infinition/waveshare-watch-rs"
    public var targetFatName: String     // e.g. "WATCH.BIN"
    public var installedTag: String?     // e.g. "v0.5.0"
    public var latestTag: String?
    public var latestBinURL: String?
    public var latestBinSize: Int?
    public var latestReleaseURL: String?
    public var lastChecked: Date?

    public var hasUpdate: Bool {
        guard let latest = latestTag, !latest.isEmpty else { return false }
        guard let installed = installedTag, !installed.isEmpty else { return true }
        return latest != installed
    }
}

private struct GitHubReleaseResponse: Decodable {
    let tag_name: String
    let html_url: String
    let assets: [GitHubAsset]
}

private struct GitHubAsset: Decodable {
    let name: String
    let size: Int
    let browser_download_url: String
}

public enum GitHubTracker {
    /// Normalize "https://github.com/owner/repo" or "owner/repo" into "owner/repo".
    public static func normalizeSlug(_ input: String) -> String? {
        var s = input.trimmingCharacters(in: .whitespacesAndNewlines)
        if s.hasPrefix("https://github.com/") {
            s = String(s.dropFirst("https://github.com/".count))
        } else if s.hasPrefix("http://github.com/") {
            s = String(s.dropFirst("http://github.com/".count))
        } else if s.hasPrefix("github.com/") {
            s = String(s.dropFirst("github.com/".count))
        }
        if s.hasSuffix(".git") {
            s = String(s.dropLast(4))
        }
        let parts = s.split(separator: "/").map(String.init)
        guard parts.count >= 2, !parts[0].isEmpty, !parts[1].isEmpty else { return nil }
        return "\(parts[0])/\(parts[1])"
    }

    public static func defaultStoreURL() -> URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? URL(fileURLWithPath: NSTemporaryDirectory())
        let dir = base.appendingPathComponent("OmniStudio", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir.appendingPathComponent("tracked_repos.json")
    }

    public static func loadTracked() -> [TrackedGitHubApp] {
        let url = defaultStoreURL()
        if let data = try? Data(contentsOf: url),
           let items = try? JSONDecoder().decode([TrackedGitHubApp].self, from: data) {
            return items
        }
        // Pre-seed with the user's flagship smartwatch repo as a ready-to-use example
        return [
            TrackedGitHubApp(
                repoSlug: "infinition/waveshare-watch-rs",
                targetFatName: "WATCH.BIN",
                installedTag: nil,
                latestTag: nil,
                latestBinURL: nil,
                latestBinSize: nil,
                latestReleaseURL: nil,
                lastChecked: nil
            )
        ]
    }

    public static func saveTracked(_ items: [TrackedGitHubApp]) {
        let url = defaultStoreURL()
        if let data = try? JSONEncoder().encode(items) {
            try? data.write(to: url, options: .atomic)
        }
    }

    public static func fetchLatestRelease(slug: String) async throws -> (tag: String, htmlURL: String, binURL: String?, binSize: Int?) {
        guard let url = URL(string: "https://api.github.com/repos/\(slug)/releases/latest") else {
            throw URLError(.badURL)
        }
        var req = URLRequest(url: url)
        req.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        req.setValue("OmniStudio/0.1", forHTTPHeaderField: "User-Agent")
        req.timeoutInterval = 12

        let (data, response) = try await URLSession.shared.data(for: req)
        if let http = response as? HTTPURLResponse, http.statusCode != 200 {
            throw URLError(.badServerResponse)
        }
        let rel = try JSONDecoder().decode(GitHubReleaseResponse.self, from: data)
        let binAsset = rel.assets.first { $0.name.lowercased().hasSuffix(".bin") }
        return (rel.tag_name, rel.html_url, binAsset?.browser_download_url, binAsset?.size)
    }

    public static func downloadBinary(from urlString: String) async throws -> Data {
        guard let url = URL(string: urlString) else { throw URLError(.badURL) }
        var req = URLRequest(url: url)
        req.setValue("OmniStudio/0.1", forHTTPHeaderField: "User-Agent")
        req.timeoutInterval = 60
        let (data, _) = try await URLSession.shared.data(for: req)
        return data
    }
}
