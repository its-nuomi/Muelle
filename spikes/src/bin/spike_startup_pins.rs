//! Times the dock's startup step "aplicaciones y anclajes" piece by piece:
//! the existence check of every pinned and recent app, and the read of the
//! Windows taskbar's pins. Read-only: nothing is pinned, unpinned or saved.
//!
//! cargo run -p spikes --release --bin spike_startup_pins

use std::time::Instant;

use muelle_shell::pins;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn main() -> anyhow::Result<()> {
    // SAFETY: Balanced by process exit.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let config = muelle_config::load(&muelle_config::default_path())?.unwrap_or_default();
    let all = config.pinned.iter().chain(config.recent.iter());
    let start = Instant::now();
    for id in all {
        let t = Instant::now();
        let exists = pins::app_exists(id);
        println!("app_exists {:7.1} ms {exists:5}  {id}", ms(t));
    }
    println!("all app_exists: {:.1} ms", ms(start));
    let t = Instant::now();
    let current = pins::taskbar_pins_if_readable();
    println!(
        "taskbar_pins_if_readable: {:.1} ms ({} pins)",
        ms(t),
        current.map_or(0, |pins| pins.len())
    );
    Ok(())
}
