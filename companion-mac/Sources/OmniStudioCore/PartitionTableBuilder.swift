import CryptoKit
import Foundation

public struct SlotFillOption: Identifiable, Equatable, Sendable {
    public let id: String
    public let addedSizesMB: [Int]

    public init(addedSizesMB: [Int]) {
        self.addedSizesMB = addedSizesMB
        self.id = addedSizesMB.map(String.init).joined(separator: "/")
    }

    /// Compact human-readable label (e.g. "+ 2x 8 MB" or "+ 6 / 5 / 5 MB")
    public func label(unit: String) -> String {
        if addedSizesMB.isEmpty { return "" }
        let allSame = addedSizesMB.allSatisfy { $0 == addedSizesMB[0] }
        if allSame {
            return "+ \(addedSizesMB.count)x \(addedSizesMB[0]) \(unit)"
        }
        return "+ \(addedSizesMB.map(String.init).joined(separator: "/")) \(unit)"
    }
}

public struct SlotLayoutPreset: Identifiable, Equatable, Sendable {
    public let id: String
    public let titleKey: String?
    public let fallbackLabel: String
    public let slotSizesMB: [Int]
}

public enum PartitionTableError: Error, LocalizedError {
    case invalidSlotCount
    case invalidSlotSize
    case exceedsFlashCapacity(usedMB: Int, maxMB: Int)
    case invalidMergedImage

    public var errorDescription: String? {
        switch self {
        case .invalidSlotCount:
            return "Slot count must be between 1 and 6"
        case .invalidSlotSize:
            return "Each slot must be at least 1 MB"
        case .exceedsFlashCapacity(let used, let max):
            return "Allocation (\(used) MB) exceeds available flash (\(max) MB)"
        case .invalidMergedImage:
            return "Merged Omni OS image is invalid or truncated"
        }
    }
}

/// Pure-Swift ESP-IDF binary partition table generator & dynamic slot allocator.
/// Matches `partitions/omni_32mb.csv` byte-for-byte (including trailing 0xEB 0xEB MD5 entry).
public enum PartitionTableBuilder {
    public static let maxSlots = 6
    public static let systemReservedMB = 2 // 0x000000..0x200000 (bootloader + pt + nvs + otadata + omni_meta + factory)
    public static let partitionTableOffset = 0x8000
    public static let partitionTableSize = 0xC00 // 3072 bytes (ESP-IDF standard)
    public static let otaStartOffset: UInt32 = 0x200000 // 2 MB
    public static let mbBytes: UInt32 = 0x100000

    public static func usableFlashMB(flashSizeMB: Int) -> Int {
        max(1, flashSizeMB - systemReservedMB)
    }

    /// Compute all clean ways to fill `remainingMB` using 1..=(maxSlots - currentSlotCount) new slots.
    public static func fillOptions(
        remainingMB: Int,
        currentSlotCount: Int,
        maxSlots: Int = PartitionTableBuilder.maxSlots
    ) -> [SlotFillOption] {
        let slotsLeft = maxSlots - currentSlotCount
        guard remainingMB > 0, slotsLeft > 0 else { return [] }
        let maxNew = min(slotsLeft, remainingMB)
        var options: [SlotFillOption] = []
        for k in 1...maxNew {
            let base = remainingMB / k
            let extra = remainingMB % k
            var split: [Int] = []
            split.reserveCapacity(k)
            for idx in 0..<k {
                split.append(base + (idx < extra ? 1 : 0))
            }
            options.append(SlotFillOption(addedSizesMB: split))
        }
        return options
    }

    /// Distribute any leftover MB across existing slots so 0 MB is wasted.
    public static func distributeRemaining(slotSizesMB: [Int], flashSizeMB: Int) -> [Int] {
        guard !slotSizesMB.isEmpty else { return slotSizesMB }
        let usable = usableFlashMB(flashSizeMB: flashSizeMB)
        let used = slotSizesMB.reduce(0, +)
        let rem = usable - used
        guard rem > 0 else { return slotSizesMB }
        var out = slotSizesMB
        for i in 0..<rem {
            out[i % out.count] += 1
        }
        return out
    }

    /// Curated presets adapted to the chosen flash chip size (32 MB, 16 MB, or 8 MB).
    public static func presets(forFlashSizeMB flashMB: Int) -> [SlotLayoutPreset] {
        switch flashMB {
        case 32:
            return [
                SlotLayoutPreset(id: "balanced", titleKey: "studio_flash_preset_balanced", fallbackLabel: "14 / 6 / 5 / 5", slotSizesMB: [14, 6, 5, 5]),
                SlotLayoutPreset(id: "six", titleKey: "studio_flash_preset_six", fallbackLabel: "5 x 6", slotSizesMB: [5, 5, 5, 5, 5, 5]),
                SlotLayoutPreset(id: "mega5", titleKey: "studio_flash_preset_mega5", fallbackLabel: "14 / 4 / 4 / 4 / 4", slotSizesMB: [14, 4, 4, 4, 4]),
                SlotLayoutPreset(id: "triple", titleKey: "studio_flash_preset_triple", fallbackLabel: "10 / 10 / 10", slotSizesMB: [10, 10, 10]),
                SlotLayoutPreset(id: "dual", titleKey: "studio_flash_preset_dual", fallbackLabel: "15 / 15", slotSizesMB: [15, 15]),
            ]
        case 16:
            return [
                SlotLayoutPreset(id: "16_3", titleKey: nil, fallbackLabel: "6 / 4 / 4", slotSizesMB: [6, 4, 4]),
                SlotLayoutPreset(id: "16_4", titleKey: nil, fallbackLabel: "4 / 4 / 3 / 3", slotSizesMB: [4, 4, 3, 3]),
                SlotLayoutPreset(id: "16_2", titleKey: nil, fallbackLabel: "7 / 7", slotSizesMB: [7, 7]),
                SlotLayoutPreset(id: "16_1", titleKey: nil, fallbackLabel: "14", slotSizesMB: [14]),
            ]
        default: // 8 MB
            return [
                SlotLayoutPreset(id: "8_2", titleKey: nil, fallbackLabel: "3 / 3", slotSizesMB: [3, 3]),
                SlotLayoutPreset(id: "8_3", titleKey: nil, fallbackLabel: "2 / 2 / 2", slotSizesMB: [2, 2, 2]),
                SlotLayoutPreset(id: "8_1", titleKey: nil, fallbackLabel: "6", slotSizesMB: [6]),
            ]
        }
    }

