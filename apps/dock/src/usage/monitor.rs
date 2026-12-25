//! The quota monitor, one for the menu bar and the Dock's card, and the
//! short-lived worker process that queries the providers.

use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use std::{
    cell::Cell,
    env,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::PostMessageW,
};

use super::{
    ActiveProviders, Provider, ProviderUsage, Snapshot, State,
    claude::fetch_claude,
    clients::{ActiveClients, active_clients},
    codex::fetch_codex,
    gemini::fetch_gemini,
    opencode::fetch_opencode,
    unavailable_snapshot,
    zai::fetch_zai,
};

pub(super) const REFRESH_INTERVAL: Duration = Duration::from_secs(5 * 60);
/// Antigravity is queried through the official `agy usage --json` CLI at a
/// lower cadence so background refreshes stay conservative while manual
/// refreshes still run immediately.
pub(super) const ANTIGRAVITY_REFRESH_INTERVAL: Duration = Duration::from_secs(15 * 60);
/// How long a scan of the running clients stands. The menu bar refreshes on
/// most window events (several times per minimize), and a scan walks every
/// process: 8-23 ms each, which held the Dock's genie (issue #120).
const CLIENTS_FRESH: Duration = Duration::from_secs(3);
/// Upper bound for the sequential provider queries and the worker's stdout.
const WORKER_DEADLINE: Duration = Duration::from_secs(60);

/// The cache holds readings and their source, never credentials or local accounts.
fn cache_path() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    Some(PathBuf::from(env::var_os("LOCALAPPDATA")?).join("Muelle\\usage.json"))
}

pub(super) fn load_cache(path: &Path) -> Snapshot {
    let mut snapshot: Snapshot = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    snapshot.expire_resets();
    snapshot
}

pub(super) fn save_cache(path: &Path, snapshot: &Snapshot) {
    let mut kept = snapshot.clone();
    for usage in &mut kept.providers {
        // A Desktop observation is tied to the running app: never stored.
        if usage.windows.is_empty() || usage.local_account.is_some() {
            *usage = ProviderUsage::default();
        }
    }
    if let Ok(text) = serde_json::to_vec(&kept) {
        let _ = std::fs::write(path, text);
    }
}

/// The parent sends exactly the provider slots it will merge. The worker's
/// newer scan may veto a query but must never substitute another client.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct RefreshPlan {
    pub(super) providers: ActiveProviders,
    pub(super) antigravity: bool,
}

impl RefreshPlan {
    fn should_query(self, provider: Provider, active: ActiveClients) -> bool {
        self.providers.has(provider)
            && active.providers.has(provider)
            && (provider != Provider::Gemini || self.antigravity == active.antigravity)
    }

    fn merge(self, stored: &mut Snapshot, fetched: Snapshot) {
        for (provider, reading) in Provider::ALL.into_iter().zip(fetched.providers) {
            // Loading is the worker's empty slot when the client has closed
            // or switched sources since scheduling.
            if self.providers.has(provider) && reading.state != State::Loading {
                merge(&mut stored.providers[provider as usize], reading);
            }
        }
    }

    /// Fallback snapshot when the worker itself fails or times out, keeping the
    /// scheduled Gemini source so `merge` never mixes Gemini CLI and Antigravity.
    fn unavailable(self) -> Snapshot {
        let mut snapshot = unavailable_snapshot();
        snapshot.providers[Provider::Gemini as usize].antigravity = self.antigravity;
        snapshot
    }
}

fn regular_providers(active: ActiveClients) -> ActiveProviders {
    let mut providers = active.providers;
    if active.antigravity {
        providers.0[Provider::Gemini as usize] = false;
    }
    providers
}

pub(super) fn plan_refresh(
    active: ActiveClients,
    last_active: ActiveClients,
    last_started_elapsed: Option<Duration>,
    last_antigravity_elapsed: Option<Duration>,
    force: bool,
) -> RefreshPlan {
    let antigravity_due = active.antigravity
        && (force
            || !last_active.antigravity
            || !last_active.providers.has(Provider::Gemini)
            || last_antigravity_elapsed
                .is_none_or(|elapsed| elapsed >= ANTIGRAVITY_REFRESH_INTERVAL));
    let mut providers = regular_providers(active);
    let other_due = force
        || providers != regular_providers(last_active)
        || active.claude_desktop != last_active.claude_desktop
        || last_started_elapsed.is_none_or(|elapsed| elapsed >= REFRESH_INTERVAL);
    if !other_due {
        providers = ActiveProviders::default();
    }
    if antigravity_due {
        providers.0[Provider::Gemini as usize] = true;
    }
    RefreshPlan {
        providers,
        antigravity: antigravity_due,
    }
}

