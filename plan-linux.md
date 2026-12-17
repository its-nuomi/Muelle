# Muelle for Linux — Development Plan

| | |
|---|---|
| **Document** | Plan for porting Muelle (the macOS-style dock and menu bar) to Linux |
| **Owner** | Ismail |
| **Plan date** | 2026-12-15 |
| **Base version** | Muelle 0.1.40 (Windows), workspace at commit `26c90aa` |
| **Status** | Draft 1: a starting point for discussion |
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

---

## 1. Summary

Muelle today is a Rust workspace of about 117,000 lines that replaces the Windows taskbar. It contains:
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
| GNOME (Tier 3) | After the beta, through a small companion GNOME Shell extension. Mutter offers no layer-shell and no window-management protocol to third-party docks. |
| Dock rendering | A native Wayland client (`smithay-client-toolkit`). CPU rasterization (`tiny-skia`) into shared-memory buffers, with the compositor doing blur and composition. A Phase 0 benchmark decides between that and a subsurface scene graph. No GPU context in the always-on process, the same lesson as the Windows WARP decision (37 MB saved). |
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
| 0 % CPU at rest, no polling | Everything is a file descriptor in one event loop. There are no periodic timers except those the Windows plan already allows (the clock, once per minute; quota refresh, at most every 5 min). |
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
| **3** | GNOME 50+ | Phase 10, with a companion Shell extension | Best effort. Each GNOME release (every 6 months) may need an extension update. |
| Not planned | X11 sessions (Xfce, Cinnamon, MATE, LTS distributions) | Phase 10, optional, only with demonstrated demand | — |

### 4.2 Why KDE Plasma first (recommended, Open to change)

1. **Protocol completeness:** layer-shell, full window management, the standard blur, live previews through its screencast interface, and a native minimize animation driven by the dock icon's geometry (`set_minimized_geometry`).
2. **Audience:** KDE is the default on the distributions that grew most in 2025–2026 (CachyOS, Fedora KDE Edition, Nobara, Bazzite, SteamOS desktop mode, Kubuntu). Gamers and former Windows users are a natural audience for Muelle.
3. **No extension treadmill:** unlike GNOME, a KDE integration does not break with every release.
4. **Restore story:** the Plasma panel can be configured through the documented PlasmaShell scripting API, so the "hide the system taskbar and always give it back" promise can be kept (section 14.1).

**If Ismail's daily system is Hyprland or Sway,** starting with the Tier 2 backend is perfectly reasonable. The backends are independent and the plan's phases don't change. Record the choice in the decision log.

### 4.3 GNOME (Tier 3) options

GNOME is the largest Linux desktop (Ubuntu, Fedora Workstation, Debian), so it matters for 1.0. The options, to be evaluated in a Phase 10 spike:

| Option | Description | Cost / risk |
|---|---|---|
| **A. Companion extension "adopts" the Muelle window (recommended to evaluate first)** | Muelle runs as a normal Wayland toplevel. A small GNOME Shell extension (GJS):<br>- identifies the window by app id;<br>- positions it, keeps it above other windows and on all workspaces, and reserves screen space (struts);<br>- applies blur;<br>- exposes window list, activation and minimize geometry over D-Bus;<br>- optionally hides Ubuntu Dock or Dash to Dock while active. | A small extension, and the dock code is shared. It needs an extension update for each GNOME release and review on extensions.gnome.org. A precedent exists: other third-party docks already ship a companion extension. |
| B. Re-implement the dock inside GNOME Shell (GJS/St) | A full extension like Dash to Dock. | The dock is duplicated in another language. Rejected unless A fails. |
| C. Run the dock under XWayland as an X11 "dock" window | `_NET_WM_WINDOW_TYPE_DOCK` plus struts. | **Verify** how Mutter treats X11 dock windows in a Wayland session. Likely fragile. Last resort. |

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

### 5.3 Rendering (decided by a Phase 0 benchmark)

