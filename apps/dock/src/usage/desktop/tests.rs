//! Synthetic Desktop directories only; never inspect an installed app/account.
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

const ACCOUNT: &str = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
const OTHER: &str = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb";
const ORG: &str = "cccccccc-cccc-cccc-cccc-cccccccccccc";
const OTHER_ORG: &str = "dddddddd-dddd-dddd-dddd-dddddddddddd";

struct Fixture {
    base: PathBuf,
    root: PathBuf,
    now: SystemTime,
}
impl Fixture {
    fn new() -> anyhow::Result<Self> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let base = std::env::temp_dir().join(format!(
            "muelle-desktop-quota-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(base.join("home/.claude"))?;
        let mut fixture = Self {
            root: base.join("roaming/Claude"),
            base,
            now: UNIX_EPOCH
                + Duration::from_millis(
                    SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64
                ),
        };
        fixture.install(ACCOUNT, ORG)?;
        Ok(fixture)
    }
    fn write(&self, path: &Path, bytes: impl AsRef<[u8]>) -> anyhow::Result<()> {
        fs::create_dir_all(
            path.parent()
                .ok_or_else(|| anyhow::anyhow!("missing parent"))?,
        )?;
        fs::write(path, bytes)?;
        Ok(())
    }
    fn install(&mut self, account: &str, org: &str) -> anyhow::Result<()> {
        // Encrypted fields are intentionally unusable: the reader must ignore them.
        self.write(
            &self.root.join("config.json"),
            serde_json::to_vec(&serde_json::json!({
                "lastKnownAccountUuid": account, "oauth:tokenCacheV2": {"not_a_credential": true}
            }))?,
        )?;
        self.log(account, org)?;
        self.save_history(self.history(
            org,
            self.now - Duration::from_secs(300),
            serde_json::json!({"fh": 0, "sd": 93}),
        )?)
    }
    fn log(&self, account: &str, org: &str) -> anyhow::Result<()> {
        self.log_at(&self.root.join("logs/main.log"), account, org)
    }
    fn log_at(&self, path: &Path, account: &str, org: &str) -> anyhow::Result<()> {
        let time: chrono::DateTime<Local> = (self.now - Duration::from_secs(3600)).into();
        self.write(path, format!("[{}] [info] [LocalSessionManager] Initialization succeeded — accountId={account}, orgId={org}\n", time.format("%Y-%m-%d %H:%M:%S")))
    }
    fn history(&self, org: &str, at: SystemTime, usage: Value) -> anyhow::Result<Value> {
        Ok(
            serde_json::json!({"version": 2, "samples": [{"t": u64::try_from(at.duration_since(UNIX_EPOCH)?.as_millis())?, "org": org, "u": usage}]}),
        )
    }
    fn save_history(&self, value: Value) -> anyhow::Result<()> {
        self.write(
            &self.root.join("plan-usage-history.json"),
            serde_json::to_vec(&value)?,
        )
    }
    fn read(&self) -> Option<ProviderUsage> {
        read(
            &self.base.join("home/.claude/.credentials.json"),
            Some(&self.base.join("home")),
            Some(&self.base.join("roaming")),
            Some(&self.base.join("local")),
            self.now,
        )
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        // Verify the resolved recursive-delete target is our own direct temp child.
        if let (Ok(path), Ok(temp)) = (
            fs::canonicalize(&self.base),
            fs::canonicalize(std::env::temp_dir()),
        ) && path.parent() == Some(temp.as_path())
            && path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("muelle-desktop-quota-"))
        {
            let _ = fs::remove_dir_all(path);
        }
    }
}

#[test]
fn recent_desktop_only_quota_keeps_zero_sample_time_and_unknown_resets() -> anyhow::Result<()> {
    let fixture = Fixture::new()?;
    let before = fs::read(fixture.root.join("config.json"))?;
    let quota = fixture
        .read()
        .ok_or_else(|| anyhow::anyhow!("verified local quota"))?;
    assert_eq!(quota.windows[0].used_percent, 0);
    assert_eq!(quota.windows[1].used_percent, 93);
    assert_eq!(
        quota.fetched_at,
        Some(fixture.now - Duration::from_secs(300))
    );
    assert!(
        quota
            .windows
            .iter()
            .all(|window| window.resets_at.is_none())
    );
    assert!(quota.local_account.is_some());
    assert_eq!(fs::read(fixture.root.join("config.json"))?, before);
    // Worker IPC retains the identity and original time, never credentials.
    let roundtrip: ProviderUsage = serde_json::from_slice(&serde_json::to_vec(&quota)?)?;
    assert!(roundtrip == quota);
    Ok(())
}

