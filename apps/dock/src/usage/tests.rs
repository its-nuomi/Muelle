use super::*;
use super::{
    claude::parse_claude,
    clients::{ActiveClients, console_image},
    codex::{parse_codex, parse_local_codex},
    gemini::{agy_executable, parse_antigravity, parse_antigravity_legacy, parse_gemini},
    monitor::{ANTIGRAVITY_REFRESH_INTERVAL, RefreshPlan, merge, plan_refresh},
    opencode::{opencode_auth_path, opencode_key, opencode_token, parse_opencode},
    zai::{parse_zai, zai_key, zai_token},
};
use serde_json::json;
use std::{fs, path::Path, time::UNIX_EPOCH};

#[test]
fn claude_native_console_and_desktop_images_are_distinguished_without_path_guesses()
-> anyhow::Result<()> {
    let path = env::temp_dir().join(format!("muelle-claude-pe-{}.exe", std::process::id()));
    struct Fixture(PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }
    let file = Fixture(path);
    let mut image = vec![0u8; 64 + 94];
    image[..2].copy_from_slice(b"MZ");
    image[60..64].copy_from_slice(&64u32.to_le_bytes());
    image[64..68].copy_from_slice(b"PE\0\0");
    for (subsystem, console) in [(2u16, false), (3, true)] {
        image[156..158].copy_from_slice(&subsystem.to_le_bytes());
        fs::write(&file.0, &image)?;
        assert_eq!(console_image(&file.0), Some(console));
    }
    fs::write(&file.0, b"MZ")?;
    assert_eq!(console_image(&file.0), None);
    Ok(())
}

#[test]
fn claude_real_quota_preserves_zero_and_reset_times() {
    let windows = parse_claude(&json!({
        "five_hour": {"utilization":0.0,"resets_at":"2026-11-23T03:00:00Z"},
        "seven_day": {"utilization":32.0,"resets_at":"2026-11-29T03:00:00Z"}
    }));
    assert_eq!(windows.len(), 2);
    assert_eq!(windows[0].used_percent, 0);
    assert!(windows[0].resets_at.is_some());
}

#[test]
fn opencode_go_reads_official_absolute_resets_and_rejects_overflowing_legacy_dates() {
    let windows = parse_opencode(&json!({"usage": {
        "rolling": {"percent": 15, "resetsAt": "2026-11-20T22:00:00Z"},
        "weekly": {"percent": 35, "resets_at": "2026-11-23T00:00:00Z"},
        "monthly": {"percent": 50, "resetInSec": i64::MAX}
    }}));
    assert_eq!(windows.len(), 3);
    assert_eq!(
        windows[0]
            .resets_at
            .map(|time| time.to_rfc3339())
            .as_deref(),
        Some("2026-11-20T22:00:00+00:00")
    );
    assert!(windows[1].resets_at.is_some());
    assert!(windows[2].resets_at.is_none());
}

#[test]
fn opencode_only_shows_measured_go_quotas_for_a_running_client() {
    let mut snapshot = Snapshot::default();
    let mut active = ActiveProviders::default();
    active.0[Provider::OpenCode as usize] = true;
    active.0[Provider::Claude as usize] = true;
    assert!(!snapshot.visible_providers(active).has(Provider::OpenCode));
    assert!(!snapshot.visible_providers(active).has(Provider::Claude));
    snapshot.providers[Provider::OpenCode as usize] = ready(parse_opencode(&json!({"usage": {
        "rolling": {"percent": 15}, "weekly": {"percent": 35}, "monthly": {"percent": 50}
    }})));
    assert!(snapshot.visible_providers(active).has(Provider::OpenCode));
    assert_eq!(Provider::OpenCode.name(), "OpenCode Go");
    assert_eq!(snapshot.get(Provider::OpenCode).compact_text(), "15%");
    assert_eq!(snapshot.get(Provider::OpenCode).bar_text(false), "15%");
    assert_eq!(snapshot.get(Provider::OpenCode).bar_text(true), "15% · 35%");
    assert_eq!(snapshot.get(Provider::OpenCode).windows.len(), 3);
    active.0[Provider::OpenCode as usize] = false;
    assert!(!snapshot.visible_providers(active).has(Provider::OpenCode));
}

