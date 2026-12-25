//! Startup, shutdown, taskbar takeover, updates and the message loop.

use std::{
    collections::HashMap,
    env,
    sync::atomic::Ordering,
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use muelle_core::{attention::Attention, spring::Spring};
use muelle_shell::{
    appbar::AppBar,
    power, power_mode,
    recycle_bin::BinWatch,
    status,
    system::downloads_folder,
    taskbar,
    tracker::{self, WindowTracker},
};
use windows::{
    UI::Composition::Desktop::DesktopWindowTarget,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Dwm::DwmFlush,
        System::{
            Console::{CTRL_C_EVENT, SetConsoleCtrlHandler},
            LibraryLoader::GetModuleHandleW,
            Ole::{IDropTarget, OleInitialize, OleUninitialize, RegisterDragDrop, RevokeDragDrop},
            RemoteDesktop::{
                NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
                WTSUnRegisterSessionNotification,
            },
            WinRT::Composition::ICompositorDesktopInterop,
        },
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_MENU, VK_TAB},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
                EVENT_OBJECT_CLOAKED, EVENT_OBJECT_CREATE, EVENT_OBJECT_LOCATIONCHANGE,
                EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MOVESIZEEND,
                FindWindowW, GetMessageW, IDC_ARROW, KillTimer, LoadCursorW, MSG, PM_REMOVE,
                PeekMessageW, PostMessageW, RegisterClassW, RegisterShellHookWindow,
                RegisterWindowMessageW, SetTimer, TranslateMessage, WINDOW_EX_STYLE,
                WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_CLOSE, WM_QUIT, WNDCLASSW,
                WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
                WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
            },
        },
    },
    core::{BOOL, Interface, w},
};

use crate::{assets::Visuals, drop::DropTarget, gfx::Gfx, strings, thumbnails::Thumbnails};

use super::{
    APP, APPBAR_CALLBACK, ASSETS_READY, App, BIN_CHANGED, CLOAK_HOOK, CONFIG_CHANGED, DROP_WINDOW,
    FOREGROUND_HOOK, GUARD_READY_WAIT, HOVER_OMEGA, LAST_FRONT, LAUNCH_BOUNCE_LIMIT, LOCATION_HOOK,
    MAIN_WINDOW, MAX_SNAPSHOTS, MENU_BAR_START, MINIMIZE_HOOK, MOVESIZE_HOOK, Outside,
    PINS_CHANGED, PreviewOrder, SHELL_HOOK, SHOW_HOOK, SYNC_DELAY_MS, SYNC_TIMER, TASKBAR_CREATED,
    TASKBAR_DELAY_MS, TASKBAR_MAX_ATTEMPTS, TASKBAR_PREFS_CHANGED, TASKBAR_TAKEN, TASKBAR_TIMER,
    UPDATE_AFTER_START, UPDATE_EVERY, UPDATE_RETRY, UPDATE_TIMER, VISUAL_WINDOW_CLASS,
    WINDOW_CLASS,
    events::{on_win_event, wndproc},
    feedback::query_bin_in_background,
    millis,
    preferences::{load_config, roster_from},
    with_app, with_app_then,
};

