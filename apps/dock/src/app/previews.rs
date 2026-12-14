//! Window preview dwell, presentation and stable ordering tests.

use anyhow::Result;
use muelle_config::WindowPreviews;
use muelle_core::magnify::magnify;
use windows::Win32::{
    Foundation::POINT,
    UI::WindowsAndMessaging::{GetCursorPos, KillTimer, SetTimer},
};

use crate::{
    multi_window_view::{self, MultiWindowView},
    scene::Theme,
};

use super::{App, HIDE_DELAY_MS, HIDE_TIMER, PREVIEW_DWELL_MS, PREVIEW_TIMER, Role, window_of};

impl App {
    pub(super) fn preview_target(&self) -> Option<(&str, usize)> {
        if !self.hovering
            || self.menu_open
            || self.weather.popup.is_some()
            || self.press.is_some()
            || self.drag.is_some()
            || self.drag_over
            || self.fullscreen
            || self.switching
            || self.group_view.is_some()
            || self.folder_stack.is_some()
        {
            return None;
        }
        let index = self.hovered?;
        let entry = self.entries.get(index)?;
        let id = entry.id.as_deref()?;
        let has_windows = match entry.role {
            Role::App if entry.running => self
                .windows
                .iter()
                .filter(|window| window.app_id == id)
                .nth(0)
                .is_some(),
            Role::Window => {
                window_of(id).is_some_and(|hwnd| self.windows.iter().any(|w| w.hwnd == hwnd))
            }
            _ => false,
        };
        has_windows.then_some((id, index))
    }

    /// What opens its previews after the pointer rests on it: the preview
    /// target, as far as the settings let hovering open one (issue #156).
    fn hover_target(&self) -> Option<(&str, usize)> {
        let (id, index) = self.preview_target()?;
        let shown = match self.config.window_previews {
            WindowPreviews::Always => true,
            // A minimized window's own tile has just the one.
            WindowPreviews::Multiple => self
                .windows
                .iter()
                .filter(|w| w.app_id == id)
                .nth(1)
                .is_some(),
            WindowPreviews::Never => false,
        };
        shown.then_some((id, index))
    }

    pub(super) fn aim_preview(&mut self) {
        let target = self.hover_target().map(|(id, _)| id);
        if self
            .preview
            .as_ref()
            .is_some_and(|picker| target.is_none_or(|id| id == picker.app_id))
        {
            self.cancel_preview_dwell();
            return;
        }
        if target == self.preview_candidate.as_deref() {
            return;
        }
        let candidate = target.map(str::to_owned);
        // Crossing a neighbor on the way to a card must not destroy the
        // current picker. A replacement has the same dwell as first opening.
        self.cancel_preview_dwell();
        if candidate.is_some() {
            // SAFETY: The timer belongs to our UI window.
            unsafe { SetTimer(Some(self.input), PREVIEW_TIMER, PREVIEW_DWELL_MS, None) };
            self.preview_candidate = candidate;
        }
    }

    pub(super) fn cancel_preview_dwell(&mut self) {
        if self.preview_candidate.take().is_some() {
            // SAFETY: The one-shot dwell belongs to our UI window.
            unsafe {
                let _ = KillTimer(Some(self.input), PREVIEW_TIMER);
            }
        }
    }

    pub(super) fn close_preview(&mut self) {
        if self.preview_candidate.take().is_none() && self.preview.is_none() {
            return;
        }
        // SAFETY: The timer belongs to our UI window.
        unsafe {
            let _ = KillTimer(Some(self.input), PREVIEW_TIMER);
        }
        if self.preview.take().is_some() && self.config.hides_automatically() && !self.hovering {
            unsafe { SetTimer(Some(self.input), HIDE_TIMER, HIDE_DELAY_MS, None) };
        }
    }

    pub(super) fn preview_tick(&mut self) -> Result<()> {
        let mut point = POINT::default();
        // SAFETY: Read-only pointer and window queries on the UI thread.
        if unsafe { GetCursorPos(&mut point) }.is_err() {
            self.close_preview();
            return Ok(());
        }
        // SAFETY: End the one-shot dwell before creating the preview.
        unsafe {
            let _ = KillTimer(Some(self.input), PREVIEW_TIMER);
        }
        let Some(candidate) = self.preview_candidate.take() else {
            return Ok(());
        };
        let Some((id, index)) = self.hover_target() else {
            return Ok(());
        };
        if id != candidate
            || unsafe { windows::Win32::UI::WindowsAndMessaging::WindowFromPoint(point) }
                != self.input
        {
            return Ok(());
        }
        self.show_preview(candidate, index)
    }

