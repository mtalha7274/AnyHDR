# AnyHDR for Linux (SteamOS, Bazzite and other distros): early preview

This first Linux release is a command-line tool, `anyhdr-linux`. It sets up
**HDR for SDR games in Game Mode** on SteamOS and Bazzite, checks your
system, and measures your GPU. The desktop overlay app (like the Windows and
Mac versions) comes next; see `docs/LINUX_PLAN.md`.

## Install

1. Download `AnyHDR-vX.Y.Z-linux-x86_64.tar.gz` and unpack it (Desktop Mode on
   a Steam Deck: Dolphin file manager, right-click, Extract).
2. Open a terminal (Konsole) in that folder.
3. Run `./anyhdr-linux doctor`.

Nothing is installed system-wide and nothing needs `sudo`.

## What it does

### `./anyhdr-linux doctor`
Shows your system, your session (Game Mode, Wayland or X11 desktop), whether
gamescope and ScopeBuddy are available, your GPUs, and exactly what to do next.

### `./anyhdr-linux gamemode show`
Prints the HDR settings for gamescope (the screen manager behind Game Mode) and
the Steam launch options to use. Options:

| Option | Meaning | Default |
|---|---|---|
| `--preset subtle / balanced / vivid` | How much highlights pop | balanced |
| `--peak N` | Your screen's peak brightness in nits | 1000 |
| `--paper-white N` | Brightness of normal content in nits | 203 |

### Bazzite (ScopeBuddy): one command per game
```
./anyhdr-linux gamemode apply --appid 271590 --preset vivid --peak 1000
```
* The AppID is the number in the game's Steam store link.
* Then set the game's Steam launch options to `scb -- %command%`.
* Your existing ScopeBuddy settings for that game are kept, and the original
  file is backed up. Undo with `./anyhdr-linux gamemode restore --appid 271590`.

### SteamOS (Steam Deck OLED or an HDR TV)
Turn on HDR in *Steam > Settings > Display*. For per-game settings, use the
launch options printed by `gamemode show`.

### `./anyhdr-linux bench`
Measures how long the AnyHDR conversion takes on your GPU at 800p, 1080p and
1440p.

## Safety
* No injection into games, no `sudo`, no changes to system files.
* The only file it writes is the game's ScopeBuddy config in
  `~/.config/scopebuddy/AppID/`, and only after checking it is safe to edit
  (it refuses unusual or shell-like content and symbolic links).
* No network access, no telemetry.
