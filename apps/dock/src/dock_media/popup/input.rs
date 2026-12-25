//! The popup's pointer, wheel and keyboard: transport, seeking, volume and the
//! music library.

use super::*;

impl MediaPopup {
    /// Processes a popup window event. Returns `Ok(true)` if the popup should
    /// be closed by `App`.
    pub fn handle_event(&mut self, gfx: &Gfx, event: PopupEvent) -> Result<bool> {
        match event {
            PopupEvent::Close => return Ok(true),
            PopupEvent::FocusLost => {
                if self.keyboard.as_ref().is_some_and(|kb| !kb.owns_focus()) {
                    return Ok(true);
                }
            }
            PopupEvent::AudioChanged => {
                let next = self.audio.as_mut().and_then(AudioWatch::volume);
                let availability_changed = self.volume.is_some() != next.is_some()
                    || self.volume.map(|v| (v.level, v.muted)) != next.map(|v| (v.level, v.muted));
                self.volume = next;
                if availability_changed {
                    self.rebuild(gfx)?;
                } else if let Some(vol) = next
                    && let Some(controls) = &mut self.volume_controls
                {
                    controls.paint(gfx, self.volume_target.unwrap_or(vol.percent))?;
                }
            }
            PopupEvent::VolumeFlush => {
                self.flush_volume()?;
            }
            PopupEvent::ProgressTick => {
                self.progress_tick(gfx)?;
            }
            PopupEvent::CaptureLost => {
                self.release_progress(None);
                self.release_library_search(gfx, None)?;
                self.release_library_scroll(gfx, None)?;
                self.release_volume(None)?;
            }
            PopupEvent::Press(x, y) => {
                if !self.press_progress(gfx, x, y)?
                    && !self.press_library_search(gfx, x, y)?
                    && !self.press_library_scroll(gfx, x, y)?
                {
                    self.press_volume(gfx, x, y)?;
                }
            }
            PopupEvent::Move(x, y) => {
                if self.seeking() {
                    self.move_progress(x);
                    self.progress_tick(gfx)?;
                } else if self.library_search_drag {
                    self.drag_library_search(gfx, x)?;
                } else if self.library_drag.is_some() {
                    self.drag_library_scroll(gfx, y)?;
                } else if let Some(span) = self.volume_drag {
                    self.queue_volume(span, x, y);
                    self.paint_volume_preview(gfx)?;
                }
            }
            PopupEvent::Release(x, y) => {
                let seek = self.release_progress(Some(x));
                let search = self.release_library_search(gfx, Some(x))?;
                let library = self.release_library_scroll(gfx, Some(y))?;
                let volume = self.release_volume(Some((x, y)))?;
                if seek {
                    self.progress_tick(gfx)?;
                }
                if !seek && !search && !library && !volume {
                    return self.click(gfx, x, y);
                }
            }
            PopupEvent::Wheel(point, delta) => {
                self.scroll_at(gfx, point, delta)?;
            }
            PopupEvent::Key(key, repeated) => {
                return self.handle_key(gfx, key, repeated);
            }
            PopupEvent::Char(unit) => {
                self.handle_char(gfx, unit)?;
            }
        }
        Ok(false)
    }

