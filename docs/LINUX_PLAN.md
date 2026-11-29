# AnyHDR for Linux (SteamOS, Bazzite and other gaming distros): plan

Status (v0.3 preview): **L1 done** (Vulkan renderer, golden tests on lavapipe in CI), **L4 done** (Game Mode helper `anyhdr-linux gamemode` with ScopeBuddy support, `doctor`, `bench`), Linux packaged in CI and releases as a tarball. **Not built yet:** L0 spikes (need SteamOS/Bazzite hardware), L2/L3 desktop overlay (portal capture, layer-shell, HDR presentation), L5 Flatpak, L6. Facts marked **(verify)** come from
community reports and must be confirmed in a spike before we depend on them.

## 1. Decision in one paragraph

Build **one Linux port**, shipped as **one Flatpak**, that works on SteamOS,
Bazzite and other desktops. Gaming distros have two very different modes, so the
port has two parts:

| Part | Where | How it works |
|---|---|---|
| **A. Desktop app** | Desktop mode (KDE Plasma on Wayland) | Same idea as Windows/Mac: capture the game window, convert on the GPU, show it in a click-through overlay. |
| **B. Game Mode helper** | Game mode (gamescope session, where most people play) | Overlays are impossible there, so AnyHDR configures **gamescope's own** SDR to HDR conversion (inverse tone mapping) per game, and later runs our shader inside gamescope. |

Same binary, different behaviour detected at runtime. No separate SteamOS and
Bazzite builds.

## 2. Platform facts that drive the design

| | SteamOS 3 | Bazzite |
|---|---|---|
| Base | Arch-based, **read-only root**, A/B updates | Fedora Atomic, **read-only root**, image updates |
| Desktop mode | KDE Plasma | KDE Plasma (default) or GNOME variant |
| Game mode | Steam inside **gamescope** session | Steam inside **gamescope-session-plus** (`-deck` images) |
| HDR hardware | Steam Deck OLED (HDR), Deck LCD (SDR), docked TVs | Any PC/handheld; HDR monitors and TVs |
| App install | Flatpak (Discover / Flathub) | Flatpak (Bazaar / Flathub), `ujust` helpers |
| Gamescope tweaks | Session args set by Valve's scripts; HDR env forced only on Deck OLED hardware **(verify)** | Session config in `~/.config/environment.d/` **(verify)**; per-game **ScopeBuddy** configs |

Key facts:
* gamescope already has SDR to HDR conversion: `--hdr-enabled`,
  `--hdr-itm-enable`, `--hdr-itm-sdr-nits`, `--hdr-itm-target-nits`,
  `--hdr-sdr-content-nits`. Users report mixed results and that Steam's global
  "SDR content brightness" slider can override per-game values **(verify)**.
* On Wayland an app **cannot** see other windows' positions, cannot place
  itself over another app's window, and cannot capture the screen without the
  user's consent through the desktop portal. This is good for security and is
  the main engineering constraint.
* Read-only system: AnyHDR must never need root, never modify system files and
  never ask users to disable read-only mode.

## 3. Part A: desktop app

### 3.1 Architecture

```
game window ──(xdg-desktop-portal ScreenCast, user consent, restore token)──► PipeWire stream
   DMA-BUF (zero copy)  │  fallback: shared memory copy
                        ▼
           Vulkan (ash): same HLSL shaders compiled to SPIR-V with glslang
           (already used in CI), same CPU reference, same golden tests (lavapipe)
                        ▼
    overlay = wlr-layer-shell surface on the game's monitor (overlay layer,
    empty input region = click-through, no keyboard focus), Vulkan swapchain
    with HDR colour space via the Wayland colour-management protocol
```

