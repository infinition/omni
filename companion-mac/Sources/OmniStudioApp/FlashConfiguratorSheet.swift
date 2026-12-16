import OmniStudioCore
import SwiftUI

struct FlashConfiguratorSheet: View {
    @ObservedObject var vm: OmniViewModel
    @ObservedObject var loc: Localizer
    @Environment(\.dismiss) private var dismiss

    @State private var selectedPort: String = ""
    @State private var flashSizeMB: Int = 32
    @State private var slotSizesMB: [Int] = [14, 6, 5, 5]
    @State private var resetMeta: Bool = true
    var previewSlotsMB: [Int]? = nil

    private let slotPalette: [Color] = [.green, .blue, .purple, .orange, .pink, .teal]

    private var unit: String {
        loc.language == .fr ? "Mo" : "MB"
    }

    private var usableMB: Int {
        PartitionTableBuilder.usableFlashMB(flashSizeMB: flashSizeMB)
    }

    private var allocatedMB: Int {
        slotSizesMB.reduce(0, +)
    }

    private var remainingMB: Int {
        max(0, usableMB - allocatedMB)
    }

    private var fillOptions: [SlotFillOption] {
        PartitionTableBuilder.fillOptions(remainingMB: remainingMB, currentSlotCount: slotSizesMB.count)
    }

    private var isValidLayout: Bool {
        !slotSizesMB.isEmpty
            && slotSizesMB.count <= PartitionTableBuilder.maxSlots
            && slotSizesMB.allSatisfy { $0 >= 1 }
            && allocatedMB <= usableMB
            && !selectedPort.isEmpty
    }

