import AppKit
import ScreenCaptureKit

/// Everything about the app's place in the system: screen-recording
/// permission and relaunching.
enum SystemSetup {
    enum Permission: Equatable {
        case granted
        /// Not granted (or not yet visible to this process).
        case missing
        /// The OS says granted but capture still fails: needs a relaunch.
        case needsRelaunch
    }

    static let settingsURL = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")!
    static let bundleID = Bundle.main.bundleIdentifier ?? "io.github.mtalha7274.anyhdr"

    /// The ground truth is whether ScreenCaptureKit actually lets us list
    /// windows; the preflight flag can be stale until the app is reopened.
    static func checkPermission() async -> Permission {
        let preflight = CGPreflightScreenCaptureAccess()
        let works = (try? await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)) != nil
        if works { return .granted }
        return preflight ? .needsRelaunch : .missing
    }

    /// Ask macOS to show its prompt and to list AnyHDR in System Settings.
    /// Both calls are needed: on some versions only one of them registers the app.
    static func requestPermission() {
        _ = CGRequestScreenCaptureAccess()
        Task { _ = try? await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true) }
    }

    static func openPermissionSettings() {
        NSWorkspace.shared.open(settingsURL)
    }

    /// Argument a relaunched instance gets, so it waits for the old one to quit
    /// instead of treating it as a second copy.
    static let relaunchFlag = "--relaunched"

    static func relaunch(at url: URL = Bundle.main.bundleURL) {
        let cfg = NSWorkspace.OpenConfiguration()
        cfg.createsNewApplicationInstance = true
        cfg.arguments = [relaunchFlag]
        NSWorkspace.shared.openApplication(at: url, configuration: cfg) { _, _ in
            DispatchQueue.main.async { NSApp.terminate(nil) }
        }
    }

    /// Clear AnyHDR's screen-recording entry so macOS forgets a grant that
    /// belongs to an older build, then ask again.
    @discardableResult
    static func resetPermission() -> Bool {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/bin/tccutil")
        p.arguments = ["reset", "ScreenCapture", bundleID]
        do {
            try p.run()
            p.waitUntilExit()
            return p.terminationStatus == 0
        } catch {
            return false
        }
    }

    static var resetCommand: String { "tccutil reset ScreenCapture \(bundleID)" }
}
