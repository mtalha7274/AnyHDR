import AppKit
import ScreenCaptureKit

/// Closure-based target/action helper.
final class Action: NSObject {
    let f: (Any?) -> Void
    init(_ f: @escaping (Any?) -> Void) { self.f = f }
    @objc func fire(_ sender: Any?) { f(sender) }
}

/// The settings window (plain AppKit, built in code).
final class SettingsWindow: NSWindow {
    private let controller: Controller
    private var actions: [Action] = []
    private var windows: [SCWindow] = []
    private let popup = NSPopUpButton()
    private let status = NSTextField(wrappingLabelWithString: "")
    private let statsLabel = NSTextField(labelWithString: "")
    private var refreshers: [(MacSettings) -> Void] = []

    init(controller: Controller) {
        self.controller = controller
        super.init(contentRect: NSRect(x: 0, y: 0, width: 520, height: 720),
                   styleMask: [.titled, .closable, .miniaturizable], backing: .buffered, defer: false)
        title = "AnyHDR"
        isReleasedWhenClosed = false
        level = .floating // stays above the overlay while you tune
        buildUI()
        center()
    }

    private func action(_ f: @escaping (Any?) -> Void) -> Action {
        let a = Action(f)
        actions.append(a)
        return a
    }

    private func button(_ title: String, _ f: @escaping () -> Void) -> NSButton {
        let a = action { _ in f() }
        return NSButton(title: title, target: a, action: #selector(Action.fire(_:)))
    }

    private func checkbox(_ title: String, _ get: @escaping (MacSettings) -> Bool,
                          _ set: @escaping (inout MacSettings, Bool) -> Void) -> NSButton {
        let a = action { [weak self] sender in
            guard let self, let b = sender as? NSButton else { return }
            var s = self.controller.settings
            set(&s, b.state == .on)
            self.controller.settings = s
        }
        let b = NSButton(checkboxWithTitle: title, target: a, action: #selector(Action.fire(_:)))
        refreshers.append { s in b.state = get(s) ? .on : .off }
        return b
    }

    private func slider(_ title: String, _ lo: Double, _ hi: Double, _ fmt: @escaping (Double) -> String,
                        _ get: @escaping (MacSettings) -> Float,
                        _ set: @escaping (inout MacSettings, Float) -> Void) -> NSView {
        let label = NSTextField(labelWithString: title)
        label.widthAnchor.constraint(equalToConstant: 170).isActive = true
        let value = NSTextField(labelWithString: "")
        value.widthAnchor.constraint(equalToConstant: 80).isActive = true
        let a = action { [weak self] sender in
            guard let self, let sl = sender as? NSSlider else { return }
            value.stringValue = fmt(sl.doubleValue)
            var s = self.controller.settings
            set(&s, Float(sl.doubleValue))
            self.controller.settings = s
        }
        let sl = NSSlider(value: lo, minValue: lo, maxValue: hi, target: a, action: #selector(Action.fire(_:)))
        sl.isContinuous = true
        sl.widthAnchor.constraint(equalToConstant: 220).isActive = true
        refreshers.append { s in
            sl.doubleValue = Double(get(s))
            value.stringValue = fmt(sl.doubleValue)
        }
        return NSStackView(views: [label, sl, value])
    }

    private func section(_ text: String) -> NSTextField {
        let t = NSTextField(labelWithString: text)
        t.font = .boldSystemFont(ofSize: NSFont.systemFontSize)
        return t
    }

    private func buildUI() {
        let pct: (Double) -> String = { String(format: "%.0f %%", $0 * 100) }
        let nits: (Double) -> String = { String(format: "%.0f nits", $0) }
        popup.widthAnchor.constraint(equalToConstant: 380).isActive = true
        status.preferredMaxLayoutWidth = 480
        statsLabel.font = .monospacedDigitSystemFont(ofSize: NSFont.smallSystemFontSize, weight: .regular)

        let views: [NSView] = [
            section("1. Pick the game window (Mac game or browser)"),
            NSStackView(views: [popup, button("Refresh") { [weak self] in self?.refreshWindows() }]),
            NSStackView(views: [
                button("Start") { [weak self] in self?.startSelected() },
                button("Stop") { [weak self] in Task { await self?.controller.stop() } },
                button("Screen Recording settings…") {
                    NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")!)
                },
            ]),
            status,
            section("2. SDR Enhance"),
            slider("Strength", 0, 1, pct, { $0.sdrStrength }, { $0.sdrStrength = $1 }),
            slider("Saturation", 0.5, 1.5, pct, { $0.saturation }, { $0.saturation = $1 }),
            slider("Black level", -0.05, 0.1, { String(format: "%.1f %%", $0 * 100) }, { $0.blackLevel }, { $0.blackLevel = $1 }),
            slider("Gamma", 0.8, 1.2, { String(format: "%.2f", $0) }, { $0.gamma }, { $0.gamma = $1 }),
            NSStackView(views: [
                checkbox("Before/after split", { $0.split }, { $0.split = $1 }),
                checkbox("Dither", { $0.dither }, { $0.dither = $1 }),
                checkbox("Stats readout", { $0.showStats }, { $0.showStats = $1 }),
            ]),
            section("3. Brightness map (what HDR mode would do)"),
            checkbox("Show brightness map", { $0.heatmap }, { $0.heatmap = $1 }),
            slider("Peak brightness", 400, 2000, nits, { $0.peak }, { $0.peak = $1 }),
            slider("Paper white", 80, 500, nits, { $0.paperWhite }, { $0.paperWhite = $1 }),
            slider("Highlight strength", 0, 1, pct, { $0.highlightStrength }, { $0.highlightStrength = $1 }),
            checkbox("Broadcast curve (BT.2446a)", { $0.broadcast }, { $0.broadcast = $1 }),
            NSStackView(views: [
                button("Reset") { [weak self] in
                    self?.controller.settings = MacSettings()
                    self?.refresh()
                },
                button("Screenshot (original + AnyHDR)") { [weak self] in self?.screenshot() },
            ]),
            NSTextField(labelWithString: "Shortcuts: ⌃⌥H on/off (or start on the front window) · ⌃⌥S split · ⌃⌥D brightness map · ⌃⌥P screenshot"),
            statsLabel,
        ]
        let stack = NSStackView(views: views)
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.spacing = 8
        stack.edgeInsets = NSEdgeInsets(top: 16, left: 16, bottom: 16, right: 16)
        contentView = stack
        refresh()
    }

    func refresh() {
        let s = controller.settings
        for r in refreshers { r(s) }
    }

    func setStatus(_ text: String) {
        status.stringValue = text
    }

    func updateStats() {
        let st = controller.stats
        statsLabel.stringValue = controller.target == nil ? "" :
            String(format: "GPU %.3f ms · capture→present %.1f ms · %.0f fps · dropped %d · presented %d%@",
                   st.gpuMs, st.latencyMs, st.fps, st.dropped, st.presented,
                   controller.enabled ? "" : " · disabled")
    }

    func screenshot() {
        controller.screenshot { [weak self] result in
            switch result {
            case .success(let (orig, conv)):
                self?.setStatus("Saved \(orig.lastPathComponent) and \(conv.lastPathComponent) in Pictures/AnyHDR.")
                NSWorkspace.shared.activateFileViewerSelecting([conv])
            case .failure(let e):
                self?.setStatus("Screenshot failed: \(e.localizedDescription)")
            }
        }
    }

    func refreshWindows() {
        Task { @MainActor in
            do {
                windows = try await listWindows()
                popup.removeAllItems()
                popup.addItems(withTitles: windows.map(windowLabel))
                if windows.isEmpty { setStatus("No windows found. Start your game first, then press Refresh.") }
            } catch {
                setStatus("AnyHDR needs Screen Recording permission: System Settings → Privacy & Security → Screen & System Audio Recording → enable AnyHDR, then quit and reopen AnyHDR.")
            }
        }
    }

    private func startSelected() {
        let i = popup.indexOfSelectedItem
        guard i >= 0, i < windows.count else {
            setStatus("Pick a window first (press Refresh if the list is empty).")
            return
        }
        start(windows[i])
    }

    func start(_ w: SCWindow) {
        Task { @MainActor in
            do {
                try await controller.start(window: w)
                setStatus("Running on \(windowLabel(w)). Click the game to play; the overlay shows while the game is in front.")
            } catch {
                setStatus("Could not start: \(error.localizedDescription)")
            }
        }
    }
}
