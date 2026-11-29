# AnyHDR for Mac (experimental)

**What it does on a Mac:** SDR Enhance (a punchier, more "HDR-like" look),
the before/after split and the brightness map. It works with **native Mac
games** and **browser games**, any app window.

**What it doesn't do (yet):** real HDR output. Most MacBooks (including the
13-inch MacBook Pro M1 and all MacBook Airs) have SDR screens. Real HDR on Mac
XDR displays is a later step.

Requirements: macOS 13 Ventura or newer, Apple Silicon or Intel.

## Install

1. Download `AnyHDR-vX.Y.Z-macos.zip` from the
   [release page](https://github.com/mtalha7274/AnyHDR/releases/latest) (or the
   `AnyHDR-macos` CI artefact) and double-click to unzip. Move **AnyHDR.app** to
   *Applications*.
2. The app isn't notarised by Apple yet, so the first launch is blocked:
   - **macOS 15 Sequoia or newer:** open it once (it's blocked), then
     *System Settings → Privacy & Security* → scroll down → **Open Anyway**.
   - **macOS 13–14:** right-click AnyHDR.app → **Open** → **Open**.
   - Or in Terminal: `xattr -dr com.apple.quarantine /Applications/AnyHDR.app`
3. AnyHDR then walks you through setup and won't continue until each step works:
   - **Move to Applications** (only if you opened it from Downloads), one click.
   - **Allow screen recording**, click *Open System Settings*, turn on AnyHDR,
     come back; AnyHDR notices automatically. If it keeps waiting, click
     *Fix it automatically*: it clears a permission left over from an older
     copy of AnyHDR, then you turn AnyHDR on again.
   (AnyHDR only looks at the one window you choose; nothing is saved or sent anywhere.)

## Use

1. Start your game (or open the browser game). **Windowed or macOS full screen
   both work.**
2. In AnyHDR pick the game in the list and press **Start enhancing**
   (or double-click it). Or click into the game and press **⌃⌥H** (Control + Option + H).
   Choose a look (*Subtle*, *Balanced* or *Vivid*) and fine-tune with *Intensity*.
   The ✨ icon in the menu bar controls everything while you play.
3. Click back into the game and play. The converted picture is shown on top of
   the game; clicks and keys go straight to the game.

| Keys | What it does |
|---|---|
| **⌃⌥H** | On / off (or start on the window in front) |
| **⌃⌥S** | Before/after split |
| **⌃⌥D** | Brightness map (how bright each part would be in HDR) |
| **⌃⌥P** | Screenshot: saves the original and the AnyHDR version to *Pictures/AnyHDR* |

**Screenshots:** macOS screenshots (⌘⇧3 / ⌘⇧4) show the *original* game: the
AnyHDR overlay is deliberately hidden from screen capture (otherwise it would
capture itself). Use **⌃⌥P** to save what AnyHDR shows.

Settings are saved automatically.

## Test checklist (MacBook)

- [ ] A native Mac game, windowed: overlay lines up, clicks/keys reach the game.
- [ ] Same game in macOS full screen (green button): overlay still shows.
- [ ] A browser game (Safari and Chrome), windowed and full screen.
- [ ] ⌃⌥S split: left original, right enhanced; Strength 0 = both identical.
- [ ] No stutter: game FPS with AnyHDR on vs off; stats readout FPS ≈ game FPS.
- [ ] Switch to another app: overlay disappears; back to the game: it returns.
- [ ] Resize / move the window: overlay follows.
- [ ] Battery/thermals: Activity Monitor → AnyHDR CPU % during play.
- [ ] 20 minutes of play without problems.

Report with the [feedback template](FEEDBACK_TEMPLATE.md) (Mac model, macOS
version, game, what you saw).

## Known limitations

- SDR Enhance only on Mac for now (no HDR/EDR output yet).
- About 1–2 frames of extra latency (ScreenCaptureKit + overlay).
- Games that take over the whole display at a very high system level (rare on
  modern macOS) may hide the overlay.
- Browsers may slow down a window they think is hidden. The overlay is built
  so macOS should not treat the game as covered; if a browser game stutters
  only with AnyHDR on, tell us. (Chrome workaround: start Chrome with
  `--disable-backgrounding-occluded-windows`.)
- No per-game profiles on Mac yet (one set of settings for everything).
- The app is ad-hoc signed (no Apple Developer ID yet). From v0.2.1 updates
  keep the screen-recording permission; coming from an older build you may
  need *Fix it automatically* once.

## How it works (technical)

`macos/` is a Swift package: ScreenCaptureKit captures the chosen window
(BGRA8, sRGB), a Metal port of the same shader runs the SDR Enhance passes
(⅛-res blur base + main pass), and a borderless click-through window
(`ignoresMouseEvents`, `sharingType = .none`, joins full-screen Spaces) shows the
result. CI (`macos-latest`) compares the Metal output with the Rust CPU
reference (`cargo run -p anyhdr --example mac_vectors`), then builds a universal,
ad-hoc signed `AnyHDR.app`.
