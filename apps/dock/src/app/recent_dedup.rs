//! Deduplicates transient launcher/splash stubs (issue #178) and filters
//! installers, uninstallers, and updaters out of Recent Apps (issue #203).
//!
//! Some Windows apps start a short-lived splash or bootstrapper executable
//! (for example 3uTools' splash stub or Squirrel's `Update.exe`) that closes
//! as soon as the main binary opens inside the same install directory. Without
//! reconciliation, the temporary binary lands in Recent Apps alongside the live
//! main app, showing two identical icons in the Dock.
//!
//! Likewise, one-shot installers, uninstallers, and updaters should appear in
//! the Dock while they are running, then vanish immediately on exit without
//! landing in Recent Apps or evicting the user's real recent apps.

use std::{
    collections::HashMap,
    path::Path,
    sync::OnceLock,
    time::{Duration, Instant},
};

use muelle_core::roster::Roster;
use muelle_shell::tracker::{is_program, is_shortcut};

/// Maximum lifetime of an unpinned process to still count as a transient
/// splash/launcher stub when it hands off to another binary in the same app.
const STUB_MAX_LIFETIME: Duration = Duration::from_secs(15);

/// How long after a transient stub closes a newly opened binary in the same
/// install directory can still evict it (covers UAC prompt pauses).
const HANDOFF_WINDOW: Duration = Duration::from_secs(20);

/// Maximum directory hops above each binary's folder when looking for a shared
/// app install root (covers sibling `launcher/` + `bin/` and Squirrel `app-x/`).
const MAX_ANCESTOR_DEPTH: usize = 2;

const MAX_TRANSIENT_RECORDS: usize = 8;

/// Lightweight in-memory tracker for unpinned `.exe` lifetimes and recent
/// transient closures. Runs only on `App::sync` / `App::assets_ready`; 0% idle
/// CPU, no syscalls and no disk I/O.
#[derive(Debug, Default)]
pub(super) struct RecentDedup {
    opened_at: HashMap<String, Instant>,
    transient_closed: Vec<(String, Instant)>,
}

impl RecentDedup {
    /// Updates running `.exe` open timestamps and records short-lived closures.
    pub(super) fn observe<'a>(&mut self, running: impl IntoIterator<Item = &'a str>, now: Instant) {
        let mut current: Vec<&'a str> = Vec::new();
        for id in running {
            if is_program(id) && !current.contains(&id) {
                current.push(id);
            }
        }
        let mut closed = Vec::new();
        self.opened_at.retain(|id, &mut opened| {
            if current.contains(&id.as_str()) {
                return true;
            }
            if now.saturating_duration_since(opened) <= STUB_MAX_LIFETIME {
                closed.push(id.clone());
            }
            false
        });
        for id in current {
            if !self.opened_at.contains_key(id) {
                self.opened_at.insert(id.to_owned(), now);
            }
        }
        self.transient_closed.retain(|(id, closed_at)| {
            now.saturating_duration_since(*closed_at) <= HANDOFF_WINDOW
                && !self.opened_at.contains_key(id)
        });
        for id in closed {
            self.transient_closed.retain(|(seen, _)| *seen != id);
            self.transient_closed.push((id, now));
        }
        if self.transient_closed.len() > MAX_TRANSIENT_RECORDS {
            let excess = self.transient_closed.len() - MAX_TRANSIENT_RECORDS;
            self.transient_closed.drain(..excess);
        }
    }

    /// Returns IDs currently in `roster.recent()` that are duplicate stubs or
    /// alternate binaries of an already running, pinned, or newer recent app.
    pub(super) fn duplicates_to_forget<'a>(
        &self,
        roster: &Roster,
        now: Instant,
        mut display_name: impl FnMut(&str) -> Option<&'a str>,
    ) -> Vec<String> {
        let recent = roster.recent();
        if recent.is_empty() {
            return Vec::new();
        }
        let mut active: Vec<String> = roster
            .pinned_apps()
            .into_iter()
            .filter(|id| is_program(id))
            .collect();
        for app in roster.apps() {
            if app.running && is_program(&app.id) && !active.contains(&app.id) {
                active.push(app.id);
            }
        }
        let mut forget = Vec::new();
        for (index, candidate) in recent.iter().enumerate() {
            let candidate_name = display_name(candidate)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if is_installer_or_updater(candidate, candidate_name) {
                forget.push(candidate.clone());
                continue;
            }
            if !is_program(candidate) {
                continue;
            }
            let is_transient = self.is_recent_transient(candidate, now);
            let superseded_by_active = active.iter().any(|other| {
                other != candidate
                    && same_app_install_root(candidate, other)
                    && (same_display_name(candidate_name, display_name(other))
                        || (is_transient
                            && roster.is_running(other)
                            && looks_like_related_stub(candidate, other)))
            });
            let superseded_by_newer_recent = !superseded_by_active
                && recent[..index].iter().any(|newer| {
                    newer != candidate
                        && is_program(newer)
                        && same_app_install_root(candidate, newer)
                        && same_display_name(candidate_name, display_name(newer))
                });
            if superseded_by_active || superseded_by_newer_recent {
                forget.push(candidate.clone());
            }
        }
        forget
    }

    fn is_recent_transient(&self, id: &str, now: Instant) -> bool {
        self.transient_closed.iter().any(|(seen, closed_at)| {
            seen == id && now.saturating_duration_since(*closed_at) <= HANDOFF_WINDOW
        })
    }
}

