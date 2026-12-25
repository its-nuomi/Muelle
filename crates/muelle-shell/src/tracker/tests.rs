use windows::Win32::{
    Graphics::Gdi::ClientToScreen,
    UI::WindowsAndMessaging::{GetClientRect, WS_MAXIMIZE},
};

use super::fullscreen::{
    fills_screen, fullscreen_owner_chain, intersects, is_lock_app, is_shell_overlay_host,
};
use super::*;

#[test]
fn a_running_program_is_found_by_its_full_path() -> std::io::Result<()> {
    let this = normalize_id(&std::env::current_exe()?.to_string_lossy());
    assert!(is_running(&this));
    // Same file name, another folder: not the same program.
    let elsewhere = format!(
        "c:\\no-such-folder\\{}",
        this.rsplit('\\').next().unwrap_or_default()
    );
    assert!(!is_running(&elsewhere));
    assert!(!is_running(
        "shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
    ));
    Ok(())
}

/// Read-only: lists the desktop's windows as the dock does, with other
/// workspaces shown, which also lets in what the shell only cloaks.
#[test]
#[ignore = "reads the live desktop's windows; needs Windows' input host running"]
fn native_windows_own_input_host_is_never_an_app() {
    let listed = WindowTracker::default().list_with_workspaces(true);
    for window in listed {
        let mut pid = 0u32;
        // SAFETY: Read-only query; a closed window just leaves `pid` 0.
        unsafe { GetWindowThreadProcessId(HWND(window.hwnd as *mut _), Some(&mut pid)) };
        let image = process_image(pid).unwrap_or_default();
        assert!(!is_shell_overlay_host(&image), "listed {image}");
    }
}

#[test]
fn only_windows_under_the_menu_bar_drop_below_it() {
    let rect = |left, top, right, bottom| RECT {
        left,
        top,
        right,
        bottom,
    };
    let bar = rect(0, 0, 1920, 35);
    // A popup opened at the top of the screen (issue #53).
    assert_eq!(drop_below(rect(300, 0, 900, 700), bar), Some(35));
    // Partly under it, or above the screen.
    assert_eq!(drop_below(rect(300, 20, 900, 700), bar), Some(15));
    assert_eq!(drop_below(rect(300, -40, 900, 700), bar), Some(75));
    // Already below the bar, touching it, or on another monitor.
    assert_eq!(drop_below(rect(300, 35, 900, 700), bar), None);
    assert_eq!(drop_below(rect(300, 200, 900, 700), bar), None);
    assert_eq!(drop_below(rect(2000, 0, 2600, 700), bar), None);
}

#[test]
fn workspace_cloaking_is_opt_in_without_exposing_app_or_inherited_cloaks() {
    use windows::Win32::Graphics::Dwm::{DWM_CLOAKED_APP, DWM_CLOAKED_INHERITED};

    assert!(workspace_cloak_allowed(0, false));
    assert!(workspace_cloak_allowed(0, true));
    assert!(!workspace_cloak_allowed(DWM_CLOAKED_SHELL, false));
    assert!(workspace_cloak_allowed(DWM_CLOAKED_SHELL, true));
    for flags in [
        DWM_CLOAKED_APP,
        DWM_CLOAKED_INHERITED,
        DWM_CLOAKED_SHELL | DWM_CLOAKED_APP,
        DWM_CLOAKED_SHELL | DWM_CLOAKED_INHERITED,
        8,
    ] {
        assert!(!workspace_cloak_allowed(flags, false), "flags={flags}");
        assert!(!workspace_cloak_allowed(flags, true), "flags={flags}");
    }
}

