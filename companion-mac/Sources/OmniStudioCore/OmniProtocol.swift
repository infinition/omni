import CoreGraphics
import Foundation
import ImageIO

public struct SlotInfo: Codable, Identifiable, Equatable, Sendable {
    public var id: Int { slot }
    public let slot: Int
    public let occupied: Bool
    public let name: String
    public let size: Int
    public let crc: String
    public let cap_mb: Int?
}

public struct OmniTelemetry: Codable, Equatable, Sendable {
    public let version: String
    public let batt_present: Bool
    public let batt_pct: Int
    public let batt_mv: Int
    public let charging: Bool
    public let cpu_mhz: Int
    public let sd_mb: Int
    public let apps: Int
    public let notes: Int
    public let lang: String
    public let face: Int
    public let brightness: Int
    public let volume: Int
    public let silent: Bool
    public let slots: [SlotInfo]
}

public struct DeviceAppItem: Codable, Identifiable, Equatable, Sendable {
    public var id: String { "\(dir)/\(name)" }
    public let idx: Int
    public let name: String
    public let size: Int
    public let slot: Int
    public let icon: Bool
    public let dir: String
}

public struct DeviceNoteItem: Codable, Identifiable, Equatable, Sendable {
    public var id: String { "\(dir)/\(name)" }
    public let idx: Int
    public let name: String
    public let size: Int
    public let dir: String
}

public struct SdFileItem: Codable, Identifiable, Equatable, Sendable {
    public var id: String { "\(is_dir ? "D" : "F"):\(name)" }
    public let name: String
    public let size: Int
    public let is_dir: Bool
}

public enum OmniCommand: UInt8, Sendable {
    case info = 0x01
    case listApps = 0x02
    case listVault = 0x03
    case uploadStart = 0x04
    case uploadChunk = 0x05
    case uploadEnd = 0x06
    case deleteFile = 0x07
    case syncTime = 0x08
    case launchApp = 0x09
    case clearSlot = 0x0A
    case reboot = 0x0B
    case screenshot = 0x0C
    case setView = 0x0D
    case listDir = 0x0E
}

public enum OmniDir: UInt8, CaseIterable, Identifiable, Sendable {
    case apps = 0
    case vault = 1
    case root = 2
    case mp3 = 3

    public var id: UInt8 { rawValue }

    public var displayPath: String {
        switch self {
        case .apps: return "/APPS"
        case .vault: return "/VAULT"
        case .mp3: return "/MP3"
        case .root: return "/"
        }
    }
}

public enum OmniProtocolError: Error, LocalizedError {
    case portOpenFailed(String)
    case timeout
    case deviceError(String)
    case invalidResponse

    public var errorDescription: String? {
        switch self {
        case .portOpenFailed(let p): return "Cannot open \(p)"
        case .timeout: return "Device response timeout"
        case .deviceError(let s): return "Device error: \(s)"
        case .invalidResponse: return "Invalid response frame"
        }
    }
}

public enum OmniFrameCodec {
    public static let magic: [UInt8] = [0x4F, 0x4D, 0x4E, 0x49] // "OMNI"

    public static func encode(cmd: UInt8, payload: Data = Data()) -> Data {
        var out = Data(capacity: 7 + payload.count)
        out.append(contentsOf: magic)
        out.append(cmd)
        var len = UInt16(payload.count).littleEndian
        withUnsafeBytes(of: &len) { out.append(contentsOf: $0) }
        out.append(payload)
        return out
    }

