//! Simultaneous Dock mirrors on secondary displays when `dockAllDisplays` is enabled.

use std::time::Instant;

use anyhow::Result;
use muelle_core::{
    frame::{DockEdge, Frame as DockFrame},
    layout::Metrics,
    magnify::{Magnifier, magnify},
    shimmer,
    spring::Spring,
};
use muelle_shell::{
    appbar::{AppBar, Edge},
    launcher,
    system::{self, Monitor},
    tracker,
};
use windows::{
    UI::Composition::Desktop::DesktopWindowTarget,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        System::{LibraryLoader::GetModuleHandleW, WinRT::Composition::ICompositorDesktopInterop},
        UI::{
            Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, IDC_ARROW,
                LoadCursorW, MA_NOACTIVATE, RegisterClassW, SetTimer, WINDOW_EX_STYLE,
                WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_RBUTTONUP,
                WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
                WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
            },
        },
    },
    core::{Interface, w},
};

use crate::scene::{Frame, Scene, SceneInput, SlotContent, Theme};

use super::{
    APPBAR_CALLBACK, App, ENTER_HALO, Entry, FLOAT_MARGIN, HIDE_DELAY_MS, HIDE_TIMER, HOVER_OMEGA,
    LABEL_ROOM, LEAVE_HALO, Outside, RANGE_IN_ICONS, REVEAL_STRIP, Role, SHADOW_ROOM,
    SIDE_LABEL_MAX, Stage, StageKey, WM_MOUSELEAVE,
    clock::card_places,
    mirror_cards::MirrorCard,
    place,
    rendering::{dock_origin, fitted_layout, indicator_edge_padding},
    window_of, with_app, with_app_then,
};

const MIRROR_CLASS: windows::core::PCWSTR = w!("MuelleDockMirror");
/// Extended style for a secondary display's visual surface. `WS_EX_TRANSPARENT`
/// only passes clicks through to other processes when paired with `WS_EX_LAYERED`
/// (issue #205).
const VISUAL_EX_STYLE: WINDOW_EX_STYLE = WINDOW_EX_STYLE(
    WS_EX_NOREDIRECTIONBITMAP.0
        | WS_EX_TOPMOST.0
        | WS_EX_TOOLWINDOW.0
        | WS_EX_NOACTIVATE.0
        | WS_EX_LAYERED.0
        | WS_EX_TRANSPARENT.0,
);

pub(super) struct DockMirror {
    pub(super) screen: RECT,
    pub(super) visual: HWND,
    pub(super) input: HWND,
    pub(super) target: DesktopWindowTarget,
    pub(super) appbar: Option<AppBar>,
    pub(super) stage: Option<Stage>,
    pub(super) fullscreen: bool,
    pub(super) hovering: bool,
    pub(super) cursor: f32,
    pub(super) amount: Spring,
    /// 0 out, 1 away: it hides as the main Dock does (issue #235).
    pub(super) slide: Spring,
    pub(super) hovered: Option<usize>,
    /// Its own copies of the cards at the Dock's end.
    pub(super) cards: Vec<MirrorCard>,
    /// The pointer is on one of them.
    pub(super) card_hover: bool,
}

impl Drop for DockMirror {
    fn drop(&mut self) {
        self.cards.clear();
        self.appbar = None;
        // SAFETY: Both HWNDs are owned by this mirror on the UI thread.
        unsafe {
            let _ = DestroyWindow(self.input);
            let _ = DestroyWindow(self.visual);
        }
    }
}

impl DockMirror {
    /// Whether this mirror is on screen: not hidden by a fullscreen app on its display and not
    /// slid away. Its slide is the normalized spring, not pixels.
    pub(super) fn on_screen(&self) -> bool {
        !self.fullscreen && !shimmer::spring_away(self.slide.value)
    }