#[test]
fn uwp_ghost_windows_are_excluded_while_live_workspace_windows_remain() {
    // Detached/closed UWP CoreWindows and shell overlay hosts are never tracked.
    assert!(is_shell_ghost_window(CORE_WINDOW_CLASS, 0, false));
    assert!(is_shell_ghost_window(
        CORE_WINDOW_CLASS,
        DWM_CLOAKED_SHELL,
        false
    ));

    // Closed/suspended/prelaunched ApplicationFrameWindows lack a hosted CoreWindow.
    assert!(is_shell_ghost_window(
        FRAME_HOST_CLASS,
        DWM_CLOAKED_SHELL,
        false
    ));

    // Live UWP apps on another virtual desktop or tiling WM still host their CoreWindow.
    assert!(!is_shell_ghost_window(
        FRAME_HOST_CLASS,
        DWM_CLOAKED_SHELL,
        true
    ));
    // Uncloaked ApplicationFrameWindows stay tracked even while attaching.
    assert!(!is_shell_ghost_window(FRAME_HOST_CLASS, 0, false));

    // Regular Win32 / Electron / browser windows on other workspaces stay tracked.
    assert!(!is_shell_ghost_window(
        "Chrome_WidgetWin_1",
        DWM_CLOAKED_SHELL,
        false
    ));
}

#[test]
fn fullscreen_geometry_should_follow_content_instead_of_maximized_style()
-> windows::core::Result<()> {
    use windows::{
        Win32::{
            Foundation::LRESULT,
            System::LibraryLoader::GetModuleHandleW,
            UI::WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SW_SHOWNOACTIVATE,
                SWP_FRAMECHANGED, SetWindowLongW, ShowWindow, UnregisterClassW, WM_NCCALCSIZE,
                WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_POPUP,
            },
        },
        core::w,
    };

    // Qt and other custom-frame apps can retain resize/maximize styles
    // while returning the whole window as client area in full-screen mode.
    unsafe extern "system" fn frameless(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if msg == WM_NCCALCSIZE {
            LRESULT(0)
        } else {
            unsafe { DefWindowProcW(hwnd, msg, w, l) }
        }
    }
    struct Fixture(HWND);
    impl Drop for Fixture {
        fn drop(&mut self) {
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }
    let class = w!("MuelleFullscreenGeometryTest");
    // Small virtual displays avoid Windows' maximum tracking-size limit
    // on test machines with smaller monitors or different DPI settings.
    const SCREEN: RECT = RECT {
        left: 0,
        top: 0,
        right: 800,
        bottom: 600,
    };
    // The test's windows stay hidden, never taking focus from the user.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let registered = RegisterClassW(&WNDCLASSW {
            hInstance: instance.into(),
            lpszClassName: class,
            lpfnWndProc: Some(frameless),
            ..Default::default()
        });
        assert_ne!(registered, 0);
        let run = || -> windows::core::Result<()> {
            for screen in [
                SCREEN,
                RECT {
                    left: -800,
                    right: 0,
                    ..SCREEN
                },
            ] {
                for style in [WS_POPUP, WS_POPUP | WS_THICKFRAME | WS_MAXIMIZE] {
                    let window = Fixture(CreateWindowExW(
                        Default::default(),
                        class,
                        w!("Fullscreen fixture"),
                        style & !WS_MAXIMIZE,
                        screen.left,
                        screen.top,
                        800,
                        600,
                        None,
                        None,
                        Some(instance.into()),
                        None,
                    )?);
                    SetWindowPos(
                        window.0,
                        None,
                        screen.left,
                        screen.top,
                        800,
                        600,
                        SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
                    )?;
                    // Preserve the requested full-screen geometry rather than
                    // letting Windows maximize it to this machine's work area.
                    SetWindowLongW(window.0, GWL_STYLE, style.0 as i32);
                    let mut actual = RECT::default();
                    let mut content = RECT::default();
                    let mut origin = POINT::default();
                    GetWindowRect(window.0, &mut actual)?;
                    GetClientRect(window.0, &mut content)?;
                    let _ = ClientToScreen(window.0, &mut origin);
                    assert!(
                        fills_screen(window.0, screen),
                        "full-screen content, style {style:?}, window {actual:?}, client {content:?}, origin {origin:?}, screen {screen:?}"
                    );
                    assert!(
                        !fills_screen(
                            window.0,
                            RECT {
                                left: screen.right,
                                right: screen.right + 800,
                                ..screen
                            }
                        ),
                        "a different display must stay usable"
                    );
                    SetWindowLongW(window.0, GWL_STYLE, (style & !WS_MAXIMIZE).0 as i32);
                    SetWindowPos(
                        window.0,
                        None,
                        screen.left,
                        screen.top,
                        400,
                        300,
                        SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                    )?;
                    SetWindowLongW(window.0, GWL_STYLE, style.0 as i32);
                    assert!(
                        !fills_screen(window.0, screen),
                        "leaving full screen must restore the dock"
                    );
                    if style.0 & WS_MAXIMIZE.0 != 0 {
                        SetWindowLongW(window.0, GWL_STYLE, (style & !WS_MAXIMIZE).0 as i32);
                        SetWindowPos(
                            window.0,
                            None,
                            screen.left - 8,
                            screen.top - 8,
                            816,
                            616,
                            SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                        )?;
                        SetWindowLongW(window.0, GWL_STYLE, style.0 as i32);
                        assert!(
                            !fills_screen(window.0, screen),
                            "a normally maximized custom-frame browser must keep the dock available"
                        );
                    }
                }
                let captioned = Fixture(CreateWindowExW(
                    Default::default(),
                    w!("STATIC"),
                    w!("Captioned fixture"),
                    WS_OVERLAPPEDWINDOW,
                    screen.left,
                    screen.top,
                    800,
                    600,
                    None,
                    None,
                    Some(instance.into()),
                    None,
                )?);
                assert!(
                    !fills_screen(captioned.0, screen),
                    "a captioned screen-sized window is not full screen"
                );
            }
            // Off-screen, non-activating fixtures exercise actual Win32
            // ownership and visibility without covering the user's apps.
            let screen = RECT {
                left: -16000,
                top: -16000,
                right: -15200,
                bottom: -15400,
            };
            let owner = Fixture(CreateWindowExW(
                WS_EX_NOACTIVATE,
                class,
                w!("Fullscreen owner"),
                WS_POPUP,
                screen.left,
                screen.top,
                800,
                600,
                None,
                None,
                Some(instance.into()),
                None,
            )?);
            let controls = Fixture(CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                class,
                w!("Playback controls"),
                WS_POPUP,
                screen.left,
                screen.bottom - 50,
                300,
                50,
                Some(owner.0),
                None,
                Some(instance.into()),
                None,
            )?);
            let _ = ShowWindow(owner.0, SW_SHOWNOACTIVATE);
            let _ = ShowWindow(controls.0, SW_SHOWNOACTIVATE);
            assert!(
                fullscreen_owner_chain(controls.0, screen),
                "playback controls must preserve their owner's fullscreen state"
            );
            SetWindowPos(
                owner.0,
                None,
                screen.left,
                screen.top,
                400,
                300,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            )?;
            assert!(
                !fullscreen_owner_chain(controls.0, screen),
                "leaving fullscreen must clear the owned controls too"
            );
            Ok(())
        };
        let result = run();
        let _ = UnregisterClassW(class, Some(instance.into()));
        result
    }
}

