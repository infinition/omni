import AppKit
import OmniStudioCore
import SwiftUI
import UniformTypeIdentifiers

enum StudioTab: String, CaseIterable, Identifiable {
    case dashboard
    case apps
    case slots
    case vault
    case sdCard

    var id: String { rawValue }

    var icon: String {
        switch self {
        case .dashboard: return "gauge.with.dots.needle.33percent"
        case .apps: return "square.grid.2x2"
        case .slots: return "memorychip"
        case .vault: return "doc.text"
        case .sdCard: return "sdcard"
        }
    }

    var titleKey: String {
        switch self {
        case .dashboard: return "studio_tab_dashboard"
        case .apps: return "studio_tab_apps"
        case .slots: return "studio_tab_slots"
        case .vault: return "studio_tab_vault"
        case .sdCard: return "studio_tab_sd"
        }
    }
}

struct OmniStudioView: View {
    @ObservedObject var vm: OmniViewModel
    @ObservedObject var loc: Localizer
    @State private var selectedTab: StudioTab
    @State private var repoInput: String = ""
    @State private var showFlashSheet: Bool = false

    init(vm: OmniViewModel, loc: Localizer, initialTab: StudioTab = .dashboard) {
        self.vm = vm
        self.loc = loc
        _selectedTab = State(initialValue: initialTab)
    }