On Windows the compositor (DWM) animates a retained visual tree, and the dock only describes it. Wayland has no client-visible animation API: **the client draws every frame of an animation**, in time with frame callbacks. Two candidate designs:

| Design | How | Pros | Cons |
|---|---|---|---|
| **A. CPU raster (recommended baseline)** | `tiny-skia` draws the dock into double-buffered `wl_shm` buffers. Only damaged rows are redrawn and only damage is committed. Icons are cached pre-scaled (mip levels), so magnification is a cheap scaled blit. | No GPU context (≈0 MB GPU memory, no driver bugs, NVIDIA-proof). Simple, deterministic, testable with image snapshots. | Each animated frame costs CPU time. It must stay within the budget (section 10). |
| B. Subsurface scene graph | Each icon is a `wl_subsurface` holding a buffer rendered once at the maximum magnified size. Magnification only changes positions and viewport destinations (`wp_viewporter`). Commits are synchronized. | The compositor (GPU) scales and composites, like DWM on Windows, so the per-frame client cost is close to zero. | Many surfaces, synchronized-commit complexity and compositor-specific performance quirks. Labels and the glass plate still need raster. |

Recommended: implement **A** first (simplest, sufficient if it meets the budget). Prototype **B** in Phase 0 only for the magnification path and measure both on a 4K display at 144 Hz. Choose with the data and record it.

Further rendering details:
- **Pixel format:** `wl_shm` guarantees only `ARGB8888` and `XRGB8888` (BGRA in memory), while tiny-skia produces RGBA. Use `ABGR8888` when the compositor advertises it (most do), which needs no conversion. Otherwise swizzle only the damaged rows.
- **Fractional scaling:** render at `round(logical × scale)` device pixels and set the viewport destination to the logical size. Never let the compositor scale the dock (that causes blur).
- **A GPU path (OpenGL ES via EGL)** is a later optimization only if A misses the budget and B is impractical. Measure its cost first: on Windows a GPU device cost 46 MB per process.

### 5.4 Text

The UI is translated into 10 languages, including Arabic (right-to-left, shaping), Hindi and Bengali (complex scripts). **Recommended:** `cosmic-text` (shaping with HarfBuzz-compatible rules, font fallback, swash rasterization).

Memory rule: load fonts through fontconfig matching for the UI family and the fallback chain. Never load every system font, which costs startup time and megabytes. Cache shaped labels, as the Windows dock caches label bitmaps.

### 5.5 Icons and images

- **Freedesktop Icon Theme Specification:**
  - lookup by `Icon=` name in the current theme;
  - follow its `Inherits` chain, ending at `hicolor`;
  - also check `/usr/share/pixmaps`.

  The current theme comes from the portal or KDE settings and changes are followed live.
- **SVG:** `resvg`, rasterized at the exact size needed.
- **PNG:** the `png` crate (already a dependency).
- **Disk cache:** `$XDG_CACHE_HOME/muelle/icons/`, keyed by icon path, mtime, size and scale, the same idea as the Windows icon cache (`plan.md` §8.2.7, startup 851 → 150 ms).
- **Off the UI thread:** decoding and rasterizing run on a bounded worker, as on Windows (`assets.rs`).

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
| `org.kde.PlasmaShell` (scripting) | Plasma panel takeover and restore (opt-in) | 4 |
| `org.freedesktop.login1` | Sleep and resume (`PrepareForSleep`), lock, power off, reboot, suspend | 4 / 6 |
| `org.freedesktop.systemd1` (user) | Launching apps in their own scope (`StartTransientUnit`) | 3 |
| `org.freedesktop.UPower` | Battery; also the battery of many wireless mice, keyboards and headsets | 6 / 9 |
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

