import SwiftUI
import AppKit

// MARK: - Root

struct RootView: View {
    @ObservedObject var model: AppModel

    var body: some View {
        Group {
            switch model.step {
            case .welcome: WelcomeView(model: model)
            case .moveToApplications: MoveView(model: model)
            case .permission: PermissionView(model: model)
            case .main: MainView(model: model)
            }
        }
        .frame(width: 480)
        .frame(minHeight: 620)
    }
}

// MARK: - Shared pieces

/// Onboarding page layout: icon, title, text, content, one primary button.
struct StepPage<Content: View>: View {
    let index: Int?
    let symbol: String
    let title: String
    let subtitle: String
    @ViewBuilder var content: Content

    // Standard macOS setup-screen layout: the whole group is centred in the
    // window; when it's taller than the window (expanded help) it scrolls.
    var body: some View {
        GeometryReader { geo in
            ScrollView {
                page
                    .padding(.horizontal, 32)
                    .padding(.vertical, 32)
                    .frame(maxWidth: .infinity)
                    .frame(minHeight: geo.size.height)
            }
        }
    }

    private var page: some View {
        VStack(spacing: 18) {
            if let index {
                StepDots(current: index, total: 3)
            }
            Image(systemName: symbol)
                .font(.system(size: 52, weight: .regular))
                .foregroundStyle(.tint)
            Text(title)
                .font(.title.weight(.semibold))
                .multilineTextAlignment(.center)
            Text(subtitle)
                .font(.body)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true)
            content
        }
    }
}

struct StepDots: View {
    let current: Int
    let total: Int
    var body: some View {
        HStack(spacing: 6) {
            ForEach(0..<total, id: \.self) { i in
                Capsule()
                    .fill(i <= current ? Color.accentColor : Color.secondary.opacity(0.3))
                    .frame(width: i == current ? 22 : 8, height: 8)
            }
        }
        .accessibilityLabel("Step \(current + 1) of \(total)")
    }
}

struct KeyCap: View {
    let text: String
    var body: some View {
        Text(text)
            .font(.system(.caption, design: .rounded).weight(.semibold))
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background(RoundedRectangle(cornerRadius: 5).fill(Color.secondary.opacity(0.15)))
            .overlay(RoundedRectangle(cornerRadius: 5).stroke(Color.secondary.opacity(0.3)))
    }
}

struct Notice: View {
    let text: String
    var body: some View {
        Label(text, systemImage: "info.circle")
            .font(.callout)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
    }
}

// MARK: - Onboarding

struct WelcomeView: View {
    @ObservedObject var model: AppModel
    var body: some View {
        StepPage(index: 0, symbol: "sparkles.tv", title: "Make your games pop",
                 subtitle: "AnyHDR adds depth, punch and colour to any game on your Mac: native games and browser games.") {
            VStack(alignment: .leading, spacing: 10) {
                Label("Works with any game window", systemImage: "gamecontroller")
                Label("Doesn't modify the game", systemImage: "lock.shield")
                Label("One shortcut to switch it on: ⌃⌥H", systemImage: "keyboard")
            }
            .font(.body)
            .padding(.vertical, 6)
            Button("Get started") { model.finishWelcome() }
                .buttonStyle(.borderedProminent)
                .controlSize(.large)
                .keyboardShortcut(.defaultAction)
        }
    }
}

struct MoveView: View {
    @ObservedObject var model: AppModel
    var body: some View {
        StepPage(index: 1, symbol: "folder.badge.plus", title: "Move AnyHDR to Applications",
                 subtitle: "macOS doesn't remember permissions for apps opened from Downloads. AnyHDR needs to live in your Applications folder.") {
            Button("Move to Applications & reopen") { model.moveToApplications() }
                .buttonStyle(.borderedProminent)
                .controlSize(.large)
                .keyboardShortcut(.defaultAction)
            if let n = model.notice { Notice(text: n) }
        }
    }
}

struct PermissionView: View {
    @ObservedObject var model: AppModel
    @State private var showHelp = false

    private var stuck: Bool { model.permission == .missing && model.permissionWaitSeconds > 5 }

