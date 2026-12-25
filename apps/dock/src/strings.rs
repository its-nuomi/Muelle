//! User-facing dock text. The language follows
//! the Windows display language unless the user overrides it in Settings.
//! `&` marks the menu access key.

use std::sync::atomic::{AtomicU8, Ordering};

use muelle_config::Language;
use muelle_shell::system::{UiLanguage, ui_language};

mod ar;
mod bn;
mod de;
mod en;
mod es;
mod fa;
mod fr;
mod hi;
mod ko;
mod pt;
mod ru;
mod tr;
mod zh;
mod zh_tw;

pub struct Strings {
    pub open: &'static str,
    pub new_window: &'static str,
    pub keep_in_dock: &'static str,
    pub show_in_explorer: &'static str,
    pub quit_app: &'static str,
    pub end_task: &'static str,
    pub end_task_failed: &'static str,
    pub empty_bin: &'static str,
    pub turn_hiding_on: &'static str,
    pub turn_hiding_off: &'static str,
    pub quit_dock: &'static str,
    pub start: &'static str,
    pub remove: &'static str,
    pub close_window: &'static str,
    pub ungroup: &'static str,
    /// Adds a separator after a pinned app or group (issue #152).
    pub add_separator: &'static str,
    pub settings: &'static str,
    pub run_as_admin: &'static str,
    pub task_manager: &'static str,
    pub windows_settings: &'static str,
    pub usage_title: &'static str,
    /// The five-hour and seven-day limits, short, on the Dock's usage card.
    pub usage_session: &'static str,
    pub usage_weekly: &'static str,
    pub usage_refresh: &'static str,
    pub claude_permission: &'static str,
    pub claude_question: &'static str,
    pub claude_done: &'static str,
    pub notice_open: &'static str,
    pub usage_refreshing: &'static str,
    pub usage_sign_in: &'static str,
    pub usage_claude_sign_in: &'static str,
    pub usage_gemini_sign_in: &'static str,
    pub usage_unavailable: &'static str,
    pub usage_loading: &'static str,
    pub usage_stale: &'static str,
    pub usage_resets: &'static str,
    pub usage_updated: &'static str,
    pub usage_used: &'static str,
    pub media_title: &'static str,
    /// The island's label for Muelle's own player with no track yet.
    pub media_idle: &'static str,
    pub media_no_output: &'static str,
    pub media_no_progress: &'static str,
    pub media_search: &'static str,
    pub media_scanning: &'static str,
    pub media_empty: &'static str,
    pub media_no_matches: &'static str,
    pub folder_empty: &'static str,
    pub folder_unavailable: &'static str,
    pub change_folder: &'static str,
    pub remove_from_dock: &'static str,
    pub shell_operation_failed: &'static str,
    pub keyboard_settings: &'static str,
    /// The island's context menu: hide the part right-clicked, or open its page.
    pub island_hide_player: &'static str,
    pub island_hide_usage: &'static str,
    pub island_settings: &'static str,
    /// The shelf's popup title.
    pub shelf_title: &'static str,
    /// Shown while a file is dragged over the bar.
    pub shelf_drop: &'static str,
    /// The shelf's limits, under the drop hint.
    pub shelf_limit: &'static str,
    /// Empties the shelf.
    pub shelf_clear: &'static str,
    /// Under a file still being copied.
    pub shelf_copying: &'static str,
    /// A dropped file was over the size limit.
    pub shelf_too_large: &'static str,
    /// The shelf had no room for a dropped file.
    pub shelf_full: &'static str,
    /// A dropped folder was left out.
    pub shelf_folder: &'static str,
    /// A dropped file could not be copied.
    pub shelf_failed: &'static str,
    /// A Dock item's tile (#195): the item that opens the colors, then the
    /// colors' menu.
    pub icon_color: &'static str,
    pub icon_color_auto: &'static str,
    pub icon_color_more: &'static str,
    pub icon_color_none: &'static str,
    /// The names of `tiles::PALETTE`, in its order.
    pub tile_colors: [&'static str; 10],
    /// The menu bar's speaker menu: its two lists and Windows' sound page.
    pub sound_output: &'static str,
    pub sound_input: &'static str,
    pub sound_settings: &'static str,
    /// Windows' volume mixer, where each app's volume is set.
    pub volume_mixer: &'static str,
    /// The menu of the user's phrases in the bar.
    pub edit_quotes: &'static str,
    /// The battery's menu: Windows' power modes, in `PowerMode::ALL` order.
    pub power_mode: &'static str,
    pub power_modes: [&'static str; 3],
    pub battery_saver: &'static str,
    pub battery_settings: &'static str,
    pub keyboard: &'static str,
    pub jump_pinned: &'static str,
    pub jump_frequent: &'static str,
    pub jump_recent: &'static str,
    pub jump_tasks: &'static str,
    pub system_about: &'static str,
    pub system_windows_settings: &'static str,
    pub system_muelle_settings: &'static str,
    pub system_force_quit_app: &'static str,
    pub system_force_quit: &'static str,
    pub system_no_apps: &'static str,
    pub system_sleep: &'static str,
    pub system_restart: &'static str,
    pub system_shut_down: &'static str,
    pub system_lock: &'static str,
    pub system_sign_out: &'static str,
    pub system_ask_restart: &'static str,
    pub system_ask_shut_down: &'static str,
    pub system_ask_sign_out: &'static str,
    pub system_ask_force_quit: &'static str,
    /// The Dock clock's menu (issue #159).
    pub date_time_settings: &'static str,
    pub hide_clock: &'static str,
    /// Pinned dock folder stacks (issue #176).
    pub add_folder_to_dock: &'static str,
    pub open_in_explorer: &'static str,
    pub folder_sort_by: &'static str,
    pub folder_sort_name: &'static str,
    pub folder_sort_date_added: &'static str,
    pub folder_sort_date_modified: &'static str,
    pub folder_sort_kind: &'static str,
    pub folder_view_as: &'static str,
    pub folder_view_grid: &'static str,
    pub folder_view_fan: &'static str,
    pub folder_view_list: &'static str,
    /// Right-click Start button options (Windows Win+X style, issue #285).
    pub start_apps_and_features: &'static str,
    pub start_mobility_center: &'static str,
    pub start_event_viewer: &'static str,
    pub start_system: &'static str,
    pub start_device_manager: &'static str,
    pub start_network_connections: &'static str,
    pub start_disk_management: &'static str,
    pub start_computer_management: &'static str,
    pub start_powershell: &'static str,
    pub start_powershell_admin: &'static str,
    pub start_terminal: &'static str,
    pub start_terminal_admin: &'static str,
    pub start_run: &'static str,
    pub start_desktop: &'static str,
}

/// 0 = not chosen yet (follow Windows). Nonzero values identify static catalogs.
static LANGUAGE: AtomicU8 = AtomicU8::new(0);

pub fn set_language(language: Language) {
    let chosen = match language {
        Language::Auto => ui_language(),
        Language::Es => UiLanguage::Spanish,
        Language::En => UiLanguage::English,
        Language::Fr => UiLanguage::French,
        Language::De => UiLanguage::German,
        Language::Zh => UiLanguage::ChineseSimplified,
        Language::ZhTw => UiLanguage::ChineseTraditional,
        Language::Hi => UiLanguage::Hindi,
        Language::Ar => UiLanguage::Arabic,
        Language::Bn => UiLanguage::Bengali,
        Language::Pt => UiLanguage::Portuguese,
        Language::Ru => UiLanguage::Russian,
        Language::Ko => UiLanguage::Korean,
        Language::Fa => UiLanguage::Persian,
        Language::Tr => UiLanguage::Turkish,
    };
    let stored = match chosen {
        UiLanguage::Spanish => 1,
        UiLanguage::English => 2,
        UiLanguage::French => 3,
        UiLanguage::ChineseSimplified => 4,
        UiLanguage::ChineseTraditional => 14,
        UiLanguage::Hindi => 5,
        UiLanguage::Arabic => 6,
        UiLanguage::Bengali => 7,
        UiLanguage::Portuguese => 8,
        UiLanguage::Russian => 9,
        UiLanguage::Korean => 10,
        UiLanguage::Persian => 11,
        UiLanguage::Turkish => 13,
        UiLanguage::German => 12,
    };
    LANGUAGE.store(stored, Ordering::Relaxed);
}

fn chosen_language() -> u8 {
    let language = LANGUAGE.load(Ordering::Relaxed);
    if language == 0 {
        set_language(Language::Auto);
        LANGUAGE.load(Ordering::Relaxed)
    } else {
        language
    }
}

pub fn text() -> &'static Strings {
    match chosen_language() {
        1 => &es::TEXT,
        3 => &fr::TEXT,
        4 => &zh::TEXT,
        14 => &zh_tw::TEXT,
        5 => &hi::TEXT,
        6 => &ar::TEXT,
        7 => &bn::TEXT,
        8 => &pt::TEXT,
        9 => &ru::TEXT,
        10 => &ko::TEXT,
        11 => &fa::TEXT,
        13 => &tr::TEXT,
        12 => &de::TEXT,
        _ => &en::TEXT,
    }
}

/// The language the text is in, never `Auto`. Part of the menu bar's
/// rendered-content key.
pub fn language() -> Language {
    match chosen_language() {
        1 => Language::Es,
        3 => Language::Fr,
        4 => Language::Zh,
        14 => Language::ZhTw,
        5 => Language::Hi,
        6 => Language::Ar,
        7 => Language::Bn,
        8 => Language::Pt,
        9 => Language::Ru,
        10 => Language::Ko,
        11 => Language::Fa,
        13 => Language::Tr,
        12 => Language::De,
        _ => Language::En,
    }
}