#[test]
fn opencode_missing_or_invalid_windows_never_become_a_quota() {
    for value in [
        json!({"balance": 20}),
        json!({"usage": {}}),
        json!({"usage": {"rolling": {"percent": null}}}),
        json!({"usage": {"rolling": {"percent": -1}}}),
        json!({"usage": {"rolling": {"percent": 150}}}),
    ] {
        assert!(parse_opencode(&value).is_empty());
    }
    let zero = parse_opencode(&json!({"usage": {"rolling": {"percent": 0}}}));
    assert_eq!(zero.len(), 1);
    assert_eq!(zero[0].used_percent, 0);
}

#[test]
fn opencode_failed_refresh_keeps_measured_quotas_stale_but_logout_clears_them() {
    let mut previous = ready(parse_opencode(
        &json!({"usage": {"rolling": {"percent": 42}}}),
    ));
    let fetched_at = previous.fetched_at;
    merge(&mut previous, unavailable());
    assert!(previous.state == State::Unavailable);
    assert_eq!(previous.compact_text(), "42%");
    assert_eq!(previous.fetched_at, fetched_at);
    merge(&mut previous, sign_in());
    assert!(previous.windows.is_empty());
}

#[test]
fn claude_missing_window_does_not_become_zero() {
    let windows = parse_claude(
        &json!({"five_hour": null, "seven_day": {"utilization": 24.6, "resets_at": "2026-11-16T13:00:00Z"}}),
    );
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0].used_percent, 25);
}

#[test]
fn codex_weekly_only_primary_keeps_its_duration() {
    let windows = parse_codex(
        &json!({"rate_limit": {"primary_window": {"used_percent": 61, "limit_window_seconds": 604800, "reset_at": 1794834000}, "secondary_window": null}}),
    );
    assert_eq!(windows[0].title(), "7 d");
}

#[test]
fn invalid_percentage_is_ignored() {
    let windows = parse_codex(
        &json!({"rate_limit": {"primary_window": {"used_percent": 143, "limit_window_seconds": 18000}}}),
    );
    assert!(windows.is_empty());
}

#[test]
fn local_codex_weekly_window_is_classified_by_duration() {
    let windows = parse_local_codex(
        &json!({"primary": {"used_percent": 33, "window_minutes": 10080, "resets_at": 1794834000}}),
    );
    assert_eq!(windows[0].title(), "7 d");
}

#[test]
fn opencode_ignores_unmeasured_lanes() {
    let windows = parse_opencode(&json!({"usage": {
        "rolling": {"percent": 19, "resetInSec": 1200},
        "weekly": {"resetInSec": 6000},
        "monthly": {"percent": 33}
    }}));
    assert_eq!(windows.len(), 2);
    assert_eq!(windows[0].title(), "5 h");
    assert!(windows[0].resets_at.is_some());
    assert_eq!(windows[1].title(), "30 d");
}

#[test]
fn opencode_go_credentials_ignore_saved_zen_keys() {
    let auth = json!({
        "opencode-go": {"type": "api", "key": "go-fixture"},
        "opencode": {"type": "api", "key": "zen-fixture"}
    });
    assert_eq!(opencode_key(None, Some(&auth)), Some("go-fixture"));
    assert_eq!(
        opencode_key(Some("explicit-fixture"), Some(&auth)),
        Some("explicit-fixture")
    );
    assert_eq!(opencode_key(Some("  "), Some(&auth)), Some("go-fixture"));
}

