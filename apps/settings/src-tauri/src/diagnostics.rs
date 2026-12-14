//! "Copy diagnostics": what a bug report needs to reproduce a problem, the
//! Muelle version, Windows build, displays and settings, without the user's
//! location or name. Nothing leaves the computer: the text goes to the
//! clipboard, and the user decides where to paste it.

use serde_json::Value;

/// Settings that say where the user is. Their values are replaced, not
/// dropped, so a report still shows that a location was set.
const LOCATION_KEYS: [&str; 3] = ["weatherLocation", "weatherAutoCity", "weatherCity"];
const REMOVED: &str = "<removed>";

/// Replaces `needle` in `text`, ignoring ASCII and Unicode case.
fn replace_ignoring_case(text: &str, needle: &str, with: &str) -> String {
    if needle.is_empty() {
        return text.to_owned();
    }
    let lower_text = text.to_lowercase();
    let lower_needle = needle.to_lowercase();
    // Lowercasing can change byte lengths outside ASCII; then fall back to
    // an exact replacement rather than cut a character in half.
    if lower_text.len() != text.len() || lower_needle.len() != needle.len() {
        return text.replace(needle, with);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = 0;
    for (at, _) in lower_text.match_indices(&lower_needle) {
        if at < rest {
            continue;
        }
        out.push_str(&text[rest..at]);
        out.push_str(with);
        rest = at + needle.len();
    }
    out.push_str(&text[rest..]);
    out
}

/// Who the report must not name: the profile folder, then the user name
/// wherever else it shows (a pinned app on another drive, a music folder).
pub(crate) struct Redactor {
    profile: Option<String>,
    user: Option<String>,
}

impl Redactor {
    fn from_environment() -> Self {
        Self::new(
            std::env::var("USERPROFILE").ok(),
            std::env::var("USERNAME").ok(),
        )
    }

    pub(crate) fn new(profile: Option<String>, user: Option<String>) -> Self {
        Self {
            profile: profile.filter(|path| path.len() > 3),
            // A very short name would also match ordinary words and paths.
            user: user.filter(|name| name.chars().count() >= 3),
        }
    }

    pub(crate) fn text(&self, text: &str) -> String {
        let mut text = text.to_owned();
        if let Some(profile) = &self.profile {
            text = replace_ignoring_case(&text, profile, "%USERPROFILE%");
            text = replace_ignoring_case(&text, &profile.replace('\\', "/"), "%USERPROFILE%");
        }
        if let Some(user) = &self.user {
            text = replace_ignoring_case(&text, user, "USER");
        }
        text
    }

    /// The settings with location values replaced and the user's name taken
    /// out of every string and key (app ids are paths, and keys hold them).
    pub(crate) fn config(&self, value: Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.text(&text)),
            Value::Array(items) => {
                Value::Array(items.into_iter().map(|v| self.config(v)).collect())
            }
            Value::Object(map) => Value::Object(
                map.into_iter()
                    .map(|(key, value)| {
                        let value = if LOCATION_KEYS.contains(&key.as_str()) && !value.is_null() {
                            Value::String(REMOVED.to_owned())
                        } else {
                            self.config(value)
                        };
                        (self.text(&key), value)
                    })
                    .collect(),
            ),
            other => other,
        }
    }
}

fn displays() -> String {
    let monitors = muelle_shell::system::monitors();
    if monitors.is_empty() {
        return "- (unknown)\n".to_owned();
    }
    let mut lines = String::new();
    for (index, monitor) in monitors.iter().enumerate() {
        let rect = monitor.screen;
        lines.push_str(&format!(
            "- {}×{} at {:.0}%, position {},{}{}\n",
            rect.right - rect.left,
            rect.bottom - rect.top,
            monitor.scale * 100.0,
            rect.left,
            rect.top,
            if index == 0 { " (primary)" } else { "" },
        ));
    }
    lines
}

