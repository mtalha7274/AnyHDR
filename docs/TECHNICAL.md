# AnyHDR — technical reference

Real-time SDR → HDR for games on **any DirectX 11 GPU** (AMD, Intel, NVIDIA) on
Windows 10 2004+ / Windows 11. AnyHDR captures the game window with
Windows.Graphics.Capture (no injection, no hooks), converts each frame on the GPU
and shows it in a click-through overlay on top of the game.

> **Beta software.** HDR picture quality has only been verified numerically
> (GPU output matches the CPU reference within tolerance). It has not yet been
> judged by eye on an HDR display. Please help: see [BETA.md](../BETA.md).

## Modes

* **HDR** (display is HDR and Windows HDR is on): inverse tone mapping to an
  scRGB FP16 overlay. Mid-tones stay at your paper-white level; only highlights
  expand towards your display's peak.
  * *Game* curve (default) — AnyHDR's own highlight expansion.
  * *Broadcast* curve — ITU-R BT.2446 Method A (inverse), blended by highlight strength.
* **SDR Enhance** (SDR display): an "HDR-like" look in 8-bit — gentle local
  contrast, highlight/shadow shaping and saturation. **This is not HDR.**

Auto mode picks HDR when Windows HDR is on for the game's monitor, otherwise SDR Enhance.

## Quick start

1. Run the game **windowed or borderless** (exclusive fullscreen is not supported).
2. Start `AnyHDR.exe`. Either pick the game in the list and press **Start**, press
   **Pick foreground in 3 s** and switch to the game, or press **Ctrl+Alt+H** while
   the game is focused.
3. If you have an HDR monitor: turn on Windows HDR (*Settings → Display → Use HDR*)
   and turn **off Windows Auto HDR** for that game to avoid double conversion.
4. Tune the sliders; **Save game profile** stores them for that executable.

## Hotkeys (rebindable in `%APPDATA%\AnyHDR\config.json`)

| Action | Default |
|---|---|
| Toggle on/off (or start on the focused window) | `Ctrl+Alt+H` |
| A/B split (left original, right converted) | `Ctrl+Alt+S` |
| Nits heatmap | `Ctrl+Alt+D` |
| Screenshot (EXR + PNG) | `Ctrl+Alt+P` |

Hotkey syntax: `Ctrl`, `Alt`, `Shift`, `Win` + one of `A–Z`, `0–9`, `F1–F24`,
`Space`, `Home`, `End`, `PageUp`, `PageDown`, `Insert`, `Delete`, `Pause`. Restart
AnyHDR after editing.

## Sliders

| Slider | Meaning |
|---|---|
| Peak brightness | Highest nits highlights may reach. *Auto* = the display's reported MaxLuminance (EDID, advisory), clamped to 400–2000. |
| Paper white | Nits for SDR mid-tones/UI white. *Auto* = Windows "SDR content brightness". |
| Highlight strength | 0 = no expansion; 100 % = SDR white reaches peak. |
| Highlight threshold | Brightness (fraction of SDR white) where expansion starts. |
| Saturation | Global saturation. |
| Black level / Gamma | Fix raised or crushed blacks; adjust mid-tones. |
| Gamma 2.2 fix | Windows decodes SDR with the piecewise sRGB curve in HDR mode, raising blacks in games graded on 2.2 monitors. On by default. |
| Wide gamut | Optional mild Rec.709 → wider-gamut stretch (HDR only, default off). |
| SDR Enhance strength | Strength of the SDR Enhance look. |

## Debug tools

* **Nits heatmap** — false colour of how bright each pixel *would be in HDR mode*
  (works on SDR monitors too): black < 0.5 · purple 1 · blue 10 · cyan 50 · green 100 ·
  yellow-green 200 · yellow 400 · orange 700 · red 1000 · magenta 2000 · white ≥ 4000 nits.
* **A/B split** — left half untouched, right half converted.
* **Stats readout** — top-left of the overlay: mode, peak/paper white, GPU time of
  the conversion, capture→present latency, fps, dropped frames.
* **Screenshots** — `Pictures\AnyHDR\<game>_<UTC time>.exr` (linear float; HDR mode:
  scRGB, 1.0 = 80 nits; SDR mode: 1.0 = display white) plus a tone-mapped `.png`.
  Screenshots show what you see, including split/heatmap if they are on.
* **`AnyHDR.exe --bench`** — measures the conversion cost on every GPU in the PC at
  1080p and 1440p and writes `%APPDATA%\AnyHDR\bench.txt`.

## Files

`%APPDATA%\AnyHDR\` — `config.json`, `profiles\<game.exe>.json`, `logs\anyhdr.log`, `bench.txt`.

## Known limitations

* Windowed / borderless games only; exclusive fullscreen cannot be captured.
* About one frame of added latency. Intended for single-player games.
* We only see the finished SDR frame, so quality is below per-game HDR mods
  (RenoDX, Special K): UI, bloom and fog are expanded together with the scene.
* Anti-cheat: AnyHDR does not inject into or hook the game, it captures the
  window and draws an overlay. Compatibility with online games' anti-cheat is
  **not guaranteed**.
* The yellow capture border can only be hidden on Windows 11 / build 20348+.
* Before Windows 10 2004 the overlay cannot be excluded from capture and the
  cursor may be captured (AnyHDR warns and continues).
* While the settings window is being dragged, the overlay stops updating (Win32 modal loop).
* SDR Enhance on an HDR-mode desktop uses gamma-2.2 encoding which Windows decodes
  as sRGB — use HDR mode on HDR displays.
* Multi-GPU laptops: AnyHDR renders on the GPU driving the game's monitor; if the
  game renders on the other GPU, Windows copies frames across (extra cost).
* No HDR10 (PQ) output yet (v1 uses scRGB FP16, which Windows composes correctly).
* Games that already output HDR must not be converted again: turn the game's
  own HDR off, or don't use AnyHDR with it (it would treat HDR as SDR).
* DRM-protected video (some cut-scenes, streaming apps) captures as black.
* A game running as administrator may not receive hotkeys or be capturable
  from a non-admin AnyHDR; run both at the same level.
* A window straddling two monitors uses the HDR state of the monitor holding
  most of it.
* Screenshots: a 4K EXR is ~100 MB (uncompressed 32-bit float).

## Privacy and security

* No network access, no telemetry, no auto-update.
* Nothing is injected into the game; no game files or memory are read.
* Captured frames stay on the GPU; they are only read back when you take a screenshot.
* The log (`%APPDATA%\AnyHDR\logs`) contains window titles and exe names of
  converted games; it never leaves your PC unless you attach it to a report.
* The exe loads system DLLs (D3D, DXGI, d3dcompiler) from System32 only
  (`/DEPENDENTLOADFLAG`, `SetDefaultDllDirectories`), so a DLL dropped next to
  it in Downloads is not picked up. Only one instance can run.
* Profiles/config are JSON in your own AppData; values are range-checked on load
  and file names are sanitised.

## Building

```bash
cargo test -p anyhdr-color          # colour maths, runs on Linux too
cargo clippy --target x86_64-pc-windows-msvc --workspace   # type-check Windows code from Linux
```

Real builds and the D3D11 WARP golden tests run on GitHub Actions (`windows-latest`).
See `docs/ARCHITECTURE.md` and `docs/DECISIONS.md`.

"RTX", "NVIDIA" and other trademarks belong to their owners; AnyHDR is not affiliated with them.