    fn create(gfx: &crate::gfx::Gfx, screen: RECT, slide_omega: f32) -> Result<Self> {
        let (visual, input) = unsafe {
            let instance = GetModuleHandleW(None)?;
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(mirror_dock_wndproc),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: MIRROR_CLASS,
                ..Default::default()
            });
            let visual = CreateWindowExW(
                VISUAL_EX_STYLE,
                MIRROR_CLASS,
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
            let _ = system::enable_host_backdrop(visual.0 as isize);
            let input = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                MIRROR_CLASS,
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
            let _ = windows::Win32::UI::WindowsAndMessaging::SetLayeredWindowAttributes(
                input,
                windows::Win32::Foundation::COLORREF(0),
                1,
                windows::Win32::UI::WindowsAndMessaging::LWA_ALPHA,
            );
            (visual, input)
        };
        let target = unsafe {
            gfx.compositor
                .cast::<ICompositorDesktopInterop>()?
                .CreateDesktopWindowTarget(visual, true)?
        };
        system::set_window_transitions(visual.0 as isize, false);
        let appbar = AppBar::register(visual, APPBAR_CALLBACK);
        Ok(Self {
            screen,
            visual,
            input,
            target,
            appbar,
            stage: None,
            fullscreen: tracker::foreground_is_fullscreen(screen),
            hovering: false,
            cursor: 0.0,
            amount: Spring::at(0.0, HOVER_OMEGA),
            slide: Spring::at(0.0, slide_omega),
            hovered: None,
            cards: Vec::new(),
            card_hover: false,
        })
    }

    pub(super) fn place_windows(&self) -> Result<()> {
        let Some(stage) = &self.stage else {
            return Ok(());
        };
        let visible = !self.fullscreen;
        place(self.visual, &stage.window_zone, visible)?;
        // Away, only the strip at the screen edge brings it out, as the main
        // Dock's: windows under it take every other click.
        let input_zone = if self.hovering {
            &stage.hover_zone
        } else if self.slide.target == 1.0 {
            &stage.edge_zone
        } else {
            &stage.rest_zone
        };
        place(self.input, input_zone, visible)?;
        for card in &self.cards {
            card.card.raise();
        }
        Ok(())
    }

    pub(super) fn render(&mut self) -> Result<()> {
        let on_screen = self.on_screen();
        let Some(stage) = &mut self.stage else {
            return Ok(());
        };
        let entries_len = stage.key.entries.len();
        let state = magnify(
            &stage.layout,
            self.cursor,
            self.amount.value,
            &stage.magnifier,
        );
        self.hovered = self
            .hovering
            .then(|| state.icon_at(&stage.layout, self.cursor, stage.gap))
            .flatten()
            .filter(|&i| i < entries_len);
        let lifts = vec![0.0; entries_len];
        let at_rest = self.amount.value == 0.0;
        let slide = self.slide.value * stage.slide_distance;
        stage.places = card_places(stage, None, state.right, slide);
        stage.scene.apply(&Frame {
            state: &state,
            hovered: self.hovered,
            lifts: &lifts,
            drag: None,
            target: None,
            slide,
            snap: at_rest,
            visible: on_screen,
        })
    }
}

unsafe extern "system" fn mirror_dock_wndproc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => with_app("dock secundario", |app| app.mirror_mouse_move(hwnd)),
        WM_MOUSELEAVE => with_app("dock secundario", |app| app.mirror_mouse_leave(hwnd)),
        WM_LBUTTONUP => with_app_then("clic dock secundario", |app| app.mirror_click(hwnd)),
        WM_MBUTTONUP => with_app_then("clic central dock secundario", |app| {
            app.mirror_middle_click(hwnd)
        }),
        WM_RBUTTONUP => with_app_then("menú dock secundario", |app| app.mirror_right_click(hwnd)),
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
    LRESULT(0)
}

impl App {
    pub(super) fn sync_dock_mirrors(&mut self, primary_screen: RECT) -> Result<()> {
        if !self.config.dock_all_displays {
            self.dock_mirrors.clear();
            self.sync_mirror_cards();
            return Ok(());
        }
        // Turning mirrors on need not change the primary scene key. A local
        // primary Dock may never have requested the other displays' icons.
        if self.config.dock_apps == muelle_config::DockApps::Display
            && let Some((scale, look, wanted, edge)) = self.assets_for
        {
            self.prepare_assets(wanted, scale, look, edge);
        }
        let connected = system::displays::connected();
        self.display_ids = connected
            .iter()
            .map(|d| (d.monitor.screen, d.id.clone()))
            .collect();
        let others: Vec<Monitor> = connected
            .into_iter()
            .map(|d| d.monitor)
            .filter(|m| m.screen != primary_screen)
            .collect();
        self.dock_mirrors
            .retain(|mirror| others.iter().any(|m| m.screen == mirror.screen));
        for monitor in &others {
            if !self
                .dock_mirrors
                .iter()
                .any(|mirror| mirror.screen == monitor.screen)
                && let Ok(mirror) = DockMirror::create(
                    &self.gfx,
                    monitor.screen,
                    self.config.dock_auto_hide_speed.omega(),
                )
            {
                self.dock_mirrors.push(mirror);
            }
        }
        for index in 0..self.dock_mirrors.len() {
            let screen = self.dock_mirrors[index].screen;
            if let Some(monitor) = others.iter().find(|m| m.screen == screen) {
                self.refresh_dock_mirror(index, *monitor)?;
            }
        }
        // A new display's Dock hides at once if the main one would.
        self.hide_unused_dock_mirrors();
        Ok(())
    }