    var body: some View {
        VStack(spacing: 0) {
            // Header
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text(loc.t("studio_flash_sheet_title"))
                        .font(.title3.bold())
                    Text("\(flashSizeMB) \(unit) Flash  •  2 \(unit) Omni OS + \(allocatedMB) \(unit) Slots")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Spacer()
                Button {
                    dismiss()
                } label: {
                    Image(systemName: "xmark.circle.fill")
                        .font(.title3)
                        .foregroundStyle(.secondary)
                }
                .buttonStyle(.plain)
            }
            .padding(.horizontal, 20)
            .padding(.top, 18)
            .padding(.bottom, 12)

            Divider()

            ScrollView {
                VStack(alignment: .leading, spacing: 16) {
                    // Port & Flash size row
                    HStack(spacing: 14) {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(loc.t("studio_flash_port"))
                                .font(.caption.weight(.medium))
                                .foregroundStyle(.secondary)
                            HStack(spacing: 6) {
                                if vm.availablePorts.isEmpty {
                                    Text(loc.t("studio_flash_no_port"))
                                        .font(.caption)
                                        .foregroundStyle(.orange)
                                } else {
                                    Picker("", selection: $selectedPort) {
                                        ForEach(vm.availablePorts, id: \.self) { p in
                                            Text(p).tag(p)
                                        }
                                    }
                                    .labelsHidden()
                                }
                                Button {
                                    vm.refreshPorts()
                                    if selectedPort.isEmpty || !vm.availablePorts.contains(selectedPort) {
                                        selectedPort = vm.connectedPort ?? vm.availablePorts.first ?? ""
                                    }
                                } label: {
                                    Image(systemName: "arrow.clockwise")
                                }
                                .buttonStyle(.bordered)
                                .controlSize(.small)
                            }
                        }

                        Spacer()

                        VStack(alignment: .leading, spacing: 4) {
                            Text(loc.t("studio_flash_size"))
                                .font(.caption.weight(.medium))
                                .foregroundStyle(.secondary)
                            Picker("", selection: $flashSizeMB) {
                                Text("8 \(unit)").tag(8)
                                Text("16 \(unit)").tag(16)
                                Text("32 \(unit)").tag(32)
                            }
                            .labelsHidden()
                            .pickerStyle(.segmented)
                            .frame(width: 190)
                            .onChange(of: flashSizeMB) { _, newSize in
                                if let firstPreset = PartitionTableBuilder.presets(forFlashSizeMB: newSize).first {
                                    slotSizesMB = firstPreset.slotSizesMB
                                }
                            }
                        }
                    }

                    // Proportional Flash Map Bar
                    flashMapBar

                    // Quick Presets
                    VStack(alignment: .leading, spacing: 6) {
                        Text(loc.t("studio_flash_presets"))
                            .font(.caption.weight(.medium))
                            .foregroundStyle(.secondary)
                        ScrollView(.horizontal, showsIndicators: false) {
                            HStack(spacing: 8) {
                                ForEach(PartitionTableBuilder.presets(forFlashSizeMB: flashSizeMB)) { preset in
                                    let isSelected = slotSizesMB == preset.slotSizesMB
                                    Button(preset.titleKey.map { loc.t($0) } ?? "\(preset.fallbackLabel) \(unit)") {
                                        slotSizesMB = preset.slotSizesMB
                                    }
                                    .buttonStyle(.bordered)
                                    .tint(isSelected ? .cyan : .secondary)
                                    .controlSize(.small)
                                }
                            }
                        }
                    }

                    // Dynamic Slot Editor
                    VStack(alignment: .leading, spacing: 10) {
                        HStack {
                            Text("\(loc.t("studio_flash_slots_title")) (\(slotSizesMB.count)/\(PartitionTableBuilder.maxSlots))")
                                .font(.headline)
                            Spacer()
                            if remainingMB == 0 {
                                Label(loc.t("studio_flash_full_used"), systemImage: "checkmark.seal.fill")
                                    .font(.caption.weight(.medium))
                                    .foregroundStyle(.green)
                            } else {
                                Text("\(loc.t("studio_flash_remaining")): \(remainingMB) \(unit)")
                                    .font(.caption.bold().monospacedDigit())
                                    .foregroundStyle(.orange)
                            }
                        }

                        ForEach(Array(slotSizesMB.indices), id: \.self) { idx in
                            slotRow(index: idx)
                        }

                        // Dynamic Auto-Fill Choices for Remaining Space
                        if remainingMB > 0 {
                            VStack(alignment: .leading, spacing: 8) {
                                HStack {
                                    Text(loc.t("studio_flash_fill_title"))
                                        .font(.caption.weight(.medium))
                                        .foregroundStyle(.secondary)
                                    Spacer()
                                    if slotSizesMB.count < PartitionTableBuilder.maxSlots {
                                        Button {
                                            let defaultNew = min(remainingMB, max(1, remainingMB >= 5 ? 5 : remainingMB))
                                            slotSizesMB.append(defaultNew)
                                        } label: {
                                            Label(loc.t("studio_flash_add_slot"), systemImage: "plus.circle.fill")
                                        }
                                        .buttonStyle(.bordered)
                                        .controlSize(.small)
                                    }
                                }

                                if !fillOptions.isEmpty {
                                    ScrollView(.horizontal, showsIndicators: false) {
                                        HStack(spacing: 8) {
                                            ForEach(fillOptions) { opt in
                                                Button(opt.label(unit: unit)) {
                                                    slotSizesMB.append(contentsOf: opt.addedSizesMB)
                                                }
                                                .buttonStyle(.borderedProminent)
                                                .tint(.indigo)
                                                .controlSize(.small)
                                            }
                                            Button(loc.t("studio_flash_distribute")) {
                                                slotSizesMB = PartitionTableBuilder.distributeRemaining(
                                                    slotSizesMB: slotSizesMB,
                                                    flashSizeMB: flashSizeMB
                                                )
                                            }
                                            .buttonStyle(.bordered)
                                            .controlSize(.small)
                                        }
                                    }
                                } else {
                                    Button(loc.t("studio_flash_distribute")) {
                                        slotSizesMB = PartitionTableBuilder.distributeRemaining(
                                            slotSizesMB: slotSizesMB,
                                            flashSizeMB: flashSizeMB
                                        )
                                    }
                                    .buttonStyle(.borderedProminent)
                                    .tint(.indigo)
                                    .controlSize(.small)
                                }
                            }
                            .padding(12)
                            .background(Color.orange.opacity(0.08), in: RoundedRectangle(cornerRadius: 10))
                        }
                    }

                    Toggle(loc.t("studio_flash_reset_meta"), isOn: $resetMeta)
                        .font(.caption)
                }
                .padding(20)
            }

            Divider()