#[test]
fn opencode_never_reuses_oauth_dummy_keys_or_another_providers_credentials() {
    let auth = json!({
        "opencode-go": {"type": "oauth", "key": "wrong-type", "access": "oauth-fixture"},
        "opencode": {"type": "api", "key": "opencode-oauth-dummy-key"},
        "openai": {"type": "api", "key": "unrelated-fixture"}
    });
    assert_eq!(opencode_key(None, Some(&auth)), None);
    assert_eq!(opencode_key(Some("invalid\r\nheader"), Some(&auth)), None);
    let legacy = json!({"opencode": {"type": "api", "key": " legacy-fixture "}});
    assert_eq!(opencode_key(None, Some(&legacy)), None);
}

#[test]
fn opencode_reads_native_windows_xdg_storage_without_changing_environment() -> anyhow::Result<()> {
    let root = env::temp_dir().join(format!(
        "muelle-opencode-auth-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
    ));
    // This test owns only this newly created temporary directory.
    fs::create_dir(&root)?;
    let result = (|| -> anyhow::Result<()> {
        let data = root.join("custom-data");
        let home = root.join("home");
        let path = opencode_auth_path(Some(&data), Some(&home))
            .ok_or_else(|| anyhow::anyhow!("missing fixture path"))?;
        fs::create_dir_all(
            path.parent()
                .ok_or_else(|| anyhow::anyhow!("missing fixture parent"))?,
        )?;
        let original = br#"{"opencode-go":{"type":"api","key":"saved-go-fixture"}}"#;
        fs::write(&path, original)?;
        assert_eq!(
            opencode_token(None, Some(&data), Some(&home)).as_deref(),
            Some("saved-go-fixture")
        );
        assert_eq!(fs::read(&path)?, original);
        let default_path = home.join(".local/share/opencode/auth.json");
        assert_eq!(
            opencode_auth_path(None, Some(&home)),
            Some(default_path.clone())
        );
        fs::create_dir_all(
            default_path
                .parent()
                .ok_or_else(|| anyhow::anyhow!("missing default parent"))?,
        )?;
        fs::write(
            &default_path,
            br#"{"opencode":{"type":"api","key":"other-account-fixture"}}"#,
        )?;
        assert!(opencode_token(None, None, Some(&home)).is_none());
        fs::write(
            &default_path,
            br#"{"opencode-go":{"type":"api","key":"other-go-account-fixture"}}"#,
        )?;
        assert_eq!(
            opencode_token(None, None, Some(&home)).as_deref(),
            Some("other-go-account-fixture")
        );
        // A missing explicit account must not fall back to another directory.
        assert!(opencode_token(None, Some(&root.join("missing")), Some(&home)).is_none());
        assert!(opencode_auth_path(Some(Path::new("relative-store")), Some(&home)).is_none());
        // An explicitly configured environment key works without HOME.
        assert_eq!(
            opencode_token(Some("env-fixture"), None, None).as_deref(),
            Some("env-fixture")
        );
        Ok(())
    })();
    fs::remove_dir_all(&root)?;
    result
}

#[test]
fn antigravity_only_reports_measured_gemini_buckets() {
    let windows = parse_antigravity(&json!({"response": {"groups": [
        {"displayName": "Gemini Models", "buckets": [
            {"bucketId": "gemini-weekly", "window": "weekly", "remainingFraction": 0.75, "resetTime": "2026-11-20T00:00:00Z"},
            {"bucketId": "gemini-5h", "window": "5h", "remaining": {"remainingFraction": 0.2, "resetTime": "2026-11-15T20:00:00Z"}},
            {"bucketId": "gemini-missing", "window": "5h"}
        ]},
        {"displayName": "Claude and GPT models", "buckets": [
            {"bucketId": "3p-5h", "window": "5h", "remainingFraction": 0.1}
        ]}
    ]}}));
    assert_eq!(windows.len(), 2);
    assert_eq!(windows[0].title(), "5 h");
    assert_eq!(windows[0].used_percent, 80);
    assert_eq!(windows[1].title(), "7 d");
    assert_eq!(windows[1].used_percent, 25);
}

