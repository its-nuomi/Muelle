//! Win32 callbacks and popup/OLE entry points forwarding into the UI state.

use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use muelle_shell::{launcher, power, power_mode, system, taskbar, tracker};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    System::Ole::DROPEFFECT,
    UI::{
        Accessibility::HWINEVENTHOOK,
        Input::KeyboardAndMouse::GetCapture,
        WindowsAndMessaging::{
            DefWindowProcW, EVENT_OBJECT_CLOAKED, EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY,
            EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_SHOW,
            EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND,
            EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MOVESIZEEND, HMENU, KillTimer, MA_ACTIVATE,
            MA_NOACTIVATE, OBJID_WINDOW, PostMessageW, PostQuitMessage, SPI_SETDESKWALLPAPER,
            SetTimer, WM_CAPTURECHANGED, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED,
            WM_DWMCOLORIZATIONCOLORCHANGED, WM_INITMENUPOPUP, WM_LBUTTONDOWN, WM_LBUTTONUP,
            WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_RBUTTONUP,
            WM_SETTINGCHANGE, WM_THEMECHANGED, WM_TIMER, WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK,
            WTS_SESSION_UNLOCK,
        },
    },
};

use crate::menubar::{MenuBar, StatusMenu};
use crate::{edge_watch, folder_menu, multi_window_view::MultiWindowAction};

use super::{
    APP_BADGES_CHANGED, APPBAR_CALLBACK, ASSETS_DELAY_MS, ASSETS_READY, ASSETS_TIMER, App,
    BIN_CHANGED, BIN_DELAY_MS, BIN_STATE, BIN_TIMER, BREAK_TIMER, CONFIG_CHANGED, DOCK_MOVED,
    DRAG_CANCELLED, DRAG_TIMER, DROP_RUN, EDGE_TIMER, FULLSCREEN_TIMER, HEALTH_CHECK, HIDE_TIMER,
    HSHELL_FLASH, HSHELL_LANGUAGE, HSHELL_REDRAW, HSHELL_RUDEAPPACTIVATED, HSHELL_WINDOWACTIVATED,
    HSHELL_WINDOWCREATED, HSHELL_WINDOWDESTROYED, LAST_FRONT, LEAVE_TIMER, MASCOT_TIMER,
    MEDIA_CHANGED, MEDIA_GAP_TIMER, MEDIA_PROGRESS_TIMER, MENU_BAR_START, Outside,
    PBT_APMPOWERSTATUSCHANGE, PBT_APMRESUMEAUTOMATIC, PBT_POWERSETTINGCHANGE, PINS_CHANGED,
    PINS_DELAY_MS, PINS_READ, PINS_TIMER, PREVIEW_TIMER, QUIET_CHANGED, REFRESH_DELAY_MS,
    REFRESH_TIMER, SHELL_HOOK, SPI_SETWORKAREA, SPRING_TIMER, STAND_IN_TIMER, START_FROM_KEY,
    STATUS_AUDIO_CHANGED, STATUS_BLUETOOTH_CHANGED, STATUS_NETWORK_CHANGED,
    STATUS_REGISTRY_CHANGED, SWITCHER_TIMER, SYNC_DELAY_MS, SYNC_TIMER, TASKBAR_CREATED,
    TASKBAR_DELAY_MS, TASKBAR_PREFS_CHANGED, TASKBAR_TAKEN, TASKBAR_TIMER, TRIM_TIMER,
    UPDATE_TIMER, USAGE_CHANGED, USAGE_TIMER, WELCOME_TIMER, WM_MOUSELEAVE, WM_POWERBROADCAST,
    app_busy,
    feedback::query_bin_in_background,
    lifecycle::{is_tracked, main_window},
    with_app, with_app_then,
};

const BACKDROP_REFRESH: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 11;
static BACKDROP_PENDING: AtomicBool = AtomicBool::new(false);
/// The displays or a dock window's scale changed since the dock was last
/// rebuilt. Windows then moves and rescales the dock's windows itself, and
/// until the dock is rebuilt it shows its old content at the wrong scale (a
/// smaller dock off centre on a laptop at 125 % after a monitor at 100 %),
/// even when its display and scale end up as before. Set without the app
/// state: Windows also sends these while the dock is moving its windows.
static DISPLAYS_CHANGED: AtomicBool = AtomicBool::new(false);
/// A DWM/theme/session/resume event arrived that may require recreating the
/// Dock's host-backdrop composition surface once the coalesced refresh runs.
static BACKDROP_HOST_REBUILD: AtomicBool = AtomicBool::new(false);

/// Recovers every host backdrop, the menu bar's too, on the coalesced
/// refresh of `hwnd`: after an unlock, and when the dock comes back from the
/// lock screen, which may have covered the desktop when the bar was made.
pub(super) fn queue_backdrop_recovery(hwnd: HWND) {
    BACKDROP_HOST_REBUILD.store(true, Ordering::Relaxed);
    // SAFETY: `hwnd` is the dock's live window on its owning UI thread.
    unsafe { SetTimer(Some(hwnd), REFRESH_TIMER, REFRESH_DELAY_MS, None) };
}

fn queue_backdrop_refresh(hwnd: HWND) {
    if hwnd.0.is_null() || BACKDROP_PENDING.swap(true, Ordering::Relaxed) {
        return;
    }
    // SAFETY: Only a payload-free notification is queued, never a synchronous
    // call into another app. Both dock HWNDs coalesce onto the main UI window.
    if unsafe { PostMessageW(Some(hwnd), BACKDROP_REFRESH, WPARAM(0), LPARAM(0)) }.is_err() {
        BACKDROP_PENDING.store(false, Ordering::Relaxed);
    }
}