    fn refresh_dock_mirror(&mut self, index: usize, monitor: Monitor) -> Result<()> {
        let edge = self.position_on(monitor.screen);
        let key = StageKey {
            edge_gap: self.config.dock_edge_gap,
            window_gap: self.config.dock_window_gap,
            screen: monitor.screen,
            edge,
            top_inset: self.menu_bar_inset(monitor.screen, edge),
            scale: monitor.scale,
            look: crate::appearance::current(),
            bin_full: self.bin_full,
            // Its reserved strip follows hiding: rebuilt when that changes.
            auto_hide: self.config.auto_hide,
            smart_hide: self.config.smart_hide,
            icon_size: self.config.effective_icon_size(),
            density: self.config.dock_density,
            max_scale: self.config.max_scale(),
            indicators: self.config.show_indicators,
            widgets: self.shown_widgets(),
            card_sizes: self.card_sizes(edge),
            tiles: self.icon_tiles(),
            explorer_icon: self.config.explorer_icon,
            start_icon: self.config.start_icon,
            entries: self.entries_on_display(monitor.screen),
        };
        if self.dock_mirrors[index]
            .stage
            .as_ref()
            .is_some_and(|stage| stage.key == key)
        {
            return Ok(());
        }

        let scale = monitor.scale;
        let max_scale = key.max_scale;
        let (gap, padding) = key.density.spacing();
        let edge_padding = indicator_edge_padding(scale, key.indicators);
        let mut metrics = Metrics {
            icon: key.icon_size as f32,
            gap,
            padding,
            ..Metrics::DEFAULT
        }
        .scaled(scale);
        metrics.edge_padding = edge_padding;
        let theme = Theme::new(key.look);
        let px = |logical: f32| (logical * scale).round();
        let screen = monitor.screen;
        let screen_width = (screen.right - screen.left) as f32;
        let span_start = (screen.top + key.top_inset) as f32;
        let length_room = if edge.is_vertical() {
            screen.bottom as f32 - span_start
        } else {
            screen_width
        };
        let available = (length_room - 2.0 * px(FLOAT_MARGIN)).max(1.0);
        let (metrics, sizes, mut dock) = fitted_layout(&key, metrics, available);
        dock.width = dock.width.round();
        dock.elastic_width = dock.width;
        dock.height = dock.height.round();

        let magnifier = Magnifier {
            range: RANGE_IN_ICONS * (metrics.icon + metrics.gap),
            max_scale,
        };
        let side_growth = (magnifier.max_growth() / 2.0).ceil();
        let rise = (metrics.icon * (max_scale - 1.0)).ceil();
        let margin = px(key.edge_gap as f32);
        let (dock_x, dock_y) = dock_origin(
            screen,
            edge,
            key.top_inset,
            (dock.width, dock.height),
            margin,
        );
        let frame = DockFrame::new(edge, (dock_x, dock_y), dock.height);
        let strip = if self.config.hides_automatically() {
            0
        } else {
            (dock.height + margin + px(key.window_gap as f32)) as i32
        };
        let (box_width, box_height) = if edge.is_vertical() {
            (dock.height, dock.width)
        } else {
            (dock.width, dock.height)
        };
        let (dock_right, dock_bottom) = (dock_x + box_width, dock_y + box_height);
        let zone = move |before: f32, inward: f32, after: f32, outward: f32| match edge {
            DockEdge::Bottom => RECT {
                left: (dock_x - before) as i32,
                top: (dock_y - inward) as i32,
                right: (dock_right + after) as i32,
                bottom: ((dock_bottom + outward) as i32).min(screen.bottom),
            },
            DockEdge::Left => RECT {
                left: ((dock_x - outward) as i32).max(screen.left),
                top: (dock_y - before) as i32,
                right: (dock_right + inward) as i32,
                bottom: (dock_bottom + after) as i32,
            },
            DockEdge::Right => RECT {
                left: (dock_x - inward) as i32,
                top: (dock_y - before) as i32,
                right: ((dock_right + outward) as i32).min(screen.right),
                bottom: (dock_bottom + after) as i32,
            },
        };
        let room = px(SHADOW_ROOM);
        let label_room = if edge.is_vertical() {
            px(12.0) + px(SIDE_LABEL_MAX) * 0.5
        } else {
            px(LABEL_ROOM)
        };
        let (room_x, room_top) = (room + side_growth, rise + label_room);
        let window_zone = zone(room_x, room_top, room_x, room.max(margin));
        let window_frame = DockFrame::new(
            edge,
            (
                dock_x - window_zone.left as f32,
                dock_y - window_zone.top as f32,
            ),
            dock.height,
        );
        let primary_matches = self
            .assets_for
            .is_some_and(|(asset_scale, _, _, asset_edge)| {
                asset_edge == edge && (asset_scale - scale).abs() < 0.01
            });
        let custom_labels: Vec<Option<crate::gfx::LabelBrush>> = if primary_matches {
            Vec::new()
        } else {
            key.entries
                .iter()
                .map(|entry| {
                    let asset = entry.id.as_ref().and_then(|id| self.assets.get(id))?;
                    if asset.label_text.is_empty() {
                        return None;
                    }
                    self.gfx
                        .label_brush(&asset.label_text, scale, key.look.light, edge)
                        .ok()
                })
                .collect()
        };
        let contents: Vec<SlotContent<'_>> = key
            .entries
            .iter()
            .enumerate()
            .map(|(i, entry)| {
                let asset = entry.id.as_ref().and_then(|id| self.assets.get(id));
                let label = if primary_matches {
                    asset.and_then(|asset| asset.label.as_ref())
                } else {
                    custom_labels.get(i).and_then(Option::as_ref)
                };
                let badge = entry
                    .id
                    .as_deref()
                    .and_then(window_of)
                    .and_then(|hwnd| self.windows.iter().find(|window| window.hwnd == hwnd))
                    .and_then(|window| self.assets.get(&window.app_id))
                    .and_then(|asset| asset.icon.as_ref());
                SlotContent {
                    icon: asset.and_then(|asset| asset.icon.as_ref()),
                    label,
                    running: entry.running && self.config.show_indicators,
                    badge,
                }
            })
            .collect();
        let scene = Scene::build(
            &self.gfx,
            &SceneInput {
                layout: &dock,
                contents: &contents,
                theme,
                scale,
                frame: window_frame,
                shimmer_enabled: self.config.dock_shimmer,
                remove_label: self.remove_label.as_ref(),
            },
        )?;
        let enter = px(ENTER_HALO);
        let leave = px(LEAVE_HALO);
        let stage = Stage {
            key,
            window_zone,
            scene,
            reorder: None,
            magnifier,
            icon: metrics.icon,
            gap: metrics.gap,
            scale,
            frame,
            window_frame,
            rest_zone: zone(enter, enter, enter, enter.max(margin)),
            hover_zone: zone(
                side_growth + leave,
                rise + leave,
                side_growth + leave,
                leave.max(margin),
            ),
            edge_zone: match edge {
                DockEdge::Bottom => RECT {
                    left: (dock_x - side_growth) as i32,
                    top: screen.bottom - REVEAL_STRIP,
                    right: (dock_right + side_growth) as i32,
                    bottom: screen.bottom,
                },
                DockEdge::Left => RECT {
                    left: screen.left,
                    top: (dock_y - side_growth) as i32,
                    right: screen.left + REVEAL_STRIP,
                    bottom: (dock_bottom + side_growth) as i32,
                },
                DockEdge::Right => RECT {
                    left: screen.right - REVEAL_STRIP,
                    top: (dock_y - side_growth) as i32,
                    right: screen.right,
                    bottom: (dock_bottom + side_growth) as i32,
                },
            },
            slide_distance: dock.height + margin + room,
            places: Default::default(),
            sizes,
            layout: dock,
        };
        let mirror = &mut self.dock_mirrors[index];
        // Drawn for the other edge.
        if mirror
            .stage
            .as_ref()
            .is_some_and(|before| before.key.edge != edge)
        {
            mirror.cards.clear();
        }
        mirror.target.SetRoot(&stage.scene.root)?;
        mirror.stage = Some(stage);
        mirror.fullscreen = tracker::foreground_is_fullscreen(screen);
        mirror.place_windows()?;
        mirror.render()?;
        self.sync_mirror_cards();
        let mirror = &mut self.dock_mirrors[index];
        if self.edge_free
            && let Some(appbar) = &mut mirror.appbar
        {
            let side = match edge {
                DockEdge::Bottom => Edge::Bottom,
                DockEdge::Left => Edge::Left,
                DockEdge::Right => Edge::Right,
            };
            appbar.reserve(side, screen, strip);
        }
        Ok(())
    }

