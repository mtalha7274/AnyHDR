//! D3D11 rendering for AnyHDR: device, runtime-compiled shaders, the conversion
//! stage (`ConversionStage` trait, v1 = `ShaderStage`), overlay swapchain, GPU
//! timing and readback.
#![cfg(windows)]

pub mod gpu;
pub mod readback;
pub mod shaders;
pub mod stage;
pub mod swapchain;
pub mod timing;

pub use gpu::Gpu;
pub use stage::{ConversionStage, ShaderStage};