### 6.1 Repository layout (current, December 2026)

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
│  ├─ muelle-core/                     # PURE logic, no OS calls (≈2.3k lines)
│  │  └─ src/ attention.rs bounce.rs frame.rs genie.rs layout.rs magnify.rs
│  │          preview.rs roster.rs spring.rs lib.rs
│  ├─ muelle-config/                   # PURE settings schema + safe storage (≈3.2k lines)
│  │  └─ src/ lib.rs config.rs config/tests.rs dock.rs widgets.rs weather.rs
│  │          look.rs menu_icon.rs search.rs store.rs store/tests.rs
│  ├─ muelle-weather/                  # PURE weather client: MET Norway adapter, failover routing (≈2.2k)
│  │  └─ src/ client.rs met.rs model.rs policy.rs routing.rs (+ tests)
│  ├─ muelle-shell/                    # WINDOWS platform layer (≈22.8k lines, 48/53 files use windows-rs)
│  │  └─ src/ taskbar.rs appbar.rs tracker.rs launcher.rs (+flyouts, panels) icons.rs
│  │          icon_cache.rs pins.rs start_pins.rs jumplist.rs recycle_bin.rs files.rs
│  │          folder.rs autostart.rs session.rs status.rs power.rs power_mode.rs
│  │          audio_devices.rs audio_meter.rs keyboard.rs winkey.rs monitor.rs
│  │          screen.rs sample.rs tiles.rs taskband.rs app_badges.rs end_task.rs
│  │          browser_profiles.rs control_panel.rs dock_link.rs search_link.rs
│  │          watch.rs updates.rs log.rs names.rs imagery.rs system.rs (+displays) …
│  └─ muelle-search/                   # search window + Launchpad (≈11.1k lines; 16/34 files Windows)
│     └─ src/ search.rs calc.rs history.rs launchpad.rs state.rs textfield.rs strings/*  ← PURE
│             app.rs render.rs surface.rs index.rs contents.rs dictionary.rs
│             hotkey.rs ime.rs mirror.rs shell.rs icons.rs uninstall.rs …           ← Windows
├─ apps/
│  ├─ dock/                            # muelle.exe: dock + menu bar + guard (≈75.6k lines, 109/147 files Windows)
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
│  │     ├─ strings.rs + strings/      # dock UI text in 10 languages                       ← portable
│  │     └─ moments.rs claude.rs clock.rs bluetooth.rs overlays.rs drop.rs shell_work.rs …
│  └─ settings/                        # muelle-settings.exe (Tauri 2 + React 19 + Vite)
│     ├─ src/                          # App.tsx, sections, controls, i18n/*.json (10 langs) ← portable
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
| `muelle-core` | 2.3k | **Yes** (no OS calls) | Reuse as is. Extend with logic extracted from `apps/dock` when Linux needs it. |
| `muelle-config` | 3.2k | **Almost** | Paths use `%APPDATA%`. Some store tests depend on Windows sharing violations. The search hotkey is stored as Windows virtual-key codes. Fix all three in Phase 1. |
| `muelle-weather` | 2.2k | **Yes** (reqwest + rustls) | Reuse. |
| `muelle-search` pure modules (`search.rs`, `calc.rs`, `history.rs`, `launchpad.rs`, `state.rs`, `textfield.rs`, `strings/`) | ≈3k | **Yes**, but they live in a Windows crate | Move them to a `muelle-search-core` crate when Phase 8 starts. |
| `muelle-shell` | 22.8k | **No** | Windows only. Its *role* is mirrored by the new Linux crates (section 7). |
| `apps/dock` | 75.6k | **Mostly no.** Portable islands: `usage/`, `strings/`, `moments.rs`, mascot scripts and timing, weather text and data, `recent_dedup.rs`, and the `display_apps` and `visibility` rules | Extract each island into a shared crate **just in time**, in the phase that needs it. Never as a big-bang refactor. |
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
- The search hotkey gets a platform-neutral representation (modifiers + key name), with a migration from Windows virtual-key codes.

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

## 8. Proposed additions to the folder structure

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
│  ├─ restore-desktop.sh             # lifeline: restore the Plasma panel and anything Muelle changed
│  └─ test-headless.sh               # run protocol tests inside a headless compositor
├─ spikes/linux/                     # NEW: Phase 0 prototypes (or a separate `spikes-linux` crate)
└─ .github/workflows/
   ├─ ci.yml                         # + ubuntu job (or ci-linux.yml): fmt, clippy, tests, headless tests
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
| Hide the system taskbar | Plasma panel: opt-in takeover with backup and restore (section 14.1). wlroots: the user's bar (Waybar…) is left alone. GNOME: the extension hides Dash/Ubuntu Dock. | 4 | ✓ | — | ? | 10 |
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
| Accessibility | AccessKit (`accesskit_unix`, AT-SPI) for the dock and menus | 11 | ✓ | ✓ | ✓ | ✓ |

✓ planned · ~ degraded · ? to verify · \* COSMIC blur support to verify.

---

## 10. Performance and resource budget

### 10.1 Targets (initial; confirm or adjust after Phase 0)

| Resource | Target (dock, release build) | Note |
|---|---|---|
| Memory: PSS / Private_Dirty at rest | **< 25 MB PSS** | Measure from `/proc/<pid>/smaps_rollup`. RSS is misleading because it counts shared libraries. Windows: 16–17 MB private. |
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
cargo build --release -p dock-linux
scripts/linux/measure.sh        # starts the dock, waits 10 s at rest, samples 30 s, prints the 10.1 table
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
- `muelle-config`: per-OS default paths (XDG) and a platform-neutral search hotkey with migration. Gate the Windows-only store tests with `#[cfg(windows)]`, and add Linux tests for atomic replace and locking.
- Create `muelle-xdg`: desktop entries, `Exec` field codes, base dirs, icon theme lookup and the app-id matcher, with fixtures (Steam, PWA, Flatpak, Snap, Wine, Electron).
- Create the empty skeletons of `muelle-wayland`, `muelle-desktop` and `apps/dock-linux`, plus `scripts/linux/dev.sh`.
- Logging: `$XDG_STATE_HOME/muelle/muelle.log`, the same format as Windows, and stderr when run under journald.

**Exit criteria:** `cargo test --workspace` passes on Ubuntu and Windows CI, and the Windows release build is byte-for-byte unaffected in behavior (its test suite is the gate).

#### Phase 2 — The dock surface (M–L)

**Goal:** a static, beautiful dock that magnifies smoothly on KDE Plasma.
- Layer surface per output, anchored to the bottom (left and right edges through `muelle-core::frame`), with the exclusive zone.
- Glass, shadow, border, separators, labels, indicators and the running dot, drawn from the shared appearance tokens (`muelle-config::look`). The Material choices (Standard, Frosted, Clear, Liquid Glass) map to blur plus tint.
- Pinned apps from the config (desktop IDs) and icons through `muelle-xdg` + resvg + the disk cache.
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
  - the KDE panel takeover (opt-in) with backup and restore (section 14.1).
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
  - All new strings in all 10 languages.
- Packaging: `.deb` (Debian 12+/Ubuntu 24.04+), `.rpm` (Fedora 42+/openSUSE), AUR `muelle-bin` (and `-git`), AppImage (with its limits documented after spike 0c). Also SHA-256 sums with a signature, AppStream metainfo and desktop files.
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

- Media card (MPRIS); weather card and popup (shared crate, GeoClue opt-in); clock card; mascot and moments; AI usage island (`muelle-usage`); app badges and progress (Unity LauncherEntry); accessory battery (UPower); music visualizer (opt-in); wallpapers in Settings (per desktop).
- Extract `muelle-i18n` and `muelle-companion` (mascot scripts and timing) when the first of these needs shared strings or logic.

#### Phase 10 — Desktop coverage (L)

- Tier 2 polish: Hyprland (IPC geometry for intelligent hide), Sway, niri, labwc, COSMIC. Each gets a short support-matrix entry.
- GNOME: the companion extension (option A in 4.3); a spike first, then implementation, extensions.gnome.org review, and a per-release update checklist.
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
| Protocol integration | Run the dock against a **headless compositor**: Sway (`WLR_BACKENDS=headless`) in CI on every PR for layer-shell, wlr toplevels and DnD; KWin (`kwin_wayland --virtual`) in a container, nightly, for the KDE window management. Tests start real clients (e.g., `foot`) and assert the dock's model. | Ubuntu CI / nightly |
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
| AppImage | Any distribution, no root | **Verify** that KWin grants privileged interfaces to an AppImage (its executable path changes on every mount). If not, AppImage works only on Tier 2 or needs an installer step that copies the binary to `~/.local/bin` with a desktop file. |
| Flatpak | — | **Not for the dock** (recommended). The sandbox would need host app launching (`flatpak-spawn --host`), wide D-Bus access and host filesystem reads for desktop entries and icons, which defeats the sandbox and would likely be rejected by Flathub. Reconsider for Settings alone only if a use appears. |
| Nix | NixOS | Welcome as a community contribution. |

### 13.2 Installed files (native packages)

- `/usr/bin/muelle` and `/usr/bin/muelle-settings`.
- `/usr/share/applications/<app-id>.desktop`, with `X-KDE-Wayland-Interfaces=org_kde_plasma_window_management,…`; final list in Phase 0c and Phase 7.
- `/usr/share/applications/<app-id>-settings.desktop`.
- `/usr/lib/systemd/user/muelle.service`. It is **not enabled globally:** the user enables it from the first run or from Settings, so a system install doesn't take over every account's desktop.
- `/usr/share/metainfo/<app-id>.metainfo.xml`, `/usr/share/icons/hicolor/*/apps/<app-id>.png|svg`, `/usr/share/muelle/` (data, the WordNet download target is per user).

### 13.3 App ID (Open)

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
2. **If a persistent change is unavoidable** (e.g., setting the Plasma panel's visibility mode through PlasmaShell scripting):
   - **Opt-in**, with an explanation in Settings.
   - Record the original values **once**, in `$XDG_STATE_HOME/muelle/desktop-original.json`, before the first change. **Never record a value that Muelle itself set.** Keep the first known value in memory too, in case the file is removed by another process.
   - Restore before showing the panel again; restore on quit, SIGTERM, `ExecStopPost`, `--restore`, and from Settings ("Give back the Plasma panel").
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

These are the project's existing conventions (`CONTRIBUTING.md`, `plan.md` §3.1–3.2), so the Linux work fits in. Ismail may adapt the process as needed, while keeping the parts that protect the Windows release.

| Area | Convention |
|---|---|
| Code style | `rust-best-practices` skill: borrow before clone; `Result` instead of `panic!`; no `unwrap()`/`expect()` outside tests; `thiserror` in libraries, `anyhow` in apps; `// SAFETY:` on every `unsafe` block. |
| Comments | English only, and only where the code can't say it (design decisions, workarounds, invariants, safety). |
| Checks | `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --locked`, `pnpm --dir apps/settings test` and `build`. Run them on Linux and make sure Windows CI stays green. |
| Formatting | Run rustfmt on the files you change; avoid reformatting files you didn't touch (other contributors work in parallel). |
| PRs | One problem per PR, small and focused. Use the Problem / Solution / Verification / Evidence structure from `CONTRIBUTING.md`. Include before/after measurements for performance-sensitive changes, and screenshots or a short video for visual or animation changes. State what you could not test (e.g., "not tested on NVIDIA"). |
| Branches | Suggested: `linux/phase-N-short-topic`. Merge into `main` behind the Linux target only, so Windows never ships half-done Linux code. |
| Changelog | Every user-visible change gets an entry in `CHANGELOG.md` → `[Unreleased]`, English and Spanish. Prefix Linux-only entries with "Linux:" / «Linux:». |
| Translations | New UI text goes into all 10 languages (`apps/settings/src/i18n/*.json` and the dock strings). |
| Plan updates | At the end of each phase, add a "Result of phase N" entry to section 20: date, what was done, measurements, deviations and decisions. This is the same habit as `plan.md` §7. |
| Shared crates | Changes to `muelle-core`, `muelle-config`, `muelle-weather` or any extracted crate are reviewed by a Windows maintainer too. They must keep Windows behavior identical unless agreed. |
| Issues | Label Linux issues `platform: linux` and `desktop: kde` / `wlroots` / `gnome` …. The bug template asks for the distribution, desktop and version, compositor, GPU, scale, and Settings → Copy diagnostics. |
| Testing on your machine | Use a nested compositor (`kwin_wayland --windowed`, or `sway` nested) or a separate user account for risky work such as the panel takeover, so a bug never breaks your own session. |

