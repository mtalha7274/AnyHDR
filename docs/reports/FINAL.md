# AnyHDR v0.1.0 — final MVP report

## What's done

All five milestones are implemented (details in `M0.md`–`M5.md`):

* Window picking (list, "foreground after N s", toggle hotkey on the focused window).
* WGC capture written directly on windows-rs: FP16 when Windows HDR is on, BGRA8
  otherwise, cursor off, border off where the OS allows it, newest-frame draining,
  resize/minimise/close/monitor change.
* A click-through, topmost, non-activating overlay excluded from capture, with a
  flip-model swapchain (scRGB FP16 for HDR, BGRA8 for SDR Enhance).
* HDR mode: normalise by Windows SDR white, gamma-2.2 fix, black level/gamma,
  saturation, optional wide gamut, "Game" ITM or BT.2446a "Broadcast", hue-preserving,
  dithered.
* SDR Enhance mode for SDR displays.
* Debug tools: nits heatmap, A/B split, an in-overlay stats readout, EXR + PNG
  screenshots, and `--bench`.
* Per-game profiles, rebindable hotkeys, tray icon, settings window, file logging,
  README, BETA kit, owner test procedure, and the portable zip from CI.

**Verified numerically:**
* ~45 unit tests on the colour maths and app logic.
* WARP golden tests in CI: 18 GPU cases against the CPU reference, all inside
  tolerance (FP16: 2e-4 + 0.3 %; UNORM: ≤ 2 LSB).

## What is unverified

1. **HDR visual quality.** The numbers match the reference, but nobody has looked
   at the output on an HDR display. Defaults (threshold 0.7, strength 0.75,
   desaturation 25 % at peak) are educated guesses that beta testers need to tune.
2. **Everything interactive on real Windows.** Overlay alignment, click-through,
   focus behaviour, z-order with the topmost settings window, DPI scaling of the UI,
   border behaviour, and whether games keep rendering at full rate under a full
   cover (TESTING.md §3).
3. **Performance on real GPUs.** Nothing has been measured. Expected to be well
   inside budget (one full-screen pass of ALU work, plus a ⅛-res blur in SDR mode),
   but the 0.5 ms / 1.5 ms targets need `--bench` on the RX 6600 and UHD 630. The
   capture copy is not counted in that figure.
4. **The latency figure** runs from the capture timestamp to the Present call. It
   does not include scan-out.

## Risks (brief §10, updated)

| Risk | Status / mitigation |
|---|---|
| Lossless Scaling adds SDR→HDR (or AMD/Intel ship a driver feature) | Unchanged. Our edge is HDR-specific: tested curves, heatmap, per-game profiles, EXR tooling. Ship the beta early. |
| Exclusive fullscreen unsupported | Documented. The README tells users to use borderless. |
| ~1 frame added latency | Measured and shown live. Market the tool for single-player games. |
| Anti-cheat | No injection. README and BETA warn that online-game compatibility is not guaranteed. |
| HDR quality can't be judged in-house | Numeric tests plus the heatmap. BETA.md and the feedback template target AMD/Intel HDR owners. |
| Layered-window + flip swapchain + HDR on some drivers | Unverified. DirectComposition fallback is planned (D-016) if testers report black or flickering overlays. |
| Game stops rendering when covered | Unverified. Test procedure in TESTING.md §3. If it happens, the fallback is a 1-px "hole" or a DirectComposition overlay. |
| Unsigned exe and SmartScreen | Expected for the beta. A code-signing certificate is needed before any wide release. |
| Project licence undecided | OPEN-1. Owner decision. |
| Tray icon lost after an Explorer restart | Known gap. Handle `TaskbarCreated` in v1.1. |

## Recommended next steps

1. Owner: run TESTING.md §0–§3 first (bench, overlay behaviour, rendering under
   cover). These decide whether the presentation architecture holds.
2. Fix whatever §2–§3 finds, then tag `v0.1.0`. CI publishes the prerelease zip.
3. Recruit 10–20 AMD/Intel HDR testers (OLED especially). Ask them to compare
   against Auto HDR and RenoDX in the same games, and collect EXRs.
4. Tune the defaults (threshold, strength, desaturation, paper white) from their
   reports. Consider a "UI protect" option: a lower expansion for near-white,
   low-saturation flat regions such as HUDs.
5. v1.1: DirectComposition presenter option, `TaskbarCreated` handling, key-capture
   hotkey UI, per-monitor DPI re-layout.
6. Phase 2: HDR10 PQ output (`OUT_PQ2020` and an R10G10B10A2 swapchain). The maths
   is already in `color::transfer`/`gamut`. Then an ONNX/DirectML stage behind
   `ConversionStage`, after licence-checking candidate models.
