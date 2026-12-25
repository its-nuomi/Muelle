//! Creating and destroying the bar, its copies on other displays, and the
//! settings that turn its parts on and off.

use anyhow::Result;
use muelle_shell::{
    app_badges::ToastSummary,
    appbar::AppBar,
    status::{self, AudioWatch, Network, NetworkWatch, Privacy, TaskbarButtons},
    system,
    watch::RegistryWatch,
};
use std::{
    rc::Rc,
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};
use windows::{
    Foundation::TimeSpan,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        System::{LibraryLoader::GetModuleHandleW, WinRT::Composition::ICompositorDesktopInterop},
        UI::{
            Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, GetCursorPos, IDC_ARROW, LoadCursorW,
                RegisterClassW, UnhookWindowsHookEx, WNDCLASSW, WS_EX_NOACTIVATE,
                WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
    core::{Interface, h, w},
};
use windows_numerics::Vector3;

/// How see-through the bar of a display not in use is (`set_dimmed`).
const DIMMED_OPACITY: f32 = 0.55;
/// How long the bar takes to dim or brighten.
const DIM_MS: i64 = 150;

use crate::{
    accessories, bluetooth, edge_watch, gfx::Gfx, media, tray, usage::Monitor as UsageMonitor,
};

use super::{
    ACCESSORIES_CHANGED, APPBAR_CALLBACK, AUDIO_CHANGED, AUDIO_TICK_PENDING, AccessoryReading,
    BLUETOOTH_CHANGED, HEIGHT, Island, Look, MEDIA_CHANGED, MenuBar, MenuBarWidgets, Mirror,
    REGISTRY_CHANGED, STATUS_CHANGED, Span, Status, TRAY_CHANGED, TRAY_REGISTRY_CHANGED,
    accessory_readings, keyboard, shelf_panel,
    window::{ISLAND_HOOK_WINDOW, bar_proc, mirror_proc, set_hit_zones},
};

impl MenuBar {
    #[cfg(test)]
    pub fn create(
        gfx: &Gfx,
        media_enabled: bool,
        auto_hide: bool,
        widgets: MenuBarWidgets,
    ) -> Result<Self> {
        Self::new(gfx, media_enabled, None, auto_hide, widgets, None)
    }

    pub fn create_with_media(
        gfx: &Gfx,
        media: Option<Arc<media::Watch>>,
        auto_hide: bool,
        widgets: MenuBarWidgets,
    ) -> Result<Self> {
        let enabled = media.is_some();
        Self::new(gfx, enabled, media, auto_hide, widgets, None)
    }

    /// A copy of the bar for `display`: its own window and reserved strip,
    /// drawn from the primary bar (see `follow`), with no watchers.
    pub(super) fn create_mirror(
        gfx: &Gfx,
        display: RECT,
        auto_hide: bool,
        widgets: MenuBarWidgets,
    ) -> Result<Self> {
        let mirror = Mirror {
            display,
            source: None,
        };
        Self::new(gfx, false, None, auto_hide, widgets, Some(mirror))
    }

    pub(super) fn new(
        gfx: &Gfx,
        media_enabled: bool,
        shared_media: Option<Arc<media::Watch>>,
        auto_hide: bool,
        widgets: MenuBarWidgets,
        mirror: Option<Mirror>,
    ) -> Result<Self> {
        let primary = mirror.is_none();
        let (class, procedure) = if primary {
            (
                w!("MuelleMenuBar"),
                bar_proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
            )
        } else {
            (
                w!("MuelleMenuBarMirror"),
                mirror_proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
            )
        };
        // SAFETY: Standard class registration and window creation on the UI
        // thread; the window is destroyed in `Drop`.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None)?;
            // Registering an existing class fails harmlessly.
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: class,
                ..Default::default()
            });
            let hwnd = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class,
                w!("Muelle"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            )?;
            // Without this, the system backdrop brush appears black.
            let _ = system::enable_host_backdrop(hwnd.0 as isize);
            hwnd
        };
        let target = unsafe {
            // SAFETY: `hwnd` is the live window created above.
            gfx.compositor
                .cast::<ICompositorDesktopInterop>()?
                .CreateDesktopWindowTarget(hwnd, true)?
        };
        // Our compositor owns the transition; do not combine it with DWM's
        // native show/hide effect, which can present a cached opaque frame.
        system::set_window_transitions(hwnd.0 as isize, false);
        let dimmer = gfx.compositor.CreateContainerVisual()?;
        let surface = gfx.compositor.CreateContainerVisual()?;
        dimmer.Children()?.InsertAtTop(&surface)?;
        target.SetRoot(&dimmer)?;
        let mut bar = Self {
            accessories: None,
            accessories_enabled: false,
            accessories_shared: false,
            accessory_retry_at: Instant::now() + Duration::from_secs(60),
            monitor: None,
            monitor_reading: muelle_shell::monitor::Reading::default(),
            monitor_widths: (0.0, [0.0; 2]),
            hwnd,
            _target: target,
            surface,
            dimmer,
            dimmed: false,
            appbar: AppBar::register(hwnd, APPBAR_CALLBACK),
            app_name: String::new(),
            window_source: 0,
            window_color: None,
            look: None,
            zones: Vec::new(),
            visible: true,
            auto_hide,
            hide_setting: auto_hide,
            smart: false,
            covered: false,
            revealed: false,
            hide_until: None,
            animation_epoch: 0,
            exit_animation: None,
            bounds: RECT::default(),
            scale: 1.0,
            status: Status {
                bluetooth_on: false,
                network: Network::Offline,
                volume: None,
                buttons: TaskbarButtons::default(),
                privacy: Privacy::default(),
                battery_percentage: false,
                clock_seconds: false,
            },
            widgets,
            clock_target: None,
            quotes: crate::quote::Quotes::default(),
            focus: None,
            usage: None,
            usage_anchors: Vec::new(),
            cue: None,
            online: None,
            offline_since: None,
            track_gone_since: None,
            offline_told: false,
            media: shared_media.or_else(|| {
                media_enabled
                    .then(|| media::Watch::start(hwnd, MEDIA_CHANGED).map(Arc::new))
                    .flatten()
            }),
            media_enabled,
            local_music_enabled: false,
            local_music_folder: None,
            library_open: false,
            library_search: muelle_search::textfield::TextField::default(),
            library_typing: muelle_search::input::Typing::default(),
            library_search_focused: false,
            library_search_hit: None,
            library_search_drag: false,
            suppress_search_release: false,
            last_search_click: None,
            library_selected: None,
            library_scroll: 0.0,
            library_viewport: None,
            library_drag: None,
            suppress_library_release: false,
            library_list_hit: None,
            library_covers: (0, std::array::from_fn(|_| None)),
            music_bars: Vec::new(),
            music_meter: None,
            cover: None,
            popup_cover: None,
            volume_drag: None,
            seek_gesture: None,
            suppress_seek_release: false,
            pending_volume: None,
            volume_target: None,
            wheel_remainder: 0.0,
            wheel_level: None,
            touchpad_at: None,
            volume_controls: None,
            progress_controls: None,
            progress_timer: false,
            usage_scroll: 0.0,
            usage_viewport: None,
            suppress_volume_release: false,
            panel: None,
            hover_island: None,
            panel_visual: None,
            panel_exit: None,
            panel_epoch: 0,
            visual_height: 0,
            triggers_span: Span::default(),
            usage_span: Span::default(),
            shelf_span: Span::default(),
            shelf_press: None,
            tray_order: Vec::new(),
            tray_drag: None,
            tray_moved: false,
            shelf_accepts: false,
            shelf_dropping: false,
            // Every bar takes files, the copies on other displays too.
            shelf_target: shelf_panel::register_drop_target(hwnd),
            merged_clip: None,
            previous_reveal: None,
            opening: None,
            notice: None,
            notice_closing: false,
            closed_island: Span::default(),
            placed_window: None,
            pending_shrink: false,
            panel_span: Span::default(),
            walk_span: Span::default(),
            island_hits: Vec::new(),
            outside_click_hook: None,
            keyboard: None,
            bluetooth: primary
                .then(|| bluetooth::Monitor::new(hwnd.0 as isize, BLUETOOTH_CHANGED).ok())
                .flatten(),
            icon_row_span: Span::default(),
            held: None,
            picture: None,
            icon_center: None,
            status_tip: None,
            _network: primary
                .then(|| NetworkWatch::new(hwnd.0 as isize, STATUS_CHANGED))
                .flatten(),
            privacy_watch: primary
                .then(|| status::watch_privacy(hwnd.0 as isize, REGISTRY_CHANGED))
                .flatten(),
            tray: None,
            tray_input: None,
            tray_slots: Vec::new(),
            tray_registry: primary
                .then(|| {
                    RegistryWatch::new(
                        tray::registry_path(),
                        true,
                        hwnd.0 as isize,
                        TRAY_REGISTRY_CHANGED,
                    )
                })
                .flatten(),
            settings_watch: primary
                .then(|| status::watch_taskbar_settings(hwnd.0 as isize, REGISTRY_CHANGED))
                .flatten(),
            search_watch: primary
                .then(|| status::watch_search_settings(hwnd.0 as isize, REGISTRY_CHANGED))
                .flatten(),
            airplane_watch: primary
                .then(|| status::watch_airplane_mode(hwnd.0 as isize, STATUS_CHANGED))
                .flatten(),
            _saver_watch: primary.then(|| muelle_shell::power::SaverWatch::new(hwnd.0 as isize)),
            audio: primary
                .then(|| AudioWatch::new(hwnd.0 as isize, AUDIO_CHANGED))
                .flatten(),
            mirror,
            mirrors: Vec::new(),
            active_display: None,
            input_timer_active: false,
            notifications: ToastSummary::default(),
            notifications_seen: 0,
            notifications_silenced: false,
        };
        // A copy draws once the primary bar gives it something to draw.
        if primary {
            bar.tray = tray::Watch::new(hwnd.0 as isize, TRAY_CHANGED);
            bar.tray_input = bar.tray.as_ref().map(tray::Watch::interaction);
            // The primary bar redraws itself and its copies on any change.
            crate::shelf::set_listener(crate::shelf::Listener::MenuBar, hwnd.0 as isize);
            AUDIO_TICK_PENDING.store(false, Ordering::Relaxed);
            bar.update_status();
            bar.refresh(gfx)?;
            bar.schedule_next_minute();
        }
        Ok(bar)
    }

    pub fn set_live_tray(&mut self, enabled: bool) {
        if let Some(tray) = &mut self.tray {
            tray.set_live(enabled);
            tray.refresh();
        }
    }

    pub fn activate_tray_app(&self, app_id: &str) -> bool {
        self.tray_input
            .as_ref()
            .is_some_and(|tray| tray.activate_app(app_id, self.hwnd))
    }

    pub fn set_app_name(&mut self, gfx: &Gfx, name: &str) -> Result<()> {
        // The transient music popup is keyboard-active, not a new document
        // app. Keep the app name that was shown when the user opened it.
        if std::iter::once(&*self)
            .chain(&self.mirrors)
            .filter_map(|bar| bar.keyboard.as_ref())
            .any(keyboard::MusicKeyboard::owns_focus)
        {
            return Ok(());
        }
        if self.app_name == name {
            return Ok(());
        }
        name.clone_into(&mut self.app_name);
        self.refresh(gfx)
    }

    /// The window the bar's colour was last read from; 0 for none.
    pub fn window_source(&self) -> isize {
        self.window_source
    }

    /// The row of screen pixels just below the bar, where a maximized window
    /// starts. `None` while a popup of the bar covers it.
    pub fn tint_row(&self, screen: RECT, scale: f32) -> Option<i32> {
        self.panel
            .is_none()
            .then(|| screen.top + Self::strip_height(scale) + 2)
    }

    /// Takes `color`, read from the window `source`; `None` returns the bar
    /// to its theme.
    pub fn set_window_color(
        &mut self,
        gfx: &Gfx,
        source: isize,
        color: Option<[u8; 3]>,
    ) -> Result<()> {
        self.window_source = source;
        if self.window_color == color {
            return Ok(());
        }
        self.window_color = color;
        self.refresh(gfx)
    }

    /// Hidden while an app is full screen.
    /// How tall the bar is at `scale`: the strip it keeps at the top of the
    /// primary display unless it hides itself. A side dock starts below it.
    pub fn strip_height(scale: f32) -> i32 {
        (HEIGHT * scale).round() as i32
    }

    pub fn set_visible(&mut self, visible: bool) -> Result<()> {
        if !visible {
            self.cancel_island_hover();
            self.cancel_panel_close();
            self.keyboard = None;
            self.cancel_progress();
            self.release_volume(None)?;
        }
        if self.visible == visible {
            return Ok(());
        }
        self.visible = visible;
        if !visible && self.auto_hide {
            self.revealed = false;
        }
        self.place()
    }

    /// As on macOS, the bar of a display other than the one in use stays
    /// where it is, dimmed. Only its look changes: hiding, moving or
    /// resizing full-width bars at every focus change left the pointer
    /// frozen on one display and took clicks meant for other apps.
    pub fn set_dimmed(&mut self, dimmed: bool) -> Result<()> {
        if self.dimmed == dimmed {
            return Ok(());
        }
        self.dimmed = dimmed;
        let c = self.dimmer.Compositor()?;
        let fade = c.CreateScalarKeyFrameAnimation()?;
        fade.SetDuration(TimeSpan {
            Duration: DIM_MS * 10_000,
        })?;
        fade.InsertExpressionKeyFrame(0.0, h!("this.StartingValue"))?;
        fade.InsertKeyFrame(1.0, if dimmed { DIMMED_OPACITY } else { 1.0 })?;
        self.dimmer.StartAnimation(h!("Opacity"), &fade)?;
        Ok(())
    }

    pub fn set_auto_hide(&mut self, auto_hide: bool) -> Result<()> {
        for mirror in &mut self.mirrors {
            mirror.set_auto_hide(auto_hide)?;
        }
        if self.hide_setting == auto_hide {
            return Ok(());
        }
        self.hide_setting = auto_hide;
        self.apply_hiding()
    }

    /// Intelligent hiding on or off (see `smart`).
    pub fn set_smart_hide(&mut self, smart: bool) -> Result<()> {
        for mirror in &mut self.mirrors {
            mirror.set_smart_hide(smart)?;
        }
        if self.smart == smart {
            return Ok(());
        }
        self.smart = smart;
        self.apply_hiding()
    }

    /// A change of setting applies at once, without animation.
    pub(super) fn apply_hiding(&mut self) -> Result<()> {
        self.auto_hide = self.hide_setting || (self.smart && self.covered);
        self.revealed = false;
        self.hide_until = None;
        // The reserved strip may change even when hiding does not.
        self.place()
    }

    /// Whether the bar keeps a strip of the screen for itself, so windows
    /// are maximized below it: only while it neither auto-hides nor hides
    /// intelligently.
    pub(super) fn reserves(&self) -> bool {
        !self.hide_setting && !self.smart
    }

    /// Where the bar is on screen, shown or not.
    pub fn bounds(&self) -> RECT {
        self.bounds
    }

    /// Window handle of the bar covering `screen`, if currently visible.
    #[must_use]
    pub fn window_on(&self, screen: RECT) -> Option<HWND> {
        let cx = (self.bounds.left + self.bounds.right) / 2;
        let cy = (self.bounds.top + self.bounds.bottom) / 2;
        if self.visible
            && self.bounds.right > self.bounds.left
            && self.bounds.bottom > self.bounds.top
            && cx >= screen.left
            && cx < screen.right
            && cy >= screen.top
            && cy < screen.bottom
        {
            return Some(self.hwnd);
        }
        self.mirrors.iter().find_map(|bar| {
            (bar.visible && bar.mirror.as_ref().is_some_and(|m| m.display == screen))
                .then_some(bar.hwnd)
        })
    }

    /// The other displays that show a copy of the bar: copies for displays
    /// no longer listed go, new ones are made and drawn at once.
    pub fn set_displays(&mut self, gfx: &Gfx, displays: &[RECT]) -> Result<()> {
        self.mirrors.retain(|bar| {
            bar.mirror
                .as_ref()
                .is_some_and(|mirror| displays.contains(&mirror.display))
        });
        for &display in displays {
            if self.mirrors.iter().any(|bar| {
                bar.mirror
                    .as_ref()
                    .is_some_and(|mirror| mirror.display == display)
            }) {
                continue;
            }
            let mut bar = Self::create_mirror(gfx, display, self.hide_setting, self.widgets)?;
            bar.tray_input.clone_from(&self.tray_input);
            bar.set_smart_hide(self.smart)?;
            bar.set_clock_target(self.clock_target.as_deref());
            bar.tray_order.clone_from(&self.tray_order);
            bar.visible = self.visible;
            bar.picture.clone_from(&self.picture);
            self.mirrors.push(bar);
        }
        // The name dims on the other displays only while there are some.
        self.refresh(gfx)
    }

    /// The display of the window in front changed: the app name dims on
    /// the bars of the others.
    pub fn set_active_display(&mut self, gfx: &Gfx, display: Option<RECT>) -> Result<()> {
        if self.active_display == display {
            return Ok(());
        }
        self.active_display = display;
        self.refresh(gfx)
    }

    /// The copies, with the display each is on.
    pub fn mirrors_mut(&mut self) -> impl Iterator<Item = (RECT, &mut MenuBar)> {
        self.mirrors.iter_mut().filter_map(|bar| {
            let display = bar.mirror.as_ref()?.display;
            Some((display, bar))
        })
    }

    /// This bar or its copy whose window is `hwnd`.
    pub fn bar_mut(&mut self, hwnd: isize) -> Option<&mut MenuBar> {
        if self.hwnd.0 as isize == hwnd {
            return Some(self);
        }
        self.mirrors
            .iter_mut()
            .find(|bar| bar.hwnd.0 as isize == hwnd)
    }

    /// This bar, or the copy that `button`, on screen, belongs to.
    pub fn bar_at(&mut self, button: RECT) -> &mut MenuBar {
        let x = (button.left + button.right) / 2;
        let holds = |bounds: RECT| x >= bounds.left && x < bounds.right && button.top == bounds.top;
        match self.mirrors.iter().position(|bar| holds(bar.bounds)) {
            Some(index) => &mut self.mirrors[index],
            None => self,
        }
    }

    /// Runs `action` on this bar and on every copy of it.
    pub fn each_bar(&mut self, mut action: impl FnMut(&mut MenuBar) -> Result<()>) -> Result<()> {
        action(self)?;
        self.mirrors.iter_mut().try_for_each(action)
    }

    /// Closes the popup of this bar and of every copy, before a menu opens.
    pub fn dismiss_panels(&mut self, gfx: &Gfx) -> Result<()> {
        self.dismiss_island(gfx)?;
        for index in 0..self.mirrors.len() {
            if self.mirrors[index].panel.is_some() {
                self.lend(index, |bar| bar.dismiss_island(gfx))?;
            }
        }
        Ok(())
    }

    /// The strips the bar and its copies keep for themselves.
    pub fn reserved_strips(&self) -> Vec<RECT> {
        std::iter::once(self)
            .chain(&self.mirrors)
            .filter_map(MenuBar::reserved_strip)
            .collect()
    }

    /// What a copy shows of its own in the primary bar's `look`: its popup, if
    /// open there, its pressed button and what is typed in its music search.
    pub(super) fn keep_own(&self, look: &mut Look) {
        look.panel = self.panel;
        look.held = self.held;
        // Files are dragged over one display's bar at a time.
        look.shelf_dropping = self.shelf_dropping;
        look.library_open = self.library_open;
        look.library_search = self.library_search.clone();
        look.library_search_focused = self.library_search_focused;
        look.library_selected = self.library_selected;
    }

    /// Draws the primary bar's `look` on this copy's display.
    pub(super) fn follow(&mut self, gfx: &Gfx, primary: &Look, active: Option<RECT>) -> Result<()> {
        let Some(mirror) = &self.mirror else {
            return Ok(());
        };
        let display = mirror.display;
        let Some(monitor) = system::monitor_at(POINT {
            x: display.left + (display.right - display.left) / 2,
            y: display.top + (display.bottom - display.top) / 2,
        }) else {
            return Ok(());
        };
        let mut look = primary.clone();
        look.screen = monitor.screen;
        look.scale = monitor.scale;
        // The window under the primary bar says nothing about this display.
        look.tint = None;
        look.light = crate::appearance::menu_bar().light;
        self.keep_own(&mut look);
        look.picture = self.picture.as_ref().map(|(file, _)| file.clone());
        look.dim_app = active.is_some_and(|active| active != display);
        // Only the primary bar shows the notices.
        look.notice = None;
        if look.panel == Some(Island::Notice) {
            look.panel = None;
        }
        if let Some(mirror) = &mut self.mirror {
            mirror.source = Some(look.clone());
        }
        // Whether there is a volume to slide, as on the primary bar.
        self.status = look.status;
        self.apply_look(gfx, look)
    }

    pub(super) fn sync_mirrors(&mut self, gfx: &Gfx) {
        if self.mirrors.is_empty() {
            return;
        }
        let Some(look) = self.look.take() else {
            return;
        };
        let active = self.active_display;
        // One popup at a time: the primary bar's closes the copies'.
        let open_here = self.panel.is_some();
        for index in 0..self.mirrors.len() {
            let result = self.lend(index, |bar| {
                if open_here && bar.panel.is_some() {
                    bar.dismiss_island(gfx)?;
                }
                bar.follow(gfx, &look, active)
            });
            if let Err(error) = result {
                muelle_shell::log::line(&format!("barra superior en otra pantalla: {error:#}"));
            }
        }
        self.look = Some(look);
    }

    /// Runs `action` on the copy at `index` with the primary bar's player,
    /// volume and usage readers: its popups show and control the same ones,
    /// and nothing is read twice. They come back afterwards.
    pub(super) fn lend<R>(&mut self, index: usize, action: impl FnOnce(&mut MenuBar) -> R) -> R {
        let bar = &mut self.mirrors[index];
        bar.media = self.media.take();
        bar.audio = self.audio.take();
        bar.usage = self.usage.take();
        bar.tray = self.tray.take();
        let result = action(bar);
        self.media = bar.media.take();
        self.audio = bar.audio.take();
        self.usage = bar.usage.take();
        self.tray = bar.tray.take();
        self.sync_music_meter();
        result
    }

    /// Runs `action` on this bar or its copy whose window is `hwnd`. One
    /// popup at a time: opening one closes any other bar's.
    pub fn with_bar<R>(
        &mut self,
        gfx: &Gfx,
        hwnd: isize,
        action: impl FnOnce(&mut MenuBar) -> Result<R>,
    ) -> Result<Option<R>> {
        let result = if self.hwnd.0 as isize == hwnd {
            action(self)?
        } else {
            let Some(index) = self
                .mirrors
                .iter()
                .position(|bar| bar.hwnd.0 as isize == hwnd)
            else {
                return Ok(None);
            };
            self.lend(index, action)?
        };
        self.close_other_panels(gfx, hwnd)?;
        Ok(Some(result))
    }

    /// Closes the popups of the bars other than `hwnd` once it has one open.
    pub(super) fn close_other_panels(&mut self, gfx: &Gfx, hwnd: isize) -> Result<()> {
        let opened = std::iter::once(&*self)
            .chain(&self.mirrors)
            .any(|bar| bar.hwnd.0 as isize == hwnd && bar.panel.is_some());
        if !opened {
            return Ok(());
        }
        if self.hwnd.0 as isize != hwnd && self.panel.is_some() {
            self.dismiss_island(gfx)?;
        }
        for index in 0..self.mirrors.len() {
            if self.mirrors[index].hwnd.0 as isize != hwnd && self.mirrors[index].panel.is_some() {
                self.lend(index, |bar| bar.dismiss_island(gfx))?;
            }
        }
        Ok(())
    }

    /// Intelligent hiding: whether the window in front reaches under the
    /// bar. It slides away as when the pointer leaves an auto-hiding bar,
    /// unless the pointer is on it, and slides back once nothing covers it;
    /// meanwhile the top edge reveals it as usual.
    pub fn set_covered(&mut self, gfx: &Gfx, covered: bool) -> Result<()> {
        if self.covered == covered {
            return Ok(());
        }
        self.covered = covered;
        if !self.smart || self.hide_setting {
            return Ok(());
        }
        if covered {
            // It is on screen now: hide it the way a leaving pointer does.
            self.auto_hide = true;
            self.revealed = true;
            let mut point = POINT::default();
            // SAFETY: Read-only cursor query.
            let on_bar = unsafe { GetCursorPos(&mut point) }.is_ok()
                && point.x >= self.bounds.left
                && point.x < self.bounds.right
                && point.y >= self.bounds.top
                && point.y < self.bounds.bottom;
            if on_bar
                || self.panel.is_some()
                || self.volume_drag.is_some()
                || self.library_drag.is_some()
                || self.library_search_drag
            {
                // In use: it goes once the pointer leaves, as usual.
                return self.place();
            }
            return self.hover(gfx, false);
        }
        let was_hidden = self.auto_hide && !self.revealed;
        self.auto_hide = false;
        self.revealed = false;
        self.hide_until = None;
        self.animation_epoch = self.animation_epoch.wrapping_add(1);
        self.exit_animation = None;
        self.place()?;
        if was_hidden && self.visible && system::animations_enabled() {
            // `place` showed it in its final state; slide it in from there.
            self.surface
                .SetOffset(Vector3::new(0.0, -self.reveal_lift(), 0.0))?;
            self.surface.SetOpacity(0.0)?;
            if let Err(error) = self.animate_visibility(gfx, true) {
                muelle_shell::log::line(&format!("animación de barra superior: {error:#}"));
                self.reset_surface()?;
            }
        }
        // Content is not refreshed while hidden.
        self.refresh(gfx)
    }

    /// Attaches or detaches the usage monitor `App` shares with the Dock.
    pub fn set_usage_monitor(&mut self, gfx: &Gfx, usage: Option<Rc<UsageMonitor>>) -> Result<()> {
        let same = match (&self.usage, &usage) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return Ok(());
        }
        self.usage = usage;
        self.refresh(gfx)
    }

    /// Attaches or detaches a shared `media::Watch` owned by `App`.
    pub fn set_media_watch(&mut self, gfx: &Gfx, watch: Option<Arc<media::Watch>>) -> Result<()> {
        let same = match (&self.media, &watch) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same && self.media_enabled == watch.is_some() {
            return Ok(());
        }
        if let Some(old) = &self.media {
            old.show_progress_for(media::PROGRESS_MENUBAR, false);
        }
        self.media_enabled = watch.is_some();
        self.media = watch;
        if !self.media_enabled {
            self.library_open = false;
            self.library_search.clear();
            self.library_search_focused = false;
        }
        self.refresh(gfx)
    }

    pub fn set_local_music_state(
        &mut self,
        gfx: &Gfx,
        enabled: bool,
        folder: Option<&str>,
    ) -> Result<()> {
        let folder = folder.map(str::to_owned);
        if self.local_music_enabled == enabled && self.local_music_folder == folder {
            return Ok(());
        }
        self.local_music_enabled = enabled;
        self.local_music_folder = folder;
        self.refresh(gfx)
    }

    pub fn set_accessories_enabled(&mut self, gfx: &Gfx, enabled: bool) -> Result<()> {
        if self.accessories_enabled == enabled {
            return Ok(());
        }
        self.accessories_enabled = enabled;
        if enabled {
            self.restart_accessories(gfx)
        } else {
            self.accessories = None;
            self.refresh(gfx)
        }
    }

    /// What the accessories have left, for the Dock's status card, and whether
    /// that card wants it.
    pub(crate) fn share_accessories(&mut self, shared: bool) -> [Option<AccessoryReading>; 3] {
        if self.accessories_shared != shared {
            self.accessories_shared = shared;
            if let Some(monitor) = &self.accessories {
                monitor.set_visible(shared || (self.visible && (!self.auto_hide || self.revealed)));
            }
        }
        self.accessories
            .as_ref()
            .map_or([None; 3], |monitor| accessory_readings(&monitor.snapshot()))
    }

    pub fn accessories_changed(&mut self, gfx: &Gfx) -> Result<()> {
        if self.accessories_enabled && self.visible && (!self.auto_hide || self.revealed) {
            self.refresh(gfx)?;
        }
        Ok(())
    }

    pub fn restart_accessories(&mut self, gfx: &Gfx) -> Result<()> {
        // Resume/audio notifications and the minute tick must never start a
        // disabled reader, including after a previously enabled one failed.
        if !self.accessories_enabled {
            return Ok(());
        }
        self.accessory_retry_at = Instant::now() + Duration::from_secs(60);
        self.accessories = None;
        self.accessories = accessories::Monitor::new(
            self.hwnd.0 as isize,
            ACCESSORIES_CHANGED,
            self.visible && (!self.auto_hide || self.revealed),
        )
        .inspect_err(|error| eprintln!("muelle: accesorios: {error:#}"))
        .ok();
        self.refresh(gfx)
    }

    pub fn set_widgets(&mut self, gfx: &Gfx, widgets: MenuBarWidgets) -> Result<()> {
        for mirror in &mut self.mirrors {
            mirror.set_widgets(gfx, widgets)?;
        }
        if self.widgets == widgets {
            return Ok(());
        }
        if !widgets.island_hover_expand {
            self.cancel_island_hover();
        }
        self.widgets = widgets;
        self.refresh(gfx)
    }

    /// The volume slider under the speaker icon (issue #55).
    pub(super) fn open_volume_panel(&mut self, gfx: &Gfx) -> Result<()> {
        self.open_icon_panel(gfx, Island::Volume)
    }

    pub(super) fn open_icon_panel(&mut self, gfx: &Gfx, island: Island) -> Result<()> {
        // A panel still closing, as the island the click dismissed, would
        // take this one with it when its animation ends.
        self.cancel_panel_close();
        // The panel tells the figure: the tip over its icon goes.
        if let Some(tip) = &mut self.status_tip {
            tip.cover(None, 0, String::new);
        }
        self.panel = Some(island);
        let mut track = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.hwnd,
            dwHoverTime: 0,
        };
        // SAFETY: `track` describes our live window.
        unsafe { TrackMouseEvent(&mut track)? };
        self.refresh(gfx)
    }

    /// The user's phrases. The copies draw the primary bar's look, so only it
    /// needs them.
    pub fn set_quotes(&mut self, gfx: &Gfx, quotes: crate::quote::Quotes) -> Result<()> {
        if self.quotes == quotes {
            return Ok(());
        }
        self.quotes = quotes;
        self.refresh(gfx)
    }

    /// The time left to concentrate, which stands in for the phrase.
    pub fn set_focus_label(&mut self, gfx: &Gfx, label: Option<String>) -> Result<()> {
        if self.focus == label {
            return Ok(());
        }
        self.focus = label;
        self.refresh(gfx)
    }

    /// What clicking the clock opens; `None` for the notification center.
    pub fn set_clock_target(&mut self, target: Option<&str>) {
        for mirror in &mut self.mirrors {
            mirror.set_clock_target(target);
        }
        if self.clock_target.as_deref() != target {
            self.clock_target = target.map(str::to_owned);
        }
    }
}

