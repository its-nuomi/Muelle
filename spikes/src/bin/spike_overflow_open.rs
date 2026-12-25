//! Opens the hidden-icons flyout as the menu bar's arrow does
//! (`launcher::toggle_hidden_icons`) a few times, and reports whether and
//! when it showed, then closes it again the same way. It only opens and
//! closes Windows' own flyout; no other window is touched.
//!
//! cargo run -p spikes --bin spike_overflow_open [rounds]

use std::time::{Duration, Instant};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM},
        UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, IsWindowVisible},
    },
    core::BOOL,
};

unsafe extern "system" fn find(window: HWND, data: LPARAM) -> BOOL {
    let mut name = [0u16; 128];
    let len = unsafe { GetClassNameW(window, &mut name) } as usize;
    let class = String::from_utf16_lossy(&name[..len]);
    if (class == "TopLevelWindowForOverflowXamlIsland" || class == "NotifyIconOverflowWindow")
        && unsafe { IsWindowVisible(window) }.as_bool()
    {
        unsafe { *(data.0 as *mut bool) = true };
        return BOOL(0);
    }
    BOOL(1)
}

fn open() -> bool {
    let mut found = false;
    let _ = unsafe { EnumWindows(Some(find), LPARAM((&raw mut found) as isize)) };
    found
}

fn wait_for(state: bool, limit: Duration) -> Option<Duration> {
    let start = Instant::now();
    while start.elapsed() < limit {
        if open() == state {
            return Some(start.elapsed());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    None
}

fn main() {
    let rounds: usize = std::env::args()
        .nth(1)
        .and_then(|n| n.parse().ok())
        .unwrap_or(3);
    let anchor = (1500, 34);
    for round in 0..rounds {
        let start = Instant::now();
        muelle_shell::launcher::toggle_hidden_icons(anchor);
        match wait_for(true, Duration::from_millis(1500)) {
            Some(at) => println!("round {round}: opened after {} ms", at.as_millis()),
            None => println!("round {round}: NOT opened within 1500 ms"),
        }
        std::thread::sleep(Duration::from_millis(1400).saturating_sub(start.elapsed()));
        if open() {
            muelle_shell::launcher::toggle_hidden_icons(anchor);
            match wait_for(false, Duration::from_millis(1500)) {
                Some(at) => println!("round {round}: closed after {} ms", at.as_millis()),
                None => println!("round {round}: still open"),
            }
        }
        std::thread::sleep(Duration::from_millis(800));
    }
}