pub(super) unsafe extern "system" fn on_win_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _thread: u32,
    _time: u32,
) {
    if object != OBJID_WINDOW.0 {
        return;
    }
    if event == EVENT_SYSTEM_MINIMIZESTART {
        with_app("minimizar", |app| app.on_minimize_start(hwnd.0 as isize));
    } else if event == EVENT_SYSTEM_MINIMIZEEND {
        // Restored from outside the dock (Alt+Tab, the app itself): no shell
        // hook reports it, and a window the dock still thought minimized kept
        // its thumbnail and skipped the genie on its next minimize.
        with_app("restaurar", App::sync);
    } else if event == EVENT_SYSTEM_FOREGROUND {
        if taskbar::is_exposed(hwnd) {
            // Windows gives the taskbar the focus at sign-in, which raises an
            // auto-hidden one: the dock had not hidden it (issue #230).
            with_app("barra de Windows visible", App::repair_taskbar);
        }
        launcher::follow_panel(hwnd);
        launcher::hidden_icons_lost_focus();
        if tracker::is_task_switcher(hwnd) {
            with_app("Alt+Tab", App::task_switcher_opened);
        } else if taskbar::is_hidden(hwnd)
            && !launcher::opening_hidden_icons()
            && !launcher::hidden_icons_open()
        {
            with_app("barra de tareas oculta", App::leave_hidden_taskbar);
        } else if !tracker::is_switch_transient(hwnd) {
            LAST_FRONT.store(hwnd.0 as isize, Ordering::Relaxed);
            with_app("ventana activa", App::on_foreground_changed);
        }
    } else if event == EVENT_OBJECT_LOCATIONCHANGE {
        if child == 0 {
            launcher::follow_hidden_icons(hwnd);
            launcher::follow_panel(hwnd);
            launcher::handle_hidden_icons_tooltip(hwnd);
            taskbar::hide_ghost_popup(hwnd);
            // An auto-hidden taskbar sliding in under the pointer (#230).
            if taskbar::is_exposed(hwnd) && !app_busy() {
                with_app("barra de Windows visible", App::repair_taskbar);
            }
            if app_busy() {
                // Delivered during one of the app's own calls: keep the move
                // for the timer's flush rather than drop it.
                super::display_apps::defer_display_app(hwnd.0 as isize);
                // SAFETY: A timer on our own window.
                unsafe { SetTimer(Some(main_window()), FULLSCREEN_TIMER, SYNC_DELAY_MS, None) };
            } else {
                with_app("pantalla de una app", |app| {
                    if app.queue_display_app(hwnd.0 as isize) {
                        unsafe {
                            SetTimer(Some(main_window()), FULLSCREEN_TIMER, SYNC_DELAY_MS, None);
                        }
                    }
                    Ok(())
                });
            }
        }
        // Only the foreground top-level window matters. Ignore child controls,
        // carets and background animations, and coalesce resize bursts using
        // the existing full-screen timer, without enumerating apps or polling.
        if child == 0 && hwnd.0 as isize == tracker::foreground_window() {
            unsafe { SetTimer(Some(main_window()), FULLSCREEN_TIMER, SYNC_DELAY_MS, None) };
        }
    } else if event == EVENT_OBJECT_CREATE
        || event == EVENT_OBJECT_SHOW
        || event == EVENT_OBJECT_NAMECHANGE
    {
        if child == 0 {
            launcher::follow_hidden_icons(hwnd);
            launcher::follow_panel(hwnd);
            launcher::handle_hidden_icons_tooltip(hwnd);
        }
    } else if event == EVENT_OBJECT_DESTROY {
        // An app in the notification area that quits: the shell hook only
        // reports windows that were on screen.
        let mut closed = app_busy();
        if child == 0 && !closed {
            with_app("app de la bandeja cerrada", |app| {
                closed = app.tracker.is_hidden_window(hwnd.0 as isize);
                Ok(())
            });
        }
        if child == 0 && closed {
            // SAFETY: A timer on our own window.
            unsafe { SetTimer(Some(main_window()), SYNC_TIMER, SYNC_DELAY_MS, None) };
        }
    } else if event == EVENT_SYSTEM_MOVESIZEEND {
        if app_busy() {
            super::display_apps::defer_display_app(hwnd.0 as isize);
        } else {
            with_app("pantalla al terminar un movimiento", |app| {
                app.queue_display_app(hwnd.0 as isize);
                Ok(())
            });
        }
        // A window let go of after a drag, even one that did not move at the
        // end: the same re-check, which keeps its title bar out from under
        // the menu bar (issue #53). One event per drag.
        // SAFETY: A timer on our own window.
        unsafe { SetTimer(Some(main_window()), FULLSCREEN_TIMER, SYNC_DELAY_MS, None) };
    } else if event == EVENT_OBJECT_CLOAKED || event == EVENT_OBJECT_UNCLOAKED {
        if child == 0 && launcher::is_start_window(hwnd) {
            let shown = event == EVENT_OBJECT_UNCLOAKED;
            if !shown {
                launcher::start_hidden(hwnd);
            }
            with_app("Inicio", |app| app.start_shown(shown));
        }
        if child == 0 && event == EVENT_OBJECT_CLOAKED {
            launcher::search_hidden(hwnd);
        }
        // Shows the windows of the virtual desktop in front, as the Windows
        // taskbar does. A desktop switch cloaks many windows at once; the
        // timer turns the burst into one re-read.
        // SAFETY: A timer on our own window.
        unsafe {
            SetTimer(Some(main_window()), SYNC_TIMER, SYNC_DELAY_MS, None);
        }
    }
}

/// Like `with_app`, for callers that need a value back (OLE callbacks).
pub(super) fn with_app_value<T: Default>(
    what: &str,
    action: impl FnOnce(&mut App) -> Result<T>,
) -> T {
    let mut value = T::default();
    with_app(what, |app| {
        value = action(app)?;
        Ok(())
    });
    value
}

pub fn dock_media_popup_event(hwnd: HWND, event: crate::dock_media::popup::PopupEvent) {
    with_app("popup multimedia del dock", |app| {
        app.handle_dock_media_popup_event(hwnd, event)
    });
}

pub fn dock_usage_popup_event(hwnd: HWND, event: crate::dock_usage::popup::PopupEvent) {
    with_app("panel de uso de IA del dock", |app| {
        app.handle_dock_usage_popup_event(hwnd, event)
    });
}

pub fn dock_shelf_popup_event(hwnd: HWND, event: crate::dock_shelf::PopupEvent) {
    with_app("estantería del dock", |app| {
        app.handle_dock_shelf_popup_event(hwnd, event)
    });
}

pub fn postcard_event(hwnd: HWND, event: crate::postcards::sheet::Event) {
    with_app("postal de la mascota", |app| {
        app.handle_postcard_event(hwnd, event)
    });
}

pub fn dock_notice_event(hwnd: HWND, x: f32, y: f32) {
    with_app("aviso de Claude Code en el dock", |app| {
        app.handle_dock_notice_event(hwnd, x, y)
    });
}

pub fn dock_status_volume_event(
    hwnd: HWND,
    event: crate::dock_status::volume_popup::VolumePopupEvent,
) {
    with_app("popup de volumen del dock", |app| {
        app.handle_dock_status_volume_event(hwnd, event)
    });
}

pub fn menu_bar_clicked(x: f32, y: f32) {
    with_app_then("barra superior", |app| {
        let Some(window) = app.menubar.as_ref().map(|bar| bar.window().0 as isize) else {
            return Ok(None);
        };
        press_menu_bar(app, window, x, y)
    });
}

/// Closes the hidden icons before a click or right-click at `x`, `y` on the
/// bar `window` opens anything else, as one taskbar flyout closes another.
fn close_hidden_icons_for(app: &mut App, window: isize, x: f32, y: f32) {
    let on_arrow = app
        .menubar
        .as_mut()
        .and_then(|bar| bar.bar_mut(window))
        .is_some_and(|bar| bar.hidden_icons_at(x, y));
    if !on_arrow {
        launcher::close_hidden_icons();
    }
}

/// A click at `x`, `y` on the menu bar, or its copy on another display, whose
/// window is `window`.
fn press_menu_bar(app: &mut App, window: isize, x: f32, y: f32) -> Result<Option<Outside>> {
    close_hidden_icons_for(app, window, x, y);
    // What is under the pointer on that bar.
    fn on<T>(
        app: &mut App,
        window: isize,
        find: impl FnOnce(&mut MenuBar) -> Option<T>,
    ) -> Option<T> {
        app.menubar
            .as_mut()
            .and_then(|bar| bar.bar_mut(window))
            .and_then(find)
    }
    if let Some(button) = on(app, window, |bar| bar.system_menu_button(x, y)) {
        return app.system_menu(button);
    }
    let gfx = app.gfx.clone();
    let Some(primary) = &mut app.menubar else {
        return Ok(None);
    };
    let mut opened_notifications = false;
    let outside = primary.with_bar(&gfx, window, |bar| {
        if let Some(anchor) = bar.input_switcher_anchor(x, y) {
            bar.dismiss_island(&gfx)?;
            return Ok(Some(Outside::InputMenu {
                gfx: gfx.clone(),
                anchor,
                look: crate::appearance::menu_bar(),
                placement: crate::menu::Placement::Below,
            }));
        }
        // The battery's power modes, as macOS's battery menu, and the user's
        // phrases; the speaker's click opens its slider instead.
        if let Some((kind, anchor)) = bar.status_menu_at(x, y)
            && kind != StatusMenu::Sound
            && super::status_menus::has_menu(kind)
        {
            bar.dismiss_island(&gfx)?;
            return Ok(Some(Outside::StatusMenu {
                gfx: gfx.clone(),
                anchor,
                look: crate::appearance::menu_bar(),
                kind,
                placement: crate::menu::Placement::Below,
            }));
        }
        opened_notifications = bar.notifications_at(x, y);
        bar.click(&gfx, x, y)?;
        Ok(None)
    })?;
    if opened_notifications {
        primary.mark_notifications_seen(&gfx)?;
    }
    Ok(outside.flatten())
}