impl super::App {
    /// Removes transient launcher/splash stubs and same-app duplicate binaries
    /// from Recent Apps, returning `true` if any recent entry was pruned.
    pub(super) fn prune_duplicate_recent(&mut self, now: Instant) -> bool {
        let icons = &self.icons;
        let names = &self.names;
        let to_forget = self
            .recent_dedup
            .duplicates_to_forget(&self.roster, now, |id| {
                icons
                    .peek(id, "")
                    .map(|visual| visual.name.as_str())
                    .or_else(|| names.get(id).map(String::as_str))
            });
        let mut changed = false;
        for id in to_forget {
            changed |= self.roster.forget_recent(&id);
        }
        changed
    }
}

fn same_display_name(a: Option<&str>, b: Option<&str>) -> bool {
    let (Some(a), Some(b)) = (a, b.map(str::trim).filter(|s| !s.is_empty())) else {
        return false;
    };
    a.eq_ignore_ascii_case(b)
}

/// Returns `true` when two `.exe` paths belong to the same non-generic app
/// installation directory (at most `MAX_ANCESTOR_DEPTH` levels above each
/// binary's parent folder).
fn same_app_install_root(a: &str, b: &str) -> bool {
    let (Some(dir_a), Some(dir_b)) = (parent_components(a), parent_components(b)) else {
        return false;
    };
    let shared = dir_a
        .iter()
        .zip(&dir_b)
        .take_while(|(left, right)| left.eq_ignore_ascii_case(right))
        .count();
    if shared == 0 {
        return false;
    }
    let hops_a = dir_a.len() - shared;
    let hops_b = dir_b.len() - shared;
    hops_a <= MAX_ANCESTOR_DEPTH
        && hops_b <= MAX_ANCESTOR_DEPTH
        && !is_generic_root(&dir_a[..shared])
}

fn parent_components(path: &str) -> Option<Vec<&str>> {
    let parts: Vec<&str> = path
        .split(['\\', '/'])
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() < 2 {
        return None;
    }
    Some(parts[..parts.len() - 1].to_vec())
}

/// Rejects drive roots and shared OS/user container directories so unrelated
/// apps installed side-by-side (e.g. under `Program Files` or `Downloads`)
/// never collide.
fn is_generic_root(parts: &[&str]) -> bool {
    if parts.len() <= 1 {
        return true;
    }
    let tail = &parts[1..];
    let eq = |actual: &str, expected: &str| actual.eq_ignore_ascii_case(expected);
    match tail {
        [a] => {
            eq(a, "windows")
                || eq(a, "program files")
                || eq(a, "program files (x86)")
                || eq(a, "programdata")
                || eq(a, "users")
        }
        [a, b] => {
            (eq(a, "windows") && (eq(b, "system32") || eq(b, "syswow64") || eq(b, "systemapps")))
                || ((eq(a, "program files") || eq(a, "program files (x86)"))
                    && eq(b, "common files"))
                || eq(a, "users")
        }
        [a, _, c] => {
            eq(a, "users")
                && (eq(c, "appdata")
                    || eq(c, "desktop")
                    || eq(c, "downloads")
                    || eq(c, "documents"))
        }
        [a, _, c, d] => eq(a, "users") && eq(c, "appdata") && (eq(d, "local") || eq(d, "roaming")),
        [a, _, c, d, e] => {
            eq(a, "users") && eq(c, "appdata") && eq(d, "local") && eq(e, "programs")
        }
        _ => false,
    }
}

