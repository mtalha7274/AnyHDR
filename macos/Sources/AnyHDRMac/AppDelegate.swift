import AppKit
import SwiftUI

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    private var controller: Controller?
    private var model: AppModel?
    private var window: NSWindow?
    private var statusMenu: StatusMenu?

    func applicationDidFinishLaunching(_ notification: Notification) {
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

        let win = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 480, height: 640),
                           styleMask: [.titled, .closable, .miniaturizable, .fullSizeContentView],
                           backing: .buffered, defer: false)
        win.title = "AnyHDR"
        win.titlebarAppearsTransparent = true
        win.isReleasedWhenClosed = false
        win.level = .floating // stays above the overlay while you tune
        win.contentView = NSHostingView(rootView: RootView(model: model))
        win.center()
        win.makeKeyAndOrderFront(nil)
        window = win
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
