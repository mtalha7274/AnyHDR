import AppKit
import Metal
import CoreVideo
import CoreMedia
import ScreenCaptureKit
import AnyHDRCore

/// Orchestrates one conversion: capture → Metal → overlay, plus window tracking.
/// Rendering runs on the capture queue; window management on the main thread.
final class Controller {
    let device: MTLDevice
    private let renderer: Renderer
    private let commandQueue: MTLCommandQueue
    private var textureCache: CVMetalTextureCache?
    let overlay: OverlayWindow
    private(set) var target: SCWindow?
    private var capture: Capture?
    private var tracker: Timer?
    private var pixelSize: (Int, Int) = (0, 0)
    var onStatusChange: (() -> Void)?

    // State shared between the main thread and the render queue.
    private let lock = NSLock()
    private var _settings = MacSettings.load()
    private var _enabled = true
    private var _visible = false
    private var _stats = Stats()

    // Render-queue-only state.
    private struct Source {
        let pixelBuffer: CVPixelBuffer
        let cvTexture: CVMetalTexture
        let texture: MTLTexture
        let pts: CMTime
    }
    private var current: Source?
    private var unpresented = false

    struct Stats {
        var gpuMs = 0.0
        var latencyMs = 0.0
        var fps = 0.0
        var presented = 0
        var dropped = 0
        var windowStart = CFAbsoluteTimeGetCurrent()
        var windowFrames = 0
    }

    init() throws {
        guard let device = MTLCreateSystemDefaultDevice() else { throw RendererError.noDevice }
        self.device = device
        renderer = try Renderer(device: device)
        guard let q = device.makeCommandQueue() else { throw RendererError.noDevice }
        commandQueue = q
        CVMetalTextureCacheCreate(kCFAllocatorDefault, nil, device, nil, &textureCache)
        overlay = OverlayWindow(device: device)
    }

    private func locked<T>(_ f: () -> T) -> T {
        lock.lock()
        defer { lock.unlock() }
        return f()
    }

    var settings: MacSettings {
        get { locked { _settings } }
        set {
            locked { _settings = newValue }
            newValue.save()
            rerender()
        }
    }

    var enabled: Bool {
        get { locked { _enabled } }
        set {
            locked { _enabled = newValue }
            track()
            onStatusChange?()
        }
    }

    var stats: Stats { locked { _stats } }

    private func rerender() {
        capture?.queue.async { [weak self] in self?.render(nil) }
    }

    // MARK: start / stop

    func start(window: SCWindow) async throws {
        await stop()
        let scale = backingScale(for: nsRect(fromCG: window.frame))
        let w = Int(window.frame.width * scale), h = Int(window.frame.height * scale)
        let cap = Capture(window: window)
        cap.onFrame = { [weak self] pb, pts in self?.render((pb, pts)) }
        cap.onStop = { [weak self] _ in
            DispatchQueue.main.async {
                Task { await self?.stop() }
            }
        }
        try await cap.start(width: w, height: h)
        await MainActor.run {
            self.capture = cap
            self.target = window
            self.pixelSize = (w, h)
            self.locked { self._stats = Stats() }
            self.tracker = Timer.scheduledTimer(withTimeInterval: 1.0 / 60.0, repeats: true) { [weak self] _ in self?.track() }
            self.track()
            self.onStatusChange?()
        }
    }

    func stop() async {
        let cap = capture
        await MainActor.run {
            tracker?.invalidate()
            tracker = nil
            capture = nil
            target = nil
            setVisible(false)
            onStatusChange?()
        }
        await cap?.stop()
        cap?.queue.async { [weak self] in self?.current = nil }
    }

    // MARK: window tracking (main thread)

    private func nsRect(fromCG r: CGRect) -> NSRect {
        let primaryHeight = NSScreen.screens.first?.frame.height ?? 0
        return NSRect(x: r.minX, y: primaryHeight - r.maxY, width: r.width, height: r.height)
    }

    private func backingScale(for r: NSRect) -> CGFloat {
        let best = NSScreen.screens.max { a, b in
            a.frame.intersection(r).width * a.frame.intersection(r).height <
                b.frame.intersection(r).width * b.frame.intersection(r).height
        }
        return (best ?? NSScreen.main)?.backingScaleFactor ?? 2
    }

    private func setVisible(_ on: Bool) {
        let was = locked { _visible }
        guard on != was else { return }
        locked { _visible = on }
        if on {
            overlay.orderFrontRegardless()
            rerender()
        } else {
            overlay.orderOut(nil)
        }
    }

