import AppKit
import ScreenCaptureKit
import Darwin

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

    /// Where the app really is when macOS runs it from a translocated copy.
    static func originalBundleURL() -> URL {
        guard isTranslocated else { return Bundle.main.bundleURL }
        typealias Fn = @convention(c) (CFURL, UnsafeMutablePointer<Unmanaged<CFError>?>?) -> Unmanaged<CFURL>?
        guard let handle = dlopen("/System/Library/Frameworks/Security.framework/Security", RTLD_NOW),
              let sym = dlsym(handle, "SecTranslocateCreateOriginalPathForURL") else { return Bundle.main.bundleURL }
        let f = unsafeBitCast(sym, to: Fn.self)
        return (f(Bundle.main.bundleURL as CFURL, nil)?.takeRetainedValue() as URL?) ?? Bundle.main.bundleURL
    }

    /// Move the app into /Applications (replacing an older copy) so there is
    /// only one AnyHDR, clear the quarantine flag (the user already approved
    /// it), then reopen it from there. Falls back to copying when the original
    /// can't be moved.
    static func moveToApplicationsAndRelaunch() throws {
        let fm = FileManager.default
        let dest = URL(fileURLWithPath: "/Applications/AnyHDR.app")
        let source = originalBundleURL()
        if source.standardizedFileURL != dest.standardizedFileURL {
            if fm.fileExists(atPath: dest.path) {
                try fm.removeItem(at: dest)
            }
            do {
                try fm.moveItem(at: source, to: dest)
            } catch {
                try fm.copyItem(at: Bundle.main.bundleURL, to: dest)
            }
        }
        removeQuarantine(dest)
        relaunch(at: dest)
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