            // Footer actions
            HStack {
                Button(loc.t("studio_flash_cancel")) {
                    dismiss()
                }
                .keyboardShortcut(.cancelAction)

                Spacer()

                Button {
                    let port = selectedPort
                    let fSize = flashSizeMB
                    let slots = slotSizesMB
                    let reset = resetMeta
                    dismiss()
                    vm.installOmniFirmware(
                        port: port,
                        flashSizeMB: fSize,
                        slotSizesMB: slots,
                        resetMeta: reset
                    )
                } label: {
                    Label(
                        "\(loc.t("studio_flash_confirm")) (\(slotSizesMB.map { "\($0)\(unit)" }.joined(separator: "/")))",
                        systemImage: "arrow.down.circle.fill"
                    )
                }
                .buttonStyle(.borderedProminent)
                .disabled(!isValidLayout || vm.isBusy)
                .keyboardShortcut(.defaultAction)
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 14)
        }
        .frame(minWidth: 600, idealWidth: 660, minHeight: 540, idealHeight: 620)
        .onAppear {
            if let presetSlots = previewSlotsMB {
                selectedPort = vm.connectedPort ?? "/dev/cu.usbmodem1101"
                slotSizesMB = presetSlots
                return
            }
            vm.refreshPorts()
            selectedPort = vm.connectedPort ?? vm.availablePorts.first ?? ""
            if let existing = vm.telemetry?.slots, !existing.isEmpty {
                let caps = existing.map { max(1, $0.cap_mb ?? 4) }
                let total = caps.reduce(0, +)
                if total <= 6 {
                    flashSizeMB = 8
                } else if total <= 14 {
                    flashSizeMB = 16
                } else {
                    flashSizeMB = 32
                }
                if total <= PartitionTableBuilder.usableFlashMB(flashSizeMB: flashSizeMB) {
                    slotSizesMB = caps
                }
            }
        }
    }

    private var flashMapBar: some View {
        GeometryReader { geo in
            let totalW = max(1, geo.size.width)
            let totalMB = CGFloat(flashSizeMB)
            HStack(spacing: 2) {
                // Fixed Omni OS 2 MB partition
                barSegment(
                    label: "OS 2\(unit)",
                    color: .cyan,
                    width: max(42, totalW * (CGFloat(PartitionTableBuilder.systemReservedMB) / totalMB))
                )
                ForEach(Array(slotSizesMB.enumerated()), id: \.offset) { idx, mb in
                    let frac = CGFloat(mb) / totalMB
                    barSegment(
                        label: "S\(idx) \(mb)\(unit)",
                        color: slotPalette[idx % slotPalette.count],
                        width: max(28, totalW * frac - 2)
                    )
                }
                if remainingMB > 0 {
                    barSegment(
                        label: "+\(remainingMB)\(unit)",
                        color: .gray.opacity(0.35),
                        width: max(28, totalW * (CGFloat(remainingMB) / totalMB) - 2)
                    )
                }
            }
        }
        .frame(height: 34)
        .clipShape(RoundedRectangle(cornerRadius: 8))
    }

    private func barSegment(label: String, color: Color, width: CGFloat) -> some View {
        ZStack {
            Rectangle().fill(color.opacity(0.85))
            Text(label)
                .font(.system(size: 10, weight: .bold, design: .monospaced))
                .foregroundStyle(.white)
                .lineLimit(1)
                .minimumScaleFactor(0.6)
                .padding(.horizontal, 3)
        }
        .frame(width: width)
    }

    private func slotRow(index: Int) -> some View {
        let curMB = slotSizesMB[index]
        let maxForSlot = curMB + remainingMB
        let color = slotPalette[index % slotPalette.count]
        let offsetHex = String(
            format: "0x%X",
            PartitionTableBuilder.otaStartOffset + UInt32(slotSizesMB.prefix(index).reduce(0, +)) * PartitionTableBuilder.mbBytes
        )
        let quickChoices = [2, 4, 5, 6, 8, 10, 12, 14, 15, 16].filter { $0 <= maxForSlot && $0 != curMB }

        return VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 10) {
                Circle()
                    .fill(color)
                    .frame(width: 10, height: 10)
                VStack(alignment: .leading, spacing: 1) {
                    Text("OTA \(index)")
                        .font(.callout.bold().monospaced())
                    Text(offsetHex)
                        .font(.caption2.monospaced())
                        .foregroundStyle(.secondary)
                }
                .frame(width: 78, alignment: .leading)

                Slider(
                    value: Binding(
                        get: { Double(slotSizesMB[index]) },
                        set: { slotSizesMB[index] = max(1, min(maxForSlot, Int($0.rounded()))) }
                    ),
                    in: 1...Double(max(1, maxForSlot)),
                    step: 1
                )
                .tint(color)

                Stepper(
                    "\(curMB) \(unit)",
                    value: Binding(
                        get: { slotSizesMB[index] },
                        set: { slotSizesMB[index] = max(1, min(maxForSlot, $0)) }
                    ),
                    in: 1...max(1, maxForSlot)
                )
                .font(.callout.monospacedDigit())
                .frame(width: 104)

                Button(role: .destructive) {
                    slotSizesMB.remove(at: index)
                } label: {
                    Image(systemName: "minus.circle")
                }
                .buttonStyle(.borderless)
                .disabled(slotSizesMB.count <= 1)
            }

            if !quickChoices.isEmpty {
                HStack(spacing: 5) {
                    ForEach(quickChoices.prefix(7), id: \.self) { mb in
                        Button("\(mb)\(unit)") {
                            slotSizesMB[index] = mb
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.mini)
                    }
                }
                .padding(.leading, 88)
            }
        }
        .padding(10)
        .background(.quaternary.opacity(0.35), in: RoundedRectangle(cornerRadius: 10))
    }
}