pub fn menu_bar_tray_changed(registry: bool) {
    with_app("iconos de bandeja", |app| {
        if let Some(bar) = &mut app.menubar {
            bar.tray_changed(&app.gfx, registry)?;
        }
        Ok(())
    });
}
pub fn menu_bar_tray_context(x: f32, y: f32) {
    with_app_then("menú de la barra superior", |app| {
        let Some(window) = app.menubar.as_ref().map(|bar| bar.window().0 as isize) else {
            return Ok(None);
        };
        context_menu_bar(app, window, x, y)
    });
}

/// A right click at `x`, `y` on the menu bar, or its copy on another display
/// whose window is `window`: the island's menu over the player or AI usage,
/// the icon's own menu over a tray icon.
fn context_menu_bar(app: &mut App, window: isize, x: f32, y: f32) -> Result<Option<Outside>> {
    close_hidden_icons_for(app, window, x, y);
    let gfx = app.gfx.clone();
    let Some(primary) = &mut app.menubar else {
        return Ok(None);
    };
    let outside = primary.with_bar(&gfx, window, |bar| {
        if let Some((section, anchor)) = bar.island_section_at(x, y) {
            bar.dismiss_island(&gfx)?;
            return Ok(Some(Outside::IslandMenu {
                gfx: gfx.clone(),
                anchor,
                look: crate::appearance::menu_bar(),
                section,
            }));
        }
        // The speaker's devices, and the battery's power modes.
        if let Some((kind, anchor)) = bar.status_menu_at(x, y)
            && super::status_menus::has_menu(kind)
        {
            bar.dismiss_island(&gfx)?;
            return Ok(Some(Outside::StatusMenu {
                gfx: gfx.clone(),
                anchor,
                look: crate::appearance::menu_bar(),
                kind,
                placement: crate::menu::Placement::Below,
            }));
        }
        bar.tray_context(x, y);
        Ok(None)
    })?;
    Ok(outside.flatten())
}

/// The pointer or a timer on a copy of the menu bar on another display: the
/// same handling as the primary bar's. Returns whether a scroll was used.
pub fn menu_bar_mirror_event(hwnd: HWND, event: crate::menubar::MirrorEvent) -> bool {
    use crate::menubar::MirrorEvent;
    let mut used = false;
    with_app_then("barra superior en otra pantalla", |app| {
        let menu_open = app.menu_open;
        let gfx = app.gfx.clone();
        let Some(primary) = app.menubar.as_mut() else {
            return Ok(None);
        };
        if matches!(event, MirrorEvent::DpiChanged) {
            primary.refresh(&gfx)?;
            return Ok(None);
        }
        // A click is handled as on the primary bar, once the gesture is over.
        let mut click = None;
        let mut context = None;
        primary.with_bar(&gfx, hwnd.0 as isize, |bar| {
            match event {
                MirrorEvent::DpiChanged => {}
                MirrorEvent::Context(x, y) => context = Some((x, y)),
                MirrorEvent::Press(x, y) => {
                    bar.press_shelf(x, y);
                    bar.press_tray(x, y);
                    if !bar.press_progress(&gfx, x, y)?
                        && !bar.press_library_search(&gfx, x, y)?
                        && !bar.press_library_scroll(&gfx, x, y)?
                    {
                        bar.press_volume(&gfx, x, y)?;
                    }
                }
                MirrorEvent::Release(x, y) => {
                    let tray = bar.release_tray(true);
                    let seek = bar.release_progress(Some(x));
                    let search = bar.release_library_search(&gfx, Some(x))?;
                    let library = bar.release_library_scroll(&gfx, Some(y))?;
                    let volume = bar.release_volume(Some((x, y)))?;
                    if seek {
                        bar.progress_tick(&gfx)?;
                    }
                    if !tray && !seek && !search && !library && !volume {
                        click = Some((x, y));
                    }
                }
                MirrorEvent::CaptureLost => {
                    bar.release_tray(false);
                    bar.release_progress(None);
                    bar.release_library_search(&gfx, None)?;
                    bar.release_library_scroll(&gfx, None)?;
                    bar.release_volume(None)?;
                }
                MirrorEvent::PointerMoved(x, y) => bar.pointer_moved(&gfx, x, y)?,
                MirrorEvent::CheckPointer if !menu_open => bar.check_pointer(&gfx)?,
                MirrorEvent::CheckPointer => {}
                MirrorEvent::IslandHover if !menu_open => bar.island_hover_tick(&gfx)?,
                MirrorEvent::IslandHover => {}
                MirrorEvent::FinishHide(epoch) => bar.finish_hide(&gfx, epoch)?,
                MirrorEvent::FinishPanelClose(epoch) => bar.finish_panel_close(&gfx, epoch)?,
                MirrorEvent::FinishWindowShrink => bar.finish_window_shrink()?,
                MirrorEvent::Scroll(point, delta) => {
                    used = bar.scroll_usage_at(&gfx, point, delta)?
                }
                MirrorEvent::VolumeFlush => bar.flush_volume()?,
                MirrorEvent::ProgressTick => bar.progress_tick(&gfx)?,
                MirrorEvent::Dismiss => bar.dismiss_island(&gfx)?,
                MirrorEvent::Key(key, repeated) => bar.music_key(&gfx, key, repeated)?,
                MirrorEvent::Char(unit) => bar.music_char(&gfx, unit)?,
                MirrorEvent::FocusLost => bar.music_focus_lost(&gfx)?,
            }
            Ok(())
        })?;
        sync_tray_order(app, hwnd.0 as isize)?;
        if let Some((x, y)) = context {
            return context_menu_bar(app, hwnd.0 as isize, x, y);
        }
        match click {
            Some((x, y)) => press_menu_bar(app, hwnd.0 as isize, x, y),
            None => Ok(None),
        }
    });
    used
}

pub fn menu_bar_slider_press(x: f32, y: f32) {
    with_app("volumen", |app| {
        if let Some(bar) = &mut app.menubar {
            bar.press_shelf(x, y);
            bar.press_tray(x, y);
        }
        if let Some(bar) = &mut app.menubar
            && !bar.press_progress(&app.gfx, x, y)?
            && !bar.press_library_search(&app.gfx, x, y)?
            && !bar.press_library_scroll(&app.gfx, x, y)?
        {
            bar.press_volume(&app.gfx, x, y)?;
        }
        Ok(())
    });
}

pub fn menu_bar_scrolled(point: POINT, delta: i16) -> bool {
    with_app_value("desplazar uso de IA", |app| match &mut app.menubar {
        Some(bar) => bar.scroll_usage_at(&app.gfx, point, delta),
        None => Ok(false),
    })
}

pub fn menu_bar_slider_release(point: Option<(f32, f32)>) -> bool {
    with_app_value("control multimedia", |app| match &mut app.menubar {
        Some(bar) => {
            let window = bar.window().0 as isize;
            let tray = bar.release_tray(point.is_some());
            let seek = bar.release_progress(point.map(|point| point.0));
            let search = bar.release_library_search(&app.gfx, point.map(|point| point.0))?;
            let library = bar.release_library_scroll(&app.gfx, point.map(|point| point.1))?;
            let volume = bar.release_volume(point)?;
            if seek {
                bar.progress_tick(&app.gfx)?;
            }
            sync_tray_order(app, window)?;
            Ok(tray || seek || search || library || volume)
        }
        None => Ok(false),
    })
}