    pub(super) fn render_dock_mirrors(&mut self) -> Result<()> {
        for mirror in &mut self.dock_mirrors {
            mirror.render()?;
        }
        self.sync_mirror_cards();
        Ok(())
    }

    pub(super) fn step_dock_mirrors(&mut self, dt: f32) {
        for mirror in &mut self.dock_mirrors {
            mirror.amount.step(dt);
            mirror.slide.step(dt);
        }
    }

    pub(super) fn dock_mirrors_animating(&self) -> bool {
        self.dock_mirrors
            .iter()
            .any(|m| !m.amount.is_settled() || !m.slide.is_settled())
    }

    pub(super) fn refresh_dock_mirror_backdrops(&self) -> Result<()> {
        for mirror in &self.dock_mirrors {
            for card in &mirror.cards {
                card.card.refresh_backdrops(&self.gfx)?;
            }
            if let Some(stage) = &mirror.stage {
                self.gfx
                    .refresh_window_backdrops(mirror.visual, &stage.scene.root)?;
            }
        }
        Ok(())
    }

    /// Re-applies the Windows animation setting to every dock shimmer. Toggling Animation
    /// effects only broadcasts a settings change, so an idle dock would otherwise keep the
    /// old state until its next frame.
    pub(super) fn sync_dock_shimmer(&mut self) -> Result<()> {
        if let Some(stage) = &self.stage {
            stage.scene.set_shimmer_enabled(self.config.dock_shimmer);
            stage.scene.set_shimmer_visible(self.dock_on_screen())?;
        }
        for mirror in &self.dock_mirrors {
            if let Some(stage) = &mirror.stage {
                stage.scene.set_shimmer_enabled(self.config.dock_shimmer);
                stage.scene.set_shimmer_visible(mirror.on_screen())?;
            }
        }
        Ok(())
    }

