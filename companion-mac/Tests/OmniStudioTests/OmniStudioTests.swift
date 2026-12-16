import CoreGraphics
import Foundation
import Testing
@testable import OmniStudioCore

@Test func i18nParityEnFr() {
    let en = Localizer.loadDictionary(lang: .en)
    let fr = Localizer.loadDictionary(lang: .fr)
    #expect(!en.isEmpty)
    #expect(Set(en.keys) == Set(fr.keys))
}

@Test func frameEncodingRoundTrip() {
    let payload = Data([0x01, 0x02, 0x03])
    let frame = OmniFrameCodec.encode(cmd: OmniCommand.info.rawValue, payload: payload)
    #expect(frame.count == 10)
    #expect(Array(frame[0..<4]) == OmniFrameCodec.magic)
    #expect(frame[4] == 0x01)
    #expect(frame[5] == 3)
    #expect(frame[6] == 0)
    #expect(Array(frame[7..<10]) == [0x01, 0x02, 0x03])
}

@Test func fat83Sanitizer() {
    #expect(OmniFrameCodec.sanitizeFat83(name: "waveshare-watch-rs.bin") == "WAVESHAR.BIN")
    #expect(OmniFrameCodec.sanitizeFat83(name: "My Icon.png", forcedExt: "ICO") == "MYICON.ICO")
}

@Test func githubSlugNormalization() {
    #expect(GitHubTracker.normalizeSlug("https://github.com/infinition/waveshare-watch-rs") == "infinition/waveshare-watch-rs")
    #expect(GitHubTracker.normalizeSlug("infinition/omni.git") == "infinition/omni")
    #expect(GitHubTracker.normalizeSlug("invalid") == nil)
}

@Test func iconTrimAndAlphaEncoding() throws {
    // 100x100 transparent image with a 40x20 opaque red rectangle centered inside (huge empty margins)
    let w = 100
    let h = 100
    var buf = [UInt8](repeating: 0, count: w * h * 4)
    for y in 40..<60 {
        for x in 30..<70 {
            let off = (y * w + x) * 4
            buf[off] = 255
            buf[off + 1] = 0
            buf[off + 2] = 0
            buf[off + 3] = 255
        }
    }
    let cs = CGColorSpaceCreateDeviceRGB()
    let ctx = try #require(CGContext(
        data: &buf,
        width: w,
        height: h,
        bitsPerComponent: 8,
        bytesPerRow: w * 4,
        space: cs,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
    ))
    let img = try #require(ctx.makeImage())
    let encoded = try #require(OmniFrameCodec.convertCGImageToOmniIcon(img))

    #expect(encoded.count == OmniFrameCodec.iconAlphaBytes)
    #expect(Array(encoded.prefix(4)) == OmniFrameCodec.iconAlphaMagic)

    let alphaOffset = 4 + OmniFrameCodec.iconLegacyBytes
    // Center pixel (24, 24) must be opaque red
    let centerIdx = 24 * 48 + 24
    #expect(encoded[alphaOffset + centerIdx] == 255)
    let centerRgb = (UInt16(encoded[4 + centerIdx * 2]) << 8) | UInt16(encoded[4 + centerIdx * 2 + 1])
    #expect((centerRgb >> 11) >= 28)

    // Left edge at vertical center (x=1, y=24) must be opaque because 40x20 was trimmed to full 48px width
    let leftMidIdx = 24 * 48 + 1
    #expect(encoded[alphaOffset + leftMidIdx] == 255)

    // Top row (x=24, y=2) must remain transparent because aspect ratio (2:1) is preserved inside 48x48
    let topMidIdx = 2 * 48 + 24
    #expect(encoded[alphaOffset + topMidIdx] == 0)
}
