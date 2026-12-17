//! The search window: its state, input handling and message procedure.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use muelle_config::{
    Appearance, Config, Glass, Hotkey, SearchConfig, SearchMonitor, SearchStyle, SearchTheme,
};
use muelle_shell::power;
use muelle_shell::search_link;
use muelle_shell::system::{accent_color, transparency_enabled, uses_light_theme};
use windows::Win32::Foundation::{HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DONOTROUND, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
    MONITORINFO, MonitorFromPoint, MonitorFromWindow, UpdateWindow, ValidateRect,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    CreateMutexW, INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::Ime::ISC_SHOWUICOMPOSITIONWINDOW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SetFocus, VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LBUTTON, VK_NEXT, VK_OEM_COMMA,
    VK_PRIOR, VK_RETURN, VK_SHIFT, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, CreateWindowExW, DefWindowProcW, DestroyWindow,
    DispatchMessageW, GetCaretBlinkTime, GetCursorPos, GetForegroundWindow, GetMessageW,
    HWND_TOPMOST, IDC_ARROW, IsWindowVisible, KillTimer, LoadCursorW, MSG, PostMessageW,
    PostQuitMessage, RegisterClassW, SC_CLOSE, SC_KEYMENU, SPI_GETCLIENTAREAANIMATION, SW_HIDE,
    SW_SHOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    SetForegroundWindow, SetPropW, SetTimer, SetWindowPos, ShowWindow, SystemParametersInfoW,
    TranslateMessage, WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CHAR, WM_CLOSE, WM_DESTROY,
    WM_DPICHANGED, WM_ERASEBKGND, WM_HOTKEY, WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION,
    WM_IME_SETCONTEXT, WM_IME_STARTCOMPOSITION, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONUP, WM_SYSCHAR, WM_SYSCOMMAND,
    WM_TIMER, WNDCLASSW, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{BOOL, Error, Result, w};

use crate::contents;
use crate::dictionary::{self, Definition, Dictionary};
use crate::history::History;
use crate::icons::{self, Loaded};
use crate::ime;
use crate::index;
use crate::input::{self, Edit, Typing, key_down};
use crate::launchpad::{Hidden, Pins, Slot};
use crate::mirror::Mirror;
use crate::render::{self, Layout, Look, Renderer, View};
use crate::search::{
    self, Contents, Entries, Entry, Extras, Kind, MAX_ROWS, Narrowing, Query, Row,
};
use crate::state::{DROP_MS, HOLD_MS, Held, Launch};
use crate::strings::{self, Strings};
use crate::textfield::TextField;
use crate::uninstall::{self, Removal};
use crate::{dates, hotkey, shell, surface};
use muelle_shell::tiles;
use muelle_shell::winkey::WinKey;

mod launch;

const WM_APP_INDEX: u32 = WM_APP + 2;
const WM_APP_ICON: u32 = WM_APP + 3;
const WM_APP_CONTENTS: u32 = WM_APP + 5;
const WM_APP_DICTIONARY: u32 = WM_APP + 6;
/// What Start shows has been read for the launcher.
const WM_APP_START: u32 = WM_APP + 7;
const DICTIONARY_CACHE_LIMIT: usize = 128;

/// The tallest a full definition gets before it scrolls.
const MAX_PANEL: f32 = 440.0;
/// How far one notch of the mouse wheel scrolls.
const SCROLL_STEP: f32 = 48.0;

const CARET_TIMER: usize = 1;
/// Reclaims the shortcut if Settings never gives it back.
const RESUME_TIMER: usize = 2;
const RESUME_AFTER_MS: u32 = 30_000;
/// Gives idle memory back once the window has been hidden and quiet this long,
/// as the dock does.
const REST_TIMER: usize = 3;
const REST_AFTER_MS: u32 = 3_000;
const ICON_CACHE_LIMIT: usize = 1000;
/// Hides the launcher once it has faded out.
const LEAVE_TIMER: usize = 4;
/// Opens an item's menu once the left button has been held on it this long,
/// without moving further than `HOLD_SLACK`.
const HOLD_TIMER: usize = 6;
/// Puts a let go icon back on the page once it has settled.
const DROP_TIMER: usize = 7;
const HOLD_SLACK: f32 = 8.0;
/// Puts the dock above the launcher again while it slides into view.
const RAISE_TIMER: usize = 5;
/// Moves on the fade of the wallpaper behind the launcher.
const FADE_TIMER: usize = 8;
const FADE_EVERY_MS: u32 = 15;
const RAISE_EVERY_MS: u32 = 60;
const RAISE_TIMES: u32 = 12;

enum IndexUpdate {
    Apps(Vec<Entry>),
    /// Always the last message of a rebuild, with the request's number.
    Files(u64, Vec<Entry>),
}

/// Builds the index on its own thread each time it is asked to.
fn spawn_indexer(window: HWND) -> (Sender<(u64, index::Options)>, Receiver<IndexUpdate>) {
    let (requests, incoming) = channel::<(u64, index::Options)>();
    let (outgoing, updates) = channel();
    let window = window.0 as isize;
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let publish = |update| {
            let sent = outgoing.send(update).is_ok();
            unsafe {
                let target = Some(HWND(window as *mut _));
                let _ = PostMessageW(target, WM_APP_INDEX, WPARAM(0), LPARAM(0));
            }
            sent
        };
        while let Ok(mut request) = incoming.recv() {
            // Only the newest settings matter.
            while let Ok(newer) = incoming.try_recv() {
                request = newer;
            }
            // On failure, keep whatever list of apps we already have.
            if let Ok(apps) = index::apps() {
                publish(IndexUpdate::Apps(apps));
            }
            let files = index::files(&request.1);
            if !publish(IndexUpdate::Files(request.0, files)) {
                break;
            }
        }
    });
    (requests, updates)
}

/// Work to do once the application state is no longer borrowed, because these
/// calls can send further messages to the window.
enum Action {
    None,
    Show,
    /// Open as the full-screen launcher.
    Launch,
    /// Locking, sleeping and the like.
    Session(fn() -> Result<()>),
    Hide,
    /// The result list changed, so resize and redraw.
    Refresh,
    Redraw,
    /// Hide the window, then open the target.
    Open(String),
    /// Hide the window, then focus an existing window of the app or launch it (#244).
    OpenApp(String),
    Reveal(String),
    RunAsAdmin(String),
    Uninstall(Removal),
    OpenSettings,
}

struct App {
    window: HWND,
    config: SearchConfig,
    /// The dock's theme, which the search window shares.
    appearance: Appearance,
    /// The icons' tiles, which the dock's settings choose for both.
    tiles: Option<tiles::Style>,
    strings: &'static Strings,
    config_path: PathBuf,
    /// When the settings file was last changed, as of reading it.
    config_stamp: Option<SystemTime>,
    history: History,
    renderer: Renderer,
    field: TextField,
    rows: Vec<Row>,
    selected: usize,
    /// The category the results are narrowed to.
    only: Option<Kind>,
    /// Set while the window is the full-screen launcher.
    launch: Option<Launch>,
    /// Set while the launcher is fading out.
    leaving: bool,
    /// How many more times to put the dock above the launcher.
    raises: u32,
    /// Where the left button is being held, and whether that has already
    /// opened a menu.
    press: Option<(f32, f32)>,
    held: bool,
    /// Apps left out of the launcher.
    hidden: Hidden,
    /// Something was uninstalled, so the list of apps is out of date.
    apps_changed: bool,
    /// Wheel movement not yet enough to turn a page, and when one last turned.
    wheel: i32,
    turned: Option<Instant>,
    pins: Pins,
    /// What Start showed when last read, and the way to read it again.
    start: launch::StartView,
    start_requests: Sender<()>,
    start_views: Receiver<launch::StartView>,
    /// The dock's pinned apps, suggested to the launcher.
    dock_pins: Vec<String>,
    /// The dock's process, whose windows stay above the launcher.
    dock: u32,

    apps: Vec<Entry>,
    files: Vec<Entry>,
    /// The files that matched the last queries typed, searched first.
    narrowing: Narrowing,
    indexer: Sender<(u64, index::Options)>,
    index_updates: Receiver<IndexUpdate>,
    index_options: index::Options,
    /// Numbers the latest request to rebuild.
    index_id: u64,
    indexing: bool,
    indexed_at: Instant,

    icon_requests: Sender<String>,
    icon_results: Receiver<Loaded>,
    icons_requested: HashSet<String>,

