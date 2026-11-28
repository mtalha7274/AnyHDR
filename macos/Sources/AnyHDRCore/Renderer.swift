import Metal

public enum RendererError: Error, CustomStringConvertible {
    case noDevice
    case compile(String)
    case pipeline(String)
    public var description: String {
        switch self {
        case .noDevice: return "No Metal device"
        case .compile(let s): return "Metal shader compile failed: \(s)"
        case .pipeline(let s): return "Metal pipeline failed: \(s)"
        }
    }
}

/// The conversion passes (same structure as the Windows ShaderStage):
/// SDR Enhance: ⅛-res luma downsample → blur H → blur V → main pass.
public final class Renderer {
    public let device: MTLDevice
    private let library: MTLLibrary
    private var mainPipelines: [MTLPixelFormat: MTLRenderPipelineState] = [:]
    private let downsample: MTLRenderPipelineState
    private let blurH: MTLRenderPipelineState
    private let blurV: MTLRenderPipelineState
    private var lowA: MTLTexture?
    private var lowB: MTLTexture?
    private let dummy: MTLTexture

    public init(device: MTLDevice) throws {
        self.device = device
        let opts = MTLCompileOptions()
        // Precise maths so the GPU matches the CPU reference.
        if #available(macOS 15.0, *) {
            opts.mathMode = .safe
        } else {
            opts.fastMathEnabled = false
        }
        do {
            library = try device.makeLibrary(source: metalShaderSource, options: opts)
        } catch {
            throw RendererError.compile("\(error)")
        }
        downsample = try Renderer.pipeline(device, library, "ps_downsample", .r32Float)
        blurH = try Renderer.pipeline(device, library, "ps_blur_h", .r32Float)
        blurV = try Renderer.pipeline(device, library, "ps_blur_v", .r32Float)
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .r32Float, width: 1, height: 1, mipmapped: false)
        d.usage = [.shaderRead]
        guard let dummy = device.makeTexture(descriptor: d) else { throw RendererError.noDevice }
        self.dummy = dummy
    }

    private static func pipeline(_ device: MTLDevice, _ lib: MTLLibrary, _ fragment: String,
                                 _ format: MTLPixelFormat) throws -> MTLRenderPipelineState {
        let desc = MTLRenderPipelineDescriptor()
        desc.vertexFunction = lib.makeFunction(name: "vs_fullscreen")
        desc.fragmentFunction = lib.makeFunction(name: fragment)
        desc.colorAttachments[0].pixelFormat = format
        do {
            return try device.makeRenderPipelineState(descriptor: desc)
        } catch {
            throw RendererError.pipeline("\(fragment): \(error)")
        }
    }

    private func mainPipeline(_ format: MTLPixelFormat) throws -> MTLRenderPipelineState {
        if let p = mainPipelines[format] { return p }
        let p = try Renderer.pipeline(device, library, "ps_main", format)
        mainPipelines[format] = p
        return p
    }

    private func ensureLow(_ w: Int, _ h: Int) {
        let lw = (w + 7) / 8, lh = (h + 7) / 8
        if lowA?.width == lw && lowA?.height == lh { return }
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .r32Float, width: lw, height: lh, mipmapped: false)
        d.usage = [.shaderRead, .renderTarget]
        d.storageMode = .private
        lowA = device.makeTexture(descriptor: d)
        lowB = device.makeTexture(descriptor: d)
    }

    private func pass(_ cb: MTLCommandBuffer, _ pso: MTLRenderPipelineState, _ target: MTLTexture,
                      _ words: [UInt32], _ t0: MTLTexture?, _ t1: MTLTexture?) {
        let rp = MTLRenderPassDescriptor()
        rp.colorAttachments[0].texture = target
        rp.colorAttachments[0].loadAction = .dontCare
        rp.colorAttachments[0].storeAction = .store
        guard let enc = cb.makeRenderCommandEncoder(descriptor: rp) else { return }
        enc.setRenderPipelineState(pso)
        var w = words
        enc.setFragmentBytes(&w, length: w.count * 4, index: 0)
        enc.setFragmentTexture(t0 ?? dummy, index: 0)
        enc.setFragmentTexture(t1 ?? dummy, index: 1)
        enc.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        enc.endEncoding()
    }

    /// Encode the conversion of `src` (params.width × params.height) into `dst`.
    public func encode(_ cb: MTLCommandBuffer, src: MTLTexture, dst: MTLTexture, params p: Params) throws {
        let words = p.words()
        var blur: MTLTexture?
        if p.toneMode == Mode.toneSDREnhance && !p.has(Flags.heatmap) {
            ensureLow(Int(p.width), Int(p.height))
            if let a = lowA, let b = lowB {
                pass(cb, downsample, a, words, src, nil)
                pass(cb, blurH, b, words, nil, a)
                pass(cb, blurV, a, words, nil, b)
                blur = a
            }
        }
        pass(cb, try mainPipeline(dst.pixelFormat), dst, words, src, blur)
    }
}