    var body: some View {
        StepPage(index: 2, symbol: "rectangle.dashed.badge.record", title: "Allow screen recording",
                 subtitle: "AnyHDR needs to see your game's window to enhance it. Nothing is recorded or saved, and nothing leaves your Mac.") {
            VStack(alignment: .leading, spacing: 12) {
                instruction(1, "Click **Open System Settings**.")
                instruction(2, "Under **Screen & System Audio Recording**, turn on **AnyHDR**.")
                instruction(3, "Come back here. AnyHDR notices it automatically.")
            }
            .padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: 10).fill(Color.secondary.opacity(0.08)))

            status

            HStack(spacing: 10) {
                if model.permission == .needsRelaunch {
                    Button("Reopen AnyHDR") { SystemSetup.relaunch() }
                        .buttonStyle(.borderedProminent)
                        .controlSize(.large)
                        .keyboardShortcut(.defaultAction)
                    Button("Open System Settings") { SystemSetup.openPermissionSettings() }
                        .controlSize(.large)
                } else {
                    Button("Open System Settings") { SystemSetup.openPermissionSettings() }
                        .buttonStyle(.borderedProminent)
                        .controlSize(.large)
                        .keyboardShortcut(.defaultAction)
                    Button("Reopen AnyHDR") { SystemSetup.relaunch() }
                        .controlSize(.large)
                }
            }

            if stuck {
                fixCard
            }

            DisclosureGroup("More help", isExpanded: $showHelp) {
                VStack(alignment: .leading, spacing: 8) {
                    Text("• **AnyHDR isn't in the list?** Click the **+** button under the list, choose AnyHDR in Applications, then turn it on.")
                    Text("• **Turned on, but still waiting?** Click **Fix it automatically** above. It clears the old permission so you can turn AnyHDR on again.")
                    Text("• **Prefer Terminal?** Run this, then turn AnyHDR on again and reopen it:")
                    HStack {
                        Text(SystemSetup.resetCommand)
                            .font(.system(.caption, design: .monospaced))
                            .textSelection(.enabled)
                        Spacer()
                        Button("Copy") {
                            NSPasteboard.general.clearContents()
                            NSPasteboard.general.setString(SystemSetup.resetCommand, forType: .string)
                        }
                        .controlSize(.small)
                    }
                    .padding(8)
                    .background(RoundedRectangle(cornerRadius: 6).fill(Color.secondary.opacity(0.1)))
                    Text("• macOS may ask about once a month whether AnyHDR can keep access. Choose **Allow**.")
                }
                .font(.callout)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.top, 6)
            }
            .font(.callout)
        }
    }

    private var fixCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            Label("Already turned on, but still waiting?", systemImage: "exclamationmark.triangle.fill")
                .font(.headline)
                .foregroundStyle(.orange)
            Text(model.didAutoFix
                 ? "Done. Now turn **AnyHDR** on again in System Settings. If macOS asks to quit and reopen, choose **Quit & Reopen**."
                 : "macOS is probably remembering an older copy of AnyHDR. One click clears it, then you turn AnyHDR on again.")
                .font(.callout)
                .fixedSize(horizontal: false, vertical: true)
            Button(model.didAutoFix ? "Fix again" : "Fix it automatically") { model.fixPermission() }
                .controlSize(.large)
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: 10).fill(Color.orange.opacity(0.12)))
    }

    private func instruction(_ n: Int, _ text: LocalizedStringKey) -> some View {
        HStack(alignment: .top, spacing: 10) {
            Text("\(n)")
                .font(.callout.weight(.bold))
                .frame(width: 22, height: 22)
                .background(Circle().fill(Color.accentColor.opacity(0.2)))
            Text(text).fixedSize(horizontal: false, vertical: true)
        }
    }

    @ViewBuilder private var status: some View {
        switch model.permission {
        case .granted:
            Label("Permission granted", systemImage: "checkmark.circle.fill").foregroundStyle(.green)
        case .needsRelaunch:
            Label("Almost there. Click Reopen AnyHDR to finish.", systemImage: "arrow.clockwise.circle.fill")
                .foregroundStyle(.orange)
        case .missing:
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text("Waiting for permission...").foregroundStyle(.secondary)
            }
        }
    }
}