pub fn menu_bar_volume_flush() {
    with_app("volumen", |app| match &mut app.menubar {
        Some(bar) => bar.flush_volume(),
        None => Ok(()),
    });
}

pub fn menu_bar_music_key(key: u16, repeated: bool) {
    with_app("teclado multimedia", |app| match &mut app.menubar {
        Some(bar) => bar.music_key(&app.gfx, key, repeated),
        None => Ok(()),
    });
}
pub fn menu_bar_music_char(unit: u16) {
    with_app("búsqueda multimedia", |app| match &mut app.menubar {
        Some(bar) => bar.music_char(&app.gfx, unit),
        None => Ok(()),
    });
}
pub fn menu_bar_music_focus_lost() {
    with_app("foco multimedia", |app| match &mut app.menubar {
        Some(bar) => bar.music_focus_lost(&app.gfx),
        None => Ok(()),
    });
}

pub fn menu_bar_progress_tick() {
    with_app("progreso multimedia", |app| match &mut app.menubar {
        Some(bar) => bar.progress_tick(&app.gfx),
        None => Ok(()),
    });
}

pub fn menu_bar_monitor_tick() {
    with_app("monitor del sistema", |app| match &mut app.menubar {
        Some(bar) => bar.monitor_tick(&app.gfx),
        None => Ok(()),
    });
}

pub fn menu_bar_input_tick() {
    with_app("modo de entrada", |app| match &mut app.menubar {
        Some(bar) => bar.input_tick(&app.gfx),
        None => Ok(()),
    });
}

pub fn menu_bar_seconds_tick() {
    with_app("segundos del reloj", |app| match &mut app.menubar {
        Some(bar) => bar.seconds_tick(&app.gfx),
        None => Ok(()),
    });
}

pub fn menu_bar_media_changed() {
    with_app("reproducción", |app| match &mut app.menubar {
        Some(bar) => bar.media_changed(&app.gfx),
        None => Ok(()),
    });
}

pub fn menu_bar_music_levels_changed() {
    with_app("music levels", |app| match &mut app.menubar {
        Some(bar) => bar.music_levels_changed(),
        None => Ok(()),
    });
}

pub fn menu_bar_audio_changed() {
    with_app("audio", |app| match &mut app.menubar {
        Some(bar) => bar.audio_changed(&app.gfx),
        None => Ok(()),
    });
}

pub fn menu_bar_bluetooth_changed() {
    with_app("Bluetooth", |app| match &mut app.menubar {
        Some(bar) => bar.bluetooth_changed(&app.gfx),
        None => Ok(()),
    });
}

pub fn menu_bar_accessories_changed() {
    with_app("accesorios", |app| {
        if let Some(bar) = &mut app.menubar {
            bar.accessories_changed(&app.gfx)?;
        }
        app.sync_dock_accessories();
        Ok(())
    });
}

pub fn menu_bar_accessories_reset() {
    with_app("reanudar accesorios", |app| match &mut app.menubar {
        Some(bar) => bar.restart_accessories(&app.gfx),
        None => Ok(()),
    });
}

pub fn multi_window_view_tick() {
    with_app("vistas de ventanas", |app| {
        if let Some(view) = &mut app.preview
            && !view.tick(&app.last_rects)?
        {
            app.close_preview();
            app.render()?;
        }
        Ok(())
    });
}

pub fn multi_window_view_press() {
    with_app("seleccionar ventana", |app| {
        if let Some(view) = &mut app.preview {
            view.press()?;
        }
        Ok(())
    });
}

pub fn multi_window_view_release() {
    with_app_then("abrir ventana", |app| {
        let action = match &mut app.preview {
            Some(view) => view.release()?,
            None => None,
        };
        match action {
            Some(MultiWindowAction::Activate(hwnd)) => {
                app.close_preview();
                // Resolve against the current tracker snapshot: a closed window
                // must never select a different entry by its former index.
                if app.windows.iter().any(|window| window.hwnd == hwnd) {
                    return Ok(app.activating(vec![hwnd]));
                }
            }
            Some(MultiWindowAction::Close(hwnd)) => {
                muelle_shell::tracker::request_close_window(hwnd);
                if let Some(view) = &mut app.preview {
                    let still_open = view.remove_window(&app.gfx, hwnd)?;
                    if !still_open {
                        app.close_preview();
                    }
                }
            }
            None => {}
        }
        Ok(None)
    });
}

pub fn multi_window_view_middle_click() {
    with_app("cerrar ventana por clic central", |app| {
        let target = match &mut app.preview {
            Some(view) => view.middle_click()?,
            None => None,
        };
        if let Some(hwnd) = target {
            muelle_shell::tracker::request_close_window(hwnd);
            if let Some(view) = &mut app.preview {
                let still_open = view.remove_window(&app.gfx, hwnd)?;
                if !still_open {
                    app.close_preview();
                }
            }
        }
        Ok(())
    });
}

pub fn multi_window_view_scroll(previous: bool) {
    with_app("más ventanas", |app| {
        if let Some(view) = &mut app.preview {
            view.scroll(&app.gfx, previous)?;
        }
        Ok(())
    });
}

pub fn multi_window_view_dismiss() {
    with_app("cerrar vistas", |app| {
        app.close_preview();
        app.render()
    });
}

pub fn group_view_tick() {
    with_app("grupo", |app| {
        if let Some(view) = &mut app.group_view
            && !view.tick()?
        {
            app.close_group_view();
        }
        // Capture from a background popup does not guarantee mouse-move
        // delivery once the pointer leaves it. Poll only its active press.
        if let Some(view) = &app.group_view
            && let Some((id, point)) = view.drag_started_from_tick()?
        {
            app.start_group_drag(id, point)?;
        }
        Ok(())
    });
}

pub fn group_view_press() {
    with_app("grupo", |app| match &mut app.group_view {
        Some(view) => view.press(),
        None => Ok(()),
    });
}

pub fn folder_stack_tick() {
    with_app_then("carpeta en el dock", |app| {
        if let Some(view) = &mut app.folder_stack
            && !view.tick(&app.gfx)?
        {
            app.close_folder_stack();
            return Ok(None);
        }
        if let Some(view) = &app.folder_stack
            && let Some(path) = view.drag_started_from_tick()?
        {
            app.close_folder_stack();
            return Ok(Some(Outside::DragFile(path)));
        }
        Ok(None)
    });
}

pub fn folder_stack_press() {
    with_app("carpeta en el dock", |app| match &mut app.folder_stack {
        Some(view) => view.press(&app.gfx),
        None => Ok(()),
    });
}

pub fn folder_stack_moved(primary_down: bool) {
    with_app_then("arrastrar desde carpeta", |app| {
        app.folder_stack_moved(primary_down)
    });
}

pub fn folder_stack_release() {
    with_app_then("abrir desde carpeta", App::folder_stack_released);
}

pub fn folder_stack_menu() {
    with_app_then("menú de elemento de carpeta", App::folder_stack_menu);
}

pub fn folder_stack_scroll(delta: i16) {
    with_app("desplazar carpeta", |app| app.folder_stack_scroll(delta));
}

pub fn folder_stack_press_lost() {
    with_app("pérdida de captura en carpeta", |app| {
        if let Some(view) = &mut app.folder_stack {
            view.cancel_press();
        }
        Ok(())
    });
}

pub fn group_view_moved(primary_down: bool) {
    with_app("arrastre desde un grupo", |app| {
        app.group_view_moved(primary_down)
    });
}

pub fn group_view_release() {
    with_app_then("abrir desde un grupo", App::group_view_released);
}

pub fn group_view_menu() {
    with_app_then("menú de un grupo", App::group_view_menu);
}

