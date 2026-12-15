import AppKit
import OmniStudioCore
import SwiftUI

@main
struct OmniStudioMainApp: App {
    @StateObject private var vm = OmniViewModel()
    @StateObject private var loc = Localizer()

    var body: some Scene {
        WindowGroup(loc.t("studio_name")) {
            OmniStudioView(vm: vm, loc: loc)
        }
        .windowResizability(.contentMinSize)
    }
}