    /// As on the Windows taskbar, a click on an app with several windows
    /// shows them to pick from, instead of bringing them all to the front.
    /// Whether the picker is now open for `id`: false where it cannot open
    /// here (another icon under the pointer, a menu open, an unfolded group,
    /// a dock on another display), and the click then does what it did.
    pub(super) fn show_windows_on_click(&mut self, id: &str) -> bool {
        if self.preview.as_ref().is_some_and(|view| view.app_id == id) {
            return true;
        }
        let Some(index) = self
            .preview_target()
            .and_then(|(target, index)| (target == id).then_some(index))
        else {
            return false;
        };
        self.cancel_preview_dwell();
        if let Err(error) = self.show_preview(id.to_owned(), index) {
            muelle_shell::log::line(&format!("selector de ventanas al hacer clic: {error:#}"));
        }
        self.preview.is_some()
    }

    /// Whether a press on the hovered icon leaves its open picker up: the
    /// click that follows only keeps it, so it must not close and open again.
    /// Not when clicks bring the latest window forward instead: the press
    /// then closes a hover picker before the window comes to the front.
    pub(super) fn press_keeps_preview(&self) -> bool {
        let Some(view) = &self.preview else {
            return false;
        };
        if !self.config.click_shows_windows {
            return false;
        }
        self.hovered
            .and_then(|index| self.entries.get(index))
            .is_some_and(|entry| {
                entry.role == Role::App
                    && entry.id.as_deref() == Some(view.app_id.as_str())
                    && self.windows_of(&view.app_id).len() > 1
            })
    }

    fn show_preview(&mut self, candidate: String, index: usize) -> Result<()> {
        let Some(stage) = &self.stage else {
            return Ok(());
        };
        let state = magnify(
            &stage.layout,
            self.cursor,
            self.amount.value,
            &stage.magnifier,
        );
        let rect = &state.rects[index];
        let anchor = stage.screen_rect(*rect);
        let windows = self.preview_windows(&candidate);
        if windows.is_empty() {
            return Ok(());
        }
        self.preview = Some(MultiWindowView::show(
            &self.gfx,
            candidate,
            windows,
            &multi_window_view::Anchor {
                icon: anchor,
                screen: stage.key.screen,
                edge: stage.frame.edge,
            },
            stage.scale,
            Theme::new(stage.key.look),
        )?);
        // The view owns its animation and dismissal timer while it is open.
        self.render()?;
        Ok(())
    }

    fn preview_windows(&self, id: &str) -> Vec<isize> {
        if let Some(hwnd) = window_of(id) {
            self.windows
                .iter()
                .find(|w| w.hwnd == hwnd && self.window_on_display(hwnd, self.app_display()))
                .map(|w| w.hwnd)
                .into_iter()
                .collect()
        } else {
            let mut windows = self.preview_order.windows_of(&self.windows, id);
            let screen = self.app_display();
            windows.retain(|&hwnd| self.window_on_display(hwnd, screen));
            windows
        }
    }