| Piece | Choice | Why |
|---|---|---|
| Core maths | `crates/color` (shared) | Already tested; one source of truth on all OSes |
| Shaders | Existing HLSL → SPIR-V (glslang, build time) | No third shader copy; CI already validates these files with glslang |
| GPU API | Vulkan via `ash` | Full control of swapchain colour space and DMA-BUF import (same reason we avoided wgpu on Windows) |
| Capture | `ashpd` (portal) + `pipewire` crates | The only sanctioned capture path on Wayland; works on KDE and GNOME |
| Overlay | `wlr-layer-shell` (KWin supports it) | Only way to get an always-on-top, click-through surface on Wayland |
| UI | egui (shared with the Windows redesign, phase 2) | One UI codebase for Windows + Linux; Mac stays SwiftUI |
| Tray | StatusNotifierItem (`ksni`, licence check) | KDE native |
| Hotkeys | xdg-desktop-portal **GlobalShortcuts** | Wayland has no other global hotkey API; user approves the keys once |
| Packaging | Flatpak (Flathub), plus tarball for other distros | Only realistic install path on immutable distros |

### 3.2 The overlay positioning gap (biggest risk)

Wayland gives us the game's **pixels** (portal) but not its **position**.

| Game window state | Plan | Support |
|---|---|---|
| Fullscreen / borderless on a monitor (how most people play) | Overlay covers that whole output; no position needed | **Supported (MVP)** |
| Windowed, KDE Plasma | Small bundled **KWin script** reports the game window's geometry over D-Bus; overlay uses layer-shell margins to match | **Phase 2**, KDE only |
| Windowed, GNOME | GNOME has no layer-shell and no geometry API | **Not supported**; app says so and suggests fullscreen |
| X11 session (old SteamOS desktop mode, some setups) | No HDR on X11 at all | **SDR Enhance only, later**, via override-redirect window + XShape click-through |

### 3.3 HDR on the Linux desktop

* HDR needs **KDE Plasma 6 on Wayland** (or GNOME 48+) with HDR turned on in
  display settings, plus Mesa with Wayland colour-management WSI support
  **(verify versions)**.
* Detection: read the output's image description (luminance, primaries) from
  the colour-management protocol; fall back to "SDR" when unavailable.
* Paper white: from the compositor's reference/SDR luminance; user override.
* If HDR is unavailable, the app runs **SDR Enhance** automatically (same as
  Windows/Mac) and never calls it HDR.

### 3.4 User journey (desktop)

Same principles as `docs/UX_PLAN.md`: one job per screen, gated required steps,
automatic detection, presets first.

