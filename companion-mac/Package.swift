// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "OmniStudio",
    platforms: [
        .macOS(.v14)
    ],
    products: [
        .library(name: "OmniStudioCore", targets: ["OmniStudioCore"]),
        .executable(name: "OmniStudio", targets: ["OmniStudio"])
    ],
    targets: [
        .target(
            name: "OmniStudioCore",
            path: "Sources/OmniStudioCore",
            linkerSettings: [
                .linkedFramework("AppKit"),
                .linkedFramework("SwiftUI"),
                .linkedFramework("CoreGraphics")
            ]
        ),
        .executableTarget(
            name: "OmniStudio",
            dependencies: ["OmniStudioCore"],
            path: "Sources/OmniStudioApp"
        ),
        .testTarget(
            name: "OmniStudioTests",
            dependencies: ["OmniStudioCore"],
            path: "Tests/OmniStudioTests"
        )
    ]
)
