use anyhow::Result;
use std::time::Duration;

use crate::{
    mascot,
    usage::{self, ActiveProviders, Provider, ProviderUsage, Snapshot, State, Window},
};

use super::island::usage_moment;

fn at(percent: Option<u8>) -> Snapshot {
    let mut snapshot = Snapshot::default();
    if let Some(percent) = percent {
        snapshot.providers[Provider::Claude as usize] = ProviderUsage {
            state: State::Ready,
            windows: vec![Window {
                label: None,
                minutes: 300,
                used_percent: percent,
                resets_at: None,
            }],
            fetched_at: None,
            ..Default::default()
        };
    }
    snapshot
}

fn moment(before: Option<u8>, now: Option<u8>) -> Option<mascot::Act> {
    let mut active = ActiveProviders::default();
    active.0[Provider::Claude as usize] = true;
    usage_moment(&at(before), &at(now), &active).map(|(_, act)| act)
}

#[test]
fn usage_moment_should_fire_only_when_a_line_is_crossed() {
    assert_eq!(moment(Some(60), Some(0)), Some(mascot::Act::Fresh));
    assert_eq!(moment(Some(85), Some(91)), Some(mascot::Act::Nervous));
    assert_eq!(moment(Some(95), Some(100)), Some(mascot::Act::Exhausted));
    // Straight to 100 is "exhausted", not "nervous".
    assert_eq!(moment(Some(50), Some(100)), Some(mascot::Act::Exhausted));
    // Staying above a line, a small reset, or the first figure: nothing.
    assert_eq!(moment(Some(92), Some(95)), None);
    assert_eq!(moment(Some(10), Some(0)), None);
    assert_eq!(moment(None, Some(0)), None);
    assert_eq!(moment(None, Some(100)), None);
}

#[test]
fn usage_moment_ignores_failed_reads_and_different_quota_windows() {
    let before = at(Some(95));
    let mut after = at(Some(0));
    let mut active = ActiveProviders::default();
    active.0[Provider::Claude as usize] = true;
    after.providers[Provider::Claude as usize].windows[0].minutes = 10080;
    assert!(usage_moment(&before, &after, &active).is_none());
    after.providers[Provider::Claude as usize].windows[0].minutes = 300;
    after.providers[Provider::Claude as usize].state = State::Unavailable;
    assert!(usage_moment(&before, &after, &active).is_none());
}

#[test]
fn usage_moment_ignores_out_of_order_measurements() {
    let mut before = at(Some(95));
    let mut after = at(Some(0));
    let mut active = ActiveProviders::default();
    active.0[Provider::Claude as usize] = true;
    let now = std::time::SystemTime::now();
    before.providers[Provider::Claude as usize].fetched_at = Some(now);
    after.providers[Provider::Claude as usize].fetched_at =
        now.checked_sub(std::time::Duration::from_secs(60));
    assert!(usage_moment(&before, &after, &active).is_none());
}

#[test]
fn desktop_account_or_source_change_is_not_a_quota_reset() -> Result<()> {
    let mut before = at(Some(95));
    let mut after = at(Some(0));
    let mut active = ActiveProviders::default();
    active.0[Provider::Claude as usize] = true;
    let account: usage::LocalAccount =
        serde_json::from_value(serde_json::json!({"account":"a", "organization":"org"}))?;
    for snapshot in [&mut before, &mut after] {
        let quota = &mut snapshot.providers[Provider::Claude as usize];
        quota.fetched_at = Some(std::time::SystemTime::now());
        quota.local_account = Some(account.clone());
    }
    before.providers[Provider::Claude as usize].fetched_at =
        Some(std::time::SystemTime::now() - Duration::from_secs(1));
    assert!(usage_moment(&before, &after, &active).is_some());
    after.providers[Provider::Claude as usize].local_account = Some(serde_json::from_value(
        serde_json::json!({"account":"b", "organization":"org"}),
    )?);
    assert!(usage_moment(&before, &after, &active).is_none());
    after.providers[Provider::Claude as usize].local_account = None;
    assert!(usage_moment(&before, &after, &active).is_none());
    Ok(())
}