#[test]
fn account_org_switch_and_unfinished_config_write_are_rejected() -> anyhow::Result<()> {
    let fixture = Fixture::new()?;
    fixture.log(OTHER, ORG)?;
    assert!(fixture.read().is_none());
    fixture.log(ACCOUNT, OTHER_ORG)?;
    assert!(fixture.read().is_none());
    fixture.log(ACCOUNT, ORG)?;
    assert!(fixture.read().is_some());
    fixture.write(&fixture.root.join("config.json.journal"), b"pending")?;
    assert!(fixture.read().is_none());
    Ok(())
}

#[test]
fn old_future_and_pre_login_samples_never_become_current_usage() -> anyhow::Result<()> {
    let fixture = Fixture::new()?;
    for at in [
        fixture.now - MAX_AGE - Duration::from_millis(1),
        fixture.now + Duration::from_millis(1),
        fixture.now - Duration::from_secs(7200),
    ] {
        fixture.save_history(fixture.history(ORG, at, serde_json::json!({"fh": 70}))?)?;
        assert!(fixture.read().is_none());
    }
    fixture.save_history(fixture.history(
        ORG,
        fixture.now - MAX_AGE,
        serde_json::json!({"fh": 70}),
    )?)?;
    assert!(fixture.read().is_some());
    // Fresh, but predates a new login: the old account's observation is unsafe.
    let time: chrono::DateTime<Local> = fixture.now.into();
    fixture.write(&fixture.root.join("logs/main.log"), format!("[{}] [info] [LocalSessionManager] Initialization succeeded — accountId={ACCOUNT}, orgId={ORG}\n", time.format("%Y-%m-%d %H:%M:%S")))?;
    assert!(fixture.read().is_none());
    Ok(())
}

#[test]
fn cli_session_requires_matching_non_secret_account_and_organization() -> anyhow::Result<()> {
    let fixture = Fixture::new()?;
    fixture.write(
        &fixture.base.join("home/.claude/.credentials.json"),
        b"not inspected by passive reader",
    )?;
    assert!(fixture.read().is_none());
    for (account, org, accepted) in [
        (OTHER, ORG, false),
        (ACCOUNT, OTHER_ORG, false),
        (ACCOUNT, ORG, true),
    ] {
        fixture.write(&fixture.base.join("home/.claude.json"), serde_json::to_vec(&serde_json::json!({"oauthAccount": {"accountUuid": account, "organizationUuid": org}}))?)?;
        assert_eq!(fixture.read().is_some(), accepted);
    }
    Ok(())
}

#[test]
fn history_for_an_organization_shared_by_known_accounts_is_ambiguous() -> anyhow::Result<()> {
    let fixture = Fixture::new()?;
    let current = fs::read(fixture.root.join("logs/main.log"))?;
    fixture.log(OTHER, ORG)?;
    let previous = fs::read(fixture.root.join("logs/main.log"))?;
    fixture.write(
        &fixture.root.join("logs/main.log"),
        [previous, current].concat(),
    )?;
    assert!(fixture.read().is_none());
    Ok(())
}

