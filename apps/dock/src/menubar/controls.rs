//! Pointer gestures inside the popups: seeking, volume dragging and
//! scrolling the usage list.

use anyhow::Result;
use muelle_shell::status::Volume;
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::POINT,
    UI::{
        Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture},
        WindowsAndMessaging::{KillTimer, SetTimer},
    },
};
use windows_numerics::Vector3;

use crate::gfx::Gfx;

use super::{
    Action, Island, IslandAction, LibraryDrag, LibraryViewport, MenuBar, PROGRESS_TIMER,
    SeekGesture, Span, VOLUME_TIMER, VolumeTrack,
};

impl MenuBar {
    pub(super) fn sync_progress_watch(&mut self) {
        let shown = self.music_popup_shown() || self.mirrors.iter().any(MenuBar::music_popup_shown);
        if let Some(media) = &self.media {
            media.show_progress(shown);
        }
        let ticking = shown
            && self.progress_controls.is_some()
            && (self
                .seek_gesture
                .as_ref()
                .is_some_and(|gesture| gesture.pending.is_some())
                || self
                    .look
                    .as_ref()
                    .and_then(|look| look.track.as_ref())
                    .and_then(|track| track.timeline)
                    .is_some_and(|timeline| timeline.advancing(Instant::now())));
        if ticking != self.progress_timer {
            // This timer only advances cached position/time labels while the
            // player popup is visible. No API calls, artwork reads or polling.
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

    /// Whether this bar shows the music popup now.
    pub(super) fn music_popup_shown(&self) -> bool {
        self.panel == Some(Island::Music) && self.visible && (!self.auto_hide || self.revealed)
    }

    pub fn progress_tick(&mut self, gfx: &Gfx) -> Result<()> {
        let stale = self.seek_gesture.as_ref().is_some_and(|gesture| {
            self.look
                .as_ref()
                .and_then(|look| look.track.as_ref())
                .is_none_or(|track| !track.same_seek_target(&gesture.track))
                || gesture.pending.is_some_and(|(serial, until)| {
                    Instant::now() >= until
                        || self.media.as_ref().is_none_or(|watch| {
                            gesture.settled(
                                self.look.as_ref().and_then(|look| look.track.as_ref()),
                                watch.seek_result(serial),
                                Instant::now(),
                            )
                        })
                })
        });
        if stale {
            self.cancel_progress();
        }
        if let Some(timeline) = self
            .look
            .as_ref()
            .and_then(|look| look.track.as_ref())
            .and_then(|track| track.timeline)
            && let Some(controls) = &mut self.progress_controls
        {
            let preview = self
                .seek_gesture
                .as_ref()
                .and_then(|gesture| {
                    gesture
                        .track
                        .timeline
                        .map(|timeline| timeline.preview(gesture.fraction))
                })
                .unwrap_or(timeline);
            controls.paint(gfx, preview, Instant::now())?;
        }
        self.sync_progress_watch();
        Ok(())
    }

    pub(super) fn seeking(&self) -> bool {
        self.seek_gesture
            .as_ref()
            .is_some_and(|gesture| gesture.pending.is_none())
    }
    pub fn press_progress(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<bool> {
        self.suppress_seek_release = false;
        let Some(span) = self.island_hits.iter().find_map(|hit| match hit.action {
            IslandAction::Seek(span) if hit.at(x, y) => Some(span),
            _ => None,
        }) else {
            return Ok(false);
        };
        let Some(track) = self
            .look
            .as_ref()
            .and_then(|look| look.track.as_ref())
            .filter(|track| track.seekable())
            .cloned()
        else {
            return Ok(false);
        };
        let Some(fraction) = span.fraction(x) else {
            return Ok(false);
        };
        self.release_volume(None)?;
        self.seek_gesture = Some(SeekGesture {
            span,
            track,
            fraction,
            pending: None,
        });
        unsafe {
            SetCapture(self.hwnd);
        }
        self.progress_tick(gfx)?;
        Ok(true)
    }
    pub(super) fn move_progress(&mut self, x: f32) {
        if let Some(gesture) = &mut self.seek_gesture
            && gesture.pending.is_none()
            && let Some(fraction) = gesture.span.fraction(x)
        {
            gesture.fraction = fraction;
        }
    }
    pub fn release_progress(&mut self, x: Option<f32>) -> bool {
        if !self.seeking() {
            return x.is_some() && std::mem::take(&mut self.suppress_seek_release);
        }
        if let Some(x) = x {
            self.move_progress(x);
        }
        let gesture = self.seek_gesture.take();
        self.suppress_seek_release = true;
        // Clear the gesture before ReleaseCapture can notify its owner.
        unsafe {
            if GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
        }
        if x.is_some_and(f32::is_finite)
            && let Some(mut gesture) = gesture
            && self
                .look
                .as_ref()
                .and_then(|look| look.track.as_ref())
                .is_some_and(|track| track.same_seek_target(&gesture.track))
            && let Some(serial) = self
                .media
                .as_ref()
                .and_then(|watch| watch.seek(&gesture.track, gesture.fraction))
        {
            gesture.pending = Some((serial, Instant::now() + Duration::from_secs(5)));
            self.seek_gesture = Some(gesture);
        }
        true
    }
    pub(super) fn cancel_progress(&mut self) {
        self.release_progress(None);
        self.seek_gesture = None;
    }

    pub fn press_volume(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<()> {
        self.suppress_volume_release = false;
        let Some(hit) = self
            .island_hits
            .iter()
            .find(|hit| hit.at(x, y) && matches!(hit.action, IslandAction::Volume(_)))
        else {
            return Ok(());
        };
        let IslandAction::Volume(span) = hit.action else {
            return Ok(());
        };
        self.volume_drag = Some(span);
        // SAFETY: Capture only for a live slider drag, never to activate the bar.
        unsafe {
            SetCapture(self.hwnd);
        }
        self.queue_volume(span, x, y);
        self.paint_volume_preview(gfx)
    }

    pub fn scroll_usage_at(&mut self, gfx: &Gfx, point: POINT, delta: i16) -> Result<bool> {
        if !self.visible || (self.auto_hide && !self.revealed) || delta == 0 {
            return Ok(false);
        }
        let (x, y) = (
            (point.x - self.bounds.left) as f32,
            (point.y - self.bounds.top) as f32,
        );
        if self.scroll_volume_at(gfx, x, y, delta)? {
            return Ok(true);
        }
        if let Some(viewport) = &self.library_viewport {
            let (left, top, right, bottom) = viewport.bounds;
            if x >= left && x < right && y >= top && y < bottom {
                return self.scroll_library(gfx, -f32::from(delta) / 120.0 * 48.0);
            }
        }
        let Some(viewport) = &self.usage_viewport else {
            return Ok(false);
        };
        let (left, top, right, bottom) = viewport.bounds;
        if x < left || x >= right || y < top || y >= bottom {
            return Ok(false);
        }
        self.scroll_usage(-f32::from(delta) / 120.0 * 48.0)
    }

    /// The wheel, or two fingers on a touchpad, over the speaker icon, the
    /// volume capsule or the player's volume changes it without a click.
    fn scroll_volume_at(&mut self, gfx: &Gfx, x: f32, y: f32, delta: i16) -> Result<bool> {
        let bar = (self.bounds.bottom - self.bounds.top) as f32;
        let on_icon = y >= 0.0
            && y < bar
            && self
                .zones
                .iter()
                .any(|(left, right, action)| *action == Action::Sound && x >= *left && x < *right);
        let on_panel = self.panel == Some(Island::Volume)
            && y >= bar
            && x >= self.panel_span.left
            && x < self.panel_span.right;
        let on_player = self.island_hits.iter().any(|hit| {
            matches!(hit.action, IslandAction::Volume(_) | IslandAction::Mute) && hit.at(x, y)
        });
        if !(on_icon || on_panel || on_player) {
            return Ok(false);
        }
        let Some(volume) = self.status.volume else {
            return Ok(false);
        };
        // The capsule shows the level while it changes.
        if on_icon && self.panel != Some(Island::Volume) {
            self.open_volume_panel(gfx)?;
        }
        // Two fingers on a touchpad go the other way round from the wheel.
        let delta = if from_touchpad(&mut self.touchpad_at, Instant::now(), delta) {
            delta.saturating_neg()
        } else {
            delta
        };
        let change = wheel_percent(&mut self.wheel_remainder, delta);
        if change == 0 {
            return Ok(true);
        }
        // Count on from the last step: the system's notice may still be on its way.
        let now = Instant::now();
        let from = self
            .wheel_level
            .filter(|(at, _)| now.saturating_duration_since(*at) < Duration::from_millis(600))
            .map_or(volume.percent, |(_, level)| level);
        let level = (i32::from(from) + change).clamp(0, 100) as u8;
        self.wheel_level = Some((now, level));
        if let Some(audio) = &mut self.audio {
            audio.set_percent(level)?;
        }
        if let Some(controls) = &mut self.volume_controls {
            controls.paint(gfx, level)?;
        }
        Ok(true)
    }

    pub(super) fn scroll_library(&mut self, gfx: &Gfx, delta: f32) -> Result<bool> {
        let Some(viewport) = &self.library_viewport else {
            return Ok(false);
        };
        let next = (self.library_scroll + delta).clamp(0.0, viewport.maximum);
        self.apply_library_scroll(gfx, next)?;
        Ok(true)
    }

    pub(super) fn apply_library_scroll(&mut self, gfx: &Gfx, next: f32) -> Result<()> {
        let Some(viewport) = &self.library_viewport else {
            return Ok(());
        };
        let clamped = next.clamp(0.0, viewport.maximum);
        if (clamped - self.library_scroll).abs() < f32::EPSILON {
            return Ok(());
        }
        self.library_scroll = clamped;
        let needs_rewindow = viewport.needs_rewindow(clamped);
        if needs_rewindow && let Some(look) = self.look.clone() {
            // Seamlessly shift the virtualized row window without replaying open animations.
            self.build(gfx, &look)?;
            self.progress_tick(gfx)?;
            return Ok(());
        }
        self.position_library_body()
    }

    pub(super) fn ensure_library_row_visible(&mut self, index: usize) {
        let Some(viewport) = &self.library_viewport else {
            return;
        };
        let row_top = index as f32 * viewport.row_logical;
        let row_bottom = row_top + viewport.row_logical;
        if row_top < self.library_scroll {
            self.library_scroll = row_top.clamp(0.0, viewport.maximum);
        } else if row_bottom > self.library_scroll + viewport.viewport_logical {
            self.library_scroll =
                (row_bottom - viewport.viewport_logical).clamp(0.0, viewport.maximum);
        }
    }

    pub fn press_library_scroll(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<bool> {
        self.suppress_library_release = false;
        let Some(viewport) = &self.library_viewport else {
            return Ok(false);
        };
        let (left, top, right, bottom) = viewport.track_bounds;
        if x < left || x >= right || y < top || y >= bottom {
            return Ok(false);
        }
        let thumb_top = viewport.window_track_top + viewport.thumb_offset(self.library_scroll);
        let on_thumb = y >= thumb_top && y <= thumb_top + viewport.thumb_height;
        let grab_offset = if on_thumb {
            y - thumb_top
        } else {
            viewport.thumb_height * 0.5
        };
        let jump_scroll = if on_thumb {
            None
        } else {
            Some(pill_scroll_for_y(
                y,
                viewport.window_track_top,
                viewport.track_height,
                viewport.thumb_height,
                grab_offset,
                viewport.maximum,
            ))
        };
        self.release_volume(None)?;
        self.library_drag = Some(LibraryDrag { grab_offset });
        // SAFETY: Capture only for a live scrollbar drag, never to activate the bar.
        unsafe {
            SetCapture(self.hwnd);
        }
        if let Some(target) = jump_scroll {
            self.apply_library_scroll(gfx, target)?;
        }
        self.position_library_body()?;
        Ok(true)
    }

    pub(super) fn drag_library_scroll(&mut self, gfx: &Gfx, y: f32) -> Result<bool> {
        let Some(drag) = self.library_drag else {
            return Ok(false);
        };
        let Some(viewport) = &self.library_viewport else {
            return Ok(false);
        };
        let target = pill_scroll_for_y(
            y,
            viewport.window_track_top,
            viewport.track_height,
            viewport.thumb_height,
            drag.grab_offset,
            viewport.maximum,
        );
        self.apply_library_scroll(gfx, target)?;
        Ok(true)
    }

    pub fn release_library_scroll(&mut self, gfx: &Gfx, y: Option<f32>) -> Result<bool> {
        let Some(drag) = self.library_drag.take() else {
            return Ok(y.is_some() && std::mem::take(&mut self.suppress_library_release));
        };
        self.suppress_library_release = true;
        if let Some(y) = y
            && let Some(viewport) = &self.library_viewport
        {
            let target = pill_scroll_for_y(
                y,
                viewport.window_track_top,
                viewport.track_height,
                viewport.thumb_height,
                drag.grab_offset,
                viewport.maximum,
            );
            let _ = self.apply_library_scroll(gfx, target);
        }
        // SAFETY: Clear state before ReleaseCapture can post WM_CAPTURECHANGED.
        unsafe {
            if GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
        }
        let _ = self.position_library_body();
        Ok(true)
    }

    pub fn press_library_search(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<bool> {
        self.suppress_search_release = false;
        let Some(hit) = self.library_search_hit else {
            return Ok(false);
        };
        let (left, top, right, bottom) = hit.bounds;
        if x < left || x >= right || y < top || y >= bottom {
            return Ok(false);
        }
        self.release_volume(None)?;
        self.release_library_scroll(gfx, None)?;
        self.library_search_focused = true;
        if self.mirror.is_none() {
            self.focus_music();
        }
        let now = Instant::now();
        let double_click = self.last_search_click.is_some_and(|(at, prev_x)| {
            now.saturating_duration_since(at) <= Duration::from_millis(450)
                && (x - prev_x).abs() <= 6.0
        });
        if double_click && !self.library_search.is_empty() {
            self.library_search.select_all();
            self.last_search_click = None;
            self.suppress_search_release = true;
            self.refresh(gfx)?;
            return Ok(true);
        }
        self.last_search_click = Some((now, x));
        let query = self.library_search.text();
        let local_x = (x - hit.text_left + hit.scroll_x).max(0.0);
        let pos = gfx
            .hit_test_text_utf16(&query, hit.scale, 11.5, local_x)
            .unwrap_or(0);
        // SAFETY: Read-only shift key state check for Shift+Click selection.
        let shift = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x10) } < 0;
        self.library_search.set_caret_utf16(pos, shift);
        self.library_search_drag = true;
        // SAFETY: Capture only for live text-selection dragging.
        unsafe {
            SetCapture(self.hwnd);
        }
        self.refresh(gfx)?;
        Ok(true)
    }

    pub(super) fn drag_library_search(&mut self, gfx: &Gfx, x: f32) -> Result<bool> {
        if !self.library_search_drag {
            return Ok(false);
        }
        let Some(hit) = self.library_search_hit else {
            return Ok(false);
        };
        let query = self.library_search.text();
        let local_x = (x - hit.text_left + hit.scroll_x).max(0.0);
        let pos = gfx
            .hit_test_text_utf16(&query, hit.scale, 11.5, local_x)
            .unwrap_or(0);
        let before = self.library_search.clone();
        self.library_search.set_caret_utf16(pos, true);
        if self.library_search != before {
            self.refresh(gfx)?;
        }
        Ok(true)
    }

    pub fn release_library_search(&mut self, gfx: &Gfx, x: Option<f32>) -> Result<bool> {
        if !self.library_search_drag {
            return Ok(x.is_some() && std::mem::take(&mut self.suppress_search_release));
        }
        if let Some(x) = x {
            let _ = self.drag_library_search(gfx, x);
        }
        self.library_search_drag = false;
        self.suppress_search_release = true;
        // SAFETY: Clear state before ReleaseCapture can post WM_CAPTURECHANGED.
        unsafe {
            if GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
        }
        Ok(true)
    }

    pub(super) fn position_library_body(&mut self) -> Result<()> {
        let Some(viewport) = &self.library_viewport else {
            return Ok(());
        };
        let offset = (self.library_scroll * viewport.scale).round();
        viewport
            .content
            .SetOffset(Vector3::new(0.0, -offset, 0.0))?;
        let thumb_y = viewport.track_top + viewport.thumb_offset(self.library_scroll);
        viewport
            .thumb
            .SetOffset(Vector3::new(viewport.thumb_x, thumb_y, 0.0))?;
        viewport.thumb.SetOpacity(if self.library_drag.is_some() {
            1.0
        } else {
            0.78
        })?;
        Ok(())
    }

    pub(super) fn scroll_usage(&mut self, delta: f32) -> Result<bool> {
        let Some(viewport) = &self.usage_viewport else {
            return Ok(false);
        };
        let next = (self.usage_scroll + delta).clamp(0.0, viewport.maximum);
        if next != self.usage_scroll {
            self.usage_scroll = next;
            self.position_usage_body()?;
        }
        Ok(true)
    }

    pub(super) fn position_usage_body(&mut self) -> Result<()> {
        let Some(viewport) = &self.usage_viewport else {
            return Ok(());
        };
        let offset = (self.usage_scroll * viewport.scale).round();
        viewport
            .content
            .SetOffset(Vector3::new(0.0, -offset, 0.0))?;
        viewport
            .up
            .SetOpacity(if self.usage_scroll > 0.0 { 0.8 } else { 0.22 })?;
        viewport
            .down
            .SetOpacity(if self.usage_scroll < viewport.maximum {
                0.8
            } else {
                0.22
            })?;
        Ok(())
    }

    pub(super) fn paint_volume_preview(&mut self, gfx: &Gfx) -> Result<()> {
        if let Some(percent) = self.volume_target
            && let Some(controls) = &mut self.volume_controls
        {
            controls.paint(gfx, percent)?;
        }
        Ok(())
    }

    pub(super) fn queue_volume(&mut self, span: VolumeTrack, x: f32, y: f32) {
        let percent = volume_percent(span, x, y);
        self.volume_target = Some(percent);
        if let Some(controls) = &mut self.volume_controls {
            // Optimistic GPU-only feedback is independent of endpoint latency.
            // Audio writes still proceed if device loss interrupts this paint;
            // the existing graphics heartbeat owns recovery.
            let _ = controls.move_to(percent);
        }
        if self.pending_volume == Some(percent)
            || (self.pending_volume.is_none()
                && self
                    .status
                    .volume
                    .is_some_and(|v| v.percent == percent && !v.muted))
        {
            return;
        }
        let arm = self.pending_volume.is_none();
        self.pending_volume = Some(percent);
        if arm {
            // At most 30 endpoint writes/second during dragging; no idle timer.
            unsafe {
                SetTimer(Some(self.hwnd), VOLUME_TIMER, 33, None);
            }
        }
    }

    pub fn flush_volume(&mut self) -> Result<()> {
        // SAFETY: Our own short-lived drag timer.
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

    pub fn release_volume(&mut self, point: Option<(f32, f32)>) -> Result<bool> {
        let Some(span) = self.volume_drag.take() else {
            return Ok(point.is_some() && std::mem::take(&mut self.suppress_volume_release));
        };
        self.suppress_volume_release = true;
        if let Some((x, y)) = point {
            self.queue_volume(span, x, y);
        }
        // Clear state first: ReleaseCapture posts a capture-lost notification.
        unsafe {
            if GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
        }
        if let Err(error) = self.flush_volume() {
            muelle_shell::log::line(&format!("ajustar volumen: {error:#}"));
        }
        self.volume_target = None;
        Ok(true)
    }
}

pub(super) fn primary_button_pressed() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};
    unsafe {
        let primary = if GetSystemMetrics(SM_SWAPBUTTON) == 0 {
            0x01
        } else {
            0x02
        };
        windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(primary) < 0
    }
}

/// Whole percents for a wheel movement, two per notch. Touchpads send small
/// fractions of a notch, which add up in `remainder`.
fn wheel_percent(remainder: &mut f32, delta: i16) -> i32 {
    if *remainder * f32::from(delta) < 0.0 {
        *remainder = 0.0;
    }
    *remainder += f32::from(delta) * 2.0 / 120.0;
    let whole = remainder.trunc();
    *remainder -= whole;
    whole as i32
}

/// Windows reports both as a wheel. A mouse moves in whole notches and a
/// precision touchpad in any amount; the whole ones inside a swipe are still
/// the touchpad's.
fn from_touchpad(seen: &mut Option<Instant>, now: Instant, delta: i16) -> bool {
    let touchpad = delta % 120 != 0
        || seen.is_some_and(|at| now.saturating_duration_since(at) < Duration::from_millis(300));
    if touchpad {
        *seen = Some(now);
    }
    touchpad
}

pub(super) fn volume_percent(span: VolumeTrack, x: f32, y: f32) -> u8 {
    let at = if span.horizontal { x } else { y };
    let length = span.end - span.start;
    if length == 0.0 || !at.is_finite() {
        return 0;
    }
    (((at - span.start) / length).clamp(0.0, 1.0) * 100.0).round() as u8
}

/// The volume capsule centred under the speaker icon at `center`, kept on
/// screen.
pub(super) fn volume_span_under(center: f32, width: f32, scale: f32) -> Span {
    let px = |value: f32| (value * scale).round();
    let capsule = px(44.0);
    let margin = px(8.0);
    let left = (center - capsule / 2.0)
        .round()
        .clamp(margin, (width - margin - capsule).max(margin));
    Span {
        left,
        right: left + capsule,
    }
}

/// Prefer the player's right edge, then its left. On narrow displays reserve
/// space for the capsule instead of covering the progress or playback buttons.
pub(super) fn volume_popover_layout(panel: Span, width: f32, scale: f32) -> (Span, Span) {
    let px = |value: f32| (value * scale).round();
    let margin = px(12.0).min(width / 10.0);
    let available = (width - margin * 2.0).max(0.0);
    let capsule = px(44.0).min(available / 3.0);
    let gap = px(8.0).min(available / 10.0);
    let player_width = panel.width().min((available - capsule - gap).max(0.0));
    let mut left = panel
        .left
        .clamp(margin, (width - margin - player_width).max(margin));
    let volume_left = if left + player_width + gap + capsule <= width - margin {
        left + player_width + gap
    } else if left - gap - capsule >= margin {
        left - gap - capsule
    } else {
        left = (width - margin - player_width - gap - capsule).max(margin);
        left + player_width + gap
    };
    (
        Span {
            left,
            right: left + player_width,
        },
        Span {
            left: volume_left,
            right: volume_left + capsule,
        },
    )
}

pub(super) fn media_time(seconds: u64) -> String {
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

pub(super) fn same_volume_indicator(old: Option<Volume>, new: Option<Volume>) -> bool {
    old.map(|v| (v.level, v.muted)) == new.map(|v| (v.level, v.muted))
}

impl LibraryViewport {
    pub(super) fn thumb_offset(&self, scroll: f32) -> f32 {
        pill_thumb_offset(scroll, self.maximum, self.track_height, self.thumb_height)
    }

    pub(super) fn needs_rewindow(&self, scroll: f32) -> bool {
        if self.total_rows == 0 || self.row_logical <= 0.0 {
            return false;
        }
        let first_vis = (scroll / self.row_logical).floor().max(0.0) as usize;
        let last_vis = ((scroll + self.viewport_logical) / self.row_logical)
            .ceil()
            .max(1.0) as usize;
        let near_top = self.window_start > 0 && first_vis <= self.window_start + 1;
        let near_bottom = self.window_end < self.total_rows && last_vis + 1 >= self.window_end;
        near_top || near_bottom
    }
}

/// Computes the sliding virtualized row range `[start, end)` around the current
/// scroll position with `overscan` buffer rows above and below the viewport.
pub(super) fn virtual_window(
    scroll_logical: f32,
    viewport_logical: f32,
    row_logical: f32,
    total_rows: usize,
    overscan: usize,
) -> (usize, usize) {
    if total_rows == 0 || row_logical <= 0.0 {
        return (0, 0);
    }
    let first_visible = (scroll_logical / row_logical).floor().max(0.0) as usize;
    let visible_count = (viewport_logical / row_logical).ceil().max(1.0) as usize;
    let start = first_visible.saturating_sub(overscan).min(total_rows);
    let end = first_visible
        .saturating_add(visible_count)
        .saturating_add(overscan)
        .min(total_rows);
    (start, end)
}

pub(super) fn pill_thumb_offset(
    scroll: f32,
    maximum: f32,
    track_height: f32,
    thumb_height: f32,
) -> f32 {
    if maximum <= 0.0 || !scroll.is_finite() {
        return 0.0;
    }
    let travel = (track_height - thumb_height).max(0.0);
    ((scroll / maximum).clamp(0.0, 1.0) * travel).round()
}

pub(super) fn pill_scroll_for_y(
    y: f32,
    window_track_top: f32,
    track_height: f32,
    thumb_height: f32,
    grab_offset: f32,
    maximum: f32,
) -> f32 {
    let travel = (track_height - thumb_height).max(0.0);
    if travel <= 0.0 || maximum <= 0.0 || !y.is_finite() {
        return 0.0;
    }
    let ratio = ((y - window_track_top - grab_offset) / travel).clamp(0.0, 1.0);
    ratio * maximum
}

#[cfg(test)]
mod library_scroll_tests {
    use super::*;

    #[test]
    fn a_swipe_is_told_apart_from_the_wheel() {
        let start = Instant::now();
        let later = |millis| start + Duration::from_millis(millis);
        let mut seen = None;
        assert!(!from_touchpad(&mut seen, start, 120));
        assert!(from_touchpad(&mut seen, later(10), -34));
        assert!(from_touchpad(&mut seen, later(20), -120));
        assert!(!from_touchpad(&mut seen, later(900), -120));
    }

    #[test]
    fn wheel_notches_and_touchpad_fractions_add_up_to_percents() {
        let mut rest = 0.0;
        assert_eq!(wheel_percent(&mut rest, 120), 2);
        assert_eq!(wheel_percent(&mut rest, -120), -2);
        let steps: i32 = (0..12).map(|_| wheel_percent(&mut rest, 10)).sum();
        assert!((1..=2).contains(&steps), "{steps}");
        assert_eq!(wheel_percent(&mut rest, -120), -2);
    }

    #[test]
    fn virtual_window_bounds_large_libraries_to_small_slice() {
        assert_eq!(virtual_window(0.0, 200.0, 42.0, 5_000, 6), (0, 11));
        assert_eq!(virtual_window(4200.0, 200.0, 42.0, 5_000, 6), (94, 111));
        assert_eq!(
            virtual_window(210_000.0, 200.0, 42.0, 5_000, 6),
            (4994, 5000)
        );
        assert_eq!(virtual_window(0.0, 200.0, 42.0, 3, 6), (0, 3));
    }

    #[test]
    fn pill_thumb_offset_and_drag_round_trip() {
        let track = 180.0;
        let thumb = 36.0;
        let max = 1200.0;
        assert_eq!(pill_thumb_offset(0.0, max, track, thumb), 0.0);
        assert_eq!(pill_thumb_offset(max, max, track, thumb), track - thumb);
        let mid_off = pill_thumb_offset(600.0, max, track, thumb);
        assert_eq!(mid_off, 72.0);
        let recovered = pill_scroll_for_y(100.0 + mid_off + 18.0, 100.0, track, thumb, 18.0, max);
        assert!((recovered - 600.0).abs() < 1.0);
    }
}
