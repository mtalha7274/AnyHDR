# AnyHDR — Architecture (v1 MVP)

Status: plan written before implementation (M0) and kept up to date as milestones land.
See `DECISIONS.md` for every judgement call and `reports/` for per-milestone reports.

## 1. What the program does

```
 game window (HWND)
      │  Windows.Graphics.Capture (no injection)
      ▼
 WGC frame pool  ──(FrameArrived: SetEvent only)──►  main thread wakes
      │  R16G16B16A16_FLOAT when Windows HDR is on, B8G8R8A8_UNORM otherwise
      ▼
 CopySubresourceRegion (crop to client area) ─► persistent "source" texture
      │
      ▼
 ConversionStage (trait)            ← v1: shader passes below; v2: ONNX/DirectML
   [SDR Enhance only] luma ¼-res downsample → 9-tap blur H → blur V
   main full-screen pixel shader:
      decode/normalise → gamma-2.2 fix → black level/gamma → saturation
      → (wide gamut) → ITM (Game | Broadcast) or SDR Enhance
      → heatmap / A-B split / stats text → dither → encode
      ▼
 overlay swapchain (flip-discard, HWND)  ─► DWM ─► display
   HDR:  R16G16B16A16_FLOAT + DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709 (scRGB)
   SDR:  B8G8R8A8_UNORM     + DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709
```

The overlay is a borderless popup exactly on top of the game's client rect,
`WS_EX_TOPMOST|WS_EX_LAYERED|WS_EX_TRANSPARENT|WS_EX_NOACTIVATE|WS_EX_TOOLWINDOW`,
alpha 255 via `SetLayeredWindowAttributes`, and `WDA_EXCLUDEFROMCAPTURE`.
Mouse input passes through to the game; the overlay never gets focus.

## 2. Crates