#[test]
fn antigravity_cli_json_reports_measured_gemini_buckets_and_rejects_errors() {
    let windows = parse_antigravity(&json!({
        "status": "SUCCESS",
        "command": {
            "name": "usage",
            "data": {
                "groups": [
                    {
                        "name": "Gemini Models",
                        "buckets": [
                            {"id": "gemini-weekly", "window": "weekly", "remaining_fraction": 0.7255, "reset_time": "2026-12-30T03:32:50Z"},
                            {"id": "gemini-5h", "window": "5h", "remaining_fraction": 0.9802, "reset_time": "2026-12-24T16:57:16Z"},
                            {"id": "gemini-missing", "window": "5h"}
                        ]
                    },
                    {
                        "name": "Claude and GPT models",
                        "buckets": [
                            {"id": "3p-5h", "window": "5h", "remaining_fraction": 0.1}
                        ]
                    }
                ]
            }
        }
    }));
    assert_eq!(windows.len(), 2);
    assert_eq!(windows[0].title(), "5 h");
    assert_eq!(windows[0].used_percent, 2);
    assert!(windows[0].resets_at.is_some());
    assert_eq!(windows[1].title(), "7 d");
    assert_eq!(windows[1].used_percent, 27);
    assert!(windows[1].resets_at.is_some());

    let failed = parse_antigravity(&json!({
        "status": "ERROR",
        "command": {
            "name": "usage",
            "data": {
                "groups": [
                    {"name": "Gemini Models", "buckets": [
                        {"id": "gemini-5h", "window": "5h", "remaining_fraction": 0.5}
                    ]}
                ]
            }
        }
    }));
    assert!(failed.is_empty());
}

#[test]
fn antigravity_cli_executable_prefers_path_and_falls_back_to_local_app_data() -> anyhow::Result<()>
{
    let root = env::temp_dir().join(format!(
        "muelle-agy-path-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
    ));
    fs::create_dir(&root)?;
    let result = (|| -> anyhow::Result<()> {
        let local = root.join("local");
        let fallback = local.join("agy\\bin\\agy.exe");
        fs::create_dir_all(
            fallback
                .parent()
                .ok_or_else(|| anyhow::anyhow!("missing fallback parent"))?,
        )?;
        fs::write(&fallback, b"")?;

        assert_eq!(agy_executable(None, Some(&local)), Some(fallback.clone()));
        assert_eq!(agy_executable(None, Some(Path::new("relative"))), None);

        let path_dir = root.join("path-bin");
        fs::create_dir_all(&path_dir)?;
        let from_path = path_dir.join("agy.exe");
        fs::write(&from_path, b"")?;
        let joined = env::join_paths([&path_dir])?;
        assert_eq!(
            agy_executable(Some(joined.as_os_str()), Some(&local)),
            Some(from_path)
        );
        Ok(())
    })();
    fs::remove_dir_all(&root)?;
    result
}

