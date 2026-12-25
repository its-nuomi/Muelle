//! Hears of a minimize before Windows hides the window (issue #249), through
//! `muelle_hook.dll` (`crates/muelle-hook`), installed next to `muelle.exe`.
//!
//! With the genie on, a window vanishes the instant it minimizes, and the
//! minimize event only comes afterwards: until the stand-in shows, the
//! desktop flashes through. Readying everything ahead (`flight::stand_in`)
//! shortened that gap to about 1.5 ms, still long enough for a refresh on
//! 120-240 Hz displays. The hook closes it: the minimizing program asks the
//! dock first, and waits for the stand-in to reach the screen
//! (`App::on_pre_minimize`).
//!
//! It goes on the threads of the app windows the dock follows, one by one, and
//! never on the whole desktop: a desktop-wide hook has Windows load the DLL
//! into every program, games included, and an anti-cheat such as VALORANT's
//! takes it out while it loads, which crashes the game (#306). The DLL cannot
//! refuse from inside, since the crash comes before its code runs, so the
//! programs in a game launcher's library are never sent it.
//!
//! What it costs:
//!
//! - Windows loads the 12 KB DLL into the programs that own those windows, so
//!   it is installed only while the genie is on, and taken out when it goes
//!   off or the dock quits. Programs let go of it when they next handle a
//!   message, which the dock prompts; the installer moves aside a copy still
//!   in use before replacing it.
//! - A minimize waits for the dock: a few milliseconds, at most 150.
//! - 32-bit programs cannot load it. Windows may call the procedure in the
//!   dock for them, so its thread is one of its own, idle in its message
//!   loop: a busy dock never holds up their window events. On Windows 11 no
//!   notice came from one, and their minimizes fly from the minimize event.
//!
//! Elevated programs and games are not hooked, and a missing DLL (a
//! development build) leaves only the minimize event: those minimizes still
//! fly, from the stand-in readied ahead.

use std::{
    cell::RefCell,
    collections::HashMap,
    path::Path,
    sync::{OnceLock, mpsc},
    thread::{self, JoinHandle},
};

use windows::{
    Win32::{
        Foundation::{FreeLibrary, HMODULE, HWND, LPARAM, LRESULT, WPARAM},
        System::{
            LibraryLoader::{GetProcAddress, LoadLibraryW},
            Threading::GetCurrentThreadId,
        },
        UI::WindowsAndMessaging::{
            GetMessageW, GetWindowThreadProcessId, HHOOK, HOOKPROC, HWND_BROADCAST, MSG,
            PM_NOREMOVE, PeekMessageW, PostMessageW, PostThreadMessageW, RegisterWindowMessageW,
            SetWindowsHookExW, UnhookWindowsHookEx, WH_CBT, WM_APP, WM_NULL, WM_QUIT, WM_USER,
        },
    },
    core::{HSTRING, s, w},
};

const DLL: &str = "muelle_hook.dll";
/// Tells the hook's thread that a new list of windows waits in its channel.
const FOLLOW: u32 = WM_APP;

/// The folders game launchers install games into (Steam, Epic, Riot, Xbox,
/// EA, Ubisoft, GOG, Rockstar), and Riot's anti-cheat; lowercase.
const GAME_FOLDERS: [&str; 9] = [
    r"\steamapps\common\",
    r"\epic games\",
    r"\riot games\",
    r"\riot vanguard\",
    r"\xboxgames\",
    r"\ea games\",
    r"\ubisoft game launcher\games\",
    r"\gog galaxy\games\",
    r"\rockstar games\",
];

/// Whether `image` (a program's path) is inside a game launcher's library.
fn is_game(image: &str) -> bool {
    let image = image.to_ascii_lowercase();
    GAME_FOLDERS.iter().any(|folder| image.contains(folder))
}

/// The message `muelle_cbt_proc` sends the dock's window: `wParam` is the
/// window about to minimize.
pub fn message() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    // SAFETY: Registers a constant name.
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("Muelle.PreMinimize")) })
}

struct Worker {
    thread: u32,
    handle: JoinHandle<()>,
    lists: mpsc::Sender<Vec<isize>>,
    /// The windows last sent, so an unchanged list wakes nobody.
    windows: Vec<isize>,
}

thread_local! {
    /// Owned by the dock's UI thread.
    static WORKER: RefCell<Option<Worker>> = const { RefCell::new(None) };
}

/// Hooks the programs that own `windows`, but for games, and lets go of those
/// whose windows are no longer among them. Cheap to repeat.
pub fn follow(windows: impl Iterator<Item = isize>) {
    WORKER.with_borrow_mut(|worker| {
        if worker.is_none() {
            // Registered before any program can send it.
            message();
            let Some(path) = std::env::current_exe()
                .ok()
                .map(|exe| exe.with_file_name(DLL))
                .filter(|path| path.is_file())
            else {
                muelle_shell::log::line(
                    "genio: falta muelle_hook.dll; solo el evento de minimizar",
                );
                return;
            };
            *worker = start(&path);
        }
        if let Some(worker) = worker {
            worker.follow(windows.collect());
        }
    });
}

