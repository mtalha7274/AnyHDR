import AppKit
import QuartzCore
import Metal

/// Borderless, click-through, always-on-top window that shows the converted
/// frames. Excluded from screen capture. Non-opaque on purpose: an opaque
/// window covering the browser could make macOS report it as occluded, and
/// browsers throttle or pause occluded windows.
final class OverlayWindow: NSWindow {
    let metalLayer = CAMetalLayer()

    init(device: MTLDevice) {
        super.init(contentRect: NSRect(x: 0, y: 0, width: 10, height: 10),
                   styleMask: .borderless, backing: .buffered, defer: false)
        isReleasedWhenClosed = false
        isOpaque = false
        backgroundColor = .clear
        hasShadow = false
        ignoresMouseEvents = true
        level = .floating
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
        sharingType = .none
        metalLayer.device = device
        metalLayer.pixelFormat = .bgra8Unorm
        metalLayer.colorspace = CGColorSpace(name: CGColorSpace.sRGB)
        metalLayer.framebufferOnly = true
        metalLayer.isOpaque = false
        metalLayer.contentsGravity = .resize
        metalLayer.maximumDrawableCount = 3
        metalLayer.displaySyncEnabled = true
        let view = NSView(frame: .zero)
        view.layer = metalLayer
        view.wantsLayer = true
        contentView = view
    }

    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { false }
}
