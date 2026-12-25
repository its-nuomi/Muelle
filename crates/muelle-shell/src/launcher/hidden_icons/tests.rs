use super::*;

#[test]
fn the_flyout_anchor_survives_being_stored() {
    for anchor in [(0, 0), (1890, 36), (-1700, 28), (i32::MAX, i32::MIN)] {
        assert_eq!(unpack(pack(anchor)), anchor);
    }
}

#[test]
fn hidden_icons_skip_veil_and_fade_when_animations_are_off() {
    assert_eq!(
        hidden_icons_timings(false),
        (Duration::ZERO, Duration::ZERO)
    );
    assert_eq!(
        hidden_icons_timings(true),
        (HIDDEN_ICONS_VEIL, HIDDEN_ICONS_FADE)
    );
}

#[test]
fn hidden_icons_retries_space_once_only_while_taskbar_stays_focused() {
    assert!(!should_retry_hidden_icons(
        false,
        false,
        false,
        Duration::from_millis(100),
        true,
    ));
    assert!(should_retry_hidden_icons(
        false,
        false,
        false,
        HIDDEN_ICONS_RETRY,
        true,
    ));
    // Never retry if the flyout already appeared, already retried, closing,
    // or the user focused another window.
    assert!(!should_retry_hidden_icons(
        true,
        false,
        false,
        HIDDEN_ICONS_RETRY,
        true,
    ));
    assert!(!should_retry_hidden_icons(
        false,
        true,
        false,
        HIDDEN_ICONS_RETRY,
        true,
    ));
    assert!(!should_retry_hidden_icons(
        false,
        false,
        true,
        HIDDEN_ICONS_RETRY,
        true,
    ));
    assert!(!should_retry_hidden_icons(
        false,
        false,
        false,
        HIDDEN_ICONS_RETRY,
        false,
    ));
}

#[test]
fn tray_context_menus_keep_hidden_icons_flyout_open_while_apps_and_desktop_close_it() {
    let app_window = ForegroundContext {
        class: "ApplicationFrameWindow",
        visible: true,
        in_menu: false,
        style: WS_CAPTION.0,
        ex_style: 0,
        is_shell_desktop: false,
        covers_monitor: false,
    };
    // Right-click menu cases: must keep the overflow flyout visible.
    assert!(is_tray_context_foreground(&ForegroundContext {
        class: "HiddenTrayOwner",
        visible: false,
        in_menu: true,
        style: 0,
        ex_style: 0,
        is_shell_desktop: false,
        covers_monitor: false,
    }));
    assert!(is_tray_context_foreground(&ForegroundContext {
        class: "HiddenTrayOwner",
        visible: false,
        in_menu: false,
        style: 0,
        ex_style: 0,
        is_shell_desktop: false,
        covers_monitor: false,
    }));
    assert!(is_tray_context_foreground(&ForegroundContext {
        class: "Xaml_WindowedPopupClass",
        visible: true,
        in_menu: false,
        style: WS_POPUP.0,
        ex_style: 0,
        is_shell_desktop: false,
        covers_monitor: false,
    }));
    assert!(is_tray_context_foreground(&ForegroundContext {
        class: "#32768",
        visible: true,
        in_menu: true,
        style: WS_POPUP.0,
        ex_style: WS_EX_TOOLWINDOW.0,
        is_shell_desktop: false,
        covers_monitor: false,
    }));
    assert!(is_tray_context_foreground(&ForegroundContext {
        class: "Shell_TrayWnd",
        visible: true,
        in_menu: false,
        style: WS_POPUP.0,
        ex_style: WS_EX_TOOLWINDOW.0,
        is_shell_desktop: false,
        covers_monitor: false,
    }));
    assert!(is_tray_context_foreground(&ForegroundContext {
        class: "Chrome_WidgetWin_2",
        visible: true,
        in_menu: false,
        style: WS_POPUP.0,
        ex_style: WS_EX_TOOLWINDOW.0,
        is_shell_desktop: false,
        covers_monitor: false,
    }));

    // Genuine dismissal cases: desktop, normal apps, File Explorer, borderless fullscreen.
    assert!(!is_tray_context_foreground(&app_window));
    assert!(!is_tray_context_foreground(&ForegroundContext {
        class: "Progman",
        is_shell_desktop: true,
        ..app_window
    }));
    assert!(!is_tray_context_foreground(&ForegroundContext {
        class: "WorkerW",
        ..app_window
    }));
    assert!(!is_tray_context_foreground(&ForegroundContext {
        class: "CabinetWClass",
        ..app_window
    }));
    assert!(!is_tray_context_foreground(&ForegroundContext {
        class: "FullscreenGame",
        visible: true,
        in_menu: false,
        style: WS_POPUP.0,
        ex_style: 0,
        is_shell_desktop: false,
        covers_monitor: true,
    }));
}