    pub(super) fn sync_preview(&mut self) -> Result<()> {
        let Some(view) = &self.preview else {
            return Ok(());
        };
        let windows = self.preview_windows(&view.app_id);
        if windows.is_empty() {
            self.close_preview();
        } else if !view.matches(&windows)
            && let Some(view) = &mut self.preview
        {
            view.sync_windows(&self.gfx, windows)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod preview_order_tests {
    use super::super::PreviewOrder;
    use muelle_shell::tracker::TrackedWindow;

    fn window(hwnd: isize, app: &str, minimized: bool) -> TrackedWindow {
        TrackedWindow {
            hwnd,
            app_id: app.into(),
            minimized,
        }
    }

    #[test]
    fn activation_and_minimizing_do_not_move_preview_cards() {
        let mut order = PreviewOrder::default();
        order.update(&[
            window(3, "browser", false),
            window(2, "browser", false),
            window(1, "browser", false),
        ]);
        let current = [
            window(1, "browser", false),
            window(3, "browser", true),
            window(2, "browser", false),
        ];
        order.update(&current);
        assert_eq!(order.windows_of(&current, "browser"), vec![1, 2, 3]);
        assert_eq!(
            current[0].hwnd, 1,
            "activation order must remain independent"
        );
    }

    #[test]
    fn newly_opened_windows_append_and_closed_windows_leave_no_stale_positions() {
        let mut order = PreviewOrder::default();
        order.update(&[window(2, "browser", false), window(1, "browser", false)]);
        let current = [window(3, "browser", false), window(1, "browser", false)];
        order.update(&current);
        assert_eq!(order.windows_of(&current, "browser"), vec![1, 3]);
        let current = [
            window(2, "browser", false),
            window(3, "browser", false),
            window(1, "browser", false),
        ];
        order.update(&current);
        assert_eq!(order.windows_of(&current, "browser"), vec![1, 3, 2]);
    }

    #[test]
    fn app_groups_keep_their_order_when_other_apps_change() {
        let mut order = PreviewOrder::default();
        order.update(&[
            window(3, "editor", false),
            window(2, "browser", false),
            window(1, "browser", false),
        ]);
        let current = [
            window(4, "editor", false),
            window(2, "browser", false),
            window(1, "browser", false),
        ];
        order.update(&current);
        assert_eq!(order.windows_of(&current, "browser"), vec![1, 2]);
        assert_eq!(order.windows_of(&current, "editor"), vec![4]);
        order.update(&[]);
        assert!(order.0.is_empty());
    }

    #[test]
    #[ignore = "Offscreen owned HWNDs only; no user input, focus or settings changes"]
    fn hovering_opens_previews_as_the_setting_says() -> anyhow::Result<()> {
        use crate::app::{
            Entry, Role,
            visibility::tests::{Fixture, queue},
        };
        use muelle_config::WindowPreviews::{Always, Multiple, Never};
        use muelle_core::layout::ItemKind;
        let _queue = queue()?;
        let mut fixture = Fixture::new()?;
        let app = &mut fixture.app;
        app.windows = vec![
            window(1, "editor", false),
            window(2, "browser", false),
            window(3, "browser", false),
        ];
        app.entries = ["editor", "browser"]
            .map(|id| Entry {
                kind: ItemKind::Icon,
                id: Some(id.into()),
                role: Role::App,
                running: true,
                members: Vec::new(),
            })
            .to_vec();
        app.hovering = true;
        let mut opens = |previews, index| {
            app.config.window_previews = previews;
            app.hovered = Some(index);
            app.hover_target().is_some()
        };
        assert!(opens(Always, 0) && opens(Always, 1));
        assert!(!opens(Multiple, 0), "one window: nothing to choose");
        assert!(opens(Multiple, 1));
        assert!(!opens(Never, 0) && !opens(Never, 1));
        // A click on an app with several windows still offers them.
        assert!(app.preview_target().is_some_and(|(id, _)| id == "browser"));
        Ok(())
    }

    #[test]
    #[ignore = "Offscreen owned HWNDs and DWM only; no user input, focus or settings changes"]
    fn crossing_a_neighbor_icon_does_not_destroy_the_open_window_picker() -> anyhow::Result<()> {
        use crate::{
            app::{
                Entry, Role,
                visibility::tests::{Fixture, queue},
            },
            multi_window_view::{Anchor, MultiWindowView},
            scene::Theme,
        };
        use muelle_core::{frame::DockEdge, layout::ItemKind};
        use windows::Win32::Foundation::RECT;
        let _queue = queue()?;
        let mut fixture = Fixture::new()?;
        let app = &mut fixture.app;
        app.windows = vec![
            window(app.visual.0 as isize, "putty", false),
            window(app.input.0 as isize, "editor", false),
        ];
        app.entries = ["putty", "editor"]
            .map(|id| Entry {
                kind: ItemKind::Icon,
                id: Some(id.into()),
                role: Role::App,
                running: true,
                members: Vec::new(),
            })
            .to_vec();
        app.preview = Some(MultiWindowView::show(
            &app.gfx,
            "putty".into(),
            vec![app.visual.0 as isize],
            &Anchor {
                icon: RECT {
                    left: -32000,
                    top: -31000,
                    right: -31940,
                    bottom: -30940,
                },
                screen: RECT {
                    left: -33000,
                    top: -33000,
                    right: -30000,
                    bottom: -30000,
                },
                edge: DockEdge::Bottom,
            },
            1.0,
            Theme::new(crate::appearance::current()),
        )?);
        app.hovering = true;
        app.hovered = Some(1);
        app.aim_preview();
        assert_eq!(
            app.preview.as_ref().map(|view| view.app_id.as_str()),
            Some("putty"),
            "a neighboring icon must dwell before replacing the picker"
        );
        assert_eq!(app.preview_candidate.as_deref(), Some("editor"));
        app.hovered = Some(0);
        app.aim_preview();
        assert!(
            app.preview_candidate.is_none(),
            "returning to the source cancels replacement"
        );
        app.hovered = Some(1);
        app.aim_preview();
        app.on_mouse_leave()?;
        assert!(
            app.preview.is_some(),
            "leaving the dock hands the picker to its own dismissal logic"
        );
        assert!(
            app.preview_candidate.is_none(),
            "leaving cancels the neighboring icon's dwell"
        );
        // Reuse the same open picker as sessions appear/disappear. The old
        // implementation closed it even though the app's icon did not move.
        app.preview_order.update(&app.windows);
        app.sync_preview()?;
        assert!(app.preview.is_some());
        app.windows[1].app_id = "putty".into();
        app.sync_preview()?;
        assert!(
            app.preview
                .as_ref()
                .is_some_and(|view| view.matches(&[app.visual.0 as isize, app.input.0 as isize]))
        );
        app.windows.remove(0);
        app.preview_order.update(&app.windows);
        app.sync_preview()?;
        assert!(
            app.preview
                .as_ref()
                .is_some_and(|view| view.matches(&[app.input.0 as isize]))
        );
        // A minimized-window tile addresses an HWND, not an app identifier.
        app.preview
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("picker unexpectedly closed"))?
            .app_id = crate::app::window_id(app.input.0 as isize);
        app.sync_preview()?;
        assert!(app.preview.is_some());
        app.windows.clear();
        app.sync_preview()?;
        assert!(
            app.preview.is_none(),
            "the last closed session dismisses the picker"
        );
        app.close_preview();
        Ok(())
    }
}