// MARK: - Main

struct MainView: View {
    @ObservedObject var model: AppModel

    var body: some View {
        VStack(spacing: 0) {
            header
            Form {
                if let r = model.running {
                    runningSection(r)
                } else {
                    pickerSection
                }
                lookSection
                advancedSection
                hdrPreviewSection
            }
            .formStyle(.grouped)
            footer
        }
    }

    // Header with status pill.
    private var header: some View {
        HStack {
            Image(systemName: "sparkles.tv").font(.title2).foregroundStyle(.tint)
            Text("AnyHDR").font(.title2.weight(.semibold))
            Spacer()
            StatusPill(running: model.running, enabled: model.enabled)
        }
        .padding(.horizontal, 20)
        .padding(.top, 16)
        .padding(.bottom, 4)
    }

    private var pickerSection: some View {
        Section {
            if model.windows.isEmpty {
                VStack(spacing: 6) {
                    Image(systemName: "gamecontroller").font(.title).foregroundStyle(.secondary)
                    Text("Start your game, then press Refresh.").foregroundStyle(.secondary)
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 12)
            } else {
                ScrollView {
                    VStack(spacing: 4) {
                        ForEach(model.windows) { w in
                            WindowRow(window: w, selected: model.selection == w.id)
                                .contentShape(Rectangle())
                                .onTapGesture(count: 2) { model.start(w) }
                                .onTapGesture { model.selection = w.id }
                        }
                    }
                }
                .frame(maxHeight: 190)
            }
            HStack {
                Button {
                    Task { await model.refreshWindows() }
                } label: {
                    Label("Refresh", systemImage: "arrow.clockwise")
                }
                Spacer()
                Button("Start enhancing") { model.startSelected() }
                    .buttonStyle(.borderedProminent)
                    .disabled(model.selection == nil)
                    .keyboardShortcut(.defaultAction)
            }
            if let n = model.notice { Notice(text: n) }
        } header: {
            Text("Choose your game")
        } footer: {
            HStack(spacing: 4) {
                Text("Tip: click your game and press")
                KeyCap(text: "⌃⌥H")
            }
            .font(.caption)
            .foregroundStyle(.secondary)
        }
    }

    private func runningSection(_ r: GameWindow) -> some View {
        Section {
            HStack(spacing: 12) {
                AppIcon(image: r.icon, size: 36)
                VStack(alignment: .leading) {
                    Text(r.appName).font(.headline)
                    if !r.title.isEmpty {
                        Text(r.title).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                    }
                }
                Spacer()
                Toggle("Enhance", isOn: Binding(get: { model.enabled }, set: { model.setEnabled($0) }))
                    .toggleStyle(.switch)
                    .labelsHidden()
                    .controlSize(.large)
            }
            HStack {
                Text(model.enabled ? "Enhancing. Click your game to play." : "Paused. The game shows unchanged.")
                    .font(.callout)
                    .foregroundStyle(.secondary)
                Spacer()
                Button("Stop", role: .destructive) { model.stop() }
            }
            if let n = model.notice { Notice(text: n) }
        } header: {
            Text("Now enhancing")
        }
    }

    private var lookSection: some View {
        Section {
            Picker("Look", selection: Binding(get: { model.look }, set: { model.look = $0 })) {
                ForEach(Look.allCases) { Text($0.rawValue).tag($0) }
            }
            .pickerStyle(.segmented)
            LabeledSlider(title: "Intensity", value: $model.settings.sdrStrength, range: 0...1, format: percent)
            Toggle(isOn: $model.settings.split) {
                HStack {
                    Text("Compare before / after")
                    KeyCap(text: "⌃⌥S")
                }
            }
        } header: {
            Text("Look")
        }
    }