    /// Convert an arbitrary filename to FAT 8.3 uppercase safe name (e.g. "My App.bin" -> "MYAPP.BIN").
    public static func sanitizeFat83(name: String, forcedExt: String? = nil) -> String {
        let url = URL(fileURLWithPath: name)
        let rawExt = (forcedExt ?? url.pathExtension).uppercased()
        let rawBase = url.deletingPathExtension().lastPathComponent.uppercased()
        let cleanBase = String(rawBase.filter { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "_") }.prefix(8))
        let cleanExt = String(rawExt.filter { $0.isASCII && ($0.isLetter || $0.isNumber) }.prefix(3))
        let finalBase = cleanBase.isEmpty ? "FILE" : cleanBase
        return cleanExt.isEmpty ? finalBase : "\(finalBase).\(cleanExt)"
    }

    /// Convert any PNG/JPEG image URL into a 48x48 big-endian RGB565 icon (4608 bytes) for Omni App Deck.
    public static func convertImageToRgb565Icon(url: URL) -> Data? {
        guard let src = CGImageSourceCreateWithURL(url as CFURL, nil),
              let cgImage = CGImageSourceCreateImageAtIndex(src, 0, nil) else {
            return nil
        }
        let dim = 48
        var rgba = [UInt8](repeating: 0, count: dim * dim * 4)
        let colorSpace = CGColorSpaceCreateDeviceRGB()
        guard let ctx = CGContext(
            data: &rgba,
            width: dim,
            height: dim,
            bitsPerComponent: 8,
            bytesPerRow: dim * 4,
            space: colorSpace,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else {
            return nil
        }
        ctx.interpolationQuality = .high
        ctx.draw(cgImage, in: CGRect(x: 0, y: 0, width: dim, height: dim))

        var out = Data(capacity: dim * dim * 2)
        for i in 0..<(dim * dim) {
            let r = UInt16(rgba[i * 4]) >> 3
            let g = UInt16(rgba[i * 4 + 1]) >> 2
            let b = UInt16(rgba[i * 4 + 2]) >> 3
            let rgb565 = (r << 11) | (g << 5) | b
            // Omni framebuffer expects big-endian RGB565 bytes
            out.append(UInt8((rgb565 >> 8) & 0xFF))
            out.append(UInt8(rgb565 & 0xFF))
        }
        return out
    }
}

public final class OmniUsbClient: @unchecked Sendable {
    private var fd: Int32 = -1
    private let lock = NSLock()
    public private(set) var portPath: String?

    public init() {}

    deinit {
        disconnect()
    }

    public static func discoverPorts() -> [String] {
        let fm = FileManager.default
        guard let items = try? fm.contentsOfDirectory(atPath: "/dev") else { return [] }
        return items
            .filter { $0.hasPrefix("cu.usbmodem") || $0.hasPrefix("cu.usbserial") }
            .sorted()
            .map { "/dev/\($0)" }
    }

    public func connect(port: String) throws {
        lock.lock()
        defer { lock.unlock() }
        closeLocked()

        let opened = open(port, O_RDWR | O_NOCTTY | O_NONBLOCK)
        guard opened >= 0 else {
            throw OmniProtocolError.portOpenFailed(port)
        }
        var tio = termios()
        if tcgetattr(opened, &tio) == 0 {
            cfmakeraw(&tio)
            cfsetspeed(&tio, speed_t(B115200))
            tio.c_cflag |= tcflag_t(CLOCAL | CREAD)
            tcsetattr(opened, TCSANOW, &tio)
        }
        fd = opened
        portPath = port
        drainLocked()
    }

    public func disconnect() {
        lock.lock()
        defer { lock.unlock() }
        closeLocked()
    }

    private func closeLocked() {
        if fd >= 0 {
            close(fd)
            fd = -1
        }
        portPath = nil
    }

    private func drainLocked() {
        guard fd >= 0 else { return }
        var tmp = [UInt8](repeating: 0, count: 512)
        while Darwin.read(fd, &tmp, tmp.count) > 0 {}
    }

    public func sendRequest(cmd: OmniCommand, payload: Data = Data(), timeoutSec: Double = 3.0) throws -> Data {
        lock.lock()
        defer { lock.unlock() }
        guard fd >= 0 else { throw OmniProtocolError.portOpenFailed("disconnected") }

        drainLocked()
        let frame = OmniFrameCodec.encode(cmd: cmd.rawValue, payload: payload)
        try writeAllLocked(frame)
        let (status, rsp) = try readFrameLocked(timeoutSec: timeoutSec)
        if status != 0x80 {
            let msg = String(data: rsp, encoding: .utf8) ?? "ERR"
            throw OmniProtocolError.deviceError(msg)
        }
        return rsp
    }

    public func fetchInfo() throws -> OmniTelemetry {
        let data = try sendRequest(cmd: .info, timeoutSec: 2.0)
        return try JSONDecoder().decode(OmniTelemetry.self, from: data)
    }

    public func listApps() throws -> [DeviceAppItem] {
        let data = try sendRequest(cmd: .listApps, timeoutSec: 2.5)
        return try JSONDecoder().decode([DeviceAppItem].self, from: data)
    }

    public func listVault() throws -> [DeviceNoteItem] {
        let data = try sendRequest(cmd: .listVault, timeoutSec: 2.5)
        return try JSONDecoder().decode([DeviceNoteItem].self, from: data)
    }

