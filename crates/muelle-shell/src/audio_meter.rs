//! Optional output-level dynamics. No PCM capture, microphone, files or network.
//! COM queries stay on one worker; an inactive worker blocks without a timer.
use std::{
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    Media::Audio::{
        Endpoints::IAudioMeterInformation, IMMDeviceEnumerator, MMDeviceEnumerator, eConsole,
        eRender,
    },
    System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    },
    UI::WindowsAndMessaging::PostMessageW,
};

const PERIOD: Duration = Duration::from_millis(33);
const SILENCE_FLOOR: f32 = 0.002;
const MAX_LEVEL: f32 = 32.0;

#[derive(Clone, Copy, Default)]
struct Control {
    active: bool,
    stop: bool,
    revision: u64,
}
#[derive(Default)]
struct Shared {
    control: Mutex<Control>,
    wake: Condvar,
    levels: AtomicU32,
    pending: AtomicBool,
}
impl Shared {
    fn change(&self, update: impl FnOnce(&mut Control)) {
        if let Ok(mut control) = self.control.lock() {
            update(&mut control);
            control.revision = control.revision.wrapping_add(1);
            self.levels.store(0, Ordering::Release);
            self.wake.notify_one();
        }
    }
}

pub struct Watch {
    shared: Arc<Shared>,
}
impl Watch {
    /// Created only while the visualizer is enabled. Inactive: no endpoint or wakeups.
    pub fn new(window: isize, message: u32) -> Option<Self> {
        let shared = Arc::new(Shared::default());
        let worker = shared.clone();
        thread::Builder::new()
            .name("music-levels".into())
            .spawn(move || {
                // The interface and its native apartment never leave this worker.
                if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
                    return;
                }
                run(
                    &worker,
                    native_source,
                    || unsafe {
                        if PostMessageW(Some(HWND(window as *mut _)), message, WPARAM(0), LPARAM(0))
                            .is_err()
                        {
                            worker.pending.store(false, Ordering::Release);
                        }
                    },
                    PERIOD,
                );
                unsafe {
                    CoUninitialize();
                }
            })
            .ok()?;
        Some(Self { shared })
    }

    pub fn set_active(&self, active: bool) -> bool {
        let Ok(mut control) = self.shared.control.lock() else {
            return false;
        };
        if control.active == active {
            return false;
        }
        control.active = active;
        control.revision = control.revision.wrapping_add(1);
        self.shared.levels.store(0, Ordering::Release);
        self.shared.wake.notify_one();
        true
    }

    /// Called on the existing default-output-device notification, not per frame.
    pub fn rebind(&self) {
        self.shared.change(|_| {});
    }

    pub fn levels(&self) -> [u8; 4] {
        self.shared.pending.store(false, Ordering::Release);
        self.shared.levels.load(Ordering::Acquire).to_le_bytes()
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        self.shared.change(|control| {
            control.active = false;
            control.stop = true;
        });
    }
}

fn native_source() -> Option<impl FnMut() -> Option<f32>> {
    // Render endpoint only. Windows supplies a scalar peak, not audio samples.
    let meter = unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        devices
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .ok()?
            .Activate::<IAudioMeterInformation>(CLSCTX_ALL, None)
            .ok()?
    };
    Some(move || unsafe { meter.GetPeakValue().ok() })
}

/// Converts a scalar render-endpoint peak stream into 4 fluid, independently
/// moving equalizer bar levels (`0..=32`) using adaptive gain control, a convex
/// loudness curve, and per-bar asymmetric attack/decay smoothing.
///
/// Silence always settles to `[0; 4]` — no motion is fabricated without audio.
#[derive(Clone, Debug)]
struct Dynamics {
    bars: [f32; 4],
    env_ceil: f32,
    env_floor: f32,
    prev_peak: f32,
    phase: f32,
}

impl Default for Dynamics {
    fn default() -> Self {
        Self {
            bars: [0.0; 4],
            env_ceil: 0.25,
            env_floor: 0.0,
            prev_peak: 0.0,
            phase: 0.0,
        }
    }
}

impl Dynamics {
    // Center-weighted profile and distinct attack/decay speeds give the 4 bars
    // an organic, iOS Now Playing-like silhouette instead of 4 identical bricks.
    const BAR_WEIGHT: [f32; 4] = [0.76, 1.00, 0.92, 0.72];
    const TRANSIENT_WEIGHT: [f32; 4] = [0.45, 0.65, 0.55, 0.50];
    const ATTACK: [f32; 4] = [0.52, 0.62, 0.48, 0.58];
    const DECAY: [f32; 4] = [0.22, 0.17, 0.25, 0.20];
    const FREQ: [f32; 4] = [1.00, 1.47, 1.93, 2.31];
    const PHASE_OFFSET: [f32; 4] = [0.0, 1.35, 2.75, 4.15];

    fn reset(&mut self) {
        *self = Self::default();
    }