/// Takes every hook out. Cheap to repeat.
pub fn stop() {
    if let Some(worker) = WORKER.take() {
        worker.stop();
    }
}

impl Worker {
    fn follow(&mut self, windows: Vec<isize>) {
        if self.windows == windows {
            return;
        }
        self.windows.clone_from(&windows);
        if self.lists.send(windows).is_ok() {
            self.post(FOLLOW);
        }
    }

    fn stop(self) {
        self.post(WM_QUIT);
        // Unhooking and posting a broadcast do not block.
        let _ = self.handle.join();
    }

    fn post(&self, message: u32) {
        // SAFETY: Posts to a thread with a message queue (made before `start` returned).
        unsafe {
            let _ = PostThreadMessageW(self.thread, message, WPARAM(0), LPARAM(0));
        }
    }
}

fn start(path: &Path) -> Option<Worker> {
    let path = path.to_owned();
    let (sender, started) = mpsc::channel();
    let (lists, received) = mpsc::channel();
    let handle = thread::Builder::new()
        .name("muelle-minimize-hook".into())
        .spawn(move || run(&path, &sender, &received))
        .ok()?;
    match started.recv() {
        Ok(Some(thread)) => Some(Worker {
            thread,
            handle,
            lists,
            windows: Vec::new(),
        }),
        _ => {
            let _ = handle.join();
            None
        }
    }
}

/// The hooks' thread: installs them as lists of windows come, and waits in its
/// message loop (where 32-bit programs' calls arrive) until told to quit.
fn run(path: &Path, started: &mpsc::Sender<Option<u32>>, lists: &mpsc::Receiver<Vec<isize>>) {
    // SAFETY: The library and hooks are this thread's, released below; the
    // procedure has the `HOOKPROC` signature (`crates/muelle-hook`).
    unsafe {
        let mut msg = MSG::default();
        // Makes the queue `Worker::post` posts to.
        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
        let Ok(library) = LoadLibraryW(&HSTRING::from(path.as_os_str())) else {
            muelle_shell::log::line("genio: no se pudo cargar muelle_hook.dll");
            let _ = started.send(None);
            return;
        };
        let Some(procedure) = GetProcAddress(library, s!("muelle_cbt_proc")) else {
            muelle_shell::log::line("genio: muelle_hook.dll no tiene el gancho de minimizar");
            let _ = FreeLibrary(library);
            let _ = started.send(None);
            return;
        };
        let mut hooks = Hooks {
            library,
            procedure: Some(std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT,
            >(procedure)),
            windows: HashMap::new(),
            threads: HashMap::new(),
        };
        muelle_shell::log::line("genio: gancho de minimizar activo");
        let _ = started.send(Some(GetCurrentThreadId()));
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == FOLLOW
                && let Some(windows) = lists.try_iter().last()
            {
                hooks.follow(&windows);
            }
        }
        hooks.follow(&[]);
        // Prompts every program that loaded the DLL to let go of it now:
        // Windows unloads it when they next handle a message.
        let _ = PostMessageW(Some(HWND_BROADCAST), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = FreeLibrary(library);
    }
}

struct Hooks {
    library: HMODULE,
    procedure: HOOKPROC,
    /// Each window followed and its thread, or `None` if left alone.
    windows: HashMap<isize, Option<u32>>,
    /// One hook per thread, however many windows it owns.
    threads: HashMap<u32, HHOOK>,
}

impl Hooks {
    fn follow(&mut self, windows: &[isize]) {
        self.windows.retain(|window, _| windows.contains(window));
        // Before adding: a thread's id may be reused once its windows are gone.
        let followed = &self.windows;
        self.threads.retain(|thread, hook| {
            let keep = followed.values().any(|owner| *owner == Some(*thread));
            if !keep {
                // SAFETY: Our own hook, removed once; fails if its thread ended.
                let _ = unsafe { UnhookWindowsHookEx(*hook) };
            }
            keep
        });
        for &window in windows {
            if !self.windows.contains_key(&window) {
                let thread = self.hook(window);
                self.windows.insert(window, thread);
            }
        }
    }

    /// Hooks `window`'s thread, unless its program is a game, or one whose
    /// path cannot be read and so might be.
    fn hook(&mut self, window: isize) -> Option<u32> {
        let mut process = 0;
        // SAFETY: Read-only query that tolerates a stale window.
        let thread =
            unsafe { GetWindowThreadProcessId(HWND(window as *mut _), Some(&raw mut process)) };
        if thread == 0 {
            return None;
        }
        if self.threads.contains_key(&thread) {
            return Some(thread);
        }
        let image = muelle_shell::tracker::process_image(process)?;
        if is_game(&image) {
            return None;
        }
        // SAFETY: The procedure is in `library`, loaded until the hooks are out.
        // It fails for elevated programs, which are left alone.
        let hook =
            unsafe { SetWindowsHookExW(WH_CBT, self.procedure, Some(self.library.into()), thread) }
                .ok()?;
        self.threads.insert(thread, hook);
        Some(thread)
    }
}

#[cfg(test)]
mod tests;
