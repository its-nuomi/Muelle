//! Event-driven host recovery, plus three bounded checks after startup.
use super::App;
use anyhow::Result;
use windows::Win32::{
    Graphics::Dwm::DwmFlush,
    UI::WindowsAndMessaging::{DestroyWindow, IsWindowVisible, KillTimer, SetTimer},
};

pub(super) const STARTUP_TIMER: usize = super::BACKDROP_STARTUP_TIMER;
#[derive(Default)]
pub(super) struct StartupRecovery(u8);
impl StartupRecovery {
    fn next_delay(&mut self) -> Option<u32> {
        let delay = [1_500, 4_000, 10_000].get(usize::from(self.0)).copied()?;
        self.0 += 1;
        Some(delay)
    }
}

impl App {
    /// A wallpaper change does not change scene keys. Refresh the host samples
    /// in place, preserving magnification, drag state and open previews/panels.
    pub(super) fn refresh_backdrops(&mut self) -> Result<()> {
        if let Some(stage) = &self.stage {
            self.gfx
                .refresh_window_backdrops(self.visual, &stage.scene.root)?;
        }
        self.refresh_dock_mirror_backdrops()?;
        if let Some(bar) = &self.menubar {
            bar.refresh_backdrops(&self.gfx)?;
        }
        if let Some(preview) = &self.preview {
            preview.refresh_backdrops(&self.gfx)?;
        }
        if let Some(group) = &self.group_view {
            group.refresh_backdrops(&self.gfx)?;
        }
        if let Some(stack) = &self.folder_stack {
            stack.refresh_backdrops(&self.gfx)?;
        }
        if let Some(card) = &self.weather.card {
            card.refresh_backdrops(&self.gfx)?;
        }
        self.refresh_clock_backdrops()?;
        self.refresh_dock_media_backdrops()?;
        self.refresh_dock_usage_backdrops()?;
        self.refresh_dock_monitor_backdrops()?;
        self.refresh_dock_shelf_backdrops()?;
        self.refresh_dock_quote_backdrops()?;
        if let Some(notice) = &self.dock_moments.notice {
            notice.refresh_backdrops(&self.gfx)?;
        }
        self.refresh_dock_status_backdrops()?;
        if let Some(popup) = &self.weather.popup {
            popup.refresh_backdrops(&self.gfx)?;
        }
        Ok(())
    }

    /// Re-arms host backdrops on in-place windows (menu bar and popups). On
    /// Windows 11 this toggles `DWMWA_USE_HOSTBACKDROPBRUSH` off and back on so
    /// DWM cannot treat a stale `TRUE` latch as a no-op.
    pub(super) fn reset_backdrops(&mut self) -> Result<()> {
        if let Some(stage) = &self.stage {
            self.gfx
                .reset_window_backdrops(self.visual, &stage.scene.root)?;
        }
        self.refresh_dock_mirror_backdrops()?;
        if let Some(bar) = &self.menubar {
            bar.reset_backdrops(&self.gfx)?;
        }
        if let Some(preview) = &self.preview {
            preview.refresh_backdrops(&self.gfx)?;
        }
        if let Some(group) = &self.group_view {
            group.refresh_backdrops(&self.gfx)?;
        }
        if let Some(stack) = &self.folder_stack {
            stack.refresh_backdrops(&self.gfx)?;
        }
        if let Some(card) = &self.weather.card {
            card.refresh_backdrops(&self.gfx)?;
        }
        self.refresh_clock_backdrops()?;
        self.refresh_dock_media_backdrops()?;
        self.refresh_dock_usage_backdrops()?;
        self.refresh_dock_monitor_backdrops()?;
        self.refresh_dock_shelf_backdrops()?;
        self.refresh_dock_quote_backdrops()?;
        self.refresh_dock_status_backdrops()?;
        if let Some(popup) = &self.weather.popup {
            popup.refresh_backdrops(&self.gfx)?;
        }
        Ok(())
    }