fn config_json(redactor: &Redactor) -> String {
    let path = muelle_config::default_path();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return "(no config.json yet: default settings)".to_owned();
        }
        Err(error) => return format!("(config.json could not be read: {:?})", error.kind()),
    };
    match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
        Ok(value) => serde_json::to_string_pretty(&redactor.config(value))
            .unwrap_or_else(|_| "(config.json could not be written out)".to_owned()),
        // Unreadable JSON is itself a clue; its contents could hold anything,
        // so only say where it broke.
        Err(error) => format!(
            "(config.json is not valid JSON: line {}, column {})",
            error.line(),
            error.column()
        ),
    }
}

pub(crate) fn report(version: &str) -> String {
    let redactor = Redactor::from_environment();
    format!(
        "**Muelle:** {version}\n**Windows:** {windows}\n**Displays:**\n{displays}\n\
         <details><summary>config.json (location and user name removed)</summary>\n\n\
         ```json\n{config}\n```\n\n</details>\n",
        windows = muelle_shell::system::windows_version(),
        displays = displays(),
        config = config_json(&redactor),
    )
}

/// The settings in pasted text: the JSON block of a "Copy diagnostics"
/// report, or a whole config.json. Values the report removed are left out,
/// and `%USERPROFILE%` points at this computer's profile again.
pub(crate) fn settings_from(
    text: &str,
    profile: Option<&str>,
) -> Result<serde_json::Map<String, Value>, String> {
    let text = text.trim().trim_start_matches('\u{feff}');
    if text.is_empty() {
        return Err("empty".into());
    }
    let json = match text.find("```json") {
        Some(start) => {
            let body = &text[start + "```json".len()..];
            body.find("```").map_or(body, |end| &body[..end])
        }
        None => text,
    };
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(json.trim()) else {
        return Err("invalid".into());
    };
    fn restore(value: Value, profile: Option<&str>) -> Value {
        match value {
            Value::String(text) => Value::String(match profile {
                Some(profile) => text.replace("%USERPROFILE%", profile),
                None => text,
            }),
            Value::Array(items) => {
                Value::Array(items.into_iter().map(|v| restore(v, profile)).collect())
            }
            Value::Object(map) => Value::Object(
                map.into_iter()
                    .map(|(key, value)| {
                        let key = match profile {
                            Some(profile) => key.replace("%USERPROFILE%", profile),
                            None => key,
                        };
                        (key, restore(value, profile))
                    })
                    .collect(),
            ),
            other => other,
        }
    }
    Ok(map
        .into_iter()
        .filter(|(_, value)| value.as_str() != Some(REMOVED))
        .map(|(key, value)| (key, restore(value, profile)))
        .collect())
}

/// Applies pasted settings. Pinned apps, groups, folders and recents stay:
/// they are this computer's, and Settings never writes them. The current
/// file is copied to `config.json.before-import` first.
#[tauri::command]
pub async fn import_settings(text: String) -> Result<muelle_config::Config, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let profile = std::env::var("USERPROFILE").ok();
        let patch = settings_from(&text, profile.as_deref())?;
        let path = muelle_config::default_path();
        if path.exists() {
            std::fs::copy(&path, path.with_extension("json.before-import"))
                .map_err(|_| "backup".to_owned())?;
        }
        let config = muelle_config::update_preferences(&path, patch).map_err(|error| {
            muelle_shell::log::line(&format!("importar ajustes: {error}"));
            "invalid".to_owned()
        })?;
        muelle_shell::dock_link::notify_config_changed();
        Ok(config)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The report as text, for the front end to put on the clipboard.
