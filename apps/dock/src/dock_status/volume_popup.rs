//! Standalone Volume Slider Popup anchored above/beside the Dock Status Card.
//!
//! Reuses `PlayerCanvas::draw_volume_capsule` and the Dock's adaptive glass
//! theme. Supports smooth slider dragging, mute clicking, mouse wheel, Esc and
//! outside-click dismissal, with zero idle overhead when closed.

use std::{
    sync::OnceLock,
    time::{Duration, Instant},
};

use anyhow::Result;
use muelle_core::frame::DockEdge;
use muelle_shell::{
    status::{AudioWatch, Volume},
    system,
};
use windows::{
    UI::Composition::Desktop::DesktopWindowTarget,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        System::{LibraryLoader::GetModuleHandleW, WinRT::Composition::ICompositorDesktopInterop},
        UI::{
            Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, IDC_ARROW, KillTimer,
                LoadCursorW, MA_NOACTIVATE, PostMessageW, RegisterClassW, SW_SHOWNOACTIVATE,
                SWP_NOACTIVATE, SWP_SHOWWINDOW, SetCursor, SetTimer, SetWindowPos, ShowWindow,
                WM_ACTIVATE, WM_APP, WM_CAPTURECHANGED, WM_CLOSE, WM_ERASEBKGND, WM_KEYDOWN,
                WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL,
                WM_SETCURSOR, WM_TIMER, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
                WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
    core::{Interface, w},
};
use windows_numerics::Vector2;

use crate::{
    appearance::Look as AppearanceLook,
    gfx::Gfx,
    media,
    menubar::{
        IslandAction, IslandHit, PANEL_RADIUS, PANEL_SHADOW_MARGIN, VolumeControls, VolumeTrack,
        controls::{from_touchpad, volume_percent, wheel_percent},
        island::{IslandGeometry, popup_surface},
        keyboard::MusicKeyboard,
        panels::PlayerCanvas,
    },
    scene::Theme,
};

const CAPSULE_WIDTH: f32 = 44.0;
const CAPSULE_HEIGHT: f32 = 180.0;
const POPUP_GAP: f32 = 8.0;

const AUDIO_CHANGED: u32 = WM_APP + 140;
const FOCUS_LOST: u32 = WM_APP + 141;
const CAPTURE_LOST: u32 = WM_APP + 142;
const VOLUME_TIMER: usize = 1;

pub enum VolumePopupEvent {
    Press(f32, f32),
    Move(f32, f32),
    Release(f32, f32),
    Wheel(i16),
    Key(u16),
    AudioChanged,
    VolumeFlush,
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
}

/// Computes the volume capsule popup window rectangle (including shadow room).
#[must_use]
pub fn compute_bounds(anchor: RECT, screen: RECT, edge: DockEdge, scale: f32) -> (RECT, f32) {
    let px = |v: f32| (v * scale).round();
    let shadow = px(PANEL_SHADOW_MARGIN);
    let gap = px(POPUP_GAP);
    let margin = px(8.0);
    let w = px(CAPSULE_WIDTH);
    let h = px(CAPSULE_HEIGHT);

    let min_x = screen.left as f32 + margin;
    let max_x = (screen.right as f32 - margin - w).max(min_x);
    let min_y = screen.top as f32 + margin;
    let max_y = (screen.bottom as f32 - margin - h).max(min_y);

    let (left, top) = match edge {
        DockEdge::Bottom => {
            let cx = (anchor.left + anchor.right) as f32 / 2.0;
            (
                (cx - w / 2.0).clamp(min_x, max_x).round(),
                (anchor.top as f32 - gap - h).clamp(min_y, max_y).round(),
            )
        }
        DockEdge::Left => {
            let cy = (anchor.top + anchor.bottom) as f32 / 2.0;
            (
                (anchor.right as f32 + gap).clamp(min_x, max_x).round(),
                (cy - h / 2.0).clamp(min_y, max_y).round(),
            )
        }
        DockEdge::Right => {
            let cy = (anchor.top + anchor.bottom) as f32 / 2.0;
            (
                (anchor.left as f32 - gap - w).clamp(min_x, max_x).round(),
                (cy - h / 2.0).clamp(min_y, max_y).round(),
            )
        }
    };

    (
        RECT {
            left: (left - shadow).round() as i32,
            top: (top - shadow).round() as i32,
            right: (left + w + shadow).round() as i32,
            bottom: (top + h + shadow).round() as i32,
        },
        shadow,
    )
}

pub struct VolumePopup {
    hwnd: HWND,
    target: DesktopWindowTarget,
    context: Context,
    bounds: RECT,
    audio: Option<AudioWatch>,
    volume: Option<Volume>,
    hits: Vec<IslandHit>,
    controls: Option<VolumeControls>,
    drag: Option<VolumeTrack>,
    suppress_release: bool,
    pending_volume: Option<u8>,
    volume_target: Option<u8>,
    wheel_remainder: f32,
    wheel_level: Option<(Instant, u8)>,
    touchpad_at: Option<Instant>,
    keyboard: Option<MusicKeyboard>,
}

impl VolumePopup {
    pub fn open(gfx: &Gfx, context: Context, initial_volume: Option<Volume>) -> Result<Self> {
        let hwnd = create_window(RECT::default())?;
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
        let volume = audio
            .as_mut()
            .and_then(AudioWatch::volume)
            .or(initial_volume);

        let mut popup = Self {
            hwnd,
            target,
            context,
            bounds: RECT::default(),
            audio,
            volume,
            hits: Vec::new(),
            controls: None,
            drag: None,
            suppress_release: false,
            pending_volume: None,
            volume_target: None,
            wheel_remainder: 0.0,
            wheel_level: None,
            touchpad_at: None,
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
            && self.context.look == context.look;
        self.context = context;
        if anchor_only {
            let (bounds, _) =
                compute_bounds(context.anchor, context.screen, context.edge, context.scale);
            self.place(bounds)?;
            return Ok(());
        }
        self.rebuild(gfx)
    }

    fn place(&mut self, bounds: RECT) -> Result<()> {
        if self.bounds == bounds {
            return Ok(());
        }
        self.bounds = bounds;
        unsafe {
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                bounds.left,
                bounds.top,
                bounds.right - bounds.left,
                bounds.bottom - bounds.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
        }
        Ok(())
    }

    fn rebuild(&mut self, gfx: &Gfx) -> Result<()> {
        let (bounds, shadow) = compute_bounds(
            self.context.anchor,
            self.context.screen,
            self.context.edge,
            self.context.scale,
        );
        let width = (bounds.right - bounds.left) as f32;
        let height = (bounds.bottom - bounds.top) as f32;
        let px = |v: f32| (v * self.context.scale).round();

        let root = gfx.compositor.CreateContainerVisual()?;
        root.SetSize(Vector2::new(width, height))?;
        let layers = root.Children()?;

        self.hits.clear();
        self.controls = None;

        let geometry = IslandGeometry {
            left: shadow,
            top: shadow,
            width: px(CAPSULE_WIDTH),
            scale: self.context.scale,
            light: self.context.look.light,
        };
        let theme = Theme::new(self.context.look);
        let radius = px(PANEL_RADIUS);
        let content = popup_surface(gfx, theme, &layers, geometry, px(CAPSULE_HEIGHT), radius)?;

        let mut list_hit = None;
        let mut search_hit = None;
        let mut viewport = None;
        let mut scroll = 0.0;
        let mut covers = (0, std::array::from_fn(|_| None));
        let mut progress = None;
        let empty_lib = media::LibrarySnapshot::default();
        let empty_search = muelle_search::textfield::TextField::default();
        let mut canvas = PlayerCanvas {
            island_hits: &mut self.hits,
            library_list_hit: &mut list_hit,
            library_search_hit: &mut search_hit,
            library_viewport: &mut viewport,
            library_scroll: &mut scroll,
            library_dragging: false,
            library_covers: &mut covers,
            progress_controls: &mut progress,
            volume_controls: &mut self.controls,
            volume_target: self.volume_target,
            volume: self.volume,
            library: &empty_lib,
            library_open: false,
            library_search: &empty_search,
            library_search_focused: false,
            library_selected: None,
            player_height: CAPSULE_HEIGHT,
            chevron_down: true,
        };
        canvas.draw_volume_capsule(gfx, &content, geometry)?;

        let previous = self
            .target
            .Root()
            .ok()
            .and_then(|v| v.cast::<windows::UI::Composition::ContainerVisual>().ok());
        self.target.SetRoot(&root)?;
        if let Some(prev) = previous {
            crate::weather::close_tree(&prev);
        }
        self.place(bounds)
    }

    /// Processes a volume popup event. Returns `Ok(true)` if the popup should
    /// be closed.
    pub fn handle_event(&mut self, gfx: &Gfx, event: VolumePopupEvent) -> Result<bool> {
        match event {
            VolumePopupEvent::Close => return Ok(true),
            VolumePopupEvent::Key(0x1b) => return Ok(true),
            VolumePopupEvent::Key(_) => {}
            VolumePopupEvent::FocusLost => {
                if self.keyboard.as_ref().is_some_and(|kb| !kb.owns_focus()) {
                    return Ok(true);
                }
            }
            VolumePopupEvent::AudioChanged => {
                let next = self.audio.as_mut().and_then(AudioWatch::volume);
                let muted_or_gone = self.volume.is_some() != next.is_some()
                    || self.volume.map(|v| (v.level, v.muted)) != next.map(|v| (v.level, v.muted));
                self.volume = next;
                if next.is_none() {
                    return Ok(true);
                }
                if muted_or_gone {
                    self.rebuild(gfx)?;
                } else if let Some(vol) = next
                    && let Some(controls) = &mut self.controls
                {
                    controls.paint(gfx, self.volume_target.unwrap_or(vol.percent))?;
                }
            }
            VolumePopupEvent::VolumeFlush => {
                self.flush_volume()?;
            }
            VolumePopupEvent::CaptureLost => {
                self.release_drag(None)?;
            }
            VolumePopupEvent::Press(x, y) => {
                self.suppress_release = false;
                if let Some(IslandAction::Volume(span)) = self
                    .hits
                    .iter()
                    .find(|hit| hit.at(x, y) && matches!(hit.action, IslandAction::Volume(_)))
                    .map(|hit| hit.action)
                {
                    self.drag = Some(span);
                    unsafe {
                        SetCapture(self.hwnd);
                    }
                    self.queue_volume(span, x, y);
                    if let Some(percent) = self.volume_target
                        && let Some(controls) = &mut self.controls
                    {
                        controls.paint(gfx, percent)?;
                    }
                }
            }
            VolumePopupEvent::Move(x, y) => {
                if let Some(span) = self.drag {
                    self.queue_volume(span, x, y);
                    if let Some(percent) = self.volume_target
                        && let Some(controls) = &mut self.controls
                    {
                        controls.paint(gfx, percent)?;
                    }
                }
            }
            VolumePopupEvent::Release(x, y) => {
                if !self.release_drag(Some((x, y)))?
                    && self
                        .hits
                        .iter()
                        .any(|hit| hit.at(x, y) && matches!(hit.action, IslandAction::Mute))
                {
                    if let Some(audio) = &mut self.audio {
                        audio.toggle_mute()?;
                        self.volume = audio.volume();
                    }
                    self.rebuild(gfx)?;
                }
            }
            VolumePopupEvent::Wheel(delta) => {
                if delta != 0
                    && let Some(volume) = self.volume
                {
                    let delta = if from_touchpad(&mut self.touchpad_at, Instant::now(), delta) {
                        delta.saturating_neg()
                    } else {
                        delta
                    };
                    let change = wheel_percent(&mut self.wheel_remainder, delta);
                    if change != 0 {
                        let now = Instant::now();
                        let from = self
                            .wheel_level
                            .filter(|(at, _)| {
                                now.saturating_duration_since(*at) < Duration::from_millis(600)
                            })
                            .map_or(volume.percent, |(_, level)| level);
                        let level = (i32::from(from) + change).clamp(0, 100) as u8;
                        self.wheel_level = Some((now, level));
                        if let Some(audio) = &mut self.audio {
                            audio.set_percent(level)?;
                        }
                        if let Some(controls) = &mut self.controls {
                            controls.paint(gfx, level)?;
                        }
                    }
                }
            }
        }
        Ok(false)
    }

    fn queue_volume(&mut self, span: VolumeTrack, x: f32, y: f32) {
        let percent = volume_percent(span, x, y);
        self.volume_target = Some(percent);
        if let Some(controls) = &mut self.controls {
            let _ = controls.move_to(percent);
        }
        if self.pending_volume == Some(percent)
            || (self.pending_volume.is_none()
                && self
                    .volume
                    .is_some_and(|v| v.percent == percent && !v.muted))
        {
            return;
        }
        let arm = self.pending_volume.is_none();
        self.pending_volume = Some(percent);
        if arm {
            unsafe {
                SetTimer(Some(self.hwnd), VOLUME_TIMER, 33, None);
            }
        }
    }

    fn flush_volume(&mut self) -> Result<()> {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), VOLUME_TIMER);
        }
        if let Some(percent) = self.pending_volume.take()
            && let Some(audio) = &mut self.audio
        {
            audio.set_percent(percent)?;
        }
        Ok(())
    }

    fn release_drag(&mut self, point: Option<(f32, f32)>) -> Result<bool> {
        let Some(span) = self.drag.take() else {
            return Ok(point.is_some() && std::mem::take(&mut self.suppress_release));
        };
        self.suppress_release = true;
        if let Some((x, y)) = point {
            self.queue_volume(span, x, y);
        }
        unsafe {
            if GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
        }
        if let Err(error) = self.flush_volume() {
            muelle_shell::log::line(&format!("ajustar volumen (estado dock): {error:#}"));
        }
        self.volume_target = None;
        Ok(true)
    }
}

