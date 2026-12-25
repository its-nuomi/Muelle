use super::*;
use crate::{DockGroup, DockPosition, FolderSort, FolderView, Language, PinnedFolder};

fn scratch(name: &str) -> PathBuf {
    let folder = env::temp_dir().join(format!("muelle-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    folder.join("config.json")
}

#[test]
fn load_should_return_none_when_file_is_missing() {
    assert_eq!(load(&scratch("missing")).ok(), Some(None));
}

#[test]
fn save_then_load_should_round_trip() {
    let path = scratch("round-trip");
    let config = Config {
        pinned: vec!["explorer".into()],
        ..Config::default()
    };
    save(&path, &config).ok();
    assert_eq!(load(&path).ok(), Some(Some(config)));
}

#[test]
fn settings_patch_keeps_dock_edits_made_since_opening() -> Result<(), ConfigError> {
    let path = scratch("settings-patch");
    let initial = Config::default();
    save(&path, &initial)?;
    update(&path, |saved| {
        let mut config = saved.unwrap_or_default();
        config.auto_hide = true;
        config.pinned.push("browser".into());
        Ok(config)
    })?;
    let patch = serde_json::Map::from_iter([
        ("iconSize".into(), 64.into()),
        ("pinned".into(), serde_json::Value::Array(Vec::new())),
    ]);
    let saved = update_preferences(&path, patch)?;
    assert!(saved.auto_hide);
    assert_eq!(saved.pinned, ["browser"]);
    assert_eq!(saved.icon_size, 64);
    Ok(())
}

#[test]
fn accessory_monitoring_is_opt_in_and_its_preference_round_trips() -> Result<(), ConfigError> {
    let path = scratch("accessory-monitoring");
    assert!(!Config::default().accessory_battery);
    for enabled in [true, false] {
        let saved = update_preferences(
            &path,
            serde_json::Map::from_iter([("accessoryBattery".into(), enabled.into())]),
        )?;
        assert_eq!(saved.accessory_battery, enabled);
        assert_eq!(
            load(&path)?.map(|config| config.accessory_battery),
            Some(enabled)
        );
    }
    Ok(())
}

#[test]
fn retired_status_overrides_are_ignored_without_changing_other_preferences()
-> Result<(), ConfigError> {
    let path = scratch("retired-status-overrides");
    save(&path, &Config::default())?;
    for old in [serde_json::Value::Null, false.into(), true.into()] {
        let mut patch = serde_json::Map::from_iter([
            ("menuBarSearch".into(), old.clone()),
            ("menuBarTaskView".into(), old.clone()),
            ("menuBarWidgets".into(), old.clone()),
            ("menuBarBatteryPercent".into(), old),
            ("showStart".into(), false.into()),
            ("accessoryBattery".into(), true.into()),
        ]);
        // Exercise loading an existing file, then saving a Settings patch.
        fs::write(&path, serde_json::to_vec(&patch)?).map_err(|source| ConfigError::Io {
            path: path.clone(),
            source,
        })?;
        let loaded = load(&path)?.unwrap_or_default();
        assert!(!loaded.show_start && loaded.accessory_battery);
        patch.insert("iconSize".into(), 64.into());
        let saved = update_preferences(&path, patch)?;
        assert!(!saved.show_start && saved.accessory_battery);
        assert_eq!(saved.icon_size, 64);
        let json = serde_json::to_value(load(&path)?.unwrap_or_default())?;
        for key in [
            "menuBarSearch",
            "menuBarTaskView",
            "menuBarWidgets",
            "menuBarBatteryPercent",
        ] {
            assert!(json.get(key).is_none(), "retired override {key}");
        }
    }
    Ok(())
}

#[test]
fn settings_patch_keeps_the_dock_groups() -> Result<(), ConfigError> {
    let path = scratch("settings-patch-groups");
    let group = DockGroup {
        id: "muelle:group:1".into(),
        apps: vec!["a".into(), "b".into()],
    };
    save(
        &path,
        &Config {
            pinned: vec![group.id.clone()],
            groups: vec![group.clone()],
            ..Config::default()
        },
    )?;
    let patch = serde_json::Map::from_iter([
        ("iconSize".into(), 64.into()),
        ("groups".into(), serde_json::Value::Array(Vec::new())),
    ]);
    let saved = update_preferences(&path, patch)?;
    assert_eq!(saved.groups, [group]);
    assert_eq!(saved.icon_size, 64);
    Ok(())
}

#[test]
fn a_busy_writer_keeps_the_last_complete_configuration() -> Result<(), ConfigError> {
    let path = scratch("write-contention");
    let original = Config::default();
    save(&path, &original)?;
    let _writer = lock_for_write(&path)?;
    let result = update(&path, |_| panic!("contending writer cannot edit"));
    assert!(
        matches!(result, Err(ConfigError::Io { source, .. }) if source.kind() == io::ErrorKind::WouldBlock)
    );
    assert_eq!(load(&path)?, Some(original));
    Ok(())
}

#[cfg(windows)]
#[test]
fn settings_save_survives_a_brief_windows_reader_blocking_replacement()
-> Result<(), Box<dyn std::error::Error>> {
    use std::os::windows::fs::OpenOptionsExt;
    let path = scratch("windows-reader");
    let initial = Config {
        pinned: vec!["editor".into()],
        ..Config::default()
    };
    save(&path, &initial)?;
    // Model a reader/scanner that permits read/write but omits FILE_SHARE_DELETE.
    let reader = File::options().read(true).share_mode(3).open(&path)?;
    let release = thread::spawn(move || {
        thread::sleep(Duration::from_millis(30));
        drop(reader);
    });
    let saved = update_preferences(
        &path,
        serde_json::Map::from_iter([("iconSize".into(), 64.into())]),
    );
    assert!(release.join().is_ok());
    let saved = saved?;
    assert_eq!(saved.icon_size, 64);
    assert_eq!(saved.pinned, initial.pinned);
    assert_eq!(load(&path)?, Some(saved));
    Ok(())
}

#[cfg(windows)]
#[test]
fn persistent_replacement_failure_reports_the_cause_and_preserves_saved_preferences()
-> Result<(), Box<dyn std::error::Error>> {
    use std::os::windows::fs::OpenOptionsExt;
    let path = scratch("persistent-reader");
    let initial = Config::default();
    save(&path, &initial)?;
    let reader = File::options().read(true).share_mode(3).open(&path)?;
    let patch = || serde_json::Map::from_iter([("weather".into(), true.into())]);
    let error = update_preferences(&path, patch())
        .err()
        .ok_or("replacement must fail while the reader holds the saved file")?;
    assert!(error.to_string().contains("(os error 5)"));
    assert_eq!(load(&path)?, Some(initial));
    drop(reader);
    assert!(update_preferences(&path, patch())?.weather);
    Ok(())
}

#[test]
fn a_byte_order_mark_does_not_make_a_valid_file_unreadable() -> Result<(), ConfigError> {
    // Notepad on older Windows 10 and PowerShell 5.1's UTF8 encoding add one.
    let path = scratch("bom");
    save(&path, &Config::default())?;
    let text = fs::read_to_string(&path).map_err(|source| ConfigError::Io {
        path: path.clone(),
        source,
    })?;
    fs::write(&path, format!("\u{feff}{text}")).map_err(|source| ConfigError::Io {
        path: path.clone(),
        source,
    })?;
    assert_eq!(load(&path)?, Some(Config::default()));
    Ok(())
}

#[test]
fn an_unreadable_file_is_set_aside_instead_of_blocking_every_save()
-> Result<(), Box<dyn std::error::Error>> {
    // Issue #98: an empty or zero-filled file (as a power cut can leave)
    // made every later save fail, so no setting could ever change.
    for (name, broken) in [
        ("empty", Vec::new()),
        ("zeros", vec![0u8; 512]),
        ("garbage", b"{\"iconSize\": 4".to_vec()),
    ] {
        let path = scratch(&format!("unreadable-{name}"));
        fs::create_dir_all(path.parent().ok_or("parent")?)?;
        fs::write(&path, &broken)?;
        assert!(matches!(load(&path), Err(ConfigError::Parse { .. })));
        let saved = update_preferences(
            &path,
            serde_json::Map::from_iter([("iconSize".into(), 64.into())]),
        )?;
        assert_eq!(saved.icon_size, 64);
        assert_eq!(load(&path)?, Some(saved));
        // The unreadable copy is kept for repair, never deleted.
        assert_eq!(fs::read(path.with_extension("json.corrupt"))?, broken);
    }
    Ok(())
}

#[test]
fn load_fills_missing_fields_and_preserves_legacy_visibility() {
    let path = scratch("partial");
    save(&path, &Config::default()).ok();
    fs::write(&path, "{}").ok();
    assert_eq!(
        load(&path).ok(),
        Some(Some(Config {
            smart_hide: false,
            ..Config::default()
        }))
    );
}

#[test]
fn load_should_give_older_files_the_new_behavior_defaults() {
    let path = scratch("before-behavior");
    save(&path, &Config::default()).ok();
    fs::write(&path, r#"{"version":1,"iconSize":56}"#).ok();
    let config = load(&path).ok().flatten().unwrap_or_default();
    assert_eq!(config.icon_size, 56);
    assert!(config.show_indicators && config.show_recents && config.bounce_on_open);
    assert!(config.check_updates);
    // Files from before automatic updates get them, like new installs.
    assert!(config.auto_update);
    assert!(config.ai_usage);
    assert!(config.menu_bar_music);
    assert!(!config.accessory_battery);
    assert!(!config.show_minimized);
    assert!(config.jump_lists);
}

#[test]
fn load_should_read_dock_groups() {
    let path = scratch("groups");
    save(&path, &Config::default()).ok();
    fs::write(
        &path,
        r#"{"pinned":["a","muelle:group:1"],"groups":[{"id":"muelle:group:1","apps":["b","c"]}]}"#,
    )
    .ok();
    let config = load(&path).ok().flatten().unwrap_or_default();
    assert_eq!(
        config.groups,
        [DockGroup {
            id: "muelle:group:1".into(),
            apps: vec!["b".into(), "c".into()],
        }]
    );
}

#[test]
fn load_should_read_show_minimized() {
    let path = scratch("show-minimized");
    save(&path, &Config::default()).ok();
    fs::write(&path, r#"{"showMinimized":true}"#).ok();
    let config = load(&path).ok().flatten().unwrap_or_default();
    assert!(config.show_minimized);
}

#[test]
fn load_should_read_turned_off_update_checks() {
    let path = scratch("no-update-checks");
    save(&path, &Config::default()).ok();
    fs::write(&path, r#"{"checkUpdates":false}"#).ok();
    let config = load(&path).ok().flatten().unwrap_or_default();
    assert!(!config.check_updates);
}

#[test]
fn load_should_read_the_behavior_settings() {
    let path = scratch("behavior");
    save(&path, &Config::default()).ok();
    fs::write(
        &path,
        r#"{"activeAppClick":"nothing","showRecents":false,"bounceOnOpen":false}"#,
    )
    .ok();
    let config = load(&path).ok().flatten().unwrap_or_default();
    assert!(!config.show_recents && !config.bounce_on_open);
}

#[test]
fn load_should_read_french() {
    let path = scratch("french");
    save(&path, &Config::default()).ok();
    fs::write(&path, r#"{"language":"fr"}"#).ok();
    let config = load(&path).ok().flatten().unwrap_or_default();
    assert_eq!(config.language, Language::Fr);
}

#[test]
fn load_should_read_german() {
    let path = scratch("german");
    save(&path, &Config::default()).ok();
    fs::write(&path, r#"{"language":"de"}"#).ok();
    let config = load(&path).ok().flatten().unwrap_or_default();
    assert_eq!(config.language, Language::De);
}

#[test]
fn load_should_read_an_unknown_language_as_auto() {
    let path = scratch("unknown-language");
    save(&path, &Config::default()).ok();
    fs::write(&path, r#"{"language":"ja","iconSize":56}"#).ok();
    let config = load(&path).ok().flatten();
    assert_eq!(
        config.map(|config| (config.language, config.icon_size)),
        Some((Language::Auto, 56))
    );
}

#[test]
fn load_should_read_the_shortcuts_folder() {
    let path = scratch("shortcuts-folder");
    save(&path, &Config::default()).ok();
    fs::write(&path, r#"{"shortcutsFolder":"D:\\Racc"}"#).ok();
    let config = load(&path).ok().flatten().unwrap_or_default();
    assert_eq!(config.shortcuts_folder.as_deref(), Some(r"D:\Racc"));
}

#[test]
fn load_should_fail_on_invalid_json() {
    let path = scratch("invalid");
    save(&path, &Config::default()).ok();
    fs::write(&path, "esto no es json").ok();
    assert!(matches!(load(&path), Err(ConfigError::Parse { .. })));
}

#[test]
fn load_should_read_files_written_before_camel_case_keys() {
    let path = scratch("legacy-keys");
    save(&path, &Config::default()).ok();
    fs::write(&path, r#"{"version":1,"pinned":["a"],"auto_hide":true}"#).ok();
    let loaded = load(&path).ok().flatten();
    assert_eq!(loaded.map(|config| config.auto_hide), Some(true));
}

#[test]
fn pinned_folders_sanitize_dedup_and_survive_settings_patch() -> Result<(), ConfigError> {
    let dir = std::env::temp_dir().join(format!(
        "muelle-pinned-folders-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    let path = dir.join("config.json");
    let config = Config {
        pinned_folders: vec![
            PinnedFolder {
                path: r"  C:\Users\Demo\Projects\  ".into(),
                view: FolderView::Grid,
                sort: FolderSort::DateModified,
            },
            PinnedFolder {
                path: r"c:\users\demo\projects".into(),
                view: FolderView::Fan,
                sort: FolderSort::Name,
            },
            PinnedFolder {
                path: "   ".into(),
                view: FolderView::List,
                sort: FolderSort::Kind,
            },
            PinnedFolder {
                path: r"D:\".into(),
                view: FolderView::List,
                sort: FolderSort::DateAdded,
            },
        ],
        ..Config::default()
    };
    save(&path, &config)?;
    let Some(loaded) = load(&path)? else {
        return Err(ConfigError::Io {
            path,
            source: io::Error::new(io::ErrorKind::NotFound, "missing saved config"),
        });
    };
    assert_eq!(loaded.pinned_folders.len(), 2);
    assert_eq!(loaded.pinned_folders[0].path, r"C:\Users\Demo\Projects");
    assert_eq!(loaded.pinned_folders[0].view, FolderView::Grid);
    assert_eq!(loaded.pinned_folders[0].sort, FolderSort::DateModified);
    assert_eq!(loaded.pinned_folders[1].path, r"D:\");
    assert_eq!(loaded.pinned_folders[1].view, FolderView::List);
    assert_eq!(loaded.pinned_folders[1].sort, FolderSort::DateAdded);

    let patch = serde_json::Map::from_iter([
        ("pinnedFolders".into(), serde_json::Value::Array(Vec::new())),
        ("autoHide".into(), serde_json::Value::Bool(true)),
    ]);
    let saved = update_preferences(&path, patch)?;
    assert_eq!(saved.pinned_folders, loaded.pinned_folders);
    assert!(saved.auto_hide);

    let future: Config = serde_json::from_str(
        r#"{"pinnedFolders":[{"path":"C:\\Work","view":"future","sort":"future"}]}"#,
    )
    .map_err(|source| ConfigError::Parse {
        path: path.clone(),
        source,
    })?;
    assert_eq!(future.pinned_folders[0].view, FolderView::Grid);
    assert_eq!(future.pinned_folders[0].sort, FolderSort::Name);
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn dock_position_by_display_resolves_sanitizes_and_updates_via_settings() -> Result<(), ConfigError>
{
    let dir = std::env::temp_dir().join(format!(
        "muelle-display-pos-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    let path = dir.join("config.json");
    let mut overrides = std::collections::BTreeMap::new();
    overrides.insert("DISPLAY-A".into(), DockPosition::Left);
    overrides.insert("display-b".into(), DockPosition::Right);
    overrides.insert(" \n ".into(), DockPosition::Left);
    let config = Config {
        dock_position: DockPosition::Bottom,
        dock_all_displays: true,
        dock_position_by_display: overrides,
        ..Config::default()
    };
    save(&path, &config)?;
    let Some(loaded) = load(&path)? else {
        return Err(ConfigError::Io {
            path,
            source: io::Error::new(io::ErrorKind::NotFound, "missing saved config"),
        });
    };
    assert_eq!(loaded.dock_position_by_display.len(), 2);
    assert_eq!(
        loaded.dock_position_for(Some("display-a")),
        DockPosition::Left
    );
    assert_eq!(
        loaded.dock_position_for(Some("DISPLAY-B")),
        DockPosition::Right
    );
    assert_eq!(
        loaded.dock_position_for(Some("display-c")),
        DockPosition::Bottom
    );

    let single = Config {
        dock_all_displays: false,
        ..loaded.clone()
    };
    assert_eq!(
        single.dock_position_for(Some("display-a")),
        DockPosition::Bottom
    );

    let patch = serde_json::Map::from_iter([(
        "dockPositionByDisplay".into(),
        serde_json::json!({ "DISPLAY-A": "right" }),
    )]);
    let updated = update_preferences(&path, patch)?;
    assert_eq!(
        updated.dock_position_for(Some("display-a")),
        DockPosition::Right
    );
    assert_eq!(
        updated.dock_position_for(Some("display-b")),
        DockPosition::Bottom
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