#[test]
fn latest_sample_cannot_borrow_a_quota_from_an_older_account() -> anyhow::Result<()> {
    let fixture = Fixture::new()?;
    let mut value = fixture.history(
        ORG,
        fixture.now - Duration::from_secs(300),
        serde_json::json!({"fh": 20}),
    )?;
    let mut other = fixture.history(OTHER_ORG, fixture.now, serde_json::json!({"fh": 80}))?;
    value["samples"]
        .as_array_mut()
        .ok_or_else(|| anyhow::anyhow!("fixture array"))?
        .append(
            other["samples"]
                .as_array_mut()
                .ok_or_else(|| anyhow::anyhow!("fixture array"))?,
        );
    fixture.save_history(value)?;
    assert!(fixture.read().is_none());
    for usage in [
        serde_json::json!({"fh": null}),
        serde_json::json!({"fh": -1}),
        serde_json::json!({"fh": 101}),
        serde_json::json!({"fh": "50"}),
    ] {
        fixture.save_history(fixture.history(ORG, fixture.now, usage)?)?;
        assert!(fixture.read().is_none());
    }
    fixture.save_history(fixture.history(ORG, fixture.now, serde_json::json!({"sd": 0}))?)?;
    let weekly = fixture
        .read()
        .ok_or_else(|| anyhow::anyhow!("weekly-only quota"))?;
    assert_eq!(weekly.windows.len(), 1);
    assert_eq!(weekly.windows[0].minutes, 10_080);
    assert_eq!(weekly.windows[0].used_percent, 0);
    Ok(())
}

#[test]
fn msix_and_migrated_roots_do_not_resurrect_old_installations() -> anyhow::Result<()> {
    let mut fixture = Fixture::new()?;
    fs::rename(
        fixture.root.join("config.json"),
        fixture.root.join("unused-config.json"),
    )?;
    fixture.root = fixture
        .base
        .join("local/Packages/Claude_test/LocalCache/Roaming/Claude");
    fixture.install(ACCOUNT, ORG)?;
    assert!(fixture.read().is_some());
    fixture.root = fixture.base.join("local/Claude-Data/Claude_test");
    fixture.install(OTHER, OTHER_ORG)?;
    let quota = fixture
        .read()
        .ok_or_else(|| anyhow::anyhow!("migrated Desktop"))?;
    assert_eq!(
        quota.local_account.as_ref().map(|id| id.account.as_str()),
        Some(OTHER)
    );
    fixture.write(&fixture.root.join("config.json"), b"{")?;
    assert!(
        fixture.read().is_none(),
        "never revive the superseded package"
    );
    Ok(())
}

#[test]
fn migrated_desktop_reads_its_log_outside_the_data_folder() -> anyhow::Result<()> {
    // Desktop 18.x keeps its data in Claude-Data but writes main.log to
    // %LOCALAPPDATA%\Claude\logs; the data folder has no logs directory.
    let mut fixture = Fixture::new()?;
    fs::rename(
        fixture.root.join("config.json"),
        fixture.root.join("unused-config.json"),
    )?;
    fixture.root = fixture.base.join("local/Claude-Data/Claude_test");
    fixture.install(ACCOUNT, ORG)?;
    let shared = fixture.base.join("local/Claude/logs/main.log");
    fs::remove_dir_all(fixture.root.join("logs"))?;
    fixture.log_at(&shared, ACCOUNT, ORG)?;
    let quota = fixture
        .read()
        .ok_or_else(|| anyhow::anyhow!("Desktop log outside its data folder"))?;
    assert_eq!(quota.windows[1].used_percent, 93);
    // The same identity checks apply to that log.
    fixture.log_at(&shared, OTHER, ORG)?;
    assert!(fixture.read().is_none());
    Ok(())
}

#[test]
fn ambiguous_installations_invalid_json_and_unsupported_versions_fail_closed() -> anyhow::Result<()>
{
    let mut fixture = Fixture::new()?;
    for data in [
        b"{".to_vec(),
        vec![b' '; JSON_LIMIT as usize + 1],
        br#"{"version":3,"samples":[]}"#.to_vec(),
    ] {
        fixture.write(&fixture.root.join("plan-usage-history.json"), data)?;
        assert!(fixture.read().is_none());
    }
    fixture.install(ACCOUNT, ORG)?;
    fixture.root = fixture.base.join("local/Claude-Data/Claude_test");
    fixture.install(OTHER, OTHER_ORG)?;
    assert!(fixture.read().is_none());
    Ok(())
}