pub fn group_view_press_lost() {
    with_app("grupo", |app| {
        if let Some(view) = &mut app.group_view {
            view.cancel_press();
        }
        Ok(())
    });
}

pub fn menu_bar_check_pointer() {
    with_app("barra superior", |app| {
        if app.menu_open {
            Ok(())
        } else {
            match &mut app.menubar {
                Some(bar) => {
                    let window = bar.window().0 as isize;
                    bar.check_pointer(&app.gfx)?;
                    sync_tray_order(app, window)
                }
                None => Ok(()),
            }
        }
    });
}

pub fn menu_bar_finish_hide(completed_epoch: Option<usize>) {
    with_app("ocultar barra superior", |app| match &mut app.menubar {
        Some(bar) => bar.finish_hide(&app.gfx, completed_epoch),
        None => Ok(()),
    });
}

pub fn menu_bar_finish_panel_close(completed_epoch: Option<usize>) {
    with_app("cerrar panel", |app| match &mut app.menubar {
        Some(bar) => bar.finish_panel_close(&app.gfx, completed_epoch),
        None => Ok(()),
    });
}

pub fn menu_bar_finish_window_shrink() {
    with_app("ajustar altura de barra superior", |app| {
        match &mut app.menubar {
            Some(bar) => bar.finish_window_shrink(),
            None => Ok(()),
        }
    });
}

pub fn menu_bar_pointer_moved(x: f32, y: f32) {
    with_app("barra superior", |app| match &mut app.menubar {
        Some(bar) => {
            let window = bar.window().0 as isize;
            bar.pointer_moved(&app.gfx, x, y)?;
            sync_tray_order(app, window)
        }
        None => Ok(()),
    });
}

/// After the pointer moved on the bar `window`: shows on every display the
/// order a drag left the tray icons in, and saves it once the drag is over.
fn sync_tray_order(app: &mut App, window: isize) -> Result<()> {
    let Some(bar) = &mut app.menubar else {
        return Ok(());
    };
    if let Some(order) = bar.share_tray_order(&app.gfx, window)?
        && order != app.config.tray_order()
    {
        app.config.menu_bar_tray_order = order.iter().map(u64::to_string).collect();
        super::preferences::save_tray_order(&app.config);
    }
    Ok(())
}

pub fn menu_bar_island_hover_tick() {
    with_app("barra superior", |app| {
        if app.menu_open {
            Ok(())
        } else {
            match &mut app.menubar {
                Some(bar) => bar.island_hover_tick(&app.gfx),
                None => Ok(()),
            }
        }
    });
}

pub fn menu_bar_claude_changed() {
    with_app("avisos de Claude Code", |app| match &mut app.menubar {
        Some(bar) => bar.claude_changed(&app.gfx),
        None => {
            app.show_claude_notice();
            Ok(())
        }
    });
}

pub fn menu_bar_dismiss_island() {
    with_app("barra superior", |app| match &mut app.menubar {
        Some(bar) => bar.dismiss_island(&app.gfx),
        None => Ok(()),
    });
}

/// The island's shelf changed: the primary bar redraws, and its copies.
pub fn menu_bar_shelf_changed() {
    with_app("estantería de la isla", |app| match &mut app.menubar {
        Some(bar) => bar.refresh(&app.gfx),
        None => Ok(()),
    });
}

/// Files dragged over the Dock's shelf, or over the menu bar whose window is
/// `window`, or its copy on another display. Returns whether a drop there would keep a copy.
pub fn shelf_drag(window: isize, event: crate::menubar::ShelfDrag) -> bool {
    with_app_value("estantería", |app| {
        if app.takes_shelf_files(window) {
            return app.dock_shelf_drag(window, event);
        }
        let gfx = app.gfx.clone();
        match &mut app.menubar {
            Some(primary) => Ok(primary
                .with_bar(&gfx, window, |bar| bar.shelf_drag(&gfx, event))?
                .unwrap_or(false)),
            None => Ok(false),
        }
    })
}

/// Redraws the menu bar from what it reads on each draw (input language,
/// clock), without asking the network or audio again.
pub fn menu_bar_refresh() {
    with_app("barra superior", |app| {
        if let Some(bar) = &mut app.menubar {
            bar.refresh(&app.gfx)?;
        }
        app.take_bar_cue();
        Ok(())
    });
}

pub fn menu_bar_registry_changed() {
    with_app("barra superior", |app| match &mut app.menubar {
        Some(bar) => bar.registry_changed(&app.gfx),
        None => Ok(()),
    });
}

pub fn menu_bar_tick() {
    with_app("barra superior", |app| {
        if let Some(bar) = &mut app.menubar {
            bar.tick(&app.gfx)?;
        }
        app.take_bar_cue();
        Ok(())
    });
}

pub fn drag_enter(files: Vec<String>, x: i32, y: i32) -> DROPEFFECT {
    with_app_value("arrastre de archivos", |app| {
        app.on_drag_enter(files, POINT { x, y })
    })
}

pub fn drag_over(x: i32, y: i32) -> DROPEFFECT {
    with_app_value("arrastre de archivos", |app| {
        app.on_drag_over(POINT { x, y })
    })
}

pub fn drag_leave() {
    with_app("arrastre de archivos", App::on_drag_leave);
}

pub fn drop_files(x: i32, y: i32) -> DROPEFFECT {
    with_app_value("soltar archivos", |app| app.on_drop(POINT { x, y }))
}