pub struct Monitor {
    pub(super) current: Arc<Mutex<Snapshot>>,
    pub(super) running: Arc<AtomicBool>,
    pub(super) alive: Arc<AtomicBool>,
    pub(super) last_started: Cell<Option<Instant>>,
    pub(super) last_antigravity_started: Cell<Option<Instant>>,
    pub(super) last_active: Cell<ActiveClients>,
    /// The last scan of the running clients, and when it was made.
    pub(super) clients: Arc<Mutex<(ActiveClients, Option<Instant>)>>,
    pub(super) scanning: Arc<AtomicBool>,
    pub(super) hwnd: isize,
    pub(super) changed_message: u32,
}

impl Monitor {
    pub fn new(hwnd: isize, changed_message: u32) -> Self {
        Self {
            current: Arc::new(Mutex::new(
                cache_path().map_or_else(Snapshot::default, |path| load_cache(&path)),
            )),
            running: Arc::new(AtomicBool::new(false)),
            alive: Arc::new(AtomicBool::new(true)),
            last_started: Cell::new(None),
            last_antigravity_started: Cell::new(None),
            last_active: Cell::new(ActiveClients::default()),
            clients: Arc::new(Mutex::new((ActiveClients::default(), None))),
            scanning: Arc::new(AtomicBool::new(false)),
            hwnd,
            changed_message,
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut snapshot = self
            .current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        snapshot.expire_resets();
        snapshot.providers[Provider::Claude as usize].expire_local(SystemTime::now());
        snapshot.clone()
    }

    pub fn is_refreshing(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    /// The providers whose client is running, from the last scan (see `active`).
    pub fn active_providers(&self) -> super::ActiveProviders {
        self.active().providers
    }

    /// The AI clients running, from the last scan. A stale scan is redone on
    /// a worker, never on the caller's (UI) thread; when the answer changes,
    /// the Dock gets `changed_message` and refreshes with it.
    pub(super) fn active(&self) -> ActiveClients {
        let (active, scanned) = *self
            .clients
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let stale = scanned.is_none_or(|at| at.elapsed() >= CLIENTS_FRESH);
        if stale && !self.scanning.swap(true, Ordering::AcqRel) {
            let clients = Arc::clone(&self.clients);
            let scanning = Arc::clone(&self.scanning);
            let alive = Arc::clone(&self.alive);
            let (hwnd, message) = (self.hwnd, self.changed_message);
            let spawned = thread::Builder::new()
                .name("muelle-clients".into())
                .spawn(move || {
                    let fresh = active_clients();
                    let changed = {
                        let mut stored = clients
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        let changed = stored.0 != fresh;
                        *stored = (fresh, Some(Instant::now()));
                        changed
                    };
                    scanning.store(false, Ordering::Release);
                    if changed && alive.load(Ordering::Acquire) {
                        // SAFETY: The window is the live Dock's; posting is asynchronous.
                        unsafe {
                            let _ = PostMessageW(
                                Some(HWND(hwnd as *mut _)),
                                message,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    }
                });
            if spawned.is_err() {
                self.scanning.store(false, Ordering::Release);
            }
        }
        active
    }

    pub fn mark_inactive(&self) {
        self.last_active.set(ActiveClients::default());
    }

    pub(super) fn record_active(&self, active: ActiveClients) {
        let last = self.last_active.replace(active);
        if !active.claude_desktop || !last.claude_desktop {
            let mut stored = self
                .current
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let claude = &mut stored.providers[Provider::Claude as usize];
            if claude.local_account.is_some() {
                *claude = ProviderUsage::default();
            }
        }
        if active.providers.has(Provider::Gemini)
            && (!last.providers.has(Provider::Gemini) || active.antigravity != last.antigravity)
        {
            // A stale quota from Gemini CLI cannot stand in for Antigravity
            // (or vice versa) while the newly active client is unavailable.
            self.current
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .providers[Provider::Gemini as usize] = ProviderUsage::default();
        }
    }

    fn record_start(&self, plan: RefreshPlan, now: Instant) {
        if plan.providers.count() > usize::from(plan.antigravity) {
            self.last_started.set(Some(now));
        }
        if plan.antigravity {
            self.last_antigravity_started.set(Some(now));
        }
    }

    pub fn refresh(&self, force: bool) {
        if self.running.swap(true, Ordering::AcqRel) {
            return;
        }
        let active = self.active();
        if !active.providers.any() {
            self.running.store(false, Ordering::Release);
            self.mark_inactive();
            return;
        }
        let plan = plan_refresh(
            active,
            self.last_active.get(),
            self.last_started.get().map(|then| then.elapsed()),
            self.last_antigravity_started
                .get()
                .map(|then| then.elapsed()),
            force,
        );
        if !plan.providers.any() {
            if active != self.last_active.get() {
                self.record_active(active);
            }
            self.running.store(false, Ordering::Release);
            return;
        }
        self.record_start(plan, Instant::now());
        self.record_active(active);
        let current = Arc::clone(&self.current);
        let running = Arc::clone(&self.running);
        let alive = Arc::clone(&self.alive);
        let hwnd = self.hwnd;
        let message = self.changed_message;
        thread::spawn(move || {
            let fetched = fetch_in_child(plan).unwrap_or_else(|error| {
                muelle_shell::log::line(&format!("uso de IA: error del proceso auxiliar: {error}"));
                plan.unavailable()
            });
            {
                let mut stored = current
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                plan.merge(&mut stored, fetched);
                stored.expire_resets();
                if let Some(path) = cache_path() {
                    save_cache(&path, &stored);
                }
            }
            running.store(false, Ordering::Release);
            if alive.load(Ordering::Acquire) {
                // SAFETY: The window is the live Dock's; posting is asynchronous.
                unsafe {
                    let _ = PostMessageW(Some(HWND(hwnd as *mut _)), message, WPARAM(0), LPARAM(0));
                }
            }
        });
    }
}

pub fn worker_main(scope: Option<&str>) -> anyhow::Result<()> {
    let active = active_clients();
    let plan = match scope {
        Some(scope) => serde_json::from_str(scope)?,
        None => RefreshPlan {
            providers: active.providers,
            antigravity: active.antigravity,
        },
    };
    serde_json::to_writer(std::io::stdout().lock(), &fetch_all(plan, active))?;
    // This one-shot process exits before the Dock's normal log drain runs.
    muelle_shell::log::flush();
    Ok(())
}

fn fetch_in_child(plan: RefreshPlan) -> anyhow::Result<Snapshot> {
    let mut command = Command::new(env::current_exe()?);
    command
        .args(["--usage-worker", "--scope"])
        .arg(serde_json::to_string(&plan)?);
    let stdout = super::process::output(&mut command, WORKER_DEADLINE)?;
    Ok(serde_json::from_slice(&stdout)?)
}

impl Drop for Monitor {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Release);
    }
}

pub(super) fn merge(previous: &mut ProviderUsage, fetched: ProviderUsage) {
    // A logout (`SignIn`) or switching the Gemini slot between Gemini CLI and
    // Antigravity must never retain the previous client's percentages.
    if fetched.state == State::Unavailable
        && previous.local_account.is_none()
        && previous.antigravity == fetched.antigravity
        && !previous.windows.is_empty()
        && !previous.main_window_reset(chrono::Utc::now())
    {
        previous.state = State::Unavailable;
    } else {
        *previous = fetched;
    }
}

fn fetch_all(plan: RefreshPlan, active: ActiveClients) -> Snapshot {
    let Ok(client) = Client::builder().timeout(Duration::from_secs(6)).build() else {
        return unavailable_snapshot();
    };
    Snapshot {
        providers: std::array::from_fn(|index| {
            let provider = Provider::ALL[index];
            if !plan.should_query(provider, active) {
                return ProviderUsage::default();
            }
            match provider {
                Provider::Claude => fetch_claude(&client, active.claude_desktop),
                Provider::Codex => fetch_codex(&client),
                Provider::OpenCode => fetch_opencode(&client),
                Provider::Gemini => fetch_gemini(&client, plan.antigravity),
                Provider::Zai => fetch_zai(&client),
            }
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::{Window, unavailable};

    fn reading(resets_in: i64) -> ProviderUsage {
        ProviderUsage {
            state: State::Ready,
            windows: vec![Window {
                label: None,
                minutes: 300,
                used_percent: 42,
                resets_at: Some(chrono::Utc::now() + chrono::Duration::minutes(resets_in)),
            }],
            fetched_at: Some(SystemTime::now()),
            ..Default::default()
        }
    }

    fn antigravity_and_codex() -> ActiveClients {
        let mut active = ActiveClients::default();
        active.providers.0[Provider::Gemini as usize] = true;
        active.providers.0[Provider::Codex as usize] = true;
        active.antigravity = true;
        active
    }

    #[test]
    fn antigravity_alone_becoming_due_preserves_the_codex_reading_and_schedule()
    -> anyhow::Result<()> {
        let both = antigravity_and_codex();
        let elapsed = Duration::from_secs(60);
        let plan = plan_refresh(
            both,
            both,
            Some(elapsed),
            Some(ANTIGRAVITY_REFRESH_INTERVAL),
            false,
        );
        let worker: RefreshPlan = serde_json::from_str(&serde_json::to_string(&plan)?)?;
        assert!(worker.should_query(Provider::Gemini, both));
        assert!(!worker.should_query(Provider::Codex, both));

        let monitor = Monitor::new(0, 0);
        let codex_start = Instant::now();
        monitor.last_started.set(Some(codex_start));
        monitor.record_start(plan, codex_start + elapsed);
        assert_eq!(monitor.last_started.get(), Some(codex_start));
        assert_eq!(
            monitor.last_antigravity_started.get(),
            Some(codex_start + elapsed)
        );

        let mut stored = Snapshot::default();
        stored.providers[Provider::Codex as usize] = reading(60);
        let mut fetched = unavailable_snapshot();
        fetched.providers[Provider::Gemini as usize] = ProviderUsage {
            antigravity: true,
            ..reading(30)
        };
        plan.merge(&mut stored, fetched);
        assert!(stored.get(Provider::Codex).state == State::Ready);
        assert_eq!(stored.get(Provider::Gemini).compact_text(), "42%");
        Ok(())
    }

    #[test]
    fn a_skipped_gemini_slot_stays_skipped_when_the_worker_sees_gemini_cli() -> anyhow::Result<()> {
        let both = antigravity_and_codex();
        let plan = plan_refresh(
            both,
            both,
            Some(REFRESH_INTERVAL),
            Some(REFRESH_INTERVAL),
            false,
        );
        let worker: RefreshPlan = serde_json::from_str(&serde_json::to_string(&plan)?)?;
        let mut fresh = both;
        fresh.antigravity = false;
        fresh.providers.0[Provider::Zai as usize] = true;
        assert!(!worker.should_query(Provider::Gemini, fresh));
        assert!(!worker.should_query(Provider::Zai, fresh));
        assert!(worker.should_query(Provider::Codex, fresh));

        let mut stored = Snapshot::default();
        stored.providers[Provider::Gemini as usize] = ProviderUsage {
            antigravity: true,
            ..reading(60)
        };
        plan.merge(&mut stored, unavailable_snapshot());
        assert_eq!(stored.get(Provider::Gemini).compact_text(), "42%");
        assert!(stored.get(Provider::Gemini).state == State::Ready);
        assert!(stored.get(Provider::Gemini).antigravity);
        Ok(())
    }

    #[test]
    fn a_changed_client_cannot_substitute_its_own_quota_for_the_scheduled_source() {
        let agy = antigravity_and_codex();
        let cli = ActiveClients {
            antigravity: false,
            ..agy
        };
        for (scheduled, changed) in [(agy, cli), (cli, agy)] {
            let plan = plan_refresh(
                scheduled,
                scheduled,
                Some(Duration::ZERO),
                Some(Duration::ZERO),
                true,
            );
            assert!(plan.should_query(Provider::Gemini, scheduled));
            assert!(!plan.should_query(Provider::Gemini, changed));
            assert!(plan.should_query(Provider::Codex, changed));

            let mut stored = Snapshot::default();
            stored.providers[Provider::Gemini as usize] = ProviderUsage {
                antigravity: scheduled.antigravity,
                ..reading(60)
            };
            plan.merge(&mut stored, Snapshot::default());
            assert_eq!(stored.get(Provider::Gemini).compact_text(), "42%");
        }
        let plan = plan_refresh(
            cli,
            cli,
            Some(REFRESH_INTERVAL),
            Some(Duration::ZERO),
            false,
        );
        assert!(plan.should_query(Provider::Gemini, cli));
    }

    #[test]
    fn idle_snapshots_expire_reset_quotas_even_after_a_failed_refresh() {
        let monitor = Monitor::new(0, 0);
        let mut usage = reading(-1);
        usage.antigravity = true;
        usage.state = State::Unavailable;
        usage.windows.push(Window {
            minutes: 10_080,
            label: None,
            used_percent: 70,
            resets_at: None,
        });
        assert_eq!(usage.bar_text(true), "—");
        monitor
            .current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .providers[Provider::Gemini as usize] = usage;
        let snapshot = monitor.snapshot();
        assert!(snapshot.get(Provider::Gemini).windows.is_empty());
        assert!(snapshot.get(Provider::Gemini).state == State::Unavailable);
        assert!(
            !snapshot
                .visible_providers(antigravity_and_codex().providers)
                .any()
        );
    }

    #[test]
    fn skipped_refresh_expires_only_the_reset_secondary_window() {
        let monitor = Monitor::new(0, 0);
        let active = antigravity_and_codex();
        let now = Instant::now();
        monitor.last_active.set(active);
        monitor.last_started.set(Some(now));
        monitor.last_antigravity_started.set(Some(now));
        *monitor
            .clients
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = (active, Some(now));
        let mut usage = reading(30);
        usage.antigravity = true;
        usage.windows.push(Window {
            minutes: 10_080,
            label: None,
            used_percent: 70,
            resets_at: Some(chrono::Utc::now()),
        });
        assert_eq!(usage.bar_text(true), "42%");
        monitor
            .current
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .providers[Provider::Gemini as usize] = usage;
        monitor.refresh(false);
        assert!(!monitor.is_refreshing());
        let snapshot = monitor.snapshot();
        assert_eq!(snapshot.get(Provider::Gemini).windows.len(), 1);
        assert_eq!(snapshot.get(Provider::Gemini).compact_text(), "42%");
    }

    #[test]
    fn stale_warnings_follow_the_source_across_worker_serialization() -> anyhow::Result<()> {
        let now = SystemTime::now();
        let mut usage = reading(60);
        usage.fetched_at = Some(now - REFRESH_INTERVAL);
        assert!(!usage.is_stale());
        usage.fetched_at = Some(now - Duration::from_secs(6 * 60));
        assert!(usage.is_stale());
        usage.antigravity = true;
        let mut decoded: ProviderUsage = serde_json::from_slice(&serde_json::to_vec(&usage)?)?;
        assert!(!decoded.is_stale());
        decoded.fetched_at = Some(now - ANTIGRAVITY_REFRESH_INTERVAL);
        assert!(!decoded.is_stale());
        decoded.fetched_at = Some(now - Duration::from_secs(16 * 60));
        assert!(decoded.is_stale());
        Ok(())
    }

    #[test]
    fn legacy_cache_entries_keep_the_standard_cadence_and_local_readings_are_exempt()
    -> anyhow::Result<()> {
        let mut usage: ProviderUsage = serde_json::from_value(serde_json::json!({
            "state": "Ready",
            "windows": reading(60).windows,
            "fetched_at": SystemTime::now() - Duration::from_secs(10 * 60),
        }))?;
        assert!(usage.is_stale());
        usage.local_account = Some(serde_json::from_value(serde_json::json!({
            "account": "fixture", "organization": "test"
        }))?);
        assert!(!usage.is_stale());
        Ok(())
    }

    #[test]
    fn the_last_reading_survives_a_restart_until_it_resets() {
        let path = env::temp_dir().join(format!("muelle-usage-{}.json", std::process::id()));
        let mut snapshot = Snapshot::default();
        snapshot.providers[0] = reading(60);
        snapshot.providers[1] = reading(-1);
        save_cache(&path, &snapshot);
        let loaded = load_cache(&path);
        assert_eq!(loaded.providers[0].compact_text(), "42%");
        assert_eq!(loaded.providers[1].compact_text(), "—");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_rejected_antigravity_query_immediately_marks_the_retained_percentage_stale() {
        let mut previous = reading(60);
        previous.antigravity = true;
        let mut failed = unavailable();
        failed.antigravity = true;
        merge(&mut previous, failed);
        assert!(previous.is_stale());
        assert!(previous.antigravity);
        assert_eq!(previous.compact_text(), "42%");
    }

    #[test]
    fn switching_between_gemini_cli_and_antigravity_does_not_keep_old_quota_on_failure() {
        // Gemini CLI reading must not survive a failed Antigravity refresh (including worker timeout).
        let mut stored = Snapshot::default();
        stored.providers[Provider::Gemini as usize] = reading(60);
        let mut agy_plan = RefreshPlan::default();
        agy_plan.providers.0[Provider::Gemini as usize] = true;
        agy_plan.antigravity = true;
        agy_plan.merge(&mut stored, agy_plan.unavailable());
        let gemini = stored.get(Provider::Gemini);
        assert!(gemini.antigravity);
        assert!(gemini.state == State::Unavailable);
        assert!(gemini.windows.is_empty());

        // Antigravity reading must not survive a failed Gemini CLI refresh either.
        let mut previous = reading(60);
        previous.antigravity = true;
        merge(&mut previous, unavailable());
        assert!(!previous.antigravity);
        assert!(previous.state == State::Unavailable);
        assert!(previous.windows.is_empty());
    }
}