    private var advancedSection: some View {
        Section {
            DisclosureGroup("Advanced") {
                LabeledSlider(title: "Saturation", value: $model.settings.saturation, range: 0.5...1.5, format: percent)
                LabeledSlider(title: "Black level", value: $model.settings.blackLevel, range: -0.05...0.1,
                              format: { String(format: "%+.1f %%", $0 * 100) })
                LabeledSlider(title: "Gamma", value: $model.settings.gamma, range: 0.8...1.2, format: { String(format: "%.2f", $0) })
                Toggle("Smooth gradients (dither)", isOn: $model.settings.dither)
                Toggle("Show performance on screen", isOn: $model.settings.showStats)
                Button("Reset all settings") { model.resetSettings() }
            }
        }
    }

    private var hdrPreviewSection: some View {
        Section {
            DisclosureGroup("HDR preview") {
                Toggle(isOn: $model.settings.heatmap) {
                    HStack {
                        Text("Brightness map")
                        KeyCap(text: "⌃⌥D")
                    }
                }
                Text("Shows how bright each part would be on an HDR screen: blue is dark, green is normal, yellow to red are highlights.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                LabeledSlider(title: "Peak brightness", value: $model.settings.peak, range: 400...2000,
                              format: { String(format: "%.0f nits", $0) })
                LabeledSlider(title: "Paper white", value: $model.settings.paperWhite, range: 80...500,
                              format: { String(format: "%.0f nits", $0) })
                LabeledSlider(title: "Highlights", value: $model.settings.highlightStrength, range: 0...1, format: percent)
                Toggle("Broadcast curve (BT.2446a)", isOn: $model.settings.broadcast)
            }
        }
    }

    private var footer: some View {
        HStack(spacing: 12) {
            Button {
                model.screenshot()
            } label: {
                Label("Screenshot", systemImage: "camera")
            }
            .disabled(model.running == nil)
            .help("Saves the original and the AnyHDR version (⌃⌥P)")
            Spacer()
            if model.running != nil {
                Text(String(format: "%.0f fps · %.1f ms delay · GPU %.2f ms",
                            model.stats.fps, model.stats.latencyMs, model.stats.gpuMs))
                    .font(.caption.monospacedDigit())
                    .foregroundStyle(.secondary)
            }
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 12)
    }

    private let percent: (Float) -> String = { String(format: "%.0f %%", $0 * 100) }
}

struct StatusPill: View {
    let running: GameWindow?
    let enabled: Bool
    var body: some View {
        let (text, color): (String, Color) = {
            guard running != nil else { return ("Not running", .secondary) }
            return enabled ? ("Enhancing", .green) : ("Paused", .orange)
        }()
        HStack(spacing: 6) {
            Circle().fill(color).frame(width: 8, height: 8)
            Text(text).font(.caption.weight(.semibold))
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 4)
        .background(Capsule().fill(color.opacity(0.15)))
        .accessibilityElement(children: .combine)
    }
}

struct AppIcon: View {
    let image: NSImage?
    let size: CGFloat
    var body: some View {
        if let image {
            Image(nsImage: image).resizable().frame(width: size, height: size)
        } else {
            Image(systemName: "app").font(.system(size: size * 0.7)).frame(width: size, height: size)
        }
    }
}

struct WindowRow: View {
    let window: GameWindow
    let selected: Bool
    var body: some View {
        HStack(spacing: 10) {
            AppIcon(image: window.icon, size: 28)
            VStack(alignment: .leading, spacing: 1) {
                Text(window.appName).font(.body.weight(.medium))
                if !window.title.isEmpty {
                    Text(window.title).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
            }
            Spacer()
            if selected {
                Image(systemName: "checkmark.circle.fill").foregroundStyle(.tint)
            }
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 6)
        .background(RoundedRectangle(cornerRadius: 8).fill(selected ? Color.accentColor.opacity(0.15) : Color.clear))
    }
}

struct LabeledSlider: View {
    let title: String
    @Binding var value: Float
    let range: ClosedRange<Float>
    let format: (Float) -> String

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack {
                Text(title)
                Spacer()
                Text(format(value)).foregroundStyle(.secondary).monospacedDigit()
            }
            Slider(value: $value, in: range)
                .labelsHidden()
        }
    }
}
