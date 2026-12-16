import AppKit
import OmniStudioCore
import SwiftUI

@main
struct OmniStudioMainApp: App {
    @StateObject private var vm = OmniViewModel()
    @StateObject private var loc = Localizer()

    init() {
        let args = CommandLine.arguments
        if let idx = args.firstIndex(of: "--capture-screenshots"), idx + 1 < args.count {
            let outDir = args[idx + 1]
            MainActor.assumeIsolated {
                ScreenshotCapturer.captureAll(to: outDir)
            }
            exit(0)
        }
    }

    var body: some Scene {
        WindowGroup(loc.t("studio_name")) {
            OmniStudioView(vm: vm, loc: loc)
        }
        .windowResizability(.contentMinSize)
    }
}

@MainActor
enum ScreenshotCapturer {
    static func captureAll(to dir: String) {
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        app.appearance = NSAppearance(named: .darkAqua)

        let vm = OmniViewModel()
        let loc = Localizer(language: .en)
        let dec = JSONDecoder()

        let telemJSON = """
        {"version":"0.1.5","batt_present":true,"batt_pct":98,"batt_mv":4120,"charging":true,"cpu_mhz":80,"sd_mb":30528,"apps":3,"notes":3,"lang":"en","face":0,"brightness":184,"volume":65,"silent":false,"slots":[{"slot":0,"occupied":true,"name":"BROOKESIA.BIN","size":9842688,"crc":"7C31A92F","cap_mb":14},{"slot":1,"occupied":true,"name":"WATCH.BIN","size":871184,"crc":"289DFBDF","cap_mb":6},{"slot":2,"occupied":true,"name":"ORBIS.BIN","size":542208,"crc":"A419C20E","cap_mb":5},{"slot":3,"occupied":false,"name":"","size":0,"crc":"","cap_mb":5}]}
        """
        let appsJSON = """
        [{"idx":0,"name":"WATCH.BIN","size":871184,"slot":1,"icon":true,"dir":"APPS"},{"idx":1,"name":"ORBIS.BIN","size":542208,"slot":2,"icon":true,"dir":"APPS"},{"idx":2,"name":"BROOKESIA.BIN","size":9842688,"slot":0,"icon":true,"dir":"APPS"}]
        """
        let notesJSON = """
        [{"idx":0,"name":"WELCOME.MD","size":579,"dir":"VAULT"},{"idx":1,"name":"OMNI.MD","size":277,"dir":"VAULT"},{"idx":2,"name":"IDEAS.MD","size":167,"dir":"VAULT"}]
        """
        let sdJSON = """
        [{"name":"SUNSET.JPG","size":184320,"is_dir":false},{"name":"DESK_FRAME.PNG","size":262144,"is_dir":false},{"name":"MOUNTAIN.BMP","size":411640,"is_dir":false}]
        """
        let reposJSON = """
        [{"repoSlug":"infinition/waveshare-watch-rs","targetFatName":"WATCH.BIN","installedTag":"v0.5.0","latestTag":"v0.5.0","latestBinURL":"https://github.com/infinition/waveshare-watch-rs/releases/latest","latestBinSize":871184,"latestReleaseURL":"https://github.com/infinition/waveshare-watch-rs/releases/latest"},{"repoSlug":"robin3951/waveshare_amoled_smartwatch","targetFatName":"CHRONOS.BIN","latestTag":"v0.0.7","latestBinURL":"https://github.com/robin3951/waveshare_amoled_smartwatch/releases/latest","latestBinSize":1323008,"latestReleaseURL":"https://github.com/robin3951/waveshare_amoled_smartwatch/releases/latest"}]
        """

        vm.connectedPort = "/dev/cu.usbmodem1101"
        vm.availablePorts = ["/dev/cu.usbmodem1101"]
        vm.telemetry = try? dec.decode(OmniTelemetry.self, from: Data(telemJSON.utf8))
        vm.apps = (try? dec.decode([DeviceAppItem].self, from: Data(appsJSON.utf8))) ?? []
        vm.notes = (try? dec.decode([DeviceNoteItem].self, from: Data(notesJSON.utf8))) ?? []
        vm.selectedSdDir = .apps
        vm.sdFiles = (try? dec.decode([SdFileItem].self, from: Data(sdJSON.utf8))) ?? []
        vm.trackedRepos = (try? dec.decode([TrackedGitHubApp].self, from: Data(reposJSON.utf8))) ?? []

        renderTab(vm: vm, loc: loc, tab: .dashboard, outPath: "\(dir)/omni_studio_dashboard.png")
        renderTab(vm: vm, loc: loc, tab: .apps, outPath: "\(dir)/omni_studio_apps.png")
        renderTab(vm: vm, loc: loc, tab: .sdCard, outPath: "\(dir)/omni_studio_sd_files.png")
        renderView(
            FlashConfiguratorSheet(vm: vm, loc: loc, previewSlotsMB: [14, 6, 5]),
            size: NSSize(width: 720, height: 675),
            outPath: "\(dir)/omni_studio_flash_allocator.png"
        )
    }

    private static func renderTab(vm: OmniViewModel, loc: Localizer, tab: StudioTab, outPath: String) {
        renderView(
            OmniStudioView(vm: vm, loc: loc, initialTab: tab),
            size: NSSize(width: 960, height: 640),
            outPath: outPath
        )
    }

    private static func renderView<V: View>(_ content: V, size: NSSize, outPath: String) {
        let win = NSWindow(
            contentRect: NSRect(origin: NSPoint(x: -2000, y: -2000), size: size),
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered,
            defer: false
        )
        let dark = NSAppearance(named: .darkAqua)
        win.appearance = dark
        win.backgroundColor = NSColor(red: 0.10, green: 0.11, blue: 0.14, alpha: 1.0)
        win.title = "Omni Studio"
        let root = content
            .frame(width: size.width, height: size.height)
            .background(Color(red: 0.10, green: 0.11, blue: 0.14))
            .preferredColorScheme(.dark)
        let host = NSHostingView(rootView: root)
        host.appearance = dark
        host.frame = NSRect(origin: .zero, size: size)
        win.contentView = host
        win.orderBack(nil)
        win.layoutIfNeeded()
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.45))
        host.layoutSubtreeIfNeeded()

        guard let rep = host.bitmapImageRepForCachingDisplay(in: host.bounds) else { return }
        dark?.performAsCurrentDrawingAppearance {
            NSColor(red: 0.10, green: 0.11, blue: 0.14, alpha: 1.0).setFill()
            host.cacheDisplay(in: host.bounds, to: rep)
        }
        guard let png = rep.representation(using: .png, properties: [:]) else { return }
        try? png.write(to: URL(fileURLWithPath: outPath))
        win.orderOut(nil)
    }
}
