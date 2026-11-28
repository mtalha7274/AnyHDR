import Carbon.HIToolbox

/// Global hotkeys via Carbon RegisterEventHotKey (no Accessibility permission
/// needed). ⌃⌥H toggle, ⌃⌥S split, ⌃⌥D brightness map, ⌃⌥P screenshot.
final class HotKeys {
    static let shared = HotKeys()
    var handler: ((UInt32) -> Void)?
    private var refs: [EventHotKeyRef?] = []
    private var installed = false

    static let toggle: UInt32 = 1
    static let split: UInt32 = 2
    static let heatmap: UInt32 = 3
    static let screenshot: UInt32 = 4

    func register() -> [String] {
        var failures: [String] = []
        if !installed {
            var spec = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
            InstallEventHandler(GetApplicationEventTarget(), { _, event, _ in
                var hk = EventHotKeyID()
                GetEventParameter(event, EventParamName(kEventParamDirectObject), EventParamType(typeEventHotKeyID),
                                  nil, MemoryLayout<EventHotKeyID>.size, nil, &hk)
                let id = hk.id
                DispatchQueue.main.async { HotKeys.shared.handler?(id) }
                return noErr
            }, 1, &spec, nil, nil)
            installed = true
        }
        let mods = UInt32(controlKey | optionKey)
        for (id, key, name) in [(HotKeys.toggle, kVK_ANSI_H, "⌃⌥H"), (HotKeys.split, kVK_ANSI_S, "⌃⌥S"),
                                (HotKeys.heatmap, kVK_ANSI_D, "⌃⌥D"), (HotKeys.screenshot, kVK_ANSI_P, "⌃⌥P")] {
            var ref: EventHotKeyRef?
            let hkID = EventHotKeyID(signature: OSType(0x4148_4452), id: id) // 'AHDR'
            let st = RegisterEventHotKey(UInt32(key), mods, hkID, GetApplicationEventTarget(), 0, &ref)
            if st == noErr { refs.append(ref) } else { failures.append(name) }
        }
        return failures
    }
}
