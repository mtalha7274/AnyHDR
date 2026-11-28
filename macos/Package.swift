// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "AnyHDRMac",
    platforms: [.macOS(.v13)],
    targets: [
        // Metal renderer + shader parameters (testable without UI).
        .target(name: "AnyHDRCore", path: "Sources/AnyHDRCore"),
        // The app: capture, overlay, settings window, hotkeys.
        .executableTarget(name: "AnyHDRMac", dependencies: ["AnyHDRCore"], path: "Sources/AnyHDRMac"),
        .testTarget(name: "AnyHDRCoreTests", dependencies: ["AnyHDRCore"], path: "Tests/AnyHDRCoreTests"),
    ]
)
