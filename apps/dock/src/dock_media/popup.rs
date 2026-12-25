//! Standalone music player popup anchored to the Dock Media Card.
//!
//! Reuses the exact same `PlayerCanvas` rendering, Classic/Card designs,
//! progress scrubbing, volume controls, virtualized local music library, and
//! `MusicKeyboard` focus handling as the Menu Bar's music island — working
//! identically whether the Menu Bar is enabled or hidden.

mod input;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::Result;
use muelle_config::PlayerStyle;
use muelle_core::frame::DockEdge;
use muelle_search::input::{Edit, Typing, edit_key};
use muelle_shell::{
    status::{AudioWatch, Volume},
    system,
};
use windows::{
    UI::Composition::{CompositionSurfaceBrush, Desktop::DesktopWindowTarget},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        System::{LibraryLoader::GetModuleHandleW, WinRT::Composition::ICompositorDesktopInterop},
        UI::{
            Input::KeyboardAndMouse::{
                GetCapture, GetKeyState, ReleaseCapture, SetCapture, VIRTUAL_KEY,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, IDC_ARROW, KillTimer, LoadCursorW,
                MA_NOACTIVATE, PostMessageW, RegisterClassW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
                SWP_SHOWWINDOW, SetCursor, SetTimer, SetWindowPos, ShowWindow, WM_ACTIVATE, WM_APP,
                WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN,
                WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_SETCURSOR,
                WM_TIMER, WNDCLASSW, WNDPROC, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
                WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
    core::{Interface, PCWSTR, w},
};
use windows_numerics::{Vector2, Vector3};

use crate::{
    appearance::Look as AppearanceLook,
    gfx::Gfx,
    media::{self, Control as MediaControl, Track},
    menubar::{
        CoverKey, Island, IslandAction, IslandHit, LIBRARY_HEIGHT, LibraryDrag, LibraryListHit,
        LibrarySearchHit, LibraryViewport, PANEL_RADIUS, PANEL_SHADOW_MARGIN, PLAYER_CARD_HEIGHT,
        PLAYER_CARD_WIDTH, PLAYER_SOURCE_HEIGHT, ProgressControls, SeekGesture, Span,
        VolumeControls, VolumeTrack,
        controls::{from_touchpad, pill_scroll_for_y, volume_percent, wheel_percent},
        island::{IslandGeometry, popup_surface, track_title},
        keyboard::MusicKeyboard,
        panels::PlayerCanvas,
    },
    scene::Theme,
};

const CLASSIC_WIDTH: f32 = 360.0;
const CLASSIC_HEIGHT: f32 = 180.0;
const VOLUME_CAPSULE_WIDTH: f32 = 44.0;
const VOLUME_CAPSULE_GAP: f32 = 8.0;

const AUDIO_CHANGED: u32 = WM_APP + 130;
const FOCUS_LOST: u32 = WM_APP + 131;
const CAPTURE_LOST: u32 = WM_APP + 132;
const VOLUME_TIMER: usize = 1;
const PROGRESS_TIMER: usize = 2;

/// Window events routed from the popup's `wndproc` to `App`.
pub enum PopupEvent {
    Press(f32, f32),
    Release(f32, f32),
    Move(f32, f32),
    Wheel(POINT, i16),
    Key(u16, bool),
    Char(u16),
    AudioChanged,
    VolumeFlush,
    ProgressTick,
    CaptureLost,
    FocusLost,
    Close,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Context {
    pub anchor: RECT,
    pub screen: RECT,
    pub edge: DockEdge,
    pub scale: f32,
    pub look: AppearanceLook,
    pub player_style: PlayerStyle,
    pub dark_popup: bool,
    pub local_music_enabled: bool,
}

/// Computes the popup's outer window bounds (including shadow margin) and the
/// inner panel geometry relative to the popup window.
pub struct Layout {
    pub bounds: RECT,
    pub player_span: Span,
    pub player_top: f32,
    pub panel_height: f32,
    pub volume_span: Option<Span>,
}

impl Layout {
    #[expect(
        clippy::too_many_arguments,
        reason = "Popup layout combines anchor, display bounds, edge, scale and active panel modes"
    )]
    pub fn compute(
        anchor: RECT,
        screen: RECT,
        edge: DockEdge,
        scale: f32,
        style: PlayerStyle,
        multiple_players: bool,
        library_open: bool,
        has_volume: bool,
    ) -> Self {
        let px = |v: f32| (v * scale).round();
        let shadow = px(PANEL_SHADOW_MARGIN);

        let base_height = match style {
            PlayerStyle::Classic => CLASSIC_HEIGHT,
            PlayerStyle::Card => {
                PLAYER_CARD_HEIGHT
                    + if multiple_players {
                        PLAYER_SOURCE_HEIGHT
                    } else {
                        0.0
                    }
            }
        };
        let total_logical_h = base_height + if library_open { LIBRARY_HEIGHT } else { 0.0 };
        let panel_h = px(total_logical_h);

        let player_w = px(match style {
            PlayerStyle::Classic => CLASSIC_WIDTH,
            PlayerStyle::Card => PLAYER_CARD_WIDTH,
        });
        let attach_volume = style == PlayerStyle::Classic && has_volume;
        let vol_gap = if attach_volume {
            px(VOLUME_CAPSULE_GAP)
        } else {
            0.0
        };
        let vol_w = if attach_volume {
            px(VOLUME_CAPSULE_WIDTH)
        } else {
            0.0
        };
        let content_w = player_w + vol_gap + vol_w;
        let content_h = panel_h;

        let (content_left, content_top) =
            crate::weather::popup_origin(anchor, screen, edge, scale, (content_w, content_h));

        let bounds = RECT {
            left: (content_left - shadow).round() as i32,
            top: (content_top - shadow).round() as i32,
            right: (content_left + content_w + shadow).round() as i32,
            bottom: (content_top + content_h + shadow).round() as i32,
        };
        let player_span = Span {
            left: shadow,
            right: shadow + player_w,
        };
        let volume_span = attach_volume.then_some(Span {
            left: shadow + player_w + vol_gap,
            right: shadow + player_w + vol_gap + vol_w,
        });

        Self {
            bounds,
            player_span,
            player_top: shadow,
            panel_height: panel_h,
            volume_span,
        }
    }
}

pub struct MediaPopup {
    hwnd: HWND,
    target: DesktopWindowTarget,
    context: Context,
    bounds: RECT,
    media: Arc<media::Watch>,
    audio: Option<AudioWatch>,
    volume: Option<Volume>,
    track: Track,
    library: media::LibrarySnapshot,
    library_open: bool,
    library_search: muelle_search::textfield::TextField,
    library_typing: Typing,
    library_search_focused: bool,
    library_search_hit: Option<LibrarySearchHit>,
    library_search_drag: bool,
    suppress_search_release: bool,
    last_search_click: Option<(Instant, f32)>,
    library_selected: Option<usize>,
    library_scroll: f32,
    library_viewport: Option<LibraryViewport>,
    library_drag: Option<LibraryDrag>,
    suppress_library_release: bool,
    library_list_hit: Option<LibraryListHit>,
    library_covers: (u32, [Option<CompositionSurfaceBrush>; 12]),
    popup_cover: Option<(CoverKey, CompositionSurfaceBrush)>,
    island_hits: Vec<IslandHit>,
    progress_controls: Option<ProgressControls>,
    volume_controls: Option<VolumeControls>,
    seek_gesture: Option<SeekGesture>,
    suppress_seek_release: bool,
    volume_drag: Option<VolumeTrack>,
    suppress_volume_release: bool,
    pending_volume: Option<u8>,
    volume_target: Option<u8>,
    wheel_remainder: f32,
    wheel_level: Option<(Instant, u8)>,
    touchpad_at: Option<Instant>,
    progress_timer: bool,
    keyboard: Option<MusicKeyboard>,
}

impl MediaPopup {
    pub fn open(
        gfx: &Gfx,
        context: Context,
        media: Arc<media::Watch>,
        track: Track,
    ) -> Result<Self> {
        let hwnd = create_window(
            w!("MuelleDockMediaPopup"),
            w!("Muelle Media"),
            Some(popup_proc),
        )?;
        let target = unsafe {
            gfx.compositor
                .cast::<ICompositorDesktopInterop>()?
                .CreateDesktopWindowTarget(hwnd, true)
        };
        let target = match target {
            Ok(target) => target,
            Err(error) => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return Err(error.into());
            }
        };

        let mut audio = AudioWatch::new(hwnd.0 as isize, AUDIO_CHANGED);
        let volume = audio.as_mut().and_then(AudioWatch::volume);
        let library = media.library();
        let auto_library = context.local_music_enabled
            && track.player == media::LOCAL_PLAYER_ID
            && !track.playing
            && track.timeline.is_none();
        if auto_library {
            media.ensure_library();
        }

        let mut popup = Self {
            hwnd,
            target,
            context,
            bounds: RECT::default(),
            media,
            audio,
            volume,
            track,
            library,
            library_open: auto_library,
            library_search: muelle_search::textfield::TextField::default(),
            library_typing: Typing::default(),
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
            popup_cover: None,
            island_hits: Vec::new(),
            progress_controls: None,
            volume_controls: None,
            seek_gesture: None,
            suppress_seek_release: false,
            volume_drag: None,
            suppress_volume_release: false,
            pending_volume: None,
            volume_target: None,
            wheel_remainder: 0.0,
            wheel_level: None,
            touchpad_at: None,
            progress_timer: false,
            keyboard: None,
        };
        popup.rebuild(gfx)?;
        unsafe {
            let _ = ShowWindow(popup.hwnd, SW_SHOWNOACTIVATE);
        }
        popup.keyboard = MusicKeyboard::acquire(popup.hwnd);
        Ok(popup)
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn refresh_backdrops(&self, gfx: &Gfx) -> Result<()> {
        if let Ok(root) = self.target.Root()
            && let Ok(container) = root.cast()
        {
            gfx.refresh_window_backdrops(self.hwnd, &container)?;
        }
        Ok(())
    }

    pub fn update_context(&mut self, gfx: &Gfx, context: Context) -> Result<()> {
        if self.context == context {
            return Ok(());
        }
        let anchor_only = self.context.screen == context.screen
            && self.context.edge == context.edge
            && self.context.scale == context.scale
            && self.context.look == context.look
            && self.context.player_style == context.player_style
            && self.context.dark_popup == context.dark_popup
            && self.context.local_music_enabled == context.local_music_enabled;
        self.context = context;
        if anchor_only {
            let layout = self.compute_layout();
            self.place(layout.bounds)?;
            return Ok(());
        }
        self.rebuild(gfx)
    }

    pub fn update_track(&mut self, gfx: &Gfx, track: Track) -> Result<()> {
        let library = self.media.library();
        let timeline_only = self.library == library
            && self.track.same_content(&track)
            && self.track.timeline.is_some() == track.timeline.is_some();
        self.track = track;
        self.library = library;
        if timeline_only {
            return self.progress_tick(gfx);
        }
        if self
            .seek_gesture
            .as_ref()
            .is_some_and(|gesture| !self.track.same_seek_target(&gesture.track))
        {
            self.cancel_progress();
        }
        self.rebuild(gfx)
    }

    fn compute_layout(&self) -> Layout {
        Layout::compute(
            self.context.anchor,
            self.context.screen,
            self.context.edge,
            self.context.scale,
            self.context.player_style,
            self.track.players.len() > 1,
            self.library_open,
            self.volume.is_some(),
        )
    }

    fn player_logical_height(&self) -> f32 {
        match self.context.player_style {
            PlayerStyle::Classic => CLASSIC_HEIGHT,
            PlayerStyle::Card => {
                PLAYER_CARD_HEIGHT
                    + if self.track.players.len() > 1 {
                        PLAYER_SOURCE_HEIGHT
                    } else {
                        0.0
                    }
            }
        }
    }

    fn place(&mut self, bounds: RECT) -> Result<()> {
        if self.bounds == bounds {
            return Ok(());
        }
        self.bounds = bounds;
        unsafe {
            SetWindowPos(
                self.hwnd,
                Some(windows::Win32::UI::WindowsAndMessaging::HWND_TOPMOST),
                bounds.left,
                bounds.top,
                bounds.right - bounds.left,
                bounds.bottom - bounds.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
        }
        Ok(())
    }

    fn ensure_cover(&mut self, gfx: &Gfx) -> Result<Option<CompositionSurfaceBrush>> {
        let side = match self.context.player_style {
            PlayerStyle::Classic => (34.0 * self.context.scale).round().max(1.0) as u32,
            PlayerStyle::Card => (46.0 * self.context.scale).round().max(1.0) as u32,
        };
        let key = match &self.track.artwork {
            Some(image) => CoverKey::Artwork(image.clone()),
            None => CoverKey::Gradient {
                palette: crate::gfx::media::cover_palette_index(
                    track_title(&self.track),
                    &self.track.artist,
                ),
                side,
            },
        };
        if let Some((cached, brush)) = &self.popup_cover
            && cached.matches(&key)
        {
            return Ok(Some(brush.clone()));
        }
        let brush = match &key {
            CoverKey::Artwork(image) => gfx.icon_brush(image, side)?,
            CoverKey::Gradient { .. } => gfx.gradient_cover_brush(
                track_title(&self.track),
                &self.track.artist,
                side,
                (side as f32) / 2.0,
            )?,
        };
        self.popup_cover = Some((key, brush.clone()));
        Ok(Some(brush))
    }

    fn rebuild(&mut self, gfx: &Gfx) -> Result<()> {
        let layout = self.compute_layout();
        let width = (layout.bounds.right - layout.bounds.left) as f32;
        let height = (layout.bounds.bottom - layout.bounds.top) as f32;
        let c = &gfx.compositor;
        let root = c.CreateContainerVisual()?;
        root.SetSize(Vector2::new(width, height))?;
        let layers = root.Children()?;

        let (theme, popup_light) = if self.context.dark_popup {
            (Theme::for_island_dark(self.context.look.glass), false)
        } else {
            (Theme::new(self.context.look), self.context.look.light)
        };
        let radius = (PANEL_RADIUS * self.context.scale).round();

        self.island_hits.clear();
        self.library_list_hit = None;
        self.library_search_hit = None;
        self.library_viewport = None;
        self.progress_controls = None;
        self.volume_controls = None;

        let cover = self.ensure_cover(gfx)?;
        let geometry = IslandGeometry {
            left: layout.player_span.left,
            top: layout.player_top,
            width: layout.player_span.width(),
            scale: self.context.scale,
            light: popup_light,
        };
        let content = popup_surface(gfx, theme, &layers, geometry, layout.panel_height, radius)?;
        let player_height = self.player_logical_height();
        let chevron_down = self.context.edge == DockEdge::Bottom;
        {
            let mut canvas = PlayerCanvas {
                island_hits: &mut self.island_hits,
                library_list_hit: &mut self.library_list_hit,
                library_search_hit: &mut self.library_search_hit,
                library_viewport: &mut self.library_viewport,
                library_scroll: &mut self.library_scroll,
                library_dragging: self.library_drag.is_some(),
                library_covers: &mut self.library_covers,
                progress_controls: &mut self.progress_controls,
                volume_controls: &mut self.volume_controls,
                volume_target: self.volume_target,
                volume: self.volume,
                library: &self.library,
                library_open: self.library_open,
                library_search: &self.library_search,
                library_search_focused: self.library_search_focused,
                library_selected: self.library_selected,
                player_height,
                chevron_down,
            };
            match self.context.player_style {
                PlayerStyle::Card => canvas.draw_player_card(
                    gfx,
                    &content,
                    geometry,
                    layout.panel_height,
                    &self.track,
                    cover.as_ref(),
                )?,
                PlayerStyle::Classic => canvas.draw_player(
                    gfx,
                    &content,
                    geometry,
                    layout.panel_height,
                    &self.track,
                    cover.as_ref(),
                )?,
            }
            if let Some(volume_span) = layout.volume_span {
                let vol_geom = IslandGeometry {
                    left: volume_span.left,
                    top: layout.player_top,
                    width: volume_span.width(),
                    scale: self.context.scale,
                    light: popup_light,
                };
                let vol_h = (CLASSIC_HEIGHT * self.context.scale).round();
                let vol_content = popup_surface(gfx, theme, &layers, vol_geom, vol_h, radius)?;
                canvas.draw_volume_capsule(gfx, &vol_content, vol_geom)?;
            }
        }

        let previous = self
            .target
            .Root()
            .ok()
            .and_then(|v| v.cast::<windows::UI::Composition::ContainerVisual>().ok());
        self.target.SetRoot(&root)?;
        if let Some(prev) = previous {
            crate::weather::close_tree(&prev);
        }
        self.place(layout.bounds)?;
        self.sync_progress_timer();
        Ok(())
    }

    fn sync_progress_timer(&mut self) {
        let ticking = self.progress_controls.is_some()
            && (self
                .seek_gesture
                .as_ref()
                .is_some_and(|gesture| gesture.pending.is_some())
                || self
                    .track
                    .timeline
                    .is_some_and(|timeline| timeline.advancing(Instant::now())));
        if ticking != self.progress_timer {
            unsafe {
                self.progress_timer = if ticking {
                    SetTimer(Some(self.hwnd), PROGRESS_TIMER, 1000, None) != 0
                } else {
                    let _ = KillTimer(Some(self.hwnd), PROGRESS_TIMER);
                    false
                };
            }
        }
    }

    fn progress_tick(&mut self, gfx: &Gfx) -> Result<()> {
        let stale = self.seek_gesture.as_ref().is_some_and(|gesture| {
            !self.track.same_seek_target(&gesture.track)
                || gesture.pending.is_some_and(|(serial, until)| {
                    Instant::now() >= until
                        || gesture.settled(
                            Some(&self.track),
                            self.media.seek_result(serial),
                            Instant::now(),
                        )
                })
        });
        if stale {
            self.cancel_progress();
        }
        if let Some(timeline) = self.track.timeline
            && let Some(controls) = &mut self.progress_controls
        {
            let preview = self
                .seek_gesture
                .as_ref()
                .and_then(|gesture| gesture.track.timeline.map(|t| t.preview(gesture.fraction)))
                .unwrap_or(timeline);
            controls.paint(gfx, preview, Instant::now())?;
        }
        self.sync_progress_timer();
        Ok(())
    }
}

impl Drop for MediaPopup {
    fn drop(&mut self) {
        self.keyboard = None;
        self.audio = None;
        self.cancel_progress();
        let previous = self
            .target
            .Root()
            .ok()
            .and_then(|v| v.cast::<windows::UI::Composition::ContainerVisual>().ok());
        let _ = self
            .target
            .SetRoot(None::<&windows::UI::Composition::Visual>);
        let _ = self.target.Close();
        if let Some(root) = previous {
            crate::weather::close_tree(&root);
        }
        unsafe {
            let _ = KillTimer(Some(self.hwnd), VOLUME_TIMER);
            let _ = KillTimer(Some(self.hwnd), PROGRESS_TIMER);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// A hidden window for a card's popup, over everything and never activated by
/// a click.
pub(crate) fn create_window(class: PCWSTR, title: PCWSTR, procedure: WNDPROC) -> Result<HWND> {
    // SAFETY: Standard class registration and window creation on the UI thread;
    // the popup destroys the window. Registering an existing class fails
    // harmlessly.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: procedure,
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: class,
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class,
            title,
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
        let _ = system::enable_host_backdrop(hwnd.0 as isize);
        system::set_window_transitions(hwnd.0 as isize, false);
        Ok(hwnd)
    }
}

unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let at = || ((l.0 & 0xFFFF) as i16 as f32, (l.0 >> 16) as i16 as f32);
    let event = match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => return LRESULT(1),
        WM_CLOSE => PopupEvent::Close,
        WM_ACTIVATE if w.0 & 0xffff == 0 => {
            unsafe {
                let _ = PostMessageW(Some(hwnd), FOCUS_LOST, WPARAM(0), LPARAM(0));
            }
            return LRESULT(0);
        }
        FOCUS_LOST => PopupEvent::FocusLost,
        WM_KEYDOWN => PopupEvent::Key(w.0 as u16, l.0 as usize & (1 << 30) != 0),
        WM_CHAR => PopupEvent::Char(w.0 as u16),
        WM_LBUTTONDOWN => {
            let (x, y) = at();
            PopupEvent::Press(x, y)
        }
        WM_LBUTTONUP => {
            let (x, y) = at();
            PopupEvent::Release(x, y)
        }
        WM_MOUSEMOVE => {
            let (x, y) = at();
            PopupEvent::Move(x, y)
        }
        WM_MOUSEWHEEL => {
            let point = POINT {
                x: (l.0 & 0xFFFF) as i16 as i32,
                y: (l.0 >> 16) as i16 as i32,
            };
            PopupEvent::Wheel(point, (w.0 >> 16) as u16 as i16)
        }
        WM_CAPTURECHANGED => {
            unsafe {
                let _ = PostMessageW(Some(hwnd), CAPTURE_LOST, WPARAM(0), LPARAM(0));
            }
            return LRESULT(0);
        }
        CAPTURE_LOST if unsafe { GetCapture() } != hwnd => PopupEvent::CaptureLost,
        AUDIO_CHANGED => PopupEvent::AudioChanged,
        WM_TIMER if w.0 == VOLUME_TIMER => PopupEvent::VolumeFlush,
        WM_TIMER if w.0 == PROGRESS_TIMER => PopupEvent::ProgressTick,
        WM_SETCURSOR => {
            if let Ok(arrow) = unsafe { LoadCursorW(None, IDC_ARROW) } {
                unsafe { SetCursor(Some(arrow)) };
                return LRESULT(1);
            }
            return unsafe { DefWindowProcW(hwnd, msg, w, l) };
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    };
    crate::app::dock_media_popup_event(hwnd, event);
    LRESULT(0)
}

#[cfg(test)]
mod tests;
