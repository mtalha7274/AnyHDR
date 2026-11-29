import AppKit
import ScreenCaptureKit
import SwiftUI

/// A window the user can convert, with what the picker needs to show it.
struct GameWindow: Identifiable, Equatable {
    let id: CGWindowID
    let appName: String
    let title: String
    let icon: NSImage?
    let window: SCWindow

    init(_ w: SCWindow) {
        id = w.windowID
        window = w
        appName = w.owningApplication?.applicationName ?? "Unknown app"
        title = w.title ?? ""
        icon = w.owningApplication.flatMap { NSRunningApplication(processIdentifier: $0.processID)?.icon }
    }

    static func == (a: GameWindow, b: GameWindow) -> Bool { a.id == b.id }
}

/// Look presets (progressive disclosure: most people never touch a slider).
enum Look: String, CaseIterable, Identifiable {
    case subtle = "Subtle", balanced = "Balanced", vivid = "Vivid", custom = "Custom"
    var id: String { rawValue }

    var values: (strength: Float, saturation: Float)? {
        switch self {
        case .subtle: return (0.3, 1.0)
        case .balanced: return (0.5, 1.05)
        case .vivid: return (0.8, 1.12)
        case .custom: return nil
        }
    }

    static func matching(_ s: MacSettings) -> Look {
        for l in [Look.subtle, .balanced, .vivid] {
            if let v = l.values, abs(v.strength - s.sdrStrength) < 0.005, abs(v.saturation - s.saturation) < 0.005,
               s.blackLevel == 0, s.gamma == 1 {
                return l
            }
        }
        return .custom
    }
}

/// UI state for the whole app (main thread).
@MainActor
final class AppModel: ObservableObject {
    enum Step { case welcome, moveToApplications, permission, main }

    @Published var step: Step = .welcome
    @Published var permission: SystemSetup.Permission = .missing
    @Published var checkingPermission = false
    @Published var permissionWaitSeconds = 0
    @Published var windows: [GameWindow] = []
    @Published var selection: CGWindowID?
    @Published var running: GameWindow?
    @Published var enabled = true
    @Published var notice: String?
    @Published var stats = Controller.Stats()
    @Published var settings: MacSettings {
        didSet { if settings != oldValue { controller.settings = settings } }
    }

    let controller: Controller
    private var pollTimer: Timer?
    private var statsTimer: Timer?
    private let onboardedKey = "AnyHDR.onboarded.v1"

    init(controller: Controller) {
        self.controller = controller
        settings = controller.settings
        controller.onStatusChange = { [weak self] in
            DispatchQueue.main.async { self?.syncFromController() }
        }
        statsTimer = Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.stats = self?.controller.stats ?? Controller.Stats() }
        }
    }

    var look: Look {
        get { Look.matching(settings) }
        set {
            guard let v = newValue.values else { return }
            settings.sdrStrength = v.strength
            settings.saturation = v.saturation
            settings.blackLevel = 0
            settings.gamma = 1
        }
    }

    // MARK: journey

    /// Decide where to start. Required steps are re-checked on every launch.
    func launch() {
        if SystemSetup.needsMoveToApplications {
            step = UserDefaults.standard.bool(forKey: onboardedKey) ? .moveToApplications : .welcome
            return
        }
        Task {
            permission = await SystemSetup.checkPermission()
            if permission == .granted {
                step = UserDefaults.standard.bool(forKey: onboardedKey) ? .main : .welcome
                if step == .main { await refreshWindows() }
            } else {
                step = UserDefaults.standard.bool(forKey: onboardedKey) ? .permission : .welcome
                if step == .permission { beginPermissionStep() }
            }
        }
    }

    func finishWelcome() {
        if SystemSetup.needsMoveToApplications {
            step = .moveToApplications
        } else if permission == .granted {
            completeOnboarding()
        } else {
            step = .permission
            beginPermissionStep()
        }
    }

    func moveToApplications() {
        do {
            try SystemSetup.moveToApplicationsAndRelaunch()
        } catch {
            notice = "Couldn't move AnyHDR automatically (\(error.localizedDescription)). Drag AnyHDR.app into your Applications folder in Finder, then open it from there."
        }
    }

    @Published var didAutoFix = false

    /// "Fix it automatically": forget the stale grant, ask again, show Settings.
    func fixPermission() {
        SystemSetup.resetPermission()
        didAutoFix = true
        permissionWaitSeconds = 0
        SystemSetup.requestPermission()
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) { SystemSetup.openPermissionSettings() }
    }

    func beginPermissionStep() {
        SystemSetup.requestPermission()
        permissionWaitSeconds = 0
        pollTimer?.invalidate()
        pollTimer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
            Task { @MainActor in await self?.pollPermission() }
        }
    }

    private func pollPermission() async {
        guard step == .permission, !checkingPermission else { return }
        checkingPermission = true
        permissionWaitSeconds += 1
        permission = await SystemSetup.checkPermission()
        checkingPermission = false
        if permission == .granted {
            pollTimer?.invalidate()
            pollTimer = nil
            completeOnboarding()
        }
    }

    private func completeOnboarding() {
        UserDefaults.standard.set(true, forKey: onboardedKey)
        step = .main
        Task { await refreshWindows() }
    }

    // MARK: games

    func refreshWindows() async {
        do {
            let list = try await listWindows().map(GameWindow.init)
            windows = list
            if let s = selection, !list.contains(where: { $0.id == s }) { selection = nil }
            if selection == nil { selection = list.first?.id }
        } catch {
            // Permission was revoked while running: back to the gated step.
            permission = .missing
            step = .permission
            beginPermissionStep()
        }
    }

    func startSelected() {
        guard let id = selection, let w = windows.first(where: { $0.id == id }) else { return }
        start(w)
    }

    func start(_ w: GameWindow) {
        notice = nil
        Task {
            do {
                try await controller.start(window: w.window)
                running = w
                enabled = true
                controller.enabled = true
            } catch {
                notice = "Couldn't start on \(w.appName): \(error.localizedDescription)"
            }
        }
    }

    func stop() {
        Task { await controller.stop() }
    }

    func setEnabled(_ on: Bool) {
        enabled = on
        controller.enabled = on
    }

    /// ⌃⌥H: toggle, or start on the front-most window when nothing runs.
    func hotkeyToggle() {
        if running != nil {
            setEnabled(!enabled)
            return
        }
        guard step == .main else { return }
        guard let front = NSWorkspace.shared.frontmostApplication,
              front.processIdentifier != ProcessInfo.processInfo.processIdentifier else {
            notice = "Click your game first, then press ⌃⌥H."
            return
        }
        Task {
            await refreshWindows()
            if let w = windows.first(where: { $0.window.owningApplication?.processID == front.processIdentifier && $0.window.isOnScreen }) {
                start(w)
            } else {
                notice = "No game window found for \(front.localizedName ?? "the front app")."
            }
        }
    }

    func screenshot() {
        controller.screenshot { [weak self] result in
            switch result {
            case .success(let (_, conv)):
                self?.notice = "Saved the original and AnyHDR versions to Pictures › AnyHDR."
                NSWorkspace.shared.activateFileViewerSelecting([conv])
            case .failure(let e):
                self?.notice = "Screenshot failed: \(e.localizedDescription)"
            }
        }
    }

    func resetSettings() {
        settings = MacSettings()
    }

    private func syncFromController() {
        if controller.target == nil {
            running = nil
        }
        enabled = controller.enabled
    }
}
