use crate::*;

#[test]
fn retired_bluetooth_visibility_does_not_override_system_status() -> Result<(), serde_json::Error> {
    for old in [false, true] {
        let config: Config = serde_json::from_value(
            serde_json::json!({"menuBarBluetooth": old, "showStart": false}),
        )?;
        assert!(!config.show_start);
        assert!(
            serde_json::to_value(config)?
                .get("menuBarBluetooth")
                .is_none()
        );
    }
    Ok(())
}

#[test]
fn menu_bar_extras_start_on_and_keep_saved_choices() -> Result<(), serde_json::Error> {
    let older: Config = serde_json::from_str("{}")?;
    assert!(older.menu_bar_circle);
    assert!(older.menu_bar_circle_menu);
    assert!(!older.menu_bar_circle_extra_actions);
    assert_eq!(older.menu_bar_icon, MenuBarIcon::Windows);
    let windows: Config = serde_json::from_str(r#"{"menuBarIcon":"windows"}"#)?;
    assert_eq!(windows.menu_bar_icon, MenuBarIcon::Windows);
    let macos: Config = serde_json::from_str(r#"{"menuBarIcon":"macos"}"#)?;
    assert_eq!(macos.menu_bar_icon, MenuBarIcon::Macos);
    let ring: Config = serde_json::from_str(r#"{"menuBarIcon":"ring"}"#)?;
    assert_eq!(ring.menu_bar_icon, MenuBarIcon::Ring);
    // A look added by a newer version leaves the ring.
    let newer: Config = serde_json::from_str(r#"{"menuBarIcon":"star"}"#)?;
    assert_eq!(newer.menu_bar_icon, MenuBarIcon::Ring);
    let blank: Config = serde_json::from_str(r#"{"menuBarIconFile":"  "}"#)?;
    assert_eq!(blank.sanitized().menu_bar_icon_file, None);
    let chosen: Config = serde_json::from_str(r#"{"menuBarCircle":false}"#)?;
    assert!(!chosen.menu_bar_circle);
    let extra: Config = serde_json::from_str(r#"{"menuBarCircleExtraActions":true}"#)?;
    assert!(extra.menu_bar_circle_extra_actions);
    let saved_extra: Config = serde_json::from_value(serde_json::to_value(&extra)?)?;
    assert!(saved_extra.menu_bar_circle_extra_actions);
    let saved: Config = serde_json::from_str(&serde_json::to_string(&chosen)?)?;
    assert_eq!(saved, chosen);
    Ok(())
}

#[test]
fn island_shelf_defaults_to_off_and_explicit_on_is_preserved() -> Result<(), serde_json::Error> {
    let missing: Config = serde_json::from_str("{}")?;
    assert!(!missing.menu_bar_shelf);

    let enabled: Config = serde_json::from_str(r#"{"menuBarShelf":true}"#)?;
    assert!(enabled.menu_bar_shelf);
    let saved = serde_json::to_value(&enabled)?;
    assert_eq!(saved.get("menuBarShelf"), Some(&serde_json::json!(true)));
    Ok(())
}

#[test]
fn dark_island_popups_default_to_on_and_explicit_off_is_preserved() -> Result<(), serde_json::Error>
{
    let missing: Config = serde_json::from_str("{}")?;
    assert!(missing.menu_bar_island_dark_popups);

    let disabled: Config = serde_json::from_str(r#"{"menuBarIslandDarkPopups":false}"#)?;
    assert!(!disabled.menu_bar_island_dark_popups);

    let round_trip: Config = serde_json::from_str(&serde_json::to_string(&disabled)?)?;
    assert_eq!(round_trip, disabled);
    Ok(())
}

#[test]
fn other_workspaces_are_opt_in_and_preserved_when_saving() -> Result<(), serde_json::Error> {
    let legacy: Config = serde_json::from_str("{}")?;
    assert!(!legacy.show_other_workspaces);
    let enabled: Config = serde_json::from_str(r#"{"showOtherWorkspaces":true}"#)?;
    let restored: Config = serde_json::from_str(&serde_json::to_string(&enabled)?)?;
    assert!(restored.show_other_workspaces);
    Ok(())
}

#[test]
fn new_installs_use_intelligent_hiding_and_existing_modes_are_preserved()
-> Result<(), serde_json::Error> {
    let fresh = Config::default();
    assert!(!fresh.auto_hide && fresh.smart_hide);
    let round_trip: Config = serde_json::from_str(&serde_json::to_string(&fresh)?)?;
    assert_eq!(round_trip, fresh);
    for (json, auto, smart) in [
        (r#"{}"#, false, false),
        (r#"{"autoHide":false}"#, false, false),
        (r#"{"autoHide":true}"#, true, false),
        (r#"{"auto_hide":true}"#, true, false),
        (r#"{"autoHide":false,"smartHide":false}"#, false, false),
        (r#"{"autoHide":false,"smartHide":true}"#, false, true),
        (r#"{"autoHide":true,"smartHide":true}"#, true, true),
    ] {
        let existing: Config = serde_json::from_str(json)?;
        assert_eq!(
            (existing.auto_hide, existing.smart_hide),
            (auto, smart),
            "{json}"
        );
    }
    Ok(())
}

#[test]
fn legacy_visible_mode_and_retired_banner_preferences_are_preserved()
-> Result<(), serde_json::Error> {
    let old: Config = serde_json::from_value(serde_json::json!({
        "notifications": true, "notificationPosition": "top-right",
        "notificationDuration": 5, "notificationDnd": true,
        "notificationBadges": false, "autoHide": false,
        "notificationBounce": false, "showPreviewCloseButton": false,
        "menuBarIconAnimation": false, "menuBarIslandShadow": false
    }))?;
    assert!(!old.smart_hide && !old.hides_automatically());
    let saved = serde_json::to_value(&old)?;
    assert!(saved.get("notifications").is_none());
    assert!(saved.get("notificationBadges").is_none());
    assert!(saved.get("notificationBounce").is_none());
    assert!(saved.get("showPreviewCloseButton").is_none());
    assert!(saved.get("menuBarIconAnimation").is_none());
    assert!(saved.get("menuBarIslandShadow").is_none());
    assert_eq!(saved.get("smartHide"), Some(&serde_json::json!(false)));
    Ok(())
}

#[test]
fn explicitly_enabled_intelligent_hiding_survives_round_trip() -> Result<(), serde_json::Error> {
    let enabled: Config = serde_json::from_str(r#"{"smartHide":true,"autoHide":false}"#)?;
    let restored: Config = serde_json::from_str(&serde_json::to_string(&enabled)?)?;
    assert!(restored.smart_hide && restored.hides_automatically());
    Ok(())
}

#[test]
fn older_configs_use_the_fast_default_dock_speed() -> Result<(), serde_json::Error> {
    let config: Config = serde_json::from_str(r#"{"iconSize":64}"#)?;
    assert!(config.show_start && config.show_trash && config.show_downloads && config.pin_explorer);
    assert_eq!(config.dock_density.spacing(), (12.0, 9.0));
    assert_eq!(config.dock_auto_hide_speed, DockAutoHideSpeed::Fast);
    assert_eq!(
        Config::default().dock_auto_hide_speed,
        DockAutoHideSpeed::Fast
    );
    Ok(())
}

#[test]
fn dock_preferences_round_trip_and_unknown_presets_fall_back() -> Result<(), serde_json::Error> {
    let config: Config = serde_json::from_str(
        r#"{
            "showStart":false,"showTrash":false,"showDownloads":false,"pinExplorer":false,
            "dockDensity":"compact","dockAutoHideSpeed":"fast"
        }"#,
    )?;
    assert!(
        !config.show_start && !config.show_trash && !config.show_downloads && !config.pin_explorer
    );
    assert_eq!(config.dock_density.spacing(), (8.0, 6.0));
    assert_eq!(config.dock_auto_hide_speed.omega(), 36.0);
    assert_eq!(
        serde_json::from_str::<Config>(&serde_json::to_string(&config)?)?,
        config
    );
    let unknown: Config =
        serde_json::from_str(r#"{"dockDensity":"future","dockAutoHideSpeed":"future"}"#)?;
    assert_eq!(unknown.dock_density, DockDensity::Normal);
    assert_eq!(unknown.dock_auto_hide_speed, DockAutoHideSpeed::Normal);
    Ok(())
}

#[test]
fn supported_languages_round_trip_without_changing_other_settings() -> Result<(), serde_json::Error>
{
    for (code, language) in [
        ("auto", Language::Auto),
        ("en", Language::En),
        ("es", Language::Es),
        ("fr", Language::Fr),
        ("de", Language::De),
        ("zh", Language::Zh),
        ("zh-TW", Language::ZhTw),
        ("hi", Language::Hi),
        ("ar", Language::Ar),
        ("bn", Language::Bn),
        ("pt", Language::Pt),
        ("ru", Language::Ru),
        ("ko", Language::Ko),
        ("fa", Language::Fa),
        ("tr", Language::Tr),
    ] {
        let value = serde_json::json!({"language": code, "iconSize": 56});
        let config: Config = serde_json::from_value(value)?;
        assert_eq!(config.language, language);
        assert_eq!(config.icon_size, 56);
        assert_eq!(serde_json::to_value(&config)?["language"], code);
    }
    Ok(())
}

#[test]
fn sanitized_should_forget_a_blank_shortcuts_folder() {
    let config = Config {
        shortcuts_folder: Some("  ".into()),
        ..Config::default()
    };
    assert_eq!(config.sanitized().shortcuts_folder, None);
}

#[test]
fn the_menu_bar_stays_visible_unless_another_mode_is_chosen() -> Result<(), serde_json::Error> {
    let fresh = Config::default();
    assert!(!fresh.menu_bar_auto_hide && !fresh.menu_bar_smart_hide);
    let older: Config = serde_json::from_str(r#"{"menuBarAutoHide":true}"#)?;
    assert!(older.menu_bar_auto_hide && !older.menu_bar_smart_hide);
    let chosen: Config = serde_json::from_str(r#"{"menuBarSmartHide":true}"#)?;
    assert!(chosen.menu_bar_smart_hide);
    Ok(())
}

#[test]
fn santa_is_enabled_by_default_without_replacing_saved_mascot_choices()
-> Result<(), serde_json::Error> {
    assert_eq!(Config::default().mascot_character, MascotCharacter::Santa);
    assert!(Config::default().mascot);
    assert!(!Config::default().mascot_break_reminder);
    let saved: Config = serde_json::from_str(r#"{"mascot":false,"mascotCharacter":"crab"}"#)?;
    assert!(!saved.mascot);
    assert_eq!(saved.mascot_character, MascotCharacter::Crab);
    let santa: Config = serde_json::from_str(r#"{"mascotCharacter":"santa"}"#)?;
    assert_eq!(santa.mascot_character, MascotCharacter::Santa);
    let older: Config = serde_json::from_str("{}")?;
    assert_eq!(older.mascot_character, MascotCharacter::Santa);
    assert!(older.mascot_always_visible);
    let quiet: Config = serde_json::from_str(r#"{"mascotAlwaysVisible":false}"#)?;
    assert!(!quiet.mascot_always_visible);
    let cat: Config = serde_json::from_str(r#"{"mascotCharacter":"cat"}"#)?;
    assert_eq!(cat.mascot_character, MascotCharacter::Cat);
    let fox: Config = serde_json::from_str(r#"{"mascotCharacter":"fox"}"#)?;
    assert_eq!(fox.mascot_character, MascotCharacter::Fox);
    let capybara: Config = serde_json::from_str(r#"{"mascotCharacter":"capybara"}"#)?;
    assert_eq!(capybara.mascot_character, MascotCharacter::Capybara);
    let mochi: Config = serde_json::from_str(r#"{"mascotCharacter":"mochi"}"#)?;
    assert_eq!(mochi.mascot_character, MascotCharacter::Mochi);
    let girl: Config = serde_json::from_str(r#"{"mascotCharacter":"girl"}"#)?;
    assert_eq!(girl.mascot_character, MascotCharacter::Girl);
    // A mascot added by a newer version falls back to Santa.
    let newer: Config = serde_json::from_str(r#"{"mascotCharacter":"owl"}"#)?;
    assert_eq!(newer.mascot_character, MascotCharacter::Santa);
    assert_eq!(serde_json::to_value(MascotCharacter::Cat)?, "cat");
    Ok(())
}

#[test]
fn other_displays_bars_dim_only_when_chosen() -> Result<(), serde_json::Error> {
    assert!(!Config::default().menu_bar_dim_inactive);
    let older: Config = serde_json::from_str("{}")?;
    assert!(!older.menu_bar_dim_inactive);
    let chosen: Config = serde_json::from_str(r#"{"menuBarDimInactive":true}"#)?;
    assert!(chosen.menu_bar_dim_inactive);
    Ok(())
}

#[test]
fn the_pinned_apps_divider_is_on_by_default_and_preserves_saved_choices()
-> Result<(), serde_json::Error> {
    assert!(Config::default().separate_pinned);
    let older: Config = serde_json::from_str("{}")?;
    assert!(older.separate_pinned);
    let chosen: Config = serde_json::from_str(r#"{"separatePinned":true}"#)?;
    assert!(chosen.separate_pinned);
    let disabled: Config = serde_json::from_str(r#"{"separatePinned":false}"#)?;
    assert!(!disabled.separate_pinned);
    Ok(())
}

#[test]
fn the_menu_bar_is_on_every_display_unless_turned_off() -> Result<(), serde_json::Error> {
    assert!(Config::default().menu_bar_all_displays);
    let older: Config = serde_json::from_str("{}")?;
    assert!(older.menu_bar_all_displays);
    let chosen: Config = serde_json::from_str(r#"{"menuBarAllDisplays":false}"#)?;
    assert!(!chosen.menu_bar_all_displays);
    Ok(())
}

#[test]
fn live_tray_is_on_for_old_and_new_configs_and_respects_opt_out() -> Result<(), serde_json::Error> {
    assert!(Config::default().menu_bar_live_tray);
    assert!(serde_json::from_str::<Config>(r#"{"menuBar":true}"#)?.menu_bar_live_tray);
    for key in ["menuBarLiveTray", "menu_bar_live_tray"] {
        let disabled: Config = serde_json::from_value(serde_json::json!({ key: false }))?;
        assert!(!disabled.menu_bar_live_tray);
        let saved = serde_json::to_value(&disabled)?;
        assert_eq!(saved["menuBarLiveTray"], false);
        assert!(!serde_json::from_value::<Config>(saved)?.menu_bar_live_tray);
    }
    Ok(())
}

#[test]
fn the_system_monitor_is_off_unless_chosen() -> Result<(), serde_json::Error> {
    assert!(!Config::default().menu_bar_system_monitor);
    let older: Config = serde_json::from_str("{}")?;
    assert!(!older.menu_bar_system_monitor);
    let chosen: Config = serde_json::from_str(r#"{"menuBarSystemMonitor":true}"#)?;
    assert!(chosen.menu_bar_system_monitor);
    Ok(())
}

#[test]
fn the_music_visualizer_is_on_by_default_and_preserves_saved_choice()
-> Result<(), serde_json::Error> {
    assert!(Config::default().menu_bar_music_visualizer);
    let older: Config = serde_json::from_str("{}")?;
    assert!(older.menu_bar_music_visualizer);
    let chosen: Config = serde_json::from_str(r#"{"menuBarMusicVisualizer":false}"#)?;
    assert!(!chosen.menu_bar_music_visualizer);
    Ok(())
}

#[test]
fn the_local_music_player_is_always_shown_by_default_and_preserves_saved_choice()
-> Result<(), serde_json::Error> {
    assert!(Config::default().menu_bar_local_music);
    let older: Config = serde_json::from_str("{}")?;
    assert!(older.menu_bar_local_music);
    let chosen: Config = serde_json::from_str(r#"{"menuBarLocalMusic":false}"#)?;
    assert!(!chosen.menu_bar_local_music);
    Ok(())
}

#[test]
fn the_clock_opens_notifications_and_the_bell_is_on_by_default() -> Result<(), serde_json::Error> {
    assert!(Config::default().menu_bar_notifications);
    let older: Config = serde_json::from_str(r#"{"iconSize":56}"#)?;
    assert!(older.menu_bar_notifications);
    assert_eq!(older.menu_bar_clock_target, None);
    let chosen: Config = serde_json::from_str(
        r#"{"menuBarNotifications":false,"menuBarClockTarget":"C:\\Apps\\Calendar.lnk"}"#,
    )?;
    assert!(!chosen.menu_bar_notifications);
    assert_eq!(
        chosen.menu_bar_clock_target.as_deref(),
        Some(r"C:\Apps\Calendar.lnk")
    );
    assert_eq!(
        serde_json::from_str::<Config>(&serde_json::to_string(&chosen)?)?,
        chosen
    );
    Ok(())
}

#[test]
fn sanitized_should_forget_a_blank_clock_target() {
    let config = Config {
        menu_bar_clock_target: Some(" \t".into()),
        ..Config::default()
    };
    assert_eq!(config.sanitized().menu_bar_clock_target, None);
    let uri = Config {
        menu_bar_clock_target: Some(" outlookcal: ".into()),
        ..Config::default()
    };
    assert_eq!(
        uri.sanitized().menu_bar_clock_target.as_deref(),
        Some("outlookcal:")
    );
}

#[test]
fn dock_geometry_preferences_preserve_defaults_and_accept_small_icons()
-> Result<(), serde_json::Error> {
    let old: Config = serde_json::from_str("{}")?;
    assert_eq!((old.dock_edge_gap, old.dock_window_gap), (8, 8));
    assert!(old.dock_monitor.is_none());
    let config: Config = serde_json::from_str(
        r#"{"iconSize":24,"dockEdgeGap":999,"dockWindowGap":999,"dockMonitor":"device-b"}"#,
    )?;
    let config = config.sanitized();
    assert_eq!(config.icon_size, 24);
    assert_eq!((config.dock_edge_gap, config.dock_window_gap), (32, 32));
    let touching: Config = serde_json::from_str(r#"{"dockWindowGap":0}"#)?;
    assert_eq!(touching.sanitized().dock_window_gap, 0);
    let saved: Config = serde_json::from_str(&serde_json::to_string(&config)?)?;
    assert_eq!(saved.dock_monitor.as_deref(), Some("device-b"));
    assert_eq!((saved.icon_size, saved.dock_edge_gap), (24, 32));
    let empty = Config {
        dock_monitor: Some(" \n".into()),
        ..Config::default()
    }
    .sanitized();
    assert!(empty.dock_monitor.is_none());
    Ok(())
}

#[test]
fn icon_tiles_are_off_and_keep_only_valid_choices() {
    let config: Config = serde_json::from_str(
            r##"{"iconTiles":true,"iconTileColors":{"a.exe":"#3478F6","b.exe":"none","c.exe":"blue","":"#000000","d.exe":"#12345"}}"##,
        )
        .unwrap_or_default();
    assert!(!Config::default().icon_tiles);
    let config = config.sanitized();
    assert!(config.icon_tiles);
    assert_eq!(config.icon_tile_colors.len(), 2);
    assert_eq!(
        config.icon_plate("A.EXE"),
        Some(IconPlate::Color([0x34, 0x78, 0xf6]))
    );
    assert_eq!(config.icon_plate("b.exe"), Some(IconPlate::None));
    assert_eq!(config.icon_plate("c.exe"), None);
    assert_eq!(IconPlate::Color([0x34, 0x78, 0xf6]).stored(), "#3478f6");
    assert_eq!(
        IconPlate::parse(&IconPlate::None.stored()),
        Some(IconPlate::None)
    );
}

#[test]
fn sanitized_should_clamp_icon_size() {
    let config = Config {
        icon_size: 500,
        ..Config::default()
    };
    assert_eq!(config.sanitized().icon_size, ICON_SIZE_RANGE.1);
}

#[test]
fn sanitized_should_never_magnify_below_the_icon_size() {
    let config = Config {
        icon_size: 80,
        magnified_size: 40,
        ..Config::default()
    };
    assert_eq!(config.sanitized().magnified_size, 80);
}

#[test]
fn max_scale_should_be_one_when_magnification_is_off() {
    let config = Config {
        magnification: false,
        ..Config::default()
    };
    assert_eq!(config.max_scale(), 1.0);
}

#[test]
fn explorer_and_start_icons_have_their_defaults_and_read_unknown_values_so()
-> Result<(), serde_json::Error> {
    let older: Config = serde_json::from_str("{}")?;
    assert_eq!(older.explorer_icon, ExplorerIcon::Native);
    assert_eq!(older.start_icon, StartIcon::Logo);
    let chosen: Config = serde_json::from_str(r#"{"explorerIcon":"finder","startIcon":"logo"}"#)?;
    assert_eq!(chosen.explorer_icon, ExplorerIcon::Finder);
    assert_eq!(chosen.start_icon, StartIcon::Logo);
    let saved = serde_json::to_value(&chosen)?;
    assert_eq!(saved["explorerIcon"], "finder");
    assert_eq!(saved["startIcon"], "logo");
    // A value from a newer version falls back to the defaults.
    let newer: Config = serde_json::from_str(r#"{"explorerIcon":"nautilus","startIcon":"glass"}"#)?;
    assert_eq!(newer.explorer_icon, ExplorerIcon::Native);
    assert_eq!(newer.start_icon, StartIcon::Logo);
    Ok(())
}

#[test]
fn icon_tile_scale_applies_to_all_densities_without_changing_slot_size() {
    let mut config = Config {
        icon_size: 48,
        icon_tiles: true,
        icon_tile_style: IconTileStyle::Light,
        dock_density: DockDensity::Normal,
        icon_tile_scale: 120,
        ..Config::default()
    };
    assert!(config.icon_tile_scale_active());
    assert_eq!(config.effective_icon_size(), 48);

    config.dock_density = DockDensity::Spacious;
    config.icon_tile_style = IconTileStyle::Dark;
    assert!(config.icon_tile_scale_active());
    assert_eq!(config.effective_icon_size(), 48);

    // Compact spacing keeps the tile proportion active because Dock height stays fixed.
    config.dock_density = DockDensity::Compact;
    config.icon_tile_style = IconTileStyle::Tinted;
    assert!(config.icon_tile_scale_active());
    assert_eq!(config.effective_icon_size(), 48);
    assert_eq!(config.icon_tile_scale, 120);

    // Original icons disable tile scaling while preserving the saved preference.
    config.dock_density = DockDensity::Spacious;
    config.icon_tiles = false;
    assert!(!config.icon_tile_scale_active());
    assert_eq!(config.effective_icon_size(), 48);
    assert_eq!(config.icon_tile_scale, 120);
}

#[test]
fn icon_tile_scale_clamps_without_altering_dock_size_or_magnification() {
    let low = Config {
        icon_size: 24,
        icon_tiles: true,
        dock_density: DockDensity::Normal,
        icon_tile_scale: 10,
        ..Config::default()
    }
    .sanitized();
    assert_eq!(low.icon_tile_scale, ICON_TILE_SCALE_RANGE.0);
    assert_eq!(low.effective_icon_size(), ICON_SIZE_RANGE.0);

    let high = Config {
        icon_size: 88,
        icon_tiles: true,
        dock_density: DockDensity::Spacious,
        icon_tile_scale: 300,
        magnification: true,
        magnified_size: 80,
        ..Config::default()
    }
    .sanitized();
    assert_eq!(high.icon_tile_scale, ICON_TILE_SCALE_RANGE.1);
    assert_eq!(high.effective_icon_size(), 88);
    assert_eq!(high.max_scale(), 1.0);
}

#[test]
fn missing_icon_tile_scale_in_old_config_defaults_to_100() -> Result<(), serde_json::Error> {
    let config: Config = serde_json::from_str(r#"{"iconTiles":true}"#)?;
    assert_eq!(config.icon_tile_scale, DEFAULT_ICON_TILE_SCALE);
    assert_eq!(config.effective_icon_size(), config.icon_size);
    Ok(())
}

#[test]
fn genie_should_be_on_by_default() {
    assert!(Config::default().genie);
    assert_eq!(Config::default().genie_speed, GenieSpeed::Fast);
}

#[test]
fn the_dock_stays_at_the_bottom_unless_moved() {
    for json in [r#"{}"#, r#"{"dockPosition":"top"}"#] {
        let config: Config = serde_json::from_str(json).unwrap_or_default();
        assert_eq!(config.dock_position, DockPosition::Bottom);
    }
    let left: Config = serde_json::from_str(r#"{"dockPosition":"left"}"#).unwrap_or_default();
    assert_eq!(left.dock_position, DockPosition::Left);
}

#[test]
fn the_appearance_follows_windows_unless_chosen() {
    // Files from before the setting, and themes from newer versions.
    for json in [r#"{}"#, r#"{"appearance":"sepia"}"#] {
        let config: Config = serde_json::from_str(json).unwrap_or_default();
        assert_eq!(config.appearance, Appearance::Auto);
    }
    let frosted: Config = serde_json::from_str(r#"{"appearance":"frosted"}"#).unwrap_or_default();
    assert_eq!(frosted.appearance, Appearance::Frosted);
}

#[test]
fn the_menu_bar_shares_the_dock_theme_unless_given_its_own() -> Result<(), serde_json::Error> {
    // Files from before the setting, and an explicit "same as the dock".
    for json in [
        r#"{"appearance":"aurora"}"#,
        r#"{"menuBarAppearance":null}"#,
    ] {
        let config: Config = serde_json::from_str(json)?;
        assert_eq!(config.menu_bar_appearance, None);
    }
    let own: Config =
        serde_json::from_str(r#"{"appearance":"aurora","menuBarAppearance":"dark"}"#)?;
    assert_eq!(
        (own.appearance, own.menu_bar_appearance),
        (Appearance::LiquidGlass, Some(Appearance::Dark))
    );
    assert_eq!(
        serde_json::from_str::<Config>(&serde_json::to_string(&own)?)?,
        own
    );
    // A theme from a newer version reads as automatic, as for the dock.
    let newer: Config = serde_json::from_str(r#"{"menuBarAppearance":"sepia"}"#)?;
    assert_eq!(newer.menu_bar_appearance, Some(Appearance::Auto));
    Ok(())
}

#[test]
fn aurora_migrates_to_liquid_glass_for_both_surfaces() -> Result<(), serde_json::Error> {
    let old: Config = serde_json::from_str(
        r#"{"appearance":"aurora","menuBarAppearance":"aurora","iconSize":64}"#,
    )?;
    assert_eq!(old.appearance, Appearance::LiquidGlass);
    assert_eq!(old.menu_bar_appearance, Some(Appearance::LiquidGlass));
    assert_eq!(old.icon_size, 64);
    let saved = serde_json::to_value(&old)?;
    assert_eq!(saved["appearance"], "liquidGlass");
    assert_eq!(saved["menuBarAppearance"], "liquidGlass");
    assert_eq!(serde_json::from_value::<Config>(saved)?, old);
    Ok(())
}

#[test]
fn dock_clock_is_off_and_cards_keep_their_dragged_order() {
    use DockWidget::{Clock, Weather};
    let read = |json: &str| serde_json::from_str::<Config>(json).unwrap_or_default();
    assert!(!Config::default().dock_clock);
    assert!(!read("{}").weather_compact);
    assert!(read(r#"{"weatherCompact":true}"#).weather_compact);
    assert_eq!(read("{}").weather_style, WeatherStyle::Sky);
    assert_eq!(
        read(r#"{"weatherStyle":"glass"}"#).weather_style,
        WeatherStyle::Glass
    );
    assert_eq!(
        read(r#"{"weatherStyle":"neon"}"#).weather_style,
        WeatherStyle::Sky
    );
    assert_eq!(read("{}").dock_widgets(), [Weather]);
    assert_eq!(
        read(r#"{"dockClock":true}"#).dock_widgets(),
        [Clock, Weather]
    );
    let dragged = r#"{"dockClock":true,"dockWidgetOrder":["weather","clock"]}"#;
    assert_eq!(read(dragged).dock_widgets(), [Weather, Clock]);
    // Unknown, repeated and missing cards.
    let odd = r#"{"dockClock":true,"dockWidgetOrder":["radar","weather","weather"]}"#;
    assert_eq!(read(odd).dock_widgets(), [Clock, Weather]);
    let hidden = r#"{"weather":false,"dockClock":true,"dockWidgetOrder":["weather","clock"]}"#;
    assert_eq!(read(hidden).dock_widgets(), [Clock]);
}

#[test]
fn the_tray_order_keeps_64_bit_ids_and_drops_what_is_not_one() {
    let read = |json: &str| serde_json::from_str::<Config>(json).unwrap_or_default();
    assert!(read("{}").tray_order().is_empty());
    let odd = read(r#"{"menuBarTrayOrder":["18446744073709551615","x","7","7"]}"#).sanitized();
    assert_eq!(odd.tray_order(), [u64::MAX, 7]);
    assert_eq!(odd.menu_bar_tray_order, ["18446744073709551615", "7"]);
}

#[test]
fn dock_music_is_opt_in_auto_hides_when_idle_and_keeps_dragged_order() {
    use DockWidget::{Clock, Media, Weather};
    let read = |json: &str| serde_json::from_str::<Config>(json).unwrap_or_default();
    assert!(!Config::default().dock_music);
    assert!(!read("{}").dock_music);

    let enabled = read(r#"{"dockMusic":true,"dockClock":true}"#);
    assert!(enabled.dock_music);
    assert_eq!(enabled.dock_widgets(), [Clock, Weather, Media]);
    assert_eq!(
        enabled.dock_widgets_showing(|widget| widget != Media),
        [Clock, Weather]
    );

    let reordered = read(
        r#"{"dockMusic":true,"dockClock":true,"dockWidgetOrder":["media","weather","clock"]}"#,
    );
    assert_eq!(reordered.dock_widgets(), [Media, Weather, Clock]);
    assert_eq!(
        reordered.dock_widgets_showing(|widget| widget != Media),
        [Weather, Clock]
    );
}

#[test]
fn dock_usage_is_opt_in_apart_from_the_bar_and_can_go_anywhere() {
    use DockWidget::{Clock, Media, Usage, Weather};
    let read = |json: &str| serde_json::from_str::<Config>(json).unwrap_or_default();
    // The menu bar's own reader is on by default; the Dock's card is not.
    assert!(read("{}").ai_usage && !read("{}").dock_usage);
    let all = read(r#"{"dockUsage":true,"dockMusic":true,"dockClock":true}"#);
    assert_eq!(all.dock_widgets(), [Clock, Weather, Media, Usage]);
    let dragged = read(r#"{"dockUsage":true,"dockWidgetOrder":["usage","weather"]}"#);
    assert_eq!(dragged.dock_widgets(), [Usage, Weather]);
    assert_eq!(
        dragged.dock_widgets_showing(|widget| widget != Usage),
        [Weather]
    );
}

#[test]
fn dock_status_is_opt_in_and_keeps_dragged_order() {
    use DockWidget::{Clock, Media, Status, Weather};
    let read = |json: &str| serde_json::from_str::<Config>(json).unwrap_or_default();
    assert!(!Config::default().dock_status);
    assert!(!read("{}").dock_status);

    let enabled = read(r#"{"dockStatus":true,"dockClock":true,"dockMusic":true}"#);
    assert!(enabled.dock_status);
    assert_eq!(enabled.dock_widgets(), [Clock, Weather, Media, Status]);

    let reordered = read(
        r#"{"dockStatus":true,"dockClock":true,"dockWidgetOrder":["status","clock","weather"]}"#,
    );
    assert_eq!(reordered.dock_widgets(), [Status, Clock, Weather]);
}

#[test]
fn dock_system_monitor_is_opt_in_and_keeps_dragged_order() {
    use DockWidget::{Clock, Monitor, Status, Weather};
    let read = |json: &str| serde_json::from_str::<Config>(json).unwrap_or_default();
    assert!(!Config::default().dock_system_monitor);
    assert!(!read("{}").dock_system_monitor);

    let enabled = read(
        r#"{"dockSystemMonitor":true,"dockMonitor":"display-1","dockClock":true,"dockStatus":true}"#,
    );
    assert!(enabled.dock_system_monitor);
    assert_eq!(enabled.dock_monitor.as_deref(), Some("display-1"));
    assert_eq!(enabled.dock_widgets(), [Clock, Weather, Monitor, Status]);

    let reordered = read(
        r#"{"dockSystemMonitor":true,"dockClock":true,"dockWidgetOrder":["monitor","clock","weather"]}"#,
    );
    assert_eq!(reordered.dock_widgets(), [Monitor, Clock, Weather]);
}

#[test]
fn window_previews_default_to_multiple_windows_and_keep_saved_choices() {
    let read = |json: &str| serde_json::from_str::<Config>(json).unwrap_or_default();
    assert_eq!(read("{}").window_previews, WindowPreviews::Multiple);
    assert_eq!(
        read(r#"{"windowPreviews":"later"}"#).window_previews,
        WindowPreviews::Always
    );
    assert_eq!(
        read(r#"{"windowPreviews":"multiple"}"#).window_previews,
        WindowPreviews::Multiple
    );
    assert_eq!(
        read(r#"{"windowPreviews":"never"}"#).window_previews,
        WindowPreviews::Never
    );
    let saved = serde_json::to_value(Config::default()).unwrap_or_default();
    assert_eq!(saved["windowPreviews"], "multiple");
}

#[test]
fn click_shows_windows_defaults_on_and_keeps_the_macos_choice() {
    let read = |json: &str| serde_json::from_str::<Config>(json).unwrap_or_default();
    assert!(read("{}").click_shows_windows);
    assert!(!read(r#"{"clickShowsWindows":false}"#).click_shows_windows);
    let saved = serde_json::to_value(Config::default()).unwrap_or_default();
    assert_eq!(saved["clickShowsWindows"], true);
}

#[test]
fn genie_speed_defaults_to_fast_and_preserves_saved_choices() {
    let missing: Config = serde_json::from_str(r#"{}"#).unwrap_or_default();
    assert_eq!(missing.genie_speed, GenieSpeed::Fast);

    let unknown: Config = serde_json::from_str(r#"{"genieSpeed":"warp"}"#).unwrap_or_default();
    assert_eq!(unknown.genie_speed, GenieSpeed::Fast);

    let normal: Config = serde_json::from_str(r#"{"genieSpeed":"normal"}"#).unwrap_or_default();
    assert_eq!(normal.genie_speed, GenieSpeed::Normal);

    let fast: Config = serde_json::from_str(r#"{"genieSpeed":"fast"}"#).unwrap_or_default();
    assert_eq!(fast.genie_speed, GenieSpeed::Fast);

    let faster: Config = serde_json::from_str(r#"{"genieSpeed":"faster"}"#).unwrap_or_default();
    assert_eq!(faster.genie_speed, GenieSpeed::Faster);
    assert!(GenieSpeed::Faster.seconds() < GenieSpeed::Fast.seconds());
    assert!(GenieSpeed::Fast.seconds() < GenieSpeed::Normal.seconds());
}

#[test]
fn display_scope_preserves_older_defaults_and_round_trips_without_changing_other_choices()
-> Result<(), serde_json::Error> {
    let old: Config = serde_json::from_str(
        r#"{"dockAllDisplays":true,"showOtherWorkspaces":true,"pinned":["editor"]}"#,
    )?;
    assert_eq!(old.dock_apps, DockApps::All);
    let selected = Config {
        dock_apps: DockApps::Display,
        ..old
    };
    assert_eq!(
        serde_json::from_str::<Config>(&serde_json::to_string(&selected)?)?,
        selected
    );
    assert!(selected.dock_all_displays && selected.show_other_workspaces);
    assert_eq!(selected.pinned, ["editor"]);
    assert_eq!(
        serde_json::from_str::<Config>(r#"{"dockApps":"future-mode"}"#)?.dock_apps,
        DockApps::All
    );
    Ok(())
}

#[test]
fn quotes_are_off_by_default_and_kept_short_and_clean() -> Result<(), serde_json::Error> {
    let older: Config = serde_json::from_str("{}")?;
    assert!(!older.menu_bar_quote && older.quotes.is_empty());
    let mut quotes = vec![
        "  You got this!\n".to_owned(),
        " \t".into(),
        "é".repeat(200),
    ];
    quotes.extend((0..9).map(|n| format!("Quote {n}")));
    let kept = Config {
        quotes,
        ..Config::default()
    }
    .sanitized()
    .quotes;
    assert_eq!(kept.len(), crate::MAX_QUOTES);
    assert_eq!(kept[0], "You got this!");
    assert_eq!(kept[1].chars().count(), crate::MAX_QUOTE_CHARS);
    Ok(())
}

#[test]
fn the_dock_quote_is_opt_in_and_takes_no_room_without_phrases() {
    use DockWidget::{Clock, Quote, Weather};
    let read = |json: &str| serde_json::from_str::<Config>(json).unwrap_or_default();
    assert!(!read("{}").dock_quote);
    assert_eq!(read(r#"{"dockQuote":true}"#).dock_widgets(), [Weather]);
    let shown = read(
        r#"{"dockQuote":true,"quotes":["Hi"],"dockClock":true,"dockWidgetOrder":["quote","clock"]}"#,
    );
    // The bar's own switch stays apart.
    assert!(!shown.menu_bar_quote);
    assert_eq!(shown.dock_widgets()[0], Quote);
    assert!(shown.dock_widgets().contains(&Clock));
}