pub(super) unsafe extern "system" fn wndproc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    match msg {
        WM_TIMER if w.0 == super::backdrops::STARTUP_TIMER => {
            with_app(
                "recuperación inicial del cristal",
                App::startup_backdrop_tick,
            );
        }
        BACKDROP_REFRESH => {
            BACKDROP_PENDING.store(false, Ordering::Relaxed);
            with_app("cristal del fondo de pantalla", App::refresh_backdrops);
        }
        // The guard's probe can land while the dock answers another call
        // (it is sent, not posted): the dock is evidently alive, and the
        // device is checked at the next probe.
        HEALTH_CHECK if app_busy() => {}
        HEALTH_CHECK => with_app("estado del dispositivo gráfico", |app| {
            app.gfx.check_device()
        }),
        WM_MOUSEACTIVATE => {
            let mouse = ((l.0 >> 16) & 0xFFFF) as u32;
            let activate = matches!(mouse, WM_LBUTTONDOWN | WM_MBUTTONDOWN)
                && with_app_value("activación por clic", |app| {
                    Ok(hwnd == app.input && app.activate_for_pointer())
                });
            // This is Windows' actual pointer activation negotiation. Preserve
            // the button message so the same click also opens the chosen app.
            return LRESULT(if activate { MA_ACTIVATE } else { MA_NOACTIVATE } as isize);
        }
        ASSETS_READY => {
            // SAFETY: Coalesce background results on this UI window.
            unsafe { SetTimer(Some(hwnd), ASSETS_TIMER, ASSETS_DELAY_MS, None) };
        }
        WM_TIMER if w.0 == ASSETS_TIMER => {
            // SAFETY: This UI thread owns the one-shot timer.
            unsafe {
                let _ = KillTimer(Some(hwnd), ASSETS_TIMER);
            }
            with_app("iconos del shell", App::assets_ready);
        }
        WM_MOUSEMOVE => with_app("movimiento del ratón", App::on_mouse_move),
        WM_MOUSELEAVE => with_app("salida del ratón", App::on_tracked_mouse_leave),
        MENU_BAR_START => with_app("barra superior", App::start_menu_bar),
        START_FROM_KEY => with_app_then("tecla Windows", |app| {
            Ok(Some(Outside::OpenStart(app.pointer_start_anchor())))
        }),
        crate::claude::CHANGED => menu_bar_claude_changed(),
        DOCK_MOVED => with_app("cambio de pantalla", |app| {
            app.set_moving(false);
            Ok(())
        }),
        WM_LBUTTONDOWN => with_app("pulsación", App::on_press),
        WM_LBUTTONUP => with_app_then("clic", App::on_release),
        WM_MBUTTONUP => with_app_then("clic central", App::on_middle_click),
        WM_CAPTURECHANGED => {
            // SAFETY: Posting a message to our own window.
            unsafe {
                let _ = PostMessageW(Some(hwnd), DRAG_CANCELLED, WPARAM(0), LPARAM(0));
            }
        }
        DRAG_CANCELLED => {
            // ReleaseCapture posts this too. A newer press may already
            // own capture by the time the deferred cancellation runs.
            if unsafe { GetCapture() } != hwnd {
                with_app("arrastre", App::cancel_drag);
            }
        }
        WM_TIMER if w.0 == DRAG_TIMER => with_app_then("arrastre", App::poll_drag),
        DROP_RUN => with_app_then("soltar archivos", |app| Ok(app.pending_drop.take())),
        WM_RBUTTONUP => with_app_then("menú", App::on_right_click),
        BIN_STATE => with_app("papelera", |app| app.set_bin_full(w.0 != 0)),
        TASKBAR_PREFS_CHANGED => {
            with_app("preferencias de badges", App::taskbar_preferences_changed)
        }
        BIN_CHANGED => {
            // SAFETY: `hwnd` is this live window on its owning UI thread.
            unsafe { SetTimer(Some(hwnd), BIN_TIMER, BIN_DELAY_MS, None) };
        }
        WM_SETTINGCHANGE if w.0 == SPI_SETWORKAREA => {}
        WM_SETTINGCHANGE if w.0 == SPI_SETDESKWALLPAPER.0 as usize => {
            // FindWindow can return either dock HWND. Both must accept Settings'
            // notification; broadcast duplicates share one queued brush update.
            queue_backdrop_refresh(main_window());
        }
        WM_DWMCOLORIZATIONCOLORCHANGED | WM_THEMECHANGED => {
            BACKDROP_HOST_REBUILD.store(true, Ordering::Relaxed);
            queue_backdrop_refresh(main_window());
            if hwnd == main_window() {
                // Rebind the host sample now without discarding geometry or
                // closing previews, then recover the Dock composition host once
                // Windows' burst settles.
                // SAFETY: This is our live main UI window.
                unsafe {
                    SetTimer(Some(hwnd), REFRESH_TIMER, REFRESH_DELAY_MS, None);
                }
            }
        }
        // The dock moving its own windows to a display of another scale
        // (`App::reveal_dock`): Windows sends this during that move, which
        // already rebuilds the dock for the new display and closes what
        // belonged to the old one. Nothing is dropped (issue #120).
        WM_DPICHANGED if app_busy() => {}
        WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_DPICHANGED => {
            with_app("entorno del popup del clima", |app| {
                app.weather_environment_changed(matches!(msg, WM_DISPLAYCHANGE | WM_DPICHANGED));
                Ok(())
            });
            // Animation effects can be toggled while the dock idles: re-apply the setting now
            // instead of waiting for a frame that may never come.
            with_app("brillo del dock", |app| app.sync_dock_shimmer());
            if matches!(msg, WM_DISPLAYCHANGE | WM_DPICHANGED) {
                DISPLAYS_CHANGED.store(true, Ordering::Relaxed);
                with_app("pantalla de la mascota", |app| {
                    app.stop_mascot();
                    Ok(())
                });
            }
            if msg == WM_DPICHANGED {
                // Windows rescaled a dock window: rebuild now rather than
                // show it at the wrong scale while the displays settle.
                with_app("escala de pantalla", |app| {
                    DISPLAYS_CHANGED.store(false, Ordering::Relaxed);
                    app.rebuild()
                });
            }
            // SAFETY: `hwnd` is our window; scheduling the same timer resets it.
            unsafe {
                SetTimer(Some(hwnd), REFRESH_TIMER, REFRESH_DELAY_MS, None);
                if msg == WM_DISPLAYCHANGE && hwnd == main_window() {
                    // Let Explorer settle and create any new secondary taskbars.
                    SetTimer(Some(hwnd), TASKBAR_TIMER, TASKBAR_DELAY_MS, None);
                }
            }
        }
        // On battery or charging, or energy saver turned on or off: glass may
        // have to become solid, or the other way round.
        WM_POWERBROADCAST if w.0 == PBT_APMPOWERSTATUSCHANGE || w.0 == PBT_POWERSETTINGCHANGE => {
            if w.0 == PBT_APMPOWERSTATUSCHANGE
                && system::battery().is_some_and(|battery| battery.charging)
            {
                power_mode::restore_saver();
            }
            with_app("energía del dock", |app| {
                app.dock_status_power_changed();
                Ok(())
            });
            if w.0 == PBT_POWERSETTINGCHANGE {
                BACKDROP_HOST_REBUILD.store(true, Ordering::Relaxed);
                // SAFETY: Windows owns the setting payload for this message.
                unsafe {
                    power::power_setting_changed(l);
                }
            }
            // SAFETY: `hwnd` is our window; scheduling the same timer resets it.
            unsafe { SetTimer(Some(hwnd), REFRESH_TIMER, REFRESH_DELAY_MS, None) };
        }
        WM_TIMER if w.0 == BIN_TIMER => {
            // SAFETY: `hwnd` is this live window on its owning UI thread.
            unsafe {
                let _ = KillTimer(Some(hwnd), w.0);
            }
            query_bin_in_background();
        }
        PINS_CHANGED => {
            with_app("apps fijadas", |app| {
                if let Some(watch) = &mut app.pin_watch {
                    watch.arm();
                }
                Ok(())
            });
            // SAFETY: `hwnd` is our window; scheduling the same timer resets it.
            unsafe { SetTimer(Some(hwnd), PINS_TIMER, PINS_DELAY_MS, None) };
        }
        WM_TIMER if w.0 == PINS_TIMER => {
            // SAFETY: `hwnd` is this live window on its owning UI thread.
            unsafe {
                let _ = KillTimer(Some(hwnd), w.0);
            }
            with_app("apps fijadas", |app| {
                app.read_pins();
                Ok(())
            });
        }
        PINS_READ => with_app("apps fijadas", App::apply_pins),
        WM_TIMER if w.0 == UPDATE_TIMER => {
            with_app("actualización", |app| {
                app.update_now();
                Ok(())
            });
        }
        WM_TIMER if w.0 == SWITCHER_TIMER => {
            with_app("Alt+Tab", App::check_task_switcher);
        }
        WM_TIMER if w.0 == FULLSCREEN_TIMER => {
            with_app("pantalla completa", App::update_fullscreen);
        }
        WM_TIMER if w.0 == STAND_IN_TIMER => {
            // SAFETY: `hwnd` is this live window on its owning UI thread.
            unsafe {
                let _ = KillTimer(Some(hwnd), STAND_IN_TIMER);
            }
            with_app("genio", App::ready_stand_in);
        }
        WM_TIMER if w.0 == super::tint::TIMER => {
            // SAFETY: `hwnd` is this live window on its owning UI thread.
            unsafe {
                let _ = KillTimer(Some(hwnd), super::tint::TIMER);
            }
            with_app("color de la barra superior", App::update_bar_tint);
        }
        WM_TIMER if w.0 == SPRING_TIMER => {
            with_app_then("arrastre sobre una app", App::spring_open);
        }
        WM_TIMER if w.0 == MASCOT_TIMER => with_app("mascota", App::mascot_tick),
        super::weather::READY => with_app("datos del clima", App::weather_ready),
        super::weather::LOCATED => with_app("ubicación del clima", App::weather_located),
        super::weather::NETWORK => with_app("red del clima", App::weather_network),
        super::weather::POPUP_EVENT => with_app_then("popup del clima", |app| {
            app.weather_popup_event(HWND(w.0 as *mut _), l.0)
        }),
        super::weather::EVENT => with_app_then("tarjeta del Dock", |app| {
            app.card_event(HWND(l.0 as *mut _), w.0)
        }),
        MEDIA_CHANGED => with_app("multimedia", App::media_changed),
        WM_TIMER if w.0 == MEDIA_GAP_TIMER => {
            unsafe {
                let _ = KillTimer(Some(hwnd), MEDIA_GAP_TIMER);
            }
            with_app("multimedia", App::media_changed);
        }
        WM_TIMER if w.0 == MEDIA_PROGRESS_TIMER => {
            with_app("progreso multimedia", App::dock_media_progress_tick)
        }
        USAGE_CHANGED => with_app("uso de IA", App::usage_changed),
        WM_TIMER if w.0 == USAGE_TIMER => with_app("uso de IA en el dock", App::update_dock_usage),
        WM_TIMER if w.0 == super::DOCK_MONITOR_TIMER => {
            with_app("monitor del dock", App::dock_monitor_tick)
        }
        STATUS_AUDIO_CHANGED => with_app("volumen del dock", App::dock_status_audio_changed),
        STATUS_NETWORK_CHANGED => with_app("red del dock", App::dock_status_network_changed),
        STATUS_REGISTRY_CHANGED => with_app("estado del dock", App::dock_status_registry_changed),
        STATUS_BLUETOOTH_CHANGED => {
            with_app("bluetooth del dock", App::dock_status_bluetooth_changed)
        }
        super::STATUS_ACCESSORIES_CHANGED => with_app("accesorios del dock", |app| {
            app.sync_dock_accessories();
            Ok(())
        }),
        WM_TIMER if w.0 == super::DOCK_ACCESSORIES_TIMER => {
            with_app("accesorios del dock", App::restart_dock_accessories)
        }
        WM_TIMER if w.0 == super::DOCK_NETWORK_TIMER => with_app("red del dock", |app| {
            app.watch_dock_network();
            Ok(())
        }),
        WM_TIMER if w.0 == super::DOCK_NOTICE_TIMER => {
            with_app("aviso de Claude Code en el dock", |app| {
                app.show_claude_notice();
                Ok(())
            })
        }
        WM_TIMER if w.0 == super::DOCK_SHELF_TIMER => {
            with_app("estantería del dock", App::dock_shelf_tick)
        }
        WM_TIMER if w.0 == super::DOCK_QUOTE_TIMER => {
            with_app("frase del dock", App::dock_quote_tick)
        }
        WM_TIMER if w.0 == super::FOCUS_TIMER => with_app("concentración", App::focus_tick),
        crate::shelf::CHANGED => with_app("estantería del dock", App::dock_shelf_changed),
        WM_TIMER if w.0 == super::CLOCK_TIMER => with_app("reloj del Dock", App::clock_tick),
        WM_TIMER if w.0 == super::weather::TIMER => {
            with_app("actualización del clima", App::weather_tick)
        }
        WM_TIMER if w.0 == super::COMPANION_TIMER => {
            with_app("mascota en reposo", App::companion_tick)
        }
        WM_TIMER if w.0 == WELCOME_TIMER => with_app("bienvenida", App::welcome),
        WM_TIMER if w.0 == BREAK_TIMER => with_app("descanso", App::break_tick),
        // Unlocked: maybe the first time today (see `App::welcome`).
        WM_WTSSESSION_CHANGE if w.0 == WTS_SESSION_LOCK as usize => {
            with_app("pausar mascota", |app| {
                app.companion_locked(true);
                app.weather_locked(true);
                app.pause_local_music();
                Ok(())
            });
        }
        WM_WTSSESSION_CHANGE if w.0 == WTS_SESSION_UNLOCK as usize => {
            with_app("desbloqueo", |app| {
                // Re-reserve AppBar work area immediately after unlock even if
                // Explorer has not finished showing/hiding the taskbar yet.
                app.invalidate_appbars();
                app.companion_locked(false);
                app.weather_locked(false);
                app.weather_resumed()?;
                app.arm_welcome();
                Ok(())
            });
            queue_backdrop_recovery(hwnd);
        }
        edge_watch::CHANGED => with_app("borde de pantalla", App::edge_changed),
        WM_TIMER if w.0 == EDGE_TIMER => with_app("mostrar al llegar al borde", App::edge_rested),
        WM_TIMER if w.0 == PREVIEW_TIMER => with_app("selector de ventanas", App::preview_tick),
        WM_TIMER if w.0 == LEAVE_TIMER => {
            // SAFETY: `hwnd` is this live window on its owning UI thread.
            unsafe {
                let _ = KillTimer(Some(hwnd), w.0);
            }
            with_app("salida del ratón", App::recheck_leave);
        }
        WM_TIMER if w.0 == HIDE_TIMER => {
            // SAFETY: Same as above.
            unsafe {
                let _ = KillTimer(Some(hwnd), w.0);
            }
            with_app("ocultación", |app| {
                app.forget_hidden_start();
                app.hide_if_unused()
            });
        }
        WM_TIMER if w.0 == TRIM_TIMER => {
            // SAFETY: `hwnd` is this live window on its owning UI thread.
            unsafe {
                let _ = KillTimer(Some(hwnd), w.0);
            }
            with_app("recorte de memoria", |app| {
                app.trim_if_idle();
                Ok(())
            });
        }
        WM_TIMER if [REFRESH_TIMER, SYNC_TIMER, TASKBAR_TIMER].contains(&w.0) => {
            // SAFETY: `hwnd` is this live window on its owning UI thread.
            unsafe {
                let _ = KillTimer(Some(hwnd), w.0);
            }
            match w.0 {
                REFRESH_TIMER => with_app("recomposición del dock", |app| {
                    app.apply_edge_settings();
                    app.sync_menu_bar_displays();
                    let displays_changed = DISPLAYS_CHANGED.swap(false, Ordering::Relaxed);
                    let host_rebuild = BACKDROP_HOST_REBUILD.swap(false, Ordering::Relaxed);
                    if displays_changed && host_rebuild {
                        app.close_group_view();
                        app.display_apps = super::display_apps::DisplayApps::default();
                        app.recover_dock_backdrops()?;
                    } else if displays_changed {
                        app.rebuild()?;
                        app.refresh_backdrops()?;
                    } else if host_rebuild {
                        app.recover_dock_backdrops()?;
                    } else {
                        app.refresh()?;
                        app.refresh_backdrops()?;
                    }
                    app.update_fullscreen()?;
                    app.power_moment();
                    Ok(())
                }),
                SYNC_TIMER => with_app("lectura de ventanas", App::sync),
                _ => with_app("ocultar la barra de Windows", |app| {
                    app.request_taskbar(true)
                }),
            }
        }
        APPBAR_CALLBACK => with_app("aviso de AppBar", |app| app.on_appbar_notice(w.0)),
        // Once the taskbar is set to auto-hide, the dock strip moves to the
        // screen edge, so reserve and reposition it again.
        TASKBAR_TAKEN => with_app("reserva de espacio", |app| {
            app.taskbar_taken(w.0 != 0, l.0 != 0)
        }),
        0x001E => with_app("horario del clima", App::weather_resumed), // WM_TIMECHANGE
        WM_POWERBROADCAST if w.0 == 4 => {
            // PBT_APMSUSPEND
            with_app("suspender clima", |app| {
                app.weather_suspended(true);
                app.pause_local_music();
                Ok(())
            });
        }
        WM_POWERBROADCAST if w.0 == PBT_APMRESUMEAUTOMATIC => {
            BACKDROP_HOST_REBUILD.store(true, Ordering::Relaxed);
            with_app("reanudar reserva de espacio", |app| {
                app.taskbar_attempts = 0;
                app.weather_suspended(false);
                app.weather_resumed()?;
                app.resume_local_music();
                app.refresh_dock_status_snapshot();
                app.restart_dock_accessories()?;
                // Asleep was a pause; awake may be the first time today.
                app.suspend_companion();
                app.sync_companion();
                app.moments.rested();
                app.arm_welcome();
                Ok(())
            });
            // SAFETY: `hwnd` is this live window on its owning UI thread.
            unsafe {
                SetTimer(Some(hwnd), REFRESH_TIMER, REFRESH_DELAY_MS, None);
                SetTimer(Some(hwnd), TASKBAR_TIMER, TASKBAR_DELAY_MS, None);
            }
            // Timers do not count the time asleep: aim it again by the clock.
            with_app("actualización", |app| {
                app.schedule_update();
                Ok(())
            });
        }
        _ if CONFIG_CHANGED.get() == Some(&msg) => with_app("ajustes", |app| {
            app.reload_config()?;
            if w.0 == muelle_shell::dock_link::PREVIEW_MASCOT {
                app.preview_mascot();
            }
            Ok(())
        }),
        APP_BADGES_CHANGED => with_app("insignias de Windows", |app| app.app_badges_changed()),
        QUIET_CHANGED => with_app("no molestar", |app| {
            if let Some(quiet) = &mut app.quiet {
                quiet.update();
            }
            app.sync_bells()
        }),
        crate::overlays::OVERLAYS_CHANGED => {
            with_app("insignias de apps", |app| {
                app.sync_badge_visuals()?;
                app.render()
            });
        }
        _ if TASKBAR_CREATED.get() == Some(&msg) => {
            // The new taskbar points its overlay calls at itself again.
            crate::overlays::reclaim();
            with_app("Explorer reiniciado", |app| {
                app.taskbar_attempts = 0;
                app.taskbar_owned = false;
                app.sync_live_tray();
                Ok(())
            });
            // SAFETY: `hwnd` is this live window on its owning UI thread.
            unsafe { SetTimer(Some(hwnd), TASKBAR_TIMER, TASKBAR_DELAY_MS, None) };
        }
        // A folder's submenu in the shortcuts folder's menu is about to open.
        WM_INITMENUPOPUP if folder_menu::init_popup(HMENU(w.0 as *mut _)) => {}
        // WM_QUERYENDSESSION: proactively save local playback progress and allow shutdown immediately.
        0x0011 => {
            with_app("guardado previo al apagado", |app| {
                app.save_local_music();
                Ok(())
            });
            return LRESULT(1);
        }
        // WM_ENDSESSION: Windows is shutting down or logging off; flush state and release local audio.
        0x0016 if w.0 != 0 => {
            with_app("apagado de sesión", |app| {
                app.stop_local_music();
                Ok(())
            });
        }
        WM_DESTROY => {
            with_app("cierre del dock", |app| {
                app.stop_local_music();
                Ok(())
            });
            unsafe { PostQuitMessage(0) };
        }
        // A program waits in `ShowWindow` until this returns (`minimize_hook`).
        _ if msg == crate::minimize_hook::message() => {
            with_app("genio", |app| app.on_pre_minimize(w.0 as isize));
        }
        _ if SHELL_HOOK.get() == Some(&msg) => match w.0 {
            // Changing the foreground window does not change the app list; it
            // can only enter or exit full-screen mode.
            HSHELL_WINDOWACTIVATED | HSHELL_RUDEAPPACTIVATED => {
                with_app("ventana activa", App::on_foreground_changed);
            }
            // Terminals and browsers retitle their windows many times a minute.
            // The dock shows no titles, so only a window it does not list yet
            // (an app that declares its identity late) needs a new look.
            // A new title in front may be another tab, with another colour.
            HSHELL_REDRAW if is_tracked(l.0) => {
                if l.0 == tracker::foreground_window() {
                    with_app("color de la barra superior", |app| {
                        app.schedule_bar_tint();
                        Ok(())
                    });
                }
            }
            // The input language indicator of the menu bar and Dock status card.
            HSHELL_LANGUAGE => {
                menu_bar_refresh();
                with_app("idioma del teclado", |app| {
                    app.dock_status_input_changed();
                    Ok(())
                });
            }
            code => {
                if code == HSHELL_FLASH {
                    with_app("aviso de atención", |app| app.on_attention(l.0));
                } else if code == HSHELL_WINDOWCREATED {
                    with_app("ventana creada", |app| {
                        app.note_window_created(l.0);
                        // It may be an AI opening: no need to wait a minute.
                        app.update_dock_usage()
                    });
                } else if code == HSHELL_WINDOWDESTROYED {
                    with_app("ventana cerrada", |app| {
                        app.note_window_destroyed(l.0);
                        app.forget_attention(l.0)
                    });
                }
                // SAFETY: `hwnd` is this live window on its owning UI thread.
                unsafe { SetTimer(Some(hwnd), SYNC_TIMER, SYNC_DELAY_MS, None) };
            }
        },
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod backdrop_tests {
    use super::*;
    use windows::{
        Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, MSG, PM_REMOVE, PeekMessageW, WS_EX_TOOLWINDOW,
            WS_POPUP,
        },
        core::w,
    };

    struct Window(HWND);
    impl Drop for Window {
        fn drop(&mut self) {
            // SAFETY: Only this test's hidden window is destroyed.
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }

    #[test]
    #[ignore = "Native event queue regression; hidden test window, no desktop changes"]
    fn wallpaper_notifications_coalesce_and_can_be_posted_again() -> Result<()> {
        // SAFETY: A hidden STATIC window owned solely by this test thread.
        let window = Window(unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("Muelle backdrop regression"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )?
        });
        queue_backdrop_refresh(HWND::default());
        assert!(!BACKDROP_PENDING.load(Ordering::Relaxed));
        queue_backdrop_refresh(HWND(std::ptr::dangling_mut())); // Failed posts must not latch.
        assert!(!BACKDROP_PENDING.load(Ordering::Relaxed));
        for _ in 0..8 {
            queue_backdrop_refresh(window.0);
        }
        let mut message = MSG::default();
        // SAFETY: Only payload-free notifications on the test-owned window.
        unsafe {
            assert!(
                PeekMessageW(
                    &mut message,
                    Some(window.0),
                    BACKDROP_REFRESH,
                    BACKDROP_REFRESH,
                    PM_REMOVE
                )
                .as_bool()
            );
            assert!(
                !PeekMessageW(
                    &mut message,
                    Some(window.0),
                    BACKDROP_REFRESH,
                    BACKDROP_REFRESH,
                    PM_REMOVE
                )
                .as_bool()
            );
            // No App lives on this test thread; this acknowledges the event
            // without touching the real desktop or constructing its UI.
            wndproc(window.0, BACKDROP_REFRESH, WPARAM(0), LPARAM(0));
            queue_backdrop_refresh(window.0);
            assert!(
                PeekMessageW(
                    &mut message,
                    Some(window.0),
                    BACKDROP_REFRESH,
                    BACKDROP_REFRESH,
                    PM_REMOVE
                )
                .as_bool()
            );
            wndproc(window.0, BACKDROP_REFRESH, WPARAM(0), LPARAM(0));
        }
        assert!(!BACKDROP_PENDING.load(Ordering::Relaxed));
        Ok(())
    }
}