fn file_stem(path: &str) -> Option<&str> {
    let file = path.rsplit(['\\', '/']).next()?;
    file.strip_suffix(".exe")
        .or_else(|| file.strip_suffix(".EXE"))
        .or_else(|| file.rsplit_once('.').map(|(stem, _)| stem))
}

fn compact_alnum(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn looks_like_related_stub(stub_path: &str, main_path: &str) -> bool {
    let (Some(stub_raw), Some(main_raw)) = (file_stem(stub_path), file_stem(main_path)) else {
        return false;
    };
    let stub = compact_alnum(stub_raw);
    let main = compact_alnum(main_raw);
    if stub.is_empty() || main.is_empty() {
        return false;
    }
    if is_stub_stem(&stub) {
        return true;
    }
    (stub.len() >= 3 && main.starts_with(&stub)) || (main.len() >= 3 && stub.starts_with(&main))
}

fn is_stub_stem(stem: &str) -> bool {
    const EXACT: [&str; 9] = [
        "update",
        "updater",
        "launcher",
        "start",
        "starter",
        "bootstrap",
        "bootstrapper",
        "splash",
        "loader",
    ];
    const SUFFIXES: [&str; 6] = [
        "launcher",
        "updater",
        "bootstrap",
        "bootstrapper",
        "splash",
        "start",
    ];
    EXACT.contains(&stem) || SUFFIXES.iter().any(|suffix| stem.ends_with(suffix))
}

/// Returns `false` when a closed unpinned app is an installer, uninstaller,
/// updater, temporary binary, or a self-deleted local executable that should
/// vanish from the Dock immediately instead of landing in Recent Apps.
pub(super) fn should_remember_recent(id: &str, display_name: Option<&str>) -> bool {
    if is_installer_or_updater(id, display_name) {
        return false;
    }
    if is_filesystem_binary(id) && is_local_drive_path(id) && !Path::new(id).exists() {
        return false;
    }
    true
}

/// Identifies one-shot Windows installers, uninstallers, updaters, and
/// temp-directory executables from their path, filename, or cached display name.
pub(super) fn is_installer_or_updater(id: &str, display_name: Option<&str>) -> bool {
    if !is_filesystem_binary(id) {
        return false;
    }
    if has_extension(id, "tmp") {
        return true;
    }
    if is_temp_or_installer_path(id) {
        return true;
    }
    if let Some(stem) = file_stem(id)
        && is_installer_stem(stem)
    {
        return true;
    }
    display_name.is_some_and(is_installer_display_name)
}

fn is_filesystem_binary(id: &str) -> bool {
    !id.starts_with("shell:")
        && !id.starts_with("muelle:")
        && !is_shortcut(id)
        && (is_program(id) || has_extension(id, "tmp"))
}

fn has_extension(path: &str, ext: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, actual)| actual.eq_ignore_ascii_case(ext))
}

fn is_local_drive_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/')
}