#[test]
fn antigravity_refreshes_at_lower_cadence_without_blocking_other_providers() {
    let mut agy_only = ActiveClients::default();
    agy_only.providers.0[Provider::Gemini as usize] = true;
    agy_only.antigravity = true;

    let mut both = agy_only;
    both.providers.0[Provider::Codex as usize] = true;

    let five_min = std::time::Duration::from_secs(5 * 60);
    let antigravity = RefreshPlan {
        providers: agy_only.providers,
        antigravity: true,
    };
    let mut codex = RefreshPlan::default();
    codex.providers.0[Provider::Codex as usize] = true;

    // First detection of Antigravity runs immediately.
    assert_eq!(
        plan_refresh(agy_only, ActiveClients::default(), None, None, false),
        antigravity
    );

    // At 5 minutes, Antigravity alone stays idle until its lower cadence elapses.
    assert_eq!(
        plan_refresh(agy_only, agy_only, Some(five_min), Some(five_min), false),
        RefreshPlan::default()
    );

    // Manual refresh always queries Antigravity immediately.
    assert_eq!(
        plan_refresh(agy_only, agy_only, Some(five_min), Some(five_min), true),
        antigravity
    );

    // When Codex is also running, the 5-minute refresh skips Antigravity.
    assert_eq!(
        plan_refresh(both, both, Some(five_min), Some(five_min), false),
        codex
    );

    // Opening Codex while Antigravity is already fresh does not re-query Antigravity.
    assert_eq!(
        plan_refresh(both, agy_only, Some(five_min), Some(five_min), false),
        codex
    );

    // Once the Antigravity interval elapses, both refresh together.
    assert_eq!(
        plan_refresh(
            both,
            both,
            Some(five_min),
            Some(ANTIGRAVITY_REFRESH_INTERVAL),
            false,
        ),
        RefreshPlan {
            providers: both.providers,
            antigravity: true,
        }
    );
}

#[test]
fn antigravity_ide_uses_model_quota_without_inventing_cadence() {
    let windows = parse_antigravity_legacy(&json!({"userStatus": {
        "cascadeModelConfigData": {"clientModelConfigs": [
            {"label": "Gemini 3 Pro (High)", "quotaInfo": {"remainingFraction": 0.4, "resetTime": "2026-11-16T02:00:00Z"}},
            {"label": "Gemini 3 Flash", "quotaInfo": {"remainingFraction": 0.9}},
            {"label": "Claude Sonnet", "quotaInfo": {"remainingFraction": 0.1}},
            {"label": "Gemini 3 Flash Lite", "quotaInfo": {"remainingFraction": 0.05}}
        ]}
    }}));
    assert_eq!(windows.len(), 2);
    assert_eq!(windows[0].title(), "Pro");
    assert_eq!(windows[0].used_percent, 60);
    assert_eq!(windows[1].title(), "Flash");
    assert_eq!(windows[1].used_percent, 10);
}

#[test]
fn closing_another_provider_while_antigravity_is_fresh_updates_active_state() {
    let monitor = Monitor::new(0, 0);

    let mut both = ActiveClients::default();
    both.providers.0[Provider::Gemini as usize] = true;
    both.providers.0[Provider::Codex as usize] = true;
    both.antigravity = true;

    let mut agy_only = ActiveClients::default();
    agy_only.providers.0[Provider::Gemini as usize] = true;
    agy_only.antigravity = true;

    let now = std::time::Instant::now();
    monitor.last_started.set(Some(now));
    monitor.last_antigravity_started.set(Some(now));
    monitor.last_active.set(both);
    {
        let mut stored = monitor
            .current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        stored.providers[Provider::Gemini as usize] = ready(vec![Window {
            label: None,
            minutes: 300,
            used_percent: 12,
            resets_at: None,
        }]);
        stored.providers[Provider::Gemini as usize].antigravity = true;
    }
    *monitor
        .clients
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = (agy_only, Some(now));

    // Closing Codex while Antigravity is still within its 15-minute window
    // must not spawn a worker, yet still record the client transition without
    // clearing Antigravity's measured reading.
    monitor.refresh(false);
    assert!(!monitor.is_refreshing());
    assert!(monitor.last_active.get() == agy_only);
    assert_eq!(
        monitor.snapshot().get(Provider::Gemini).compact_text(),
        "12%"
    );

    let mut codex = RefreshPlan::default();
    codex.providers.0[Provider::Codex as usize] = true;

    // Reopening Codex before the 5-minute interval is now recognized as a
    // client change and refreshes Codex without re-querying Antigravity early.
    assert_eq!(
        plan_refresh(
            both,
            monitor.last_active.get(),
            Some(std::time::Duration::from_secs(60)),
            Some(std::time::Duration::from_secs(60)),
            false,
        ),
        codex
    );
}