1. **Welcome** (what it does, three lines).
2. **Choose your game**: explain first ("Linux will ask which window AnyHDR may
   see"), then open the portal picker. Store the portal **restore token** so it
   is asked only once per game. If the user cancels: stay on this step with a
   clear "Choose again" button.
3. **Shortcuts** (optional, skippable): ask the GlobalShortcuts portal to
   register ⌃⌥H / ⌃⌥S / ⌃⌥D / ⌃⌥P; show what the user approved.
4. **Main**: same cards as Mac: status pill, game, Enhance switch, Subtle /
   Balanced / Vivid, Intensity, Compare, Advanced, HDR preview, Screenshot.
5. If the game is windowed on GNOME: a clear message ("Switch the game to
   fullscreen or borderless"), not a broken overlay.

## 4. Part B: Game Mode helper

### 4.1 Options

| Option | What | Effort | Risk |
|---|---|---|---|
| **B1. Configure gamescope's built-in ITM** | AnyHDR (in desktop mode) writes per-game settings and gives one-click or copy-paste launch options | Small | Depends on how each distro lets users pass gamescope args; Steam's global SDR brightness may override **(verify)** |
| **B2. Our shader inside gamescope** | gamescope can run a **ReShade FX** effect (`--reshade-effect`); port our conversion to one `.fx` file | Medium | Must verify where the effect sits in gamescope's colour pipeline (before or after HDR conversion) **(verify)** |
| **B3. Upstream** | Contribute tunable ITM parameters or our curve to gamescope (BSD-2) | Large, slow | Valve review; best long-term result for everyone |

Plan: ship **B1** first, spike **B2** in parallel, discuss **B3** after.

### 4.2 B1 details per distro

| Distro | Mechanism | AnyHDR does |
|---|---|---|
| Bazzite | ScopeBuddy per-game config files (user space) **(verify format)** | Writes/updates the game's ScopeBuddy config with `--hdr-enabled --hdr-itm-enable --hdr-itm-sdr-nits N --hdr-itm-target-nits M`; shows the Steam launch option `scb -- %command%` to paste |
| SteamOS | Session args are Valve's; no supported per-user override **(verify)** | Shows step-by-step: enable HDR in Steam display settings (Deck OLED / HDR TV); offers launch options for per-game ITM if the session honours them; never edits system files |
| Other distros with gamescope sessions | Same as Bazzite where ScopeBuddy exists, else launch options text | Same |

Rules:
* **Never edit Steam's own config files** (`localconfig.vdf`): Steam rewrites
  them while running and corruption breaks users' libraries. We generate the
  launch-option text and the user pastes it (one Copy button).
* Values come from the same presets (Subtle / Balanced / Vivid) mapped to
  gamescope's nits parameters, with the display's peak from EDID when known.
* A "Restore" button removes everything AnyHDR wrote.

## 5. Edge cases

| Case | Handling |
|---|---|
| Steam Deck LCD (SDR panel) | SDR Enhance only; Game Mode helper explains HDR needs an HDR screen or TV |
| Steam Deck OLED | HDR via gamescope (Game mode); desktop app works in Desktop mode |
| Deck docked to an HDR TV | Detect the active output; HDR settings per output |
| Game mode active when AnyHDR is launched | Detect `XDG_SESSION_DESKTOP=gamescope` / gamescope env; show the Game Mode helper instead of the overlay UI |
| X11 desktop session | No HDR; SDR Enhance later; clear message |
| GNOME | Fullscreen games only for the overlay; message for windowed games |
| NVIDIA proprietary driver | gamescope HDR reported flaky at high modes **(verify)**; DMA-BUF modifiers may differ → SHM fallback; flag as "experimental" |
| Intel / older AMD | Budget check with the bench mode; SHM fallback |
| Portal picker cancelled or token expired | Back to "Choose your game" with explanation; never crash or loop |
| Game restarts (new window) | Stream ends → status "Game closed"; one click to choose again (token restores selection when possible) |
| Suspend / resume | PipeWire stream lost → reconnect automatically once, else back to picker |
| Fractional scaling, multi-monitor, moving between outputs | Overlay follows the output of the captured surface; pixel sizes from the stream, not from guesses |
| VRR / high refresh | Present on new frames only; drop stale frames (same as Windows) |
| Compositor direct scanout | An overlay disables direct scanout for the game; measure cost, mention in docs |
| HDR game already | Detect HDR-tagged streams; refuse to double-convert |
| Protected / DRM content | Capture is black; message |
| Proton + anti-cheat games | We never inject; same disclaimer as Windows |
| MangoHud / Steam overlay | They draw inside the game image, so they get converted too; document |
| Battery / thermals (handhelds) | Budget: ≤ 1 ms per frame at 800p on Deck APU; a battery-saver preset (lower internal resolution for the blur pass) |
| Flatpak missing portal backend | Detect and show which package is missing (`xdg-desktop-portal-kde` / `-gnome`) |
| Screenshots | Saved via the portal or to `~/Pictures/AnyHDR` (Flatpak `xdg-pictures` permission only) |

## 6. Security

**Principles: no injection, least privilege, user consent for every capture,
nothing privileged, nothing leaves the machine.**

| Area | Rule |
|---|---|
| Injection | No `LD_PRELOAD`, no Vulkan layer inside games (vkBasalt-style layers load into the game process and can trip anti-cheat). Game Mode uses gamescope's documented options only |
| Capture consent | Only via xdg-desktop-portal: the OS asks the user; we never bypass it. Restore tokens are stored in the app's private config with `0600` permissions and can be revoked from the UI |
| Flatpak permissions | `--socket=wayland`, `--device=dri`, `--talk-name=org.freedesktop.portal.*` (implicit), `--filesystem=xdg-pictures/AnyHDR:create`, PipeWire via portal. **No** network (`--unshare=network`), **no** home or host filesystem, **no** `--talk-name=org.freedesktop.Flatpak` (no host command escape) |
| Game Mode helper writes | Only to the user's own config locations (ScopeBuddy config, AnyHDR config) through narrow Flatpak filesystem grants; never `sudo`, `pkexec`, `rpm-ostree`, `steamos-readonly` or system paths; never Steam's `.vdf` files |
| Process execution | No shell; any helper is spawned with an argument array; no user text in command lines |
| Config parsing | All JSON/INI values range-checked (same as Windows profiles); file names sanitised (no path traversal); atomic writes |
| D-Bus | Client only (portals, KWin script interface). If a KWin script is used: bundled, read-only geometry queries, no window control, its D-Bus interface accepts only geometry updates from KWin |
| Shaders | Only our own SPIR-V / ReShade FX; no user-supplied shader loading in v1 |
| Supply chain | cargo-deny (licences, advisories), vendored crates for the Flatpak build (offline builds), Flathub's build infrastructure and signing; checksums for GitHub release tarballs |
| Privacy | Frames stay on the GPU; readback only for user screenshots; logs contain window titles only locally; no telemetry |

## 7. Testing

| Level | What |
|---|---|
| CI (every push) | Linux build; HLSL → SPIR-V compile; **lavapipe** (Mesa software Vulkan) golden tests against the CPU reference, like WARP on Windows; cargo-deny; Flatpak build with `flatpak-builder` |
| Spikes (manual, before building B1/B2) | 1) layer-shell overlay + portal capture on KDE Wayland; 2) gamescope ITM per-game on Bazzite with ScopeBuddy; 3) what SteamOS allows without root; 4) gamescope `--reshade-effect` position in the colour pipeline |
| Device matrix | Steam Deck LCD, Steam Deck OLED, Bazzite desktop AMD + HDR monitor, Bazzite NVIDIA, Bazzite GNOME, Arch/Fedora KDE |
| Owner checklist | Same structure as `docs/TESTING.md` |