| crate | platform | contents |
|---|---|---|
| `crates/color` (`anyhdr-color`) | any | Pure-Rust colour maths: sRGB / gamma 2.2 / PQ transfer functions, Rec.709/2020 matrices, Oklab (tests only), ITM "Game" curve, BT.2446 Method A inverse ("Broadcast"), SDR Enhance maths, heatmap palette, deterministic dither, the GPU constant-buffer layout (`GpuParams`), and a **full CPU reference of the main shader** (`reference::shade_pixel`, `reference::run_sdr_blur`). No Windows dependencies; tested on Linux and Windows. |
| `crates/display` (`anyhdr-display`) | Windows | DXGI output lookup for an `HMONITOR`, `IDXGIOutput6::GetDesc1` (HDR active, Max/MaxFullFrame luminance), `DISPLAYCONFIG_SDR_WHITE_LEVEL`, Windows build number. Compiles to an empty crate elsewhere. |
| `crates/capture` (`anyhdr-capture`) | Windows | WGC session written directly on windows-rs: item from HWND, free-threaded frame pool (FP16 or BGRA8), cursor/border flags (best effort), resize detection, closed detection, latest-frame draining (drop stale). |
| `crates/render` (`anyhdr-render`) | Windows | D3D11 device (hardware on the game's adapter, or WARP), runtime HLSL compilation (`D3DCompile`, embedded sources), `ConversionStage` trait + `ShaderStage` impl, overlay swapchain management, GPU timestamp timing, readback for screenshots. WARP golden tests live in `crates/render/tests`. |
| `crates/app` (`anyhdr`) | lib: any, bin: Windows | Settings model, profiles (JSON in `%APPDATA%\AnyHDR\`), hotkey parsing, screenshot encoding (EXR + PNG) — all cross-platform and unit tested. Windows-only: message loop, overlay window, settings window (plain Win32 controls), tray icon, `RegisterHotKey`, window picker, logging setup. |

`shaders/` holds the HLSL (embedded with `include_str!`). `tests/images/` holds
synthetic/CC0 test images (generated procedurally in tests; see DECISIONS D-012).

## 3. Threads and frame pacing

* **Main thread** owns all D3D11 immediate-context work and all windows (one
  Win32 message loop). It sleeps in `MsgWaitForMultipleObjectsEx` on
  `[frame_event]` + window messages, with a 16 ms timeout (overlay alignment
  polling, stats).
* **WGC callback thread** (free-threaded frame pool): the `FrameArrived` handler
  only calls `SetEvent(frame_event)`. It never blocks and never touches D3D.
* On wake: wait (≤ 1 refresh) on the swapchain's frame-latency waitable object
  (max latency 1), drain `TryGetNextFrame` keeping only the newest frame (stale
  frames are dropped, never queued), copy, convert, `Present(1, 0)`.
* When a setting changes without a new frame, the persistent source texture is
  re-converted so sliders respond instantly.

Latency readout = QPC at `Present` return − `Direct3D11CaptureFrame.SystemRelativeTime`
(capture timestamp → present call; excludes scan-out). GPU time = D3D11 timestamp
queries around the conversion passes, read back non-blockingly a few frames later.
Both are shown in a small bitmap-font readout drawn by the shader (top-left) and in
the settings window.

## 4. Colour pipeline (normative maths lives in `crates/color`)

Units: "normalised SDR linear" `x` where 1.0 = SDR white. Output nits `n`.
scRGB value = `n / 80`.

1. **Decode / normalise**
   * HDR capture (FP16 scRGB): `x = c / (sdr_white_nits / 80)`.
   * SDR capture (BGRA8, sRGB-encoded bytes `e`): `x = e^2.2` (display-referred;
     SDR monitors are ~2.2 and games are graded on them).
2. **Gamma fix** (HDR capture only, default on): Windows decoded with piecewise
   sRGB; undo with `e = srgb_encode(x)`, then `x = e^2.2`. TPDF dither of ±1
   8-bit LSB is injected in the encoded domain here (debanding the 8-bit source
   before expansion).
3. **Black level / gamma**: `x = max(x − b, 0) / (1 − b)`, then `x^γ`.
4. **Saturation** around Rec.709 luminance, clamped ≥ 0.
5. **Wide gamut** (default 0/off, HDR only): `lerp(x, M_P3→709 · x, amount)`.
6. **Tone stage**
   * HDR "Game" ITM: signal `s = max(r,g,b)`; `f(s) = s` for `s ≤ t`; for `s > t`,
     `u = min((s−t)/(1−t), 1)`, `f(s) = s + A·u²` with `A = h·(R−1)`,
     `R = peak/paper_white`. C¹ at `t`, monotonic. `rgb *= f(s)/s`
     (hue-preserving), then desaturate towards equal-luminance grey by
     `0.25·smoothstep(0.75, 1, f/R)`, then hue-preserving clamp to `R`.
     Output nits = `rgb · paper_white`.
   * HDR "Broadcast": BT.2446 Method A inverse (derived from the published forward
     equations) applied to the same max-channel signal, re-anchored so its
     near-black slope equals paper white, then blended by highlight strength and
     clamped to peak (details in `color::bt2446a`).
   * SDR Enhance: perceptual luma `v = Y^(1/2.2)`; local contrast
     `v += k·soft(v − blur(v))`; mild toe/shoulder S-curve; saturation boost;
     clamp to [0, 1].
7. **Debug overlays**: heatmap (log-scale false colour of the *HDR-mode* output
   nits — always computed with the HDR parameters, so it is meaningful on an SDR
   monitor), A/B split (left = untouched input), stats text.
8. **Encode**: HDR → scRGB linear `n/80` (FP16). SDR → `x^(1/2.2)` + TPDF dither
   ±1 LSB, written to a UNORM swapchain.

Every step has a Rust function and the HLSL mirrors it line by line. The WARP
golden tests feed synthetic images through the GPU and compare with
`color::reference` (tolerances in `DECISIONS.md`).

## 5. Display detection

`display::query(hmonitor)` → `DisplayInfo { hdr_active, hdr_capable_hint,
max_luminance, max_full_frame_luminance, min_luminance, sdr_white_nits,
adapter_luid, device_name }`. Re-queried on `WM_DISPLAYCHANGE`, on monitor change
of the game window (checked on the alignment timer) and on settings change. Mode
"Auto" picks HDR if `hdr_active`, else SDR Enhance. If the panel reports HDR
capability (`MaxLuminance` > 400 with `BitsPerColor` ≥ 10) while Windows HDR is
off, the settings window shows a hint button that opens `ms-settings:display`.

## 6. Extensibility (Phase 2)

* `render::ConversionStage` trait: `fn convert(&mut self, gpu, src_srv, dst_rtv,
  params)`. An ONNX/DirectML stage can implement it, sharing the D3D11 device
  through DXGI (or via a shared texture to a D3D12 device).
* Output encoding is a shader constant (`OUT_SCRGB`, `OUT_SDR_GAMMA22`); a
  `OUT_PQ2020` mode plus an R10G10B10A2 swapchain will add HDR10 output.

## 7. Testing strategy

1. `cargo test -p anyhdr-color` (Linux + Windows): transfer round trips, ITM
   properties (monotonic, C¹, black→0, identity below threshold, strength 0 =
   SDR white→paper white, never above peak, hue drift in Oklab < tolerance),
   BT.2446a inverse round-trips the forward curve, SDR Enhance identity at
   strength 0, dither statistics.
2. `cargo test -p anyhdr` (Linux + Windows): profile/settings JSON, hotkey
   parsing, EXR/PNG encoding.
3. `cargo test -p anyhdr-render` (Windows CI, WARP): golden tests GPU vs CPU
   reference for each mode and debug view; EXR outputs uploaded as artefacts;
   performance of the shader on WARP is *not* representative and not asserted.
4. Manual: `docs/TESTING.md` (owner) and `BETA.md` (HDR testers).
