//! Passive Desktop quota observations. No tokens, cookies, transcripts or network.
use super::{ProviderUsage, State, Window};
use chrono::{Local, NaiveDateTime, TimeZone};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub(super) const MAX_AGE: Duration = Duration::from_secs(20 * 60);
const JSON_LIMIT: u64 = 2 * 1024 * 1024;
const LOG_LIMIT: u64 = 512 * 1024;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LocalAccount {
    account: String,
    organization: String,
}

pub(super) fn fallback(
    primary: ProviderUsage,
    desktop_active: bool,
    custom_code_directory: Option<&Path>,
    read: impl FnOnce() -> Option<ProviderUsage>,
) -> ProviderUsage {
    if primary.state == State::Ready
        || !desktop_active
        || custom_code_directory.is_some_and(|path| !path.as_os_str().is_empty())
    {
        return primary;
    }
    read().unwrap_or(primary)
}

#[derive(Deserialize)]
struct DesktopConfig {
    #[serde(rename = "lastKnownAccountUuid")]
    account: String,
}

#[derive(Deserialize)]
struct CodeConfig {
    #[serde(rename = "oauthAccount")]
    account: CodeAccount,
}

#[derive(Deserialize)]
struct CodeAccount {
    #[serde(rename = "accountUuid")]
    account: String,
    #[serde(rename = "organizationUuid")]
    organization: String,
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let file = File::open(path).ok()?;
    if file.metadata().ok()?.len() > JSON_LIMIT {
        return None;
    }
    // Unknown config fields (including encrypted OAuth blobs) are skipped by
    // serde, not materialized or inspected. A growing file is still bounded.
    serde_json::from_reader(file.take(JSON_LIMIT)).ok()
}

fn uuid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

fn revision(path: &Path) -> Option<(u64, SystemTime)> {
    let metadata = fs::metadata(path).ok()?;
    Some((metadata.len(), metadata.modified().ok()?))
}

fn log_field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let value = line
        .split_once(key)?
        .1
        .split(|c: char| c == ',' || c.is_whitespace())
        .next()?;
    uuid(value).then_some(value)
}

fn initialized(log: &Path, account: &str) -> Option<(LocalAccount, SystemTime)> {
    let mut file = File::open(log).ok()?;
    let size = file.metadata().ok()?.len();
    let offset = size.saturating_sub(LOG_LIMIT);
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut bytes = Vec::new();
    file.take(LOG_LIMIT).read_to_end(&mut bytes).ok()?;
    // Discard a partial first line when reading a tail. Never search an older
    // initialization after the latest one names another account or is invalid.
    let bytes = if offset > 0 {
        bytes.get(bytes.iter().position(|b| *b == b'\n')? + 1..)?
    } else {
        &bytes
    };
    let text = std::str::from_utf8(bytes).ok()?;
    let line = text
        .lines()
        .rev()
        .find(|line| line.contains("[LocalSessionManager] Initialization succeeded"))?;
    let observed_account = log_field(line, "accountId=")?;
    if !observed_account.eq_ignore_ascii_case(account) {
        return None;
    }
    let organization = log_field(line, "orgId=")?;
    // History samples have an org but no account. A known shared org cannot
    // safely attribute a delayed observation to one of its different members.
    if text
        .lines()
        .filter(|line| line.contains("[LocalSessionManager] Initialization succeeded"))
        .any(|line| {
            log_field(line, "orgId=").is_some_and(|org| org.eq_ignore_ascii_case(organization))
                && log_field(line, "accountId=").is_some_and(|id| !id.eq_ignore_ascii_case(account))
        })
    {
        return None;
    }
    let date = line.trim_start_matches('[').get(..19)?;
    let time = NaiveDateTime::parse_from_str(date, "%Y-%m-%d %H:%M:%S").ok()?;
    let time = Local.from_local_datetime(&time).single()?.timestamp();
    Some((
        LocalAccount {
            account: account.to_ascii_lowercase(),
            organization: organization.to_ascii_lowercase(),
        },
        UNIX_EPOCH.checked_add(Duration::from_secs(u64::try_from(time).ok()?))?,
    ))
}

fn history(
    value: &Value,
    identity: LocalAccount,
    since: SystemTime,
    now: SystemTime,
) -> Option<ProviderUsage> {
    if value.get("version")?.as_u64()? != 2 {
        return None;
    }
    let mut latest: Option<(&Value, u64)> = None;
    let mut ambiguous = false;
    for sample in value.get("samples")?.as_array()? {
        let time = sample.get("t")?.as_u64()?;
        match latest {
            Some((previous, stamp)) if time == stamp => ambiguous |= previous != sample,
            Some((_, stamp)) if time <= stamp => {}
            _ => {
                latest = Some((sample, time));
                ambiguous = false;
            }
        }
    }
    let (sample, stamp) = latest?;
    if ambiguous {
        return None;
    }
    if !sample
        .get("org")?
        .as_str()?
        .eq_ignore_ascii_case(&identity.organization)
    {
        return None;
    }
    let sampled = UNIX_EPOCH.checked_add(Duration::from_millis(stamp))?;
    if sampled < since || now.duration_since(sampled).ok()? > MAX_AGE {
        return None;
    }
    let usage = sample.get("u")?.as_object()?;
    let windows: Vec<_> = [("fh", 300), ("sd", 10_080)]
        .into_iter()
        .filter_map(|(key, minutes)| {
            let percent = usage.get(key)?.as_f64()?;
            (percent.is_finite() && (0.0..=100.0).contains(&percent)).then(|| Window {
                label: None,
                minutes,
                used_percent: percent.round() as u8,
                resets_at: None,
            })
        })
        .collect();
    (!windows.is_empty()).then_some(ProviderUsage {
        state: State::Ready,
        windows,
        fetched_at: Some(sampled),
        local_account: Some(identity),
        ..Default::default()
    })
}

