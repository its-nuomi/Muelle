//! Issue #249: what a live DWM thumbnail of a window shows while, and right
//! after, the window minimizes. The genie covers a minimizing window with
//! such a thumbnail until its strips take over; if the thumbnail goes blank
//! once the window is hidden, that blank is the flash. Opens one File
//! Explorer window and one Notepad of its own, shows each one's thumbnail
//! in a window of ours, minimizes the source, and samples the thumbnail's
//! pixels every few ms. Closes only the windows it opened.

#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]

use std::{
    collections::HashSet,
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT, WPARAM},
        Graphics::{
            Dwm::{
                DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION,
                DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE, DwmRegisterThumbnail,
                DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
            },
            Gdi::{
                BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap,
                CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits,
                ReleaseDC, SRCCOPY, SelectObject,
            },
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows,
                GetClassNameW, HWND_TOPMOST, MSG, PM_REMOVE, PeekMessageW, PostMessageW,
                RegisterClassW, SC_MINIMIZE, SW_RESTORE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
                SetForegroundWindow, SetWindowPos, ShowWindow, ShowWindowAsync, WM_CLOSE,
                WM_SYSCOMMAND, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
                WS_POPUP,
            },
        },
    },
    core::{BOOL, w},
};

const X: i32 = 40;
const Y: i32 = 40;
const W: i32 = 480;
const H: i32 = 320;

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

/// Mean brightness and how many distinct-ish pixels the thumbnail area has:
/// a blank (transparent, showing our black window) area has neither.
fn sample() -> (f32, usize) {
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
        let mut sum = 0f32;
        let mut bright = 0usize;
        for &p in &pixels {
            let v = ((p >> 16 & 255) + (p >> 8 & 255) + (p & 255)) as f32 / 3.0;
            sum += v;
            if v > 24.0 {
                bright += 1;
            }
        }
        (sum / pixels.len() as f32, bright * 100 / pixels.len())
    }
}

fn run(name: &str, source: HWND, host: HWND, by_caption: bool) {
    // SAFETY: Our own thumbnail on our own window, of a window we opened.
    unsafe {
        let Ok(thumb) = DwmRegisterThumbnail(host, source) else {
            println!("{name}: no thumbnail");
            return;
        };
        let properties = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION
                | DWM_TNP_VISIBLE
                | DWM_TNP_OPACITY
                | DWM_TNP_SOURCECLIENTAREAONLY,
            rcDestination: RECT {
                left: 0,
                top: 0,
                right: W,
                bottom: H,
            },
            opacity: 255,
            fVisible: true.into(),
            fSourceClientAreaOnly: false.into(),
            ..Default::default()
        };
        let _ = DwmUpdateThumbnailProperties(thumb, &properties);
        pump(300);
        let (before, lit) = sample();
        println!("{name}: before minimize brightness {before:.0}, lit {lit}%");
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
        let mut last = String::new();
        while start.elapsed() < Duration::from_millis(600) {
            let (value, lit) = sample();
            let now = format!("brightness {value:.0}, lit {lit}%");
            // Print changes only, rounded so noise does not flood.
            let key = format!("{:.0}/{}", value / 8.0, lit / 10);
            if key != last {
                println!("  {:+6.1} ms {now}", start.elapsed().as_secs_f64() * 1000.0);
                last = key;
            }
            pump(2);
        }
        let _ = DwmUnregisterThumbnail(thumb);
        let _ = ShowWindowAsync(source, SW_RESTORE);
        let _ = SetForegroundWindow(source);
        pump(800);
    }
}

unsafe extern "system" fn host_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    // SAFETY: Default handling for our own window.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

fn main() {
    // SAFETY: Our own window; windows we open and close by their handles.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(None).unwrap_or_default();
        let class = WNDCLASSW {
            lpfnWndProc: Some(host_proc),
            hInstance: instance.into(),
            lpszClassName: w!("SpikeThumbHost"),
            hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(
                windows::Win32::Graphics::Gdi::GetStockObject(
                    windows::Win32::Graphics::Gdi::BLACK_BRUSH,
                )
                .0,
            ),
            ..Default::default()
        };
        RegisterClassW(&class);
        let Ok(host) = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("SpikeThumbHost"),
            w!("thumb"),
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
        let _ = ShowWindow(host, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(host, Some(HWND_TOPMOST), X, Y, W, H, SWP_NOACTIVATE);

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
            let _ = SetForegroundWindow(source);
            pump(1500);
            for round in 0..2 {
                run(&format!("{name} #{round} SC_MINIMIZE"), source, host, true);
                run(
                    &format!("{name} #{round} ShowWindowAsync"),
                    source,
                    host,
                    false,
                );
            }
        }
        for source in opened {
            let _ = PostMessageW(Some(source), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        let _ = DestroyWindow(host);
    }
}
