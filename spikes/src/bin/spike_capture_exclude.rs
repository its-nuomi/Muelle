//! Does `WDA_EXCLUDEFROMCAPTURE` keep a window shaped like the mascot's
//! (layered, click-through, no redirection bitmap, composition content) out
//! of screenshots? Puts a magenta square on screen for a moment and reads the
//! screen under it, as PrintScreen-style tools do (GDI), before and after.

#![allow(clippy::cast_possible_truncation)]

use std::{
    thread::sleep,
    time::{Duration, Instant},
};

use windows::{
    UI::{
        Color,
        Composition::{Compositor, Desktop::DesktopWindowTarget},
    },
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Gdi::{
            BitBlt, CAPTUREBLT, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
            GetDC, GetPixel, ReleaseDC, SRCCOPY, SelectObject,
        },
        System::{
            LibraryLoader::GetModuleHandleW,
            WinRT::{
                Composition::ICompositorDesktopInterop, CreateDispatcherQueueController,
                DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
            },
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
            GetWindowDisplayAffinity, MSG, PM_REMOVE, PeekMessageW, RegisterClassW,
            SW_SHOWNOACTIVATE, SetWindowDisplayAffinity, ShowWindow, WDA_EXCLUDEFROMCAPTURE,
            WDA_NONE, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
            WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
        },
    },
    core::{Interface, w},
};
use windows_numerics::Vector2;

const X: i32 = 300;
const Y: i32 = 300;
const SIZE: i32 = 120;

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: Default handling.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

fn pump(duration: Duration) {
    let end = Instant::now() + duration;
    let mut msg = MSG::default();
    while Instant::now() < end {
        // SAFETY: Standard pump.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
        }
        sleep(Duration::from_millis(5));
    }
}

/// The screen's pixel at the square's centre, copied as screenshot tools
/// copy the screen (layered windows included).
fn captured() -> u32 {
    // SAFETY: GDI objects created and released here.
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, 1, 1);
        let old = SelectObject(memory, bitmap.into());
        let _ = BitBlt(
            memory,
            0,
            0,
            1,
            1,
            Some(screen),
            X + SIZE / 2,
            Y + SIZE / 2,
            SRCCOPY | CAPTUREBLT,
        );
        let pixel = GetPixel(memory, 0, 0).0;
        SelectObject(memory, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        pixel
    }
}

fn main() -> windows::core::Result<()> {
    // SAFETY: Our own window and composition tree, destroyed below.
    unsafe {
        // As the dock: screen coordinates are physical pixels.
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        })?;
        let instance = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance.into(),
            lpszClassName: w!("MuelleSpikeCaptureExclude"),
            ..Default::default()
        });
        // The mascot's styles (`mascot::create_window`).
        // `--plain`: without the layered style, to tell the two apart.
        let layered = if std::env::args().any(|arg| arg == "--plain") {
            Default::default()
        } else {
            WS_EX_LAYERED
        };
        let hwnd = CreateWindowExW(
            layered
                | WS_EX_TRANSPARENT
                | WS_EX_NOREDIRECTIONBITMAP
                | WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE,
            w!("MuelleSpikeCaptureExclude"),
            w!(""),
            WS_POPUP,
            X,
            Y,
            SIZE,
            SIZE,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        let compositor = Compositor::new()?;
        let target: DesktopWindowTarget = compositor
            .cast::<ICompositorDesktopInterop>()?
            .CreateDesktopWindowTarget(hwnd, true)?;
        let square = compositor.CreateSpriteVisual()?;
        square.SetSize(Vector2::new(SIZE as f32, SIZE as f32))?;
        square.SetBrush(&compositor.CreateColorBrushWithColor(Color {
            A: 255,
            R: 255,
            G: 0,
            B: 255,
        })?)?;
        target.SetRoot(&square)?;
        let behind = captured();
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        pump(Duration::from_millis(400));
        let magenta = 0x00FF_00FF;
        println!(
            "affinity none:    screenshot sees the square: {} (pixel {:#08x}, behind {behind:#08x})",
            captured() == magenta,
            captured()
        );
        let set = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        let mut affinity = 0;
        let _ = GetWindowDisplayAffinity(hwnd, &mut affinity);
        println!("exclude set: {} (affinity now {affinity:#x})", set.is_ok());
        pump(Duration::from_millis(400));
        let now = captured();
        println!(
            "exclude:          screenshot sees the square: {} (sees what is behind: {})",
            now == magenta,
            now == behind
        );
        let _ = SetWindowDisplayAffinity(hwnd, WDA_NONE);
        pump(Duration::from_millis(400));
        println!(
            "back to none:     screenshot sees the square: {}",
            captured() == magenta
        );
        drop(target);
        let _ = DestroyWindow(hwnd);
    }
    Ok(())
}
