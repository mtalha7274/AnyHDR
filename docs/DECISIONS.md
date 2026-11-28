# Decisions log

Each entry: the ambiguity, what was chosen, why. "OPEN" entries need the owner.

## Open questions for the owner

* **OPEN-1 — Project licence.** Licensing is the owner's call (brief §0). The
  crates are marked `publish = false` with no `license` field and cargo-deny
  ignores private crates. Nothing in the code depends on the choice. Pick one
  (e.g. proprietary for a paid Steam release, or MIT/Apache-2.0) before the
  first public binary; the zip currently ships without a licence file.

## Decisions

* **D-001 — WGC via windows-rs directly, not `windows-capture`.** We need the
  FP16 frame pool, our own D3D11 device (the one on the game's adapter), the
  border/cursor flags with graceful fallback, and latest-frame draining on our
  own thread. Writing it on windows-rs is ~300 lines and removes a dependency.
* **D-002 — `windows` crate 0.62.** Latest at the time of writing.
* **D-003 — Plain Win32 UI, no egui.** Settings window = standard controls
  (trackbars, combo boxes, check boxes). No extra GPU context, tiny binary,
  works on the same message loop as the overlay. Tray via `Shell_NotifyIconW`,
  hotkeys via `RegisterHotKey` — no extra crates.
* **D-004 — Shaders compiled at runtime with `D3DCompile`** from HLSL embedded
  with `include_str!`. Reason: shaders can't be compiled on the Linux dev box,
  `d3dcompiler_47.dll` ships with Windows 10/11, and compile time for 4 small
  shaders is ~100 ms. CI compiles them on WARP in every test run, so a syntax
  error cannot reach a release. Linux dev loop syntax-checks them with
  glslang's HLSL front-end (`scripts/check-shaders.sh`). Bytecode caching was not
  needed.
* **D-005 — Max-channel signal for ITM.** Brief allows luminance or max
  channel. Max channel guarantees, together with ratio scaling, that no channel
  exceeds peak, so the "never above peak" property holds by construction and
  saturated highlights don't clip and shift hue.
* **D-006 — "SDR white → paper white" interpretation.** In SDR content the
  brightest values *are* the highlights. We keep everything at or below the
  threshold (default 0.7 of SDR white, max channel) exactly at paper-white
  scaling, and expand only above it: SDR white maps to
  `paper_white · (1 + h·(peak/paper_white − 1))`. With highlight strength 0 the
  curve is the identity and SDR white maps exactly to paper white (tested).
  Default strength 0.75.
* **D-007 — Hue tolerance 5° in Oklab.** Ratio scaling is exactly hue
  preserving; the near-peak desaturation (towards equal-luminance grey, 25 % at
  peak, starting at 75 % of peak) moves Oklab hue by up to ~4° for saturated
  orange at full strength. Tolerance set to 5°.
* **D-008 — Game curve shape:** `f(s) = s + A·u²` above the threshold,
  `u = (s−t)/(1−t)` capped at 1. Simplest C¹, monotonic, convex expansion.
  Over-range input (s > 1, rare in SDR captures) continues with slope 1 and is
  then clamped to peak.
* **D-009 — Broadcast preset = BT.2446a inverse blended with identity.**
  BT.2446a maps SDR 100 % to peak and lifts mid-tones (0.18 → ~76 nits at
  1000-nit peak). To respect the paper-white idea we output
  `lerp(s·paper_white, BT2446a⁻¹(s), strength)`, both monotonic. At strength 1
  it is the pure standard curve (paper white then has no effect below the
  highlights). The inverse is derived algebraically from the published forward
  equations; the spec's 5×10⁻⁴ discontinuity between the linear and quadratic
  segments is resolved by clamping, keeping the inverse monotonic.
* **D-010 — Input dither** (HDR mode) is TPDF ±1 8-bit LSB added in the
  sRGB-encoded domain during the gamma fix (before expansion), skipped for
  exact black. **Output dither** (SDR mode) is TPDF ±1 LSB before UNORM
  quantisation, skipped at 0 and 1. Noise is a deterministic integer hash of
  pixel coordinates (bit-identical in Rust and HLSL), static by default.
* **D-011 — SDR Enhance local contrast** uses a ⅛-resolution perceptual-luma
  base (8×8 box average), 13-tap Gaussian (σ = 2.5 low-res texels ≈ 20 px at
  full res), bilinear upsample, soft-limited detail `d/(1+8|d|)` for halo
  control. Edge-aware filtering was not affordable in the UHD 630 budget
  without measurements; revisit after the owner's numbers.
* **D-012 — Test images are generated procedurally** in the tests (ramps,
  patches, skin tones, a synthetic "game-like" scene with sky gradient, sun,
  foliage and UI text). No third-party screenshots are shipped, avoiding any
  licence question.
* **D-013 — Heatmap always shows HDR-mode nits** computed from the current
  HDR settings, in SDR Enhance mode too, so the owner can study the HDR curve
  on his SDR monitor. Colours are shown at paper-white level.
* **D-014 — scRGB negative values.** The wide-gamut option deliberately
  produces negative scRGB channels (colours outside Rec.709). All other paths
  clamp at 0.
* **D-015 — Single-threaded rendering.** All D3D11 work is on the UI thread;
  the WGC callback only signals an event. Simplest correct threading model for
  the immediate context; the conversion is < 1 ms so the UI stays responsive.