#[test]
fn gemini_cli_keeps_pro_and_flash_distinct() {
    let windows = parse_gemini(&json!({"buckets": [
        {"modelId": "gemini-3-pro", "remainingFraction": 0.4, "resetTime": "2026-11-16T00:00:00Z"},
        {"modelId": "gemini-3-flash", "remainingFraction": 0.9},
        {"modelId": "gemini-3-flash-lite", "remainingFraction": 0.1}
    ]}));
    assert_eq!(windows.len(), 2);
    assert_eq!(windows[0].title(), "Pro");
    assert_eq!(windows[0].used_percent, 60);
    assert_eq!(windows[1].title(), "Flash");
    assert_eq!(windows[1].used_percent, 10);
}

#[test]
fn zai_coding_plan_parses_real_sample_fixture_with_five_hour_and_weekly_windows() {
    let fixture = json!({
        "code": 200,
        "msg": "Operation successful",
        "success": true,
        "data": {
            "level": "max",
            "limits": [
                { "type": "TOKENS_LIMIT", "unit": 3, "number": 5, "percentage": 10, "nextResetTime": 1795286560510_i64 },
                { "type": "TOKENS_LIMIT", "unit": 6, "number": 1, "percentage": 38, "nextResetTime": 1795744817983_i64 },
                { "type": "TIME_LIMIT", "unit": 5, "number": 1, "usage": 4000, "currentValue": 0, "remaining": 4000,
                  "percentage": 0, "nextResetTime": 1797818417999_i64,
                  "usageDetails": [ {"modelCode":"search-prime","usage":0}, {"modelCode":"web-reader","usage":0}, {"modelCode":"zread","usage":0} ] }
            ]
        }
    });
    let windows = parse_zai(&fixture);
    assert_eq!(windows.len(), 2);
    assert_eq!(windows[0].title(), "5 h");
    assert_eq!(windows[0].used_percent, 10);
    assert_eq!(
        windows[0].resets_at,
        DateTime::from_timestamp_millis(1795286560510)
    );
    assert_eq!(windows[1].title(), "7 d");
    assert_eq!(windows[1].used_percent, 38);
    assert_eq!(
        windows[1].resets_at,
        DateTime::from_timestamp_millis(1795744817983)
    );
}

#[test]
fn zai_handles_missing_windows_unknown_types_and_unsuccessful_envelope() {
    let unsucc = json!({
        "code": 200,
        "msg": "failed",
        "success": false,
        "data": { "limits": [{ "type": "TOKENS_LIMIT", "unit": 3, "number": 5, "percentage": 10, "nextResetTime": 1795286560510_i64 }] }
    });
    assert!(parse_zai(&unsucc).is_empty());

    let err_code = json!({
        "code": 500,
        "msg": "error",
        "success": true,
        "data": { "limits": [{ "type": "TOKENS_LIMIT", "unit": 3, "number": 5, "percentage": 10, "nextResetTime": 1795286560510_i64 }] }
    });
    assert!(parse_zai(&err_code).is_empty());

    let unknown = json!({
        "code": 200,
        "success": true,
        "data": {
            "limits": [
                { "type": "CREDIT_LIMIT", "unit": 3, "number": 5, "percentage": 50 },
                { "type": "TOKENS_LIMIT", "unit": 99, "number": 1, "percentage": 25 },
                { "type": "TOKENS_LIMIT", "unit": 3, "number": 99, "percentage": 75 },
                { "type": "UNKNOWN_LIMIT", "unit": 6, "number": 1, "percentage": 30 }
            ]
        }
    });
    assert!(parse_zai(&unknown).is_empty());

    assert!(parse_zai(&json!({"code": 200, "success": true, "data": {}})).is_empty());
    assert!(parse_zai(&json!({"code": 200, "success": true, "data": {"limits": null}})).is_empty());

    let single = json!({
        "code": 200,
        "success": true,
        "data": {
            "limits": [
                { "type": "TOKENS_LIMIT", "unit": 3, "number": 5, "percentage": 42 }
            ]
        }
    });
    let single_windows = parse_zai(&single);
    assert_eq!(single_windows.len(), 1);
    assert_eq!(single_windows[0].title(), "5 h");
    assert_eq!(single_windows[0].used_percent, 42);
    assert!(single_windows[0].resets_at.is_none());
}

