import Foundation
import SwiftUI

@MainActor
public final class OmniViewModel: ObservableObject {
    @Published public var connectedPort: String?
    @Published public var availablePorts: [String] = []
    @Published public var telemetry: OmniTelemetry?
    @Published public var apps: [DeviceAppItem] = []
    @Published public var notes: [DeviceNoteItem] = []
    @Published public var selectedSdDir: OmniDir = .mp3
    @Published public var sdFiles: [SdFileItem] = []
    @Published public var trackedRepos: [TrackedGitHubApp] = GitHubTracker.loadTracked()

    @Published public var isBusy = false
    @Published public var transferLabel: String = ""
    @Published public var transferProgress: Double = 0.0
    @Published public var statusMessage: String = ""
    @Published public var errorMessage: String?

    private let client = OmniUsbClient()
    private var pollTask: Task<Void, Never>?

    public init() {
        scanAndConnect()
        startAutoPoll()
    }

    deinit {
        pollTask?.cancel()
    }

    public func startAutoPoll() {
        pollTask?.cancel()
        pollTask = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 3_000_000_000)
                guard let self else { return }
                if !self.isBusy {
                    if self.connectedPort != nil {
                        await self.refreshTelemetryOnly()
                    } else {
                        self.scanAndConnect()
                    }
                }
            }
        }
    }

    public func scanAndConnect() {
        let ports = OmniUsbClient.discoverPorts()
        availablePorts = ports
        guard let target = ports.first else {
            connectedPort = nil
            telemetry = nil
            return
        }
        let clientRef = client
        let curDir = selectedSdDir
        Task {
            do {
                let (info, appList, noteList, dirFiles) = try await Task.detached {
                    try clientRef.connect(port: target)
                    let info = try clientRef.fetchInfo()
                    let appList = try clientRef.listApps()
                    let noteList = try clientRef.listVault()
                    let dirFiles = (try? clientRef.listDir(curDir)) ?? []
                    return (info, appList, noteList, dirFiles)
                }.value
                connectedPort = target
                telemetry = info
                apps = appList
                notes = noteList
                sdFiles = dirFiles
                errorMessage = nil
            } catch {
                await Task.detached { clientRef.disconnect() }.value
                connectedPort = nil
                telemetry = nil
            }
        }
    }

    public func refreshAll() {
        guard connectedPort != nil, !isBusy else {
            scanAndConnect()
            return
        }
        let clientRef = client
        let curDir = selectedSdDir
        Task {
            do {
                let (info, appList, noteList, dirFiles) = try await Task.detached {
                    let info = try clientRef.fetchInfo()
                    let appList = try clientRef.listApps()
                    let noteList = try clientRef.listVault()
                    let dirFiles = (try? clientRef.listDir(curDir)) ?? []
                    return (info, appList, noteList, dirFiles)
                }.value
                telemetry = info
                apps = appList
                notes = noteList
                sdFiles = dirFiles
                errorMessage = nil
            } catch {
                connectedPort = nil
                telemetry = nil
            }
        }
    }

    private func refreshTelemetryOnly() async {
        guard connectedPort != nil else { return }
        let clientRef = client
        let result = await Task.detached { () -> OmniTelemetry? in
            try? clientRef.fetchInfo()
        }.value
        if let info = result {
            telemetry = info
        } else {
            connectedPort = nil
            telemetry = nil
        }
    }

    public func syncClock() {
        guard connectedPort != nil, !isBusy else { return }
        let clientRef = client
        Task {
            do {
                try await Task.detached {
                    try clientRef.syncCurrentTime()
                }.value
                statusMessage = "RTC synced"
                errorMessage = nil
            } catch {
                errorMessage = error.localizedDescription
            }
        }
    }

    public func selectSdDir(_ dir: OmniDir) {
        selectedSdDir = dir
        guard connectedPort != nil, !isBusy else { return }
        let clientRef = client
        Task {
            let files = await Task.detached {
                (try? clientRef.listDir(dir)) ?? []
            }.value
            sdFiles = files
        }
    }

    public func uploadLocalFiles(_ urls: [URL], targetDir: OmniDir, rawToTargetDir: Bool = false) {
        guard connectedPort != nil, !isBusy, !urls.isEmpty else { return }
        isBusy = true
        errorMessage = nil
        let clientRef = client

        Task {
            defer {
                isBusy = false
                transferLabel = ""
                transferProgress = 0
                refreshAll()
            }
            for url in urls {
                let ext = url.pathExtension.lowercased()
                let uploadData: Data
                let fatName: String
                let dir: OmniDir

                let isImageExt = ["png", "ico", "jpg", "jpeg", "webp", "icns"].contains(ext)
                let shouldConvertIcon = isImageExt && (!rawToTargetDir || targetDir == .apps || targetDir == .root)

                if shouldConvertIcon {
                    guard let iconData = OmniFrameCodec.convertImageToRgb565Icon(url: url) else {
                        errorMessage = "Failed to convert icon: \(url.lastPathComponent)"
                        continue
                    }
                    uploadData = iconData
                    fatName = OmniFrameCodec.sanitizeFat83(name: url.lastPathComponent, forcedExt: "ICO")
                    dir = rawToTargetDir ? targetDir : .apps
                } else if !rawToTargetDir && ext == "md" {
                    guard let raw = try? Data(contentsOf: url) else { continue }
                    uploadData = raw
                    fatName = OmniFrameCodec.sanitizeFat83(name: url.lastPathComponent, forcedExt: "MD")
                    dir = .vault
                } else {
                    guard let raw = try? Data(contentsOf: url) else { continue }
                    uploadData = raw
                    fatName = OmniFrameCodec.sanitizeFat83(name: url.lastPathComponent)
                    dir = targetDir
                }

                transferLabel = fatName
                transferProgress = 0
                let onProg: @Sendable (Double) -> Void = { [weak self = self] pct in
                    Task { @MainActor in self?.transferProgress = pct }
                }
                do {
                    try await Task.detached {
                        try clientRef.uploadFile(dir: dir, fatName: fatName, data: uploadData, onProgress: onProg)
                    }.value
                    if shouldConvertIcon {
                        statusMessage = "\(fatName) (48x48 OIA1) -> \(dir.displayPath)"
                    }
                } catch {
                    errorMessage = error.localizedDescription
                    break
                }
            }
        }
    }

    public func uploadIconForApp(_ url: URL, app: DeviceAppItem) {
        guard connectedPort != nil, !isBusy else { return }
        guard let iconData = OmniFrameCodec.convertImageToRgb565Icon(url: url) else {
            errorMessage = "Unsupported image format"
            return
        }
        let targetDir: OmniDir = app.dir == "APPS" ? .apps : .root
        let fatName = OmniFrameCodec.sanitizeFat83(name: app.name, forcedExt: "ICO")
        isBusy = true
        errorMessage = nil
        transferLabel = fatName
        transferProgress = 0
        let clientRef = client

        Task {
            defer {
                isBusy = false
                transferLabel = ""
                transferProgress = 0
                refreshAll()
            }
            let onProg: @Sendable (Double) -> Void = { [weak self = self] pct in
                Task { @MainActor in self?.transferProgress = pct }
            }
            do {
                try await Task.detached {
                    try clientRef.uploadFile(dir: targetDir, fatName: fatName, data: iconData, onProgress: onProg)
                }.value
            } catch {
                errorMessage = error.localizedDescription
            }
        }
    }

    public func syncObsidianFolder(_ folderURL: URL) {
        let fm = FileManager.default
        guard let items = try? fm.contentsOfDirectory(at: folderURL, includingPropertiesForKeys: nil) else {
            return
        }
        let mdFiles = items.filter { $0.pathExtension.lowercased() == "md" }
        uploadLocalFiles(mdFiles, targetDir: .vault)
    }

    public func deleteFile(dir: OmniDir, name: String) {
        guard connectedPort != nil, !isBusy else { return }
        let clientRef = client
        Task {
            do {
                try await Task.detached {
                    try clientRef.deleteFile(dir: dir, fatName: name)
                }.value
                refreshAll()
            } catch {
                errorMessage = error.localizedDescription
            }
        }
    }

    public func launchApp(index: Int) {
        guard connectedPort != nil, !isBusy else { return }
        let clientRef = client
        Task {
            do {
                try await Task.detached {
                    try clientRef.launchApp(index: index)
                }.value
                statusMessage = "Launching..."
                connectedPort = nil
            } catch {
                errorMessage = error.localizedDescription
            }
        }
    }

    public func clearSlot(_ slot: UInt8) {
        guard connectedPort != nil, !isBusy else { return }
        let clientRef = client
        Task {
            do {
                try await Task.detached {
                    try clientRef.clearSlot(slot)
                }.value
                refreshAll()
            } catch {
                errorMessage = error.localizedDescription
            }
        }
    }

    /// Force-return to Omni OS (factory partition) from ANY running third-party .bin
    /// by erasing the 8 KB otadata partition at 0xF000 via espflash.
    public func returnToOmniRecovery() {
        let port = connectedPort ?? OmniUsbClient.discoverPorts().first ?? "/dev/cu.usbmodem1101"
        isBusy = true
        transferLabel = "Return to Omni"
        transferProgress = 0.5
        client.disconnect()
        connectedPort = nil

        Task {
            let (ok, errMsg): (Bool, String?) = await Task.detached {
                let tmp = FileManager.default.temporaryDirectory.appendingPathComponent("omni_empty_ota.bin")
                try? Data(repeating: 0xFF, count: 8192).write(to: tmp)

                let proc = Process()
                proc.executableURL = URL(fileURLWithPath: "/usr/bin/env")
                var env = ProcessInfo.processInfo.environment
                let cargoBin = FileManager.default.homeDirectoryForCurrentUser
                    .appendingPathComponent(".cargo/bin").path
                env["PATH"] = "\(cargoBin):/opt/homebrew/bin:/usr/local/bin:" + (env["PATH"] ?? "")
                proc.environment = env
                proc.arguments = ["espflash", "write-bin", "--port", port, "0xF000", tmp.path]
                let pipe = Pipe()
                proc.standardOutput = pipe
                proc.standardError = pipe

                do {
                    try proc.run()
                    proc.waitUntilExit()
                    try? FileManager.default.removeItem(at: tmp)
                    if proc.terminationStatus == 0 {
                        return (true, nil)
                    } else {
                        let msg = String(data: pipe.fileHandleForReading.readDataToEndOfFile(), encoding: .utf8) ?? "espflash failed"
                        return (false, msg)
                    }
                } catch {
                    try? FileManager.default.removeItem(at: tmp)
                    return (false, error.localizedDescription)
                }
            }.value

            if ok {
                try? await Task.sleep(nanoseconds: 1_200_000_000)
            }
            isBusy = false
            transferLabel = ""
            transferProgress = 0
            if ok {
                statusMessage = "Booted back to Omni OS"
                errorMessage = nil
                scanAndConnect()
            } else {
                errorMessage = errMsg ?? "espflash failed"
            }
        }
    }

    public func refreshPorts() {
        availablePorts = OmniUsbClient.discoverPorts()
    }

    /// 1-click or custom-layout flash/restore of Omni OS (custom ONCE/DONE rollback bootloader +
    /// dynamically generated partition table + Omni OS factory image) onto the selected ESP32-S3 port.
    public func installOmniFirmware(
        port explicitPort: String? = nil,
        flashSizeMB: Int = 32,
        slotSizesMB: [Int] = [14, 6, 5, 5],
        resetMeta: Bool = true
    ) {
        let ports = OmniUsbClient.discoverPorts()
        availablePorts = ports
        guard let port = explicitPort ?? connectedPort ?? ports.first else {
            errorMessage = "No ESP32-S3 USB port detected (/dev/cu.usbmodem*)"
            return
        }

        let candidates: [URL] = [
            Bundle.main.resourceURL?.appendingPathComponent("firmware/omni_os_merged_esp32s3.bin"),
            URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
                .appendingPathComponent("firmware/prebuilt/omni_os_merged_esp32s3.bin"),
            URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
                .appendingPathComponent("../firmware/prebuilt/omni_os_merged_esp32s3.bin"),
        ].compactMap { $0 }

        guard let imgURL = candidates.first(where: { FileManager.default.fileExists(atPath: $0.path) }) else {
            errorMessage = "Bundled omni_os_merged_esp32s3.bin not found"
            return
        }

        let patchedData: Data
        do {
            let baseData = try Data(contentsOf: imgURL)
            patchedData = try PartitionTableBuilder.patchMergedImage(
                baseData,
                slotSizesMB: slotSizesMB,
                flashSizeMB: flashSizeMB
            )
        } catch {
            errorMessage = error.localizedDescription
            return
        }

        let layoutSummary = slotSizesMB.map { "\($0)M" }.joined(separator: "/")
        isBusy = true
        transferLabel = "Flashing Omni OS (\(layoutSummary)) -> \(port)"
        transferProgress = 0.20
        errorMessage = nil
        client.disconnect()
        connectedPort = nil

        Task {
            let tmpImg = FileManager.default.temporaryDirectory
                .appendingPathComponent("omni_custom_\(UUID().uuidString).bin")
            try? patchedData.write(to: tmpImg)

            let (ok1, out1) = await Task.detached {
                Self.runEspflash(["write-bin", "--port", port, "0x0", tmpImg.path])
            }.value
            try? FileManager.default.removeItem(at: tmpImg)
            transferProgress = 0.75

            var ok2 = false
            var out2 = ""
            if ok1 {
                (ok2, out2) = await Task.detached {
                    let tmp = FileManager.default.temporaryDirectory.appendingPathComponent("omni_empty_ota.bin")
                    try? Data(repeating: 0xFF, count: 8192).write(to: tmp)
                    let res = Self.runEspflash(["write-bin", "--port", port, "0xF000", tmp.path])
                    try? FileManager.default.removeItem(at: tmp)
                    return res
                }.value
            }
            transferProgress = 0.88

            var ok3 = true
            var out3 = ""
            if ok1 && ok2 && resetMeta {
                (ok3, out3) = await Task.detached {
                    let tmp = FileManager.default.temporaryDirectory.appendingPathComponent("omni_empty_meta.bin")
                    try? Data(repeating: 0xFF, count: 4096).write(to: tmp)
                    let res = Self.runEspflash(["write-bin", "--port", port, "0x12000", tmp.path])
                    try? FileManager.default.removeItem(at: tmp)
                    return res
                }.value
            }

            try? await Task.sleep(nanoseconds: 1_500_000_000)
            isBusy = false
            transferLabel = ""
            transferProgress = 0
            if ok1 && ok2 && ok3 {
                statusMessage = "Omni OS flashed (\(layoutSummary))"
                errorMessage = nil
                scanAndConnect()
            } else {
                errorMessage = !ok1 ? out1 : (!ok2 ? out2 : out3)
            }
        }
    }

    nonisolated private static func runEspflash(_ args: [String]) -> (Bool, String) {
        var env = ProcessInfo.processInfo.environment
        let cargoBin = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent(".cargo/bin").path
        env["PATH"] = "\(cargoBin):/opt/homebrew/bin:/usr/local/bin:" + (env["PATH"] ?? "")

        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: "/usr/bin/env")
        proc.environment = env
        proc.arguments = ["espflash"] + args
        let pipe = Pipe()
        proc.standardOutput = pipe
        proc.standardError = pipe
        do {
            try proc.run()
            proc.waitUntilExit()
            let out = String(data: pipe.fileHandleForReading.readDataToEndOfFile(), encoding: .utf8) ?? ""
            return (proc.terminationStatus == 0, out)
        } catch {
            return (false, error.localizedDescription)
        }
    }

    // === GitHub Releases Tracker (Folio-style 1-click firmware updates) ===

    public func addGitHubRepo(_ rawInput: String) {
        guard let slug = GitHubTracker.normalizeSlug(rawInput) else { return }
        if trackedRepos.contains(where: { $0.id == slug.lowercased() }) { return }
        let repoName = slug.split(separator: "/").last.map(String.init) ?? "APP"
        let fatName = OmniFrameCodec.sanitizeFat83(name: repoName, forcedExt: "BIN")
        let item = TrackedGitHubApp(
            repoSlug: slug,
            targetFatName: fatName,
            installedTag: nil,
            latestTag: nil,
            latestBinURL: nil,
            latestBinSize: nil,
            latestReleaseURL: nil,
            lastChecked: nil
        )
        trackedRepos.append(item)
        GitHubTracker.saveTracked(trackedRepos)
        Task { await checkGitHubUpdates() }
    }

    public func removeGitHubRepo(id: String) {
        trackedRepos.removeAll { $0.id == id }
        GitHubTracker.saveTracked(trackedRepos)
    }

    public func checkGitHubUpdates() async {
        for idx in trackedRepos.indices {
            let slug = trackedRepos[idx].repoSlug
            if let rel = try? await GitHubTracker.fetchLatestRelease(slug: slug) {
                trackedRepos[idx].latestTag = rel.tag
                trackedRepos[idx].latestReleaseURL = rel.htmlURL
                trackedRepos[idx].latestBinURL = rel.binURL
                trackedRepos[idx].latestBinSize = rel.binSize
                trackedRepos[idx].lastChecked = Date()
            }
        }
        GitHubTracker.saveTracked(trackedRepos)
    }

    public func installLatestFromGitHub(_ repo: TrackedGitHubApp) {
        guard connectedPort != nil, !isBusy, let binURL = repo.latestBinURL else { return }
        isBusy = true
        transferLabel = "\(repo.targetFatName) (\(repo.latestTag ?? ""))"
        transferProgress = 0.05
        errorMessage = nil
        let clientRef = client

        Task {
            do {
                let data = try await GitHubTracker.downloadBinary(from: binURL)
                transferProgress = 0.25
                let onProg: @Sendable (Double) -> Void = { [weak self = self] pct in
                    Task { @MainActor in self?.transferProgress = 0.25 + pct * 0.75 }
                }
                try await Task.detached {
                    try clientRef.uploadFile(dir: .apps, fatName: repo.targetFatName, data: data, onProgress: onProg)
                }.value
                if let idx = trackedRepos.firstIndex(where: { $0.id == repo.id }) {
                    trackedRepos[idx].installedTag = repo.latestTag
                    GitHubTracker.saveTracked(trackedRepos)
                }
                isBusy = false
                transferLabel = ""
                transferProgress = 0
                statusMessage = "Updated \(repo.targetFatName)"
                refreshAll()
            } catch {
                isBusy = false
                transferLabel = ""
                transferProgress = 0
                errorMessage = error.localizedDescription
            }
        }
    }
}
