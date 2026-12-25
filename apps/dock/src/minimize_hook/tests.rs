#![allow(clippy::unwrap_used)]

use super::*;
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::CloseHandle,
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW,
            TH32CS_SNAPMODULE,
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DispatchMessageW, PM_REMOVE, RegisterClassW,
            SW_SHOWMINNOACTIVE, ShowWindowAsync, WNDCLASSW, WS_POPUP, WS_VISIBLE,
        },
    },
    core::PCWSTR,
};

#[test]
fn games_from_launcher_libraries_are_left_out() {
    for game in [
        r"C:\Riot Games\VALORANT\live\ShooterGame\Binaries\Win64\VALORANT-Win64-Shipping.exe",
        r"C:\Program Files\Riot Vanguard\vgtray.exe",
        r"D:\SteamLibrary\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe",
        r"C:\Program Files\Epic Games\Fortnite\FortniteGame\Binaries\Win64\FortniteClient-Win64-Shipping.exe",
        r"C:\XboxGames\Forza Horizon 5\Content\ForzaHorizon5.exe",
        r"C:\Program Files\EA Games\Apex\r5apex.exe",
    ] {
        assert!(is_game(game), "{game}");
    }
    for app in [
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Windows\explorer.exe",
        r"C:\Program Files (x86)\Steam\steam.exe",
        r"C:\Users\me\AppData\Local\Programs\Microsoft VS Code\Code.exe",
    ] {
        assert!(!is_game(app), "{app}");
    }
}

const CHILD: &str = "MUELLE_HOOK_CHILD";
static NOTICES: Mutex<Vec<isize>> = Mutex::new(Vec::new());

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == message() {
        NOTICES.lock().unwrap().push(w.0 as isize);
        return LRESULT(0);
    }
    // SAFETY: Default handling.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

fn window(class: PCWSTR) -> isize {
    // SAFETY: A plain window of this test's own.
    unsafe {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            lpszClassName: class,
            ..Default::default()
        });
        CreateWindowExW(
            Default::default(),
            class,
            w!("Muelle hook test"),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            200,
            100,
            None,
            None,
            None,
            None,
        )
        .unwrap()
        .0 as isize
    }
}

fn pump(time: Duration) {
    let end = Instant::now() + time;
    while Instant::now() < end {
        let mut msg = MSG::default();
        // SAFETY: Standard message pump on this thread.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
        }
        thread::sleep(Duration::from_millis(2));
    }
}

fn has_module(process: u32, path: &Path) -> bool {
    let path = path.to_string_lossy().to_lowercase();
    // SAFETY: The snapshot is closed; the entry has its size set.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, process).unwrap();
        let mut entry = MODULEENTRY32W {
            dwSize: size_of::<MODULEENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Module32FirstW(snapshot, &mut entry).is_ok();
        let mut found = false;
        while more && !found {
            let end = entry.szExePath.iter().position(|&unit| unit == 0).unwrap();
            found = String::from_utf16_lossy(&entry.szExePath[..end]).to_lowercase() == path;
            more = Module32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
        found
    }
}

/// Runs this same test as a program with one window.
fn spawn(program: &Path) -> (Child, isize) {
    let mut child = Command::new(program)
        .args(["--exact", "--ignored", "--nocapture"])
        .arg("minimize_hook::tests::native_hook_reaches_apps_and_never_games")
        .env(CHILD, "1")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let hwnd = BufReader::new(child.stdout.take().unwrap())
        .lines()
        .map_while(Result::ok)
        .find_map(|line| line.split_once("hwnd=")?.1.trim().parse().ok())
        .unwrap();
    (child, hwnd)
}

/// Needs `cargo build -p muelle-hook` first, and a desktop without a running
/// dock, whose window the hook would find instead.
#[test]
#[ignore = "opens windows and hooks them"]
fn native_hook_reaches_apps_and_never_games() {
    if std::env::var_os(CHILD).is_some() {
        println!("hwnd={}", window(w!("MuelleHookTestChild")));
        pump(Duration::from_secs(20));
        return;
    }
    let exe = std::env::current_exe().unwrap();
    let dll = exe.ancestors().nth(2).unwrap().join(DLL);
    assert!(dll.is_file(), "build muelle-hook first");
    window(w!("MuelleWindow"));

    let root = std::env::temp_dir().join(format!("muelle-hook-{}", std::process::id()));
    let game_exe = root.join("Riot Games").join("game.exe");
    std::fs::create_dir_all(game_exe.parent().unwrap()).unwrap();
    std::fs::copy(&exe, &game_exe).unwrap();

    let (mut app, app_window) = spawn(&exe);
    let (mut game, game_window) = spawn(&game_exe);

    let mut worker = start(&dll).unwrap();
    worker.follow(vec![app_window, game_window]);
    pump(Duration::from_millis(500));
    for hwnd in [app_window, game_window] {
        // SAFETY: Windows of programs this test started.
        let _ = unsafe { ShowWindowAsync(HWND(hwnd as *mut _), SW_SHOWMINNOACTIVE) };
    }
    pump(Duration::from_secs(1));
    let notices = NOTICES.lock().unwrap().clone();
    let (in_app, in_game) = (has_module(app.id(), &dll), has_module(game.id(), &dll));
    worker.stop();
    pump(Duration::from_millis(500));
    let left = has_module(app.id(), &dll);

    for child in [&mut app, &mut game] {
        let _ = child.kill();
        let _ = child.wait();
    }
    let _ = std::fs::remove_dir_all(&root);
    assert!(in_app && !in_game, "app {in_app}, game {in_game}");
    assert!(notices.contains(&app_window), "app: {notices:?}");
    assert!(!notices.contains(&game_window), "game: {notices:?}");
    assert!(!left, "the DLL stayed after the hooks were removed");
}