#[test]
fn zai_clamps_percentage_and_computes_fallback_from_usage_details() {
    let invalid = json!({
        "code": 200,
        "success": true,
        "data": {
            "limits": [
                { "type": "TOKENS_LIMIT", "unit": 3, "number": 5, "percentage": 150 },
                { "type": "TOKENS_LIMIT", "unit": 6, "number": 1, "percentage": -5 }
            ]
        }
    });
    assert!(parse_zai(&invalid).is_empty());

    let fallback = json!({
        "code": 200,
        "success": true,
        "data": {
            "limits": [
                { "type": "TOKENS_LIMIT", "unit": 3, "number": 5, "currentValue": 250, "remaining": 750 }
            ]
        }
    });
    let windows = parse_zai(&fallback);
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0].used_percent, 25);
}

#[test]
fn zai_only_shows_measured_quotas_for_a_running_client() {
    let mut snapshot = Snapshot::default();
    let mut active = ActiveProviders::default();
    active.0[Provider::Zai as usize] = true;
    assert!(!snapshot.visible_providers(active).has(Provider::Zai));

    snapshot.providers[Provider::Zai as usize] = ready(vec![Window {
        label: None,
        minutes: 300,
        used_percent: 15,
        resets_at: None,
    }]);
    assert!(snapshot.visible_providers(active).has(Provider::Zai));
    assert_eq!(Provider::Zai.name(), "Z.ai GLM");
    assert_eq!(snapshot.get(Provider::Zai).compact_text(), "15%");

    active.0[Provider::Zai as usize] = false;
    assert!(!snapshot.visible_providers(active).has(Provider::Zai));
}

#[test]
fn zai_key_extraction_and_file_parsing() -> anyhow::Result<()> {
    let auth = json!({
        "zai-coding-plan": { "type": "api", "key": "test-key-1" },
        "opencode-go": { "type": "api", "key": "go-key" }
    });
    assert_eq!(zai_key(None, Some(&auth)), Some("test-key-1"));
    assert_eq!(
        zai_key(Some("env-override"), Some(&auth)),
        Some("env-override")
    );
    assert_eq!(zai_key(Some("  "), Some(&auth)), Some("test-key-1"));

    let legacy_auth = json!({
        "zai": { "type": "api", "key": "test-key-2" }
    });
    assert_eq!(zai_key(None, Some(&legacy_auth)), Some("test-key-2"));

    let dummy = json!({
        "zai-coding-plan": { "type": "api", "key": "opencode-oauth-dummy-key" }
    });
    assert_eq!(zai_key(None, Some(&dummy)), None);

    let root = env::temp_dir().join(format!(
        "muelle-zai-auth-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
    ));
    fs::create_dir(&root)?;
    let result = (|| -> anyhow::Result<()> {
        let home = root.join("home");
        let default_path = home.join(".local/share/opencode/auth.json");
        fs::create_dir_all(
            default_path
                .parent()
                .ok_or_else(|| anyhow::anyhow!("missing default parent"))?,
        )?;
        let original = br#"{"zai-coding-plan":{"type":"api","key":"test-file-key"}}"#;
        fs::write(&default_path, original)?;
        assert_eq!(
            zai_token(None, None, Some(&home)).as_deref(),
            Some("test-file-key")
        );
        Ok(())
    })();
    fs::remove_dir_all(&root)?;
    result
}