pub fn request_quit() {
    // SAFETY: Searches for the window and posts a message with no associated data.
    unsafe {
        if let Ok(hwnd) = FindWindowW(WINDOW_CLASS, None) {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

pub(super) unsafe extern "system" fn on_console_ctrl(event: u32) -> BOOL {
    let hwnd = MAIN_WINDOW.load(Ordering::Relaxed);
    if event == CTRL_C_EVENT && hwnd != 0 {
        // SAFETY: Only a message is sent; if the window no longer exists, the call has no effect.
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        return true.into();
    }
    false.into()
}

pub(super) fn main_window() -> HWND {
    HWND(MAIN_WINDOW.load(Ordering::Relaxed) as *mut _)
}

unsafe extern "system" fn visual_window_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    // SAFETY: Forwards messages for the click-through visual surface to Win32 default handling.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

/// Creates a fresh click-through composition HWND and binds its host backdrop
/// BEFORE attaching `DesktopWindowTarget`. Safe on both Windows 11 and
/// Windows 10 (1903+), where `SetWindowCompositionAttribute` must only run on
/// a brand-new window that has never had a composition target attached.
pub(super) fn create_visual_surface(
    gfx: &Gfx,
    recovery: bool,
) -> Result<(HWND, DesktopWindowTarget)> {
    // SAFETY: Standard Win32 class registration and window creation on the UI
    // thread; on target failure, the new window is destroyed before returning.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        // Registering an already-registered class fails harmlessly.
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(visual_window_proc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: VISUAL_WINDOW_CLASS,
            ..Default::default()
        });
        let style = WS_EX_NOREDIRECTIONBITMAP
            | WS_EX_TOPMOST
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE
            | WS_EX_LAYERED
            | WS_EX_TRANSPARENT;
        let visual = CreateWindowExW(
            style,
            VISUAL_WINDOW_CLASS,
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
        // Without this, the system backdrop brush appears black. Windows 11
        // uses `DWMWA_USE_HOSTBACKDROPBRUSH`; Windows 10 (1903+) uses
        // `SetWindowCompositionAttribute`. Failures fall back to solid glass
        // via `system::transparency_enabled`, so the return value is ignored.
        let _ = if recovery {
            muelle_shell::system::enable_host_backdrop_for_recovery(visual.0 as isize)
        } else {
            muelle_shell::system::enable_host_backdrop(visual.0 as isize)
        };
        muelle_shell::system::set_window_transitions(visual.0 as isize, false);
        let target = match gfx
            .compositor
            .cast::<ICompositorDesktopInterop>()?
            .CreateDesktopWindowTarget(visual, true)
        {
            Ok(target) => target,
            Err(error) => {
                let _ = DestroyWindow(visual);
                return Err(error.into());
            }
        };
        Ok((visual, target))
    }
}

/// `true` if the dock already lists the window `hwnd`.
pub(super) fn is_tracked(hwnd: isize) -> bool {
    APP.with(|cell| {
        cell.try_borrow().is_ok_and(|app| {
            app.as_ref()
                .is_some_and(|app| app.windows.iter().any(|window| window.hwnd == hwnd))
        })
    })
}

pub(super) fn is_animating() -> bool {
    APP.with_borrow(|app| app.as_ref().is_some_and(App::is_animating))
}

/// Main loop. Sleeps while idle (0% CPU) and advances one frame per display
/// refresh while an animation is running.
///
/// Outside animations, the thread uses EcoQoS because remaining work (window
/// tracking and recomposition) is not time-sensitive.
pub(super) fn message_loop() {
    let mut msg = MSG::default();
    let mut was_animating = None;
    unsafe {
        loop {
            let animating = is_animating();
            if was_animating != Some(animating) {
                power::set_thread_efficiency(!animating);
                if was_animating == Some(true) {
                    with_app("recorte de memoria", |app| {
                        app.schedule_trim();
                        Ok(())
                    });
                }
                was_animating = Some(animating);
            }
            if animating {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        return;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                with_app_then("animación", App::tick);
                // Wait for the next refresh to pace animation without timers.
                let _ = DwmFlush();
            } else {
                let status = GetMessageW(&mut msg, None, 0, 0);
                if status.0 <= 0 {
                    if status.0 < 0 {
                        eprintln!("muelle: error al leer la cola de mensajes de Windows");
                    }
                    return;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

pub fn run() -> Result<()> {
    let startup = Instant::now();
    muelle_shell::log::line(concat!("inicio, versión ", env!("CARGO_PKG_VERSION")));
    // Coarse, asynchronous checkpoints run only at startup. Native failures
    // need a last-known phase; Rust error handling cannot catch an access violation.
    muelle_shell::log::line("inicio: gráficos y compositor");
    let gfx = Gfx::new()?.with_error_handler(crate::recovery::graphics_error);
    muelle_shell::log::line("inicio: ventanas y destino de composición");
    // SAFETY: The thread is already a single-threaded COM apartment (see
    // `main`); OLE adds drag and drop on top of it and is released at the end.
    unsafe { OleInitialize(None).context("inicio: inicializar OLE")? };
    power_mode::restore_saver();
    // Copies left on the shelf by a dock that did not quit cleanly.
    crate::shelf::reset();

    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WINDOW_CLASS;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class,
            ..Default::default()
        });

        let base = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let input = CreateWindowExW(
            base | WINDOW_EX_STYLE::default(),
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
        let (visual, target) = create_visual_surface(&gfx, false)?;

        muelle_shell::log::line("inicio: configuración y servicios de Windows");
        muelle_config::migrate_legacy_folder();
        let config = load_config();
        strings::set_language(config.language);
        crate::appearance::set(config.appearance);
        crate::appearance::set_menu_bar(config.menu_bar_appearance);
        let roster = roster_from(&config);
        let auto_hide = config.auto_hide;
        let slide_omega = config.dock_auto_hide_speed.omega();
        // Resolve before the first composition, so a fixed secondary display
        // never flashes the Dock on the primary during startup.
        let dock_display = config
            .dock_monitor
            .as_deref()
            .and_then(|id| {
                let displays = muelle_shell::system::displays::connected();
                muelle_shell::system::displays::selected(&displays, id)
                    .or_else(muelle_shell::system::primary_monitor)
            })
            .map(|monitor| monitor.screen);
        let mut app = App {
            visual,
            owns_visual: true,
            input,
            gfx,
            target,
            appbar: AppBar::register(input, APPBAR_CALLBACK),
            taskbar_worker: None,
            taskbar_retry: false,
            taskbar_attempts: 0,
            taskbar_owned: false,
            taskbar_repaired: None,
            edge_free: false,
            fullscreen: false,
            behind_lock_screen: false,
            smart_hidden: false,
            peek_until: None,
            moving_since: None,
            roster,
            tracker: WindowTracker::default(),
            windows: Vec::new(),
            display_apps: crate::app::display_apps::DisplayApps::default(),
            preview_order: PreviewOrder::default(),
            last_rects: HashMap::new(),
            entries: Vec::new(),
            icons: Visuals::new(input, ASSETS_READY)?,
            downloads: downloads_folder(),
            bin_full: false,
            _bin_watch: BinWatch::register(input, BIN_CHANGED),
            _saver_watch: power::SaverWatch::new(input.0 as isize),
            pin_watch: muelle_shell::pins::watch(input.0 as isize, PINS_CHANGED),
            badge_watch: status::watch_taskbar_settings(input.0 as isize, TASKBAR_PREFS_CHANGED),
            attention: Attention::default(),
            attention_enabled: status::taskbar_badges_enabled(),
            app_badges: None,
            quiet: None,
            badge_counts: HashMap::new(),
            assets: HashMap::new(),
            assets_for: None,
            tiles_for: None,
            glyphs: HashMap::new(),
            placeholder: None,
            remove_label: None,
            config,
            slide: Spring::at(if auto_hide { 1.0 } else { 0.0 }, slide_omega),
            press: None,
            drag: None,
            incoming: Vec::new(),
            incoming_pin: None,
            incoming_folder: None,
            drag_over: false,
            spring: None,
            spring_opened_group: false,
            switching: false,
            switch_started: Instant::now(),
            switch_ended: None,
            launched: Instant::now(),
            update_tried: None,
            follow: None,
            pointed: false,
            pending_drop: None,
            pending_created: Vec::new(),
            bounces: HashMap::new(),
            minimized: Vec::new(),
            thumbnails: Thumbnails::new(visual),
            flights: Vec::new(),
            snapshots: Vec::new(),
            menubar: None,
            dock_mirrors: Vec::new(),
            desktop_corner: None,
            edge_watch: None,
            dock_display,
            display_ids: Vec::new(),
            followed_display: None,
            names: HashMap::new(),
            calmed: Vec::new(),
            started: false,
            stage: None,
            backdrop_startup: super::backdrops::StartupRecovery::default(),
            recent_dedup: super::recent_dedup::RecentDedup::default(),
            hovering: false,
            hovered: None,
            preview_candidate: None,
            preview: None,
            group_view: None,
            group_was_open: None,
            folder_stack: None,
            folder_stack_was_open: None,
            ghost: None,
            menu_open: false,
            start_open: false,
            win_key: None,
            mascot: None,
            companion: super::companion::State::default(),
            weather: super::weather::State::default(),
            clock: super::clock::State::default(),
            dock_media: super::dock_media::State::default(),
            dock_usage: super::dock_usage::State::default(),
            dock_shelf: super::dock_shelf::State::default(),
            dock_quote: super::dock_quote::State::default(),
            focus: None,
            dock_moments: super::dock_moments::State::default(),
            postcards: super::postcards::State::default(),
            popup_screen: None,
            dock_monitor: super::dock_monitor::State::default(),
            dock_status: super::dock_status::State::default(),
            // Initial registration notifications establish the baseline after
            // the queue starts, without playing a startup charging/saver act.
            power_seen: None,
            charging_shown: None,
            moments: crate::moments::Moments::default(),
            welcome_tries: 0,
            cursor: 0.0,
            amount: Spring::at(0.0, HOVER_OMEGA),
            last_frame: Instant::now(),
        };
        let _ = TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        let _ = CONFIG_CHANGED.set(RegisterWindowMessageW(
            muelle_shell::dock_link::CONFIG_CHANGED,
        ));
        MAIN_WINDOW.store(input.0 as isize, Ordering::Relaxed);
        // The dock inherits the "ignore Ctrl+C" attribute from its parent
        // (some tools enable it), so clear it to ensure Ctrl+C is handled.
        let _ = SetConsoleCtrlHandler(None, false);
        let _ = SetConsoleCtrlHandler(Some(on_console_ctrl), true);

        // Replace any broken `shell:AppsFolder\Microsoft.Windows.Explorer` pin
        // imported before File Explorer was excluded from targetless shortcuts.
        app.migrate_legacy_explorer_pin();
        muelle_shell::log::line("inicio: composición inicial del Dock");
        app.sync().context("inicio: componer el Dock")?;
        // `sync` recomposes only when the list changes; run it unconditionally at startup.
        if app.stage.is_none() {
            app.refresh()?;
        }
        // Hide the Windows taskbar as soon as the dock exists, in the
        // background: it is a synchronous Explorer call (50-500 ms, longer
        // while Explorer itself starts at sign-in).
        app.request_taskbar(false)
            .context("inicio: ocultar la barra de Windows")?;
        // The menu bar waits until the dock's first frame is on screen. It
        // takes ~150 ms warm, but 2-5 s at sign-in while Explorer starts (its
        // strip is reserved through Explorer), and composition cannot show
        // anything until the message loop runs. See `start_menu_bar`.
        if let Err(error) = app.on_commit(MENU_BAR_START) {
            muelle_shell::log::line(&format!("inicio: primer fotograma del Dock: {error:#}"));
            app.start_menu_bar()?;
        }

        // The shell notifies this window when a window is created, closed,
        // activated, or requests attention.
        muelle_shell::log::line("inicio: eventos y arrastrar/soltar");
        let _ = SHELL_HOOK.set(RegisterWindowMessageW(w!("SHELLHOOK")));
        RegisterShellHookWindow(input)
            .ok()
            .context("inicio: registrar eventos del shell")?;
        // Delivered through this thread's message loop; no code runs in other processes.
        let minimize_hook = SetWinEventHook(
            EVENT_SYSTEM_MINIMIZESTART,
            EVENT_SYSTEM_MINIMIZEEND,
            None,
            Some(on_win_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        MINIMIZE_HOOK.store(minimize_hook.0 as isize, Ordering::Relaxed);
        // Switching virtual desktops hides (cloaks) the windows of the one
        // left and shows those of the one entered, and no shell hook says so.
        let cloak_hook = SetWinEventHook(
            EVENT_OBJECT_CLOAKED,
            EVENT_OBJECT_UNCLOAKED,
            None,
            Some(on_win_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        CLOAK_HOOK.store(cloak_hook.0 as isize, Ordering::Relaxed);
        // Alt+Tab: the switcher coming to the front. One event per window
        // switch, so it costs nothing while the user works in one app.
        let foreground_hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_win_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        FOREGROUND_HOOK.store(foreground_hook.0 as isize, Ordering::Relaxed);
        let location_hook = SetWinEventHook(
            EVENT_OBJECT_LOCATIONCHANGE,
            EVENT_OBJECT_LOCATIONCHANGE,
            None,
            Some(on_win_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        LOCATION_HOOK.store(location_hook.0 as isize, Ordering::Relaxed);
        let movesize_hook = SetWinEventHook(
            EVENT_SYSTEM_MOVESIZEEND,
            EVENT_SYSTEM_MOVESIZEEND,
            None,
            Some(on_win_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        MOVESIZE_HOOK.store(movesize_hook.0 as isize, Ordering::Relaxed);
        // The hidden-icons flyout as soon as Windows creates or shows it,
        // before it draws at the bottom of the screen (see
        // `launcher::follow_hidden_icons`), and EVENT_OBJECT_DESTROY, for
        // the apps that quit from the notification area. The range
        // runs to EVENT_OBJECT_NAMECHANGE: Explorer reuses its tooltip
        // window across hovers, changing its text (and place) without a
        // fresh SHOW (issue #258).
        let show_hook = SetWinEventHook(
            EVENT_OBJECT_CREATE,
            EVENT_OBJECT_NAMECHANGE,
            None,
            Some(on_win_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        SHOW_HOOK.store(show_hook.0 as isize, Ordering::Relaxed);
        LAST_FRONT.store(tracker::foreground_window(), Ordering::Relaxed);
        let target: IDropTarget = DropTarget.into();
        RegisterDragDrop(input, &target).context("inicio: registrar arrastrar/soltar")?;
        DROP_WINDOW.store(input.0 as isize, Ordering::Relaxed);

        app.schedule_backdrop_recovery();
        app.schedule_update();
        crate::search_worker::launch(app.config.search.enabled);
        app.sync_break_timer();
        app.sync_taskband();
        app.sync_desktop_corner();
        // The day's greeting, or a new version's celebration; and again
        // after an unlock (see `on_session_change`).
        app.arm_welcome();
        // Pins and unpins made on the Windows taskbar, and apps uninstalled,
        // while Muelle was closed.
        app.read_pins();
        let _ = WTSRegisterSessionNotification(input, NOTIFY_FOR_THIS_SESSION);
        APP.set(Some(app));
    }

    query_bin_in_background();

    muelle_shell::log::line(&format!(
        "interfaz inicializada en {} ms desde app::run; comienza el bucle de mensajes",
        startup.elapsed().as_millis()
    ));
    message_loop();
    APP.with_borrow_mut(|app| {
        if let Some(app) = app {
            app.menubar = None;
        }
    });
    power_mode::restore_saver();
    muelle_shell::screen::release_capture_cache();
    // The taskbar's overlay calls go back to Explorer.
    crate::overlays::stop();
    // SAFETY: The drop target was registered on this window in this thread.
    unsafe {
        let _ = RevokeDragDrop(HWND(DROP_WINDOW.load(Ordering::Relaxed) as *mut _));
        let _ =
            WTSUnRegisterSessionNotification(HWND(DROP_WINDOW.load(Ordering::Relaxed) as *mut _));
        for hook in [
            &MINIMIZE_HOOK,
            &CLOAK_HOOK,
            &FOREGROUND_HOOK,
            &LOCATION_HOOK,
            &MOVESIZE_HOOK,
            &SHOW_HOOK,
        ] {
            let _ = UnhookWinEvent(HWINEVENTHOOK(hook.load(Ordering::Relaxed) as *mut _));
        }
    }
    // Out of the other programs before the dock is gone.
    crate::minimize_hook::stop();
    // Start opened on another display goes back where Windows keeps it.
    muelle_shell::launcher::restore_start_menu();
    let taking_over = APP.with_borrow_mut(|app| {
        app.as_mut().and_then(|app| {
            app.restore_transitions();
            if app.owns_visual {
                let _ = app.target.SetRoot(None);
                let _ = app.target.Close();
                // SAFETY: `app.visual` is owned by this UI thread.
                unsafe {
                    let _ = DestroyWindow(app.visual);
                }
                app.owns_visual = false;
            }
            app.taskbar_worker.take()
        })
    });
    APP.set(None);
    // The shelf empties when the dock quits.
    crate::shelf::clear();
    // SAFETY: Balances `OleInitialize` above, on the same thread.
    unsafe { OleUninitialize() };
    // Wait for taskbar takeover to finish before restoring it.
    if let Some(worker) = taking_over {
        let _ = worker.join();
    }
    Ok(())
}

impl App {
    /// Aims the update timer at the next look: a day after the last one,
    /// which survives restarts, and never sooner than two minutes after the
    /// dock starts. So the dock wakes for it once a day, not on a schedule.
    pub(super) fn schedule_update(&self) {
        // SAFETY: Timers on our own window; setting one again replaces it.
        unsafe {
            if !self.config.check_updates || !self.config.auto_update {
                let _ = KillTimer(Some(self.input), UPDATE_TIMER);
                return;
            }
            // Also counted from the last try in this session: if the date
            // could not be saved, the registry would call it due again at
            // once, and the dock would start one update after another.
            let since_try = self
                .update_tried
                .map_or(std::time::Duration::ZERO, |tried| {
                    UPDATE_EVERY.saturating_sub(tried.elapsed())
                });
            let wait = muelle_shell::updates::due_in(UPDATE_EVERY)
                .max(UPDATE_AFTER_START.saturating_sub(self.launched.elapsed()))
                .max(since_try);
            SetTimer(Some(self.input), UPDATE_TIMER, millis(wait), None);
        }
    }

    /// Starts the background update: Settings without a window, which does
    /// the network part and exits when there is nothing to install. The
    /// dock itself never touches the network.
    pub(super) fn update_now(&mut self) {
        // SAFETY: Our own timer.
        unsafe {
            let _ = KillTimer(Some(self.input), UPDATE_TIMER);
        }
        if !self.config.check_updates || !self.config.auto_update {
            return;
        }
        // Installing restarts the dock: not in the middle of a game.
        if self.fullscreen {
            // SAFETY: Our own timer.
            unsafe { SetTimer(Some(self.input), UPDATE_TIMER, millis(UPDATE_RETRY), None) };
            return;
        }
        // Recorded first: whatever happens, the next look is tomorrow.
        muelle_shell::updates::mark_checked();
        self.update_tried = Some(Instant::now());
        self.schedule_update();
        let settings = env::current_exe()
            .ok()
            .map(|exe| exe.with_file_name("muelle-settings.exe"))
            .filter(|path| path.exists());
        if let Some(settings) = settings
            && let Err(error) = std::process::Command::new(settings).arg("--update").spawn()
        {
            eprintln!("muelle: actualización: {error}");
        }
    }

    pub(super) fn tick(&mut self) -> Result<Option<Outside>> {
        let now = Instant::now();
        let flying = self.flights.len();
        let gfx = &self.gfx;
        let snapshots = &mut self.snapshots;
        let mut restore = None;
        let foreground = tracker::foreground_window();
        // The Alt+Tab switcher can briefly have no foreground HWND. Cancel
        // before a deferred restore gets a chance to fight the keyboard.
        let switching = unsafe {
            GetAsyncKeyState(i32::from(VK_MENU.0)) < 0 && GetAsyncKeyState(i32::from(VK_TAB.0)) < 0
        };
        self.flights.retain_mut(|flight| {
            if switching || !flight.is_current(foreground) {
                return false;
            }
            let going = flight.step(gfx, now);
            if flight.take_restore(!going) {
                // Re-assert disabled DWM transitions immediately before handing
                // back to the real window so apps that reset the attribute
                // (e.g. Firefox) do not play Windows' restore zoom over genie.
                muelle_shell::system::set_window_transitions(flight.hwnd, false);
                restore = Some(flight.hwnd);
            }
            if !going && let Some(snapshot) = flight.take_snapshot_for_restore() {
                if snapshots.len() >= MAX_SNAPSHOTS {
                    snapshots.remove(0);
                }
                snapshots.push((flight.hwnd, snapshot));
            }
            going
        });
        if self.flights.len() != flying {
            // Confirm the windows really are minimized, or restored.
            // SAFETY: Timer on our own window.
            unsafe { SetTimer(Some(self.input), SYNC_TIMER, SYNC_DELAY_MS, None) };
        }
        let dt = now.duration_since(self.last_frame).as_secs_f32();
        self.amount.step(dt);
        self.slide.step(dt);
        self.step_dock_mirrors(dt);
        self.last_frame = now;
        if self
            .moving_since
            .is_some_and(|since| since.elapsed() >= super::DOCK_MOVED_LIMIT)
        {
            self.set_moving(false);
        }

        self.bounces.retain(|_, bounce| {
            let elapsed = now.duration_since(bounce.start).as_secs_f32();
            let until = bounce.until.unwrap_or(LAUNCH_BOUNCE_LIMIT);
            elapsed < until
        });
        self.render()?;
        Ok(restore.map(|hwnd| Outside::Activate(vec![hwnd])))
    }

    /// Startup's last step, once the dock's first frame is on screen: the
    /// menu bar, which talks to Explorer and can wait on it at sign-in.
    pub(super) fn start_menu_bar(&mut self) -> Result<()> {
        let started = Instant::now();
        self.apply_menu_bar_setting();
        self.watch_win_key();
        // A dock that ended without exiting may have left Start's window on
        // another display.
        muelle_shell::launcher::restore_start_menu();
        // Otherwise the bar shows no app name until the user switches windows.
        if let Err(error) = self.update_menu_bar_app() {
            eprintln!("muelle: barra superior: {error:#}");
        }
        // Otherwise no bar is dimmed until the user switches windows.
        if self.config.menu_bar_dim_inactive {
            self.follow_focus();
            if let Err(error) = self.update_fullscreen() {
                eprintln!("muelle: atenuar la barra de otras pantallas: {error:#}");
            }
        }
        muelle_shell::log::line(&format!(
            "inicio: barra superior lista en {} ms, tras el primer fotograma del Dock",
            started.elapsed().as_millis()
        ));
        Ok(())
    }

    /// Explorer can block on taking over the taskbar, especially after it
    /// restarts. Coalesce notifications while the worker owns that request.
    pub(super) fn request_taskbar(&mut self, rebuild: bool) -> Result<()> {
        if rebuild && self.taskbar_owned {
            self.taskbar_owned = false;
            self.sync_live_tray();
        }
        if self.taskbar_worker.is_some() {
            self.taskbar_retry |= rebuild;
            return Ok(());
        }
        let window = self.input.0 as isize;
        self.taskbar_attempts = self.taskbar_attempts.saturating_add(1);
        self.taskbar_worker = Some(thread::Builder::new().name("muelle-taskbar".into()).spawn(
            move || {
                // Only with the guard watching, which gives the taskbar back
                // if the dock dies. At sign-in it may still be starting.
                let hidden = crate::guard::wait_ready(GUARD_READY_WAIT) && taskbar::take_over();
                // SAFETY: Only a message with scalar data is sent to our UI.
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(window as *mut _)),
                        TASKBAR_TAKEN,
                        WPARAM(usize::from(rebuild)),
                        LPARAM(isize::from(hidden)),
                    );
                }
            },
        )?);
        Ok(())
    }

    /// A taskbar shows although the dock hides them all (issue #230): Explorer
    /// drew it again, or finished starting after the retries ran out, as on a
    /// slow Windows 10 sign-in. Hides it at once, with a new set of retries.
    /// A taskbar sliding in reports many moves: one request per retry delay.
    pub(super) fn repair_taskbar(&mut self) -> Result<()> {
        let now = Instant::now();
        let recent = self.taskbar_repaired.is_some_and(|at| {
            now.duration_since(at) < Duration::from_millis(TASKBAR_DELAY_MS.into())
        });
        if self.taskbar_worker.is_some() || recent {
            return Ok(());
        }
        self.taskbar_repaired = Some(now);
        self.taskbar_attempts = 0;
        muelle_shell::log::line("barra de Windows visible de nuevo; se vuelve a ocultar");
        self.request_taskbar(false)
    }

    pub(super) fn taskbar_taken(&mut self, rebuild: bool, hidden: bool) -> Result<()> {
        // The worker has finished its Explorer call and posted this reply.
        self.taskbar_worker = None;
        self.taskbar_owned = hidden;
        if std::mem::take(&mut self.taskbar_retry) {
            return self.request_taskbar(true);
        }
        if !hidden {
            self.sync_live_tray();
            // Explorer is still starting or recreated its taskbar during our
            // request. Retry briefly without blocking the UI or polling forever.
            if self.taskbar_attempts < TASKBAR_MAX_ATTEMPTS {
                unsafe {
                    SetTimer(Some(self.input), TASKBAR_TIMER, TASKBAR_DELAY_MS, None);
                }
            } else {
                muelle_shell::log::line(
                    "barra de Windows pendiente tras 50 intentos; se reintentará en cuanto se muestre, al reiniciarse Explorer o al reanudar Windows",
                );
                // Beside the taskbar, then, rather than under maximized windows.
                if !std::mem::replace(&mut self.edge_free, true) {
                    self.stage = None;
                    return self.refresh();
                }
            }
            return Ok(());
        }
        self.taskbar_attempts = 0;
        self.edge_free = true;
        // The taskbar may have had the focus while it showed, as Windows gives
        // it at sign-in: it is invisible now, so the focus leaves it (#48).
        self.leave_hidden_taskbar()?;
        if rebuild {
            self.appbar = None;
            self.appbar = AppBar::register(self.input, APPBAR_CALLBACK);
            self.menubar = None;
            self.apply_menu_bar_setting();
            return self.recover_dock_backdrops();
        } else {
            self.sync_live_tray();
        }
        self.stage = None;
        self.refresh()
    }

    /// Forces the primary dock and all display mirrors to re-reserve their
    /// AppBar strips on the next layout pass.
    pub(super) fn invalidate_appbars(&mut self) {
        if let Some(appbar) = &mut self.appbar {
            appbar.invalidate();
        }
        for mirror in &mut self.dock_mirrors {
            if let Some(appbar) = &mut mirror.appbar {
                appbar.invalidate();
            }
        }
    }

    pub(super) fn is_animating(&self) -> bool {
        !self.amount.is_settled()
            || !self.slide.is_settled()
            || self
                .stage
                .as_ref()
                .is_some_and(|stage| stage.reorder.is_some())
            || !self.bounces.is_empty()
            || !self.flights.is_empty()
            || self.moving_since.is_some()
            || self.dock_mirrors_animating()
    }
}
