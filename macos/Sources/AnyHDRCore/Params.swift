// Shader constants, laid out exactly like color::params::GpuParams (144 bytes,
// 36 little-endian 32-bit words) and `struct Params` in the Metal source.

public enum Mode {
    public static let inputScRGB: UInt32 = 0
    public static let inputUnorm: UInt32 = 1
    public static let outputScRGB: UInt32 = 0
    public static let outputUnormG22: UInt32 = 1
    public static let outputLinear: UInt32 = 2
    public static let toneHDR: UInt32 = 0
    public static let toneSDREnhance: UInt32 = 1
    public static let tonePassthrough: UInt32 = 2
}

public struct Flags {
    public static let gammaFix: UInt32 = 1
    public static let dither: UInt32 = 2
    public static let text: UInt32 = 4
    public static let broadcast: UInt32 = 8
    public static let heatmap: UInt32 = 16
}

public struct Params: Equatable {
    public var sdrWhiteScale: Float = 2.5
    public var paperWhite: Float = 200
    public var peak: Float = 1000
    public var threshold: Float = 0.7
    public var strength: Float = 0.75
    public var saturation: Float = 1
    public var blackLevel: Float = 0
    public var gamma: Float = 1
    public var wideGamut: Float = 0
    public var sdrStrength: Float = 0.5
    public var splitPos: Float = -1
    public var pad0: Float = 0
    public var inputMode: UInt32 = Mode.inputUnorm
    public var outputMode: UInt32 = Mode.outputUnormG22
    public var toneMode: UInt32 = Mode.toneSDREnhance
    public var flags: UInt32 = 0
    public var width: UInt32 = 0
    public var height: UInt32 = 0
    public var frameSeed: UInt32 = 0
    public var textDims: UInt32 = 0
    public var text: [UInt32] = Array(repeating: 0, count: 16)

    public init() {}

    public static let wordCount = 36

    public func words() -> [UInt32] {
        var w: [UInt32] = [
            sdrWhiteScale, paperWhite, peak, threshold,
            strength, saturation, blackLevel, gamma,
            wideGamut, sdrStrength, splitPos, pad0,
        ].map { $0.bitPattern }
        w += [inputMode, outputMode, toneMode, flags, width, height, frameSeed, textDims]
        w += text.count == 16 ? text : Array(repeating: 0, count: 16)
        return w
    }

    public init(words w: [UInt32]) {
        precondition(w.count == Params.wordCount)
        let f = { (i: Int) in Float(bitPattern: w[i]) }
        sdrWhiteScale = f(0); paperWhite = f(1); peak = f(2); threshold = f(3)
        strength = f(4); saturation = f(5); blackLevel = f(6); gamma = f(7)
        wideGamut = f(8); sdrStrength = f(9); splitPos = f(10); pad0 = f(11)
        inputMode = w[12]; outputMode = w[13]; toneMode = w[14]; flags = w[15]
        width = w[16]; height = w[17]; frameSeed = w[18]; textDims = w[19]
        text = Array(w[20..<36])
    }

    public func has(_ flag: UInt32) -> Bool { flags & flag != 0 }

    public mutating func set(_ flag: UInt32, _ on: Bool) {
        if on { flags |= flag } else { flags &= ~flag }
    }

    /// Stats readout text (same 3×5 font as Windows; see color::font).
    public mutating func setText(_ lines: [String]) {
        let (packed, cols, rows) = Font.pack(lines)
        text = packed
        textDims = cols | (rows << 16)
        set(Flags.text, !lines.isEmpty)
    }
}

public enum Font {
    /// Glyph order; must equal color::font::CHARS.
    public static let chars = Array(" 0123456789.:ABCDEFGHIKLMNOPRSTUVWXY%-/")
    public static let maxChars = 64

    public static func glyphIndex(_ c: Character) -> UInt32 {
        let u = Character(c.uppercased())
        return UInt32(chars.firstIndex(of: u) ?? 0)
    }

    public static func pack(_ lines: [String]) -> ([UInt32], UInt32, UInt32) {
        let cols = min(max(lines.map { $0.count }.max() ?? 0, 1), maxChars)
        let rows = min(max(lines.count, 1), maxChars / cols)
        var bytes = [UInt32](repeating: 0, count: maxChars)
        for (r, line) in lines.prefix(rows).enumerated() {
            for (c, ch) in line.prefix(cols).enumerated() {
                bytes[r * cols + c] = glyphIndex(ch)
            }
        }
        var packed = [UInt32](repeating: 0, count: 16)
        for (i, b) in bytes.enumerated() {
            packed[i / 4] |= b << UInt32((i % 4) * 8)
        }
        return (packed, UInt32(cols), UInt32(rows))
    }
}