impl Drop for VolumePopup {
    fn drop(&mut self) {
        self.keyboard = None;
        self.audio = None;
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
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn create_window(bounds: RECT) -> Result<HWND> {
    static CLASS: OnceLock<()> = OnceLock::new();
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = w!("MuelleDockVolumePopup");
        CLASS.get_or_init(|| {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(popup_proc),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: class,
                ..Default::default()
            });
        });
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class,
            w!("Muelle Volume"),
            WS_POPUP,
            bounds.left,
            bounds.top,
            bounds.right - bounds.left,
            bounds.bottom - bounds.top,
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
        WM_CLOSE => VolumePopupEvent::Close,
        WM_ACTIVATE if w.0 & 0xffff == 0 => {
            unsafe {
                let _ = PostMessageW(Some(hwnd), FOCUS_LOST, WPARAM(0), LPARAM(0));
            }
            return LRESULT(0);
        }
        FOCUS_LOST => VolumePopupEvent::FocusLost,
        WM_KEYDOWN => VolumePopupEvent::Key(w.0 as u16),
        WM_LBUTTONDOWN => {
            let (x, y) = at();
            VolumePopupEvent::Press(x, y)
        }
        WM_LBUTTONUP => {
            let (x, y) = at();
            VolumePopupEvent::Release(x, y)
        }
        WM_MOUSEMOVE => {
            let (x, y) = at();
            VolumePopupEvent::Move(x, y)
        }
        WM_MOUSEWHEEL => VolumePopupEvent::Wheel((w.0 >> 16) as u16 as i16),
        WM_CAPTURECHANGED => {
            unsafe {
                let _ = PostMessageW(Some(hwnd), CAPTURE_LOST, WPARAM(0), LPARAM(0));
            }
            return LRESULT(0);
        }
        CAPTURE_LOST if unsafe { GetCapture() } != hwnd => VolumePopupEvent::CaptureLost,
        AUDIO_CHANGED => VolumePopupEvent::AudioChanged,
        WM_TIMER if w.0 == VOLUME_TIMER => VolumePopupEvent::VolumeFlush,
        WM_SETCURSOR => {
            if let Ok(arrow) = unsafe { LoadCursorW(None, IDC_ARROW) } {
                unsafe { SetCursor(Some(arrow)) };
                return LRESULT(1);
            }
            return unsafe { DefWindowProcW(hwnd, msg, w, l) };
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    };
    crate::app::dock_status_volume_event(hwnd, event);
    LRESULT(0)
}

