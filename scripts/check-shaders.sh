#!/usr/bin/env bash
# Syntax/type-check the HLSL with glslang's HLSL front-end (Linux dev loop).
# The authoritative compile is D3DCompile (SM 5.0) in the Windows WARP tests.
set -euo pipefail
cd "$(dirname "$0")/../shaders"
check() { glslangValidator -D -V -S "$1" -e "$2" --hlsl-iomap -o /dev/null "$3" >/dev/null || { glslangValidator -D -V -S "$1" -e "$2" -o /dev/null "$3"; exit 1; }; echo "ok  $3:$2"; }
check vert vs_fullscreen fullscreen_vs.hlsl
check frag ps_main main_ps.hlsl
check frag ps_downsample blur_ps.hlsl
check frag ps_blur_h blur_ps.hlsl
check frag ps_blur_v blur_ps.hlsl
