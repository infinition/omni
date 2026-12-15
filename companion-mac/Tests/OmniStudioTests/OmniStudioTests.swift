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
