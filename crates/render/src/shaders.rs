//! Runtime HLSL compilation with D3DCompile (DECISIONS D-004).

use windows::core::{s, Error, Result, PCSTR};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Graphics::Direct3D::Fxc::*;
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D11::*;

pub const COMMON: &str = include_str!("../../../shaders/common.hlsl");
pub const VS: &str = include_str!("../../../shaders/fullscreen_vs.hlsl");
pub const MAIN_PS: &str = include_str!("../../../shaders/main_ps.hlsl");
pub const BLUR_PS: &str = include_str!("../../../shaders/blur_ps.hlsl");

/// Inline `#include "common.hlsl"` (we compile from memory, without ID3DInclude).
pub fn preprocess(src: &str) -> String {
    src.replace("#include \"common.hlsl\"", COMMON)
}

unsafe fn blob_bytes(b: &ID3DBlob) -> &[u8] {
    std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize())
}

/// Compile one entry point; returns bytecode. `target` e.g. "ps_5_0".
pub fn compile(src: &str, entry: &str, target: &str) -> Result<Vec<u8>> {
    let src = preprocess(src);
    let entry_c = format!("{entry}\0");
    let target_c = format!("{target}\0");
    let mut code: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;
    let r = unsafe {
        D3DCompile(
            src.as_ptr() as *const _,
            src.len(),
            s!("anyhdr.hlsl"),
            None,
            None,
            PCSTR(entry_c.as_ptr()),
            PCSTR(target_c.as_ptr()),
            D3DCOMPILE_OPTIMIZATION_LEVEL3 | D3DCOMPILE_WARNINGS_ARE_ERRORS,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    let msg = errors
        .as_ref()
        .map(|e| String::from_utf8_lossy(unsafe { blob_bytes(e) }).into_owned())
        .unwrap_or_default();
    if !msg.trim().is_empty() && r.is_ok() {
        tracing::warn!("shader {entry} compiled with warnings: {msg}");
    }
    if let Err(e) = r {
        tracing::error!("shader {entry} failed: {msg}");
        return Err(Error::new(e.code(), format!("{entry}: {msg}")));
    }
    let code = code.ok_or_else(|| Error::new(E_FAIL, "no bytecode"))?;
    Ok(unsafe { blob_bytes(&code) }.to_vec())
}

pub struct Shaders {
    pub vs: ID3D11VertexShader,
    pub main: ID3D11PixelShader,
    pub downsample: ID3D11PixelShader,
    pub blur_h: ID3D11PixelShader,
    pub blur_v: ID3D11PixelShader,
}

impl Shaders {
    pub fn compile_all(device: &ID3D11Device) -> Result<Self> {
        let t = std::time::Instant::now();
        let ps = |src: &str, entry: &str| -> Result<ID3D11PixelShader> {
            let code = compile(src, entry, "ps_5_0")?;
            let mut s = None;
            unsafe { device.CreatePixelShader(&code, None, Some(&mut s))? };
            Ok(s.unwrap())
        };
        let vs_code = compile(VS, "vs_fullscreen", "vs_5_0")?;
        let mut vs = None;
        unsafe { device.CreateVertexShader(&vs_code, None, Some(&mut vs))? };
        let s = Self {
            vs: vs.unwrap(),
            main: ps(MAIN_PS, "ps_main")?,
            downsample: ps(BLUR_PS, "ps_downsample")?,
            blur_h: ps(BLUR_PS, "ps_blur_h")?,
            blur_v: ps(BLUR_PS, "ps_blur_v")?,
        };
        tracing::info!("shaders compiled in {:?}", t.elapsed());
        Ok(s)
    }
}
