//! Read-only: where Start's and Search's host windows are, in physical
//! pixels, and whether they are cloaked. Moves and opens nothing.

use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, RECT},
        Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
            WindowsAndMessaging::{FindWindowExW, GetWindowRect, GetWindowThreadProcessId},
        },
    },
    core::{PWSTR, w},
};

fn image(window: HWND) -> String {
    let mut pid = 0;
    // SAFETY: Read-only queries; the handle is closed.
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut pid));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buffer = [0u16; 512];
        let mut len = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(process);
        if ok {
            String::from_utf16_lossy(&buffer[..len as usize])
        } else {
            String::new()
        }
    }
}

fn main() {
    // SAFETY: Read-only window queries on this thread.
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut after = None;
        while let Ok(window) = FindWindowExW(None, after, w!("Windows.UI.Core.CoreWindow"), None) {
            after = Some(window);
            let path = image(window);
            let name = path.rsplit('\\').next().unwrap_or_default();
            if !(name.eq_ignore_ascii_case("SearchHost.exe")
                || name.eq_ignore_ascii_case("StartMenuExperienceHost.exe"))
            {
                continue;
            }
            let mut rect = RECT::default();
            let _ = GetWindowRect(window, &mut rect);
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(
                window,
                DWMWA_CLOAKED,
                (&raw mut cloaked).cast(),
                size_of::<u32>() as u32,
            );
            println!(
                "{name}: left={} top={} right={} bottom={} ({}x{}) cloaked={cloaked}",
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
                rect.right - rect.left,
                rect.bottom - rect.top
            );
        }
    }
}