#[test]
fn overflow_layout_rescales_stuck_xaml_flyout_on_mixed_dpi_secondary_monitor() {
    let secondary = RECT {
        left: 1920,
        top: 0,
        right: 3840,
        bottom: 1080,
    };
    let anchor = (3200, 42); // 150% DPI secondary monitor (144 DPI)
    let origin = Some(OverflowOrigin {
        hwnd: 1,
        dpi: 96,
        width: 184,
        height: 152,
    });
    // Step 1: still on 96 DPI primary monitor -> move without resizing yet
    // (avoids WM_DPICHANGED double-scaling), centered for 150% size (276x228).
    let primary_rect = RECT {
        left: 1700,
        top: 900,
        right: 1884,
        bottom: 1052,
    };
    let step1 = OverflowPlacement {
        left: 3200 - 276 / 2,
        top: 42 - 18, // 12 * 1.5 = 18 px shadow inset
        size: None,
    };
    assert_eq!(
        overflow_layout(primary_rect, 96, origin, secondary, 1.5, anchor, true),
        Some(step1)
    );

    // Step 2: arrived on 144 DPI secondary monitor, Explorer left HWND at 184x152 ->
    // resize in place to 276x228.
    let stuck_rect = RECT {
        left: step1.left,
        top: step1.top,
        right: step1.left + 184,
        bottom: step1.top + 152,
    };
    let step2 = OverflowPlacement {
        left: step1.left,
        top: step1.top,
        size: Some((276, 228)),
    };
    assert_eq!(
        overflow_layout(stuck_rect, 144, origin, secondary, 1.5, anchor, true),
        Some(step2)
    );

    // Step 3: now at 276x228 on 144 DPI -> already settled (no-op).
    let settled = RECT {
        left: step2.left,
        top: step2.top,
        right: step2.left + 276,
        bottom: step2.top + 228,
    };
    assert_eq!(
        overflow_layout(settled, 144, origin, secondary, 1.5, anchor, true),
        None
    );

    // If Explorer already resized the window itself on WM_DPICHANGED, keep its size.
    let self_resized = RECT {
        left: step1.left,
        top: step1.top,
        right: step1.left + 272,
        bottom: step1.top + 224,
    };
    assert_eq!(
        overflow_layout(self_resized, 144, origin, secondary, 1.5, anchor, true),
        Some(OverflowPlacement {
            left: 3200 - 272 / 2,
            top: step1.top,
            size: None,
        })
    );

    // Same-DPI move never resizes.
    assert_eq!(
        overflow_layout(primary_rect, 96, origin, secondary, 1.0, anchor, true),
        Some(OverflowPlacement {
            left: 3200 - 184 / 2,
            top: 42 - 12,
            size: None,
        })
    );
}

#[test]
fn a_visible_flyout_is_adopted_when_the_held_one_is_stale() {
    assert_eq!(flyout_adoption(true, true), FlyoutAdoption::Held);
    assert_eq!(flyout_adoption(true, false), FlyoutAdoption::Held);
    // Opened straight from Explorer, or recreated by it.
    assert_eq!(flyout_adoption(false, true), FlyoutAdoption::Adopt);
    assert_eq!(flyout_adoption(false, false), FlyoutAdoption::None);
}