impl Drop for MenuBar {
    fn drop(&mut self) {
        self.music_meter = None;
        self.tray_registry = None;
        if let Some(input) = self.tray_input.take() {
            input.geometry(self.hwnd.0 as isize, Vec::new());
        }
        self.tray = None;
        self.keyboard = None;
        self.cancel_progress();
        self.airplane_watch = None;
        self.search_watch = None;
        self.settings_watch = None;
        self.privacy_watch = None;
        self.bluetooth = None;
        self.accessories = None;
        self.exit_animation = None;
        if let Some(media) = self.media.take() {
            media.show_progress_for(media::PROGRESS_MENUBAR, false);
        }
        let _ = ISLAND_HOOK_WINDOW.compare_exchange(
            self.hwnd.0 as isize,
            0,
            Ordering::Relaxed,
            Ordering::Relaxed,
        );
        set_hit_zones(self.hwnd.0 as isize, None);
        edge_watch::set_menu_bar(self.hwnd, None);
        if let Some(hook) = self.outside_click_hook.take() {
            // SAFETY: Do not leave a callback pointing at a destroyed window.
            unsafe {
                let _ = UnhookWindowsHookEx(hook);
            }
        }
        // Give the reserved strip back before the window goes away.
        self.appbar = None;
        if self.shelf_target.take().is_some() {
            shelf_panel::revoke_drop_target(self.hwnd);
        }
        if self.mirror.is_none() {
            crate::shelf::set_listener(crate::shelf::Listener::MenuBar, 0);
        }
        // SAFETY: Our own window, destroyed once.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
