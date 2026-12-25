//! Codex quota from its API or, offline, from its local session logs.

use chrono::DateTime;
use reqwest::blocking::Client;
use serde_json::Value;
use std::{
    env, fs,
    io::{Read, Seek, SeekFrom},
    path::PathBuf,
    time::{Duration, UNIX_EPOCH},
};

use super::{ProviderUsage, State, Window, home, percent, ready, sign_in, unavailable};

pub(super) fn fetch_codex(client: &Client) -> ProviderUsage {
    let Some(root) = env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| home().map(|path| path.join(".codex")))
    else {
        return sign_in();
    };
    let Ok(contents) = fs::read(root.join("auth.json")) else {
        return local_codex(&root).unwrap_or_else(sign_in);
    };
    let Ok(credentials) = serde_json::from_slice::<Value>(&contents) else {
        return local_codex(&root).unwrap_or_else(unavailable);
    };
    let Some(token) = credentials
        .pointer("/tokens/access_token")
        .and_then(Value::as_str)
        .filter(|token| !token.is_empty())
    else {
        return local_codex(&root).unwrap_or_else(sign_in);
    };
    let mut request = client
        .get("https://chatgpt.com/backend-api/wham/usage")
        .bearer_auth(token);
    if let Some(account) = credentials
        .pointer("/tokens/account_id")
        .and_then(Value::as_str)
        .filter(|account| !account.is_empty())
    {
        request = request.header("ChatGPT-Account-ID", account);
    }
    let Ok(response) = request.send() else {
        return local_codex(&root).unwrap_or_else(unavailable);
    };
    if response.status().as_u16() == 401 || response.status().as_u16() == 403 {
        return local_codex(&root).unwrap_or_else(sign_in);
    }
    let Ok(body) = response.error_for_status().and_then(|value| value.text()) else {
        return local_codex(&root).unwrap_or_else(unavailable);
    };
    let Ok(value) = serde_json::from_str::<Value>(&body) else {
        return local_codex(&root).unwrap_or_else(unavailable);
    };
    let windows = parse_codex(&value);
    if windows.is_empty() {
        local_codex(&root).unwrap_or_else(|| ready(windows))
    } else {
        ready(windows)
    }
}

pub(super) fn local_codex(root: &std::path::Path) -> Option<ProviderUsage> {
    let mut recent = Vec::new();
    let mut pending = vec![root.join("sessions"), root.join("archived_sessions")];
    while let Some(folder) = pending.pop() {
        let Ok(entries) = fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path
                .extension()
                .is_some_and(|extension| extension == "jsonl")
            {
                let modified = entry
                    .metadata()
                    .ok()
                    .and_then(|metadata| metadata.modified().ok());
                if let Some(modified) = modified {
                    recent.push((modified, path));
                }
            }
        }
    }
    recent.sort_unstable_by_key(|entry| std::cmp::Reverse(entry.0));
    for (_, path) in recent.into_iter().take(8) {
        if let Some(snapshot) = scan_rollout(&path) {
            return Some(snapshot);
        }
    }
    None
}

pub(super) fn scan_rollout(path: &std::path::Path) -> Option<ProviderUsage> {
    let mut file = fs::File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    let start = length.saturating_sub(256 * 1024);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail).ok()?;
    let lines = tail.split(|byte| *byte == b'\n');
    for line in lines.rev() {
        if !line.windows(13).any(|part| part == b"\"rate_limits\"") {
            continue;
        }
        let Ok(record) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        if record.pointer("/payload/type").and_then(Value::as_str) != Some("token_count") {
            continue;
        }
        let Some(limits) = record.pointer("/payload/rate_limits") else {
            continue;
        };
        let windows = parse_local_codex(limits);
        if windows.is_empty() {
            continue;
        }
        let fetched_at = record
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(|text| DateTime::parse_from_rfc3339(text).ok())
            .and_then(|time| u64::try_from(time.timestamp()).ok())
            .map(|seconds| UNIX_EPOCH + Duration::from_secs(seconds));
        return Some(ProviderUsage {
            state: State::Ready,
            windows,
            fetched_at,
            ..Default::default()
        });
    }
    None
}

pub(super) fn parse_local_codex(limits: &Value) -> Vec<Window> {
    ["primary", "secondary"]
        .into_iter()
        .filter_map(|key| {
            let entry = limits.get(key)?;
            let used_percent = percent(entry.get("used_percent")?)?;
            let minutes = entry.get("window_minutes")?.as_i64()?;
            let resets_at = entry
                .get("resets_at")
                .and_then(Value::as_i64)
                .and_then(|seconds| DateTime::from_timestamp(seconds, 0));
            Some(Window {
                label: None,
                minutes,
                used_percent,
                resets_at,
            })
        })
        .collect()
}

pub(super) fn parse_codex(value: &Value) -> Vec<Window> {
    ["primary_window", "secondary_window"]
        .into_iter()
        .filter_map(|key| {
            let entry = value.get("rate_limit")?.get(key)?;
            let used_percent = percent(entry.get("used_percent")?)?;
            let minutes = entry.get("limit_window_seconds")?.as_i64()? / 60;
            let resets_at = entry
                .get("reset_at")
                .and_then(Value::as_i64)
                .and_then(|seconds| DateTime::from_timestamp(seconds, 0));
            Some(Window {
                label: None,
                minutes,
                used_percent,
                resets_at,
            })
        })
        .collect()
}