    /// Encode a complete 3072-byte ESP-IDF binary partition table with MD5 verification entry.
    public static func encode(slotSizesMB: [Int], flashSizeMB: Int = 32) throws -> Data {
        guard !slotSizesMB.isEmpty && slotSizesMB.count <= maxSlots else {
            throw PartitionTableError.invalidSlotCount
        }
        guard slotSizesMB.allSatisfy({ $0 >= 1 }) else {
            throw PartitionTableError.invalidSlotSize
        }
        let usable = usableFlashMB(flashSizeMB: flashSizeMB)
        let totalUsed = slotSizesMB.reduce(0, +)
        guard totalUsed <= usable else {
            throw PartitionTableError.exceedsFlashCapacity(usedMB: totalUsed, maxMB: usable)
        }

        var entries = Data()
        // Fixed Omni OS base partitions (0x9000 .. 0x200000)
        appendEntry(to: &entries, type: 0x01, subtype: 0x02, offset: 0x9000, size: 0x6000, label: "nvs")
        appendEntry(to: &entries, type: 0x01, subtype: 0x00, offset: 0xF000, size: 0x2000, label: "otadata")
        appendEntry(to: &entries, type: 0x01, subtype: 0x01, offset: 0x11000, size: 0x1000, label: "phy_init")
        appendEntry(to: &entries, type: 0x01, subtype: 0x06, offset: 0x12000, size: 0xE000, label: "omni_meta")
        appendEntry(to: &entries, type: 0x00, subtype: 0x00, offset: 0x20000, size: 0x1E0000, label: "factory")

        // Dynamic OTA app slots (ota_0 .. ota_{N-1})
        var cursor = otaStartOffset
        for (i, sizeMB) in slotSizesMB.enumerated() {
            let sizeBytes = UInt32(sizeMB) * mbBytes
            appendEntry(
                to: &entries,
                type: 0x00,
                subtype: UInt8(0x10 + i),
                offset: cursor,
                size: sizeBytes,
                label: "ota_\(i)"
            )
            cursor += sizeBytes
        }

        // Trailing ESP-IDF MD5 checksum entry (0xEB, 0xEB, 14x 0xFF, 16B MD5)
        let md5 = Insecure.MD5.hash(data: entries)
        var table = entries
        table.append(contentsOf: [0xEB, 0xEB])
        table.append(contentsOf: [UInt8](repeating: 0xFF, count: 14))
        table.append(contentsOf: md5)

        if table.count < partitionTableSize {
            table.append(contentsOf: [UInt8](repeating: 0xFF, count: partitionTableSize - table.count))
        }
        return table
    }

    /// Return a copy of `omni_os_merged_esp32s3.bin` with the custom partition table injected at 0x8000.
    public static func patchMergedImage(
        _ mergedData: Data,
        slotSizesMB: [Int],
        flashSizeMB: Int = 32
    ) throws -> Data {
        guard mergedData.count >= partitionTableOffset + partitionTableSize else {
            throw PartitionTableError.invalidMergedImage
        }
        let table = try encode(slotSizesMB: slotSizesMB, flashSizeMB: flashSizeMB)
        var patched = mergedData
        patched.replaceSubrange(partitionTableOffset..<(partitionTableOffset + partitionTableSize), with: table)
        return patched
    }

    private static func appendEntry(
        to data: inout Data,
        type: UInt8,
        subtype: UInt8,
        offset: UInt32,
        size: UInt32,
        label: String
    ) {
        var rec = [UInt8](repeating: 0, count: 32)
        rec[0] = 0xAA
        rec[1] = 0x50
        rec[2] = type
        rec[3] = subtype
        var offLE = offset.littleEndian
        var szLE = size.littleEndian
        withUnsafeBytes(of: &offLE) { ptr in
            for i in 0..<4 { rec[4 + i] = ptr[i] }
        }
        withUnsafeBytes(of: &szLE) { ptr in
            for i in 0..<4 { rec[8 + i] = ptr[i] }
        }
        let labelBytes = Array(label.utf8.prefix(15))
        for (i, b) in labelBytes.enumerated() {
            rec[12 + i] = b
        }
        data.append(contentsOf: rec)
    }
}