    dictionary_worker: Option<(
        Sender<dictionary::LookupRequest>,
        Receiver<dictionary::LookupResponse>,
    )>,
    dictionary_cache: HashMap<String, Option<Definition>>,
    dictionary_id: u64,
    definition: Option<Definition>,
    /// The word `definition` was looked up for.
    defined_word: Option<String>,
    /// Whether `renderer.blocks` currently holds a full definition layout.
    definition_panel_shown: bool,
    panel_scroll: f32,

    content_requests: Sender<contents::Request>,
    content_responses: Receiver<contents::Response>,
    /// The search inside files that `contents` belongs to.
    content_query: Option<(Vec<String>, usize)>,
    content_id: u64,
    contents: Contents,

    /// True after text edits until the coalesced search runs before painting or acting.
    search_dirty: bool,
    /// Last pixel size passed to `SetWindowPos`, avoiding redundant window resizes.
    window_size: (i32, i32),

    /// How much fits on the current screen.
    max_rows: usize,
    max_panel: f32,

    /// The shortcut currently in effect.
    hotkey: Option<Hotkey>,
    hotkey_suspended: bool,
    /// The wallpaper behind the launcher, while it is open over one.
    mirror: Option<Mirror>,
    /// Set while the Windows key opens the launcher.
    win_key: Option<WinKey>,

