import AppKit
import SwiftUI
import Combine

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    private var controller: Controller?
    private var model: AppModel?
    private var window: NSWindow?
    private var statusMenu: StatusMenu?
    private var levelWatch: AnyCancellable?

    func applicationDidFinishLaunching(_ notification: Notification) {
        guard ensureSingleInstance() else { return }
        buildMenu()
        do {
            controller = try Controller()
        } catch {
            let alert = NSAlert()
            alert.messageText = "AnyHDR can't start"
            alert.informativeText = "This Mac's graphics (Metal) couldn't be used: \(error)"
            alert.runModal()
            NSApp.terminate(nil)
            return
        }
        guard let controller else { return }
        let model = AppModel(controller: controller)
        self.model = model

        let win = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 480, height: 700),
                           styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
                           backing: .buffered, defer: false)
        win.title = "AnyHDR"
        win.titlebarAppearsTransparent = true
        win.isReleasedWhenClosed = false
        win.contentView = NSHostingView(rootView: RootView(model: model))
        win.contentMinSize = NSSize(width: 480, height: 620)
        win.contentMaxSize = NSSize(width: 480, height: 4000)
        win.center()
        win.makeKeyAndOrderFront(nil)
        window = win
        // Normal window during setup, so macOS permission prompts and System
        // Settings appear on top of it. Only while a game is being enhanced
        // does it float, to stay above the game overlay while you tune.
        levelWatch = model.$running.combineLatest(model.$step).sink { [weak win] running, step in
            win?.level = (running != nil && step == .main) ? .floating : .normal
        }
        NSApp.activate(ignoringOtherApps: true)

        statusMenu = StatusMenu(model: model) { [weak self] in self?.showWindow() }

        let failed = HotKeys.shared.register()
        if !failed.isEmpty {
            model.notice = "These shortcuts are used by another app: \(failed.joined(separator: ", "))"
        }
        HotKeys.shared.handler = { [weak model] id in
            Task { @MainActor in
                guard let model else { return }
                switch id {
                case HotKeys.toggle: model.hotkeyToggle()
                case HotKeys.split: model.settings.split.toggle()
                case HotKeys.heatmap: model.settings.heatmap.toggle()
                case HotKeys.screenshot: model.screenshot()
                default: break
                }
            }
        }
        model.launch()
    }

    /// Only one AnyHDR may run. A relaunched instance waits for the old one
    /// to quit; any other second launch hands over to the running one.
    private func ensureSingleInstance() -> Bool {
        let me = NSRunningApplication.current
        func others() -> [NSRunningApplication] {
            NSRunningApplication.runningApplications(withBundleIdentifier: SystemSetup.bundleID)
                .filter { $0.processIdentifier != me.processIdentifier && !$0.isTerminated }
        }
        if others().isEmpty { return true }
        if CommandLine.arguments.contains(SystemSetup.relaunchFlag) {
            for _ in 0..<50 where !others().isEmpty {
                RunLoop.current.run(until: Date().addingTimeInterval(0.1))
            }
            others().forEach { $0.terminate() }
            return true
        }
        others().first?.activate(options: [.activateAllWindows])
        NSApp.terminate(nil)
        return false
    }

    private func showWindow() {
        window?.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        showWindow()
        return true
    }

    private func buildMenu() {
        let main = NSMenu()
        let appItem = NSMenuItem()
        main.addItem(appItem)
        let appMenu = NSMenu()
        appMenu.addItem(withTitle: "Quit AnyHDR", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        appItem.submenu = appMenu
        let editItem = NSMenuItem()
        main.addItem(editItem)
        let edit = NSMenu(title: "Edit")
        edit.addItem(withTitle: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        editItem.submenu = edit
        NSApp.mainMenu = main
    }

    // Closing the window keeps AnyHDR running in the menu bar while a game is enhanced.
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        model?.running == nil
    }
}