## 8. Milestones

| # | Milestone | Size | Done when |
|---|---|---|---|
| L0 | Spikes 1 to 4 | S | Each **(verify)** item above confirmed or plan adjusted |
| L1 | Vulkan render path + lavapipe golden tests | M | GPU output matches the CPU reference in CI |
| L2 | Portal capture + layer-shell overlay, fullscreen games, SDR Enhance | M | Works on KDE Wayland desktop with a browser and a Steam game |
| L3 | HDR output on KDE (colour management), detection, presets UI (egui) | M | HDR on an HDR monitor under Plasma 6 |
| L4 | Game Mode helper B1 (Bazzite ScopeBuddy, SteamOS guidance) | S | One-click setup on Bazzite; clear guidance on SteamOS |
| L5 | Flatpak + Flathub submission, docs, beta | S | Installable from Flathub (or our repo) on SteamOS and Bazzite |
| L6 | B2 ReShade FX in gamescope (if spike 4 succeeds); windowed KDE games via KWin script | M | Our look in Game Mode; windowed games on KDE |

## 9. Open questions for the owner

1. Is Game Mode support (B1) enough for launch, or is our own look in Game
   Mode (B2) a must?
2. Flathub (public, reviewed) vs our own Flatpak repo for the paid version:
   Flathub supports paid apps only through donations/links today, so a paid
   Linux build likely ships via Steam or our own store.
3. Steam release: a Linux depot of the same app is possible (Steam Runtime),
   but the Flatpak sandbox model does not apply there; security rules above
   still hold.
