//! Times what the dock's icon workers do per pinned app at startup, step by
//! step, with the user's own pins. The dock's cache is read as the dock reads
//! it (a stale entry is rewritten, as the dock would); the cold pass writes
//! to a throwaway folder in temp, deleted afterwards.
//!
//! cargo run -p spikes --release --bin spike_icon_startup

use std::time::Instant;

use muelle_shell::{icon_cache::IconCache, pins};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn main() -> anyhow::Result<()> {
    // SAFETY: Balanced by process exit.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let config = muelle_config::load(&muelle_config::default_path())?.unwrap_or_default();
    let ids = config.pinned;
    println!("{} pins", ids.len());

    let real = IconCache::default();
    let scratch = std::env::temp_dir().join("muelle-spike-icons");
    let _ = std::fs::remove_dir_all(&scratch);
    let cold = IconCache::new(scratch.clone());

    // What the dock now shows first, before anything is checked.
    let start = Instant::now();
    let saved = ids
        .iter()
        .filter(|id| real.stored(id, "", 256).is_some())
        .count();
    println!(
        "saved icons of all pins (no index): {:.1} ms, {saved}/{} found",
        ms(start),
        ids.len()
    );

    let start = Instant::now();
    let first = ids.first().map(|id| pins::program_custom_icon(id));
    println!(
        "first program_custom_icon (index build): {:.1} ms ({first:?})",
        ms(start)
    );

    let mut total_kept = 0.0;
    let mut total_custom = 0.0;
    let mut total_warm = 0.0;
    for id in &ids {
        let t = Instant::now();
        let _ = pins::kept_shortcut_for(id);
        let kept = ms(t);
        let t = Instant::now();
        let _ = pins::program_custom_icon(id);
        let custom = ms(t);
        let t = Instant::now();
        let warm = real.get(id, 256).is_ok();
        let warm_ms = ms(t);
        total_kept += kept;
        total_custom += custom;
        total_warm += warm_ms;
        println!("kept {kept:6.1}  custom {custom:6.1}  cached-get {warm_ms:7.1} ({warm})  {id}");
    }
    println!(
        "totals: kept {total_kept:.1} ms, custom {total_custom:.1} ms, cached get {total_warm:.1} ms"
    );

    let t = Instant::now();
    for id in &ids {
        let _ = cold.get(id, 256);
    }
    println!("cold shell load of all pins: {:.1} ms", ms(t));
    let _ = std::fs::remove_dir_all(&scratch);
    Ok(())
}
