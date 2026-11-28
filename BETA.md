# AnyHDR beta — tester guide

Thanks for testing! We especially need **AMD and Intel GPU owners with real HDR
displays** (OLED, mini-LED, HDR600+). The developer only has an SDR monitor, so
your eyes are the HDR quality test.

## Install

1. Download `AnyHDR-vX.Y.Z-win64.exe` (just the program) or `AnyHDR-vX.Y.Z-win64.zip` (program + guides) from the [release page](https://github.com/mtalha7274/AnyHDR/releases/latest)
   (no installer, nothing is written outside `%APPDATA%\AnyHDR`).
2. Windows 10 version 2004 or newer (Windows 11 recommended — the yellow capture
   border can only be hidden there).
3. Turn on Windows HDR: *Settings → System → Display → Use HDR*.
4. Turn **off** Windows Auto HDR (*Settings → System → Display → HDR → Auto HDR*)
   so it doesn't double-convert. If you have NVIDIA RTX HDR, disable it for the game too.
5. Windows SmartScreen may warn because the exe is unsigned: *More info → Run anyway*.

## Use

1. Set the game to **borderless** or **windowed**.
2. Run `AnyHDR.exe`, focus the game and press **Ctrl+Alt+H**
   (or pick it in the list and press **Start**).
3. Check the status line in the AnyHDR window: it should say *Windows HDR ON* and
   show your monitor's peak and SDR white.
4. Try **A/B split** (`Ctrl+Alt+S`), the **heatmap** (`Ctrl+Alt+D`) and both curves.
5. Take screenshots with `Ctrl+Alt+P` (saved to `Pictures\AnyHDR`).
6. Run `AnyHDR.exe --bench` once and attach `%APPDATA%\AnyHDR\bench.txt`.

## What we want to know

Fill in [docs/FEEDBACK_TEMPLATE.md](docs/FEEDBACK_TEMPLATE.md) (included in the zip).
Most valuable: side-by-side impressions vs. Auto HDR / RTX HDR / RenoDX, highlight
and black-level behaviour, UI brightness, banding, and any crashes (attach the log).

## Safety notes

* AnyHDR never injects into or modifies the game. It captures the window and
  draws an overlay. Even so, **don't use it with online games that have
  anti-cheat** during the beta — compatibility is not guaranteed.
* Expect about one frame of extra latency.

## Where to post

GitHub issues on the AnyHDR repository, or the beta threads on r/OLED_Gaming,
r/Radeon, r/AMDHelp and r/HDR.