    private func track() {
        guard let w = target else { return }
        guard let list = CGWindowListCopyWindowInfo([.optionIncludingWindow], w.windowID) as? [[String: Any]],
              let info = list.first,
              let boundsDict = info[kCGWindowBounds as String] as? NSDictionary,
              let cg = CGRect(dictionaryRepresentation: boundsDict as CFDictionary)
        else {
            Task { await stop() }
            return
        }
        let onscreen = (info[kCGWindowIsOnscreen as String] as? Bool) ?? false
        // Stay just above the game, even if it draws above the normal window layer.
        let layer = (info[kCGWindowLayer as String] as? Int) ?? 0
        let wanted = NSWindow.Level(rawValue: max(NSWindow.Level.floating.rawValue, layer + 1))
        if overlay.level != wanted { overlay.level = wanted }
        let rect = nsRect(fromCG: cg)
        if overlay.frame != rect {
            overlay.setFrame(rect, display: false)
        }
        let scale = backingScale(for: rect)
        overlay.metalLayer.contentsScale = scale
        let px = (Int(cg.width * scale), Int(cg.height * scale))
        if px != pixelSize {
            pixelSize = px
            let cap = capture
            Task { await cap?.resize(width: px.0, height: px.1) }
        }
        let front = NSWorkspace.shared.frontmostApplication?.processIdentifier
        let mine = ProcessInfo.processInfo.processIdentifier
        let focused = front == w.owningApplication?.processID || front == mine
        setVisible(enabled && onscreen && focused && cg.width > 1)
    }

    // MARK: rendering (capture queue)

    private func render(_ frame: (CVPixelBuffer, CMTime)?) {
        if let (pb, pts) = frame, let cache = textureCache {
            let w = CVPixelBufferGetWidth(pb), h = CVPixelBufferGetHeight(pb)
            var cv: CVMetalTexture?
            CVMetalTextureCacheCreateTextureFromImage(kCFAllocatorDefault, cache, pb, nil, .bgra8Unorm, w, h, 0, &cv)
            guard let cv, let tex = CVMetalTextureGetTexture(cv) else { return }
            if unpresented { locked { _stats.dropped += 1 } }
            current = Source(pixelBuffer: pb, cvTexture: cv, texture: tex, pts: pts)
            unpresented = true
        }
        let (s, on) = locked { (_settings, _enabled && _visible) }
        guard on, let src = current else { return }
        let w = src.texture.width, h = src.texture.height
        overlay.metalLayer.drawableSize = CGSize(width: w, height: h)
        guard let drawable = overlay.metalLayer.nextDrawable(),
              let cb = commandQueue.makeCommandBuffer() else { return }
        var p = s.params(width: w, height: h)
        if s.showStats {
            let st = stats
            p.setText([
                s.heatmap ? "HDR NITS MAP" : "SDR ENHANCE",
                String(format: "GPU %.2fMS LAT %.1f", st.gpuMs, st.latencyMs),
                String(format: "FPS %.0f DROP %d", st.fps, st.dropped),
            ])
        }
        do {
            try renderer.encode(cb, src: src.texture, dst: drawable.texture, params: p)
        } catch {
            NSLog("AnyHDR render error: \(error)")
            return
        }
        cb.present(drawable)
        let keep = src // keep the captured surface alive until the GPU is done
        cb.addCompletedHandler { [weak self] cb in
            _ = keep
            guard let self else { return }
            let gpu = (cb.gpuEndTime - cb.gpuStartTime) * 1000
            let lat = (CMClockGetTime(CMClockGetHostTimeClock()) - keep.pts).seconds * 1000
            self.locked {
                var st = self._stats
                st.presented += 1
                if gpu > 0 && gpu < 1000 { st.gpuMs = st.gpuMs == 0 ? gpu : st.gpuMs * 0.95 + gpu * 0.05 }
                if lat > 0 && lat < 1000 { st.latencyMs = st.latencyMs == 0 ? lat : st.latencyMs * 0.9 + lat * 0.1 }
                st.windowFrames += 1
                let now = CFAbsoluteTimeGetCurrent()
                if now - st.windowStart >= 0.5 {
                    st.fps = Double(st.windowFrames) / (now - st.windowStart)
                    st.windowStart = now
                    st.windowFrames = 0
                }
                self._stats = st
            }
        }
        cb.commit()
        unpresented = false
    }
}