    /// Full composition host recovery for the Dock (issue #187).
    ///
    /// Rebinding only `CreateHostBackdropBrush` (or re-sending `TRUE` to
    /// `DWMWA_USE_HOSTBACKDROPBRUSH`) cannot repair a `DesktopWindowTarget`
    /// created during early logon before DWM/Explorer initialized the desktop
    /// backdrop pipeline, and Windows 10 forbids calling
    /// `SetWindowCompositionAttribute` again on a live composition HWND.
    ///
    /// Creating a fresh visual `HWND`, enabling its host backdrop BEFORE
    /// `CreateDesktopWindowTarget`, rendering it on top of the old window, and
    /// destroying the old surface after `DwmFlush` recovers cleanly with zero
    /// flicker on both Windows 10 (1903+) and Windows 11.
    pub(super) fn recover_dock_backdrops(&mut self) -> Result<()> {
        if !muelle_shell::system::wants_host_backdrop() {
            self.refresh()?;
            return self.refresh_backdrops();
        }
        if !self.owns_visual
            || self.drag.is_some()
            || !self.flights.is_empty()
            || self.moving_since.is_some()
        {
            self.refresh()?;
            return self.reset_backdrops();
        }
        let (new_visual, new_target) = super::lifecycle::create_visual_surface(&self.gfx, true)?;
        // SAFETY: `self.visual` is a live window owned by this UI thread.
        let was_visible = unsafe { IsWindowVisible(self.visual).as_bool() };
        let old_visual = std::mem::replace(&mut self.visual, new_visual);
        let old_target = std::mem::replace(&mut self.target, new_target);
        self.thumbnails = crate::thumbnails::Thumbnails::new(self.visual);
        self.dock_mirrors.clear();
        // Weather and clock cards draw without a HostBackdropBrush, so keep
        // them alive while `place_windows` atomically slots `new_visual` behind
        // them (issue #242).
        self.stage = None;
        let refreshed = self.refresh();
        if refreshed.is_ok() && was_visible {
            // Present the newly built visual before tearing down the old one so
            // recovery never blinks a blank frame.
            // SAFETY: Plain DWM frame sync on the UI thread.
            let _ = unsafe { DwmFlush() };
        }
        let _ = old_target.SetRoot(None);
        let _ = old_target.Close();
        drop(old_target);
        // SAFETY: `old_visual` is owned by this UI thread and no longer bound
        // to any composition target or thumbnail.
        unsafe {
            let _ = DestroyWindow(old_visual);
        }
        refreshed?;
        self.reset_backdrops()
    }

    pub(super) fn schedule_backdrop_recovery(&mut self) {
        if !muelle_shell::system::host_backdrop_capable() {
            return;
        }
        if let Some(delay) = self.backdrop_startup.next_delay() {
            // SAFETY: One timer owned by this App's live input HWND.
            unsafe {
                SetTimer(Some(self.input), STARTUP_TIMER, delay, None);
            }
        }
    }

