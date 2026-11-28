import Foundation
import ScreenCaptureKit
import CoreMedia
import CoreVideo

/// ScreenCaptureKit capture of a single window (no injection). Frames arrive
/// on `queue`; only complete frames are forwarded.
final class Capture: NSObject, SCStreamOutput, SCStreamDelegate {
    let window: SCWindow
    let queue = DispatchQueue(label: "anyhdr.capture", qos: .userInteractive)
    private var stream: SCStream?
    private var size: (Int, Int) = (0, 0)
    var onFrame: ((CVPixelBuffer, CMTime) -> Void)?
    var onStop: ((Error?) -> Void)?

    init(window: SCWindow) {
        self.window = window
    }

    private func configuration(width: Int, height: Int) -> SCStreamConfiguration {
        let cfg = SCStreamConfiguration()
        cfg.width = max(width, 2)
        cfg.height = max(height, 2)
        cfg.pixelFormat = kCVPixelFormatType_32BGRA
        cfg.colorSpaceName = CGColorSpace.sRGB
        cfg.showsCursor = false
        cfg.minimumFrameInterval = CMTime(value: 1, timescale: 120)
        cfg.queueDepth = 4
        return cfg
    }

    func start(width: Int, height: Int) async throws {
        let filter = SCContentFilter(desktopIndependentWindow: window)
        let s = SCStream(filter: filter, configuration: configuration(width: width, height: height), delegate: self)
        try s.addStreamOutput(self, type: .screen, sampleHandlerQueue: queue)
        try await s.startCapture()
        stream = s
        size = (width, height)
    }

    /// Called when the window is resized (pixel size).
    func resize(width: Int, height: Int) async {
        guard let s = stream, (width, height) != size, width > 1, height > 1 else { return }
        size = (width, height)
        try? await s.updateConfiguration(configuration(width: width, height: height))
    }

    func stop() async {
        if let s = stream {
            stream = nil
            try? await s.stopCapture()
        }
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer sb: CMSampleBuffer, of type: SCStreamOutputType) {
        guard type == .screen, sb.isValid,
              let attachments = CMSampleBufferGetSampleAttachmentsArray(sb, createIfNecessary: false) as? [[SCStreamFrameInfo: Any]],
              let info = attachments.first,
              let raw = info[.status] as? Int,
              let status = SCFrameStatus(rawValue: raw),
              status == .complete,
              let pb = sb.imageBuffer
        else { return }
        onFrame?(pb, sb.presentationTimeStamp)
    }

    func stream(_ stream: SCStream, didStopWithError error: Error) {
        onStop?(error)
    }
}

/// System processes whose windows are never a game.
private let systemBundles: Set<String> = [
    "com.apple.dock", "com.apple.WindowManager", "com.apple.controlcenter",
    "com.apple.notificationcenterui", "com.apple.Spotlight", "com.apple.systemuiserver",
    "com.apple.loginwindow", "com.apple.screencaptureui",
]

/// Windows that can be converted: app windows (browsers, native games) of
/// other apps. Besides normal windows (layer 0) this includes full-screen
/// windows some native games draw above the normal layer.
func listWindows() async throws -> [SCWindow] {
    let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
    let me = ProcessInfo.processInfo.processIdentifier
    let displays = content.displays.map { $0.frame }
    return content.windows.filter { w in
        guard let app = w.owningApplication, app.processID != me,
              !systemBundles.contains(app.bundleIdentifier),
              w.frame.width >= 160, w.frame.height >= 120 else { return false }
        if w.windowLayer == 0 { return true }
        // Higher layer: only accept windows that cover a whole display (full-screen games).
        return w.windowLayer > 0 && displays.contains { d in
            abs(d.width - w.frame.width) < 2 && abs(d.height - w.frame.height) < 2
        }
    }
    .sorted { ($0.owningApplication?.applicationName ?? "") < ($1.owningApplication?.applicationName ?? "") }
}

func windowLabel(_ w: SCWindow) -> String {
    let app = w.owningApplication?.applicationName ?? "?"
    let title = w.title ?? ""
    return title.isEmpty ? app : "\(app) — \(title)"
}
