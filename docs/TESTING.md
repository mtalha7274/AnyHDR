# Owner test procedure (SDR monitor, RX 6600 then UHD 630)

Everything here works on the iiyama XU2292HS (SDR). HDR *quality* cannot be
judged on it, that's for beta testers, but the heatmap shows the HDR nits.

Get the build: GitHub → Actions → latest green "CI" run on the branch →
artefact **AnyHDR-win64** → unzip. Log file: `%APPDATA%\AnyHDR\logs\anyhdr.log`
(attach it to any report; set env var `ANYHDR_DEBUG=1` for more detail).

Use a game you can run borderless (or Notepad / a browser with a colourful page
for the first steps).

## 0. Benchmark (2 min)

1. `AnyHDR.exe --bench` from a terminal (or a shortcut with that argument).
2. A dialog lists ms/frame for each GPU × {1080p, 1440p} × {HDR Game, HDR Broadcast, SDR Enhance}.
3. Record the numbers. **Pass:** RX 6600 1440p HDR ≤ 0.5 ms; UHD 630 1080p ≤ 1.5 ms.
   If the iGPU isn't listed, it is disabled in the BIOS or has no driver -
   enable "iGPU multi-monitor" in the BIOS and install the Intel driver.

## 1. Window picking

- [ ] List shows the game; **Start** begins conversion (status: "Running on game.exe").
- [ ] **Pick foreground in 3 s** → switch to game → starts after 3 s.
- [ ] With nothing running, `Ctrl+Alt+H` in the focused game starts it.

## 2. Overlay behaviour

- [ ] Overlay exactly covers the game's client area (no offset/1-px gaps). Toggle
      `Ctrl+Alt+H` on/off and compare edges.
- [ ] Clicks and keys reach the game (click-through); the game keeps focus
      (title bar stays active, keyboard works).
- [ ] No taskbar button for the overlay.
- [ ] Move and resize the game window (windowed mode): overlay follows within a frame or two.
- [ ] Minimise the game → overlay disappears; restore → it returns.
- [ ] Alt-Tab to another app → overlay hides (setting `hide_when_unfocused`); back → shows.
- [ ] Close the game → AnyHDR reports "Stopped: the game window was closed".
- [ ] Move the window to a second monitor (if available) → overlay follows; status shows the new display.
- [ ] Take a Win+Shift+S screenshot: the **game** appears, not a black/mirrored overlay
      (WDA_EXCLUDEFROMCAPTURE). Note your Windows build (`winver`).
- [ ] Yellow capture border: hidden on Windows 11; on Windows 10 it is expected, record what you see.

## 3. Does the game keep rendering under a full cover? (brief §4.4)

1. Borderless game with an in-game FPS counter (or RTSS / Adrenalin overlay metrics).
2. Note game FPS with AnyHDR **off** (`Ctrl+Alt+H` toggles the overlay but keeps capturing).
3. Turn AnyHDR on (overlay fully covers the game). Watch the AnyHDR stats readout
   (FPS = captured frames/s) and the game's own counter for 60 s.
4. **Pass:** AnyHDR FPS ≈ game FPS (capped by your 75 Hz display), the picture keeps
   moving, game FPS does not drop to ~0 or to a low "background" rate.
5. Repeat with the game *windowed* and with the game *fullscreen-borderless*.
6. Record: game, mode, FPS off/on, AnyHDR FPS, dropped count. Put the result in
   `docs/DECISIONS.md` (D-016) or send it to me.

## 4. SDR Enhance (what you can actually see)

- [ ] Mode Auto → status says "SDR Enhance (8-bit output; not HDR)".
- [ ] `Ctrl+Alt+S`: left original, right enhanced; divider line visible.
- [ ] Strength 0 → both halves identical. 50 % → subtle. 100 % → clearly stronger,
      no visible halos around high-contrast edges (HUD text over sky), no crushed shadows.
- [ ] Skies/gradients: no new banding (toggle Dither on/off to compare).
- [ ] No flicker or shimmer on a static scene.

## 5. Heatmap

- [ ] `Ctrl+Alt+D` shows false colours. Expected with defaults (paper white 200, peak 400 on
      an SDR display, strength 75 %): dark scenes blue/cyan, mid-tones green (≈100–200 nits),
      the sky/sun/white UI yellow–orange (≈ 300–400 nits, i.e. up to the peak).
- [ ] Set *Mode = HDR* and peak 1000: whites/sun should go orange–red (~700–1000 nits),
      mid-tones stay green. Strength 0 → nothing above ~200 nits (yellow-green max).

## 6. Screenshots

- [ ] `Ctrl+Alt+P` → `Pictures\AnyHDR\<game>_<time>.exr` and `.png` appear within seconds.
- [ ] PNG matches what you saw; EXR opens in an EXR viewer (e.g. tev, GIMP, Krita, Affinity).

## 7. Profiles and hotkeys

- [ ] Change sliders → **Save game profile** → quit → restart → start the same game:
      sliders restored ("profile loaded"). File: `%APPDATA%\AnyHDR\profiles\<game.exe>.json`.
- [ ] Edit `config.json` → `"toggle": "Ctrl+Shift+F9"`, restart → new hotkey works.
- [ ] Hotkey already used by another app → status shows "Hotkey problem".

## 8. Stability and budget

- [ ] 30 minutes of play, then check: no crash, readout GPU ms stays within the bench
      numbers, latency ≈ 1 frame (13–30 ms at 75 Hz), memory of AnyHDR.exe stable
      (Task Manager).

## 9. Repeat key items on the Intel UHD 630

Connect the monitor to the motherboard output, enable the iGPU, run the game on it.
Repeat 0, 2 (alignment, click-through), 4, 8. Note GPU ms.

## 9b. Windows HDR switch (needs an HDR-capable monitor)

- [ ] Windows HDR off, start a game: status says the monitor supports HDR and offers **Turn on HDR**.
- [ ] Click **Turn on HDR**: Windows HDR switches on (screen flickers once); within ~2 s AnyHDR switches to HDR mode.
- [ ] Turn HDR off again, tick **Turn Windows HDR on while enhancing**, start a game: HDR switches on;
      **Stop** or close the game: HDR switches back off. Quit AnyHDR while enhancing: HDR switches back off.
- [ ] HDR already on before starting: AnyHDR leaves it on when you stop (it only undoes what it changed).
- [ ] On an SDR monitor (your iiyama): **Turn on HDR** explains that the display doesn't support HDR.

## 10. Forced HDR mode on the SDR monitor (sanity only)

Mode = HDR on an SDR display → output is scRGB that Windows clips at SDR white;
the image will look flat/clipped. This only checks that nothing crashes.

## Report

For each section: pass/fail, notes, numbers, the log file. That's all I need.