    pub(super) fn update_dock_mirrors_fullscreen(&mut self) -> Result<bool> {
        let mut any_full = false;
        for mirror in &mut self.dock_mirrors {
            let full = tracker::foreground_is_fullscreen(mirror.screen);
            any_full |= full;
            if mirror.fullscreen != full {
                mirror.fullscreen = full;
                if full {
                    mirror.hovering = false;
                    mirror.amount.target = 0.0;
                }
                mirror.place_windows()?;
                // Windows only moved: sync the shimmer now instead of waiting for a frame.
                if let Some(stage) = &mirror.stage {
                    stage.scene.set_shimmer_visible(mirror.on_screen())?;
                }
            }
        }
        Ok(any_full)
    }

    fn mirror_mouse_move(&mut self, hwnd: HWND) -> Result<()> {
        let Some(index) = self.dock_mirrors.iter().position(|m| m.input == hwnd) else {
            return Ok(());
        };
        let mut point = POINT::default();
        unsafe { GetCursorPos(&mut point)? };
        let mirror = &mut self.dock_mirrors[index];
        if mirror.fullscreen {
            return Ok(());
        }
        let Some(stage) = &mirror.stage else {
            return Ok(());
        };
        let (along, across) = stage.to_dock(point);
        let rise = stage.icon * (stage.magnifier.max_scale - 1.0) * mirror.amount.value;
        if mirror.hovering && across < -rise - LEAVE_HALO * stage.scale {
            return self.mirror_mouse_leave(hwnd);
        }
        mirror.cursor = along;
        let was_hovering = mirror.hovering;
        mirror.hovering = true;
        mirror.amount.target = 1.0;
        // Its edge strip brings it out, as the main Dock's.
        mirror.slide.target = 0.0;
        let mut track = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: mirror.input,
            dwHoverTime: 0,
        };
        unsafe {
            let _ = TrackMouseEvent(&mut track);
        }
        if !was_hovering {
            mirror.place_windows()?;
        }
        mirror.render()?;
        self.last_frame = Instant::now();
        Ok(())
    }

    fn mirror_mouse_leave(&mut self, hwnd: HWND) -> Result<()> {
        let Some(index) = self.dock_mirrors.iter().position(|m| m.input == hwnd) else {
            return Ok(());
        };
        let mirror = &mut self.dock_mirrors[index];
        if !mirror.hovering {
            return Ok(());
        }
        mirror.hovering = false;
        mirror.amount.target = 0.0;
        mirror.place_windows()?;
        mirror.render()?;
        self.last_frame = Instant::now();
        if self.config.hides_automatically() {
            // SAFETY: Timer on the main Dock's window, whose expiry decides
            // every Dock's hiding (`hide_if_unused`).
            unsafe { SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None) };
        }
        Ok(())
    }

    fn mirror_entry_at(&self, hwnd: HWND) -> Option<(Entry, POINT, RECT)> {
        let mirror = self.dock_mirrors.iter().find(|m| m.input == hwnd)?;
        let stage = mirror.stage.as_ref()?;
        let mut point = POINT::default();
        unsafe { GetCursorPos(&mut point).ok()? };
        let (along, _) = stage.to_dock(point);
        let state = magnify(&stage.layout, along, mirror.amount.value, &stage.magnifier);
        let idx = state.icon_at(&stage.layout, along, stage.gap)?;
        stage
            .key
            .entries
            .get(idx)
            .cloned()
            .map(|entry| (entry, point, mirror.screen))
    }

    /// Where Start opens for the Start icon under the pointer on a mirror.
    fn mirror_start_anchor(&self, hwnd: HWND) -> Option<launcher::StartAnchor> {
        let mirror = self.dock_mirrors.iter().find(|m| m.input == hwnd)?;
        let stage = mirror.stage.as_ref()?;
        let mut point = POINT::default();
        // SAFETY: Writes only the local point.
        unsafe { GetCursorPos(&mut point).ok()? };
        let (along, _) = stage.to_dock(point);
        let state = magnify(&stage.layout, along, mirror.amount.value, &stage.magnifier);
        let index = state.icon_at(&stage.layout, along, stage.gap)?;
        super::menus::rested_start_anchor(stage, index)
    }

    fn mirror_click(&mut self, hwnd: HWND) -> Result<Option<Outside>> {
        let Some((entry, _, screen)) = self.mirror_entry_at(hwnd) else {
            return Ok(None);
        };
        let (Some(id), role) = (entry.id.clone(), entry.role) else {
            return Ok(None);
        };
        Ok(match role {
            Role::App => self.click_app_on(id, Some(screen)),
            Role::Start => Some(self.open_start(self.mirror_start_anchor(hwnd))),
            Role::Window => window_of(&id).and_then(|w| self.activating(vec![w])),
            Role::Folder | Role::PinnedFolder | Role::Trash | Role::Shortcuts => {
                Some(Outside::Open(id))
            }
            Role::Separator => None,
            Role::Group => {
                let member = entry
                    .members
                    .iter()
                    .find(|id| {
                        self.config.dock_apps == muelle_config::DockApps::Display
                            && !self.windows_of_on(id, Some(screen)).is_empty()
                    })
                    .or_else(|| entry.members.first())
                    .cloned();
                member.and_then(|id| self.click_app_on(id, Some(screen)))
            }
        })
    }

    fn mirror_middle_click(&mut self, hwnd: HWND) -> Result<Option<Outside>> {
        let Some((entry, _, _)) = self.mirror_entry_at(hwnd) else {
            return Ok(None);
        };
        let (Some(id), Role::App) = (entry.id.clone(), entry.role) else {
            return Ok(None);
        };
        Ok(Some(Outside::Open(id)))
    }

    fn mirror_right_click(&mut self, hwnd: HWND) -> Result<Option<Outside>> {
        let Some((_, point, _)) = self.mirror_entry_at(hwnd) else {
            return Ok(None);
        };
        let _ = point;
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirror_visual_window_is_click_through_across_processes() -> Result<()> {
        use windows::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongPtrW};
        // SAFETY: Registers a test-local class and creates/destroys a hidden 0x0 HWND.
        let ex_style = unsafe {
            let instance = GetModuleHandleW(None)?;
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(mirror_dock_wndproc),
                hInstance: instance.into(),
                lpszClassName: MIRROR_CLASS,
                ..Default::default()
            });
            let hwnd = CreateWindowExW(
                VISUAL_EX_STYLE,
                MIRROR_CLASS,
                w!("Muelle mirror visual test"),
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
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let _ = DestroyWindow(hwnd);
            style
        };
        assert_ne!(ex_style & WS_EX_NOREDIRECTIONBITMAP.0, 0);
        assert_ne!(ex_style & WS_EX_LAYERED.0, 0);
        assert_ne!(ex_style & WS_EX_TRANSPARENT.0, 0);
        assert_ne!(ex_style & WS_EX_NOACTIVATE.0, 0);
        Ok(())
    }
}