fn normalize_slashes_lower(path: &str) -> String {
    path.chars()
        .map(|c| {
            if c == '/' {
                '\\'
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect()
}

fn process_temp_dir() -> Option<&'static str> {
    static TEMP_DIR: OnceLock<Option<String>> = OnceLock::new();
    TEMP_DIR
        .get_or_init(|| {
            let mut dir = normalize_slashes_lower(&std::env::temp_dir().to_string_lossy());
            if dir.is_empty() {
                return None;
            }
            if !dir.ends_with('\\') {
                dir.push('\\');
            }
            Some(dir)
        })
        .as_deref()
}

fn is_temp_or_installer_path(path: &str) -> bool {
    let normalized = normalize_slashes_lower(path);
    const MARKERS: [&str; 5] = [
        "\\appdata\\local\\temp\\",
        "\\windows\\temp\\",
        "\\windows\\installer\\",
        "\\package cache\\",
        "\\squirreltemp\\",
    ];
    if MARKERS.iter().any(|marker| normalized.contains(marker)) {
        return true;
    }
    process_temp_dir().is_some_and(|temp| normalized.starts_with(temp))
}

fn is_installer_stem(stem: &str) -> bool {
    let lower = stem.to_ascii_lowercase();
    // NSIS self-deleting uninstaller stub copied to temp as `Au_.exe`.
    if lower == "au_" || is_inno_uninstaller(&lower) {
        return true;
    }
    let tokens = split_identifier_tokens(stem);
    if tokens.is_empty() {
        return false;
    }
    const EXACT_TOKENS: [&str; 12] = [
        "msiexec",
        "setup",
        "install",
        "installer",
        "uninstall",
        "uninstaller",
        "uninst",
        "updater",
        "autoupdate",
        "autoupdater",
        "bootstrapper",
        "vcredist",
    ];
    const SUFFIX_TOKENS: [&str; 7] = [
        "setup",
        "install",
        "installer",
        "uninstall",
        "uninstaller",
        "uninst",
        "updater",
    ];
    if tokens.iter().any(|token| {
        EXACT_TOKENS.contains(&token.as_str())
            || token == "redist"
            || is_inno_uninstaller(token)
            || SUFFIX_TOKENS.iter().any(|suffix| token.ends_with(suffix))
            || token.ends_with("bootstrapper")
    }) {
        return true;
    }
    tokens
        .last()
        .is_some_and(|last| last == "update" || last.ends_with("update"))
}

fn is_inno_uninstaller(token: &str) -> bool {
    token
        .strip_prefix("unins")
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
}

fn is_installer_display_name(name: &str) -> bool {
    let tokens = split_identifier_tokens(name);
    if tokens.is_empty() {
        return false;
    }
    const WORDS: [&str; 11] = [
        "setup",
        "installer",
        "uninstaller",
        "uninstall",
        "updater",
        "autoupdater",
        "bootstrapper",
        "installshield",
        "instalador",
        "desinstalador",
        "actualizador",
    ];
    if tokens.iter().any(|token| WORDS.contains(&token.as_str())) {
        return true;
    }
    tokens.last().is_some_and(|last| last == "update")
}

/// Splits an executable stem or display name into lowercase ASCII word tokens
/// on non-alphanumeric separators and camelCase boundaries.
fn split_identifier_tokens(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    for chunk in text.split(|c: char| !c.is_ascii_alphanumeric()) {
        if chunk.is_empty() {
            continue;
        }
        let chars: Vec<char> = chunk.chars().collect();
        let mut start = 0;
        for i in 1..chars.len() {
            let prev = chars[i - 1];
            let curr = chars[i];
            let next = chars.get(i + 1).copied();
            let boundary = ((prev.is_ascii_lowercase() || prev.is_ascii_digit())
                && curr.is_ascii_uppercase())
                || (prev.is_ascii_uppercase()
                    && curr.is_ascii_uppercase()
                    && next.is_some_and(|n| n.is_ascii_lowercase()));
            if boundary {
                tokens.push(
                    chars[start..i]
                        .iter()
                        .map(char::to_ascii_lowercase)
                        .collect(),
                );
                start = i;
            }
        }
        tokens.push(
            chars[start..]
                .iter()
                .map(char::to_ascii_lowercase)
                .collect(),
        );
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_splash_stub_with_same_display_name_in_same_install_folder() {
        let splash = r"c:\program files (x86)\3utools\3utoolsstart.exe";
        let main = r"c:\program files (x86)\3utools\3utools.exe";
        let mut roster = Roster::default();
        let dedup = RecentDedup::default();
        let now = Instant::now();

        roster.sync([splash]);
        roster.sync([main]);
        assert_eq!(roster.recent(), [splash]);

        let forget = dedup.duplicates_to_forget(&roster, now, |id| match id {
            p if p == splash || p == main => Some("3uTools"),
            _ => None,
        });
        assert_eq!(forget, vec![splash.to_owned()]);
    }

    #[test]
    fn evicts_short_lived_squirrel_updater_handoff_even_before_display_name_loads() {
        let updater = r"c:\users\alex\appdata\local\discord\update.exe";
        let main = r"c:\users\alex\appdata\local\discord\app-1.0.9163\discord.exe";
        let mut roster = Roster::default();
        let mut dedup = RecentDedup::default();
        let t0 = Instant::now();

        dedup.observe([updater], t0);
        roster.sync([updater]);
        // Updater closes after 2s, then main opens 4s later (e.g. after UAC/load).
        let t1 = t0 + Duration::from_secs(2);
        dedup.observe([], t1);
        roster.sync([]);
        let t2 = t1 + Duration::from_secs(4);
        dedup.observe([main], t2);
        roster.sync([main]);

        let forget = dedup.duplicates_to_forget(&roster, t2, |_| None);
        assert_eq!(forget, vec![updater.to_owned()]);
    }

    #[test]
    fn evicts_duplicate_in_recent_when_both_binaries_already_closed() {
        let splash = r"c:\program files (x86)\3utools\3utoolsstart.exe";
        let main = r"c:\program files (x86)\3utools\3utools.exe";
        let roster = Roster::new(Vec::new(), vec![main.into(), splash.into()]);
        let dedup = RecentDedup::default();
        let forget = dedup.duplicates_to_forget(&roster, Instant::now(), |id| match id {
            p if p == splash || p == main => Some("3uTools"),
            _ => None,
        });
        assert_eq!(forget, vec![splash.to_owned()]);
    }

    #[test]
    fn keeps_distinct_suite_apps_in_the_same_directory() {
        let word = r"c:\program files\microsoft office\root\office16\winword.exe";
        let excel = r"c:\program files\microsoft office\root\office16\excel.exe";
        let mut roster = Roster::default();
        let mut dedup = RecentDedup::default();
        let t0 = Instant::now();

        dedup.observe([word], t0);
        roster.sync([word]);
        let t1 = t0 + Duration::from_secs(2);
        dedup.observe([], t1);
        roster.sync([]);
        let t2 = t1 + Duration::from_secs(1);
        dedup.observe([excel], t2);
        roster.sync([excel]);

        let forget = dedup.duplicates_to_forget(&roster, t2, |id| match id {
            p if p == word => Some("Word"),
            p if p == excel => Some("Excel"),
            _ => None,
        });
        assert!(
            forget.is_empty(),
            "closing Word and opening Excel must never evict Word from Recent Apps"
        );
    }

    #[test]
    fn ignores_unrelated_apps_under_generic_roots() {
        assert!(!same_app_install_root(
            r"c:\windows\system32\notepad.exe",
            r"c:\windows\system32\calc.exe"
        ));
        assert!(!same_app_install_root(
            r"c:\program files\appa\app.exe",
            r"c:\program files\appb\app.exe"
        ));
        assert!(!same_app_install_root(
            r"c:\users\alex\downloads\tool1.exe",
            r"c:\users\alex\downloads\tool2.exe"
        ));
        assert!(!same_app_install_root(
            r"c:\users\alex\appdata\local\programs\appa\a.exe",
            r"c:\users\alex\appdata\local\programs\appb\b.exe"
        ));
        assert!(!same_app_install_root(r"d:\a.exe", r"d:\b.exe"));
        assert!(same_app_install_root(
            r"d:\3utools\3utoolsstart.exe",
            r"d:\3utools\bin\3utools.exe"
        ));
    }

    #[test]
    fn identifies_installers_uninstallers_updaters_and_temp_binaries() {
        let cases = [
            (r"c:\windows\system32\msiexec.exe", None),
            (
                r"c:\users\alex\appdata\local\temp\is-k83f2.tmp\muelle.tmp",
                None,
            ),
            (
                r"c:\users\alex\appdata\local\temp\7zsfx1234\launcher.exe",
                None,
            ),
            (
                r"c:\programdata\package cache\{9f3a}\vc_redist.x64.exe",
                None,
            ),
            (r"c:\users\alex\appdata\local\squirreltemp\setup.exe", None),
            (r"c:\users\alex\downloads\muelle_0.1.36_x64-setup.exe", None),
            (r"c:\users\alex\downloads\chromesetup.exe", None),
            (
                r"c:\users\alex\downloads\vscodeusersetup-x64-1.99.0.exe",
                None,
            ),
            (r"c:\users\alex\downloads\firefox installer.exe", None),
            (r"c:\program files\app\unins000.exe", None),
            (r"c:\program files\app\uninstall.exe", None),
            (r"c:\users\alex\appdata\local\discord\update.exe", None),
            (
                r"c:\program files (x86)\google\update\googleupdate.exe",
                None,
            ),
            (r"c:\users\alex\downloads\vc_redist.x64.exe", None),
            (
                r"c:\users\alex\downloads\vlc-3.0.21-win64.exe",
                Some("VLC media player 3.0.21 Setup"),
            ),
            (
                r"c:\users\alex\downloads\7z2409-x64.exe",
                Some("7-Zip 24.09 (x64) Setup"),
            ),
            (
                r"c:\users\alex\downloads\app-package.exe",
                Some("Instalador de MiApp"),
            ),
        ];
        for (id, name) in cases {
            assert!(
                is_installer_or_updater(id, name),
                "expected installer/updater match for `{id}` (name: {name:?})"
            );
        }
    }

    #[test]
    fn keeps_regular_apps_shortcuts_and_uwp_apps_in_recent() {
        let cases = [
            (
                r"c:\users\alex\appdata\local\jdownloader 2.0\jdownloader2.exe",
                Some("JDownloader 2"),
            ),
            (
                r"c:\users\alex\appdata\local\programs\microsoft vs code\code.exe",
                Some("Visual Studio Code"),
            ),
            (
                r"c:\program files\google\chrome\application\chrome.exe",
                Some("Google Chrome"),
            ),
            (
                r"c:\users\alex\appdata\local\discord\app-1.0.9163\discord.exe",
                Some("Discord"),
            ),
            (
                r"c:\program files\videolan\vlc\vlc.exe",
                Some("VLC media player"),
            ),
            (
                r"c:\program files\obs-studio\bin\64bit\obs64.exe",
                Some("OBS Studio"),
            ),
            (
                r"c:\program files (x86)\3utools\3utools.exe",
                Some("3uTools"),
            ),
            (
                r"c:\program files\7-zip\7zfm.exe",
                Some("7-Zip File Manager"),
            ),
            (
                r"c:\program files (x86)\msi afterburner\msiafterburner.exe",
                Some("MSI Afterburner"),
            ),
            (
                r"shell:AppsFolder\Microsoft.DesktopAppInstaller_8wekyb3d8bbwe!App",
                Some("App Installer"),
            ),
            (
                r"c:\users\alex\desktop\Setup Guide.lnk",
                Some("Setup Guide"),
            ),
            (r"muelle:browser-profile:chrome:Default", Some("Chrome")),
        ];
        for (id, name) in cases {
            assert!(
                !is_installer_or_updater(id, name),
                "unexpected false positive for `{id}` (name: {name:?})"
            );
        }
    }

    #[test]
    fn duplicates_to_forget_prunes_installers_and_temp_binaries_from_recent() {
        let setup = r"c:\users\alex\downloads\vlc-3.0.21-win64.exe";
        let inno = r"c:\users\alex\appdata\local\temp\is-1234.tmp\app.tmp";
        let normal = r"c:\program files\videolan\vlc\vlc.exe";
        let roster = Roster::new(Vec::new(), vec![normal.into(), setup.into(), inno.into()]);
        let dedup = RecentDedup::default();
        let forget = dedup.duplicates_to_forget(&roster, Instant::now(), |id| match id {
            p if p == setup => Some("VLC media player 3.0.21 Setup"),
            p if p == normal => Some("VLC media player"),
            _ => None,
        });
        assert_eq!(forget, vec![setup.to_owned(), inno.to_owned()]);
    }

    #[test]
    fn skips_deleted_local_executables_when_closing() {
        let deleted = r"c:\users\alex\downloads\nonexistent_muelle_test_binary_987654321.exe";
        assert!(!should_remember_recent(deleted, Some("Generic Binary")));
    }
}
