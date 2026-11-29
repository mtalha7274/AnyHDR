#!/usr/bin/env bash
# Compile the HLSL shaders (the same files Windows compiles with D3DCompile) to
# SPIR-V for the Linux Vulkan renderer. Output is committed in shaders/spirv/;
# CI recompiles before testing so tests always run the current HLSL.
#   bindings: t0,t1 -> 0,1   s0 -> 8   b0 -> 16   (descriptor set 0)
set -euo pipefail
cd "$(dirname "$0")/../shaders"
mkdir -p spirv
compile() { # stage entry file out
  glslangValidator -D -V -S "$1" -e "$2" --hlsl-offsets \
    --shift-texture-binding 0 --shift-sampler-binding 8 --shift-UBO-binding 16 \
    -o "spirv/$4.spv" "$3" >/dev/null
  echo "ok  spirv/$4.spv ($2)"
}
compile vert vs_fullscreen fullscreen_vs.hlsl vs
compile frag ps_main main_ps.hlsl main
compile frag ps_downsample blur_ps.hlsl down
compile frag ps_blur_h blur_ps.hlsl blur_h
compile frag ps_blur_v blur_ps.hlsl blur_v
