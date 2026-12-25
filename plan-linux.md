# Muelle for Linux — Development Plan

| | |
|---|---|
| **Document** | Plan for porting Muelle (the macOS-style dock and menu bar) to Linux |
| **Owner** | Ismail |
| **Plan date** | 2026-12-15 |
| **Base version** | Written for Muelle 0.1.40 (Windows, commit `26c90aa`); features reviewed up to 0.1.49 and its unreleased changes on 2026-12-23 (section 9.1) |
| **Status** | In use. Phases 0 and 1 are done, Phase 2 is in progress. What is decided is in section 0.1 |
| **Where the work is** | Branch [`linux-port`](https://github.com/crafter-station/Muelle/tree/linux-port). Files this plan names, such as `apps/dock-linux`, are there and not on `main` yet |
| **Companion document** | `plan.md` (Windows development plan, in Spanish, not versioned) |

---

## 0. How to use this plan

**This plan is a guide, not a contract.** Ismail leads the Linux port and may change anything in it:
- the order of the phases;
- the libraries;
- the first desktop to support;
- the scope of the beta;
- any decision marked "recommended".

Do so whenever the evidence (a spike, a measurement, user feedback or simple experience) points somewhere better. Nothing here has to be done exactly as written.

To keep the project coherent while it changes, the plan asks for one lightweight habit: **when you depart from the plan, write down what you decided and why** in the decision log (section 19). A few lines are enough. That way the next contributor knows the reasoning, not just the result.

A few points are marked **Strongly recommended**. They protect users and the Windows version, and each comes with the reason. Even these are open to discussion if Ismail finds a better way to reach the same goal.

| Marker | Meaning |
|---|---|
| **Recommended** | The best option found while writing this plan. Change it freely, with a note in the decision log. |
| **Strongly recommended** | Protects users' systems, privacy or the Windows release. Change it only with a stated alternative that keeps the same protection. |
| **Verify** | A fact that could not be confirmed when this plan was written. Confirm it with a spike before relying on it. |
| **Open** | A decision deliberately left to Ismail. |

When two parts disagree, the decision log (section 19) wins, then the phase results (section 20), then the rest.

### 0.1 What applies today

| Question | Answer | Decision |
|---|---|---|
| Can I use it as my dock? | Not yet. It shows your pinned apps and magnifies them, but a click does not start them. No package and no release date. | Section 20 |
| X11? | No. Wayland only for the beta. | D-01 |
| Which desktops? | KDE Plasma 6 first. Then Hyprland, Sway, niri, COSMIC and similar. | D-02 |
| GNOME? | After the beta, through a Shell extension. A community extension may come earlier if someone contributes and maintains it; nothing is confirmed yet. | D-02, D-19 |
| What is it made with? | Rust, without a GUI toolkit, drawn on the CPU. The GNOME extension is JavaScript, because GNOME Shell takes nothing else. | D-03, D-04, D-19 |
| Is my Plasma panel changed? | Not yet. From Phase 4 it gives way while Muelle runs, and returns when Muelle quits or crashes. Your panel settings are never written. | D-11 |
| Settings? | From Phase 5, the same app as on Windows, showing only what works on your desktop. | D-07 |
| How will it be installed? | `.deb`, `.rpm` and the AUR; AppImage as an extra. No Flatpak of the dock. | D-08 |
| How much may it use? | At rest: 0 % CPU, no wake-ups, at most 16 MB of private memory. | D-13 |
| Where do pull requests go? | To `linux-port`, never to `main`. For more than a small fix, comment in [#232](https://github.com/crafter-station/Muelle/issues/232) first. | Section 15 |

Still not decided: the app ID (D-10, needed before the first package), how releases are signed (section 13.4), and whether GNOME's 1.0 dock is the extension or the Rust dock with a companion (D-19).

---

## 1. Summary

Muelle today is a Rust workspace of about 145,000 lines that replaces the Windows taskbar. It contains:
- a dock that is always running, about 16 MB of private memory and 0 % CPU at rest;
- an optional top menu bar;
- a search window and Launchpad;
- a Tauri + React Settings app.

The Linux port reuses:
- everything that is platform-independent: the layout, magnification, springs, roster, configuration, weather and search ranking;
- the Settings front end, almost unchanged.

It rewrites the platform layer: windows, rendering, app tracking, launching, system services and packaging.

| Topic | Decision (recommended) |
|---|---|
| Display server | **Wayland only** for the beta. GNOME 50 removed its X11 session in March 2026 and Plasma 6.8 removes it too, so new development targets Wayland. X11 is an optional late phase. |
| First desktop (Tier 1) | **KDE Plasma 6 (Wayland).** It has the most complete protocols for a third-party dock: layer-shell, its own window management with minimize geometry, live previews, and the standard blur. It is also the default desktop of the fastest-growing distributions (Fedora KDE, CachyOS, Kubuntu, Bazzite and SteamOS desktop mode). |
| Tier 2 | wlroots-family and similar compositors: Hyprland, Sway, niri, labwc, Wayfire, river. Also COSMIC. They share `wlr-layer-shell` and the foreign-toplevel protocols. |
| GNOME (Tier 3) | Through a GNOME Shell extension, because Mutter offers no layer-shell and no window-management protocol to third-party docks. Official support comes after the beta; a community extension is welcome before that (D-19). |
| Dock rendering | A native Wayland client (`smithay-client-toolkit`). CPU rasterization (`tiny-skia`) into shared-memory buffers, with the compositor doing blur and composition. Phase 0 chose this over a subsurface scene graph (D-04). No GPU context in the always-on process, the same lesson as the Windows WARP decision (37 MB saved). |
| Event loop | One UI thread on `calloop`. Wayland, timers, D-Bus and inotify are all file descriptors, so the dock sleeps at 0 % CPU. |
| System services | D-Bus (`zbus`): MPRIS, UPower, NetworkManager, logind, StatusNotifierItem, portals and BlueZ. |
| Settings | The **same Tauri 2 + React app** on WebKitGTK. It hides the options that don't apply to the session. |
| Packaging | Native packages first: `.deb`, `.rpm` and the AUR. AppImage as a portable option. **No Flatpak** for the dock, because a dock must launch and observe host apps. |
| Lifecycle | A systemd user service (restart on failure, restore on stop), with XDG autostart as the fallback. |
| Beta | **Phases 0–5** (Stage A): a usable dock on KDE Plasma with Settings and packages. Phases 6–11 (Stage B) bring the menu bar, previews, search, widgets, more desktops and 1.0. |

---

## 2. Goals, non-goals and principles

### 2.1 Goals

1. A dock on Linux that feels like Muelle on Windows: magnification, springs, glass, labels, bounce, indicators, pins, groups, folders, auto-hide and multi-monitor.
2. The same resource discipline as Windows: 0 % CPU and no wake-ups at rest, a small memory footprint, and no GPU context in the always-running process.
3. One codebase: the shared logic and the Settings front end are used by both platforms. The Windows release is never slowed down or broken by the Linux work.
4. Reversible always: quitting, crashing or uninstalling Muelle leaves the desktop as the user had it.
5. Native citizenship: follow the freedesktop specifications (desktop entries, icon themes, Trash, autostart, XDG directories) and the Wayland security model instead of working around them.

### 2.2 Non-goals (for now)

- Replacing a whole desktop environment. Muelle is a dock and a menu bar inside the user's desktop, not a shell.
- Patching compositors, injecting code into other processes, or requiring root at runtime.
- Supporting every compositor on day one (see the tiers in section 4).
- A Flatpak or Snap of the dock (see section 13.2).
- macOS. Nothing in the design prevents it, but it is not planned.

### 2.3 Principles carried over from Windows

| Windows principle (`plan.md` §1, §8) | Linux translation |
|---|---|
| One-step install, no admin | A package from the distribution's tools, or an AppImage for the user. Root only for the package manager itself, never at runtime. |
| Default behavior like macOS | Unchanged. |
| Always reversible | No persistent change to the user's desktop configuration without a backup and an automatic restore. Prefer changes that vanish on their own when Muelle is not running (section 14). |
| 0 % CPU at rest, no polling | Everything is a file descriptor in one event loop. There are no periodic timers except those the Windows plan already allows (the clock, once per minute; quota refresh, at most every 5 min; a phrase that changes, once per hour or day). |
| Don't touch the system | Only public Wayland protocols, D-Bus APIs and freedesktop files. Privileged compositor interfaces only through their documented opt-in. |

---

## 3. The Linux desktop in December 2026 (what shapes the design)

### 3.1 Facts

| Fact | Consequence for Muelle |
|---|---|
| GNOME 50 (March 2026) removed the X11 session. Plasma 6.7 was the last Plasma with an X11 session, and Plasma 6.8 is Wayland-only. X11 *apps* still run through XWayland. | Wayland is the platform. An X11 backend would serve only Xfce, Cinnamon and MATE users and long-term-support distributions. |
| On Wayland a normal app cannot position its window, stay above others, reserve screen space, list other apps' windows, read the global pointer position or grab global shortcuts. | A dock needs protocols that compositors offer specifically to shell components: `wlr-layer-shell`, and foreign-toplevel or KDE window management. Without them, a dock is impossible as a plain client. |
| `wlr-layer-shell-unstable-v1` is implemented by KWin, wlroots compositors, COSMIC, niri and others, **but not by Mutter** (GNOME). | GNOME needs a different approach (section 4.3). |
| Window lists: KWin implements **only** its own `org_kde_plasma_window_management`. It declined both `wlr-foreign-toplevel-management` and `ext-foreign-toplevel-list` (KDE bugs 502647 and 483227). The wlroots family implements `wlr-foreign-toplevel-management`. COSMIC implements `ext-foreign-toplevel-list` plus its own management protocol. | Two backends are required: KDE, and wlr plus COSMIC. One shared trait over them is justified because there are two real implementations. |
| KWin grants `org_kde_plasma_window_management` (and its screencast interface) only to clients whose installed `.desktop` file declares `X-KDE-Wayland-Interfaces=...`. | The KDE build **must** be installed with its desktop file at a stable executable path. That has packaging consequences: AppImage paths change on every run, so this must be verified (section 13). |
| Blur: `ext-background-effect-v1` (wayland-protocols 1.45) is supported by KWin 6.7+, recent Hyprland and GNOME 51. KWin's older `org_kde_kwin_blur` still exists. | Use the standard protocol, with KWin's legacy blur as a fallback and a solid "frosted" fallback when neither is offered. |
| Live window capture: `ext-image-copy-capture-v1` with `ext-foreign-toplevel-image-capture-source-v1` (wlroots family, Hyprland). On KDE the equivalent is the privileged `zkde_screencast_unstable_v1` through PipeWire. | Previews are a post-beta phase with per-backend implementations. |
| Global shortcuts: the `GlobalShortcuts` portal is supported by KDE and Hyprland. **Verify** GNOME's status, because its implementation history is unclear. | Search hotkey (Phase 8) through the portal, with `kglobalaccel` on KDE as an alternative. |

### 3.2 What this means

- **Muelle on Linux is a "shell component".** It must be installed system-wide or per user with a proper desktop file and a stable executable. It must talk to the compositor through shell protocols, and it must accept that some features exist only on some desktops.
- **Feature availability is per session.** The dock detects the protocols and D-Bus services at startup, publishes a *capability set*, and Settings shows only what works (section 7.6).

---

## 4. Desktop support decision

### 4.1 Tiers

| Tier | Desktops | When | Promise |
|---|---|---|---|
| **1** | KDE Plasma 6.6+ on Wayland (6.8+ is Wayland-only) | Beta (Phases 0–5) | Tested before every release on at least 2 distributions. Bugs block a release. |
| **2** | Hyprland, Sway, niri, labwc, Wayfire, river, COSMIC | Backend in Phase 3 (optional for the beta); polished in Phase 10 | Tested on Hyprland and Sway in CI (headless) and manually before releases. Missing protocols degrade features; they never cause crashes. |
| **3** | GNOME 50+ | Official support in Phase 10; a community extension earlier if someone contributes it (D-19) | Best effort. Each GNOME release (every 6 months) may need an extension update. |
| Not planned | X11 sessions (Xfce, Cinnamon, MATE, LTS distributions) | Phase 10, optional, only with demonstrated demand | — |

### 4.2 Why KDE Plasma first (recommended, Open to change)

1. **Protocol completeness:** layer-shell, full window management, the standard blur, live previews through its screencast interface, and a native minimize animation driven by the dock icon's geometry (`set_minimized_geometry`).
2. **Audience:** KDE is the default on the distributions that grew most in 2025–2026 (CachyOS, Fedora KDE Edition, Nobara, Bazzite, SteamOS desktop mode, Kubuntu). Gamers and former Windows users are a natural audience for Muelle.
3. **No extension treadmill:** unlike GNOME, a KDE integration does not break with every release.
4. **Restore story:** the Plasma panel can be configured through the documented PlasmaShell scripting API, so the "hide the system taskbar and always give it back" promise can be kept (section 14.1).

**If Ismail's daily system is Hyprland or Sway,** starting with the Tier 2 backend is perfectly reasonable. The backends are independent and the plan's phases don't change. Record the choice in the decision log.

### 4.3 GNOME (Tier 3) options

GNOME is the largest Linux desktop (Ubuntu, Fedora Workstation, Debian), so it matters for 1.0. The options:

| Option | Description | Cost / risk |
|---|---|---|
| **A. Companion extension "adopts" the Muelle window (recommended to evaluate first)** | Muelle runs as a normal Wayland toplevel. A small GNOME Shell extension (GJS):<br>- identifies the window by app id;<br>- positions it, keeps it above other windows and on all workspaces, and reserves screen space (struts);<br>- applies blur;<br>- exposes window list, activation and minimize geometry over D-Bus;<br>- optionally hides Ubuntu Dock or Dash to Dock while active. | A small extension, and the dock code is shared. It needs an extension update for each GNOME release and review on extensions.gnome.org. A precedent exists: other third-party docks already ship a companion extension. |
| B. Re-implement the dock inside GNOME Shell (GJS/St) | A full extension like Dash to Dock. | The dock is duplicated in another language, so every feature is written twice. It is also the only option that runs today: welcome as a community extension, not as the main dock (D-19). |
| C. Run the dock under XWayland as an X11 "dock" window | `_NET_WM_WINDOW_TYPE_DOCK` plus struts. | **Verify** how Mutter treats X11 dock windows in a Wayland session. Likely fragile. Last resort. |

**What applies (D-19):** a community extension of type B may live in `apps/dock-gnome` on `linux-port`. Option A is still the first candidate for official support, and Phase 10 compares the two with measurements if both exist. Whatever the extension learns about previews, struts and window lists serves A as well.

Rules for `apps/dock-gnome`:
- **Apart from the rest.** Only its folder and its install script. No changes to the Rust crates, the Windows code or `spikes`; its problems never hold up the beta or a Windows release.
- **At rest it does nothing.** Signals and `Gio.FileMonitor` instead of timers that repeat. Section 10.2 applies: code in GNOME Shell runs inside the compositor, so a slow call there stops the whole desktop.
- **`disable()` undoes everything:** actors, signals, timers and reserved space.
- **Same names as Muelle.** Settings that also exist in `config.json` use the same keys and values, in a file of its own until both docks can share one.
- **Readable modules,** not one large file, that its author can explain. The [review rules](https://gjs.guide/extensions/review-guidelines/review-guidelines.html) of extensions.gnome.org reject code that shows signs of being AI-generated, and ask for terms compatible with GPL-2.0-or-later, which MIT is.
- **State what was tested:** GNOME version, distribution, scales and displays. GNOME 50 is the target; older ones are welcome if they cost little.

---

## 5. Technology decisions

### 5.1 Language and workspace

Rust, in the **same Cargo workspace** as Windows (recommended). This gives:
- shared crates, one `Cargo.lock` and one CI;
- shared lints (`clippy::perf` denied, `unwrap_used` and `expect_used` warned);
- the shared release profile (LTO, `codegen-units = 1`, `strip`, `panic = "abort"`).

How the workspace builds on both systems is described in section 7.3.

Alternative (Open): a separate Linux workspace under `linux/` with path dependencies on the shared crates. It has zero interference with Windows CI, but two lockfiles drift apart and the shared crates lose cross-platform testing.

### 5.2 Wayland client

| Choice | Crates | Why |
|---|---|---|
| **Recommended** | `wayland-client` (pure-Rust backend, no `libwayland` needed), `smithay-client-toolkit` (SCTK), `wayland-protocols`, `wayland-protocols-wlr`, `wayland-protocols-plasma` | The thinnest layer that still handles the details: output and scale tracking, seat and pointer, shm pools, data-device drag and drop, layer-shell. It integrates with `calloop`. No toolkit memory overhead. |
| Rejected: GTK4 + gtk4-layer-shell | | 30–60 MB per process, a GLib main loop, layer-shell not usable on GNOME anyway, and less control over frame timing. |
| Rejected: Qt/QML + LayerShellQt | | The best KDE integration, but heavy and C++-first. Rust bindings (cxx-qt) add complexity, and it doesn't match the existing code. |
| Considered: iced / libcosmic | | Pleasant, with layer-shell support, but a retained widget toolkit on `wgpu` by default (GPU context in memory) and its own event model. A good fallback if Ismail prefers a toolkit. Record it in the decision log. |

Protocols used, by phase:

| Protocol | Use | Phase |
|---|---|---|
| `wlr-layer-shell-unstable-v1` | The dock surface per output: anchor, exclusive zone, layer, keyboard interactivity, popups | 2 |
| `wp-fractional-scale-v1` + `wp-viewporter` | Sharp rendering at 125/150/175 %: render at the exact device size, and declare the logical size | 2 |
| `wp-cursor-shape-v1` | Cursor without loading cursor themes (less memory and startup time) | 2 |
| `ext-background-effect-v1` (fallback `org_kde_kwin_blur`) | Glass blur behind the dock | 2 |
| `wp-presentation-time` | Exact frame timestamps for springs | 2 |
| `xdg-activation-v1` | Focus for apps the dock launches or activates (avoids the "window opens behind" problem, cf. `plan.md` §12.1) | 3 |
| `org_kde_plasma_window_management` | KDE window list, states, activation, minimize, close, pid, geometry, minimize geometry, icons | 3 |
| `wlr-foreign-toplevel-management-unstable-v1` | wlr window list and control; `set_rectangle` for the minimize animation | 3 |
| `ext-foreign-toplevel-list-v1` (+ COSMIC toplevel management) | COSMIC and other compositors that offer the standard list | 3 / 10 |
| `wl_data_device` / `wp-primary-selection` | Dropping files onto apps; dragging out of stacks | 5 |
| `ext-image-copy-capture-v1` + `ext-foreign-toplevel-image-capture-source-v1`; KDE `zkde_screencast_unstable_v1` + PipeWire | Window previews | 7 |

### 5.3 Rendering (decided: A, see D-04)

On Windows the compositor (DWM) animates a retained visual tree, and the dock only describes it. Wayland has no client-visible animation API: **the client draws every frame of an animation**, in time with frame callbacks. Two candidate designs:

| Design | How | Pros | Cons |
|---|---|---|---|
| **A. CPU raster (recommended baseline)** | `tiny-skia` draws the dock into double-buffered `wl_shm` buffers. Only damaged rows are redrawn and only damage is committed. Icons are cached pre-scaled (mip levels), so magnification is a cheap scaled blit. | No GPU context (≈0 MB GPU memory, no driver bugs, NVIDIA-proof). Simple, deterministic, testable with image snapshots. | Each animated frame costs CPU time. It must stay within the budget (section 10). |
| B. Subsurface scene graph | Each icon is a `wl_subsurface` holding a buffer rendered once at the maximum magnified size. Magnification only changes positions and viewport destinations (`wp_viewporter`). Commits are synchronized. | The compositor (GPU) scales and composites, like DWM on Windows, so the per-frame client cost is close to zero. | Many surfaces, synchronized-commit complexity and compositor-specific performance quirks. Labels and the glass plate still need raster. |

Phase 0 measured both and **A** was chosen. With real icons it meets the frame times (section 20), but magnifying at 4K and 144 Hz took about 37 % of a core, above the 25 % of D-04. Phase 4 optimizes that path and moves only it to **B** if it is still above.

Further rendering details:
- **Pixel format:** `wl_shm` guarantees only `ARGB8888` and `XRGB8888` (BGRA in memory), while tiny-skia produces RGBA. Use `ABGR8888` when the compositor advertises it (most do), which needs no conversion. Otherwise swizzle only the damaged rows.
- **Fractional scaling:** render at `round(logical × scale)` device pixels and set the viewport destination to the logical size. Never let the compositor scale the dock (that causes blur).
- **A GPU path (OpenGL ES via EGL)** is a later optimization only if A misses the budget and B is impractical. Measure its cost first: on Windows a GPU device cost 46 MB per process.

### 5.4 Text

The UI is translated into 14 languages, including Arabic and Persian (right-to-left, shaping), Simplified and Traditional Chinese, Korean, Hindi and Bengali (complex scripts). Spike (g) covered 11 of them; Persian, Turkish and Traditional Chinese came later and are to be checked with the labels. **Recommended:** `cosmic-text` (shaping with HarfBuzz-compatible rules, font fallback, swash rasterization).

Memory rule: load fonts through fontconfig matching for the UI family and the fallback chain. Never load every system font, which costs startup time and megabytes. Cache shaped labels, as the Windows dock caches label bitmaps.

### 5.5 Icons and images

- **Freedesktop Icon Theme Specification:**
  - lookup by `Icon=` name in the current theme;
  - follow its `Inherits` chain, ending at `hicolor`;
  - also check `/usr/share/pixmaps`.

  The current theme comes from the portal or KDE settings and changes are followed live.
- **SVG:** `resvg`, rasterized at the exact size needed.
- **PNG:** the `png` crate (already a dependency).
- **Disk cache:** none for now, because 12 icons are there after 0.1 s without one. D-18 says when it would come.
- **Outside the dock:** each icon is drawn by a process of its own with limits of time and memory, so that a bad file cannot end the dock (D-18).

### 5.6 Event loop and threads

- **One UI thread** on `calloop`, handling:
  - the Wayland socket;
  - `timerfd` (animation fallback, the clock);
  - `eventfd` channels from workers;
  - `inotify` (Trash, Downloads, desktop-entry directories, config);
  - `signalfd` (SIGTERM → orderly restore).
- **Workers**, each bounded and event-driven:
  - icon and IO workers;
  - one D-Bus connection thread;
  - later the capture or search workers.
- **Thread budget:** ≤ 6 threads in the dock (Windows uses 17–19 because of COM and Windows internals).
- **Animations:** advance only on `wl_surface.frame` callbacks while something moves. When springs settle, stop requesting frames. The dock is then fully idle.
- **Idle hygiene** (the Linux counterparts of Windows EcoQoS and working-set trim):
  - `prctl(PR_SET_TIMERSLACK)` raised while idle;
  - `malloc_trim(0)` after a few seconds of inactivity;
  - workers at `SCHED_IDLE` or `nice +10`, with the idle IO class for indexing;
  - **measure before keeping any of these.**

### 5.7 D-Bus

**Recommended:** `zbus` (pure Rust, no `libdbus`), with one connection on one background thread that forwards typed events into the UI loop. Subscribe only to the signals in use, and unsubscribe when a feature is turned off (`CONTRIBUTING.md`: "Disabled features must stop their unnecessary work").

| Service | Use | Phase |
|---|---|---|
| `org.freedesktop.portal.Settings` | Color scheme (light or dark), accent color, contrast | 2 |
| Own name `<app-id>` on the session bus | Single instance, `--quit` / `--restore`, "config changed" from Settings, capability query | 4 |
| `org.kde.PlasmaShell` (scripting) | Plasma panel takeover and give-back (on by default, D-11) | 4 |
| `org.freedesktop.login1` | Sleep and resume (`PrepareForSleep`), lock, power off, reboot, suspend | 4 / 6 |
| `org.freedesktop.systemd1` (user) | Launching apps in their own scope (`StartTransientUnit`) | 3 |
| `org.freedesktop.UPower` | Battery, battery saver (through `org.freedesktop.UPower.PowerProfiles`); also the battery of many wireless mice, keyboards and headsets | 6 / 9 |
| `org.freedesktop.NetworkManager` | Network status | 6 |
| `org.kde.StatusNotifierWatcher` + `com.canonical.dbusmenu` | Tray icons and their menus | 6 |
| `org.mpris.MediaPlayer2.*` | Media controls, artwork, now playing | 9 |
| `org.bluez` | Bluetooth status and devices | 6 |
| `org.freedesktop.GeoClue2` | Weather location (opt-in; coarse, as on Windows) | 9 |
| `org.freedesktop.portal.GlobalShortcuts` / `org.kde.kglobalaccel` | Search hotkey | 8 |

### 5.8 Settings app

Keep **Tauri 2 + React 19** (`apps/settings`). On Linux Tauri uses WebKitGTK 4.1, and the React front end, i18n and tests are reused as they are.

| Item | Linux approach |
|---|---|
| Platform detection | A `platform_info` command returns the OS, desktop, compositor and the dock's capability set. Sections and options are filtered by it. |
| Windows-only commands (`windows_preferences`, `open_animation_settings`, `pick_folder`, `get/set_autostart`, `apply_wallpaper`, `locate_weather`, `check_update` / `install_update`, `diagnostics`) | Each gets a Linux implementation behind `#[cfg]` in `src-tauri/src/platform/`. Examples:<br>- dialogs through the FileChooser portal (`rfd` or the Tauri dialog plugin);<br>- autostart through the systemd user unit or XDG autostart;<br>- animation settings by opening the KWin effects page;<br>- diagnostics read `/etc/os-release`, `XDG_CURRENT_DESKTOP` and the protocol list. |
| Glass window background (`window-vibrancy`) | Not available on Linux. Use the solid or translucent CSS theme; blur behind a WebKitGTK window is compositor-specific and not worth it. |
| Notifying the dock | A D-Bus method call instead of `PostMessageW` (same semantics: config saved, dock reloads). |
| Known WebKitGTK issue | Rendering glitches on some NVIDIA setups. Document the `WEBKIT_DISABLE_DMABUF_RENDERER=1` workaround in diagnostics. **Verify** that it is still needed. |
| Memory | About 100 MB while open, acceptable for the same reason as on Windows: it exists only while open. |

### 5.9 Dependency policy (same as `plan.md` §8.3)

Add a dependency only after measuring its cost in memory, startup time and binary size. Prefer pure-Rust crates, which avoid C library ABI problems across distributions. When a C library is unavoidable (WebKitGTK for Settings, fontconfig), use the distribution's packaged one.

---

## 6. Current architecture (what exists today)

### 6.1 Repository layout (Windows part, December 2026)

Line counts are of 2026-12-23. What the Linux port adds is in section 8.

```
windock/                               # repository root (product name: Muelle)
├─ Cargo.toml                          # workspace: crates/*, apps/dock, apps/settings/src-tauri, spikes
├─ Cargo.lock
├─ rust-toolchain.toml                 # stable + rustfmt + clippy
├─ .cargo/config.toml                  # LOCAL, git-ignored (Windows target dir outside OneDrive)
├─ README.md · README.es.md · README.fr.md
├─ CHANGELOG.md                        # [Unreleased] + releases, English and Spanish sections
├─ CONTRIBUTING.md                     # contribution rules (Problem/Solution/Verification/Evidence)
├─ CODE-SIGNING.md · FIRMA-DE-CODIGO.md
├─ LICENSE                             # MIT
├─ plan.md                             # Windows plan (Spanish, git-ignored)
├─ plan-linux.md                       # this plan
├─ .github/workflows/
│  ├─ ci.yml                           # windows-latest: settings tests/build, fmt, clippy -D warnings, tests
│  ├─ release.yml                      # NSIS installer, signing, GitHub release
│  └─ winget.yml                       # winget manifest submission
├─ .agents/skills/ · .claude/skills/   # project skills (rust-best-practices, perspective-shots)
├─ .signpath/                          # code-signing configuration (Windows)
├─ crates/
│  ├─ muelle-core/                     # PURE logic, no OS calls (≈2.4k lines)
│  │  └─ src/ attention.rs bounce.rs frame.rs genie.rs layout.rs magnify.rs
│  │          preview.rs roster.rs spring.rs lib.rs
│  ├─ muelle-config/                   # PURE settings schema + safe storage (≈3.7k lines)
│  │  └─ src/ lib.rs config.rs config/tests.rs dock.rs widgets.rs weather.rs
│  │          look.rs menu_icon.rs search.rs store.rs store/tests.rs
│  ├─ muelle-weather/                  # PURE weather client: MET Norway adapter, failover routing (≈2.3k)
│  │  └─ src/ client.rs met.rs model.rs policy.rs routing.rs (+ tests)
│  ├─ muelle-shell/                    # WINDOWS platform layer (≈26.1k lines)
│  │  └─ src/ taskbar.rs appbar.rs tracker.rs launcher.rs (+flyouts, panels) icons.rs
│  │          icon_cache.rs pins.rs start_pins.rs jumplist.rs recycle_bin.rs files.rs
│  │          folder.rs autostart.rs session.rs status.rs power.rs power_mode.rs
│  │          audio_devices.rs audio_meter.rs keyboard.rs winkey.rs monitor.rs
│  │          screen.rs sample.rs tiles.rs taskband.rs app_badges.rs end_task.rs
│  │          browser_profiles.rs control_panel.rs dock_link.rs search_link.rs
│  │          watch.rs updates.rs log.rs names.rs imagery.rs system.rs (+displays) …
│  ├─ muelle-hook/                     # WINDOWS: small DLL that hears of a minimize early (Genie); not needed on Linux
│  └─ muelle-search/                   # search window + Launchpad (≈11.9k lines)
│     └─ src/ search.rs calc.rs history.rs launchpad.rs state.rs textfield.rs strings/*  ← PURE
│             app.rs render.rs surface.rs index.rs contents.rs dictionary.rs
│             hotkey.rs ime.rs mirror.rs shell.rs icons.rs uninstall.rs …           ← Windows
├─ apps/
│  ├─ dock/                            # muelle.exe: dock + menu bar + guard (≈94.9k lines)
│  │  └─ src/
│  │     ├─ main.rs                    # modes: dock, --guard, --restore, --quit, --autostart, workers
│  │     ├─ app.rs + app/              # coordinator: lifecycle, events, rendering, input, drag, menus,
│  │     │                             # visibility (+tests), mirrors, previews, folders, groups, weather,
│  │     │                             # clock, feedback, preferences, activation, companion, …
│  │     ├─ gfx.rs + gfx/              # Windows.UI.Composition + Direct2D device, glyphs, media, weather
│  │     ├─ scene.rs                   # dock visual tree (shadow, glass, border, icons, indicators)
│  │     ├─ menubar.rs + menubar/      # top bar: clock, controls, island (AI usage), panels, tray, render
│  │     ├─ menu.rs folder_menu.rs folder_stack_view.rs group_view.rs multi_window_view.rs (+peek)
│  │     ├─ flight.rs                  # Genie animation (window capture + compositor animation)
│  │     ├─ thumbnails.rs              # DWM live thumbnails of minimized windows
│  │     ├─ edge_watch.rs              # auto-hide edge detection (cursor sampling thread)
│  │     ├─ guard.rs recovery.rs       # watchdog process; restores the taskbar after crash/hang
│  │     ├─ media.rs + media/          # Windows media sessions (GSMTC), local music player
│  │     ├─ mascot.rs + mascot/        # pixel-art companions, Santa, workouts
│  │     ├─ usage.rs + usage/          # AI plan quotas: Claude, Codex, Gemini, OpenCode, Z.ai  ← mostly portable
│  │     ├─ weather.rs + weather/      # weather card & popup (logic largely portable, drawing not)
│  │     ├─ accessories.rs + accessories/  # wireless accessory battery (USB HID protocols)
│  │     ├─ tray.rs + tray/            # promoted notification-area icons
│  │     ├─ strings.rs + strings/      # dock UI text in 14 languages                       ← portable
│  │     ├─ dock_*.rs                  # Dock cards: media, AI usage, status, monitor, shelf, phrase, notices
│  │     ├─ shelf.rs quote.rs          # file shelf and own phrases, shared by the bar and the Dock
│  │     └─ moments.rs claude.rs clock.rs bluetooth.rs overlays.rs drop.rs shell_work.rs …
│  └─ settings/                        # muelle-settings.exe (Tauri 2 + React 19 + Vite)
│     ├─ src/                          # App.tsx, sections, controls, i18n/*.json (14 langs) ← portable
│     ├─ tests/                        # node tests: app, i18n, mascot-motion
│     ├─ wallpapers/                   # bundled previews + catalog
│     └─ src-tauri/
│        ├─ src/                       # main.rs, diagnostics, navigation, search, weather*, wallpapers/*
│        ├─ installer/                 # NSIS: hooks.nsh, taskbar.nsh (restore taskbar), privacy pages
│        ├─ binaries/                  # the dock exe embedded as a sidecar
│        └─ tauri.conf.json · tauri.bundle.conf.json (nsis target, updater endpoints)
├─ spikes/                             # Windows risk prototypes (spike_glass, spike_taskbar, spike_genie …)
├─ scripts/                            # PowerShell: measure.ps1, build-installer.ps1, New-Release.ps1,
│                                      # Test-TaskbarRestore.ps1, Get-Dictionary.ps1, signing & winget checks
├─ packaging/winget/                   # winget manifests and templates
├─ assets/                             # brand (ico/png), usage provider logos, screenshots
├─ muelle/                             # website (Astro): pages, components, data, Vercel api/downloads.ts
├─ ejemplos/                           # reference CSS docks + battery monitor (git-ignored)
└─ output/ · target/                   # local build outputs (not versioned)
```

### 6.2 Portability assessment

| Part | Lines | Portable today? | Plan |
|---|---|---|---|
| `muelle-core` | 2.4k | **Yes** (no OS calls) | Reuse as is. Extend with logic extracted from `apps/dock` when Linux needs it. |
| `muelle-config` | 3.7k | **Yes**, since Phase 1 | Reuse. XDG paths and Linux store tests are in place; the search hotkey is text and stays as it is (D-14). |
| `muelle-weather` | 2.3k | **Yes** (reqwest + rustls) | Reuse. |
| `muelle-search` pure modules (`search.rs`, `calc.rs`, `history.rs`, `launchpad.rs`, `state.rs`, `textfield.rs`, `strings/`) | ≈3k | **Yes**, but they live in a Windows crate | Move them to a `muelle-search-core` crate when Phase 8 starts. |
| `muelle-hook` | 0.2k | **No** | Windows only. KWin animates the minimize itself. |
| `muelle-shell` | 26.1k | **No** | Windows only. Its *role* is mirrored by the new Linux crates (section 7). |
| `apps/dock` | 94.9k | **Mostly no.** Portable islands: `usage/`, `strings/`, the choice of the phrase (`quote.rs`), what each Dock card shows, `moments.rs`, mascot scripts and timing, weather text and data, `recent_dedup.rs`, and the `display_apps` and `visibility` rules | Extract each island into a shared crate **just in time**, in the phase that needs it. Never as a big-bang refactor. |
| `apps/settings` front end | — | **Yes** | Add platform filtering and Linux-specific options. |
| `apps/settings/src-tauri` | 3.3k | Partly | Move the Windows code behind `#[cfg(windows)]` and add `platform/linux.rs`. |

---

## 7. Target architecture

### 7.1 Layers

```
                    ┌──────────────────────────── apps ────────────────────────────┐
                    │  apps/dock (Windows)              apps/dock-linux (Linux)     │
                    │  apps/settings (Tauri: both)                                  │
                    └───────────────┬───────────────────────────────┬──────────────┘
          platform layer            │                               │
          ┌─────────────────────────▼─────┐   ┌─────────────────────▼──────────────────┐
          │ muelle-shell, muelle-search   │   │ muelle-wayland   (compositor protocols)│
          │ (Windows only)                │   │ muelle-desktop   (D-Bus services)      │
          └─────────────────────────┬─────┘   │ muelle-xdg       (freedesktop specs,   │
                                    │         │                   pure, any OS)        │
                                    │         └─────────────────────┬──────────────────┘
          shared, platform-free     │                               │
          ┌─────────────────────────▼───────────────────────────────▼──────────────────┐
          │ muelle-core · muelle-config · muelle-weather · (later) muelle-i18n,         │
          │ muelle-usage, muelle-search-core, muelle-companion                          │
          └─────────────────────────────────────────────────────────────────────────────┘
```

Rules:
- Shared crates never depend on a platform crate.
- Platform crates never depend on each other across operating systems.
- A trait is introduced only where there are **two real implementations** (e.g., `ToplevelBackend` for KDE and wlr). No speculative abstraction of the Windows code: the Windows dock is not refactored to fit Linux.

### 7.2 New crates and app (recommended names, Open)

| Crate / app | Content | OS |
|---|---|---|
| `crates/muelle-xdg` | Desktop Entry parsing (localized names, `Exec` field codes, `Actions`, `StartupWMClass`, `NoDisplay`/`Hidden`/`OnlyShowIn`), the app-id → desktop-entry matcher, the Icon Theme lookup, the Trash specification, `user-dirs.dirs`, `recently-used.xbel`, XDG base directories, autostart files | **Any** (pure file parsing, so Windows CI tests it too) |
| `crates/muelle-wayland` | Registry and capability detection, layer-shell surfaces per output, the frame scheduler, shm buffer pool, blur, input region, the `ToplevelBackend` trait with `kde` and `wlr` (+ `cosmic`) implementations, DnD, activation tokens, capture (Phase 7) | Linux |
| `crates/muelle-desktop` | D-Bus integrations (section 5.7), each a small module with subscribe and unsubscribe | Linux |
| `apps/dock-linux` | The Linux dock binary: coordinator, scene drawing (tiny-skia), menus, popups, menu bar (Phase 6). Cargo binary name `muelle-linux`, installed as `/usr/bin/muelle` (section 7.3). | Linux |

### 7.3 Building one workspace on two systems

| Item | How |
|---|---|
| Windows-only crates (`muelle-shell`, `muelle-search`, `spikes`) | `windows` dependencies move under `[target.'cfg(windows)'.dependencies]`, and `#![cfg(windows)]` goes at the top of `lib.rs`. The crate compiles empty on Linux. |
| `apps/dock` on Linux | Its `mod` declarations get `#[cfg(windows)]`, and a `#[cfg(not(windows))] fn main()` prints "Windows only". This is a small, one-time diff in `main.rs`, coordinated with the Windows maintainers. |
| Linux-only crates | Dependencies under `[target.'cfg(target_os = "linux")'.dependencies]`, and `#![cfg(target_os = "linux")]`. |
| **Binary name collision (Strongly recommended)** | The Linux dock's Cargo binary is **`muelle-linux`**, not `muelle`. If both packages declared `muelle`, `cargo build --workspace` on Windows would produce two `muelle.exe` in the same target directory, and one could overwrite the real dock. Packaging installs it as `/usr/bin/muelle`. |
| Settings | Windows code behind `#[cfg(windows)]`; Linux code in `src/platform/linux.rs`. Bundle targets per OS: `nsis` on Windows; `deb`, `rpm` and `appimage` on Linux. |
| Local cargo config | `.cargo/config.toml` is local and git-ignored, and it sets a Windows target path. On Linux, don't copy it; use your own or none. |

### 7.4 Processes

| Process | Windows today | Linux plan |
|---|---|---|
| Dock | `muelle.exe` (UI thread + workers) | `muelle` (one UI thread on calloop + ≤ 5 workers) |
| Watchdog | `muelle.exe --guard` (≈1.7 MB): restores the taskbar after a crash or hang, and restarts the dock | **systemd user service** (`Restart=on-failure`, `ExecStopPost=muelle --restore`), so no resident watchdog is needed. Fallback where there is no systemd user manager (Alpine, Void, Gentoo/OpenRC): the same small guard process as on Windows. |
| Shell workers | Disposable `--shell-worker` processes for slow COM/shell calls | Not needed: launching goes through systemd or D-Bus calls on a worker thread. Keep the idea for any call that can block (e.g., NFS stats). |
| Search | Separate process (`muelle --search`) | Keep it separate, started on demand (Phase 8), so that the dock stays small. |
| Settings | `muelle-settings.exe` on demand | `muelle-settings` on demand |

### 7.5 Data locations

| Data | Windows | Linux |
|---|---|---|
| Settings | `%APPDATA%\Muelle\config.json` | `$XDG_CONFIG_HOME/muelle/config.json` (default `~/.config/muelle/`) |
| Caches (icons, weather, artwork) | `%LOCALAPPDATA%\Muelle\…` | `$XDG_CACHE_HOME/muelle/` |
| Logs, restore backups, history | `%LOCALAPPDATA%\Muelle\…` | `$XDG_STATE_HOME/muelle/` (default `~/.local/state/muelle/`) |
| Locks and sockets | named mutex `Local\Muelle.Dock` | D-Bus well-known name; `$XDG_RUNTIME_DIR/muelle/` for any lock file |

The configuration **schema stays shared**:
- Windows-only keys are kept and ignored on Linux.
- Linux-only keys are added with `#[serde(default)]`, so a config copied between systems stays valid.
- The search hotkey stays the text it already is, such as `Win+S`; on Linux `Win` means the Super key (D-14).

### 7.6 Capabilities

At startup (and on compositor or D-Bus changes) the dock computes a `Capabilities` set, for example: `blur`, `window_list`, `window_geometry`, `minimize_geometry`, `previews`, `panel_takeover`, `global_shortcut`, `tray_host`.
- Features read it to degrade gracefully.
- Settings reads it over D-Bus to hide or disable options, with a short explanation (e.g., "Not available on this desktop").
- Diagnostics print it, which matters for bug reports.

### 7.7 App identity (the hardest everyday problem)

Windows groups windows by AUMID or executable. On Linux a window has an `app_id` (Wayland) or `WM_CLASS` (XWayland), which usually but not always matches a desktop file. The matcher in `muelle-xdg` (pure, heavily unit-tested) tries, in order:
1. `app_id` = desktop-file ID (with and without the reverse-DNS suffix).
2. `StartupWMClass`.
3. Case-insensitive and `-`/`_` variants.
4. Flatpak app id.
5. Snap `name_app`.
6. `Exec` basename.
7. The process's `/proc/<pid>/exe` and cmdline, when the backend provides a pid (KDE does).

Special cases with fixtures:
- **Steam games:** `steam_app_<id>` → `~/.local/share/applications/*.desktop` with `steam://rungameid/<id>` and `steam_icon_<id>` icons.
- **Chromium PWAs:** `crx_<id>` / `chrome-<id>-Default.desktop`.
- **Electron apps** with wrong ids.
- **Wine/Proton:** an `.exe` name plus Wine's generated desktop files.
- **AppImages without a desktop file:** pin by executable path.

The Windows code already handles the counterpart problems (`pins.rs`, `browser_profiles.rs`, web-app tests), and those tests are a good model.

Pins are stored as desktop-file IDs. For apps without a desktop file, they are stored as an explicit executable path.

---

## 8. Additions to the folder structure

The folders are decided; the file names inside are a sketch, and the code on `linux-port` is what counts.

```
windock/
├─ plan-linux.md
├─ crates/
│  ├─ muelle-xdg/                    # NEW: freedesktop specs, pure (desktop entries, icons, trash, dirs)
│  │  ├─ src/ lib.rs desktop_entry.rs exec.rs matcher.rs icon_theme.rs trash.rs user_dirs.rs
│  │  │       recent.rs base_dirs.rs autostart.rs
│  │  └─ tests/fixtures/             # sample .desktop files, icon themes, Steam/PWA/Flatpak/Snap cases
│  ├─ muelle-wayland/                # NEW: Linux compositor layer
│  │  └─ src/ lib.rs registry.rs capabilities.rs output.rs layer.rs frame.rs buffer.rs blur.rs
│  │          input.rs dnd.rs activation.rs toplevel/{mod.rs, kde.rs, wlr.rs, cosmic.rs} capture/ (Phase 7)
│  ├─ muelle-desktop/                # NEW: D-Bus services
│  │  └─ src/ lib.rs bus.rs portal.rs plasma_shell.rs login1.rs systemd.rs upower.rs network.rs
│  │          sni.rs mpris.rs bluez.rs geoclue.rs shortcuts.rs
│  ├─ muelle-i18n/                   # LATER (just in time): dock strings shared by both docks
│  ├─ muelle-usage/                  # LATER: AI quota providers, extracted from apps/dock/src/usage
│  └─ muelle-search-core/            # LATER (Phase 8): pure search/launchpad logic from muelle-search
├─ apps/
│  ├─ dock-linux/                    # NEW: muelle-linux binary
│  │  └─ src/ main.rs app.rs app/{lifecycle,events,input,visibility,menus,drag,…}.rs scene.rs
│  │          draw/{glass,icons,labels,indicators}.rs menu.rs popups/ menubar/ (Phase 6) strings.rs
│  ├─ dock-gnome/                    # COMMUNITY, only if contributed: GNOME Shell extension (D-19), GJS, outside the Cargo workspace
│  └─ settings/src-tauri/src/platform/{mod.rs, windows.rs, linux.rs}   # NEW split
├─ packaging/
│  ├─ winget/                        # existing
│  └─ linux/                         # NEW
│     ├─ <app-id>.desktop            # Exec=/usr/bin/muelle, X-KDE-Wayland-Interfaces=…
│     ├─ <app-id>-settings.desktop
│     ├─ <app-id>.metainfo.xml       # AppStream (software centers)
│     ├─ muelle.service              # systemd user unit
│     ├─ icons/hicolor/…             # generated from assets/brand
│     ├─ aur/PKGBUILD                # Arch / CachyOS / Manjaro
│     ├─ rpm/ · deb/                 # extra metadata if the Tauri bundler isn't enough
│     └─ udev/                       # Phase 9 only, if hidraw access is ever needed
├─ scripts/linux/                    # NEW: bash, shellcheck-clean
│  ├─ dev.sh                         # build + run dock and settings from the tree
│  ├─ measure.sh                     # the measure.ps1 equivalent (section 10.3)
│  ├─ sway.sh                        # sourced by the others: a Sway of their own
│  ├─ harness.sh                     # sourced by the tests: start the dock, read the screen
│  ├─ bus.sh · bus.conf              # sourced by the others: a session bus and a stand-in portal
│  ├─ restore-desktop.sh             # lifeline: restore the Plasma panel and anything Muelle changed
│  ├─ test-headless.sh               # run protocol tests inside a headless compositor
│  ├─ test-geometry.sh               # the same for sizes, scales and pixel formats
│  └─ test-theme.sh                  # the same for the desktop's light and dark
├─ spikes/linux/                     # NEW: Phase 0 prototypes, a crate of their own
└─ .github/workflows/
   ├─ linux.yml                      # fmt, clippy, tests and headless tests on Ubuntu, apart from ci.yml
   └─ release.yml                    # + Linux job: deb, rpm, AppImage, checksums, signatures
```

---

## 9. Feature mapping: Windows → Linux

Tier column: **K** = KDE, **W** = wlroots family, **C** = COSMIC, **G** = GNOME (via extension). "—" means not planned.

| Feature (Windows) | Linux mechanism | Phase | K | W | C | G |
|---|---|---|---|---|---|---|
| Dock window, glass, shadow, rounded corners | layer-shell surface per output + background-effect blur; the blur region is built from rectangles to follow rounded corners | 2 | ✓ | ✓ | ✓* | 10 |
| Magnification, springs, labels, bounce | `muelle-core` + frame callbacks | 2 | ✓ | ✓ | ✓ | 10 |
| Light/dark theme, accent | Settings portal (`color-scheme`, `accent-color`), live | 2 | ✓ | ✓ | ✓ | 10 |
| Reserve screen space (AppBar) | layer-shell `exclusive_zone` | 2 | ✓ | ✓ | ✓ | 10 (struts) |
| Running apps, grouping, indicators | `ToplevelBackend` + app-id matcher | 3 | ✓ | ✓ | ✓ | 10 |
| Launch apps (`ShellExecute`) | Desktop Entry `Exec` (spec-correct quoting, no shell) in a systemd transient scope `app-muelle-<id>-<rand>.scope`; `xdg-activation` token; `DBusActivatable` apps through D-Bus | 3 | ✓ | ✓ | ✓ | ✓ |
| Activate, click-front-app-to-minimize, close | Toplevel requests | 3 | ✓ | ✓ | ✓ | 10 |
| Attention bounce | KDE `demands_attention` state. **Verify** the wlr equivalent (urgency is often absent). | 3 | ✓ | ~ | ~ | 10 |
| Pins, reorder, groups, folders | `muelle-config` + `muelle-core` roster (shared) | 3 / 5 | ✓ | ✓ | ✓ | 10 |
| Hide the system taskbar | Plasma panel: taken by default while Muelle runs, without a persistent change (D-11, section 14.1). wlroots: the user's bar (Waybar…) is left alone. GNOME: the extension hides Dash/Ubuntu Dock. | 4 | ✓ | — | ? | 10 |
| Auto-hide | `exclusive_zone = 0` plus a 1–2 px **edge-trigger layer surface** with an input region. Pointer-enter wakes the dock, with **no polling** (the Windows version samples the cursor every 80 ms). | 4 | ✓ | ✓ | ✓ | 10 |
| Intelligent hide (a window reaches under the dock) | KDE window geometry. wlr: degrade to "hide while a window is maximized or fullscreen on this output" (states only); Hyprland: optional geometry from its IPC socket. | 4 | ✓ | ~ | ~ | 10 |
| Fullscreen apps hide the dock | Usually free: the compositor stacks fullscreen windows above the `top` layer. Verify per compositor. | 4 | ✓ | ✓ | ✓ | 10 |
| Multi-monitor, per-display apps, mirrors | One surface per `wl_output`; hotplug through registry events | 4 | ✓ | ✓ | ✓ | 10 |
| Single instance, `--quit`, `--restore`, config reload | D-Bus well-known name and methods | 4 | ✓ | ✓ | ✓ | ✓ |
| Start at login | systemd user unit (`graphical-session.target`); XDG autostart fallback | 4 | ✓ | ✓ | ✓ | ✓ |
| Crash/hang recovery (guard) | systemd `Restart=on-failure` + `ExecStopPost`; fallback guard | 4 | ✓ | ✓ | ✓ | ✓ |
| Sleep/resume, display changes | logind `PrepareForSleep`; output events | 4 | ✓ | ✓ | ✓ | ✓ |
| Context menu, Quit, Options | Own drawn menus as layer-shell `xdg_popup` | 5 | ✓ | ✓ | ✓ | 10 |
| Jump lists | Desktop Entry `Actions` + recent files of that app (`recently-used.xbel`; on KDE, KActivities statistics: **verify**) | 5 / 9 | ✓ | ✓ | ✓ | ✓ |
| Drop files onto apps | `wl_data_device` `text/uri-list` → launch with files | 5 | ✓ | ✓ | ✓ | 10 |
| Recycle Bin | freedesktop Trash spec (`~/.local/share/Trash` + per-mount `.Trash-$uid`), inotify for full/empty state, empty and restore | 5 | ✓ | ✓ | ✓ | ✓ |
| Downloads stack, shortcuts folder | `XDG_DOWNLOAD_DIR` + inotify | 5 | ✓ | ✓ | ✓ | ✓ |
| Settings app | Tauri on WebKitGTK | 5 | ✓ | ✓ | ✓ | ✓ |
| Minimize animation (Genie) | **Compositor-native:** report the icon rectangle (`set_minimized_geometry` / `set_rectangle`); KWin's Magic Lamp effect then animates into the dock icon at no client cost. A custom Genie is possible only for minimizes Muelle starts itself (Phase 7, optional). | 3 / 7 | ✓ | ~ | ? | 10 |
| Live window previews, multi-window view | KDE screencast (privileged) + PipeWire; wlr/Hyprland image-copy-capture | 7 | ✓ | ✓ | ? | — |
| Minimized windows as thumbnails | Same capture path (only while visible, bounded) | 7 | ✓ | ✓ | ? | — |
| Menu bar: app in front, clock | Layer surface (top); active toplevel title and app; `timerfd` aligned to the minute with `TFD_TIMER_CANCEL_ON_SET` | 6 | ✓ | ✓ | ✓ | 10 |
| Tray icons | StatusNotifierItem host + dbusmenu. If the Plasma panel stays, register as an additional host. | 6 | ✓ | ✓ | ✓ | — |
| Network, volume, battery, Bluetooth | NetworkManager, PipeWire/PulseAudio (event subscription), UPower, BlueZ | 6 | ✓ | ✓ | ✓ | ✓ |
| Keyboard layout | KDE `org.kde.keyboard`; others are per compositor (Hyprland IPC, Sway IPC) | 6 | ✓ | ~ | ? | — |
| Power menu (sleep, restart, shut down, lock, sign out) | logind; sign-out is per desktop (KDE `org.kde.Shutdown`, GNOME SessionManager, compositor exit) | 6 | ✓ | ✓ | ✓ | ✓ |
| Force Quit / End task | KDE gives the pid: SIGTERM then SIGKILL after confirmation; otherwise the systemd scope of the app; never by name guessing | 6 | ✓ | ~ | ~ | ✓ |
| Search window (Win+S), Launchpad | Layer surface with exclusive keyboard while open; hotkey through the portal or kglobalaccel; sources: desktop entries, calculator, WordNet, files (Baloo on KDE, LocalSearch/Tracker on GNOME, filename fallback); KDE System Settings modules as "settings" results | 8 | ✓ | ✓ | ✓ | ✓ |
| Media card and controls (GSMTC) | MPRIS; artwork from `mpris:artUrl` (file or https, fetched off-thread, cached) | 9 | ✓ | ✓ | ✓ | ✓ |
| Music visualizer | PipeWire monitor of the default sink: **this is audio capture**, so opt-in with a privacy note, paused when hidden or muted | 9 | ✓ | ✓ | ✓ | ✓ |
| Weather card and popup | `muelle-weather` (shared); location: manual city or GeoClue2 (opt-in, coarse) | 9 | ✓ | ✓ | ✓ | ✓ |
| AI usage island | `usage/` providers moved to `muelle-usage`; Linux credential paths (`~/.claude`, `~/.codex`, `~/.gemini`…); the Claude Desktop fallback is Windows-only | 9 | ✓ | ✓ | ✓ | ✓ |
| Mascot, moments, clock card | Shared logic + Linux drawing; moments use UPower and NetworkManager events | 9 | ✓ | ✓ | ✓ | ✓ |
| Accessory battery | **UPower first:** the kernel (`hid-logitech-hidpp`, BlueZ Battery1) already reports many devices, with no permissions needed and event-driven updates. hidraw adapters only if needed (they need a udev `uaccess` rule). | 9 | ✓ | ✓ | ✓ | ✓ |
| Wallpapers in Settings | Per desktop: `plasma-apply-wallpaperimage`, GNOME `gsettings`, otherwise hidden | 9 | ✓ | — | ? | ✓ |
| App badges (unread counts) | `com.canonical.Unity.LauncherEntry` D-Bus signals (used by many apps, and by KDE's task manager) | 9 | ✓ | ✓ | ✓ | ✓ |
| Progress on icons | Same Unity LauncherEntry (`progress`) | 9 | ✓ | ✓ | ✓ | ✓ |
| Updates | AppImage: Tauri updater (**verify** deb/rpm support in the current plugin); packages: repository or "update available" notice | 5 | ✓ | ✓ | ✓ | ✓ |
| Volume mixer, battery saver, Bluetooth and sound menus | PipeWire/PulseAudio streams; `PowerProfiles`; BlueZ. Links open the desktop's own settings | 6 | ✓ | ✓ | ✓ | ✓ |
| Accessibility | AccessKit (`accesskit_unix`, AT-SPI) for the dock and menus | 11 | ✓ | ✓ | ✓ | ✓ |

✓ planned · ~ degraded · ? to verify · \* COSMIC blur support to verify.

The G column is the official support of Phase 10. A community extension, if there is one, says in its own README what it does (D-19).

### 9.1 New in Muelle since this plan was written (0.1.41 to 2026-12-23)

Reviewed so that Linux aims at today's Muelle and not at 0.1.40. Whoever syncs `main` into `linux-port` adds what is new.

| Feature (Windows) | Since | On Linux | Phase |
|---|---|---|---|
| Drag an app onto the Dock to pin it where it is dropped | 0.1.41 | `wl_data_device` with a `.desktop` file; the pin is its desktop-file ID | 5 |
| Search with an input method | 0.1.41 | `zwp_text_input_v3`, already planned | 8 |
| Dark media and AI usage popups | 0.1.41 | Shared setting, Linux drawing | 9 |
| Icon tile size, 75 to 125 % | 0.1.41 | Shared setting; the picture is drawn at that size | 5 |
| Dock shimmer, can be turned off | 0.1.43 | Not planned: it would draw frames all the time, against the rule of 0 wake-ups at rest | — |
| Persian and Turkish; Traditional Chinese | 0.1.44, 0.1.47; unreleased | Same strings. Labels need the Traditional Chinese face, not the Simplified one | 2 / 5 |
| File shelf | 0.1.45 | Drop with `wl_data_device`; copies in `$XDG_CACHE_HOME/muelle/shelf`, mode 0700, same limits, deleted on quit | 9 |
| Battery saver in the battery menu | 0.1.45 | `PowerProfiles` over D-Bus | 6 |
| Lock and sign out in the system menu, optional | 0.1.45 | logind; sign-out per desktop | 6 |
| Nearly opaque menus without transparency | 0.1.45 | Already the rule for the plate: glass only where the compositor blurs | 5 |
| Finder and plain-logo icons for File Explorer and Start | 0.1.46 | Not planned: the file manager and the launcher keep the user's icon theme | — |
| Intelligent hide with the desktop in front | 0.1.47 | Each dock stays hidden while a window reaches into it. KDE has the geometry; wlr only maximized and fullscreen | 4 |
| Mascot's act with sunglasses | 0.1.49 | Shared art and timeline (`muelle-companion`). It must end and leave nothing running | 9 |
| Media island reads "Not playing" instead of a saved song | 0.1.49 | Same rule with MPRIS: show only what a player reports | 9 |
| **Dock cards** for those without the menu bar: media, AI usage, system status, system monitor, shelf | Unreleased | See below | 6 / 9 |
| Own phrases, in the bar or as a card | Unreleased | Shared settings (`quotes`, `quote_change`); one `timerfd` for the next change, none if the phrase is fixed | 9 |
| Claude Code's notices over the Dock | Unreleased | Same notices, in a layer popup | 9 |
| Taskbar pins read outside the UI thread | Unreleased | Already the rule (section 10.2) | — |

**Dock cards.** On Windows, all that the menu bar shows can now also be a card in the Dock. That matters more on Linux:
- While the Plasma panel is away, so are its clock and tray (D-11). A status card can bring them back without the whole menu bar, so Phase 6 may start with it.
- Each service has **one** reader, which serves the bar and the card, and stops when neither is shown.
- Cards are off by default, can be reordered (`dock_widget_order`) and get shorter when there is no room. They show on the docks of all displays, and each popup opens on the display that was clicked.

**Only for Windows,** nothing to port: the minimize hook and its exceptions for games, desktop icons kept on their display, Quick Settings moved between scales, the taskbar and lock-screen fixes, Telegram's path, and the installer. Readers for wireless accessories (such as the Razer BlackShark V3 Pro) are only ported where UPower does not report the device.

---

## 10. Performance and resource budget

### 10.1 Targets (memory adjusted after Phase 0, D-13)

| Resource | Target (dock, release build) | Note |
|---|---|---|
| Memory at rest: private / PSS | **≤ 16 MB private** (`Private_Dirty` + `Private_Clean`), **< 25 MB PSS** | Measure from `/proc/<pid>/smaps_rollup`. RSS is misleading because it counts shared libraries. Windows: 16–17 MB private. |
| CPU at rest | **0 ms over 30 s** | `pidstat -u`, `/proc/<pid>/stat` |
| Wake-ups at rest | **0 per second** (menu bar clock: 1 per minute) | `perf trace -s`, `powertop`, `strace -c -f` |
| Frame time while magnifying | **p99 < 4 ms** at 1080p/1×; **< 6.9 ms** (144 Hz) at 4K/2× | Instrumented spans + `perf record` |
| Pointer move → commit | **< 1 frame** | Presentation-time feedback |
| Startup to first frame | **< 250 ms** with a warm cache; < 700 ms cold | `hyperfine`, timestamps in the log |
| Threads / file descriptors | **≤ 6 / ≤ 64** | `/proc/<pid>/task`, `/proc/<pid>/fd` |
| GPU memory | **0** | No GPU context (unless design B is chosen) |
| Binary (stripped) | < 8 MB | The text, SVG and TLS stacks cost more than on Windows. Track it. |
| Settings app | Informational only | Exists only while open |
| Watchdog (fallback only) | < 2 MB | — |

### 10.2 Rules (same as Windows §8.3, adapted)

- No periodic timers or polling except the clock and the bounded quota refresh. Everything else is an fd event.
- Nothing slow on the UI thread: no D-Bus round trips, disk scans, icon decoding or HTTP.
- Bounded queues with drop or merge policies. No unbounded channels.
- Disabled features release their resources: D-Bus match rules, inotify watches, PipeWire streams and capture sessions.
- Redraw only damaged regions; commit only when something changed; stop frame callbacks as soon as springs settle.
- Every phase ends with `scripts/linux/measure.sh`. A regression of more than 10 % on any row is fixed before the phase closes.
- Leak checks: repeat an action N times (open and close menus, hover 1,000 times, hot-plug outputs) and compare memory, fds and threads. **Short repeated runs, no 72-hour soak tests** (the decision of 2026-11-15).

### 10.3 Measuring on Linux

```bash
cargo build --release -p muelle-linux
scripts/linux/measure.sh        # 5 starts; waits 10 s, samples 30 s of rest once; prints the 10.1 table
scripts/linux/measure.sh --full # the same with 5 samples of rest, for the end of a phase
scripts/linux/measure.sh --bus  # with a session bus and a settings portal of its own; needs
                                # cargo build -p muelle-desktop --example fake-portal
```

Useful tools:

| Tool | Use |
|---|---|
| `smaps_rollup` | Memory |
| `pidstat -urwd 1` | CPU, memory, context switches and IO |
| `perf stat` / `perf record` / `cargo flamegraph` | Hot paths |
| `heaptrack` or `bytehound` | Allocations |
| `strace -c -f` | Syscalls and wake-ups |
| `powertop` | Wake-ups at rest |
| `WAYLAND_DEBUG=1` | Protocol traffic, e.g. to catch redundant commits |
| `hyperfine` | Startup |
| `valgrind --tool=massif` | Spot checks |

Measure on at least one Intel/AMD iGPU laptop on battery and one discrete NVIDIA system.

---

## 11. Phases

Relative sizes are rough, for one developer: **S** ≈ up to 1 week, **M** ≈ 1–3 weeks, **L** ≈ 3–6 weeks. They are not deadlines; adjust freely.

| Phase | State on 2026-12-23 |
|---|---|
| 0 Groundwork, 1 Foundations | Done |
| 2 The dock surface | In progress: labels, a measurement of the whole dock and a check on real desktops are left |
| 3 Live apps | Next |
| 4 and 5, then the beta | Planned |
| 6 to 11 | Planned, after the beta |
| GNOME extension | Not started here; open to a community contribution (D-19) |

### Stage A — Beta (Phases 0–5)

#### Phase 0 — Groundwork and risk spikes (M)

**Goal:** remove the big unknowns before writing product code.

Workspace and CI:
- Make the workspace build on Linux (section 7.3).
- Add an Ubuntu CI job running fmt, clippy and tests for the portable crates.
- Get Windows CI to approve the gating diff.

Spikes in `spikes/linux/`, each a small binary with a short written result:
- **(a) Glass:** a layer-shell rounded glass bar with blur on KWin, Hyprland and Sway. Check the blur region with rounded corners and the solid fallback.
- **(b) Render benchmark:** design A (tiny-skia + shm) against design B (subsurfaces + viewporter) at 1080p/1× and 4K/2×, at 60 and 144 Hz. Record frame time, CPU and PSS.
- **(c) KDE window list:** `org_kde_plasma_window_management` from an installed desktop file with `X-KDE-Wayland-Interfaces`. Confirm the interface is granted; test activation, minimize geometry and pid. **Also test it from an AppImage and from `cargo run`**, which decides packaging and the developer workflow.
- **(d) wlr window list:** `wlr-foreign-toplevel-management` on Sway and Hyprland.
- **(e) Edge trigger:** a 1 px layer surface wakes the dock on pointer enter, with no polling.
- **(f) Panel takeover:** find a **non-persistent** way to hide the Plasma panel. If only a persistent one exists, design the backup and restore.
- **(g) Text:** cosmic-text with Arabic and Hindi labels. Record memory with a minimal fontconfig-matched font set.

**Exit criteria:**
- Each spike has a result paragraph in section 20.
- Decisions D-01 to D-06 are confirmed or changed in the decision log.
- The Linux CI job is green.

#### Phase 1 — Shared foundations (S–M)

**Goal:** the shared crates work and are tested on Linux, with no behavior change on Windows.
- `muelle-config`: per-OS default paths (XDG) and a platform-neutral search hotkey with migration (the hotkey part is dropped, D-14). Gate the Windows-only store tests with `#[cfg(windows)]`, and add Linux tests for atomic replace and locking.
- Create `muelle-xdg`: desktop entries, `Exec` field codes, base dirs, icon theme lookup and the app-id matcher, with fixtures (Steam, PWA, Flatpak, Snap, Wine, Electron).
- Create the empty skeletons of `muelle-wayland`, `muelle-desktop` and `apps/dock-linux`, plus `scripts/linux/dev.sh`.
- Logging: `$XDG_STATE_HOME/muelle/muelle.log`, the same format as Windows, and stderr when run under journald.

**Exit criteria:** `cargo test --workspace` passes on Ubuntu and Windows CI, and the Windows release build is byte-for-byte unaffected in behavior (its test suite is the gate).

#### Phase 2 — The dock surface (M–L)

**Goal:** a static, beautiful dock that magnifies smoothly on KDE Plasma.
- Layer surface per output, anchored to the bottom (left and right edges through `muelle-core::frame`), with the exclusive zone.
- Glass, shadow, border, separators, labels, indicators and the running dot, drawn from the shared appearance tokens (`muelle-config::look`). The Material choices (Standard, Frosted, Clear, Liquid Glass) map to blur plus tint.
- Pinned apps from the config (desktop IDs) and icons through `muelle-xdg` + resvg (without a disk cache, D-18).
- Magnification, springs and labels with frame callbacks; input region equal to the dock silhouette; fractional scale; cursor shape.
- Theme through the portal (light, dark, accent), live.

**Exit criteria:**
- The table in 10.1 is met for memory, CPU at rest, wake-ups, frame time and startup.
- Snapshot tests of the rendered dock pass at 1×, 1.25× and 2×.
- Visual review against Windows screenshots.

#### Phase 3 — Live apps (L)

**Goal:** the dock reflects and controls running apps.
- The `ToplevelBackend` trait with KDE and wlr implementations (COSMIC optional).
- Grouping through the matcher; running indicators; the active app.
- Launching:
  - Desktop Entry `Exec` with correct field-code handling and no shell;
  - in a systemd transient scope, falling back to a double-fork when there is no systemd;
  - an `xdg-activation` token;
  - bounce on launch.
- Activate; click the front app to minimize; close; minimize geometry for the compositor's animation; attention bounce where available.
- Pins: add or remove from the context menu and by dragging; reorder; groups (shared roster); persistence.

**Exit criteria:**
- The dock tracks apps correctly through a full working day on KDE.
- Matcher fixtures cover the special-case families listed in 7.7.
- No UI-thread call exceeds 1 ms (instrumented).

#### Phase 4 — Desktop integration and safety (M–L)

**Goal:** Muelle can stay running all day, safely.
- Visibility: always, automatic (edge trigger), and intelligent (KDE geometry, degraded on wlr); fullscreen; multi-monitor and hotplug; the "All displays" mirrors.
- Single instance and D-Bus interface: `Quit`, `Restore`, `ReloadConfig`, `Capabilities`; CLI flags `--quit`, `--restore`.
- Lifecycle:
  - the systemd user unit, with XDG autostart as fallback;
  - SIGTERM handling;
  - sleep and resume;
  - **compositor restart** (socket lost → exit cleanly, so systemd restarts the dock);
  - the KDE panel takeover, on by default and without a persistent change (D-11, section 14.1).
- `scripts/linux/restore-desktop.sh` as the lifeline.

**Exit criteria:**
- Killing the dock (`kill -9`) restores everything within 2 s (the Windows criterion).
- Quitting, logging out, suspending and restarting KWin leave a correct desktop.
- The restore tests use a scratch backup file and never the developer's real panel (section 12.2).

#### Phase 5 — Interactions, Settings and the Beta release (L)

**Goal:** the first public build, for testers.
- Context menus (layer popups): app menu (Open, Quit, Keep in Dock, Show in folder), dock options, and Desktop Entry actions as a first jump list.
- Drag and drop files onto apps; the Trash (spec) with full/empty icon and drop-to-trash; Downloads and the shortcuts folder stacks.
- Settings on Linux:
  - platform filtering through capabilities;
  - Linux options (panel takeover, dock layer, use the compositor's minimize animation);
  - D-Bus reload;
  - autostart toggle;
  - diagnostics (distribution, desktop, compositor, protocol list, capabilities).
  - All new strings in all 14 languages.
- Packaging: `.deb` (Debian 12+/Ubuntu 24.04+), `.rpm` (Fedora 42+/openSUSE), AUR `muelle-bin` (and `-git`), AppImage (KWin does not give it the window list by itself, spike 0c, so its limits are documented). Also SHA-256 sums with a signature, AppStream metainfo and desktop files.
- Documentation: README Linux section (install, supported desktops, known limits, how to report bugs), and a CHANGELOG entry.
- A "Linux beta" note on the website (`muelle/`), if the maintainers agree.

**Beta exit criteria:**
- Install → dock on screen → autostart works on Fedora KDE and Kubuntu (or CachyOS), with no manual steps beyond the package manager.
- Uninstalling leaves the Plasma panel and the desktop exactly as they were (tested).
- The 10.1 budget is met and the measurement results are recorded in section 20.
- A known-issues list is published, and at least 5 external testers have used it for a week.

### Stage B — Feature parity and 1.0 (Phases 6–11)

These phases are independent enough to be reordered by user demand. Each one keeps the same rules: capability-gated, measured, reversible.

#### Phase 6 — Menu bar (L)

- A top layer surface per output (the "Each display shows the bar" option) with an exclusive zone, or auto-hide like the Windows version.
- The app in front and its name; the clock (minute-aligned `timerfd`).
- Built so that the same readers serve the Dock's status and monitor cards (section 9.1). The status card may come first.
- The status area: network, volume (with device list), battery, Bluetooth, keyboard layout, and the microphone/camera-in-use indicator (PipeWire nodes, **Verify**).
- The tray: SNI host with dbusmenu menus.
- The "Apple-like" menu: about this PC, settings, recent apps, Force Quit, sleep, restart, shut down, lock and sign out, with confirmations.
- System monitor (CPU, memory, network) from `/proc`, sampled **only while visible**, using the same interval rules as Windows.
- Optional, later: the global app menu (dbusmenu AppMenu registrar), where KDE apps support it.

#### Phase 7 — Previews, multi-window view, minimized windows, Genie (L)

- Capture backends: KDE screencast through PipeWire (privileged, the same desktop-file key), and `ext-image-copy-capture` on the wlr family. Capture **only while a preview is visible**, at the displayed size, with frame-rate limits.
- Hover previews with titles; scroll; close buttons; peek (`muelle-core::preview` is shared).
- Minimized windows as thumbnails (opt-in, as on Windows).
- An optional custom Genie for minimizes started from the dock (capture → animate → minimize). The compositor-native animation stays the default.

#### Phase 8 — Search and Launchpad (L)

- Extract `muelle-search-core` (search, calculator, history, launchpad, state, textfield, strings).
- The search window as a separate on-demand process, using a layer surface with exclusive keyboard, IME support (`zwp_text_input_v3`), and the global shortcut (portal or kglobalaccel; never by changing the user's Meta-key behavior without an explicit opt-in and restore).
- Sources:
  - apps: desktop entries;
  - settings: KDE System Settings modules, GNOME panels;
  - files: Baloo, LocalSearch, or a bounded filename walk;
  - calculator;
  - offline WordNet dictionary (a `scripts/linux` downloader);
  - web keywords.
- Launchpad grid from desktop-entry categories, with uninstall through PackageKit only after confirmation (**Verify** feasibility per package format), or hidden.

#### Phase 9 — Widgets and companions (M–L)

- Media card (MPRIS); weather card and popup (shared crate, GeoClue opt-in); clock card; mascot and moments; AI usage island (`muelle-usage`); the Dock cards for media, AI usage, shelf and phrases (section 9.1); app badges and progress (Unity LauncherEntry); accessory battery (UPower); music visualizer (opt-in); wallpapers in Settings (per desktop).
- Extract `muelle-i18n` and `muelle-companion` (mascot scripts and timing) when the first of these needs shared strings or logic.

#### Phase 10 — Desktop coverage (L)

- Tier 2 polish: Hyprland (IPC geometry for intelligent hide), Sway, niri, labwc, COSMIC. Each gets a short support-matrix entry.
- GNOME: a spike of the companion extension (option A in 4.3), measured against the community extension if there is one (D-19); then the official one, with extensions.gnome.org review, and a per-release update checklist.
- Optional: an X11 backend (EWMH through `x11rb`: `_NET_CLIENT_LIST`, `_NET_WM_WINDOW_TYPE_DOCK`, struts, `_NET_WM_ICON_GEOMETRY`), **only if users ask for it**.

#### Phase 11 — Hardening and 1.0 (M)

- Performance pass against 10.1 on 3 machines; repeated short leak tests for every interaction.
- Accessibility: AccessKit with AT-SPI (screen readers can name dock items and menus), full keyboard navigation, respect for reduced motion (portal or KDE settings) and high contrast.
- Security review (section 14.3); fuzz the Desktop Entry and `.trashinfo` parsers (`cargo fuzz`).
- Touch input (`wl_touch`: tap, long-press for menus), for Steam Deck desktop mode and 2-in-1 laptops.
- ARM64 builds (aarch64: Asahi, Snapdragon laptops, Raspberry Pi 5).
- Distribution channels: an official repository, COPR or OBS, PPA, a Nix package if contributed. Release automation.
- 1.0: documentation complete, support matrix published, the known-issues list empty of blockers.

---

## 12. Testing strategy

### 12.1 Automated

| Level | What | Where |
|---|---|---|
| Unit (pure) | `muelle-core`, `muelle-config`, `muelle-xdg` (parsers, matcher, Exec quoting, Trash spec, icon lookup), `muelle-weather`, extracted crates | Ubuntu **and** Windows CI |
| Rendering snapshots | Scene drawn to a buffer at 1×, 1.25× and 2×, light and dark, LTR and RTL. Compared with a tolerance, and reference PNGs are versioned. | Ubuntu CI |
| Protocol integration | Run the dock against a **headless compositor**: Sway (`WLR_BACKENDS=headless`) in CI on every PR (`linux.yml`; it does not run on a plain push to `linux-port`) for layer-shell, wlr toplevels and DnD; KWin (`kwin_wayland --virtual`) in a container, nightly, for the KDE window management. Tests start real clients (e.g., `foot`) and assert the dock's model. | Ubuntu CI / nightly |
| D-Bus | `dbus-run-session` with mock services (UPower, MPRIS, logind) built with zbus | Ubuntu CI |
| Settings | `pnpm test` (existing), plus platform filtering tests | Both |
| Packaging | Install and uninstall the `.deb` and `.rpm` in containers (`debian:12`, `ubuntu:24.04`, `fedora:latest`); check files, desktop entry validation (`desktop-file-validate`) and AppStream (`appstreamcli validate`) | Release workflow |

### 12.2 Safety rule for tests (Strongly recommended)

Tests never change the developer's real desktop configuration: no real Plasma panel, real autostart, real keyboard shortcuts or real wallpaper. They use temporary backup files, mock D-Bus services or a nested or headless compositor. This mirrors the rule in `scripts/Test-TaskbarRestore.ps1`.

### 12.3 Manual matrix (before each release)

| Axis | Values |
|---|---|
| Distributions | Fedora KDE (latest), Kubuntu or KDE neon, Arch or CachyOS, openSUSE Tumbleweed; post-beta: Ubuntu (GNOME), Fedora Workstation, Pop!_OS (COSMIC), an immutable one (Bazzite or Kinoite) |
| Compositors | KWin; Hyprland and Sway (Tier 2) |
| Scale | 100, 125, 150 and 200 % (fractional) |
| Displays | single; dual with different scales; hot-plug |
| GPU | Intel/AMD; NVIDIA proprietary |
| Themes | light, dark, accent colors, Breeze and a third-party icon theme |
| Languages | English, Spanish, Arabic (RTL), Hindi |
| Situations | fullscreen video and games (Steam, Proton), suspend/resume, KWin restart, logout, uninstall while running |

---

## 13. Packaging, distribution and updates

### 13.1 Formats

| Format | For | Notes |
|---|---|---|
| `.deb` | Debian, Ubuntu, Kubuntu, KDE neon, Pop!_OS, Mint | The Tauri bundler. Dependencies: WebKitGTK 4.1 (Settings), fontconfig. Build on the **oldest supported base** (e.g., Ubuntu 22.04 or Debian 12 container) for glibc compatibility. |
| `.rpm` | Fedora, openSUSE, Nobara | The Tauri bundler. On immutable Fedora variants it needs `rpm-ostree install` (document it). |
| AUR (`muelle-bin`, `muelle-git`) | Arch, CachyOS, EndeavourOS, Manjaro | Very relevant for KDE and Hyprland users. |
| AppImage | Any distribution, no root | KWin does not grant its window list to an AppImage by itself (spike 0c). So it works in full only on Tier 2, or needs an installer step that copies the binary to `~/.local/bin` with a desktop file. |
| Flatpak | — | **Not for the dock** (recommended). The sandbox would need host app launching (`flatpak-spawn --host`), wide D-Bus access and host filesystem reads for desktop entries and icons, which defeats the sandbox and would likely be rejected by Flathub. Reconsider for Settings alone only if a use appears. |
| Nix | NixOS | Welcome as a community contribution. |

### 13.2 Installed files (native packages)

- `/usr/bin/muelle` and `/usr/bin/muelle-settings`.
- `/usr/share/applications/<app-id>.desktop`, with `X-KDE-Wayland-Interfaces=org_kde_plasma_window_management,…`; final list in Phase 0c and Phase 7.
- `/usr/share/applications/<app-id>-settings.desktop`.
- `/usr/lib/systemd/user/muelle.service`. It is **not enabled globally:** the user enables it from the first run or from Settings, so a system install doesn't take over every account's desktop.
- `/usr/share/metainfo/<app-id>.metainfo.xml`, `/usr/share/icons/hicolor/*/apps/<app-id>.png|svg`, `/usr/share/muelle/` (data, the WordNet download target is per user).

### 13.3 App ID (Open: decide before the first package)

Use a reverse-DNS ID the project controls: `io.github.crafter_station.Muelle` (GitHub-based; underscores because hyphens are discouraged in D-Bus names), or a domain the project owns. Once released, it is hard to change: it names the desktop files, the D-Bus name and the config directory.

### 13.4 Updates and signing

- AppImage: Tauri updater (`latest.json` with the `linux-x86_64` entry) with the existing updater signing key.
- deb and rpm: update through a repository (best) or show "update available" in Settings with a link (beta).
- Every release artifact: `SHA256SUMS` plus a signature (minisign or GPG, Open). Document verification in the README.
- The release workflow builds Linux artifacts in containers and attaches them to the same GitHub release as Windows.

---

## 14. Safety, reversibility, security and privacy

### 14.1 Restoring the user's desktop (Strongly recommended)

This is the most important lesson from Windows. It was learned the hard way as recently as 2026-12-14: the Windows dock's own auto-hide was recorded as the user's preference, and the taskbar stayed hidden after uninstall.

1. **Prefer changes that vanish on their own.** If Muelle's change exists only while it runs (a runtime hide, a stacking order, an inhibitor), a crash or uninstall cannot strand the user. Spike 0f looks for this first.
2. **If a persistent change is unavoidable** (never for the Plasma panel, D-11):
   - **Opt-in**, with an explanation in Settings.
   - Record the original values **once**, in `$XDG_STATE_HOME/muelle/desktop-original.json`, before the first change. **Never record a value that Muelle itself set.** Keep the first known value in memory too, in case the file is removed by another process.
   - Restore before showing the panel again; restore on quit, SIGTERM, `ExecStopPost`, `--restore`, and from Settings.
   - Distribution packages cannot run code inside user sessions at uninstall. So the **next login without Muelle** must still be correct. Either (a) the change is non-persistent, or (b) an autostart entry `muelle-restore.desktop` owned by the package restores the backup when the binary is gone. The package's removal removes that entry too, so (b) needs care. Prefer (a), and **verify**.
   - `scripts/linux/restore-desktop.sh` documents the manual lifeline.
3. **Never change other shared preferences silently:** the Meta key, the KWin minimize animation, the wallpaper, global shortcuts. When an option needs one, ask, back it up and restore it.

### 14.2 Wayland security model: work with it

- Use privileged protocols only through their documented mechanism (KDE desktop-file declaration). Never ask users to disable compositor security.
- No keyloggers, no global pointer sampling, no reading other apps' memory. The edge trigger and the portals provide what is needed.

### 14.3 Security

- Refuse to run as root (uid 0), with a clear message.
- **Launching:**
  - parse `Exec` per the spec and pass an argv;
  - never use `sh -c` with untrusted text;
  - desktop files from user-writable locations are treated as user choices, as the desktop does;
  - validate `TryExec`.
- **D-Bus interface:**
  - session bus only;
  - methods validate their inputs;
  - no method executes arbitrary commands or paths supplied by callers;
  - Settings and the dock trust only the same user's session bus.
- **Files:** config and state at mode `0600` and directories at `0700`. Atomic writes (`rename`) with `fsync` before the swap.
- **Network:** no listening sockets. Outgoing requests are only for features the user enabled (weather, AI quotas, updates), with timeouts and bounded retries (existing policy).
- **Parsers** for untrusted input (desktop files, `.trashinfo`, XBEL, artwork, SVG icons) are bounded in size and fuzzed (Phase 11). SVG rendering uses `resvg` with external file access disabled.
- **Supply chain:** `cargo deny` (licenses, advisories, duplicate crates) in CI; lockfile committed; release builds in clean containers.

### 14.4 Privacy (same as Windows)

- No telemetry.
- The location is coarse and stored only if the user enables it (`muelle-config` already rounds it).
- Logs avoid user names and paths where possible, and diagnostics redact them.
- The music visualizer and the microphone/camera indicator are opt-in and explained.

---

## 15. Way of working

[LINUX.md](https://github.com/crafter-station/Muelle/blob/linux-port/LINUX.md) has the short version for a first contribution.

These are the project's existing conventions (`CONTRIBUTING.md`, `plan.md` §3.1–3.2), so the Linux work fits in. Ismail may adapt the process as needed, while keeping the parts that protect the Windows release.

| Area | Convention |
|---|---|
| Code style | `rust-best-practices` skill: borrow before clone; `Result` instead of `panic!`; no `unwrap()`/`expect()` outside tests; `thiserror` in libraries, `anyhow` in apps; `// SAFETY:` on every `unsafe` block. |
| Comments | English only, and only where the code can't say it (design decisions, workarounds, invariants, safety). |
| Checks | `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --locked`, `pnpm --dir apps/settings test` and `build`. Run them on Linux and make sure Windows CI stays green. |
| Formatting | Run rustfmt on the files you change; avoid reformatting files you didn't touch (other contributors work in parallel). |
| PRs | One problem per PR, small and focused. Use the Problem / Solution / Verification / Evidence structure from `CONTRIBUTING.md`. Include before/after measurements for performance-sensitive changes, and screenshots or a short video for visual or animation changes. State what you could not test (e.g., "not tested on NVIDIA"). |
| Branches | Work on a branch of your fork, such as `linux/labels`, and open the PR against **`linux-port`**. The maintainers bring `main` into `linux-port` after Windows releases, and `linux-port` into `main` when a stage is ready, behind the Linux target only, so Windows never ships half-done Linux code. |
| Changelog | Every user-visible change gets an entry in `CHANGELOG.md` → `[Unreleased]`, English and Spanish. Prefix Linux-only entries with "Linux:" / «Linux:». |
| AI tools | Welcome, as in the rest of the project. You answer for the change: read it, test it and be able to explain it, and say what you did not test. |
| Translations | New UI text goes into all 14 languages (`apps/settings/src/i18n/*.json` and the dock strings). |
| Plan updates | At the end of each phase, add a "Result of phase N" entry to section 20: date, what was done, measurements, deviations and decisions. This is the same habit as `plan.md` §7. |
| Shared crates | Changes to `muelle-core`, `muelle-config`, `muelle-weather` or any extracted crate are reviewed by a Windows maintainer too. They must keep Windows behavior identical unless agreed. |
| Issues | Start the title with "Linux:"; maintainers add the label `platform linux`. Give the distribution, desktop and version, compositor, GPU, scale and the end of the log. |
| Testing on your machine | Use a nested compositor (`kwin_wayland --windowed`, or `sway` nested) or a separate user account for risky work such as the panel takeover, so a bug never breaks your own session. |

---

## 16. Risks

| # | Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|---|
| R1 | KWin refuses `org_kde_plasma_window_management` for Muelle (AppImage, future policy) | Low for packages, certain for a plain AppImage | High | Spike 0c: granted to an installed program with its desktop file. Native packages with a stable path. Fallback: a KWin script (JS loaded through `org.kde.kwin.Scripting`) that exposes the window list over D-Bus. |
| R2 | CPU raster misses the frame budget at 4K/144 Hz | Medium | Medium | Spike 0b; design B (subsurfaces); damage-limited redraw; cached mip levels. |
| R3 | The non-persistent takeover of the Plasma panel (D-11) fails on some Plasma or KWin version | Low–Medium | High | Found and tested in spike 0f, not yet in a real session. If the scripts are refused, the dock leaves the panel alone and coexists; it never falls back to a persistent change. |
| R4 | GNOME extension maintenance burden | High | Medium | Tier 3; a community extension only with an owner, apart from the Rust code (D-19). If nobody maintains it, it is marked as such and nothing else depends on it. |
| R5 | Protocol churn (staging protocols change) | Medium | Low–Medium | Capability detection; feature flags per protocol version; protocol crates pinned and updated deliberately. |
| R6 | App-id matching errors (wrong icon, duplicate entries) | High | Medium | Fixture-driven matcher tests; a diagnostics view of unmatched windows; a user override (pin by window class). |
| R7 | Linux work slows down or breaks Windows releases | Low–Medium | High | cfg gating, binary naming (7.3), Windows CI as a gate, shared-crate reviews. |
| R8 | WebKitGTK issues (NVIDIA, Wayland) in Settings | Medium | Low | Diagnostics workaround; Settings is optional to the dock running. |
| R9 | Fragmented audio, network and tray stacks across distributions | Medium | Low | D-Bus standards first (NetworkManager, UPower, SNI, MPRIS); hide features whose services are absent. |
| R10 | Scope creep before the beta | High | Medium | Stage A is strictly Phases 0–5; anything else waits or is recorded as a decision. |

---

## 17. Things worth knowing (beyond the obvious)

1. **There is no global cursor position on Wayland.** Every feature that sampled the cursor on Windows (edge reveal, the menu bar's hover checks) must become surface-local events (enter, leave, motion) on the dock's own surfaces.
2. **The client renders every animation frame.** The Windows "DWM animates, the dock sleeps" model doesn't exist on Wayland, so the frame scheduler and damage tracking are core architecture, not polish.
3. **Fractional scaling is per output and can change at runtime.** Re-render icons at the new device size; never upscale cached bitmaps.
4. **The dock's surface is taller than the dock.** The magnified icons and labels need room above the glass. Keep that area transparent, outside the input region, and outside the exclusive zone (the same as `LABEL_ROOM` on Windows).
5. **Steam, Proton and Wine games** are a large share of KDE users' windows. Match `steam_app_*` and Wine ids well, or the dock will look broken to that audience.
6. **Immutable distributions** (Bazzite, Kinoite, SteamOS, Silverblue) can't install `.rpm`/`.deb` normally. Document `rpm-ostree` layering or the AppImage path.
7. **NVIDIA proprietary drivers** are where Wayland apps most often fail. The CPU-raster path avoids most problems, but test it.
8. **Virtual desktops and KDE Activities:** decide whether the dock shows running apps of all desktops or only the current one (a new option, like "Apps shown" for displays on Windows).
9. **XWayland apps** have `WM_CLASS` instead of `app_id`, and some backends report them differently. Test old X11 apps (e.g., some Java and Wine apps).
10. **Startup notification:** use `xdg-activation` tokens and the bounce until the window appears, with a timeout, so the dock never bounces forever.
11. **Session restore:** Plasma restores apps at login. The dock must start fast and match restored windows without a launch bounce.
12. **Locale and formats:** the clock uses `LC_TIME`; the language follows `LANG`/`LC_MESSAGES`, mapped to Muelle's languages (the existing "Auto").
13. **Packaging the WordNet dictionary:** keep the per-user download script, as on Windows; don't bundle large data into packages.
14. **Licenses:** protocol XML files carry their own licenses (mostly MIT/X11, some LGPL in KDE's). Generated bindings are fine, but list them in `THIRD-PARTY` notices; `cargo deny` checks the crates.
15. **ARM64** is growing on Linux (Asahi, Snapdragon X). Keep the code free of x86 assumptions; add builds in Phase 11.
16. **Accessibility on Wayland** depends on AT-SPI through AccessKit. A custom-drawn dock is invisible to screen readers without it.
17. **Touch and pen:** Steam Deck desktop mode and convertible laptops. A dock that ignores `wl_touch` is unusable there.
18. **Do not compete with the desktop's own services.** Muelle must not become a notification daemon, a polkit agent or a screen locker. Leave those to Plasma or GNOME.
19. **The Windows website and README promise "Windows 10 and 11".** Update public wording only when the beta is real, and label it beta.

---

## 18. Lessons carried over from Windows (`plan.md` §12 and recent fixes)

| Windows lesson | Linux application |
|---|---|
| §12.1 Restored windows opened behind ("it closes when I open it") | Always pass `xdg-activation` tokens when launching or activating. Test focus on every backend. |
| §12.5 The dock took about 1 minute to appear at boot | Start with `graphical-session.target`; draw the dock before any slow work; the first frame waits at most 50 ms for icons (D-18). |
| §12.6 Invisible or blocked dock: recovery | systemd restart policy, compositor-loss handling, `--restore` lifeline. |
| #230 / 2026-12-14: a backup of the user's taskbar preference was overwritten with Muelle's own value | Record originals once; never record Muelle's own value; restore before un-hiding (14.1). |
| #235: mirrors on secondary displays never hid and covered windows | Every per-output surface follows the same visibility rules. Add a test for each rule with several outputs. |
| §8.2.4: an idempotent recomposition fixed a loop of 18 recompositions in 20 s at rest | Ignore the dock's own exclusive-zone and configure events; compare scene keys before re-laying out. |
| §8.2.2: the GPU device cost 46 MB and WARP 1 MB | No GPU context in the always-on process unless measured otherwise. |
| Short repeated leak tests instead of a 72-hour soak test (2026-11-15) | Same method on Linux. |

---

## 19. Decision log

Format: one entry per decision.

```
### D-NN — Title (date, author)
Context: …   Decision: …   Alternatives: …   Consequences: …   Status: proposed | accepted | replaced by D-MM
```

Initial entries. Only D-10 is still **proposed**. D-12 to D-19 came up during the work:

| ID | Decision | Section | Status |
|---|---|---|---|
| D-01 | Wayland only for the beta; X11 optional later | 3, 4 | Accepted |
| D-02 | KDE Plasma as Tier 1; wlroots family and COSMIC Tier 2; GNOME Tier 3 through an extension | 4 | Accepted |
| D-03 | Native Wayland client (SCTK), no GUI toolkit in the dock | 5.2 | Accepted |
| D-04 | CPU raster into shm; subsurfaces for magnification only if Phase 4 needs them | 5.3 | Accepted, measured again in Phase 4 |
| D-05 | `zbus` on one background thread; one UI loop on `calloop` | 5.6, 5.7 | Accepted |
| D-06 | Same workspace; cfg gating; Linux binary `muelle-linux` installed as `muelle` | 5.1, 7.3 | Accepted |
| D-07 | Reuse the Tauri Settings app with capability filtering | 5.8 | Accepted |
| D-08 | Native packages and the AUR first, AppImage as an extra, no Flatpak for the dock | 13 | Accepted |
| D-09 | A systemd user service replaces the resident watchdog where available | 7.4 | Accepted, tested in Phase 4 |
| D-10 | App ID `io.github.crafter_station.Muelle` (or a project domain) | 13.3 | **Proposed** |
| D-11 | The Plasma panel is taken by default, never persistently | 14.1 | Accepted |
| D-12 | How Windows code is gated | 7.3 | Accepted |
| D-13 | At most 16 MB of private memory at rest | 10.1 | Accepted |
| D-14 | The search hotkey stays text, without a migration | 7.5 | Accepted |
| D-15 | `muelle-xdg` has its own parsers, and `muelle-config` uses it | 7.2 | Accepted |
| D-16 | Where `muelle-xdg` goes beyond the specifications | 7.7 | Accepted |
| D-17 | The log also goes to stderr under the journal or in a terminal | 11 | Accepted |
| D-18 | Icons are drawn by a process of their own, without a cache on disk | 5.5 | Accepted |
| D-19 | A community GNOME extension is welcome beside the main dock | 4.3 | Accepted; no contribution confirmed yet |

### D-12 — Phase 0 cfg gating: how §7.3 was applied (2026-12-17, Linux port)
Context: `cargo check --workspace` stopped on Linux in `windows-future` (16 errors). The `windows` crate itself pulls it in, so `--keep-going` could not reach any Windows-only package until the `windows*` dependencies were gated.
Decision: gating only, no logic changed. (1) Every `windows`, `windows-core`, `windows-numerics`, `windows-collections` and `windows-future` dependency, dev-dependencies included, moved under `[target.'cfg(windows)'.…]` in `muelle-shell`, `muelle-search`, `apps/dock` and `apps/settings/src-tauri`. (2) `#![cfg(windows)]` at the top of `muelle-shell` and `muelle-search` `lib.rs`. (3) Deviations from §7.3: `spikes` has no `lib.rs` but 22 programs, so its whole `[dependencies]`/`[dev-dependencies]` tables became `cfg(windows)` tables and every top-level item of each `src/bin/*.rs` got `#[cfg(windows)]`, plus a `#[cfg(not(windows))] fn main()` that prints "<spike> runs on Windows only." and exits 1. `apps/dock/src/main.rs` and `apps/settings/src-tauri/src/main.rs` got the same treatment (every top-level `mod`, `use` and item, not only the `mod` lines, because they also import `windows`). Settings is gated as a whole for now; splitting it into `src/platform/linux.rs` (§7.3, D-07) waits for the phase that ports it.
Alternatives: `#![cfg_attr(not(windows), no_main)]` on the spikes (passes `check` but fails to link with `cargo build`/`test`); moving each spike's body into a module (large diff, breaks `crate::` paths of the `#[path]`-shared dock files).
Consequences: on Windows the dependency set and code are identical (every added cfg is true there); this needs the Windows CI to confirm, as it cannot be built here. On Linux `cargo check --workspace --all-targets` passes; `muelle-core`, `muelle-config`, `muelle-weather` tests pass (195 passed, 1 ignored). Cargo reports "unused dependency" manifest warnings on Linux only (`anyhow`, `muelle-*`, `png`, `sha2`, Tauri plugins), harmless. Building Settings on Linux makes tauri-build write an untracked `gen/schemas/linux-schema.json`, not committed. Linux dock and Settings programs print "Windows only" and exit 1.
Since then: the same pattern was applied to `crates/muelle-hook` and to the new Windows spikes that came with upstream v0.1.43, v0.1.44 and v0.1.47, and the `build.rs` of `muelle-hook` and `apps/dock` return early when the target is not Windows. Every sync with upstream can bring new ungated code; `linux.yml` shows it.
Status: accepted (2026-12-22; the Windows CI has passed on every merge since)

### D-02 — KDE Plasma first (2026-12-17, Linux port)
Context: Phase 0 needs an order for the spikes and a first target.
Decision: accepted as proposed. Tier 1 is KDE Plasma; tier 2 the wlroots family and COSMIC; tier 3 GNOME through an extension in Phase 10. The spikes run in plan order, (a) to (g), under `spikes/linux/`, each with a paragraph in §20.
Alternatives: run the KDE-specific spikes (c, f) first and keep (b), (d), (g) light.
Consequences: the first spike PR carries this entry.
Status: accepted

### D-04 — Rendering: CPU raster, subsurfaces only if Phase 4 needs them (2026-12-17, Linux port)
Context: spike (b) (§20): design A (tiny-skia + shm) meets the §10.1 frame-time targets but uses 69–70 % of a core while magnifying at 4K/2× and 144 Hz; design B (subsurfaces + `wp_viewporter`) uses about 1 % in the client and 1–3 points more in the compositor.
Decision: A is the baseline. Phase 4 optimizes the magnification path (exact-size icon cache, integer blits, plate drawn once as slices) and measures again with the (b) benchmark; if A still uses more than about 25 % of a core at 4K/2× and 144 Hz, only the magnification path moves to B.
Alternatives: B from the start (lowest client CPU, but whole-pixel positioning, more surfaces, compositor GPU time not measured); A with no threshold.
Consequences: Phases 1–3 draw with tiny-skia into shm. Phase 4 has a measurement gate. Not tested yet: a real Plasma session, NVIDIA, fractional scale, GPU time.

Note (2026-12-22): the plate of Phase 2 is still drawn on the CPU into shm, but without tiny-skia: it has only rounded boxes and circles, whose coverage is a short formula. tiny-skia comes with the first icons.
Status: accepted

### D-11 — Plasma panel: taken by default, never persistently (2026-12-18, Linux port)
Context: the dock and the Plasma panel share the bottom edge. The proposal made the takeover opt-in, so by default both would sit there and collide, which defeats the purpose of the dock. Spike (f) (§20) found a way that never changes the user's settings file and gives the panel back about 0.3 s after the dock dies.
Decision: while Muelle runs on Plasma it takes the panels on the dock's edge by default, without the user having to turn it on. The change must leave no persistent trace: the user's panel settings are never changed, and the panel returns when the dock quits, crashes or is uninstalled. This replaces "opt-in" wherever this plan says it about the panel, and rules out the persistent takeover of §14.1 (2) for the panel.
Alternatives: opt-in (the two collide until the user finds the option); a persistent change with backup (can strand the user, as on Windows).
Consequences: Phase 4 builds on `take.js`, `guard.js` and `give.js`. While the panel is away its clock and tray are too, until Muelle's own menu bar (Phase 6). Open for Phase 4: what the dock does where Plasma or KWin refuses the scripts, and whether Settings offers a way to keep the panel. To verify first: a real Plasma session, logout, KWin restart, several outputs.
Status: accepted

### D-01 — Wayland only for the beta (2026-12-18, Linux port)
Context: GNOME 50 and Plasma 6.8 have no X11 session (§3.1). Spikes (a) and (c) to (f) found a Wayland way for the glass, the window lists, the edge trigger and the panel takeover.
Decision: accepted as proposed. The beta runs on Wayland sessions only; an X11 backend stays an optional Phase 10 item, only with demonstrated demand.
Alternatives: an X11 backend from the start (a second window, input and drawing path for a shrinking audience).
Consequences: no support for the X11 sessions of Xfce, Cinnamon and MATE in the beta. X11 apps still appear through XWayland; how the window lists report them is not tested yet.
Status: accepted

### D-03 — No GUI toolkit in the dock (2026-12-18, Linux port)
Context: the spikes drew and shaped text without a toolkit. Drawing alone used 1.3–5.3 MB (b), text in three scripts 4.0 MB PSS (g); each is a separate small program, so the numbers do not add up to a dock. §5.2 estimates 30–60 MB per process for GTK4 (not measured here).
Decision: accepted as proposed: a native Wayland client with SCTK, tiny-skia and cosmic-text.
Alternatives: GTK4, Qt/QML, iced or libcosmic (§5.2).
Consequences: menus, tooltips, keyboard navigation and accessibility are our own work. Settings stays a separate Tauri program (D-07).
Status: accepted

### D-05 — calloop for the UI, zbus on one background thread (2026-12-18, Linux port)
Context: spikes (a), (b) and (e) ran on `calloop`; (b) used one thread, and (e) slept without polling while idle. No spike used `zbus`.
Decision: accepted, with a condition on `zbus`. Its first use (Phase 2, the portal theme) is measured with and without it: PSS, Private_Dirty, threads and wake-ups at rest. If the dock then misses a target of §10.1 because of it, this decision is reopened before more D-Bus services are added.
Alternatives: `zbus` inside the UI loop; libdbus or sd-bus bindings (a C library, less code of our own in the process).
Consequences: one measurement gate in Phase 2.
Result (2026-12-22): confirmed. With `zbus` the dock uses 1.5 MiB more private memory, two more threads (its own and the one of `async-io`), five more open files and a program 1.38 MiB larger; no CPU time and no wake-ups at rest (§20). The program is the tight one: 1.45 of the 1.5 MB that were set as its limit. Measured again with the complete dock at the end of Phase 2.
Status: accepted

### D-06 — One workspace, binary `muelle-linux` (2026-12-18, Linux port)
Context: the Linux work so far, with the spikes in the same workspace, kept the Windows CI green (929 tests passed, the same before and after spike (g)).
Decision: accepted as proposed: the same workspace with cfg gating (D-12); the Cargo binary is `muelle-linux`, installed as `/usr/bin/muelle`.
Alternatives: a separate Linux workspace under `linux/` (§5.1).
Consequences: Linux dependencies enter the shared `Cargo.lock`, so every such change runs the Windows CI and is checked to leave the Windows package set unchanged.
Status: accepted

### D-13 — Memory target: 16 MB private (2026-12-18, Linux port)
Context: §10.1 asked for less than 25 MB PSS and said to confirm or adjust it after Phase 0. The Windows dock is listed there with 16–17 MB private.
Decision: the Linux dock uses at most 16 MB private memory (`Private_Dirty` + `Private_Clean`) at rest. 25 MB PSS stays as the upper limit that also counts its share of common libraries.
Alternatives: keep only 25 MB PSS (allows a dock heavier than on Windows).
Consequences: checked with the first running dock in Phase 2 and at the end of each phase; a miss is explained before work goes on. Windows and Linux count private memory differently, so this is a target, not an exact comparison. Languages with large fonts (Chinese, spike (g): 7.4 MB of clean font pages) are reported on their own row.
Status: accepted

### D-14 — The search hotkey stays as it is (2026-12-19, Linux port)
Context: §7.5 and Phase 1 asked for a platform-neutral hotkey and a migration from Windows virtual-key codes. The file never held such codes: `config.json` stores text such as `Win+S`. The codes exist only in memory, in `Hotkey`, after the text is parsed.
Decision: deviation from §7.5. `Hotkey` and the file format do not change and there is no migration. On Linux `Win` means the Super key. Tests in `muelle-config` (`store/tests/linux.rs`) fix this: the text is read as the `MOD_WIN` modifier and saved unchanged.
Alternatives: a new type with modifiers and key names, plus a migration (changes shared Windows code and gains nothing in the file); writing `Super+S` on Linux (a file copied to Windows would lose its shortcut, because the parser only knows `Win`).
Consequences: one config file works on both systems. Phase 8 translates `Hotkey` to what the portal or `kglobalaccel` expects, and Settings may show `Win` as "Super" on Linux.
Status: accepted

### D-15 — `muelle-xdg` parses the files itself and `muelle-config` uses it (2026-12-19, Linux port)
Context: the dock needs desktop entries, `Exec`, base folders, icon lookup and window matching (§7.2). The log and the caches need the same folder rules as the settings file.
Decision: `muelle-xdg` has its own small parsers; its only dependency is `thiserror`, already in the workspace (and since Phase 2, outside Windows, `rustix`, to ask whether a file may be executed). `muelle-config` takes its Linux path from it, through a dependency that exists only outside Windows. Only what Phases 2 and 3 need was written; the Trash, `user-dirs.dirs`, `recently-used.xbel` and autostart files of §7.2 come with the phases that use them.
Alternatives: existing crates for entries and icons (more packages in the shared `Cargo.lock`, and the special cases of §7.7 would still be ours); a second copy of the folder rules in `muelle-config` (the two could drift apart).
Consequences: the crate compiles and is tested on Windows too, but nothing in the Windows programs uses it. The list of applications does not check that an entry's program is installed (neither `TryExec` nor the program in `Exec`); the pins and the menus must do that, since Phase 2 with `is_installed`.
Status: accepted

### D-16 — Where `muelle-xdg` goes beyond the specifications (2026-12-21, Linux port)
Context: real desktop files break the rules, and the specifications leave some cases open.
Decision: (1) `Exec` accepts single quotes, quotes inside an argument and a backslash outside quotes, as GLib does (Wine and others write them). A file name is never put into the middle of quoted text, so it cannot become part of an `sh -c` script; an unknown field code is an error. (2) When several applications claim a window's name under one rule, the only one without `NoDisplay=true` wins; otherwise the next rule decides, so no match is picked at random. `OnlyShowIn` and `NotShowIn` are not looked at. (3) When two icon folders are equally far from the wanted size, the one whose own size is nearest wins, then one that is not `Scalable`, then the larger one, which is what GTK picks.
Alternatives: the strict text of the specifications (some installed applications would not start); the first match found (depends on the order of the folders).
Consequences: a window may stay without an application; the dock must show it all the same (Phase 3).
Status: accepted

### D-17 — The log goes to stderr under the journal or in a terminal (2026-12-21, Linux port)
Context: Phase 1 asked for stderr only under journald.
Decision: lines go to the file always, and to stderr when it is the journal (`JOURNAL_STREAM` names the real stream, not just an inherited variable) or a terminal, for development. The folder is created with mode 0700 and the files with 0600; existing ones keep their mode.
Alternatives: always stderr (a dock started by autostart may have it in a file without a size limit, such as `~/.xsession-errors`).
Consequences: format, file names and the 256 KB limit are those of the Windows log, in separate code. Rotation takes a lock on the folder, because two processes rotating at once lost lines.
Status: accepted

### D-18 — Icons are drawn by a process of their own, without a cache on disk (2026-12-22, Linux port)
Context: icon files come from any installed program. resvg has no limit of time or memory, and the dock is built with `panic = "abort"`, so one file could end it.
Decision: (1) SVG and PNG files are drawn by the dock's own program, started again with an argument that is not documented: 512 MiB of address space and 2 s of CPU time (or less, where the dock itself has less), 3 s in all, an empty environment, ended with the dock. Only pixels of exactly the expected size are taken. (2) resvg without text, fonts and compressed files; nothing outside of the file is read. (3) An app that is not installed (`TryExec` and `Exec` are both checked) has no place in the dock; the settings keep it. (4) No cache on disk for now: 12 icons are there after 0.1 s without one. It comes if 12 icons take more than 500 ms or 40 more than 1 s on a computer that is not slowed down, or if the gray boxes disturb in a real session. (5) At rest, with 12 icons at 4K/2x, private memory without the program's own file stays within 3.0 MiB, and all of it within 7 MiB.
Alternatives: a thread in the dock (less code, but a file can end the dock); a second program for the drawing (less of the program mapped, but two files that must match); the limit of 6 MiB for everything that was planned first (the pages of the program file, about 3.5 MiB, move by half a MiB from start to start, whatever the code does).
Consequences: 26 new packages, for the Linux dock only, and 1.7 MiB more program. Each icon costs a process of about 4 ms per size in use. Icons and apps that are installed later are seen at the next start, or for icons with the next theme.
Status: accepted

### D-07, D-08, D-09 — Settings, packages and the service (2026-12-23, maintainers)
Context: the three were still "proposed", although later decisions already build on them (D-03 on D-07, D-11 on a program that is started again).
Decision: accepted as proposed. Spike (c) supports D-08: KWin gives its window list to an installed program with its desktop file, and not to an AppImage by itself.
Consequences: Phases 4 and 5 build on them. A better way found there replaces them with a new entry.
Status: accepted

### D-19 — A community GNOME extension is welcome beside the main dock (2026-12-23, maintainers)
Context: in [#232](https://github.com/crafter-station/Muelle/issues/232#issuecomment-8010195884) @StephenLovino offered a working GNOME Shell extension, a dock of type B (section 4.3), tried on Zorin OS 18 (GNOME 46, Wayland). This plan had rejected B unless A fails, but A does not exist yet, and GNOME users have nothing until Phase 10.
Decision: if its author sends it, it can go into `apps/dock-gnome` on `linux-port` as a community extension, under the rules of section 4.3 and with its author as its maintainer. Nobody has committed to it yet, so no phase depends on it. KDE stays first, and the extension is not part of the beta. If it is there by Phase 10, it is compared with a spike of option A (work per GNOME release, cost at rest and while magnifying, features) to choose the official one; if not, Phase 10 goes on with A.
Alternatives: only a reference in a fork (its users and fixes would be lost to the project); a separate repository (possible later, if its releases need their own pace); making it the main GNOME dock now (every feature written twice, before A was tried).
Consequences: the version of 2026-12-23 needs work before it is merged: it checks its settings file and the open windows once per second, all in one file of 4,100 lines, and its branch also has an older Rust dock of its own, which stays out.
Status: accepted

---

## 20. Phase results

*(Add an entry at the end of each phase: date, what was done, measurements against 10.1, deviations from this plan and the decisions taken.)*

### Phase 0 (done, 2026-12-18)

The workspace checks on Linux (D-12), `linux.yml` is green, Windows CI approved the gating. All seven spikes have a result below, and D-01 to D-06 are decided (§19), so the exit criteria are met.

| Spike | Result | Carries into |
|---|---|---|
| (a) Glass | Blur works on KWin with a rounded region; on Hyprland the user needs a layer rule; otherwise flat | Phase 2 |
| (b) Render | tiny-skia + shm meets the frame-time targets, but uses 69–70 % of a core at 4K/2× and 144 Hz | Phase 2, gate in Phase 4 (D-04) |
| (c) KDE window list | Granted to an installed program with its desktop file; an AppImage does not get it that way | Phase 3, D-08 |
| (d) wlr window list | One backend for Sway and Hyprland, without minimize | Phase 3 |
| (e) Edge trigger | A 1 px surface wakes the dock on all three compositors, no polling | Phase 4 |
| (f) Panel takeover | Non-persistent; the panel returns when the dock dies (D-11) | Phase 4 |
| (g) Text | Same glyphs as HarfBuzz in all 11 languages, about 2.7 MB for three scripts | Phase 2 |

Against §10.1: frame time was measured with real drawing (b), idle wake-ups in (e). Total memory, startup, threads and binary size need a dock that has everything in it, so they are first checked in Phase 2. The memory target is now 16 MB private (D-13).

Deviations: D-12 (how the gating was applied) and D-11 (takeover by default).

Still open, because every spike ran isolated: a real Plasma session, Plasma 6.7 and later, NVIDIA, several outputs, a real AppImage, `zbus` (D-05).

#### (a) Glass (2026-12-17)

Program: `spikes/linux`, binary `a-glass`: a 560×76 layer-shell bar with radius-20 corners drawn by tiny-skia into `wl_shm` (SCTK 0.21, `calloop`). Flags: `--blur auto|ext|kde|config|off`, `--region rounded|rect|none`. Run on Ubuntu 26.04 nested inside a GNOME Wayland session over a high-contrast stripe backdrop: KWin 6.6.7 (nested in a nested Sway so `grim` can capture it; KWin's screenshot D-Bus API refused the caller), Sway 1.11 and Hyprland 0.53.3. Scale 1× only.

- **KWin 6.6.7** offers `org_kde_kwin_blur` but not `ext_background_effect_manager_v1` (expected with Plasma 6.7; not tested). Blur behind a layer surface works. A `rounded` region (41 rectangles: one 1-px row per corner row plus the middle) follows the outline and the steps are invisible at 1×. A bounding-box or null region blurs the square corners outside the glass, a visible halo. So the dock must send the rounded region.
- **Hyprland 0.53** has no blur protocol. Layer surfaces blur from a config rule: `layerrule { match:namespace = …; blur = on; ignore_alpha = 0.1 }`. `ignore_alpha` makes the blur follow the drawn alpha, so the corners are clean without any region; without it the corners leak as on KWin. Without the rule there is no blur and the translucent tint over sharp content reads badly. A runtime `hyprctl keyword layerrule '…'` answered `ok` but had no visible effect (not investigated).
- **Sway 1.11** has no blur. The flat fallback (tint at 245/255 alpha, corners from alpha) looks right.
- The `ext-background-effect-v1` path (capabilities event, `set_blur_region`) is written but untested: no compositor here offers it.

Decisions: keep the §5.2 order `ext-background-effect-v1` → `org_kde_kwin_blur` → flat; KWin before 6.7 blurs through the old protocol. Always send a rounded region built from rows and rebuild it on resize and scale changes. On Hyprland the dock cannot request blur: document the layer rule (namespace to be fixed in Phase 2) and default to flat unless the user turns glass on (open question for Phase 2). Not tested: a real Plasma session, Plasma 6.7, SwayFX, NVIDIA, 2× and fractional scale (fractional scale belongs to spike (b)).

#### (b) Render benchmark (2026-12-17)

Program: `spikes/linux`, binary `b-render`, run by `spikes/linux/b-render-bench.sh`. A 12-icon layer-shell dock magnifies continuously under a synthetic cursor that sweeps across it every 1.5 s, using `muelle_core::magnify` with the Windows defaults (48 → 77 px, range 144). Design A: tiny-skia into two `wl_shm` buffers, only the dock's columns cleared, redrawn and damaged, icons from a three-level pre-scaled cache with a bilinear blit, drawn straight into `ABGR8888` when offered. Design B: 12 icon subsurfaces with buffers rendered once at 77 px, the plate as three subsurfaces (caps and a one-pixel column stretched by `wp_viewporter`), each frame only positions and viewport destinations, applied by one parent commit. Measured on an i5-11300H laptop on battery (`powersave` governor), Intel Iris Xe, release build, headless Sway 1.11 (GLES2) at each mode, 10 s after 2 s warm-up, two runs each (ranges below). "Work" is client time from the frame callback to the flushed commit; CPU is per cent of one core; PSS is the whole spike process.

| Mode | Design | Work p50 / p99 (ms) | Client CPU | Sway CPU | PSS |
|---|---|---|---|---|---|
| 1080p/1×, 60 Hz | A | 1.72 / 2.06–2.32 | 11 % | 2.9 % | 2.2 MB |
| | B | 0.03 / 0.05 | 0.65 % | 3.9–4.1 % | 1.3 MB |
| 1080p/1×, 144 Hz | A | 1.53 / 1.95–2.48 | 26–27 % | 5.9–6.1 % | 2.2 MB |
| | B | 0.02 / 0.05–0.06 | 1.4–1.5 % | 7.8–8.9 % | 1.3 MB |
| 4K/2×, 60 Hz | A | 5.9 / 8.2–8.9 | 36–37 % | 3.5–3.6 % | 5.3 MB |
| | B | 0.03 / 0.06–0.07 | 0.7 % | 3.9–4.1 % | 1.4 MB |
| 4K/2×, 144 Hz | A | 4.05 / 5.3–5.6 | 69–70 % | 5.7 % | 5.3 MB |
| | B | 0.02 / 0.05 | 1.4–1.5 % | 8.3–8.4 % | 1.4 MB |

- No missed frames in A; B missed 0–2 per run. Both use one thread and 9 fds. Forcing `ARGB8888` (swizzle from a scratch pixmap) adds about 0.1–0.5 ms and 1.2 MB at 4K/2×.
- The headless backend paces whole milliseconds: "60 Hz" ran at 62 Hz and "144 Hz" at 165 Hz (6.0 ms), stricter than the target. B's callbacks came about 0.3 ms later per frame (157 Hz); not investigated.
- A's 4K/2× work is higher at 60 Hz than at 144 Hz because the CPU clocks down between frames on battery; at 60 Hz the frame still has 16.7 ms.
- KWin 6.6.7 (virtual backend, 1080p/1×, 60 Hz, `--scale 2` refused to start): A 1.85 / 2.8 ms, 12 % CPU; B 0.03 / 0.06–0.19 ms, 0.7 % CPU; KWin itself 7–8 % with both. KWin offers no `ABGR8888`, so A swizzles there. B was not checked visually on KWin.
- Both designs looked the same in still screenshots at 1× and 2× (Sway). B moves and sizes subsurfaces in whole logical pixels (2 device pixels at 2×); jitter in motion was not judged.
- Against §10.1: A meets the frame-time targets (p99 < 4 ms at 1080p/1×; < 6.9 ms at 4K/2× and 144 Hz), but costs up to 70 % of a core while magnifying at 4K/2× and 144 Hz. B's client cost is near zero; the compositor's CPU rises by 1–3 points and its GPU time was not measured. Memory is far below 25 MB in both (no text, SVG or D-Bus yet).

Decision D-04: accepted on 2026-12-17 as recommended (§19). Recommendation: keep A as the baseline (it meets the frame budgets, positions with subpixel precision and is one surface), optimize the magnification path in Phase 4 (exact-size icon cache, integer blits, plate drawn once as slices) and measure again; if A still uses more than about 25 % of a core at 4K/2× and 144 Hz, move only the magnification path to B. Not tested: a real Plasma session, NVIDIA, fractional scale, GPU time, input-driven (not continuous) magnification.

#### (c) KDE window list (2026-12-17)

Program: `spikes/linux`, binary `c-windows`, checked by `spikes/linux/c-windows-test.sh`. It binds `org_kde_plasma_window_management` (KWin advertises v20; bound at v16), lists windows through `window_with_uuid` → `get_window_by_uuid`, can activate, minimize (after `set_minimized_geometry` on a surface of its own) and unminimize a window by app id, and prints every window event. Run against KWin 6.6.7 on the virtual backend (1920×1080, 1×) with its own data, cache and config directories and two `foot` windows; no real Plasma session.

- Access: KWin hides the global from a client unless an installed desktop file names the client's executable in `Exec` and lists the interface in `X-KDE-Wayland-Interfaces`:

| Case | Granted |
|---|---|
| No desktop file | no |
| `Exec` = absolute path of the binary, with or without arguments | yes |
| Started through a symlink, or `Exec` = a symlink to the binary | yes (paths are resolved) |
| `Exec` = bare name, binary on KWin's `PATH` | no |
| `Exec` = `env A=1 /absolute/path` | no |
| AppImage (simulated): `Exec` = the `.AppImage` file, program runs from `/tmp/.mount_*` | no |
| AppImage (simulated): `Exec` = the program inside the mount | yes |

So only the first word of `Exec`, an absolute path, is compared with the real executable. KDE's own `org.kde.plasmashell.desktop` uses `Exec=/usr/bin/plasmashell` the same way.
- Cache: a new desktop file took effect after 0.15–0.9 s without running `kbuildsycoca6`. A file rewritten in place kept the old entry for at least 2 s in our runs; a new file renamed over it worked. The grant is decided when the client connects, so the dock must start after its desktop file is in place.
- `cargo run -p spikes-linux --bin c-windows` was granted with a desktop file pointing at `target/debug/c-windows`: the developer workflow needs a local desktop file with the absolute target path, one per profile.
- Listing two windows took 0–1 ms after binding. App id, title, pid (the `foot` process), state and geometry arrive before `initial_state`. Activate, minimize and unminimize showed up in `state_changed` within 1–3 ms; a third window's map and unmap arrived live, and activation went back to the previous window. `set_minimized_geometry` was accepted without an error; the minimize animation was not judged (virtual backend).

Proposed for Phase 2 and §13: native packages install the dock's desktop file with an absolute `Exec` that is the installed binary itself, not a wrapper. An AppImage cannot get the window list through the desktop file that AppImage integration writes; it could write its own desktop file pointing at the mount path at each start and wait about a second before connecting (not tested), or run without the window list (pinned launchers only). This weighs against the AppImage as a full KDE build (D-08). A development script installs desktop files for `target/debug` and `target/release`. Not tested: a real Plasma session, Plasma 6.7, a real AppImage (`appimagetool` is not installed), Flatpak, the minimize animation, icons (`get_icon`), virtual desktops and activities.

#### (d) wlr window list (2026-12-18)

Program: `spikes/linux`, binary `d-windows`, checked by `spikes/linux/d-windows-test.sh`. It binds `zwlr_foreign_toplevel_manager_v1` (v3 on both), lists windows, runs activate, minimize (after `set_rectangle` on a surface of its own), unminimize and close by app id, and waits up to 500 ms for each requested state to come back. Run against Sway 1.11 (headless backend) and Hyprland 0.53.3 (nested in KWin's virtual backend: it needs `xdg_wm_base` v6, Sway 1.11 offers v5), isolated, with two `foot` windows. 10 runs on Sway, 50 on Hyprland, the same results in all of them.

| | Sway 1.11 | Hyprland 0.53.3 | KWin 6.6.7 (spike c) |
|---|---|---|---|
| Access for a normal client | yes, no desktop file or setup | yes, the same | only with a matching desktop file |
| Access for a sandboxed client (`wp_security_context_v1`, as Flatpak connects) | no, the global is hidden | no, the same | not tested |
| List, median | 0.1 ms | 0.15 ms | 0–1 ms |
| Activate, median | 0.7 ms | 0.3 ms | 1–3 ms |
| Minimize / unminimize | **no effect** | **no effect**; the request only appears on Hyprland's event socket (`minimized>>ADDRESS,1`) | works |
| Close, median | 1.2 ms | 2.2 ms | not tested |
| pid, geometry | not in the protocol | not in the protocol | yes |

- Access: nothing to install, so `cargo run`, native packages and an AppImage all get the list (an AppImage is not a security-context client; not run as a real one). A Flatpak gets neither the list nor, on both compositors, `wlr-layer-shell`: no dock at all. KWin offers neither `wlr-foreign-toplevel-management` nor `ext-foreign-toplevel-list`, as expected.
- Minimize: the protocol has the request, but both compositors leave the window where it is and send no state change or error. A window hidden the compositor's own way (Sway scratchpad, Hyprland special workspace, through `swaymsg` and `hyprctl`) stays in the list with the same state and output as any inactive window, so the list does not tell that it is hidden; `activate` reported it active in under 2 ms. Whether it was drawn on screen was not checked.
- Identity: the protocol has no pid. Both compositors also offer `ext-foreign-toplevel-list-v1`, whose identifier leads to the pid through their IPC: in Sway it equals `foreign_toplevel_identifier` in `get_tree`; in Hyprland its second half is the window address in `hyprctl clients` (observed, not a documented format; Hyprland also offers `hyprland_toplevel_mapping_manager_v1` for this, not tested). The wlr and ext handles of one window share no key except app id and title.

Proposed for Phase 3: one `wlr` backend for both compositors. Minimize is a capability that is off on Sway and Hyprland: no "minimize" in menus, a click on the active app's icon does not try it, and no Genie there. Hiding through the compositor's IPC would be an optional extra per compositor, later. App matching relies on the app id; pid only through IPC. Flatpak is not a target for tier 2 (D-08). Not tested: X11 windows through Xwayland, several outputs, other compositors (labwc, niri, Wayfire), a real session, a real Flatpak or AppImage, the attention state (not in the protocol).

The isolation script gained a last step: a Hyprland that aborted at start left a forked child that belonged to init and blocked TERM, so `isolate.sh` now also kills whatever still runs in its private runtime directory.

#### (e) Edge trigger (2026-12-18)

Program: `spikes/linux`, binary `e-edge`, checked by `spikes/linux/e-edge-test.sh`. One transparent 1 px layer surface per output sits on the bottom edge, as wide as the dock; `wl_pointer.enter` on it creates the dock surface (560×88, down to the edge), and 300 ms after the pointer has left both, a one-shot timer destroys it. The same binary moves a virtual pointer (`zwlr_virtual_pointer_v1`; on KWin `org_kde_kwin_fake_input`, granted to a separate copy through a desktop file, so the dock itself stays unprivileged). Run isolated against KWin 6.6.7 (virtual backend), Sway 1.11 (headless) and Hyprland 0.53.3 (nested in a virtual KWin), 1600×900 at 60 Hz; two complete runs gave the same answers.

| | KWin 6.6.7 | Sway 1.11 | Hyprland 0.53.3 |
|---|---|---|---|
| Push to the edge → enter, median / max of 20 | 0.4 / 1.1 ms | 0.3 / 0.5 ms | 0.3 / 8.0 ms |
| Enter → first frame callback of the dock, median / max | 9 / 27 ms | 16 / 19 ms | 0.8 / 3.3 ms |
| Times the process ran in 10 s, hidden, pointer still | 1 (see below) | 0 | 0 |
| The same, pointer moving elsewhere at 50 Hz | 0 | 0 | 0 |
| Layer `top`, under a fullscreen window | does not wake | does not wake | does not wake, unless the surface mapped after the window went fullscreen |
| Layer `overlay`, over a fullscreen window | wakes | wakes | wakes |
| Another 30 px panel on the edge, zone 0 | does not wake (the trigger is moved above the panel) | the same | the same |
| The same, zone −1, layer `top` | wakes only if the trigger mapped after the panel | the same | the same |
| The same, zone −1, layer `overlay` | wakes | wakes | wakes |
| Button held since a window (a drag) | no enter until the release | no enter until the release | no enter until the first motion after the release |
| Dock maps under a still pointer | enter moves to the dock | stays on the trigger until the pointer moves | stays on the trigger until the pointer moves |

- No polling: the process sleeps in `poll` without a timeout, and motion anywhere else on the screen does not wake it (Windows samples every 16–80 ms). The single run on KWin was also 1 in a 3 s and a 5 s window, so it is a leftover of the hide before it, not a rate. The process uses 4.2 MB RSS, 0.3 MB of it anonymous.
- Size: 1 px is enough. The compositors stop the pointer on the last row, also at scale 1.25, 1.5, 1.75 and 2 on Sway and Hyprland (not tested on KWin). The trigger takes the clicks on its row, so it should be only as long as the dock, as on Windows; the edge beside it did not wake the dock.
- Dwell: a one-shot timer started on enter and cancelled on leave. With 180 ms, a 60 ms touch did not show the dock and a 400 ms rest did.
- Two outputs one above the other (Sway, Hyprland): an output added at run time got its trigger. The shared edge does not stop the pointer, so a moving pointer can jump the 1 px row: steps of 1 px woke the dock 10 times out of 10, 5 px 2 of 10, 20 px never. The bottom edge of the lower output works normally.
- KWin's own way, `kde_screen_edge_manager_v1` (what it offers for auto-hide panels), works for an unprivileged client: KWin hides and shows the dock surface itself and no trigger is needed. It wants the pointer to keep pushing (5 of 5 visits with continued motion, about 95 ms after the first touch; 0 of 5 with a single push) and does nothing over a fullscreen window. The protocol file says regular clients must not use it and that it may change incompatibly.

Proposed for Phase 4: the trigger surface as tested, for all three compositors, with exclusive zone −1, 1 px thick and as long as the dock. Layer `top`: it keeps the dock hidden over fullscreen windows without knowing about them, as on Windows, except on Hyprland, where a trigger created while a window is fullscreen still wakes the dock. With another panel on the same edge, `top` depends on which one mapped last; either `overlay` plus the fullscreen state from the window list (spikes c and d), or the panel takeover (f), solves that. The dock must take the pointer's place from the trigger when it appears (no motion, no enter on Sway and Hyprland). KWin's protocol stays an option, not the base. A shared edge between outputs needs a thicker trigger or stays unsupported. Not tested: a real Plasma session and a real mouse, touch, dragging a file onto the hidden dock (drag and drop has its own enter event), left and right edges, outputs side by side, scaling and several outputs on KWin, whether the dock is visible in the composited picture (only the frame callback was measured), the slide-in animation.

#### (f) Panel takeover (2026-12-18)

Parts: `spikes/linux/f-panel/` (`take.js` and `give.js` run in plasmashell through `org.kde.PlasmaShell.evaluateScript`; `guard.js` is a KWin script loaded at run time through `org.kde.kwin.Scripting`), checked by `spikes/linux/f-panel-test.sh` with `e-edge` as the dock. No Rust program: the result is these scripts and two D-Bus calls. A real plasmashell 6.6.7 and KWin 6.6.7 ran nested in a headless Sway (1280×800, one output, default Plasma layout), with a private home, runtime directory and session bus and no system bus.

**There is a non-persistent way**, made of two halves; neither is enough alone.

1. *Mode, in plasmashell.* `panel.hiding = "autohide"` hides the panel and frees its reserved strip, but it also writes `panelVisibility` to the settings, which reach the disk about 10 s later. The shell's scripts see the same shared configuration object, so `take.js` puts the user's value (or its absence) back in the same call. The running panel is hidden; the file never holds our value.
2. *Guard, in KWin.* An auto-hide panel still opens when the pointer pushes the edge, which is where the dock lives; with the dock in front of it, it then stayed open. `guard.js` holds the panel below all outputs, takes it again when Plasma places it anew, and when the dock's last surface disappears it gives the panel back and unloads itself. KWin does this, so it needs nothing from the dock.

| Case | Result |
|---|---|
| User's mode: not set, always visible, auto-hide, dodge windows, windows go below | hidden, strip freed, and the same mode back after `kill -9`; `plasmashellrc` byte for byte the same 12 s into the takeover and 12 s after it |
| `kill -9` → panel shown at its place for good, 20 kills | median 292 ms, max 323 ms (300 ms of it is the guard's own wait; the target is 2 s) |
| SIGTERM, SIGINT, SIGHUP | given back |
| plasmashell killed and restarted while the dock runs | comes up in the user's mode, taken again by the guard |
| plasmashell killed, then the dock, then a new shell | the panel is normal, with no restore step |
| Dock killed and restarted at once | stays taken; given back after the last kill |
| Resolution changed | Plasma rereads the user's mode, the guard takes the panel again |
| Dock reserving 88 px | sits on the edge (with the KWin half alone it floats 46 px above it, because the panel's strip stays reserved; seen outside the script) |
| User picks another mode while taken | it is saved, and it is what they get back |
| Second panel at the top | untouched |
| Pointer pushes the edge | the panel stays out |
| Start menu (`activateLauncherMenu`) and a notification while taken | open at their usual places on screen (seen in screenshots, outside the script) |
| Without the guard: dock killed | the panel stays on auto-hide until `give.js` runs or the shell restarts |

- No backup file is needed: the user's setting never leaves its place, and `give.js` reads it from there. It is safe to run at any time, so `--restore`, `ExecStopPost` and `restore-desktop.sh` can all be the same call. Uninstalling while the dock is dead leaves nothing behind, and no `muelle-restore.desktop` is needed (§14.1, 2).
- Trap: reading `panel.hiding` answers `none` for "windows go below" (Plasma 6.6.7), so a backup made through it would change the user's setting. Read `panelVisibility` from the configuration.
- While KWin rearranges, the panel is at the edge for less than 1 ms before the guard moves it out, in the same event; no frame was caught showing it, but frames were not recorded.
- `loadScript` leaves nothing in KWin's settings. If KWin refuses the script, the dock should not take the panel at all. If the script is unloaded by someone else, the panel stays off screen until KWin next rearranges or the mode changes.

Proposed for Phase 4: D-11 (since accepted as on by default, §19), with these two halves; capability `panel_takeover` = both D-Bus services answer and the script loads; take only panels on the dock's edge; run `give.js` at every dock start that does not take the panel and in `ExecStopPost`, as a second way back. If Plasma ever closes the configuration trick, the persistent design of §14.1 is the fallback, with the value read from the configuration and not from `hiding`. Not tested: a real Plasma login, logout and KWin restart (the script dies with KWin, the dock loses its socket; `ExecStopPost` must cover it), several outputs, side panels, locked-down systems where Plasma refuses scripts, other Plasma versions, a user choosing auto-hide itself while taken (Plasma sees no change and does not save it), a hung dock (its surfaces stay, so nothing is given back).

#### (g) Text (2026-12-18)

Program: `spikes/linux`, binary `g-text`, checked by `spikes/linux/g-text-test.sh` and `spikes/linux/g-text/hb-check.py`. cosmic-text 0.19 (`std` and `swash` only) shapes labels and draws them into bitmaps in memory; no compositor is involved. The fonts come from libfontconfig: one file for the UI family at the start, then one more each time a label has characters without a glyph.

**Shaping is right in every language of the dock.** All strings of the 11 translation files, at weights 400, 500 and 600 and with two UI fonts (Noto Sans, and the variable Ubuntu Sans), gave the same glyphs, order, widths and offsets as the system's HarfBuzz with the same font files: 66 runs, 6,822 labels, 14,016 pieces, 0 different, 0 missing glyphs. Arabic joining and lam-alef, Hindi conjuncts and reordered vowel signs, `Claude Code (العربية)`, color emoji and an ellipsis on a right-to-left label were also checked by eye.

Memory and time (medians of 7 runs, release build, i5-11300H, warm page cache, 391 font faces installed, 13 px at 1×; kB):

| | PSS | of it font files | Private_Dirty | Ready after | One label, warm |
|---|---|---|---|---|---|
| Program start, no text yet | 1,300 | 0 | 360 | — | — |
| One English label, matched fonts | 3,450 | 40 | 960 | 7 ms | 12 µs |
| 8 labels in English, Arabic and Hindi, **matched** (3 files) | 4,040 | 510 | 1,080 | 11 ms | 32 µs |
| The same, through the `fc-match` program | 3,350 | 500 | 620 | 27 ms | 31 µs |
| The same, **every system font** (cosmic-text's default) | 9,890 | 5,360 | 2,070 | 26 ms | 364 µs |
| All strings of 11 languages, matched (5 files) | 26,880 | 9,490 | 14,960 | 73 ms | 18 µs |
| The same, every system font | 42,500 | 22,330 | 17,720 | 855 ms | 662 µs |
| Whole Arabic / Hindi catalog, matched | 4,970 / 4,760 | 430 / 260 | 2,080 / 2,060 | 19 ms | 15 / 21 µs |
| Whole Chinese catalog, matched | 11,860 | 7,420 | 2,000 | 13 ms | 8 µs |

- Text costs about 2.7 MB of PSS for English, Arabic and Hindi together, about 0.7 MB of it dirty, against the 25 MB target. The catalog rows also hold about 1 MB of finished bitmaps (RGBA, 4 bytes per pixel) per language; alpha-only bitmaps would need a quarter. Chinese is the heavy one: 7.4 MB of its font file, clean pages that the kernel can drop.
- libfontconfig keeps about 0.2–0.4 MB while it is open. `FcInit` counts its calls: after three, one `FcFini` frees nothing. With one `FcInit`, `FcFini` unmaps the caches. The first question takes about 6 ms, each later one 0.5 ms.
- Freeing the fonts and keeping only the bitmaps saves 0.5–0.9 MB, or about 8 MB in Chinese. It is worth it only there.
- The binary is 2.4 MB, an empty program with the same profile 0.3 MB: about 2.1 MB of the 8 MB budget.

Traps found, all handled in the spike:

- **Language before script.** fontconfig ranks the language above the font family. Asking for Arabic letters with `lang=en` gave DejaVu Sans, with `lang=ar` Noto Sans Arabic. Ask with the language of the missing letters, and keep the session's language if it uses that script (Persian stays `fa`).
- **`zh` is not enough.** `lang=zh` matches all faces of Noto Sans CJK and gives the Japanese one; `zh-cn` gives the Simplified Chinese one.
- **Use the face number.** A `.ttc` file has several faces. cosmic-text would take the first (Japanese), so the others are removed after loading. fontconfig puts the named instance of a variable font in the upper 16 bits of that number.
- **One label, several fonts.** An emoji and Chinese in one window title need two searches; stop only when a search brings no new font. A character that no font has must be remembered, or each label searches again.
- **Right-to-left with a width.** cosmic-text places such a line at the right end of the width, so a bitmap as wide as the text must subtract the leftmost glyph.
- **Measuring.** A freshly built binary looks 2 MB heavier in `Private_Dirty` until its pages reach the disk. Run `sync` first.

Proposed for Phase 2: cosmic-text as planned (§5.4), without its `fontconfig` feature, which only lists directories and loads everything; libfontconfig called directly for single faces, on demand, closed after each burst of lookups; label bitmaps cached as alpha. Arabic and Hindi need no bundled font where the distribution has one. cosmic-text sets no language on its shaping buffer, so forms that a font keeps for one language are not used (seen with HarfBuzz: a Turkish `i` in Ubuntu Sans, a wider Korean space); none of the 11 languages showed a wrong letter because of it, but Han text follows the chosen face only. Its glyph and font caches have no limit (read in its source, not measured), so the dock must bound or drop them. Not tested: a system without fonts for a script, other distributions' fonts, a cold disk cache, musl, a long run with changing window titles, the user's font setting in KDE and GNOME, sharpness next to the toolkits' own text (hinting, subpixel), and drawing into the dock's surface.

### Phase 1 (done, 2026-12-22)

The shared crates work and are tested on Linux, and Muelle on Windows behaves as before. The Linux dock exists as a program that writes its start to the log and ends; its window comes in Phase 2.

| Part | Result |
|---|---|
| `muelle-config` | Settings in `$XDG_CONFIG_HOME/muelle/config.json`; atomic replace and locking between processes tested on Linux; the hotkey did not change (D-14) |
| `muelle-xdg` | Base folders, desktop entries, `Exec`, installed applications, icon lookup and the app matcher, with cases for Steam, Chromium web apps, Flatpak, Snap, Wine, Electron and AppImage (D-15, D-16) |
| Skeletons | Empty `muelle-wayland` and `muelle-desktop`; `apps/dock-linux` with its log (D-17); `scripts/linux/dev.sh`, which runs the dock apart from the user's session |
| CI | `linux.yml` runs `cargo test --workspace`; `ci.yml` and `release.yml` were not changed for it |
| Upstream | Synced to v0.1.47 |

Exit criteria:

- **Linux:** `cargo test --workspace` passes locally on Ubuntu 26.04: 335 passed, 0 failed, 1 ignored. The CI job runs the same command from this change on; before, it tested the portable crates and the dock only (312 passed).
- **Windows:** the CI passed on every merge, with 1041 tests on the last one (936 after the v0.1.44 sync). What Windows compiles of the shared code did not change, except for an early return in two build scripts that only other targets take. The rest is `cfg` lines and code for other systems: two functions, `main` stubs, tests, and the `muelle-xdg` dependency of `muelle-config`. The Windows programs got no new external package.

Measured on one computer (Ubuntu 26.04):

- **Applications against GLib:** all 158 applications that GLib lists are found with the same data. 56 more entries appear because their program is not installed (D-15).
- **Icons against GTK 3** (158 applications, 7 theme and size pairs): 147 to 157 are the same. The differences are GTK's built-in icons, its extra Adwaita fallback, and at 22 px a 32 px icon where the specification's nearest is 16 px.
- **Mutation testing of the icon lookup and the matcher:** 576 mutants, 548 caught, 1 timeout. The 20 that no test caught change nothing observable or need a named pipe or a file swapped while it is read; the rest were skipped.

Not measured: the §10.1 table. There is no dock at rest yet, so `scripts/linux/measure.sh` (§10.2) does not exist either; both start in Phase 2.

Deviations: D-14 (no hotkey migration), D-15 (parts of `muelle-xdg` left for later), D-16 and D-17. `dev.sh` opens no nested compositor yet, because there is no window to show.

Still open: only a few real applications were matched; Steam, Wine and AppImage were tested with written cases, not with the programs. A `config.json` that is a symbolic link is probably replaced by a plain file on save (read in the code, not tried).

### Phase 2 (in progress)

Baseline of the first surface (2026-12-22): one plain 66x66 bar at scale 1, `ARGB8888`, without icons, text, D-Bus or animation. `scripts/linux/measure.sh`, 5 starts, the last one with 10 s of warm-up and 30 s of rest, from which all rows but the first are taken; headless Sway 1.11 with pixman, Ubuntu 26.04, power profile balanced, governor powersave:

| Row of §10.1 | Median | Limit |
|---|---|---|
| Start-up to the first frame | 15 ms | < 250 ms warm |
| Private memory, without shm | 1.03 MiB | ≤ 16 MB |
| PSS, without shm | 1.04 MiB | < 25 MB |
| CPU and wake-ups in 30 s of rest | 0 ms, 0 | 0, 0 |
| Threads / open files | 2 / 9 | ≤ 6 / ≤ 64 |
| Program | 1.05 MiB | < 8 MB |

The reserved space is the dock's thickness plus the gap to windows; Sway 1.11 and KWin 6.6 both add the margin to the edge themselves. Space is reserved even when the settings hide the dock, because hiding comes with Phase 4.

#### Size, scale and pixel format (2026-12-22)

The surface now has the room of the Windows dock around the bar: 44 px of shadow and half the growth of magnification at both ends, and inward the larger of 44 px and growth plus bounce. It reaches the screen edge, so the gap to the edge is part of the surface and of the reserved space, which stays 82 px by default. With 12 icons it is 924x127 (1.79 MiB of buffer at 2x). Only the bar takes the pointer (since magnification also a little around it, see below).

- **Length.** Only the compositor knows how much of the edge other panels leave, so the surface first spans the edge without a buffer, and gets its real size after the answer. When the output or its logical size changes, a second surface that reserves nothing and is never seen measures the edge again, while the dock stays as it is. (The dock itself cannot ask: it reserves space, so Sway places it before panels on lower layers and answers with the whole edge.) With too many icons they shrink, as on Windows, until 8 px are left at both ends.
- **Scale.** `wp_viewporter` with `wp_fractional_scale_v1`; without them whole scales. The surface is a multiple of 4 logical pixels at 1.25x and 1.75x, of 2 at 1.5x and of 20 at 1.05x, so the buffer is shown without resampling. New scales and sizes are acted on once per batch of events: one drawing per change.
- **Answers.** A `configure` does not say which request it answers. A `wl_display.sync` goes out just before each request, and what arrives before its reply is taken as older.
- **Pixels.** `ABGR8888` where offered (Sway, Hyprland), else `ARGB8888` (KWin 6.6).

| Checked | Sway 1.11 | KWin 6.6.7 | Hyprland 0.53.3 |
|---|---|---|---|
| Bar on the right pixels, sharp, at 1x, 1.25x and 1.5x on all three edges | yes | yes | yes |
| First frame already at the output's scale | yes | yes | no, one more frame |
| Scale changed while it runs | one drawing | one drawing | right in the end, one more drawing |
| Clicks beside, above and below the bar go to what is under them | yes | yes | yes |

Sway by `scripts/linux/test-geometry.sh` (also 2x, whole scales, `ARGB8888`, 40 pins, changes while it runs, two outputs, a panel); the clicks, KWin and Hyprland by hand, in the setup of spike (h).

`measure.sh` as for the baseline above: first frame 10 ms, private memory 1.07 MiB, PSS 1.08 MiB, 0 ms of CPU and 0 wake-ups at rest, program 1.10 MiB.

Known limits: a panel that opens later is seen only when the output changes. Sway places the dock before panels on lower layers and centers it on the whole edge, so a very long side dock can reach a few pixels over a panel at one end. On an output whose size the scale does not divide (1280 px at 1.5x) the captured picture was blurred by a fraction of a pixel; whether by Sway or by grim is not known.

#### The desktop's theme (2026-12-22)

`muelle-desktop` reads light or dark, accent, contrast and the icon theme from the settings portal with one `ReadAll`, and again after each change. The bar is light or dark; the other three are only logged until something uses them. The appearance chosen in the settings wins. Without a preference, a portal or a bus the dock is dark, as on Windows.

- **Signals.** The value in `SettingChanged` is not used: the portal joins several backends and passes on the signal of one whose value another one overrides. It only means "read again"; signals that arrive together become one reading, or a few. Signals sent to the dock alone, which any program can do, are ignored unless they come from the bus itself.
- **Icon theme.** Not a standard key: `org.kde.kdeglobals.Icons` `Theme`, else `org.gnome.desktop.interface` `icon-theme`, else `hicolor`. A name longer than 255 bytes, more than a folder can have, counts as none.
- **Portal.** Only the first reading may start it. An answer is waited for 5 s, on the D-Bus thread; the first drawing waits at most 50 ms (see "The plate"). If the portal ends, the last theme stays; if it comes back, it is read again. If the bus ends, so does the D-Bus thread; the one of `async-io` stays, asleep.
- **Threads.** `zbus` connects to a socket on a thread of the `blocking` crate, which then stays and wakes up twice a second. The dock connects itself and passes the socket on, which avoids that thread. Later services must not bring it back; the check at rest in `test-theme.sh` would show it.

`scripts/linux/test-theme.sh` checks the color on the screen, one drawing per change, and no wake-ups at rest, with a stand-in portal (`crates/muelle-desktop/examples/fake-portal.rs`). Up to 5 s after a reading there is one more wake-up, from its time limit.

The gate of D-05: `measure.sh --full` (5 starts, 5 x 30 s of rest), two release builds of the same tree, on the computer of the tables above. The runs were side by side, each with its own copy of the program; the first frame was measured again one after the other (2 x 15 starts).

| | Without `zbus` | With it, no bus | With it, bus and portal | Difference | Limit |
|---|---|---|---|---|---|
| Private memory | 1.09 MiB | 1.66 MiB | 2.60 MiB | +1.51 MiB | +3 MB |
| Threads | 2 | 2 | 4 | +2 | +2 |
| CPU and wake-ups in 30 s of rest | 0, 0 | 0, 0 | 0, 0 | 0 | 0 |
| Program | 1.10 MiB | 2.48 MiB | 2.48 MiB | +1.38 MiB (1.45 MB) | +1.5 MB |
| Open files | 9 | 9 | 14 | +5 | 64 in all |
| First frame | 11 ms | 10-11 ms | 10-11 ms | none | < 250 ms |

After 100 changes between light and dark: 2.56 MiB private, 14 open files, still 0 wake-ups; the buffers grow once from 0.13 to 0.26 MiB, for a second one.

On a light desktop the first frame was still dark in 31 of 40 starts, and the light one followed 1 to 2 ms later. Solved with the plate, below.

Read once from the real portal of a GNOME session, with the right values. Not tested: a real Plasma session, including whether its portal reports a changed icon theme.

#### The plate (2026-12-22)

The dock now has its plate: the four materials, light and dark, with rim, shadow, dividers and room for the dots of open apps. `apps/dock-linux/src/palette.rs` holds the numbers of `Theme::new` on Windows, `plate.rs` draws them, and `muelle-wayland` only hands out the buffer.

- **Glass or solid.** Glass is drawn only where the compositor blurs what is behind it; otherwise every theme is opaque, not only `Auto` as on Windows. High contrast is always opaque; Windows has no such rule for its dock.
- **Blur.** `ext-background-effect-v1` where it is offered, else `org_kde_kwin_blur`, else none. Both are followed while the dock runs. The region is made of whole logical pixels inside the round outline and goes out in the same commit as the buffer.
- **Drawing.** All layers come first and are cut at the outline once, together with the shadow, which is left out under the glass: a Windows shadow lies on the desktop that the blur covers, but here it would darken the glass. Corners, rings and shadow are kept as a quarter per size and scale; the length only matters for a bar too short to have a straight middle, so magnification will rarely make them anew.
- **First frame.** It waits for the first word from the portal, a theme or that there is none, for at most 50 ms, and not at all without a bus. On a light desktop 40 of 40 first frames were light, with one drawing each; the test lets 2 of 40 come late on a busy computer. A portal that needs longer, for example because it is only starting, still causes a change of color.
- **Room for the dots.** 9 px at the screen's edge while `show_indicators` is on. The default thickness stays 66; compact density gets 3 px more. This room does not shrink with the icons. The dots themselves show once the dock knows what runs (Phase 3).
- **`dock_shimmer`** is not read: the Linux dock has no moving highlight yet.

| Checked | How |
|---|---|
| Colors, masks, one cut, both pixel orders | Unit tests, and 22 pictures over light and dark squares in `apps/dock-linux/tests/plates` (`MUELLE_BLESS=1` writes them anew) |
| Place, round corners, shadow, divider at 1x, 1.25x and 2x, `ABGR8888` and `ARGB8888`; first frame; rest | `scripts/linux/test-glass.sh` in headless Sway, which has no blur |
| Blur, no halo at the corners at 1x and 1.25x, effect off and on, high contrast | By hand in a virtual KWin 6.6.7 with the older protocol |

`measure.sh --bus`, release builds before and after, on the computer of the tables above:

| | Before | After | Limit |
|---|---|---|---|
| Private memory, without shm | 2.54 MiB | 2.64 MiB | +1 MB |
| CPU and wake-ups in 30 s of rest | 0, 0 | 0, 0 | 0 |
| First frame, 2 x 15 starts | 11-12 ms | 11-12 ms | +10 ms |
| Program | 2.48 MiB | 2.54 MiB | |

A plate of 3600x132 pixels, about the width of a 4K screen at 2x, takes 1.1 to 1.25 ms with masks at hand (limit 1.5 ms) and about 5 ms the first time; one of 1900 on the side about 0.9 ms.

Not tested: `ext-background-effect-v1`, which no compositor here offers; a real Plasma session; GNOME, which has no layer shell. The shadow takes the Windows blur radius of 22 as two standard deviations, which is a guess: it has not been compared with a Windows screen.

#### Magnification (2026-12-22)

With the pointer on the dock the icons grow as on Windows: the same curve, range (three icons) and spring from `muelle-core`, with the speed of the Windows dock. Until icons are looked up, a gray box with round corners stands in every place; it later stands for an icon that is missing.

- **Where it starts and ends.** 5 px around the bar and as far as the screen's edge; it ends 15 px beyond what has grown. The place of the pointer decides, not only `enter` and `leave`, and so does the loss of its device. The input region follows, but only on entering and leaving. With several pointers the last that came onto the dock counts, also from beside it on the same surface; touch is left out. Reduced motion is not read, as on Windows.
- **Frames.** The first motion is drawn at once and already shows one step of the spring; after that the compositor's frame callback sets the pace, at most one drawing for each. A pointer that stands still gets one more callback, and then nothing runs. Changes of theme, scale and size do not wait for the callback.
- **Buffers.** Up to three, in a pool of their own that goes when the dock is at rest again. Each frame is drawn in full; the damage is what the old and the new picture fill. Partial drawing was not needed.
- **Pictures.** `picture.rs` keeps each at its size at rest, which is copied as it is, and at the largest size and its halves, for everything between, with bilinear filtering at any place between pixels. The bar's ends stay on whole pixels; dividers and dots do not. What moves is added to the rounded place at rest, so nothing jumps at the start or the end.
- **A bar that is as long as the screen** is cut at the end of its surface while it grows.

`measure.sh --hover`: 12 icons, each with a striped picture of its own with a soft edge, a pointer that sweeps over them for 10 s; headless Sway 1.11 (pixman), power profile balanced, governor powersave. From the frame callback to the commit:

| Output | Format | p50 | p99 | Most | Limit (p99) | CPU of one core |
|---|---|---|---|---|---|---|
| 1920x1080 at 1x, 60 Hz | `ABGR8888` | 0.81 ms | 1.78 ms | 1.94 ms | 4 ms | 7.0 % |
| 1920x1080 at 1x, 60 Hz | `ARGB8888` | 0.71 ms | 1.63 ms | 1.95 ms | 4 ms | 6.7 % |
| 3840x2160 at 2x, 144 Hz | `ABGR8888` | 1.83 ms | 4.07 ms | 8.48 ms | 6.9 ms | 37 % |
| 3840x2160 at 2x, 144 Hz | `ARGB8888` | 1.94 ms | 4.19 ms | 5.97 ms | 6.9 ms | 38 % |

Between runs on the same day the p99 went from 1.0 to 1.8 ms and from 3.3 to 4.4 ms. By `wp_presentation` no frame was late and none was discarded. The CPU at 4K and 144 Hz is above the 25 % of D-04, which is a limit of Phase 4. The pictures alone take 0.37 ms (1x) and 1.25 ms (2x) at p99. A bar with one icon, whose masks are made anew for each length, has a p99 of 4.5 ms at 2x.

| | Before | After | Limit |
|---|---|---|---|
| First frame, median of 9 | 11 ms | 11 ms | +10 ms |
| CPU and wake-ups in 30 s of rest | 0 ms, 0 | 0 ms, 0 | 0, 0 |
| Private memory at rest, 12 icons, 1x | 1.79 MiB | 2.06 MiB | |
| Private memory while it moves, 2x, with 12 striped pictures | 1.82 MiB (at rest) | 3.64 to 3.75 MiB | +2 MB, which the highest run just reaches |
| shm at 2x: at rest / while it moves | 1.79 MiB | 1.79 / 5.38 MiB | |
| Program | 2.48 MiB | 2.66 MiB | |

| Checked | How |
|---|---|
| Sizes of the icons under the pointer, three edges, 1x, 1.25x and 2x; the picture at rest afterwards the same to the pixel; where it starts and ends; no drawing and no wake-ups under a pointer that stands; device gone; magnification off; theme, scale and output size changed meanwhile; 40 pins | `scripts/linux/test-hover.sh` in headless Sway |
| 1,000 quick and 40 slow visits of the pointer: private memory, shm, open files and threads as before | the same |
| Blur follows the bar without a halo, 1x and 1.25x; nothing runs under a pointer that stands; the same picture at rest | virtual KWin 6.6.7, by hand, on single pictures |

Not tested: a real screen, where trembling of the bar's ends would show; a real Plasma session; from the motion to the screen, which needs both. All follow at the end of the phase. The frames are to be measured again with real icons.

#### Icons (2026-12-22)

The dock shows the icons of the pinned apps from the desktop's icon theme (D-18). A thread that is only there while it has work looks the files up and has them drawn, for one pair of sizes (at rest and largest) after the other. The first drawing waits 50 ms at most; what comes later replaces a gray box, or the picture of the old theme or size. XPM files are never found by name. Groups are gray boxes.

Release build, headless Sway 1.11, pixman, on mains power, 12 real icons (8 SVG, some with filters and embedded pictures, and PNG), no cache:

| | Before | With icons | Limit |
|---|---|---|---|
| First frame, 1080p/1x | 11 ms | 66 to 74 ms | 150 ms |
| All 12 icons / 40 different ones | | 69 to 99 / 182 to 191 ms | 500 ms / 1 s |
| Frame p99, 1080p/1x and 4K/2x/144 Hz | 1.78 and 4.19 ms | 1.06 and 3.14 ms | 4 and 6.9 ms |
| Private memory at rest, 4K/2x: without the program file / all | | 2.6 / 5.9 to 6.3 MiB | 3.0 / 7 MiB |
| More while magnified | 1.82 to 1.93 MiB | below 0.1 MiB | 2 MB |
| CPU time and wake-ups at rest; threads; files | 0, 0 | 0, 0; 2; 10 | 0, 0; 6; 64 |
| Program | 2.68 MiB | 4.37 MiB | +3 MiB, 8 MiB in all |

The pictures are now part of the memory at rest, which is why magnification no longer adds to it. The process that draws took 3.5 ms (median of 60 SVG files at 96 and 154 px, at most 15 ms) and at most 13.4 MiB.

Known limits: with the CPU held at a quarter of one core, 40 icons need 0.9 s, about half a second of it with gray boxes. On battery the frames at 4K/2x took about twice as long (p99 5.6 to 7.8 ms, the same with a build from before the last change), which is above the limit at times. Not tested: a real Plasma session, a real display, an icon that runs into the limit of memory (that the limit is set is tested).

Two traps. resvg draws what lies outside of the drawing's own area; the dock cuts it off. And a program that was just built, or lies on a tmpfs, has its code counted as `Private_Dirty`, so that field alone says little.

#### Labels outside the dock's surface (2026-12-22)

Program: `spikes/linux`, binary `h-label`, run by `spikes/linux/h-label-test.sh`: a dock of 400x100 with a label of 120x32 that is a `wl_subsurface` above it, outside the dock's own surface, both drawn at the fractional scale through `wp_viewporter`. The label is made of black and white lines of one buffer pixel, so resampling would show as gray. Headless Sway 1.11 (pixman; at 1.25x also GLES2), virtual KWin 6.6.7, Hyprland 0.53.3 nested in a virtual KWin; scales 1, 1.25 and 1.5; four positions, three of which are not on whole pixels at 1.25x.

| Question | Sway | KWin | Hyprland |
|---|---|---|---|
| The label is on screen in full | yes | yes | yes |
| Its lines stay sharp at every position and scale | yes | yes | yes |
| The dock stays where it is | yes | yes | yes |
| Empty input region: the click goes to the surface below | yes | yes | yes |
| Full input region, for comparison: the label gets the click | yes | yes | yes |

So the dock's surface needs no empty space for labels: they become subsurfaces with an empty input region in the PR that draws text. The compositor puts a label on whole pixels, so its distance to the icon may differ by one device pixel. Not tested: real displays, a label that reaches past the output, moving labels, a label width whose buffer size has to be rounded.

Two traps for later tests. KWin's `--virtual --scale N` has no effect with a fresh configuration: it writes the new output down with scale 1, so the script changes that file and starts KWin again. Nested Hyprland gets no buffers from NVIDIA's driver and shows nothing; the script hides that card from both compositors.

---

## 21. Glossary

| Term | Meaning |
|---|---|
| Compositor | The program that draws all windows on Wayland (KWin, Mutter, Hyprland, Sway…). It is also the window manager. |
| Layer shell | A Wayland protocol for panels, docks and overlays: anchored to screen edges, stacked in layers, optionally reserving space. |
| Foreign toplevel | The Wayland name for "other apps' windows" as seen by a taskbar or dock. |
| Exclusive zone | The strip of screen a layer surface reserves, so maximized windows don't cover it (the AppBar equivalent). |
| Desktop entry | A `.desktop` file describing an app: name, icon, command, actions. |
| Portal | `xdg-desktop-portal`: D-Bus APIs through which apps request desktop services (settings, files, shortcuts, screen capture) with user consent. |
| SNI | StatusNotifierItem: the D-Bus tray-icon protocol used by KDE and most modern apps. |
| MPRIS | The D-Bus interface media players implement for now-playing info and controls. |
| PSS | Proportional set size: memory with shared pages divided among their users. The honest per-process memory figure on Linux. |

---

## 22. References

- Wayland protocols explorer (support tables per compositor): https://wayland.app/protocols/
- `wlr-layer-shell-unstable-v1`: https://wayland.app/protocols/wlr-layer-shell-unstable-v1
- `ext-background-effect-v1`: https://wayland.app/protocols/ext-background-effect-v1
- `ext-foreign-toplevel-list-v1`: https://wayland.app/protocols/ext-foreign-toplevel-list-v1
- `wlr-foreign-toplevel-management-unstable-v1`: https://wayland.app/protocols/wlr-foreign-toplevel-management-unstable-v1
- KDE Plasma window management: https://wayland.app/protocols/kde-plasma-window-management
- KWin: no wlr-foreign-toplevel-management (bug 502647): https://bugs.kde.org/show_bug.cgi?id=502647
- KWin: no ext-foreign-toplevel-list (bug 483227): https://bugs.kde.org/show_bug.cgi?id=483227
- KWin privileged interfaces through `X-KDE-Wayland-Interfaces`: https://mail.kde.org/pipermail/kwin/2024-January/005306.html
- Plasma goes Wayland-only (KDE blog): https://blogs.kde.org/2025/11/26/going-all-in-on-a-wayland-future/
- GNOME 50 removes the X11 session: https://www.ghacks.net/2026/03/20/gnome-50-releases-with-x11-session-support-removed-and-wayland/
- GNOME adds ext-background-effect-v1: https://phoronix.com/news/GNOME-Mutter-Background-Blur
- GNOME Shell extension review guidelines: https://gjs.guide/extensions/review-guidelines/review-guidelines.html
- Freedesktop specifications (Desktop Entry, Icon Theme, Trash, Base Directory, Autostart): https://specifications.freedesktop.org/
- XDG Desktop Portal: https://flatpak.github.io/xdg-desktop-portal/
- systemd desktop environment integration (app scopes): https://systemd.io/DESKTOP_ENVIRONMENTS/
- smithay-client-toolkit: https://github.com/Smithay/client-toolkit
- Tauri on Linux (prerequisites and bundling): https://v2.tauri.app/
