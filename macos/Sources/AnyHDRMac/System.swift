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

    /// Silent check first: `CGPreflightScreenCaptureAccess` never shows a
    /// prompt. Only when macOS reports access do we confirm with
    /// ScreenCaptureKit (which, without access, would make macOS show its
    /// prompt again on every call).
    static func checkPermission() async -> Permission {
        guard CGPreflightScreenCaptureAccess() else { return .missing }
        let works = (try? await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)) != nil
        return works ? .granted : .needsRelaunch
    }

    private static var requestedThisLaunch = false

    /// Show the macOS prompt (and list AnyHDR in System Settings) at most once
    /// per launch. `force` is for the explicit "Fix it automatically" button.
    static func requestPermission(force: Bool = false) {
        guard force || !requestedThisLaunch else { return }
        requestedThisLaunch = true
        _ = CGRequestScreenCaptureAccess()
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