#[tauri::command]
pub async fn diagnostics(app: tauri::AppHandle) -> Result<String, String> {
    let version = app.package_info().version.to_string();
    tauri::async_runtime::spawn_blocking(move || report(&version))
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn redactor() -> Redactor {
        Redactor::new(
            Some(r"C:\Users\Brandon".to_owned()),
            Some("Brandon".to_owned()),
        )
    }

    #[test]
    fn location_values_are_replaced_and_paths_lose_the_user_name() {
        let config = json!({
            "pinned": [r"c:\users\brandon\appdata\local\discord\app-1.0\discord.exe",
                       r"D:\Games\Brandon\game.exe"],
            "iconTileColors": { r"c:\users\brandon\app.exe": "#ffffff" },
            "weatherLocation": { "latitudeE2": 4071, "longitudeE2": -7401 },
            "weatherAutoCity": { "label": "New York" },
            "weatherCity": null,
            "menuBarMusicFolder": "C:/Users/Brandon/Music",
            "iconSize": 48,
        });
        let clean = redactor().config(config);
        assert_eq!(clean["weatherLocation"], json!("<removed>"));
        assert_eq!(clean["weatherAutoCity"], json!("<removed>"));
        assert_eq!(clean["weatherCity"], Value::Null);
        assert_eq!(
            clean["pinned"],
            json!([
                r"%USERPROFILE%\appdata\local\discord\app-1.0\discord.exe",
                r"D:\Games\USER\game.exe"
            ])
        );
        assert_eq!(
            clean["iconTileColors"],
            json!({ r"%USERPROFILE%\app.exe": "#ffffff" })
        );
        assert_eq!(clean["menuBarMusicFolder"], json!("%USERPROFILE%/Music"));
        assert_eq!(clean["iconSize"], json!(48));
        let text = clean.to_string().to_lowercase();
        assert!(!text.contains("brandon") && !text.contains("4071") && !text.contains("new york"));
    }

    #[test]
    #[ignore = "reads this machine's settings and displays"]
    fn the_live_report_names_no_user_and_no_location() {
        let report = report("test");
        println!("{report}");
        if let Ok(user) = std::env::var("USERNAME") {
            assert!(!report.to_lowercase().contains(&user.to_lowercase()));
        }
        assert!(report.contains("**Windows:** Windows ") && report.contains("(primary)"));
    }

    #[test]
    fn a_pasted_report_imports_its_settings_without_the_removed_values() -> Result<(), String> {
        let report = "**Muelle:** 0.1.38\n<details><summary>config.json</summary>\n\n```json\n\
            {\"iconSize\": 64, \"weatherLocation\": \"<removed>\", \
             \"menuBarMusicFolder\": \"%USERPROFILE%\\\\Music\"}\n```\n\n</details>\n";
        let settings = settings_from(report, Some(r"C:\Users\Ana"))?;
        assert_eq!(settings.get("iconSize"), Some(&json!(64)));
        assert!(!settings.contains_key("weatherLocation"));
        assert_eq!(
            settings.get("menuBarMusicFolder"),
            Some(&json!(r"C:\Users\Ana\Music"))
        );
        Ok(())
    }

    #[test]
    fn a_plain_config_imports_and_anything_else_is_refused() -> Result<(), String> {
        let settings = settings_from("\u{feff}{\"dockPosition\": \"left\"}", None)?;
        assert_eq!(settings.get("dockPosition"), Some(&json!("left")));
        assert_eq!(settings_from("  ", None), Err("empty".to_owned()));
        assert_eq!(settings_from("not json", None), Err("invalid".to_owned()));
        assert_eq!(settings_from("[1, 2]", None), Err("invalid".to_owned()));
        Ok(())
    }

    #[test]
    fn a_short_user_name_is_left_alone() {
        let redactor = Redactor::new(None, Some("al".to_owned()));
        assert_eq!(
            redactor.text(r"C:\Program Files\Calendar"),
            r"C:\Program Files\Calendar"
        );
    }

    #[test]
    fn replacement_ignores_case_and_keeps_the_rest() {
        assert_eq!(replace_ignoring_case("aXbxc", "x", "-"), "a-b-c");
        assert_eq!(replace_ignoring_case("abc", "", "-"), "abc");
    }
}