    var body: some View {
        NavigationSplitView {
            List(StudioTab.allCases, selection: $selectedTab) { tab in
                Label(loc.t(tab.titleKey), systemImage: tab.icon)
                    .tag(tab)
            }
            .listStyle(.sidebar)
            .navigationSplitViewColumnWidth(min: 170, ideal: 200, max: 240)
            .safeAreaInset(edge: .bottom) {
                VStack(alignment: .leading, spacing: 8) {
                    HStack(spacing: 6) {
                        Circle()
                            .fill(vm.connectedPort != nil ? Color.green : Color.orange)
                            .frame(width: 8, height: 8)
                        Text(vm.connectedPort != nil ? loc.t("studio_connected") : loc.t("studio_disconnected"))
                            .font(.caption.weight(.medium))
                    }
                    if let port = vm.connectedPort {
                        Text(port)
                            .font(.caption2)
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }
                    Picker(loc.t("studio_language"), selection: $loc.language) {
                        ForEach(AppLanguage.allCases, id: \.self) { lang in
                            Text(lang.displayName).tag(lang)
                        }
                    }
                    .labelsHidden()
                    .pickerStyle(.segmented)
                }
                .padding(12)
            }
        } detail: {
            VStack(spacing: 0) {
                if vm.isBusy {
                    HStack(spacing: 12) {
                        ProgressView(value: vm.transferProgress)
                            .progressViewStyle(.linear)
                        Text("\(vm.transferLabel) \(Int(vm.transferProgress * 100))%")
                            .font(.caption.monospacedDigit())
                            .foregroundStyle(.secondary)
                    }
                    .padding(.horizontal, 20)
                    .padding(.vertical, 8)
                    .background(.ultraThinMaterial)
                }

                if let err = vm.errorMessage {
                    HStack {
                        Image(systemName: "exclamationmark.triangle.fill")
                            .foregroundStyle(.red)
                        Text(err).font(.caption).lineLimit(2)
                        Spacer()
                        Button("OK") { vm.errorMessage = nil }.buttonStyle(.borderless)
                    }
                    .padding(.horizontal, 20)
                    .padding(.vertical, 8)
                    .background(Color.red.opacity(0.12))
                } else if !vm.statusMessage.isEmpty && !vm.isBusy {
                    HStack {
                        Image(systemName: "checkmark.circle.fill")
                            .foregroundStyle(.green)
                        Text(vm.statusMessage).font(.caption).lineLimit(1)
                        Spacer()
                        Button("OK") { vm.statusMessage = "" }.buttonStyle(.borderless)
                    }
                    .padding(.horizontal, 20)
                    .padding(.vertical, 6)
                    .background(Color.green.opacity(0.10))
                }

                Group {
                    switch selectedTab {
                    case .dashboard: dashboardView
                    case .apps: appsView
                    case .slots: slotsView
                    case .vault: vaultView
                    case .sdCard: sdFilesView
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            .toolbar {
                ToolbarItemGroup(placement: .automatic) {
                    Button {
                        vm.syncClock()
                    } label: {
                        Label(loc.t("studio_sync_time"), systemImage: "clock.arrow.circlepath")
                    }
                    .help(loc.t("studio_tip_sync_time"))
                    .disabled(vm.connectedPort == nil || vm.isBusy)

                    Button {
                        vm.returnToOmniRecovery()
                    } label: {
                        Label(loc.t("studio_return_omni"), systemImage: "house.circle")
                    }
                    .help(loc.t("studio_tip_return_omni"))
                    .disabled(vm.isBusy)

                    Button {
                        showFlashSheet = true
                    } label: {
                        Label(loc.t("studio_install_omni"), systemImage: "arrow.down.circle.fill")
                    }
                    .help(loc.t("studio_tip_install_omni"))
                    .disabled(vm.isBusy)

                    Button {
                        vm.refreshAll()
                    } label: {
                        Label(loc.t("studio_refresh"), systemImage: "arrow.clockwise")
                    }
                    .help(loc.t("studio_tip_refresh"))
                    .disabled(vm.isBusy)
                }
            }
        }
        .frame(minWidth: 720, minHeight: 500)
        .sheet(isPresented: $showFlashSheet) {
            FlashConfiguratorSheet(vm: vm, loc: loc)
        }
        .task {
            await vm.checkGitHubUpdates()
        }
    }

    private var dashboardView: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                HStack {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(loc.t("studio_name"))
                            .font(.largeTitle.bold())
                        Text(vm.connectedPort ?? loc.t("studio_disconnected"))
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                    if vm.connectedPort == nil {
                        Button(loc.t("studio_scan")) {
                            vm.scanAndConnect()
                        }
                        .buttonStyle(.borderedProminent)
                    }
                }

                let cols = [GridItem(.adaptive(minimum: 150), spacing: 14)]
                LazyVGrid(columns: cols, spacing: 14) {
                    statCard(
                        title: loc.t("studio_telemetry_battery"),
                        value: vm.telemetry.map { $0.batt_present ? "\($0.batt_pct)% (\($0.batt_mv) mV)" : "USB" } ?? "--",
                        icon: "battery.100",
                        accent: .green
                    )
                    statCard(
                        title: loc.t("studio_telemetry_cpu"),
                        value: vm.telemetry.map { "\($0.cpu_mhz) MHz" } ?? "--",
                        icon: "cpu",
                        accent: .cyan
                    )
                    statCard(
                        title: loc.t("studio_telemetry_sd"),
                        value: vm.telemetry.map { $0.sd_mb > 0 ? "\($0.sd_mb / 1024) GB" : "--" } ?? "--",
                        icon: "sdcard",
                        accent: .orange
                    )
                    statCard(
                        title: loc.t("studio_telemetry_slots"),
                        value: vm.telemetry.map { "\($0.slots.filter(\.occupied).count) / \($0.slots.count)" } ?? "--",
                        icon: "memorychip",
                        accent: .purple
                    )
                }

                if !vm.statusMessage.isEmpty {
                    Text(vm.statusMessage)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }
            .padding(24)
        }
    }

    private var appsView: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                // Drop Zone for .bin and .png icons
                VStack(spacing: 10) {
                    Image(systemName: "arrow.down.doc")
                        .font(.title)
                        .foregroundStyle(.cyan)
                    Text(loc.t("studio_drop_bin_hint"))
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                    HStack(spacing: 10) {
                        Button(loc.t("studio_upload_bin")) {
                            pickFiles(types: [UTType(filenameExtension: "bin") ?? .data], dir: .apps)
                        }
                        .buttonStyle(.borderedProminent)
                        .disabled(vm.connectedPort == nil || vm.isBusy)

                        Button(loc.t("studio_upload_icon")) {
                            pickFiles(types: [.png, .ico, .jpeg], dir: .apps)
                        }
                        .buttonStyle(.bordered)
                        .disabled(vm.connectedPort == nil || vm.isBusy)
                    }
                    Text(loc.t("studio_icon_guide"))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .multilineTextAlignment(.center)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.top, 4)
                }
                .frame(maxWidth: .infinity)
                .padding(20)
                .background(
                    RoundedRectangle(cornerRadius: 14)
                        .strokeBorder(style: StrokeStyle(lineWidth: 1.5, dash: [6]))
                        .foregroundStyle(.secondary.opacity(0.45))
                )
                .onDrop(of: [.fileURL], isTargeted: nil) { providers in
                    handleDrop(providers: providers, dir: .apps)
                }

