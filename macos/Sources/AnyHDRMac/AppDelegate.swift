import AppKit
import ScreenCaptureKit

final class AppDelegate: NSObject, NSApplicationDelegate {
    private var controller: Controller?
    private var settingsWindow: SettingsWindow?
    private var statsTimer: Timer?

    func applicationDidFinishLaunching(_ notification: Notification) {
        buildMenu()
        do {
            controller = try Controller()
        } catch {
            let alert = NSAlert()
            alert.messageText = "AnyHDR can't start"
            alert.informativeText = "\(error)"
            alert.runModal()
            NSApp.terminate(nil)
            return
        }
        guard let controller else { return }
        let win = SettingsWindow(controller: controller)
        settingsWindow = win
        controller.onStatusChange = { [weak win] in win?.updateStats() }
        win.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)

        if !CGPreflightScreenCaptureAccess() {
            CGRequestScreenCaptureAccess()
            win.setStatus("Allow AnyHDR in System Settings → Privacy & Security → Screen & System Audio Recording, then quit and reopen AnyHDR.")
        } else {
            win.setStatus("Start your game (Mac game or browser game), press Refresh, pick its window and press Start. Or click the game and press ⌃⌥H.")
        }
        win.refreshWindows()

        let failed = HotKeys.shared.register()
        if !failed.isEmpty {
            win.setStatus("These shortcuts are used by another app: \(failed.joined(separator: ", "))")
        }
        HotKeys.shared.handler = { [weak self] id in self?.hotkey(id) }

        statsTimer = Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] _ in
            self?.settingsWindow?.updateStats()
        }
    }

    private func hotkey(_ id: UInt32) {
        guard let controller, let win = settingsWindow else { return }
        switch id {
        case HotKeys.toggle:
            if controller.target != nil {
                controller.enabled.toggle()
            } else {
                startOnFrontWindow()
            }
        case HotKeys.split:
            var s = controller.settings
            s.split.toggle()
            controller.settings = s
            win.refresh()
        case HotKeys.screenshot:
            win.screenshot()
        case HotKeys.heatmap:
            var s = controller.settings
            s.heatmap.toggle()
            controller.settings = s
            win.refresh()
        default:
            break
        }
    }

    /// ⌃⌥H with nothing running: convert the front-most window of the front app.
    private func startOnFrontWindow() {
        guard let front = NSWorkspace.shared.frontmostApplication,
              front.processIdentifier != ProcessInfo.processInfo.processIdentifier else {
            settingsWindow?.setStatus("Click your game first, then press ⌃⌥H.")
            return
        }
        Task { @MainActor in
            guard let windows = try? await listWindows() else {
                settingsWindow?.setStatus("Screen Recording permission is missing.")
                return
            }
            // SCShareableContent lists windows front-to-back.
            if let w = windows.first(where: { $0.owningApplication?.processID == front.processIdentifier && $0.isOnScreen }) {
                settingsWindow?.start(w)
            } else {
                settingsWindow?.setStatus("No window found for \(front.localizedName ?? "the front app").")
            }
        }
    }

    private func buildMenu() {
        let main = NSMenu()
        let appItem = NSMenuItem()
        main.addItem(appItem)
        let appMenu = NSMenu()
        appMenu.addItem(withTitle: "Quit AnyHDR", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        appItem.submenu = appMenu
        NSApp.mainMenu = main
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}