#[test]
fn expired_or_rejected_local_observations_are_not_retained_by_the_monitor() -> anyhow::Result<()> {
    let fixture = Fixture::new()?;
    let mut quota = fixture
        .read()
        .ok_or_else(|| anyhow::anyhow!("local quota"))?;
    quota.expire_local(fixture.now + MAX_AGE);
    assert!(quota.windows.is_empty());
    assert!(quota.state == State::Unavailable);
    for state in [State::Unavailable, State::SignIn] {
        let mut quota = fixture
            .read()
            .ok_or_else(|| anyhow::anyhow!("local quota"))?;
        super::super::monitor::merge(
            &mut quota,
            ProviderUsage {
                state,
                ..Default::default()
            },
        );
        assert!(quota.windows.is_empty());
    }
    let monitor = super::super::Monitor::new(0, 0);
    let mut quota = fixture
        .read()
        .ok_or_else(|| anyhow::anyhow!("local quota"))?;
    quota.fetched_at = Some(SystemTime::now() - MAX_AGE - Duration::from_secs(1));
    monitor
        .current
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .providers[super::super::Provider::Claude as usize] = quota;
    assert!(
        monitor
            .snapshot()
            .get(super::super::Provider::Claude)
            .windows
            .is_empty()
    );
    Ok(())
}

#[test]
fn switching_from_desktop_to_code_after_inactivity_clears_the_old_local_account()
-> anyhow::Result<()> {
    let fixture = Fixture::new()?;
    let monitor = super::super::Monitor::new(0, 0);
    let mut clients = super::super::clients::ActiveClients::default();
    clients.providers.0[super::super::Provider::Claude as usize] = true;
    clients.claude_desktop = true;
    monitor.record_active(clients);
    monitor
        .current
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .providers[super::super::Provider::Claude as usize] = fixture
        .read()
        .ok_or_else(|| anyhow::anyhow!("local quota"))?;
    monitor.record_active(clients);
    assert!(
        monitor
            .snapshot()
            .get(super::super::Provider::Claude)
            .local_account
            .is_some()
    );
    monitor.mark_inactive();
    clients.claude_desktop = false;
    monitor.record_active(clients);
    assert!(
        monitor
            .snapshot()
            .get(super::super::Provider::Claude)
            .windows
            .is_empty()
    );
    Ok(())
}

#[test]
fn fallback_policy_does_no_disk_work_for_ready_code_inactive_desktop_or_custom_accounts()
-> anyhow::Result<()> {
    let fixture = Fixture::new()?;
    for (state, active, custom) in [
        (State::Ready, true, None),
        (State::SignIn, false, None),
        (
            State::Unavailable,
            true,
            Some(Path::new("custom-code-account")),
        ),
    ] {
        let primary = ProviderUsage {
            state,
            ..Default::default()
        };
        let chosen = fallback(primary.clone(), active, custom, || {
            panic!("ineligible fallback must not touch Desktop files")
        });
        assert!(chosen == primary);
    }
    let chosen = fallback(super::super::sign_in(), true, None, || fixture.read());
    assert!(chosen.state == State::Ready && chosen.local_account.is_some());
    let error = super::super::unavailable();
    assert!(fallback(error.clone(), true, None, || None) == error);
    Ok(())
}

#[test]
fn log_reads_are_bounded_and_conflicting_latest_samples_are_not_guessed() -> anyhow::Result<()> {
    let fixture = Fixture::new()?;
    let log = fs::read(fixture.root.join("logs/main.log"))?;
    let noise = vec![b'x'; LOG_LIMIT as usize + 1];
    fixture.write(
        &fixture.root.join("logs/main.log"),
        [log.as_slice(), noise.as_slice()].concat(),
    )?;
    assert!(
        fixture.read().is_none(),
        "initialization beyond the bounded tail is unknown"
    );
    fixture.write(
        &fixture.root.join("logs/main.log"),
        [noise.as_slice(), b"\n", log.as_slice()].concat(),
    )?;
    assert!(fixture.read().is_some());
    let mut value = fixture.history(ORG, fixture.now, serde_json::json!({"fh": 20}))?;
    let mut different = fixture.history(ORG, fixture.now, serde_json::json!({"fh": 30}))?;
    value["samples"]
        .as_array_mut()
        .ok_or_else(|| anyhow::anyhow!("fixture samples"))?
        .append(
            different["samples"]
                .as_array_mut()
                .ok_or_else(|| anyhow::anyhow!("fixture samples"))?,
        );
    fixture.save_history(value)?;
    assert!(fixture.read().is_none());
    Ok(())
}
