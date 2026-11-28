//! GPU → CPU readback (screenshots and tests only; never in the hot path).

use crate::gpu::{texture_size, Gpu};
use windows::core::{Error, Result};
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;

/// Read a texture as RGBA f32 (supports RGBA16F, RGBA32F, BGRA8, RGBA8, R32F).
pub fn read_rgba_f32(gpu: &Gpu, tex: &ID3D11Texture2D) -> Result<(u32, u32, Vec<[f32; 4]>)> {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe { tex.GetDesc(&mut desc) };
    let (w, h, format) = texture_size(tex);
    desc.Usage = D3D11_USAGE_STAGING;
    desc.BindFlags = 0;
    desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
    desc.MiscFlags = 0;
    let mut staging = None;
    unsafe {
        gpu.device
            .CreateTexture2D(&desc, None, Some(&mut staging))?
    };
    let staging = staging.unwrap();
    let mut out = Vec::with_capacity((w * h) as usize);
    unsafe {
        gpu.context.CopyResource(&staging, tex);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        gpu.context
            .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        let base = m.pData as *const u8;
        for y in 0..h as usize {
            let row = base.add(y * m.RowPitch as usize);
            for x in 0..w as usize {
                let px = match format {
                    DXGI_FORMAT_R16G16B16A16_FLOAT => {
                        let p = row.add(x * 8) as *const u16;
                        let f = |i| half::f16::from_bits(p.add(i).read_unaligned()).to_f32();
                        [f(0), f(1), f(2), f(3)]
                    }
                    DXGI_FORMAT_R32G32B32A32_FLOAT => {
                        let p = row.add(x * 16) as *const f32;
                        [
                            p.read_unaligned(),
                            p.add(1).read_unaligned(),
                            p.add(2).read_unaligned(),
                            p.add(3).read_unaligned(),
                        ]
                    }
                    DXGI_FORMAT_R32_FLOAT => {
                        let v = (row.add(x * 4) as *const f32).read_unaligned();
                        [v, 0.0, 0.0, 1.0]
                    }
                    DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => {
                        let p = row.add(x * 4);
                        let f = |i| *p.add(i) as f32 / 255.0;
                        [f(2), f(1), f(0), f(3)]
                    }
                    DXGI_FORMAT_R8G8B8A8_UNORM => {
                        let p = row.add(x * 4);
                        let f = |i| *p.add(i) as f32 / 255.0;
                        [f(0), f(1), f(2), f(3)]
                    }
                    _ => {
                        gpu.context.Unmap(&staging, 0);
                        return Err(Error::new(E_INVALIDARG, "unsupported readback format"));
                    }
                };
                out.push(px);
            }
        }
        gpu.context.Unmap(&staging, 0);
    }
    Ok((w, h, out))
}

/// Upload helpers for tests: RGBA f32 → RGBA16F bytes, and → BGRA8 bytes.
pub fn to_rgba16f_bytes(px: &[[f32; 4]]) -> Vec<u8> {
    let mut v = Vec::with_capacity(px.len() * 8);
    for p in px {
        for c in p {
            v.extend_from_slice(&half::f16::from_f32(*c).to_bits().to_le_bytes());
        }
    }
    v
}

pub fn to_bgra8_bytes(px: &[[f32; 4]]) -> Vec<u8> {
    let q = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    px.iter()
        .flat_map(|p| [q(p[2]), q(p[1]), q(p[0]), q(p[3])])
        .collect()
}