    pub(super) fn startup_backdrop_tick(&mut self) -> Result<()> {
        // Kill before drawing, including failure paths. Never leave idle polling.
        unsafe {
            let _ = KillTimer(Some(self.input), STARTUP_TIMER);
        }
        self.schedule_backdrop_recovery();
        self.recover_dock_backdrops()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timers_sharing_the_main_window_have_distinct_ids() {
        use super::super::*;
        let ids = [
            REFRESH_TIMER,
            SYNC_TIMER,
            TASKBAR_TIMER,
            TRIM_TIMER,
            BIN_TIMER,
            HIDE_TIMER,
            LEAVE_TIMER,
            PINS_TIMER,
            SPRING_TIMER,
            UPDATE_TIMER,
            PREVIEW_TIMER,
            MASCOT_TIMER,
            COMPANION_TIMER,
            EDGE_TIMER,
            SWITCHER_TIMER,
            FULLSCREEN_TIMER,
            ASSETS_TIMER,
            DRAG_TIMER,
            WELCOME_TIMER,
            BREAK_TIMER,
            CLOCK_TIMER,
            weather::TIMER,
            STARTUP_TIMER,
        ];
        let unique: std::collections::HashSet<_> = ids.into_iter().collect();
        assert_eq!(
            unique.len(),
            ids.len(),
            "timers on the same HWND replace one another when IDs collide"
        );
    }
    #[test]
    #[ignore = "Hidden owned window timers only; no weather request or desktop settings changes"]
    fn native_startup_and_weather_timers_can_both_deliver_messages() -> Result<()> {
        use std::{
            collections::HashSet,
            time::{Duration, Instant},
        };
        use windows::{
            Win32::{
                Foundation::HWND,
                UI::WindowsAndMessaging::{
                    CreateWindowExW, DestroyWindow, MSG, PM_REMOVE, PeekMessageW, WINDOW_EX_STYLE,
                    WM_TIMER, WS_POPUP,
                },
            },
            core::w,
        };
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("Muelle isolated timer test"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                None,
                None,
            )?
        };
        struct Window(HWND);
        impl Drop for Window {
            fn drop(&mut self) {
                unsafe {
                    let _ = DestroyWindow(self.0);
                }
            }
        }
        let _window = Window(hwnd);
        let weather = super::super::weather::TIMER;
        unsafe {
            assert_ne!(SetTimer(Some(hwnd), weather, 10, None), 0);
            assert_ne!(SetTimer(Some(hwnd), STARTUP_TIMER, 10, None), 0);
        }
        let mut received = HashSet::new();
        let deadline = Instant::now() + Duration::from_secs(1);
        while received.len() < 2 && Instant::now() < deadline {
            let mut msg = MSG::default();
            while unsafe { PeekMessageW(&mut msg, Some(hwnd), WM_TIMER, WM_TIMER, PM_REMOVE) }
                .as_bool()
            {
                received.insert(msg.wParam.0);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        unsafe {
            let _ = KillTimer(Some(hwnd), weather);
            let _ = KillTimer(Some(hwnd), STARTUP_TIMER);
        }
        assert_eq!(received, HashSet::from([weather, STARTUP_TIMER]));
        assert_eq!(
            received.len(),
            2,
            "one timer must not replace or impersonate the other"
        );
        Ok(())
    }
    #[test]
    fn startup_checks_finish_even_when_the_backend_does_not_recover() {
        let mut recovery = StartupRecovery::default();
        assert_eq!(recovery.next_delay(), Some(1_500));
        assert_eq!(recovery.next_delay(), Some(4_000));
        assert_eq!(recovery.next_delay(), Some(10_000));
        for _ in 0..10 {
            assert_eq!(recovery.next_delay(), None);
        }
    }

    #[test]
    #[ignore = "Hidden composition surface only; no desktop or theme changes"]
    fn native_visual_surface_recreates_cleanly_for_recovery() -> Result<()> {
        use windows::Win32::{
            System::WinRT::{
                CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
                DispatcherQueueOptions,
            },
            UI::WindowsAndMessaging::IsWindow,
        };
        let _queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            })?
        };
        let gfx = crate::gfx::Gfx::new()?;
        let (first_hwnd, first_target) =
            super::super::lifecycle::create_visual_surface(&gfx, false)?;
        let (second_hwnd, second_target) =
            super::super::lifecycle::create_visual_surface(&gfx, true)?;
        assert_ne!(first_hwnd, second_hwnd);
        assert!(unsafe { IsWindow(Some(first_hwnd)) }.as_bool());
        assert!(unsafe { IsWindow(Some(second_hwnd)) }.as_bool());
        let root = gfx.compositor.CreateContainerVisual()?;
        let sprite = gfx.compositor.CreateSpriteVisual()?;
        sprite.SetBrush(&gfx.compositor.CreateHostBackdropBrush()?)?;
        root.Children()?.InsertAtTop(&sprite)?;
        second_target.SetRoot(&root)?;
        let _ = first_target.SetRoot(None);
        let _ = first_target.Close();
        drop(first_target);
        unsafe {
            let _ = DestroyWindow(first_hwnd);
        }
        assert!(!unsafe { IsWindow(Some(first_hwnd)) }.as_bool());
        assert!(unsafe { IsWindow(Some(second_hwnd)) }.as_bool());
        let _ = second_target.SetRoot(None);
        let _ = second_target.Close();
        drop(second_target);
        unsafe {
            let _ = DestroyWindow(second_hwnd);
        }
        assert!(!unsafe { IsWindow(Some(second_hwnd)) }.as_bool());
        Ok(())
    }
}