    scale: f32,
    look: Look,
    host_backdrop: bool,
    caret_visible: bool,
    last_mouse: (i32, i32),
    typing: Typing,
    /// How many characters before the caret an input method is still
    /// composing (see `ime`).
    composed: usize,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` on the state. Returns `None` before setup, or when a message
/// arrives while the state is already in use.
fn with_app<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Runs the search process until the dock `dock` exits or search is turned off.
pub fn run(dock_id: u32) -> Result<()> {
    // SAFETY: Standard window creation and message loop on this one thread;
    // the names are static and the handles live as long as the process.
    unsafe {
        // Only one search process at a time. A restarted dock may start the
        // new one before the old one has noticed, so wait for it briefly.
        let mutex = CreateMutexW(None, false, w!("Local\\Muelle.Search"))?;
        let owned = WaitForSingleObject(mutex, 10_000);
        if owned.0 != 0 && owned.0 != 0x80 {
            return Ok(());
        }
        let dock = OpenProcess(PROCESS_SYNCHRONIZE, false, dock_id)?;

        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;

        let config_path = muelle_config::default_path();
        let config = load(&config_path).unwrap_or_default();
        if !config.search.enabled {
            return Ok(());
        }

        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_procedure),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: search_link::SEARCH_WINDOW_CLASS,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(Error::from_thread());
        }
        let window = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            search_link::SEARCH_WINDOW_CLASS,
            w!("Muelle Search"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance),
            None,
        )?;
        install(window, config, config_path, dock_id)?;
        close_with(dock, window);

        let mut message = MSG::default();
        // GetMessageW returns -1 on error, which must also end the loop.
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

/// Closes `window` when the process behind `dock` exits.
fn close_with(dock: HANDLE, window: HWND) {
    let (dock, window) = (dock.0 as isize, window.0 as isize);
    std::thread::spawn(move || {
        // SAFETY: The handle is never closed, and only a message is posted.
        unsafe {
            WaitForSingleObject(HANDLE(dock as *mut _), INFINITE);
            let target = Some(HWND(window as *mut _));
            let _ = PostMessageW(target, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    });
}

/// The saved configuration; `None` if it cannot be read just now.
fn load(path: &Path) -> Option<Config> {
    match muelle_config::load(path) {
        Ok(saved) => Some(saved.unwrap_or_default()),
        Err(error) => {
            muelle_shell::log::line(&format!("búsqueda: {error}"));
            None
        }
    }
}

/// Creates the state, claims the shortcut and starts indexing.
fn install(window: HWND, config: Config, config_path: PathBuf, dock: u32) -> Result<()> {
    let (indexer, index_updates) = spawn_indexer(window);
    let (icon_requests, icon_results) = icons::spawn(window, WM_APP_ICON);
    let (content_requests, content_responses) = contents::spawn(window, WM_APP_CONTENTS);
    let (start_requests, start_views) = launch::spawn_start_reader(window, WM_APP_START);
    let strings = strings::for_language(config.language);
    let appearance = config.appearance;
    let tiles = chosen_tiles(&config);
    let dock_pins = config.pinned;
    let config = config.search;
    let look = look(&config, appearance, tiles);
    let history_path = config_path.with_file_name("search-history.tsv");
    let host_backdrop = init_window_style(window);
    let mut app = App {
        window,
        index_options: index::Options::new(&config),
        config_stamp: modified(&config_path),
        config,
        appearance,
        tiles,
        strings,
        hidden: Hidden::load(config_path.with_file_name("launchpad-hidden.txt")),
        config_path,
        history: History::load(history_path.clone()),
        renderer: Renderer::new()?,
        field: TextField::default(),
        rows: Vec::new(),
        selected: 0,
        only: None,
        launch: None,
        leaving: false,
        raises: 0,
        press: None,
        held: false,
        apps_changed: false,
        wheel: 0,
        turned: None,
        pins: Pins::load(history_path.with_file_name("launchpad-pins.txt")),
        start: launch::StartView::default(),
        start_requests,
        start_views,
        dock_pins,
        dock,
        apps: index::settings(strings),
        files: Vec::new(),
        narrowing: Narrowing::default(),
        indexer,
        index_updates,
        index_id: 0,
        indexing: false,
        indexed_at: Instant::now(),
        icon_requests,
        icon_results,
        icons_requested: HashSet::new(),
        dictionary_worker: Dictionary::installed()
            .map(|dict| dictionary::spawn(window, WM_APP_DICTIONARY, dict)),
        dictionary_cache: HashMap::new(),
        dictionary_id: 0,
        definition: None,
        defined_word: None,
        definition_panel_shown: false,
        panel_scroll: 0.0,
        content_requests,
        content_responses,
        content_query: None,
        content_id: 0,
        contents: Contents::Pending,
        search_dirty: false,
        window_size: (1, 1),
        max_rows: MAX_ROWS,
        max_panel: MAX_PANEL,
        hotkey: None,
        hotkey_suspended: false,
        mirror: None,
        win_key: None,
        scale: 1.0,
        look,
        host_backdrop,
        caret_visible: true,
        last_mouse: (0, 0),
        typing: Typing::default(),
        composed: 0,
    };
    app.sync_hotkey();
    // Start's pins are there for the launcher's first opening.
    if app.config.launchpad() {
        app.read_start();
    }
    app.rebuild_index(true);
    app.look.glass = effective_glass(
        app.look.glass,
        app.host_backdrop,
        is_auto_theme(app.config.theme, app.appearance),
    );
    APP.with(|cell| *cell.borrow_mut() = Some(app));
    rest_later(window);
    Ok(())
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn chosen_appearance(theme: SearchTheme, appearance: Appearance) -> Appearance {
    match theme {
        SearchTheme::Dock => appearance,
        SearchTheme::Windows => Appearance::Auto,
        SearchTheme::Light => Appearance::Light,
        SearchTheme::Dark => Appearance::Dark,
    }
}

fn is_auto_theme(theme: SearchTheme, appearance: Appearance) -> bool {
    chosen_appearance(theme, appearance) == Appearance::Auto
}

/// Drops the DWM host backdrop when the OS rejects it, falling back to solid
/// only for `Appearance::Auto` and keeping translucent fill for explicit themes.
fn effective_glass(glass: Glass, host_backdrop: bool, auto_theme: bool) -> Glass {
    if host_backdrop || glass != Glass::Blurred {
        glass
    } else if auto_theme {
        Glass::Solid
    } else {
        Glass::Translucent
    }
}

/// How the window looks: the theme chosen for it or else the dock's, and the
/// user's accent colour for the selection, as the dock's menus use it.
fn look(config: &SearchConfig, appearance: Appearance, tiles: Option<tiles::Style>) -> Look {
    let system_light = uses_light_theme();
    let chosen = chosen_appearance(config.theme, appearance);
    let theme = muelle_config::resolve(chosen, system_light, transparency_enabled());
    let glass = if config.glass {
        theme.glass
    } else {
        Glass::Solid
    };
    let accent = accent_color().map_or((10, 132, 255), |[r, g, b]| (r, g, b));
    Look {
        width: config.width as f32,
        compact: config.compact,
        headers: config.headers,
        dark: !theme.light,
        material: theme.material,
        glass,
        // The default density is the material's own (see `render::Look`).
        opacity: config.opacity as f32 / SearchConfig::default().opacity as f32,
        corners: config.corners as f32,
        accent,
        blur: config.launch_blur,
        mirrored: false,
        dim: config.launch_dim.min(80) as f32 / 100.0,
        tiles,
    }
}

/// What the dock's icons are on, which the launcher's follow. `None` keeps
/// each app's own icon.
fn chosen_tiles(config: &Config) -> Option<tiles::Style> {
    config.icon_tiles.then(|| tiles::Style::of(config))
}

/// Leaves the window's shape to the renderer and enables host backdrop once
/// at window creation. Returns whether the OS accepted host backdrop.
fn init_window_style(window: HWND) -> bool {
    // Tells the shell the same, however much of the screen the window covers.
    // SAFETY: A property on our own window; any non-null value sets it.
    unsafe {
        let _ = SetPropW(window, w!("NonRudeHWND"), Some(HANDLE(window.0)));
    }
    unsafe fn set<T>(
        window: HWND,
        attribute: windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE,
        value: T,
    ) -> bool {
        // SAFETY: `value` is a plain value of the size given.
        unsafe {
            DwmSetWindowAttribute(
                window,
                attribute,
                &value as *const T as *const _,
                size_of::<T>() as u32,
            )
            .is_ok()
        }
    }
    // SAFETY: Attributes of our own window.
    unsafe {
        // Windows' own fade would run over the launcher's.
        set(window, DWMWA_TRANSITIONS_FORCEDISABLED, BOOL::from(true));
        // The renderer rounds the corners and draws the edge itself.
        set(window, DWMWA_TRANSITIONS_FORCEDISABLED, BOOL::from(true));
        set(window, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND);
        // DWMWA_COLOR_NONE
        set(window, DWMWA_BORDER_COLOR, 0xffff_fffe_u32);
    }
    muelle_shell::system::enable_host_backdrop(window.0 as isize)
}

/// Refreshes window backdrop opt-in on Windows 11 when showing or restyling
/// the search window; on Windows 10 it reuses the initial `host_backdrop`
/// state instead of re-invoking `SetWindowCompositionAttribute` on a live HWND.
fn style_window(window: HWND, look: Look, host_backdrop: bool, auto_theme: bool) -> (bool, Glass) {
    let supported = if muelle_shell::system::is_windows_11() {
        init_window_style(window)
    } else {
        host_backdrop
    };
    (
        supported,
        effective_glass(look.glass, supported, auto_theme),
    )
}

impl App {
    /// Takes the Windows key (for Launchpad) and/or `Win+S` (for Spotlight),
    /// or gives them back.
    fn watch_win_key(&mut self, search: bool) {
        let tap = self
            .config
            .launchpad()
            .then_some(search_link::SHOW_LAUNCHPAD);
        let search_msg = search.then_some(search_link::HOTKEY);
        if tap.is_none() && search_msg.is_none() {
            self.win_key = None;
            return;
        }
        if self
            .win_key
            .as_ref()
            .is_some_and(|hook| !hook.watches(tap, search_msg))
        {
            self.win_key = None;
        }
        if self.win_key.is_none() {
            self.win_key = WinKey::watch_with_search(self.window, tap, search_msg);
        }
    }

    /// Claims the shortcut, or releases it while Settings records a new one.
    fn sync_hotkey(&mut self) {
        let shortcut = self.config.shortcut();
        let search =
            !self.hotkey_suspended && self.config.spotlight() && shortcut == Hotkey::WINDOWS_SEARCH;
        self.watch_win_key(search);
        if self.hotkey_suspended {
            hotkey::unregister(self.window);
            self.hotkey = None;
        } else if search {
            hotkey::unregister(self.window);
            let tap = self
                .config
                .launchpad()
                .then_some(search_link::SHOW_LAUNCHPAD);
            self.hotkey = if self
                .win_key
                .as_ref()
                .is_some_and(|hook| hook.watches(tap, Some(search_link::HOTKEY)))
            {
                Some(shortcut)
            } else {
                hotkey::fallback(self.window)
            };
        } else {
            self.hotkey = hotkey::claim(self.window, &self.config);
        }
    }

    /// Puts new settings into effect.
    fn apply(&mut self, config: Config) {
        let strings = strings::for_language(config.language);
        let language_changed = !std::ptr::eq(strings, self.strings);
        self.strings = strings;
        self.appearance = config.appearance;
        self.tiles = chosen_tiles(&config);
        self.dock_pins = config.pinned;
        self.config = config.search;
        self.sync_hotkey();
        if language_changed {
            // The settings pages are listed under their translated names.
            self.apps.retain(|entry| entry.kind != Kind::Setting);
            self.apps.extend(index::settings(strings));
        }
        let options = index::Options::new(&self.config);
        if options != self.index_options {
            self.index_options = options;
            self.rebuild_index(true);
        }
        self.look = look(&self.config, self.appearance, self.tiles);
        self.forget_lookups();
    }

    /// Makes the next search look everything up and lay it out afresh.
    fn forget_lookups(&mut self) {
        self.content_query = None;
        self.defined_word = None;
        self.definition = None;
        self.dictionary_id += 1;
        if self.definition_panel_shown {
            self.definition_panel_shown = false;
            self.renderer
                .set_definition(None, self.look.width, self.strings);
        }
    }

    fn rebuild_index(&mut self, even_if_busy: bool) {
        if even_if_busy || !self.indexing {
            self.index_id += 1;
            let request = (self.index_id, self.index_options.clone());
            self.indexing = self.indexer.send(request).is_ok();
        }
    }

    fn receive_index(&mut self) -> Action {
        while let Ok(update) = self.index_updates.try_recv() {
            match update {
                IndexUpdate::Apps(mut apps) => {
                    apps.extend(index::settings(self.strings));
                    self.apps = apps;
                }
                IndexUpdate::Files(id, files) if id == self.index_id => {
                    self.files = files;
                    self.narrowing.clear();
                    self.indexing = false;
                    self.indexed_at = Instant::now();
                }
                // Built with settings that have since changed.
                IndexUpdate::Files(..) => {}
            }
        }
        self.preload_icons();
        self.list_apps();
        if self.search_dirty {
            return Action::Redraw;
        }
        self.update_results();
        Action::Refresh
    }

    fn receive_contents(&mut self) -> Action {
        let mut changed = false;
        while let Ok(response) = self.content_responses.try_recv() {
            // Answers to earlier searches are out of date.
            if response.id == self.content_id {
                self.contents = match response.files {
                    Some(files) => Contents::Found(files),
                    None => Contents::Unavailable,
                };
                changed = true;
            }
        }
        if !changed {
            return Action::None;
        }
        if self.search_dirty {
            return Action::Redraw;
        }
        self.update_results();
        Action::Refresh
    }

    /// Rebuilds the list after new data arrives, keeping the user's place if
    /// they had moved down it.
    fn update_results(&mut self) {
        let selected = self.selected_target();
        self.compose();
        self.selected = self
            .rows
            .iter()
            .position(|r| Some(&r.entry.target) == selected.as_ref())
            .unwrap_or(0);
    }

    fn selected_target(&self) -> Option<String> {
        (self.selected > 0)
            .then(|| self.rows.get(self.selected))
            .flatten()
            .map(|row| row.entry.target.clone())
    }

    fn receive_dictionary(&mut self) -> Action {
        let mut latest = None;
        if let Some((_, responses)) = &self.dictionary_worker {
            while let Ok(response) = responses.try_recv() {
                if self.dictionary_cache.len() >= DICTIONARY_CACHE_LIMIT {
                    self.dictionary_cache.clear();
                }
                self.dictionary_cache
                    .insert(response.word.clone(), response.definition.clone());
                if response.id == self.dictionary_id {
                    latest = Some(response.definition);
                }
            }
        }
        let Some(definition) = latest else {
            return Action::None;
        };
        self.definition = definition;
        let text = self.field.text();
        let define = matches!(Query::parse(&text), Query::Define(_));
        self.sync_definition_panel(define);
        if self.search_dirty {
            return Action::Redraw;
        }
        self.update_results();
        Action::Refresh
    }

    /// Runs the pending coalesced search before painting or handling actions.
    fn ensure_search_current(&mut self) {
        if self.search_dirty {
            self.run_search();
        }
    }

    /// Searches again after the text changes.
    fn run_search(&mut self) {
        self.search_dirty = false;
        let text = self.field.text();
        let query = Query::parse(&text);
        // A category lasts only as long as the search it narrows.
        if !matches!(query, Query::General(_)) {
            self.only = None;
        }
        // Asking for a definition works even when previews are turned off.
        let define = matches!(query, Query::Define(_));
        let wanted = define || self.config.show_definitions;
        self.look_up(query.word().filter(|_| wanted), define);
        self.search_contents(query.content_search(self.config.show_contents));
        self.compose();
        self.selected = 0;
    }

    fn sync_definition_panel(&mut self, want_panel: bool) {
        if want_panel {
            self.renderer
                .set_definition(self.definition.as_ref(), self.look.width, self.strings);
            self.definition_panel_shown = self.definition.is_some();
        } else if self.definition_panel_shown {
            self.renderer
                .set_definition(None, self.look.width, self.strings);
            self.definition_panel_shown = false;
        }
    }

    fn look_up(&mut self, word: Option<&str>, want_panel: bool) {
        let word = word.map(str::to_lowercase);
        if word == self.defined_word {
            self.sync_definition_panel(want_panel);
            return;
        }
        self.defined_word = word.clone();
        self.panel_scroll = 0.0;
        self.dictionary_id += 1;
        let Some(word) = word else {
            self.definition = None;
            self.sync_definition_panel(false);
            return;
        };
        if let Some(cached) = self.dictionary_cache.get(&word) {
            self.definition = cached.clone();
            self.sync_definition_panel(want_panel);
            return;
        }
        self.definition = None;
        self.sync_definition_panel(false);
        if let Some((requests, _)) = &self.dictionary_worker {
            let _ = requests.send(dictionary::LookupRequest {
                id: self.dictionary_id,
                word,
            });
        }
    }

    fn search_contents(&mut self, wanted: Option<(Vec<String>, usize)>) {
        if wanted == self.content_query {
            return;
        }
        // While a word is being typed, the previous matches stay up until the
        // new ones arrive, so the window does not flicker.
        let extends = match (&self.content_query, &wanted) {
            (Some(old), Some(new)) => new.0.join(" ").starts_with(&old.0.join(" ")),
            _ => false,
        };
        if !extends {
            self.contents = Contents::Pending;
        }
        self.content_id += 1;
        if let Some((terms, limit)) = &wanted {
            let request = contents::Request {
                id: self.content_id,
                terms: terms.clone(),
                limit: *limit,
                options: self.index_options.clone(),
            };
            if self.content_requests.send(request).is_err() {
                self.contents = Contents::Unavailable;
            }
        }
        self.content_query = wanted;
    }

    /// Builds the result list from everything gathered so far.
    fn compose(&mut self) {
        let extras = Extras {
            definition: self.definition.as_ref(),
            has_dictionary: self.dictionary_worker.is_some(),
            contents: &self.contents,
            max_rows: self.max_rows,
            strings: self.strings,
        };
        let unused = History::default();
        let history = if self.config.learn {
            &self.history
        } else {
            &unused
        };
        let entries = Entries {
            apps: &self.apps,
            files: &self.files,
            narrowing: &mut self.narrowing,
        };
        self.rows = search::search(
            &self.field.text(),
            entries,
            history,
            &self.config,
            &extras,
            self.only,
        );
        let has_files = self.rows.iter().any(|row| {
            matches!(row.entry.kind, Kind::File | Kind::Folder) && row.entry.modified.is_some()
        });
        if has_files {
            let days = dates::DayContext::now();
            for row in &mut self.rows {
                if matches!(row.entry.kind, Kind::File | Kind::Folder)
                    && let Some(modified) = row.entry.modified
                    && let Some(note) =
                        dates::describe_modified(&row.entry.target, modified, self.strings, &days)
                {
                    row.entry = row.entry.clone().with_note(note);
                }
            }
        }
        if self.icons_requested.len() > ICON_CACHE_LIMIT {
            self.icons_requested.clear();
            self.renderer.clear_icons();
        }
        for row in &self.rows {
            let entry = &row.entry;
            if matches!(entry.kind, Kind::App | Kind::Folder | Kind::File)
                && self.icons_requested.insert(entry.target.clone())
            {
                let _ = self.icon_requests.send(entry.target.clone());
            }
        }
    }

    fn receive_icons(&mut self) -> Action {
        let mut visible_changed = false;
        while let Ok(loaded) = self.icon_results.try_recv() {
            if let Some(icon) = loaded.icon {
                if !visible_changed
                    && self
                        .rows
                        .iter()
                        .any(|row| row.entry.target == loaded.target)
                {
                    visible_changed = true;
                }
                self.renderer.add_icon(loaded.target, icon);
            }
        }
        // The launcher's grid shows far more than the result rows.
        if visible_changed || self.launch.is_some() {
            Action::Redraw
        } else {
            Action::None
        }
    }

    /// Chooses where to appear, on the screen picked in the settings.
    fn prepare_show(&mut self, launcher: bool) -> RECT {
        let age = Duration::from_secs(u64::from(self.config.refresh_minutes) * 60);
        if std::mem::take(&mut self.apps_changed) || self.indexed_at.elapsed() > age {
            self.rebuild_index(false);
        }
        // Windows may have switched between light and dark, or changed its
        // accent colour; the dictionary may have been added since starting.
        self.look = look(&self.config, self.appearance, self.tiles);
        if self.dictionary_worker.is_none() {
            self.dictionary_worker = Dictionary::installed()
                .map(|dict| dictionary::spawn(self.window, WM_APP_DICTIONARY, dict));
        }
        self.only = None;
        self.launch = None;
        if self.config.keep_query && !launcher {
            self.field.select_all();
        } else {
            self.field.clear();
        }
        self.caret_visible = true;
        self.typing = Typing::default();
        self.composed = 0;

        let mut cursor = POINT::default();
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let (mut dpi_x, mut dpi_y) = (96, 96);
        unsafe {
            let _ = GetCursorPos(&mut cursor);
            let monitor = match self.config.monitor {
                SearchMonitor::Mouse => MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST),
                SearchMonitor::Active => {
                    MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTONEAREST)
                }
                SearchMonitor::Primary => {
                    MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY)
                }
            };
            let _ = GetMonitorInfoW(monitor, &mut info);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        }
        self.last_mouse = (cursor.x, cursor.y);
        let work = if launcher {
            // One row short of the screen, under the menu bar: a window that
            // covers it all is taken for a fullscreen app, and games,
            // wallpapers and recorders then pause or close things.
            RECT {
                top: info.rcMonitor.top + 1,
                ..info.rcMonitor
            }
        } else {
            info.rcWork
        };
        self.scale = dpi_x as f32 / 96.0;
        if launcher {
            // The launcher grows with the screen, as Launchpad does.
            let height = (work.bottom - work.top) as f32 / self.scale;
            self.scale *= (height / 1080.0).clamp(1.0, 1.35);
        }
        let screen_width = (work.right - work.left) as f32 / self.scale;
        self.look.width = self.look.width.min(screen_width - 16.0);
        let top = work.top + (work.bottom - work.top) * self.config.position as i32 / 100;
        // Show no more than fits between here and the bottom of the screen.
        let room = (work.bottom - top) as f32 / self.scale - 12.0;
        let height = |rows, headers| render::fixed_height(rows, headers, &self.look);
        let fitting = (room - height(0, 6)) / (height(1, 0) - height(0, 0));
        let chosen = self.config.max_rows as usize;
        self.max_rows = (fitting.max(4.0) as usize).min(chosen);
        self.max_panel = (room - height(1, 2)).clamp(150.0, MAX_PANEL);
        // Files may have changed since the window was last open.
        self.forget_lookups();
        self.run_search();
        if launcher {
            let size = |pixels: i32| pixels as f32 / self.scale;
            self.open_launch(size(work.right - work.left), size(work.bottom - work.top));
            return work;
        }

        let (width, height) = self.pixel_size();
        let left = work.left + (work.right - work.left - width) / 2;
        RECT {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }

    fn panel_height(&self) -> f32 {
        self.renderer.definition_height().min(self.max_panel)
    }

    fn layout(&self) -> Layout {
        let chips = !self.chips().is_empty();
        Layout::new(&self.rows, self.panel_height(), chips, &self.look)
    }

    /// The category chips, which ordinary searches have.
    fn chips(&self) -> Vec<(Kind, &'static str)> {
        match Query::parse(&self.field.text()) {
            Query::General(_) => search::categories(&self.config, self.strings),
            _ => Vec::new(),
        }
    }

    /// Narrows the results to `kind`, or widens them again if already there.
    fn narrow(&mut self, kind: Option<Kind>) -> Action {
        self.ensure_search_current();
        self.only = kind.filter(|&k| self.only != Some(k));
        self.compose();
        self.selected = 0;
        Action::Refresh
    }

    fn scroll(&mut self, distance: f32) -> Action {
        self.ensure_search_current();
        let limit = (self.renderer.definition_height() - self.panel_height()).max(0.0);
        self.panel_scroll = (self.panel_scroll + distance).clamp(0.0, limit);
        Action::Redraw
    }

    fn pixel_size(&self) -> (i32, i32) {
        if let Some(launch) = &self.launch {
            return (
                (launch.width * self.scale).round() as i32,
                (launch.height * self.scale).round() as i32,
            );
        }
        let height = self.layout().height;
        (
            (self.look.width * self.scale).round() as i32,
            (height * self.scale).round() as i32,
        )
    }

    fn paint(&mut self) {
        if self.launch.as_mut().is_some_and(|l| l.let_go(false)) {
            self.time_drop();
        }
        let panel_height = self.panel_height();
        let chips = self.chips();
        let view = View {
            hidden: &self.hidden,
            strings: self.strings,
            chips: &chips,
            only: self.only,
            hints: input::control_down(),
            panel_height,
            panel_scroll: self.panel_scroll,
            field: &self.field,
            rows: &self.rows,
            selected: self.selected,
            caret_visible: self.caret_visible,
            indexing: self.indexing,
            look: self.look,
            launch: self.launch.as_ref(),
        };
        self.renderer.paint(self.window, self.scale, &view);
    }

    fn time_drop(&self) {
        // SAFETY: A timer on our own window.
        unsafe {
            SetTimer(Some(self.window), DROP_TIMER, DROP_MS, None);
        }
    }

    fn activate(&mut self, reveal: bool, force_new: bool) -> Action {
        self.ensure_search_current();
        let Some(row) = self.rows.get(self.selected) else {
            return Action::None;
        };
        let entry = row.entry.clone();
        if reveal && !matches!(entry.kind, Kind::File | Kind::Folder) {
            return Action::None;
        }
        match entry.kind {
            Kind::Calculator | Kind::FullDefinition => {
                shell::set_clipboard(self.window, &entry.target);
                self.field.clear();
                return Action::Hide;
            }
            // Show the whole definition.
            Kind::Definition => {
                self.field.clear();
                self.field.insert(&entry.target);
                return self.edited();
            }
            Kind::Notice => return Action::None,
            Kind::Setting if entry.target == index::OWN_SETTINGS => {
                self.field.clear();
                return Action::OpenSettings;
            }
            _ => {}
        }
        if self.config.learn && !matches!(entry.kind, Kind::Url | Kind::Web) {
            self.record(&self.field.text(), &entry.target);
        }
        self.field.clear();
        if reveal {
            Action::Reveal(entry.target)
        } else if entry.kind == Kind::App && !force_new {
            Action::OpenApp(entry.target)
        } else {
            Action::Open(entry.target)
        }
    }

    /// Remembers that `target` was opened after typing `query`.
    fn record(&mut self, query: &str, target: &str) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        self.history.record(query, target, now);
        self.history.save();
    }

    fn move_selection(&mut self, step: isize) -> Action {
        self.ensure_search_current();
        let count = self.rows.len() as isize;
        if count > 0 {
            self.selected = (self.selected as isize + step).rem_euclid(count) as usize;
        }
        Action::Redraw
    }

    /// Called after any change to the text. Marks search dirty and lets Windows
    /// coalesce queued typing/backspace bursts before running one search + paint.
    fn edited(&mut self) -> Action {
        if let Some(launch) = &mut self.launch {
            launch.popup = None;
        }
        self.search_dirty = true;
        Action::Redraw
    }

    fn key(&mut self, key: VIRTUAL_KEY) -> Action {
        let control = input::control_down();
        self.caret_visible = true;
        // Ctrl+1 onwards picks a category, and Ctrl+0 shows everything.
        if control && let Some(number @ 0..=9) = key.0.checked_sub(u16::from(b'0')) {
            let chips = self.chips();
            return match usize::from(number).checked_sub(1) {
                None => self.narrow(None),
                Some(index) => match chips.get(index) {
                    Some(&(kind, _)) => self.narrow(Some(kind)),
                    None => Action::None,
                },
            };
        }
        if let Some(action) = self.grid_key(key) {
            return action;
        }
        match key {
            // The chips change to show their shortcuts.
            VK_CONTROL => Action::Redraw,
            VK_ESCAPE if self.only.is_some() => self.narrow(None),
            VK_ESCAPE if self.field.is_empty() => Action::Hide,
            VK_ESCAPE => {
                self.field.clear();
                self.edited()
            }
            VK_RETURN => self.activate(control, key_down(VK_SHIFT)),
            VK_UP => self.move_selection(-1),
            VK_DOWN => self.move_selection(1),
            VK_TAB => self.move_selection(if key_down(VK_SHIFT) { -1 } else { 1 }),
            VK_PRIOR => self.scroll(-self.panel_height() + SCROLL_STEP),
            VK_NEXT => self.scroll(self.panel_height() - SCROLL_STEP),
            VK_OEM_COMMA if control => Action::OpenSettings,
            _ => match input::edit_key(&mut self.field, key, self.window) {
                Edit::Changed => self.edited(),
                Edit::Moved => Action::Redraw,
                Edit::Ignored => Action::None,
            },
        }
    }

    /// Typed text arrives one UTF-16 unit at a time.
    fn character(&mut self, unit: u16) -> Action {
        let Some(text) = self.typing.unit(unit) else {
            return Action::None;
        };
        self.caret_visible = true;
        self.field.insert(&text);
        self.edited()
    }

    /// Where a mouse message happened, in device independent pixels.
    fn point(&self, lparam: LPARAM) -> (f32, f32) {
        let x = (lparam.0 as i16) as f32 / self.scale;
        let y = ((lparam.0 >> 16) as i16) as f32 / self.scale;
        (x, y)
    }

    /// The same, measured from the corner of the results.
    fn point_in_results(&self, lparam: LPARAM) -> (f32, f32) {
        let (x, y) = self.point(lparam);
        match &self.launch {
            Some(launch) => {
                let (left, top) = launch.panel_origin(self.look.width);
                (x - left, y - top)
            }
            None => (x, y),
        }
    }

    /// The input method's text, in place of what it was composing so far.
    fn ime_composition(&mut self, composition: ime::Composition) -> Action {
        self.composed = ime::apply(&mut self.field, self.composed, composition);
        self.caret_visible = true;
        self.edited()
    }

    /// The row under a mouse message, if any.
    fn row_under(&self, lparam: LPARAM) -> Option<usize> {
        let (x, y) = self.point_in_results(lparam);
        if x < 0.0 || x >= self.look.width {
            return None;
        }
        self.layout().row_at(y)
    }

    fn mouse_moved(&mut self, lparam: LPARAM) -> Action {
        self.ensure_search_current();
        let mut cursor = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut cursor);
        }
        // Windows sends moves when the window appears or resizes under a still
        // pointer; those must not override the keyboard selection.
        if (cursor.x, cursor.y) == self.last_mouse {
            return Action::None;
        }
        self.last_mouse = (cursor.x, cursor.y);
        if self.on_grid() || self.launch.as_ref().is_some_and(|l| l.popup.is_some()) {
            let (x, y) = self.point(lparam);
            return self.grid_moved(x, y);
        }
        match self.row_under(lparam) {
            Some(row) if row != self.selected => {
                self.selected = row;
                Action::Redraw
            }
            _ => Action::None,
        }
    }

    fn clicked(&mut self, lparam: LPARAM) -> Action {
        self.ensure_search_current();
        if self.on_grid() {
            let (x, y) = self.point(lparam);
            return self.grid_clicked(x, y);
        }
        let (x, y) = self.point(lparam);
        if let Some(action) = self.popup_clicked(x, y) {
            return action;
        }
        let (x, y) = self.point_in_results(lparam);
        let outside = x < 0.0 || x >= self.look.width || y < 0.0 || y >= self.layout().height;
        if self.launch.is_some() && outside {
            return Action::Hide;
        }
        if let Some(kind) = self.renderer.chip_at(&self.chips(), x, y) {
            return self.narrow(Some(kind));
        }
        match self.row_under(lparam) {
            Some(row) => {
                self.selected = row;
                // Clicking a definition being read must not close the window.
                if self.rows[row].entry.kind == Kind::FullDefinition {
                    return Action::Redraw;
                }
                self.activate(key_down(VK_CONTROL), key_down(VK_SHIFT))
            }
            None => Action::None,
        }
    }
}

fn show(window: HWND, launcher: bool) {
    // Pick up edits made to the settings file since it was last read.
    let changed = with_app(|app| modified(&app.config_path) != app.config_stamp);
    if changed == Some(true) {
        reload(window);
    }
    let Some(area) = with_app(|app| app.prepare_show(launcher)) else {
        return;
    };
    drop(with_app(|app| app.mirror.take()));
    if let Some((look, host_backdrop, auto_theme)) = with_app(|app| {
        (
            app.look,
            app.host_backdrop,
            is_auto_theme(app.config.theme, app.appearance),
        )
    }) {
        let (supported, glass) = style_window(window, look, host_backdrop, auto_theme);
        with_app(|app| {
            app.host_backdrop = supported;
            app.look.glass = glass;
        });
    }
    let animate = launcher && animations_on();
    let size = (area.right - area.left, area.bottom - area.top);
    with_app(|app| app.window_size = size);
    // SAFETY: Placing and timing our own window.
    unsafe {
        let _ = KillTimer(Some(window), REST_TIMER);
        let _ = KillTimer(Some(window), LEAVE_TIMER);
        // Moved into place unseen, so the first thing seen is a finished
        // picture of the right size.
        if IsWindowVisible(window).as_bool() {
            let _ = ShowWindow(window, SW_HIDE);
        }
        let _ = SetWindowPos(
            window,
            Some(HWND_TOPMOST),
            area.left,
            area.top,
            area.right - area.left,
            area.bottom - area.top,
            SWP_NOACTIVATE,
        );
    }
    // Made before the first picture, which depends on whether there is one.
    let mirror = launcher.then(|| Mirror::new(area)).flatten();
    let mirrored = mirror.is_some();
    with_app(|app| app.look.mirrored = mirrored);
    let slides = animations_on();
    with_app(|app| {
        app.leaving = false;
        app.renderer.reset_pages(slides);
        app.paint();
        app.renderer.settle(!animate);
    });
    // SAFETY: Showing, focusing and timing our own window.
    unsafe {
        let _ = ShowWindow(window, SW_SHOW);
        let _ = SetForegroundWindow(window);
        let _ = SetFocus(Some(window));
        // A blink time of u32::MAX means blinking is turned off. The launcher
        // keeps its caret still, as each blink would draw the whole screen.
        let blink = GetCaretBlinkTime();
        if launcher {
            let _ = KillTimer(Some(window), CARET_TIMER);
        } else if blink > 0 && blink != u32::MAX {
            SetTimer(Some(window), CARET_TIMER, blink, None);
        }
    }
    if let Some(mut mirror) = mirror {
        mirror.place(window, area);
        if animate {
            mirror.fade(surface::APPEAR_MS, true);
            // SAFETY: A timer on our own window.
            unsafe {
                SetTimer(Some(window), FADE_TIMER, FADE_EVERY_MS, None);
            }
        } else {
            mirror.set_alpha(255);
        }
        with_app(|app| app.mirror = Some(mirror));
    }
    if launcher {
        keep_below_dock(window);
    }
    redraw_now(window);
    if animate {
        with_app(|app| app.renderer.animate(true));
    }
}

/// Puts the dock back above the launcher, now and for a moment afterwards: a
/// dock that was hidden slides in only once the launcher is in front.
fn keep_below_dock(window: HWND) {
    let target = with_app(|app| {
        app.raises = RAISE_TIMES;
        (app.dock, app.mirror.as_ref().map(Mirror::hwnd))
    });
    if let Some((dock, mirror)) = target {
        launch::place_below_dock(dock, window, mirror);
        // SAFETY: A timer on our own window.
        unsafe {
            SetTimer(Some(window), RAISE_TIMER, RAISE_EVERY_MS, None);
        }
    }
}

/// Whether Windows' animation effects are on.
fn animations_on() -> bool {
    let mut on = BOOL(1);
    // SAFETY: Writes one BOOL.
    let asked = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    asked.is_err() || on.as_bool()
}

fn hide(window: HWND) {
    // A word left half composed would come back on showing.
    ime::cancel(window);
    // SAFETY: A query on our own window.
    let visible = unsafe { IsWindowVisible(window).as_bool() };
    // The launcher fades out first; asking again meanwhile changes nothing.
    let fading = with_app(|app| {
        if app.leaving {
            return true;
        }
        app.leaving = visible && app.launch.is_some() && animations_on();
        if app.leaving {
            app.renderer.animate(false);
            if let Some(mirror) = &mut app.mirror {
                mirror.fade(surface::LEAVE_MS, false);
                // SAFETY: A timer on our own window.
                unsafe {
                    SetTimer(Some(window), FADE_TIMER, FADE_EVERY_MS, None);
                }
            }
            // SAFETY: A timer on our own window.
            unsafe {
                SetTimer(Some(window), LEAVE_TIMER, surface::LEAVE_MS, None);
            }
        }
        app.leaving
    });
    if fading != Some(true) {
        vanish(window);
    }
}

fn vanish(window: HWND) {
    // Let go of outside the borrow, as closing a window sends messages.
    let mirror = with_app(|app| app.mirror.take());
    // SAFETY: A timer on our own window.
    unsafe {
        let _ = KillTimer(Some(window), FADE_TIMER);
    }
    drop(mirror);
    unsafe {
        let _ = KillTimer(Some(window), CARET_TIMER);
        let _ = KillTimer(Some(window), LEAVE_TIMER);
        let _ = KillTimer(Some(window), RAISE_TIMER);
        let _ = ShowWindow(window, SW_HIDE);
    }
    with_app(|app| app.leaving = false);
    rest_later(window);
}

/// Arranges to rest, unless the window shows. Work done while hidden, such as
/// reading the index, calls this again so that it is given back too.
fn rest_later(window: HWND) {
    // SAFETY: A query and a timer on our own window; setting it again only
    // starts the wait over.
    unsafe {
        if !IsWindowVisible(window).as_bool() {
            SetTimer(Some(window), REST_TIMER, REST_AFTER_MS, None);
        }
    }
}

/// Releases what drawing needs and hands the memory in use back to Windows,
/// which brings back what the next search touches.
fn rest(window: HWND) {
    // SAFETY: Our own timer and window.
    let visible = unsafe {
        let _ = KillTimer(Some(window), REST_TIMER);
        IsWindowVisible(window).as_bool()
    };
    let released = !visible
        && with_app(|app| {
            app.narrowing.clear();
            app.renderer.release();
            app.forget_launcher_icons();
        })
        .is_some();
    if released {
        power::trim_memory();
    }
}

/// Schedules a coalesced paint so rapid keystrokes, icon arrivals and caret
/// blinks collapse into one frame instead of stalling the input queue.
fn redraw(window: HWND) {
    unsafe {
        let _ = InvalidateRect(Some(window), None, false);
    }
}

/// Immediate first paint on `show` so the window never flashes blank.
fn redraw_now(window: HWND) {
    unsafe {
        let _ = InvalidateRect(Some(window), None, false);
        let _ = UpdateWindow(window);
    }
}

/// Reads the settings file again and puts it into effect, closing the process
/// if search was turned off.
fn reload(window: HWND) {
    let Some(path) = with_app(|app| app.config_path.clone()) else {
        return;
    };
    let stamp = modified(&path);
    // On failure, keep the settings already in effect.
    let Some(config) = load(&path) else {
        return;
    };
    if !config.search.enabled {
        // SAFETY: Destroying our own window, with the state not borrowed.
        unsafe {
            let _ = DestroyWindow(window);
        }
        return;
    }
    // The dock also writes this file, for its pinned and recent apps.
    let changed = with_app(|app| {
        app.config_stamp = stamp;
        let same = config.search == app.config
            && config.appearance == app.appearance
            && chosen_tiles(&config) == app.tiles
            && std::ptr::eq(strings::for_language(config.language), app.strings)
            && app.hotkey.is_some() == app.config.spotlight();
        if !same {
            app.apply(config);
        }
        !same
    });
    if changed == Some(true) {
        hide(window);
        if let Some((look, host_backdrop, auto_theme)) = with_app(|app| {
            (
                app.look,
                app.host_backdrop,
                is_auto_theme(app.config.theme, app.appearance),
            )
        }) {
            let (supported, glass) = style_window(window, look, host_backdrop, auto_theme);
            with_app(|app| {
                app.host_backdrop = supported;
                app.look.glass = glass;
            });
        }
    }
}

/// Gives up the shortcut while Settings records a new one, or takes it back.
fn suspend_hotkey(window: HWND, suspend: bool) {
    // SAFETY: Timers on our own window.
    unsafe {
        let _ = KillTimer(Some(window), RESUME_TIMER);
    }
    if suspend {
        with_app(|app| {
            app.hotkey_suspended = true;
            app.sync_hotkey();
        });
        // SAFETY: As above.
        unsafe {
            SetTimer(Some(window), RESUME_TIMER, RESUME_AFTER_MS, None);
        }
    } else {
        // The new shortcut may have been saved while this one was released.
        reload(window);
        with_app(|app| {
            app.hotkey_suspended = false;
            app.sync_hotkey();
        });
    }
}

/// Lets the program about to be opened come to the front. Must be called while
/// this window still has the focus.
fn hand_over_foreground() {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
}

/// Opens Muelle's settings at the search page.
fn open_settings(window: HWND) {
    hand_over_foreground();
    let settings = std::env::current_exe()
        .ok()
        .map(|exe| exe.with_file_name("muelle-settings.exe"))
        .filter(|path| path.is_file());
    if let Some(settings) = settings
        && let Err(error) = std::process::Command::new(settings)
            .args(["--section", "search"])
            .spawn()
    {
        muelle_shell::log::line(&format!("búsqueda: no se pudo abrir Ajustes: {error}"));
    }
    hide(window);
}

fn perform(window: HWND, action: Action) {
    let visible = unsafe { IsWindowVisible(window).as_bool() };
    match action {
        Action::None => {}
        Action::Show => show(window, false),
        Action::Launch => show(window, true),
        Action::Session(act) => {
            hide(window);
            // Sleeping returns only once the PC wakes.
            std::thread::spawn(move || {
                if let Err(error) = act() {
                    muelle_shell::log::line(&format!("launchpad: {error}"));
                }
            });
        }
        Action::Hide => hide(window),
        Action::Refresh if visible => {
            if let Some(Some((width, height))) = with_app(|app| {
                let target = app.pixel_size();
                (target != app.window_size).then(|| {
                    app.window_size = target;
                    target
                })
            }) {
                unsafe {
                    let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
                    let _ = SetWindowPos(window, None, 0, 0, width, height, flags);
                }
            }
            redraw(window);
        }
        Action::Redraw if visible => redraw(window),
        Action::Refresh | Action::Redraw => {}
        Action::Open(target) => {
            hand_over_foreground();
            shell::open(target);
            hide(window);
        }
        Action::OpenApp(target) => {
            hand_over_foreground();
            if !shell::focus_existing_app(&target) {
                shell::open(target);
            }
            hide(window);
        }
        Action::Reveal(path) => {
            hand_over_foreground();
            shell::reveal(path);
            hide(window);
        }
        Action::RunAsAdmin(path) => {
            hand_over_foreground();
            shell::run_as_admin(path);
            hide(window);
        }
        Action::Uninstall(removal) => {
            hand_over_foreground();
            match removal {
                Removal::Package { full_name, .. } => uninstall::remove_package(full_name),
                Removal::Program { command, .. } => {
                    let (file, arguments) = uninstall::command_parts(&command);
                    shell::run(file, arguments);
                }
                Removal::Settings => shell::open("ms-settings:appsfeatures".into()),
            }
            // The list is read again, to drop what has gone.
            with_app(|app| app.apps_changed = true);
            hide(window);
        }
        Action::OpenSettings => open_settings(window),
    }
}

/// Whether handling `message` does work worth giving back afterwards.
fn wakes(message: u32) -> bool {
    matches!(
        message,
        WM_APP_INDEX
            | WM_APP_START
            | WM_APP_ICON
            | WM_APP_CONTENTS
            | WM_APP_DICTIONARY
            | search_link::RELOAD
            | search_link::SUSPEND_HOTKEY
            | search_link::REBUILD_INDEX
            | search_link::CLEAR_HISTORY
            | search_link::STATUS
            | search_link::HOTKEY
    )
}

/// What the menu bar's button opens: the search window, or the launcher
/// when it is alone. The shortcut is claimed only for the search window.
fn opening() -> Action {
    match with_app(|app| app.config.style) {
        Some(SearchStyle::Launchpad) => Action::Launch,
        _ => Action::Show,
    }
}

/// Handles a message, returning `None` to fall back to the default handling.
fn handle(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    let action = match message {
        WM_HOTKEY | search_link::HOTKEY => {
            let open =
                unsafe { IsWindowVisible(window).as_bool() && GetForegroundWindow() == window };
            if open { Action::Hide } else { opening() }
        }
        // Requests from the dock and from Settings.
        search_link::SHOW => opening(),
        search_link::SHOW_LAUNCHPAD => {
            // SAFETY: A query on our own window.
            let visible = unsafe { IsWindowVisible(window).as_bool() };
            if visible && with_app(|app| app.launch.is_some() && !app.leaving)? {
                Action::Hide
            } else {
                Action::Launch
            }
        }
        search_link::RELOAD => {
            reload(window);
            return Some(LRESULT(1));
        }
        search_link::SUSPEND_HOTKEY => {
            suspend_hotkey(window, wparam.0 != 0);
            return Some(LRESULT(1));
        }
        search_link::REBUILD_INDEX => {
            with_app(|app| app.rebuild_index(true))?;
            return Some(LRESULT(1));
        }
        search_link::CLEAR_HISTORY => {
            with_app(|app| {
                app.history.clear();
                app.history.save();
            })?;
            return Some(LRESULT(1));
        }
        search_link::STATUS => {
            let hotkey = with_app(|app| app.hotkey)?;
            return Some(LRESULT(search_link::encode_hotkey(hotkey)));
        }
        WM_APP_INDEX => with_app(App::receive_index)?,
        WM_APP_START => with_app(App::receive_start)?,
        WM_APP_ICON => with_app(App::receive_icons)?,
        WM_APP_CONTENTS => with_app(App::receive_contents)?,
        WM_APP_DICTIONARY => with_app(App::receive_dictionary)?,
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            // The high word holds the turn, 120 per notch.
            let turn = i32::from((wparam.0 >> 16) as i16);
            // Pages lie side by side: a notch towards the user goes on, as
            // does a swipe or tilt to the right.
            let sideways = message == WM_MOUSEHWHEEL;
            let onward = if sideways { turn } else { -turn };
            with_app(|app| {
                if app.on_grid() {
                    app.page_wheel(onward)
                } else if sideways {
                    Action::None
                } else {
                    app.scroll(onward as f32 / 120.0 * SCROLL_STEP)
                }
            })?
        }
        // Clicking anywhere else dismisses the window, unless turned off.
        WM_ACTIVATE if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE => {
            // The launcher covers the screen, so it never stays behind.
            if with_app(|app| app.config.close_on_blur || app.launch.is_some())? {
                Action::Hide
            } else {
                Action::None
            }
        }
        // Being activated puts the launcher on top of the dock again.
        WM_ACTIVATE => {
            if with_app(|app| app.launch.is_some() && !app.leaving)? {
                keep_below_dock(window);
            }
            Action::None
        }
        WM_PAINT => {
            let resize = with_app(|app| {
                app.ensure_search_current();
                let target = app.pixel_size();
                (target != app.window_size).then(|| {
                    app.window_size = target;
                    target
                })
            });
            if let Some(Some((width, height))) = resize {
                unsafe {
                    let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
                    let _ = SetWindowPos(window, None, 0, 0, width, height, flags);
                }
            }
            with_app(App::paint)?;
            unsafe {
                let _ = ValidateRect(Some(window), None);
            }
            Action::None
        }
        WM_ERASEBKGND => return Some(LRESULT(1)),
        // The size is chosen for the target monitor when the window is shown.
        WM_DPICHANGED => Action::None,
        WM_TIMER if wparam.0 == CARET_TIMER => with_app(|app| {
            app.caret_visible = !app.caret_visible;
            Action::Redraw
        })?,
        WM_TIMER if wparam.0 == RAISE_TIMER => {
            let (dock, mirror, left) = with_app(|app| {
                app.raises = app.raises.saturating_sub(1);
                (app.dock, app.mirror.as_ref().map(Mirror::hwnd), app.raises)
            })?;
            launch::place_below_dock(dock, window, mirror);
            if left == 0 {
                // SAFETY: Our own timer.
                unsafe {
                    let _ = KillTimer(Some(window), RAISE_TIMER);
                }
            }
            Action::None
        }
        WM_TIMER if wparam.0 == LEAVE_TIMER => {
            vanish(window);
            Action::None
        }
        WM_TIMER if wparam.0 == FADE_TIMER => {
            if with_app(|app| app.mirror.as_mut().is_some_and(Mirror::step)) != Some(true) {
                // SAFETY: Our own timer.
                unsafe {
                    let _ = KillTimer(Some(window), FADE_TIMER);
                }
            }
            Action::None
        }
        WM_TIMER if wparam.0 == REST_TIMER => {
            rest(window);
            Action::None
        }
        WM_TIMER if wparam.0 == RESUME_TIMER => {
            suspend_hotkey(window, false);
            Action::None
        }
        WM_KEYDOWN => {
            let key = VIRTUAL_KEY(wparam.0 as u16);
            // Ignore auto-repeat while Ctrl is held so the hints don't repaint at 30 Hz.
            if key == VK_CONTROL && (lparam.0 & (1 << 30)) != 0 {
                Action::None
            } else {
                with_app(|app| app.key(key))?
            }
        }
        WM_KEYUP if wparam.0 == usize::from(VK_CONTROL.0) => Action::Redraw,
        WM_CHAR => with_app(|app| app.character(wparam.0 as u16))?,
        // Input methods (Vietnamese Telex, Japanese): the field shows what is
        // being composed, so Windows' floating composition window stays away.
        WM_IME_SETCONTEXT => {
            let shown = LPARAM(lparam.0 & !(ISC_SHOWUICOMPOSITIONWINDOW as isize));
            // SAFETY: Default handling for our own window, with that one flag off.
            return Some(unsafe { DefWindowProcW(window, message, wparam, shown) });
        }
        WM_IME_STARTCOMPOSITION => {
            let scale = with_app(|app| app.scale)?;
            ime::place_candidates(
                window,
                (render::TEXT_LEFT * scale) as i32,
                (render::BAR_HEIGHT * scale) as i32,
            );
            return Some(LRESULT(0));
        }
        // Handled here, not by default: that would also send the result again
        // as WM_CHAR.
        WM_IME_COMPOSITION => {
            let composition = ime::read(window, lparam.0 as u32);
            with_app(|app| app.ime_composition(composition))?
        }
        // Ended without a result (cancelled): what was composing goes.
        WM_IME_ENDCOMPOSITION => with_app(|app| {
            if app.composed == 0 {
                Action::None
            } else {
                app.ime_composition(ime::Composition::default())
            }
        })?,
        WM_MOUSEMOVE => with_app(|app| {
            let (x, y) = app.point(lparam);
            if app
                .press
                .is_some_and(|(px, py)| (x - px).abs().max((y - py).abs()) > HOLD_SLACK)
            {
                app.press = None;
                if app.launch.as_mut().is_some_and(|l| l.let_go(true)) {
                    app.time_drop();
                    redraw(window);
                }
            }
            app.mouse_moved(lparam)
        })?,
        WM_LBUTTONDOWN => {
            let timed = with_app(|app| {
                app.held = false;
                let menu_open = app.launch.as_ref().is_some_and(|l| l.popup.is_some());
                app.press = (app.launch.is_some() && !menu_open).then(|| app.point(lparam));
                // An app under the button starts to sink.
                let on_grid = app.on_grid();
                if let (Some(launch), Some((x, y))) = (&mut app.launch, app.press) {
                    launch.hold = launch
                        .screen()
                        .at(x, y)
                        .filter(|slot| on_grid && matches!(slot, Slot::Pinned(_) | Slot::App(_)))
                        .map(|slot| (slot, Held::Pressed));
                }
                app.press.is_some()
            })?;
            if timed {
                // SAFETY: A timer on our own window.
                unsafe {
                    SetTimer(Some(window), HOLD_TIMER, HOLD_MS, None);
                }
            }
            Action::Redraw
        }
        WM_TIMER if wparam.0 == DROP_TIMER => {
            // SAFETY: Our own timer.
            unsafe {
                let _ = KillTimer(Some(window), DROP_TIMER);
            }
            with_app(|app| match &mut app.launch {
                Some(launch) if launch.hold.is_some_and(|(_, h)| h == Held::Dropping) => {
                    launch.hold = None;
                    Action::Redraw
                }
                _ => Action::None,
            })?
        }
        WM_TIMER if wparam.0 == HOLD_TIMER => {
            // SAFETY: Our own timer.
            unsafe {
                let _ = KillTimer(Some(window), HOLD_TIMER);
            }
            // The button may have come up outside the window.
            let down = key_down(VK_LBUTTON);
            with_app(|app| match app.press.take() {
                Some((x, y)) if down => {
                    let action = app.item_menu(x, y);
                    app.held = app.launch.as_ref().is_some_and(|l| l.popup.is_some());
                    action
                }
                _ => Action::None,
            })?
        }
        WM_LBUTTONUP => {
            // SAFETY: Our own timer.
            unsafe {
                let _ = KillTimer(Some(window), HOLD_TIMER);
            }
            with_app(|app| {
                app.press = None;
                if app.launch.as_mut().is_some_and(|l| l.let_go(true)) {
                    app.time_drop();
                    redraw(window);
                }
                // Letting go after the menu appeared is not a click.
                if std::mem::take(&mut app.held) {
                    Action::None
                } else {
                    app.clicked(lparam)
                }
            })?
        }
        WM_RBUTTONUP => with_app(|app| {
            let (x, y) = app.point(lparam);
            app.item_menu(x, y)
        })?,
        // Stop Alt combinations from beeping or opening a window menu.
        WM_SYSCHAR => Action::None,
        WM_SYSCOMMAND => match (wparam.0 & 0xFFF0) as u32 {
            SC_KEYMENU => Action::None,
            // Alt+F4 closes the search window, not the whole program.
            SC_CLOSE => Action::Hide,
            _ => return None,
        },
        WM_CLOSE => {
            unsafe {
                let _ = DestroyWindow(window);
            }
            Action::None
        }
        WM_DESTROY => {
            // SAFETY: Ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
            Action::None
        }
        _ => return None,
    };
    perform(window, action);
    Some(LRESULT(0))
}

unsafe extern "system" fn window_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let handled = handle(window, message, wparam, lparam);
    if wakes(message) {
        rest_later(window);
    }
    // SAFETY: Windows calls this with the arguments of our own window.
    handled.unwrap_or_else(|| unsafe { DefWindowProcW(window, message, wparam, lparam) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_glass_only_turns_solid_for_auto_when_host_backdrop_fails() {
        assert_eq!(effective_glass(Glass::Blurred, true, true), Glass::Blurred);
        assert_eq!(effective_glass(Glass::Blurred, true, false), Glass::Blurred);
        assert_eq!(effective_glass(Glass::Blurred, false, true), Glass::Solid);
        assert_eq!(
            effective_glass(Glass::Blurred, false, false),
            Glass::Translucent
        );
        assert_eq!(
            effective_glass(Glass::Translucent, false, false),
            Glass::Translucent
        );
        assert_eq!(effective_glass(Glass::Solid, true, false), Glass::Solid);
    }

    #[test]
    fn auto_theme_detection_matches_search_and_dock_selection() {
        assert!(is_auto_theme(SearchTheme::Windows, Appearance::Dark));
        assert!(is_auto_theme(SearchTheme::Dock, Appearance::Auto));
        assert!(!is_auto_theme(SearchTheme::Dock, Appearance::Clear));
        assert!(!is_auto_theme(SearchTheme::Light, Appearance::Auto));
        assert!(!is_auto_theme(SearchTheme::Dark, Appearance::Auto));
    }
}
