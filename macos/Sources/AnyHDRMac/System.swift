import AppKit
import ScreenCaptureKit

/// Everything about the app's place in the system: screen-recording
/// permission, App Translocation (running from Downloads), relaunching.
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

    /// Quarantined apps launched from Downloads run from a random read-only
    /// path; macOS doesn't keep their permissions.
    static var isTranslocated: Bool {
        Bundle.main.bundlePath.contains("/AppTranslocation/")
    }

    /// Not in an Applications folder (or translocated).
    static var needsMoveToApplications: Bool {
        let p = Bundle.main.bundlePath
        if isTranslocated { return true }
        // Running unbundled (swift run / tests): never ask.
        if !p.hasSuffix(".app") { return false }
        return !(p.hasPrefix("/Applications/") || p.contains("/Applications/"))
    }

    static func relaunch(at url: URL = Bundle.main.bundleURL) {
        let cfg = NSWorkspace.OpenConfiguration()
        cfg.createsNewApplicationInstance = true
        NSWorkspace.shared.openApplication(at: url, configuration: cfg) { _, _ in
            DispatchQueue.main.async { NSApp.terminate(nil) }
        }
    }

    /// Copy the app to /Applications (replacing an older copy), drop the
    /// quarantine flag on the copy (the user already approved the app), reopen it.
    static func moveToApplicationsAndRelaunch() throws {
        let fm = FileManager.default
        let dest = URL(fileURLWithPath: "/Applications/AnyHDR.app")
        if fm.fileExists(atPath: dest.path) {
            try fm.removeItem(at: dest)
        }
        try fm.copyItem(at: Bundle.main.bundleURL, to: dest)
        removeQuarantine(dest)
        relaunch(at: dest)
    }

    private static func removeQuarantine(_ url: URL) {
        let fm = FileManager.default
        var paths = [url.path]
        if let e = fm.enumerator(atPath: url.path) {
            while let sub = e.nextObject() as? String {
                paths.append(url.appendingPathComponent(sub).path)
            }
        }
        for p in paths {
            removexattr(p, "com.apple.quarantine", XATTR_NOFOLLOW)
        }
    }

    static var resetCommand: String { "tccutil reset ScreenCapture \(bundleID)" }
}