#[test]
#[ignore = "requires an interactive Windows desktop; only moves test windows"]
fn blocking_browser_should_move_behind_both_windows_of_the_selected_app()
-> windows::core::Result<()> {
    use windows::{
        Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, GW_HWNDNEXT, HWND_TOP, SW_SHOWNOACTIVATE,
            SetWindowLongW, ShowWindow, WS_EX_TOPMOST, WS_POPUP,
        },
        core::w,
    };

    struct Fixture(HWND);
    impl Drop for Fixture {
        fn drop(&mut self) {
            // SAFETY: The test owns this window for its entire lifetime.
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }
    let create = |x, width, browser: bool| unsafe {
        let ex = if browser {
            WS_EX_NOACTIVATE | WS_EX_TOPMOST
        } else {
            WS_EX_NOACTIVATE
        };
        let window = Fixture(CreateWindowExW(
            ex,
            w!("STATIC"),
            w!("Muelle browser ordering test"),
            WS_POPUP,
            x,
            100,
            width,
            160,
            None,
            None,
            None,
            None,
        )?);
        let _ = ShowWindow(window.0, SW_SHOWNOACTIVATE);
        if browser {
            // Mark the fixture maximized without activating it or moving
            // it out of the test's controlled geometry.
            SetWindowLongW(window.0, GWL_STYLE, (WS_POPUP | WS_MAXIMIZE).0 as i32);
        }
        windows::core::Result::Ok(window)
    };
    let left = create(100, 180, false)?;
    let right = create(280, 180, false)?;
    let browser = create(80, 400, true)?;
    let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
    unsafe {
        SetWindowPos(right.0, Some(HWND_TOP), 0, 0, 0, 0, flags)?;
        assert!(IsZoomed(browser.0).as_bool());
        assert!(GetWindowLongW(browser.0, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0);
    }
    let windows = [
        (&browser, "c:\\browser\\msedge.exe"),
        (&right, "terminal"),
        (&left, "terminal"),
    ]
    .map(|(window, id)| TrackedWindow {
        hwnd: window.0.0 as isize,
        app_id: id.into(),
        minimized: false,
    });
    let foreground = right.0.0 as isize;
    recover_browser_z_order_with(&windows, foreground, || left.0.0 as isize);
    assert!(unsafe { GetWindowLongW(browser.0, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 });
    recover_browser_z_order_with(&windows, foreground, || foreground);
    assert_eq!(unsafe { GetWindow(left.0, GW_HWNDNEXT)? }, browser.0);
    assert_eq!(
        unsafe { GetWindowLongW(browser.0, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 },
        0
    );
    Ok(())
}

const SCREEN: RECT = RECT {
    left: 0,
    top: 0,
    right: 1920,
    bottom: 1080,
};

#[test]
fn intersects_only_windows_that_reach_into_the_display() {
    let right_display = RECT {
        left: 1920,
        top: 0,
        right: 3840,
        bottom: 1080,
    };
    assert!(intersects(SCREEN, SCREEN));
    // Touching the shared edge is not reaching into it.
    assert!(!intersects(SCREEN, right_display));
    // A maximized window overflows its display by the resize border.
    let maximized = RECT {
        left: -8,
        top: -8,
        right: 1928,
        bottom: 1048,
    };
    assert!(intersects(maximized, right_display));
    assert!(intersects(maximized, SCREEN));
}

#[test]
fn covers_should_accept_window_exactly_the_size_of_the_screen() {
    assert!(covers(SCREEN, SCREEN));
}

#[test]
fn covers_should_reject_maximized_window_above_the_dock() {
    // A maximized window extends a few pixels beyond the sides and top, but
    // ends above the strip reserved by the dock.
    let maximized = RECT {
        left: -8,
        top: -8,
        right: 1928,
        bottom: 985,
    };
    assert!(!covers(maximized, SCREEN));
}

#[test]
fn normalize_id_should_lowercase_executable_paths() {
    assert_eq!(
        normalize_id("C:\\Windows\\Explorer.EXE"),
        "c:\\windows\\explorer.exe"
    );
}

#[test]
fn is_program_should_accept_only_exe_files() {
    assert!(is_program(r"C:\Program Files\App\App.EXE"));
    assert!(!is_program(
        r"C:\Program Files\LibreOffice\program\soffice.bin"
    ));
    assert!(!is_program(".exe"));
    // A name ending inside a multi-byte character is no program, never a panic.
    assert!(!is_program(r"C:\app\x€ab"));
}

#[test]
fn is_shortcut_should_accept_only_lnk_files_without_panicking_on_utf8() {
    assert!(is_shortcut(r"C:\Users\Public\Desktop\App.lnk"));
    assert!(is_shortcut(r"C:\Users\Public\Desktop\应用.LNK"));
    assert!(!is_shortcut(r"C:\Program Files\App\App.exe"));
    assert!(!is_shortcut(".lnk"));
    // A name whose byte length minus 4 lands inside a multi-byte character must never panic.
    assert!(!is_shortcut(r"C:\app\x€ab"));
    assert!(!is_shortcut("123456789…123"));
}

#[test]
fn windows_overlay_hosts_never_count_as_full_screen_apps() {
    for host in [
        r"C:\Windows\SystemApps\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\TextInputHost.exe",
        r"c:\windows\SystemApps\ShellExperienceHost_cw5n1h2txyewy\ShellExperienceHost.exe",
        r"C:\Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\StartMenuExperienceHost.exe",
        r"C:\Windows\SystemApps\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\SearchHost.exe",
    ] {
        assert!(is_shell_overlay_host(host), "{host}");
    }
    // The lock screen does cover the desktop; and a game or player named
    // like a host, outside Windows, stays a full-screen app.
    assert!(!is_shell_overlay_host(
        r"C:\Windows\SystemApps\Microsoft.LockApp_cw5n1h2txyewy\LockApp.exe"
    ));
    assert!(!is_shell_overlay_host(r"D:\Games\SearchHost.exe"));
    assert!(!is_shell_overlay_host(
        r"C:\Program Files\Player\player.exe"
    ));
    assert!(!is_shell_overlay_host("€"));
}

#[test]
fn only_windows_lock_app_is_the_lock_screen() {
    assert!(is_lock_app(
        r"C:\Windows\SystemApps\Microsoft.LockApp_cw5n1h2txyewy\LockApp.exe"
    ));
    assert!(is_lock_app(r"c:\windows\SystemApps\x\lockapp.exe"));
    assert!(!is_lock_app(r"D:\Tools\LockApp.exe"));
    assert!(!is_lock_app(
        r"C:\Windows\SystemApps\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\SearchHost.exe"
    ));
    assert!(!is_lock_app("€"));
}

#[test]
fn normalize_id_should_keep_packaged_app_ids_untouched() {
    let id = "shell:AppsFolder\\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App";
    assert_eq!(normalize_id(id), id);
}

#[test]
fn own_executable_matches_shell_workers_but_not_settings() {
    let own = Some(r"C:\Program Files\Muelle\muelle.exe");
    assert!(is_own_executable(
        r"c:\program files\muelle\MUELLE.EXE",
        own
    ));
    assert!(!is_own_executable(
        r"C:\Program Files\Muelle\muelle-settings.exe",
        own
    ));
    assert!(!is_own_executable(r"C:\Windows\explorer.exe", own));
    assert!(!is_own_executable(
        r"C:\Program Files\Muelle\muelle.exe",
        None
    ));
}

#[test]
fn request_close_window_posts_sc_close_and_reaches_wm_close_via_default_proc()
-> windows::core::Result<()> {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows::Win32::{
        Foundation::LRESULT,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE,
            PeekMessageW, RegisterClassW, WM_CLOSE, WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_POPUP,
        },
    };

    static SAW_SC_CLOSE: AtomicBool = AtomicBool::new(false);
    static SAW_WM_CLOSE: AtomicBool = AtomicBool::new(false);

    unsafe extern "system" fn probe_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_SYSCOMMAND && (wparam.0 & 0xFFF0) == SC_CLOSE as usize {
            SAW_SC_CLOSE.store(true, Ordering::SeqCst);
        } else if msg == WM_CLOSE {
            SAW_WM_CLOSE.store(true, Ordering::SeqCst);
            return LRESULT(0);
        }
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    let class_name = w!("MuelleCloseWindowProbe");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(probe_proc),
        lpszClassName: class_name,
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassW(&wc);
    }

    for style in [WS_OVERLAPPEDWINDOW, WS_POPUP] {
        SAW_SC_CLOSE.store(false, Ordering::SeqCst);
        SAW_WM_CLOSE.store(false, Ordering::SeqCst);
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class_name,
                w!("probe"),
                style,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )
        }?;

        assert!(request_close_window(hwnd.0 as isize));

        let mut msg = MSG::default();
        while unsafe { PeekMessageW(&mut msg, Some(hwnd), 0, 0, PM_REMOVE) }.as_bool() {
            unsafe {
                let _ = DispatchMessageW(&msg);
            }
        }
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        assert!(
            SAW_SC_CLOSE.load(Ordering::SeqCst),
            "expected WM_SYSCOMMAND(SC_CLOSE) for style {style:?}"
        );
        assert!(
            SAW_WM_CLOSE.load(Ordering::SeqCst),
            "expected DefWindowProcW to forward SC_CLOSE to WM_CLOSE for style {style:?}"
        );
    }
    assert!(!request_close_window(0));
    Ok(())
}
