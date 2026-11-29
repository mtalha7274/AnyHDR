# AnyHDR

**Make your games look brighter and more vivid on any graphics card: AMD, Intel or NVIDIA.**

AnyHDR sits on top of your game window and improves the picture in real time. It
doesn't change or mod the game, so it works with almost any game.

![Original vs SDR Enhance](docs/images/sdr-enhance.png)
<sub>Illustration: AnyHDR's own image engine applied to a test scene (not a real game).</sub>

### [⬇ Download AnyHDR for Windows](https://github.com/mtalha7274/AnyHDR/releases/latest)

Get **AnyHDR-v…-win64.exe** from that page (just the program), or the **.zip** (program + guides).

**On SteamOS or Bazzite?** An early Linux preview sets up HDR for SDR games in
Game Mode: get **AnyHDR-v…-linux-x86_64.tar.gz** and see the [Linux guide](docs/LINUX.md).

**On a Mac?** There's an experimental Mac version (SDR Enhance for Mac games and
browser games): get **AnyHDR-v…-macos.zip** from the same page and see the
[Mac guide](docs/MACOS.md).

> **This is a beta.** Please tell us how it looks on your setup. See [BETA.md](BETA.md).

## What it does

| Your monitor | What you get |
|---|---|
| **HDR monitor** (Windows HDR turned on) | **HDR mode**: bright highlights like the sun, lamps, fire and reflections really glow, while the rest of the picture stays as the game intended. |
| **Normal (SDR) monitor** | **SDR Enhance**: a punchier, more "HDR-like" look with a bit more depth and colour. It isn't real HDR, because normal monitors can't show it. |

AnyHDR picks the right mode automatically.

## What you need

- Windows 10 (version 2004 or newer) or Windows 11
- Any DirectX 11 graphics card
- The game running in **Borderless** or **Windowed** mode (not "Exclusive Fullscreen")

## How to use it

1. [Download **AnyHDR.exe**](https://github.com/mtalha7274/AnyHDR/releases/latest) and run it (no install needed).
   If Windows warns you, click *More info → Run anyway*. The app isn't signed yet.
2. Start your game in **Borderless** mode.
3. While in the game, press **Ctrl + Alt + H**. That's it.
4. Press **Ctrl + Alt + S** to see before/after side by side.
5. Like your settings? Click **Save game profile** in the AnyHDR window, and they'll be
   used automatically next time.

**Have an HDR monitor?** Windows HDR needs to be on. If it's off, AnyHDR tells you and
offers a **Turn on HDR** button (or press **Win + Alt + B** on Windows 11, or go to
*Settings > System > Display > Use HDR*). Tick **"Turn Windows HDR on while enhancing"**
if you'd like AnyHDR to switch HDR on for your game and back off afterwards.
Also turn **off** Windows *Auto HDR* for that game, so the picture isn't converted twice.

## Keyboard shortcuts

| Keys | What it does |
|---|---|
| **Ctrl + Alt + H** | Turn AnyHDR on or off |
| **Ctrl + Alt + S** | Before/after split screen |
| **Ctrl + Alt + D** | Brightness map (see below) |
| **Ctrl + Alt + P** | Save a screenshot (in *Pictures\AnyHDR*) |

## The main settings

- **Peak brightness**: how bright the brightest highlights may get. Leave on *Auto*.
- **Paper white**: how bright normal scenes and menus are. Leave on *Auto*, or lower it if the picture feels too bright.
- **Highlight strength**: how much highlights pop. Lower it if the HUD or menus are too bright.
- **Saturation**: more or less colour.
- **SDR Enhance strength**: how strong the effect is on a normal monitor.
- **Reset** brings everything back to the defaults.

## Brightness map

Press **Ctrl + Alt + D** to see how bright each part of the picture would be in HDR. It
works on any monitor. Blue is dark, green is normal brightness, and yellow to red are
bright highlights.

![Brightness map](docs/images/brightness-map.png)
![Brightness legend, in nits](docs/images/brightness-legend.png)

## Good to know

- It adds a tiny delay (about one frame), so it's best for single-player games.
- **Online games:** AnyHDR doesn't touch the game, but anti-cheat systems are
  unpredictable. Use it with online/competitive games at your own risk.
- If a game already has its own HDR option, use that instead of AnyHDR.
- AnyHDR works offline: no internet, no tracking. Settings live in `%APPDATA%\AnyHDR`.

## Problems?

- **Nothing happens when I press Ctrl + Alt + H.** Click the game first so it's focused. Another app may be using
  the same shortcut, and the AnyHDR window will tell you if so.
- **The picture is too bright or washed out.** Lower *Highlight strength* or *Paper white*, or press **Reset**.
- **The game isn't detected.** Switch it to Borderless mode.

Please report anything odd with the [feedback template](docs/FEEDBACK_TEMPLATE.md).
Developers: see the [technical reference](docs/TECHNICAL.md).

<sub>"RTX", "NVIDIA", "AMD" and "Intel" are trademarks of their owners. AnyHDR is not affiliated with them.</sub>