#[allow(dead_code)]
fn _point_unused() -> POINT {
    POINT::default()
}

#[cfg(test)]
mod tests {
    use super::compute_bounds;
    use muelle_core::frame::DockEdge;
    use windows::Win32::Foundation::RECT;

    #[test]
    fn volume_popup_anchors_above_bottom_dock_and_beside_side_docks() {
        let screen = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let bottom_anchor = RECT {
            left: 1400,
            top: 1016,
            right: 1440,
            bottom: 1036,
        };
        let (bottom_bounds, shadow) = compute_bounds(bottom_anchor, screen, DockEdge::Bottom, 1.0);
        assert!(bottom_bounds.bottom - shadow as i32 <= bottom_anchor.top);
        assert!(bottom_bounds.top + shadow as i32 >= screen.top);

        let left_anchor = RECT {
            left: 8,
            top: 600,
            right: 56,
            bottom: 620,
        };
        let (left_bounds, shadow) = compute_bounds(left_anchor, screen, DockEdge::Left, 1.0);
        assert!(left_bounds.left + shadow as i32 >= left_anchor.right);

        let right_anchor = RECT {
            left: 1864,
            top: 600,
            right: 1912,
            bottom: 620,
        };
        let (right_bounds, shadow) = compute_bounds(right_anchor, screen, DockEdge::Right, 1.0);
        assert!(right_bounds.right - shadow as i32 <= right_anchor.left);
    }
}