fn package_name(name: &str) -> bool {
    name.get(..7)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("claude_"))
        && name[7..].bytes().all(|byte| byte.is_ascii_alphanumeric())
        && name.len() > 7
}

fn directories(parent: &Path) -> Option<Vec<PathBuf>> {
    let entries = match fs::read_dir(parent) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
        Err(_) => return None,
    };
    let mut result = Vec::new();
    for (index, entry) in entries.enumerate() {
        // Incomplete discovery cannot establish an unambiguous installation.
        if index >= 4096 {
            return None;
        }
        let entry = entry.ok()?;
        if package_name(&entry.file_name().to_string_lossy()) && entry.file_type().ok()?.is_dir() {
            result.push(entry.path());
            if result.len() > 16 {
                return None;
            }
        }
    }
    Some(result)
}

/// Each installation's data folder and the log that names its account.
fn roots(roaming: Option<&Path>, local: Option<&Path>) -> Option<Vec<(PathBuf, PathBuf)>> {
    let own_log = |root: PathBuf| {
        let log = root.join("logs/main.log");
        (root, log)
    };
    let mut roots = Vec::new();
    if let Some(local) = local.filter(|path| path.is_absolute()) {
        let moved = local.join("Claude-Data");
        // Since the move to Claude-Data, Desktop writes its log to
        // %LOCALAPPDATA%\Claude\logs, outside the data folder.
        let shared_log = local.join("Claude/logs/main.log");
        for root in directories(&moved)? {
            let (root, log) = own_log(root);
            let log = if log.exists() {
                log
            } else {
                shared_log.clone()
            };
            roots.push((root, log));
        }
        for package in directories(&local.join("Packages"))? {
            // A migrated package must never resurrect the abandoned old copy.
            if !moved.join(package.file_name()?).exists() {
                roots.push(own_log(package.join("LocalCache/Roaming/Claude")));
            }
        }
    }
    if let Some(roaming) = roaming.filter(|path| path.is_absolute()) {
        roots.push(own_log(roaming.join("Claude")));
    }
    (roots.len() <= 16).then_some(roots)
}

pub(super) fn read(
    credentials: &Path,
    home: Option<&Path>,
    roaming: Option<&Path>,
    local: Option<&Path>,
    now: SystemTime,
) -> Option<ProviderUsage> {
    // An existing Code session may be another account. Only its non-secret
    // identity metadata can authorize crossing over to Desktop's observation.
    let expected = if credentials.try_exists().ok()? {
        let config: CodeConfig = read_json(&home?.join(".claude.json"))?;
        Some(LocalAccount {
            account: config.account.account.to_ascii_lowercase(),
            organization: config.account.organization.to_ascii_lowercase(),
        })
    } else {
        None
    };
    let mut result: Option<ProviderUsage> = None;
    let mut seen: Option<LocalAccount> = None;
    for (root, log_path) in roots(roaming, local)? {
        let config_path = root.join("config.json");
        if !config_path.try_exists().ok()? {
            continue;
        }
        // A pending Desktop write or incomplete identity is ambiguous, even if
        // some other installation still has a readable old sample.
        if root.join("config.json.journal").exists() {
            return None;
        }
        let config_revision = revision(&config_path)?;
        let config: DesktopConfig = read_json(&config_path)?;
        if !uuid(&config.account) {
            return None;
        }
        let log_revision = revision(&log_path)?;
        let (identity, since) = initialized(&log_path, &config.account)?;
        if expected
            .as_ref()
            .is_some_and(|expected| expected != &identity)
            || seen.as_ref().is_some_and(|seen| seen != &identity)
        {
            return None;
        }
        seen = Some(identity.clone());
        let sample = read_json::<Value>(&root.join("plan-usage-history.json"))
            .and_then(|value| history(&value, identity, since, now));
        // Reject an account/org switch or a torn write during our observation.
        if revision(&config_path)? != config_revision || revision(&log_path)? != log_revision {
            return None;
        }
        if let Some(sample) = sample
            && result
                .as_ref()
                .is_none_or(|old| sample.fetched_at > old.fetched_at)
        {
            result = Some(sample);
        }
    }
    result
}

#[cfg(test)]
mod tests;