    public func listDir(_ dir: OmniDir) throws -> [SdFileItem] {
        let data = try sendRequest(cmd: .listDir, payload: Data([dir.rawValue]), timeoutSec: 3.0)
        return try JSONDecoder().decode([SdFileItem].self, from: data)
    }

    public func syncCurrentTime() throws {
        let cal = Calendar.current
        let c = cal.dateComponents([.year, .month, .day, .hour, .minute, .second], from: Date())
        let yr = UInt8(max(0, (c.year ?? 2026) - 2000))
        let payload = Data([
            yr,
            UInt8(c.month ?? 1),
            UInt8(c.day ?? 1),
            UInt8(c.hour ?? 0),
            UInt8(c.minute ?? 0),
            UInt8(c.second ?? 0)
        ])
        _ = try sendRequest(cmd: .syncTime, payload: payload)
    }

    public func uploadFile(
        dir: OmniDir,
        fatName: String,
        data: Data,
        onProgress: @Sendable (Double) -> Void
    ) throws {
        var startPayload = Data([dir.rawValue])
        startPayload.append(contentsOf: fatName.utf8)
        _ = try sendRequest(cmd: .uploadStart, payload: startPayload, timeoutSec: 8.0)

        let chunkSize = 2048
        var offset = 0
        while offset < data.count {
            let end = min(offset + chunkSize, data.count)
            let chunk = data.subdata(in: offset..<end)
            _ = try sendRequest(cmd: .uploadChunk, payload: chunk, timeoutSec: 12.0)
            offset = end
            onProgress(Double(offset) / Double(max(1, data.count)))
        }
        _ = try sendRequest(cmd: .uploadEnd, timeoutSec: 8.0)
    }

    public func deleteFile(dir: OmniDir, fatName: String) throws {
        var payload = Data([dir.rawValue])
        payload.append(contentsOf: fatName.utf8)
        _ = try sendRequest(cmd: .deleteFile, payload: payload)
    }

    public func launchApp(index: Int) throws {
        _ = try sendRequest(cmd: .launchApp, payload: Data([UInt8(index & 0xFF)]))
    }

    public func clearSlot(_ slot: UInt8) throws {
        _ = try sendRequest(cmd: .clearSlot, payload: Data([slot]))
    }

    public func reboot() throws {
        _ = try sendRequest(cmd: .reboot)
    }

    private func writeAllLocked(_ data: Data) throws {
        try data.withUnsafeBytes { raw in
            guard let base = raw.baseAddress else { return }
            var written = 0
            while written < data.count {
                let n = Darwin.write(fd, base.advanced(by: written), data.count - written)
                if n > 0 {
                    written += n
                } else if errno == EAGAIN || errno == EWOULDBLOCK {
                    usleep(1000)
                } else {
                    throw OmniProtocolError.portOpenFailed("write failed")
                }
            }
        }
    }

    private func readExactLocked(_ count: Int, deadline: Date) throws -> [UInt8] {
        var out = [UInt8](repeating: 0, count: count)
        var got = 0
        while got < count {
            let rem = deadline.timeIntervalSinceNow
            if rem <= 0 { throw OmniProtocolError.timeout }
            var pfd = pollfd(fd: fd, events: Int16(POLLIN), revents: 0)
            let ms = Int32(min(rem * 1000.0, 200.0))
            let r = Darwin.poll(&pfd, 1, max(1, ms))
            if r > 0 {
                let n = out.withUnsafeMutableBytes { buf in
                    Darwin.read(fd, buf.baseAddress!.advanced(by: got), count - got)
                }
                if n > 0 {
                    got += n
                }
            }
        }
        return out
    }

    private func readFrameLocked(timeoutSec: Double) throws -> (UInt8, Data) {
        let deadline = Date().addingTimeInterval(timeoutSec)
        var matched = 0
        while matched < 4 {
            let b = try readExactLocked(1, deadline: deadline)[0]
            if b == OmniFrameCodec.magic[matched] {
                matched += 1
            } else if b == OmniFrameCodec.magic[0] {
                matched = 1
            } else {
                matched = 0
            }
        }
        let meta = try readExactLocked(3, deadline: deadline)
        let status = meta[0]
        let len = Int(meta[1]) | (Int(meta[2]) << 8)
        if len == 0 {
            return (status, Data())
        }
        let body = try readExactLocked(len, deadline: deadline)
        return (status, Data(body))
    }
}
