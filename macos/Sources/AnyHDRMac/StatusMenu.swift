import AppKit

/// Menu-bar icon: control AnyHDR without leaving the game.
@MainActor
final class StatusMenu: NSObject, NSMenuDelegate {
    private let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
    private let model: AppModel
    private let openWindow: () -> Void

    init(model: AppModel, openWindow: @escaping () -> Void) {
        self.model = model
        self.openWindow = openWindow
        super.init()
        item.button?.image = NSImage(systemSymbolName: "sparkles.tv", accessibilityDescription: "AnyHDR")
        let menu = NSMenu()
        menu.delegate = self
        item.menu = menu
    }

    func menuNeedsUpdate(_ menu: NSMenu) {
        menu.removeAllItems()
        let status: String
        if let r = model.running {
            status = model.enabled ? "Enhancing \(r.appName)" : "Paused — \(r.appName)"
        } else {
            status = "Not running"
        }
        let header = NSMenuItem(title: status, action: nil, keyEquivalent: "")
        header.isEnabled = false
        menu.addItem(header)
        menu.addItem(.separator())
        if model.running != nil {
            add(menu, "Enhance", checked: model.enabled, key: "h") { [weak self] in
                guard let self else { return }
                self.model.setEnabled(!self.model.enabled)
            }
        } else {
            add(menu, "Enhance the front window", checked: false, key: "h") { [weak self] in self?.model.hotkeyToggle() }
        }
        add(menu, "Compare before / after", checked: model.settings.split, key: "s") { [weak self] in self?.model.settings.split.toggle() }
        add(menu, "Brightness map", checked: model.settings.heatmap, key: "d") { [weak self] in self?.model.settings.heatmap.toggle() }
        add(menu, "Screenshot", checked: false, key: "p", enabled: model.running != nil) { [weak self] in self?.model.screenshot() }
        menu.addItem(.separator())
        add(menu, "Open AnyHDR…", checked: false, key: "") { [weak self] in self?.openWindow() }
        menu.addItem(withTitle: "Quit AnyHDR", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
    }

    private var actions: [Action] = []

    private func add(_ menu: NSMenu, _ title: String, checked: Bool, key: String, enabled: Bool = true,
                     _ f: @escaping () -> Void) {
        let a = Action { _ in f() }
        actions.append(a)
        let mi = NSMenuItem(title: title, action: #selector(Action.fire(_:)), keyEquivalent: key)
        mi.keyEquivalentModifierMask = key.isEmpty ? [] : [.control, .option]
        mi.target = a
        mi.state = checked ? .on : .off
        mi.isEnabled = enabled
        menu.addItem(mi)
    }
}

/// Closure-based target/action helper.
final class Action: NSObject {
    let f: (Any?) -> Void
    init(_ f: @escaping (Any?) -> Void) { self.f = f }
    @objc func fire(_ sender: Any?) { f(sender) }
}
