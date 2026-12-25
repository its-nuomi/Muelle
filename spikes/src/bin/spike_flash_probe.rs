//! Issue #249: catches the genie's minimize flash with the running dock. A
//! magenta window of ours sits right behind one File Explorer window and one
//! Notepad that this opens; each is minimized and the screen over it is
//! sampled every couple of ms. The flash is magenta showing and then being
//! covered again before the genie's strips sweep it away for good. Closes
//! only the windows it opened.

#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]

use std::{
    collections::HashSet,
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Gdi::{
            BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap,
            CreateCompatibleDC, CreateSolidBrush, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
            GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows,
                GetClassNameW, HWND_TOP, MSG, PM_REMOVE, PeekMessageW, PostMessageW,
                RegisterClassW, SC_MINIMIZE, SW_RESTORE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
                SWP_SHOWWINDOW, SetForegroundWindow, SetWindowPos, ShowWindow, ShowWindowAsync,
                WM_CLOSE, WM_SYSCOMMAND, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
            },
        },
    },
    core::{BOOL, w},
};

const X: i32 = 300;
const Y: i32 = 160;
const W: i32 = 700;
const H: i32 = 460;

unsafe extern "system" fn backdrop_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: Default handling for our own window.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

fn windows_of(class: &str) -> HashSet<isize> {
    struct Find<'a> {
        class: &'a str,
        found: HashSet<isize>,
    }
    unsafe extern "system" fn each(hwnd: HWND, data: LPARAM) -> BOOL {
        let mut name = [0u16; 64];
        // SAFETY: `data` is the `Find` below, alive for the enumeration.
        unsafe {
            let find = &mut *(data.0 as *mut Find);
            let n = GetClassNameW(hwnd, &mut name) as usize;
            if String::from_utf16_lossy(&name[..n]) == find.class {
                find.found.insert(hwnd.0 as isize);
            }
        }
        true.into()
    }
    let mut find = Find {
        class,
        found: HashSet::new(),
    };
    // SAFETY: The callback only touches `find`.
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut find as *mut _ as isize));
    }
    find.found
}

fn pump(for_ms: u64) {
    let end = Instant::now() + Duration::from_millis(for_ms);
    while Instant::now() < end {
        let mut msg = MSG::default();
        // SAFETY: Standard message pump on this thread.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
        }
        sleep(Duration::from_millis(1));
    }
}

/// Percent of the window's area (inset, sampled sparsely) showing magenta.
fn magenta() -> u32 {
    // SAFETY: Screen DC copy into our own bitmap, released below.
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, W, H);
        let old = SelectObject(dc, bitmap.into());
        let _ = BitBlt(dc, 0, 0, W, H, Some(screen), X, Y, SRCCOPY | CAPTUREBLT);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: W,
                biHeight: -H,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u32; (W * H) as usize];
        GetDIBits(
            dc,
            bitmap,
            0,
            H as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        SelectObject(dc, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        let mut hits = 0;
        let mut total = 0;
        for y in (20..H - 20).step_by(8) {
            for x in (20..W - 20).step_by(8) {
                let p = pixels[(y * W + x) as usize];
                let (r, g, b) = (p >> 16 & 255, p >> 8 & 255, p & 255);
                total += 1;
                if r > 200 && g < 60 && b > 200 {
                    hits += 1;
                }
            }
        }
        hits * 100 / total
    }
}

fn run(name: &str, source: HWND, backdrop: HWND, by_caption: bool) {
    // SAFETY: Our backdrop; a window we opened.
    unsafe {
        let _ = SetWindowPos(
            backdrop,
            Some(HWND_TOP),
            X,
            Y,
            W,
            H,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let _ = SetWindowPos(source, Some(HWND_TOP), X, Y, W, H, SWP_SHOWWINDOW);
        let _ = SetForegroundWindow(source);
        pump(900);
        let start = Instant::now();
        if by_caption {
            let _ = PostMessageW(
                Some(source),
                WM_SYSCOMMAND,
                WPARAM(SC_MINIMIZE as usize),
                LPARAM(0),
            );
        } else {
            let _ = ShowWindowAsync(source, windows::Win32::UI::WindowsAndMessaging::SW_MINIMIZE);
        }
        let mut trace = Vec::new();
        while start.elapsed() < Duration::from_millis(250) {
            trace.push((start.elapsed().as_secs_f64() * 1000.0, magenta()));
        }
        // A flash: magenta, then covered again (back near zero) afterwards.
        let peak_early = trace
            .iter()
            .take_while(|(_, m)| *m < 95)
            .map(|(_, m)| *m)
            .collect::<Vec<_>>();
        let mut flash = None;
        let mut seen = 0u32;
        for (at, m) in &trace {
            if *m > seen {
                seen = *m;
            }
            if seen >= 20 && *m + 15 < seen && flash.is_none() {
                flash = Some((*at, seen, *m));
            }
        }
        let compact: Vec<String> = trace
            .iter()
            .step_by((trace.len() / 40).max(1))
            .map(|(at, m)| format!("{at:.0}:{m}"))
            .collect();
        println!(
            "{name}: {} samples, flash {:?}\n   {}",
            trace.len(),
            flash,
            compact.join(" ")
        );
        let _ = peak_early;
        pump(750);
        println!(
            "   after 1 s: {}% magenta, minimized {}",
            magenta(),
            windows::Win32::UI::WindowsAndMessaging::IsIconic(source).as_bool()
        );
        let _ = ShowWindowAsync(source, SW_RESTORE);
        pump(900);
    }
}

fn main() {
    // SAFETY: Our own window; windows we open and close by their handles.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let class = WNDCLASSW {
            lpfnWndProc: Some(backdrop_proc),
            hInstance: instance.into(),
            lpszClassName: w!("SpikeMagenta"),
            hbrBackground: CreateSolidBrush(COLORREF(0x00FF00FF)),
            ..Default::default()
        };
        RegisterClassW(&class);
        let Ok(backdrop) = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("SpikeMagenta"),
            w!("backdrop"),
            WS_POPUP,
            X,
            Y,
            W,
            H,
            None,
            None,
            Some(instance.into()),
            None,
        ) else {
            return;
        };
        let _ = ShowWindow(backdrop, SW_SHOWNOACTIVATE);

        let mut opened = Vec::new();
        for (name, class, program, arg) in [
            ("Explorer", "CabinetWClass", "explorer.exe", r"C:\Windows"),
            ("Notepad", "Notepad", "notepad.exe", ""),
        ] {
            let before = windows_of(class);
            let mut command = Command::new(program);
            if !arg.is_empty() {
                command.arg(arg);
            }
            let _ = command.spawn();
            let mut found = None;
            for _ in 0..100 {
                pump(50);
                if let Some(&new) = windows_of(class).difference(&before).next() {
                    found = Some(new);
                    break;
                }
            }
            let Some(raw) = found else {
                println!("{name}: no new window");
                continue;
            };
            let source = HWND(raw as *mut _);
            opened.push(source);
            pump(1500);
            for round in 0..3 {
                run(
                    &format!("{name} #{round} SC_MINIMIZE"),
                    source,
                    backdrop,
                    true,
                );
                run(
                    &format!("{name} #{round} ShowWindowAsync"),
                    source,
                    backdrop,
                    false,
                );
            }
        }
        for source in opened {
            let _ = PostMessageW(Some(source), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        let _ = DestroyWindow(backdrop);
    }
}