    fn step(&mut self, raw_peak: f32) -> [u8; 4] {
        let peak = if raw_peak.is_finite() && raw_peak >= SILENCE_FLOOR {
            raw_peak.clamp(0.0, 1.0)
        } else {
            0.0
        };

        if peak == 0.0 {
            self.prev_peak = 0.0;
            self.env_floor *= 0.85;
            self.env_ceil = (self.env_ceil * 0.985).max(0.25);
            for (bar, decay) in self.bars.iter_mut().zip(Self::DECAY) {
                *bar *= 1.0 - decay;
                if *bar < 0.015 {
                    *bar = 0.0;
                }
            }
            return self.quantize();
        }

        // Track running ceiling (fast attack, slow decay) and floor (fast drop,
        // slow rise) so loudness-normalized tracks retain dynamic range instead
        // of pinning every bar at the top.
        if peak > self.env_ceil {
            self.env_ceil += (peak - self.env_ceil) * 0.28;
        } else {
            self.env_ceil = (self.env_ceil * 0.988).max(peak.max(0.18));
        }

        let floor_cap = self.env_ceil * 0.72;
        if peak < self.env_floor {
            self.env_floor += (peak - self.env_floor) * 0.22;
        } else {
            self.env_floor = (self.env_floor + (peak - self.env_floor) * 0.018).min(floor_cap);
        }

        // Convex power curve (unlike sqrt) keeps moderate audio in the mid-range
        // and reserves full height for genuine peaks and beats.
        let abs_energy = peak.powf(1.45);
        let span = (self.env_ceil - self.env_floor).max(0.10);
        let rel_energy = ((peak - self.env_floor) / span).clamp(0.0, 1.0).powf(1.35);
        let transient = ((peak - self.prev_peak).max(0.0) * 2.2).clamp(0.0, 1.0);
        self.prev_peak = peak;

        // Soft gate keeps very quiet passages genuinely low.
        let loudness_gate = (peak / 0.12).clamp(0.0, 1.0);
        let base_energy = ((0.48 * abs_energy + 0.52 * rel_energy) * loudness_gate).clamp(0.0, 1.0);

        // Advance modulation phase only while audible signal is present.
        self.phase = (self.phase + 0.22 + 0.14 * base_energy) % (core::f32::consts::TAU * 16.0);

        for i in 0..4 {
            let wave = 0.5 + 0.5 * (self.phase * Self::FREQ[i] + Self::PHASE_OFFSET[i]).sin();
            let target = (base_energy * Self::BAR_WEIGHT[i] * (0.48 + 0.52 * wave)
                + transient * Self::TRANSIENT_WEIGHT[i] * loudness_gate)
                .clamp(0.0, 1.0);
            let alpha = if target > self.bars[i] {
                Self::ATTACK[i]
            } else {
                Self::DECAY[i]
            };
            self.bars[i] += (target - self.bars[i]) * alpha;
        }

        self.quantize()
    }

    fn quantize(&self) -> [u8; 4] {
        self.bars
            .map(|value| (value.clamp(0.0, 1.0) * MAX_LEVEL).round() as u8)
    }
}

fn run<R: FnMut() -> Option<f32>>(
    shared: &Shared,
    mut open: impl FnMut() -> Option<R>,
    notify: impl Fn(),
    period: Duration,
) {
    let mut source = None;
    let mut revision = u64::MAX;
    let mut dynamics = Dynamics::default();
    let mut retry = Duration::from_secs(1);
    let mut next = Instant::now();
    loop {
        let Ok(control) = shared.control.lock() else {
            return;
        };
        if control.stop {
            return;
        }
        if revision != control.revision {
            source = None;
            dynamics.reset();
            revision = control.revision;
            retry = Duration::from_secs(1);
            next = Instant::now();
        }
        if !control.active {
            source = None;
            // No timed wakeups or held endpoint while paused/hidden/muted.
            match shared.wake.wait(control) {
                Ok(_) => continue,
                Err(_) => return,
            }
        }
        if let Some(wait) = next.checked_duration_since(Instant::now()) {
            match shared.wake.wait_timeout(control, wait) {
                Ok(_) => continue,
                Err(_) => return,
            }
        }
        drop(control);
        if source.is_none() {
            source = open();
        }
        let peak = source.as_mut().and_then(|read| read());
        let failed = peak.is_none();
        let levels = if failed {
            source = None;
            dynamics.reset();
            next = Instant::now() + retry;
            retry = (retry * 2).min(Duration::from_secs(30));
            [0; 4]
        } else {
            retry = Duration::from_secs(1);
            // Never catch up missed frames or flood the UI after a slow query.
            next = Instant::now() + period;
            dynamics.step(peak.unwrap_or(0.0))
        };
        let Ok(control) = shared.control.lock() else {
            return;
        };
        if control.stop {
            return;
        }
        if !control.active || control.revision != revision {
            continue;
        }
        let packed = u32::from_le_bytes(levels);
        if shared.levels.swap(packed, Ordering::AcqRel) != packed
            && !shared.pending.swap(true, Ordering::AcqRel)
        {
            notify();
        }
    }
}

#[cfg(test)]
mod tests;