    fn click(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<bool> {
        if let Some(action) = self
            .island_hits
            .iter()
            .find(|hit| hit.at(x, y))
            .map(|hit| hit.action)
        {
            match action {
                IslandAction::Toggle(Island::Music) => return Ok(true),
                IslandAction::Media(control) => {
                    self.library_search_focused = false;
                    if matches!(control, MediaControl::Previous | MediaControl::Next) {
                        self.cancel_progress();
                    }
                    self.media.send(&self.track, control);
                    self.progress_tick(gfx)?;
                    return Ok(false);
                }
                IslandAction::Player(id) => {
                    self.cancel_progress();
                    self.library_search_focused = false;
                    self.media.select(id);
                    return Ok(false);
                }
                IslandAction::Mute => {
                    if let Some(audio) = &mut self.audio {
                        audio.toggle_mute()?;
                        self.volume = audio.volume();
                    }
                    self.rebuild(gfx)?;
                    return Ok(false);
                }
                IslandAction::ToggleLibrary => {
                    self.library_open = !self.library_open;
                    self.library_search_focused = false;
                    self.library_selected = None;
                    self.library_scroll = 0.0;
                    if self.library_open {
                        self.media.ensure_library();
                    }
                    self.rebuild(gfx)?;
                    return Ok(false);
                }
                IslandAction::FocusSearch => {
                    self.library_search_focused = true;
                    self.rebuild(gfx)?;
                    return Ok(false);
                }
                IslandAction::ClearSearch => {
                    self.library_search.clear();
                    self.library_selected = None;
                    self.library_scroll = 0.0;
                    self.library_search_focused = true;
                    self.rebuild(gfx)?;
                    return Ok(false);
                }
                IslandAction::RefreshLibrary => {
                    self.media.refresh_library();
                    return Ok(false);
                }
                _ => return Ok(false),
            }
        }
        if let Some(list) = &self.library_list_hit {
            let (left, top, right, bottom) = list.bounds;
            if x >= left && x < right && y >= top && y < bottom {
                let index = ((y - top + self.library_scroll * self.context.scale) / list.row_stride)
                    as usize;
                if let Some(&id) = list.song_ids.get(index) {
                    self.cancel_progress();
                    self.library_search_focused = false;
                    self.media.play_local(id);
                }
            }
        }
        Ok(false)
    }

    fn scroll_at(&mut self, gfx: &Gfx, point: POINT, delta: i16) -> Result<()> {
        if delta == 0 {
            return Ok(());
        }
        let x = (point.x - self.bounds.left) as f32;
        let y = (point.y - self.bounds.top) as f32;

        // Mouse wheel over the volume slider/capsule adjusts volume.
        let on_volume = self.island_hits.iter().any(|hit| {
            matches!(hit.action, IslandAction::Volume(_) | IslandAction::Mute) && hit.at(x, y)
        });
        if on_volume && let Some(volume) = self.volume {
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
                if let Some(controls) = &mut self.volume_controls {
                    controls.paint(gfx, level)?;
                }
            }
            return Ok(());
        }

        // Scroll inside the local music library list.
        if let Some(viewport) = &self.library_viewport {
            let (left, top, right, bottom) = viewport.bounds;
            if x >= left && x < right && y >= top && y < bottom {
                let next = (self.library_scroll - f32::from(delta) / 120.0 * 48.0)
                    .clamp(0.0, viewport.maximum);
                self.apply_library_scroll(gfx, next)?;
            }
        }
        Ok(())
    }

    fn handle_key(&mut self, gfx: &Gfx, key: u16, repeated: bool) -> Result<bool> {
        if key == 0x1b {
            if self.library_open && !self.library_search.is_empty() {
                self.library_search.clear();
                self.library_scroll = 0.0;
                self.library_selected = None;
                self.rebuild(gfx)?;
                return Ok(false);
            }
            if self.library_open {
                self.library_open = false;
                self.library_search_focused = false;
                self.library_selected = None;
                self.library_scroll = 0.0;
                self.rebuild(gfx)?;
                return Ok(false);
            }
            return Ok(true);
        }
        if self.library_open {
            if key == 0x26 || key == 0x28 {
                let query = self.library_search.text();
                let count = media::filter_songs(&self.library.songs, &query).len();
                if count > 0 {
                    let next = match (key, self.library_selected) {
                        (0x28, None) => 0,
                        (0x28, Some(i)) => (i + 1).min(count - 1),
                        (0x26, None) => count - 1,
                        (0x26, Some(i)) => i.saturating_sub(1),
                        _ => 0,
                    };
                    self.library_selected = Some(next);
                    self.ensure_library_row_visible(next);
                    self.rebuild(gfx)?;
                }
                return Ok(false);
            }
            if key == 0x0d {
                let query = self.library_search.text();
                let filtered = media::filter_songs(&self.library.songs, &query);
                let index = self
                    .library_selected
                    .filter(|&idx| idx < filtered.len())
                    .unwrap_or(0);
                if let Some(song) = filtered.get(index) {
                    self.media.play_local(song.id);
                }
                return Ok(false);
            }
            if key == 0x20 && self.library_search_focused {
                return Ok(false);
            }
            match edit_key(&mut self.library_search, VIRTUAL_KEY(key), self.hwnd) {
                Edit::Changed => {
                    self.library_scroll = 0.0;
                    self.library_selected = None;
                    self.library_search_focused = true;
                    self.rebuild(gfx)?;
                    return Ok(false);
                }
                Edit::Moved => {
                    self.library_search_focused = true;
                    self.rebuild(gfx)?;
                    return Ok(false);
                }
                Edit::Ignored => {}
            }
        }
        let modified = [0x10, 0x11, 0x12, 0x5b, 0x5c]
            .iter()
            .any(|vk| unsafe { GetKeyState(*vk) } < 0);
        if key == 0x20 && !repeated && !modified && self.track.toggle {
            self.media.send(&self.track, MediaControl::PlayPause);
        }
        Ok(false)
    }

