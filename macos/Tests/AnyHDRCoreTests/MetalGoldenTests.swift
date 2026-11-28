import XCTest
import Metal
@testable import AnyHDRCore

/// Metal port vs the Rust CPU reference (vectors from
/// `cargo run -p anyhdr --example mac_vectors -- $ANYHDR_VECTORS`).
final class MetalGoldenTests: XCTestCase {
    struct Case {
        let name: String
        let params: Params
        let width: Int
        let height: Int
        let input: [UInt8]
        let expected: [Float]
        let tolerance: Int
    }

    func loadVectors() throws -> [Case] {
        guard let path = ProcessInfo.processInfo.environment["ANYHDR_VECTORS"] else {
            throw XCTSkip("ANYHDR_VECTORS not set (run the mac_vectors Rust example first)")
        }
        let data = try Data(contentsOf: URL(fileURLWithPath: path))
        var off = 0
        func u32() -> UInt32 {
            let v = data[off..<off + 4].withUnsafeBytes { $0.loadUnaligned(as: UInt32.self) }
            off += 4
            return UInt32(littleEndian: v)
        }
        XCTAssertEqual(String(decoding: data[0..<4], as: UTF8.self), "AHV1")
        off = 4
        let count = Int(u32())
        var cases: [Case] = []
        for _ in 0..<count {
            let n = Int(u32())
            let name = String(decoding: data[off..<off + n], as: UTF8.self)
            off += n
            var words: [UInt32] = []
            for _ in 0..<Params.wordCount { words.append(u32()) }
            let w = Int(u32()), h = Int(u32())
            let input = [UInt8](data[off..<off + w * h * 4])
            off += w * h * 4
            var expected: [Float] = []
            expected.reserveCapacity(w * h * 3)
            for _ in 0..<(w * h * 3) { expected.append(Float(bitPattern: u32())) }
            let tol = Int(u32())
            cases.append(Case(name: name, params: Params(words: words), width: w, height: h,
                              input: input, expected: expected, tolerance: tol))
        }
        return cases
    }

    func testParamsRoundTrip() {
        var p = Params()
        p.sdrStrength = 0.33
        p.setText(["SDR 1.0"])
        XCTAssertEqual(Params(words: p.words()), p)
        XCTAssertEqual(p.words().count * 4, 144)
    }

    func testMetalMatchesRustReference() throws {
        let cases = try loadVectors()
        guard let device = MTLCreateSystemDefaultDevice() else { throw XCTSkip("no Metal device") }
        let renderer = try Renderer(device: device)
        let queue = device.makeCommandQueue()!
        for c in cases {
            let sd = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .rgba8Unorm, width: c.width, height: c.height, mipmapped: false)
            sd.usage = [.shaderRead]
            let src = device.makeTexture(descriptor: sd)!
            c.input.withUnsafeBytes {
                src.replace(region: MTLRegionMake2D(0, 0, c.width, c.height), mipmapLevel: 0,
                            withBytes: $0.baseAddress!, bytesPerRow: c.width * 4)
            }
            let dd = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .rgba8Unorm, width: c.width, height: c.height, mipmapped: false)
            dd.usage = [.renderTarget, .shaderRead]
            dd.storageMode = .shared
            let dst = device.makeTexture(descriptor: dd)!
            let cb = queue.makeCommandBuffer()!
            try renderer.encode(cb, src: src, dst: dst, params: c.params)
            cb.commit()
            cb.waitUntilCompleted()
            XCTAssertNil(cb.error, c.name)
            var out = [UInt8](repeating: 0, count: c.width * c.height * 4)
            out.withUnsafeMutableBytes {
                dst.getBytes($0.baseAddress!, bytesPerRow: c.width * 4,
                             from: MTLRegionMake2D(0, 0, c.width, c.height), mipmapLevel: 0)
            }
            var worst = 0, fails = 0
            for i in 0..<(c.width * c.height) {
                for k in 0..<3 {
                    let e = Int((min(max(c.expected[i * 3 + k], 0), 1) * 255).rounded())
                    let d = abs(Int(out[i * 4 + k]) - e)
                    worst = max(worst, d)
                    if d > c.tolerance { fails += 1 }
                }
            }
            print("\(c.name.padding(toLength: 24, withPad: " ", startingAt: 0)) worst \(worst) LSB (tolerance \(c.tolerance)), \(fails) channel(s) out of tolerance")
            XCTAssertEqual(fails, 0, "\(c.name): Metal differs from the Rust reference")
        }
    }
}