---

## 16. Risks

| # | Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|---|
| R1 | KWin refuses `org_kde_plasma_window_management` for Muelle (packaging path, AppImage, future policy) | Medium | High | Spike 0c. Native packages with a stable path. Fallback: a KWin script (JS loaded through `org.kde.kwin.Scripting`) that exposes the window list over D-Bus. |
| R2 | CPU raster misses the frame budget at 4K/144 Hz | Medium | Medium | Spike 0b; design B (subsurfaces); damage-limited redraw; cached mip levels. |
| R3 | No safe, non-persistent way to hide the Plasma panel | Medium | High | Opt-in persistent change with backup and restore (14.1), or no takeover at all: the dock coexists, and the user removes their panel by choice. |
| R4 | GNOME extension maintenance burden | High | Medium | Tier 3; keep the extension tiny and mechanical; consider community co-maintainers. |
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
| §12.5 The dock took about 1 minute to appear at boot | Start with `graphical-session.target`; draw the dock before any slow work; load icons from the cache first. |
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

Initial entries (all **proposed**; Ismail confirms or replaces them):

| ID | Decision | Section |
|---|---|---|
| D-01 | Wayland-only for the beta; X11 optional later | 3, 4 |
| D-02 | KDE Plasma as Tier 1; wlroots family and COSMIC Tier 2; GNOME Tier 3 through an extension | 4 |
| D-03 | Native Wayland client (SCTK), no GUI toolkit in the dock | 5.2 |
| D-04 | CPU raster (tiny-skia + shm) unless Phase 0 data favors subsurfaces | 5.3 |
| D-05 | `zbus` on one background thread; `calloop` single UI loop | 5.6, 5.7 |
| D-06 | Same workspace; cfg gating; Linux binary `muelle-linux` installed as `muelle` | 5.1, 7.3 |
| D-07 | Reuse the Tauri Settings app with capability filtering | 5.8 |
| D-08 | Native packages + AUR first, AppImage portable, no Flatpak for the dock | 13 |
| D-09 | systemd user service replaces the resident watchdog where available | 7.4 |
| D-10 | App ID `io.github.crafter_station.Muelle` (or a project domain) | 13.3 |
| D-11 | Panel takeover is opt-in; non-persistent mechanism preferred | 14.1 |

---

## 20. Phase results

*(Empty. Add an entry at the end of each phase: date, what was done, measurements against 10.1, deviations from this plan and the decisions taken.)*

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
- Freedesktop specifications (Desktop Entry, Icon Theme, Trash, Base Directory, Autostart): https://specifications.freedesktop.org/
- XDG Desktop Portal: https://flatpak.github.io/xdg-desktop-portal/
- systemd desktop environment integration (app scopes): https://systemd.io/DESKTOP_ENVIRONMENTS/
- smithay-client-toolkit: https://github.com/Smithay/client-toolkit
- Tauri on Linux (prerequisites and bundling): https://v2.tauri.app/
