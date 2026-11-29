# AnyHDR — UI, UX and user-journey plan

Goal: a gamer who has never heard of HDR gets from "downloaded" to "my game
looks better" in under a minute, can't get stuck on a setup step, and never has
to understand nits, gamma or tone curves unless they want to.

## Principles

1. **One screen, one job, one primary button.** Every screen has exactly one
   prominent action; everything else is secondary.
2. **Gated setup.** Required steps (move to Applications, screen-recording
   permission) block progress until they are actually done — verified by the
   app, not assumed. The app detects completion automatically; the user never
   has to guess whether it worked.
3. **Progressive disclosure.** Default view = choose game, on/off, a 3-way look
   preset and one intensity slider. Expert controls live in collapsed
   "Advanced" and "HDR preview" sections.
4. **Presets before sliders.** *Subtle / Balanced / Vivid* cover 90 % of users;
   touching a slider switches the preset to *Custom*.
5. **Always show state.** A status pill (Off / Ready / Running on <game>) and a
   live "it's working" indicator; errors say what to do next, not what failed.
6. **Control without leaving the game.** Global shortcuts and a menu-bar icon.
7. **Recoverable.** Reset to defaults everywhere; troubleshooting next to the
   step that can fail.

## User journey — Mac

```
First launch
  ├─ [Welcome] what it does (3 bullets) ................ "Get started"
  ├─ [Move to Applications]  (only if running from Downloads / translocated)
  │     macOS forgets permissions for apps run from Downloads.
  │     "Move to Applications & reopen"  (required; no skip)
  ├─ [Allow screen recording]  (required; no skip)
  │     1 Open System Settings  2 Turn on AnyHDR  3 Come back
  │     • app triggers the system prompt and registers itself in the list
  │     • polls every second; turns green automatically
  │     • if macOS needs a relaunch: "Reopen AnyHDR" button
  │     • Troubleshooting: AnyHDR not in the list (+ button), toggle on but
  │       still waiting (remove & re-add, or reset command), monthly re-prompt
  └─ [Main]
Every launch: permission re-checked → back to the permission step if lost.

[Main]
  Status pill ── Choose your game (list with app icons, Refresh) ── Start
  Running:  game card · big Enhance switch · Stop
  Look:     Subtle | Balanced | Vivid | Custom · Intensity · Compare before/after
  ▸ Advanced: saturation, black level, gamma, dither, on-screen stats, Reset
  ▸ HDR preview: brightness map + peak / paper white / highlights / curve
  Footer:   Screenshot · shortcut key-caps · live performance line
Menu bar: Enhance on/off · Compare · Brightness map · Screenshot · Open · Quit
```

## User journey — Windows (phase 2, same design)

The Windows settings window is plain Win32 and looks dated. Plan:

* Move the settings UI to **egui** (immediate-mode, MIT/Apache, GPU-drawn,
  modern look, dark theme) on the main thread; move capture + render + overlay
  + hotkeys to a dedicated render thread with its own message loop (Win32
  windows and the D3D11 context stay on one thread; UI ↔ render via channels).
* Same screens: Welcome → (HDR check: "Turn on Windows HDR" step with live
  detection when the monitor is HDR-capable; skippable, because SDR Enhance
  still works) → Main (same cards, presets, collapsible sections).
* Windows needs no capture permission, so there is no gated permission step.
* Tray menu mirrors the macOS menu-bar menu.

Phase 2 starts after the macOS redesign has been tried on a real Mac, so the
design is validated once and then applied to Windows.

## Copy rules

* Say "Enhance", "Look", "Intensity", "Compare". Never "ITM", "scRGB",
  "tone mapping" in the default view.
* SDR displays: "SDR Enhance" — never call it HDR.
* Errors: one sentence of cause + the button that fixes it.

## Done when (acceptance)

* New Mac user, fresh install from the zip: reaches "Running" without reading
  docs; cannot reach Main without a working permission.
* Permission revoked while installed → next launch lands on the permission step.
* Running from Downloads → guided to Applications first.
* Every control has a sensible default; Reset restores them.