    fn handle_char(&mut self, gfx: &Gfx, unit: u16) -> Result<()> {
        if !self.library_open {
            return Ok(());
        }
        let Some(text) = self.library_typing.unit(unit) else {
            return Ok(());
        };
        if text == " " && !self.library_search_focused {
            return Ok(());
        }
        if self.library_search.text().chars().count() < 64
            || self.library_search.selected_text().is_some()
        {
            self.library_search_focused = true;
            self.library_search.insert(&text);
            self.library_scroll = 0.0;
            self.library_selected = None;
            self.rebuild(gfx)?;
        }
        Ok(())
    }

    fn seeking(&self) -> bool {
        self.seek_gesture
            .as_ref()
            .is_some_and(|gesture| gesture.pending.is_none())
    }

    fn press_progress(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<bool> {
        self.suppress_seek_release = false;
        let Some(span) = self.island_hits.iter().find_map(|hit| match hit.action {
            IslandAction::Seek(span) if hit.at(x, y) => Some(span),
            _ => None,
        }) else {
            return Ok(false);
        };
        if !self.track.seekable() {
            return Ok(false);
        }
        let Some(fraction) = span.fraction(x) else {
            return Ok(false);
        };
        self.release_volume(None)?;
        self.seek_gesture = Some(SeekGesture {
            span,
            track: self.track.clone(),
            fraction,
            pending: None,
        });
        unsafe {
            SetCapture(self.hwnd);
        }
        self.progress_tick(gfx)?;
        Ok(true)
    }

    fn move_progress(&mut self, x: f32) {
        if let Some(gesture) = &mut self.seek_gesture
            && gesture.pending.is_none()
            && let Some(fraction) = gesture.span.fraction(x)
        {
            gesture.fraction = fraction;
        }
    }

    fn release_progress(&mut self, x: Option<f32>) -> bool {
        if !self.seeking() {
            return x.is_some() && std::mem::take(&mut self.suppress_seek_release);
        }
        if let Some(x) = x {
            self.move_progress(x);
        }
        let gesture = self.seek_gesture.take();
        self.suppress_seek_release = true;
        unsafe {
            if GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
        }
        if x.is_some_and(f32::is_finite)
            && let Some(mut gesture) = gesture
            && self.track.same_seek_target(&gesture.track)
            && let Some(serial) = self.media.seek(&gesture.track, gesture.fraction)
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

    fn press_volume(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<()> {
        self.suppress_volume_release = false;
        let Some(IslandAction::Volume(span)) = self
            .island_hits
            .iter()
            .find(|hit| hit.at(x, y) && matches!(hit.action, IslandAction::Volume(_)))
            .map(|hit| hit.action)
        else {
            return Ok(());
        };
        self.volume_drag = Some(span);
        unsafe {
            SetCapture(self.hwnd);
        }
        self.queue_volume(span, x, y);
        self.paint_volume_preview(gfx)
    }

    fn paint_volume_preview(&mut self, gfx: &Gfx) -> Result<()> {
        if let Some(percent) = self.volume_target
            && let Some(controls) = &mut self.volume_controls
        {
            controls.paint(gfx, percent)?;
        }
        Ok(())
    }

    fn queue_volume(&mut self, span: VolumeTrack, x: f32, y: f32) {
        let percent = volume_percent(span, x, y);
        self.volume_target = Some(percent);
        if let Some(controls) = &mut self.volume_controls {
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

    fn release_volume(&mut self, point: Option<(f32, f32)>) -> Result<bool> {
        let Some(span) = self.volume_drag.take() else {
            return Ok(point.is_some() && std::mem::take(&mut self.suppress_volume_release));
        };
        self.suppress_volume_release = true;
        if let Some((x, y)) = point {
            self.queue_volume(span, x, y);
        }
        unsafe {
            if GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
        }
        if let Err(error) = self.flush_volume() {
            muelle_shell::log::line(&format!("ajustar volumen (dock): {error:#}"));
        }
        self.volume_target = None;
        Ok(true)
    }

    fn press_library_scroll(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<bool> {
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
        unsafe {
            SetCapture(self.hwnd);
        }
        if let Some(target) = jump_scroll {
            self.apply_library_scroll(gfx, target)?;
        }
        self.position_library_body()?;
        Ok(true)
    }

    fn drag_library_scroll(&mut self, gfx: &Gfx, y: f32) -> Result<bool> {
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

    fn release_library_scroll(&mut self, gfx: &Gfx, y: Option<f32>) -> Result<bool> {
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
        unsafe {
            if GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
        }
        let _ = self.position_library_body();
        Ok(true)
    }

    fn apply_library_scroll(&mut self, gfx: &Gfx, next: f32) -> Result<()> {
        let Some(viewport) = &self.library_viewport else {
            return Ok(());
        };
        let clamped = next.clamp(0.0, viewport.maximum);
        if (clamped - self.library_scroll).abs() < f32::EPSILON {
            return Ok(());
        }
        self.library_scroll = clamped;
        if viewport.needs_rewindow(clamped) {
            self.rebuild(gfx)?;
            self.progress_tick(gfx)?;
            return Ok(());
        }
        self.position_library_body()
    }

    fn ensure_library_row_visible(&mut self, index: usize) {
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

    fn position_library_body(&mut self) -> Result<()> {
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

    fn press_library_search(&mut self, gfx: &Gfx, x: f32, y: f32) -> Result<bool> {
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
        let now = Instant::now();
        let double_click = self.last_search_click.is_some_and(|(at, prev_x)| {
            now.saturating_duration_since(at) <= Duration::from_millis(450)
                && (x - prev_x).abs() <= 6.0
        });
        if double_click && !self.library_search.is_empty() {
            self.library_search.select_all();
            self.last_search_click = None;
            self.suppress_search_release = true;
            self.rebuild(gfx)?;
            return Ok(true);
        }
        self.last_search_click = Some((now, x));
        let query = self.library_search.text();
        let local_x = (x - hit.text_left + hit.scroll_x).max(0.0);
        let pos = gfx
            .hit_test_text_utf16(&query, hit.scale, 11.5, local_x)
            .unwrap_or(0);
        let shift = unsafe { GetKeyState(0x10) } < 0;
        self.library_search.set_caret_utf16(pos, shift);
        self.library_search_drag = true;
        unsafe {
            SetCapture(self.hwnd);
        }
        self.rebuild(gfx)?;
        Ok(true)
    }

    fn drag_library_search(&mut self, gfx: &Gfx, x: f32) -> Result<bool> {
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
            self.rebuild(gfx)?;
        }
        Ok(true)
    }

    fn release_library_search(&mut self, gfx: &Gfx, x: Option<f32>) -> Result<bool> {
        if !self.library_search_drag {
            return Ok(x.is_some() && std::mem::take(&mut self.suppress_search_release));
        }
        if let Some(x) = x {
            let _ = self.drag_library_search(gfx, x);
        }
        self.library_search_drag = false;
        self.suppress_search_release = true;
        unsafe {
            if GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
        }
        Ok(true)
    }
}
