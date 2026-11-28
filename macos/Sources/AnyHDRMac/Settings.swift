import Foundation
import AnyHDRCore

/// User settings (stored in UserDefaults). The Mac build is SDR Enhance only:
/// MacBooks without an XDR screen cannot show HDR. The peak / paper white /
/// highlight values only feed the brightness map (what HDR mode would do).
struct MacSettings: Codable, Equatable {
    var sdrStrength: Float = 0.5
    var saturation: Float = 1.0
    var blackLevel: Float = 0.0
    var gamma: Float = 1.0
    var dither: Bool = true
    var split: Bool = false
    var heatmap: Bool = false
    var showStats: Bool = true
    var peak: Float = 1000
    var paperWhite: Float = 200
    var highlightStrength: Float = 0.75
    var broadcast: Bool = false

    static let key = "AnyHDRSettings.v1"

    static func load() -> MacSettings {
        guard let d = UserDefaults.standard.data(forKey: key),
              let s = try? JSONDecoder().decode(MacSettings.self, from: d) else { return MacSettings() }
        return s.sanitized()
    }

    func save() {
        if let d = try? JSONEncoder().encode(self) { UserDefaults.standard.set(d, forKey: MacSettings.key) }
    }

    func sanitized() -> MacSettings {
        func c(_ v: Float, _ lo: Float, _ hi: Float, _ d: Float) -> Float { v.isFinite ? min(max(v, lo), hi) : d }
        var s = self
        s.sdrStrength = c(sdrStrength, 0, 1, 0.5)
        s.saturation = c(saturation, 0.5, 1.5, 1)
        s.blackLevel = c(blackLevel, -0.05, 0.1, 0)
        s.gamma = c(gamma, 0.8, 1.2, 1)
        s.peak = c(peak, 400, 2000, 1000)
        s.paperWhite = c(paperWhite, 80, 500, 200)
        s.highlightStrength = c(highlightStrength, 0, 1, 0.75)
        return s
    }

    func params(width: Int, height: Int) -> Params {
        let s = sanitized()
        var p = Params()
        p.inputMode = Mode.inputUnorm
        p.outputMode = Mode.outputUnormG22
        p.toneMode = Mode.toneSDREnhance
        p.sdrStrength = s.sdrStrength
        p.saturation = s.saturation
        p.blackLevel = s.blackLevel
        p.gamma = s.gamma
        p.peak = s.peak
        p.paperWhite = s.paperWhite
        p.strength = s.highlightStrength
        p.splitPos = s.split ? 0.5 : -1
        p.width = UInt32(width)
        p.height = UInt32(height)
        p.set(Flags.dither, s.dither)
        p.set(Flags.heatmap, s.heatmap)
        p.set(Flags.broadcast, s.broadcast)
        return p
    }
}