                // Installed .bin list on microSD
                VStack(alignment: .leading, spacing: 8) {
                    Text(loc.t("studio_tab_apps"))
                        .font(.headline)
                    ForEach(vm.apps) { app in
                        HStack(spacing: 12) {
                            Image(systemName: app.icon ? "app.badge.checkmark" : "shippingbox")
                                .foregroundStyle(.cyan)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(app.name).font(.body.weight(.medium))
                                Text("\(app.size / 1024) KB  •  /\(app.dir)")
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                            }
                            Spacer()
                            if app.slot >= 0 {
                                Text("SLOT \(app.slot)")
                                    .font(.caption2.bold())
                                    .padding(.horizontal, 8)
                                    .padding(.vertical, 3)
                                    .background(Color.green.opacity(0.18), in: Capsule())
                                    .foregroundStyle(.green)
                            }
                            Button(loc.t("studio_launch")) {
                                vm.launchApp(index: app.idx)
                            }
                            .buttonStyle(.borderedProminent)
                            .controlSize(.small)
                            .help(loc.t("studio_tip_launch"))
                            .disabled(vm.isBusy)

                            Button(role: .destructive) {
                                vm.deleteFile(dir: app.dir == "APPS" ? .apps : .root, name: app.name)
                            } label: {
                                Image(systemName: "trash")
                            }
                            .buttonStyle(.borderless)
                            .help(loc.t("studio_tip_delete"))
                            .disabled(vm.isBusy)
                        }
                        .padding(12)
                        .background(.quaternary.opacity(0.35), in: RoundedRectangle(cornerRadius: 12))
                        .onDrop(of: [.fileURL], isTargeted: nil) { providers in
                            handleIconDropOnApp(providers: providers, app: app)
                        }
                    }
                }

                // GitHub Releases Tracker (Folio-style 1-click updates)
                VStack(alignment: .leading, spacing: 10) {
                    HStack {
                        Text(loc.t("studio_gh_section")).font(.headline)
                        Spacer()
                        Button(loc.t("studio_gh_check")) {
                            Task { await vm.checkGitHubUpdates() }
                        }
                        .controlSize(.small)
                        .help(loc.t("studio_tip_gh_check"))
                    }

                    HStack {
                        TextField(loc.t("studio_gh_add_placeholder"), text: $repoInput)
                            .textFieldStyle(.roundedBorder)
                        Button(loc.t("studio_gh_add")) {
                            vm.addGitHubRepo(repoInput)
                            repoInput = ""
                        }
                        .disabled(repoInput.trimmingCharacters(in: .whitespaces).isEmpty)
                    }

                    ForEach(vm.trackedRepos) { repo in
                        HStack(spacing: 12) {
                            Image(systemName: "arrow.triangle.branch")
                                .foregroundStyle(.purple)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(repo.repoSlug).font(.body.weight(.medium))
                                HStack(spacing: 8) {
                                    Text(repo.targetFatName).font(.caption.monospaced())
                                    if let latest = repo.latestTag {
                                        Text("Latest: \(latest)").font(.caption).foregroundStyle(.cyan)
                                    }
                                    if let inst = repo.installedTag {
                                        Text("Installed: \(inst)").font(.caption).foregroundStyle(.secondary)
                                    }
                                }
                            }
                            Spacer()
                            if repo.latestBinURL != nil {
                                Button(repo.installedTag == nil ? loc.t("studio_gh_install") : (repo.hasUpdate ? loc.t("studio_gh_update") : loc.t("studio_gh_up_to_date"))) {
                                    vm.installLatestFromGitHub(repo)
                                }
                                .buttonStyle(.borderedProminent)
                                .tint(repo.hasUpdate ? .blue : .gray)
                                .controlSize(.small)
                                .disabled(vm.connectedPort == nil || vm.isBusy)
                            } else {
                                Text(loc.t("studio_gh_no_bin"))
                                    .font(.caption2)
                                    .foregroundStyle(.secondary)
                            }
                            Button(role: .destructive) {
                                vm.removeGitHubRepo(id: repo.id)
                            } label: {
                                Image(systemName: "xmark.circle")
                            }
                            .buttonStyle(.borderless)
                            .help(loc.t("studio_tip_gh_remove"))
                        }
                        .padding(12)
                        .background(.quaternary.opacity(0.35), in: RoundedRectangle(cornerRadius: 12))
                    }
                }
            }
            .padding(24)
        }
    }

    private var slotsView: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                HStack {
                    Text(loc.t("studio_tab_slots")).font(.title2.bold())
                    Spacer()
                    Button {
                        showFlashSheet = true
                    } label: {
                        Label(loc.t("studio_configure_slots"), systemImage: "slider.horizontal.3")
                    }
                    .buttonStyle(.borderedProminent)
                    .disabled(vm.isBusy)

                    Button(loc.t("studio_clear_all")) {
                        vm.clearSlot(0xFF)
                    }
                    .help(loc.t("studio_tip_clear_all"))
                    .disabled(vm.connectedPort == nil || vm.isBusy)
                }

                // Factory partition card
                HStack {
                    Label("OMNI OS (FACTORY)", systemImage: "cpu.fill")
                        .font(.headline)
                        .foregroundStyle(.cyan)
                    Spacer()
                    Text("0x20000 • 1.87 MB")
                        .font(.caption.monospaced())
                        .foregroundStyle(.secondary)
                }
                .padding(14)
                .background(Color.cyan.opacity(0.12), in: RoundedRectangle(cornerRadius: 12))

                ForEach(vm.telemetry?.slots ?? []) { s in
                    let capMb = s.cap_mb ?? 4
                    let capBytes = Double(capMb * 1024 * 1024)
                    HStack(spacing: 12) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("OTA \(s.slot)")
                                .font(.caption.bold().monospaced())
                                .foregroundStyle(s.occupied ? .green : .secondary)
                            Text("\(capMb) MB")
                                .font(.caption2.monospacedDigit())
                                .foregroundStyle(.secondary)
                        }
                        .frame(width: 58, alignment: .leading)
                        VStack(alignment: .leading, spacing: 4) {
                            Text(s.occupied ? s.name : loc.t("status_empty"))
                                .font(.body.weight(.medium))
                            ProgressView(value: min(Double(s.size), capBytes), total: capBytes)
                                .tint(s.occupied ? .green : .gray)
                        }
                        if s.occupied {
                            Text("\(s.size / 1024) KB")
                                .font(.caption.monospacedDigit())
                                .foregroundStyle(.secondary)
                            Button(loc.t("studio_clear_slot")) {
                                vm.clearSlot(UInt8(s.slot))
                            }
                            .controlSize(.small)
                            .help(loc.t("studio_tip_clear_slot"))
                            .disabled(vm.isBusy)
                        }
                    }
                    .padding(12)
                    .background(.quaternary.opacity(0.35), in: RoundedRectangle(cornerRadius: 12))
                }
            }
            .padding(24)
        }
    }

    private var vaultView: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                VStack(spacing: 10) {
                    Image(systemName: "doc.richtext")
                        .font(.title)
                        .foregroundStyle(.purple)
                    Text(loc.t("studio_drop_md_hint"))
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                    HStack(spacing: 10) {
                        Button(loc.t("studio_upload_md")) {
                            pickFiles(types: [UTType(filenameExtension: "md") ?? .plainText], dir: .vault)
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(.purple)
                        .disabled(vm.connectedPort == nil || vm.isBusy)

                        Button(loc.t("studio_vault_folder")) {
                            pickFolder()
                        }
                        .buttonStyle(.bordered)
                        .disabled(vm.connectedPort == nil || vm.isBusy)
                    }
                }
                .frame(maxWidth: .infinity)
                .padding(20)
                .background(
                    RoundedRectangle(cornerRadius: 14)
                        .strokeBorder(style: StrokeStyle(lineWidth: 1.5, dash: [6]))
                        .foregroundStyle(.purple.opacity(0.45))
                )
                .onDrop(of: [.fileURL], isTargeted: nil) { providers in
                    handleDrop(providers: providers, dir: .vault)
                }

                ForEach(vm.notes) { note in
                    HStack {
                        Image(systemName: "doc.text.fill").foregroundStyle(.purple)
                        VStack(alignment: .leading) {
                            Text(note.name).font(.body.weight(.medium))
                            Text("\(max(1, note.size / 1024)) KB  •  /\(note.dir)")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                        Spacer()
                        Button(role: .destructive) {
                            vm.deleteFile(dir: note.dir == "VAULT" ? .vault : .root, name: note.name)
                        } label: {
                            Image(systemName: "trash")
                        }
                        .buttonStyle(.borderless)
                        .help(loc.t("studio_tip_delete"))
                        .disabled(vm.isBusy)
                    }
                    .padding(12)
                    .background(.quaternary.opacity(0.35), in: RoundedRectangle(cornerRadius: 12))
                }
            }
            .padding(24)
        }
    }

    private var sdFilesView: some View {
        let orderedDirs: [OmniDir] = [.mp3, .images, .videos, .scripts, .apps, .vault, .root]
        return ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                HStack(spacing: 12) {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 6) {
                            ForEach(orderedDirs) { dir in
                                let selected = vm.selectedSdDir == dir
                                Button {
                                    vm.selectSdDir(dir)
                                } label: {
                                    Label(dir.displayPath, systemImage: dir.symbolName)
                                        .font(.caption.weight(selected ? .semibold : .regular))
                                }
                                .buttonStyle(.bordered)
                                .tint(selected ? .orange : .secondary)
                                .controlSize(.small)
                            }
                        }
                    }

                    Button(loc.t("studio_sd_upload")) {
                        pickFiles(types: [.item], dir: vm.selectedSdDir, rawToTargetDir: true)
                    }
                    .buttonStyle(.borderedProminent)
                    .help(loc.t("studio_tip_sd_upload"))
                    .disabled(vm.connectedPort == nil || vm.isBusy)
                }

                VStack(spacing: 6) {
                    Image(systemName: vm.selectedSdDir.symbolName)
                        .font(.system(size: 24))
                        .foregroundStyle(.orange)
                    Text("\(loc.t("studio_sd_drop")) (\(vm.selectedSdDir.displayPath))")
                        .font(.callout.weight(.medium))
                        .foregroundStyle(.primary)
                    Text(loc.t(vm.selectedSdDir.hintKey))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .multilineTextAlignment(.center)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .frame(maxWidth: .infinity)
                .padding(18)
                .background(
                    RoundedRectangle(cornerRadius: 14)
                        .strokeBorder(style: StrokeStyle(lineWidth: 1.5, dash: [6]))
                        .foregroundStyle(.orange.opacity(0.45))
                )
                .onDrop(of: [.fileURL], isTargeted: nil) { providers in
                    handleDrop(providers: providers, dir: vm.selectedSdDir, rawToTargetDir: true)
                }

                if vm.sdFiles.isEmpty {
                    Text(loc.t("studio_sd_empty"))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                        .padding(.top, 8)
                } else {
                    ForEach(vm.sdFiles) { item in
                        HStack(spacing: 12) {
                            Image(systemName: sdItemIcon(item))
                                .foregroundStyle(sdItemColor(item))
                            VStack(alignment: .leading, spacing: 2) {
                                Text(item.name).font(.body.weight(.medium))
                                if !item.is_dir {
                                    Text(formatSize(item.size))
                                        .font(.caption)
                                        .foregroundStyle(.secondary)
                                }
                            }
                            Spacer()
                            if !item.is_dir {
                                Button(role: .destructive) {
                                    vm.deleteFile(dir: vm.selectedSdDir, name: item.name)
                                } label: {
                                    Image(systemName: "trash")
                                }
                                .buttonStyle(.borderless)
                                .help(loc.t("studio_tip_delete"))
                                .disabled(vm.isBusy)
                            }
                        }
                        .padding(12)
                        .background(.quaternary.opacity(0.35), in: RoundedRectangle(cornerRadius: 12))
                    }
                }
            }
            .padding(24)
        }
        .onAppear {
            vm.selectSdDir(vm.selectedSdDir)
        }
    }

    private func sdItemIcon(_ item: SdFileItem) -> String {
        if item.is_dir { return "folder.fill" }
        let up = item.name.uppercased()
        if up.hasSuffix(".MP3") || up.hasSuffix(".WAV") { return "music.note" }
        if up.hasSuffix(".JPG") || up.hasSuffix(".JPEG") || up.hasSuffix(".PNG") || up.hasSuffix(".BMP") || up.hasSuffix(".ICO") { return "photo.fill" }
        if up.hasSuffix(".MJPEG") || up.hasSuffix(".MJP") || up.hasSuffix(".AVI") || up.hasSuffix(".GIF") || up.hasSuffix(".MP4") { return "film.fill" }
        if up.hasSuffix(".PY") || up.hasSuffix(".LUA") || up.hasSuffix(".JS") || up.hasSuffix(".SH") || up.hasSuffix(".TXT") { return "chevron.left.forwardslash.chevron.right" }
        if up.hasSuffix(".BIN") { return "cpu" }
        if up.hasSuffix(".MD") { return "doc.text.fill" }
        return "doc.fill"
    }

    private func sdItemColor(_ item: SdFileItem) -> Color {
        if item.is_dir { return .blue }
        let up = item.name.uppercased()
        if up.hasSuffix(".MP3") || up.hasSuffix(".WAV") { return .pink }
        if up.hasSuffix(".JPG") || up.hasSuffix(".JPEG") || up.hasSuffix(".PNG") || up.hasSuffix(".BMP") || up.hasSuffix(".ICO") { return .green }
        if up.hasSuffix(".MJPEG") || up.hasSuffix(".MJP") || up.hasSuffix(".AVI") || up.hasSuffix(".GIF") || up.hasSuffix(".MP4") { return .indigo }
        if up.hasSuffix(".PY") || up.hasSuffix(".LUA") || up.hasSuffix(".JS") || up.hasSuffix(".SH") || up.hasSuffix(".TXT") { return .teal }
        if up.hasSuffix(".BIN") { return .cyan }
        if up.hasSuffix(".MD") { return .purple }
        return .orange
    }

    private func formatSize(_ bytes: Int) -> String {
        if bytes >= 1024 * 1024 {
            return String(format: "%.2f MB", Double(bytes) / 1_048_576.0)
        }
        return "\(max(1, bytes / 1024)) KB"
    }

    private func statCard(title: String, value: String, icon: String, accent: Color) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Image(systemName: icon).foregroundStyle(accent)
                Text(title).font(.caption).foregroundStyle(.secondary)
            }
            Text(value)
                .font(.title3.bold().monospacedDigit())
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(16)
        .background(.quaternary.opacity(0.35), in: RoundedRectangle(cornerRadius: 14))
    }

    private func pickFiles(types: [UTType], dir: OmniDir, rawToTargetDir: Bool = false) {
        let panel = NSOpenPanel()
        panel.allowsMultipleSelection = true
        panel.canChooseDirectories = false
        panel.allowedContentTypes = types
        if panel.runModal() == .OK {
            vm.uploadLocalFiles(panel.urls, targetDir: dir, rawToTargetDir: rawToTargetDir)
        }
    }

    private func pickFolder() {
        let panel = NSOpenPanel()
        panel.allowsMultipleSelection = false
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        if panel.runModal() == .OK, let url = panel.url {
            vm.syncObsidianFolder(url)
        }
    }

    private func handleDrop(providers: [NSItemProvider], dir: OmniDir, rawToTargetDir: Bool = false) -> Bool {
        let matching = providers.filter { $0.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier) }
        guard !matching.isEmpty else { return false }
        Task { @MainActor in
            var urls: [URL] = []
            for p in matching {
                let loaded: URL? = await withCheckedContinuation { cont in
                    p.loadItem(forTypeIdentifier: UTType.fileURL.identifier, options: nil) { item, _ in
                        if let url = item as? URL {
                            cont.resume(returning: url)
                        } else if let data = item as? Data, let url = URL(dataRepresentation: data, relativeTo: nil) {
                            cont.resume(returning: url)
                        } else {
                            cont.resume(returning: nil)
                        }
                    }
                }
                if let url = loaded {
                    urls.append(url)
                }
            }
            if !urls.isEmpty {
                vm.uploadLocalFiles(urls, targetDir: dir, rawToTargetDir: rawToTargetDir)
            }
        }
        return true
    }

    private func handleIconDropOnApp(providers: [NSItemProvider], app: DeviceAppItem) -> Bool {
        guard let p = providers.first(where: { $0.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier) }) else {
            return false
        }
        p.loadItem(forTypeIdentifier: UTType.fileURL.identifier, options: nil) { item, _ in
            let resolved = (item as? URL) ?? (item as? Data).flatMap { URL(dataRepresentation: $0, relativeTo: nil) }
            if let url = resolved {
                let ext = url.pathExtension.lowercased()
                if ["png", "ico", "jpg", "jpeg", "webp", "icns"].contains(ext) {
                    Task { @MainActor in
                        vm.uploadIconForApp(url, app: app)
                    }
                }
            }
        }
        return true
    }
}
