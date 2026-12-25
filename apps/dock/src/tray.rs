//! Windows' promoted notification icons. UIA owns visibility and ordering.
//! The optional shadow window supplies live images and native click callbacks.
#[cfg(test)]
#[path = "tray/fixture.rs"]
mod fixture;
#[path = "tray/native.rs"]
mod native;
#[path = "tray/order.rs"]
pub mod order;
#[path = "tray/protocol.rs"]
mod protocol;
#[path = "tray/proxy.rs"]
mod proxy;
#[path = "tray/proxy_order.rs"]
mod proxy_order;
#[path = "tray/registry.rs"]
mod registry;

use muelle_shell::{icons::IconImage, taskbar};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicIsize, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    },
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
    System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
    UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, PostMessageW},
};

pub fn registry_path() -> windows::core::PCWSTR {
    registry::PATH
}

#[derive(Clone)]
pub struct Icon {
    pub id: u64,
    pub name: String,
    pub image: Arc<IconImage>,
}
#[derive(Clone, Default)]
pub struct Snapshot(Arc<Vec<Icon>>);
impl Snapshot {
    pub fn icons(&self) -> &[Icon] {
        &self.0
    }
}
impl PartialEq for Snapshot {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
            || (self.0.len() == other.0.len()
                && self.0.iter().zip(other.0.iter()).all(|(a, b)| {
                    a.id == b.id && a.name == b.name && Arc::ptr_eq(&a.image, &b.image)
                }))
    }
}

enum Command {
    Wake,
    Invoke(u64, bool),
}

#[derive(Clone)]
struct Signal {
    sender: SyncSender<Command>,
    refresh_pending: Arc<AtomicBool>,
    live_pending: Arc<AtomicBool>,
}
impl Signal {
    fn wake(&self, pending: &AtomicBool) {
        if !pending.swap(true, Ordering::AcqRel) {
            // A full queue already guarantees a wake-up. The flag is checked
            // independently of the command, so the latest update is retained.
            let _ = self.sender.try_send(Command::Wake);
        }
    }
    fn refresh(&self) {
        self.wake(&self.refresh_pending);
    }
    fn live(&self) {
        self.wake(&self.live_pending);
    }
}

#[derive(Clone)]
pub struct Interaction {
    signal: Signal,
    live: Arc<proxy::Live>,
}
impl Interaction {
    pub fn geometry(&self, hwnd: isize, slots: Vec<(u64, RECT)>) {
        self.live.geometry(hwnd, slots);
    }

    pub fn invoke(&self, id: u64, context: bool, window: HWND, point: POINT) {
        with_uia_fallback(self.live.invoke(id, context, window, point), || {
            // Grant foreground permission synchronously while the click event is
            // still the system's last input, before dispatching to the UIA worker
            // thread (#206, #239).
            // SAFETY: Process-wide foreground handoff with no pointer arguments.
            unsafe {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
            }
            let _ = self.signal.sender.try_send(Command::Invoke(id, context));
        });
    }

    pub fn activate_app(&self, app_id: &str, window: HWND) -> bool {
        self.live.activate_app(app_id, window)
    }
}

fn with_uia_fallback(delivered: bool, fallback: impl FnOnce()) {
    if !delivered {
        fallback();
    }
}

pub struct Watch {
    interaction: Interaction,
    snapshot: Arc<Mutex<Snapshot>>,
    target: Arc<AtomicIsize>,
    stopped: Arc<AtomicBool>,
    host: Option<proxy::Host>,
}
impl Watch {
    pub fn new(hwnd: isize, message: u32) -> Option<Self> {
        let (sender, receiver) = mpsc::sync_channel(16);
        let snapshot = Arc::new(Mutex::new(Snapshot::default()));
        let target = Arc::new(AtomicIsize::new(hwnd));
        let stopped = Arc::new(AtomicBool::new(false));
        let interaction = Interaction {
            signal: Signal {
                sender,
                refresh_pending: Arc::new(AtomicBool::new(false)),
                live_pending: Arc::new(AtomicBool::new(false)),
            },
            live: Arc::new(proxy::Live::default()),
        };
        let (input, output, window, stop) = (
            interaction.clone(),
            snapshot.clone(),
            target.clone(),
            stopped.clone(),
        );
        std::thread::Builder::new()
            .name("tray-icons".into())
            .spawn(move || {
                Worker {
                    interaction: input,
                    output,
                    window,
                    stop,
                    bindings: Vec::new(),
                    message,
                }
                .run(receiver);
            })
            .ok()?;
        let watch = Self {
            interaction,
            snapshot,
            target,
            stopped,
            host: None,
        };
        watch.refresh();
        Some(watch)
    }

    pub fn interaction(&self) -> Interaction {
        self.interaction.clone()
    }

    pub fn set_live(&mut self, enabled: bool) {
        if let Some(host) = &self.host {
            if host.enable(enabled) && !enabled {
                self.interaction.live.active(false);
                self.interaction.signal.live();
            }
        } else if enabled {
            let target = self.target.load(Ordering::Acquire);
            self.host = proxy::Host::start(
                self.interaction.live.clone(),
                target,
                self.interaction.signal.clone(),
            )
            .inspect_err(|error| {
                muelle_shell::log::line(&format!("inicio del proxy de bandeja: {error:#}"))
            })
            .ok();
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        self.snapshot.lock().map(|s| s.clone()).unwrap_or_default()
    }
    pub fn refresh(&self) {
        self.interaction.signal.refresh();
    }
    #[cfg(test)]
    fn invoke(&self, id: u64, context: bool) {
        self.interaction
            .invoke(id, context, HWND::default(), POINT::default());
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        self.target.store(0, Ordering::Release);
        self.stopped.store(true, Ordering::Release);
        let _ = self.interaction.signal.sender.try_send(Command::Wake);
        // The bounded relay must be gone before the watchdog restores Explorer.
        self.host = None;
        // The independent UIA worker tears down COM without joining the UI.
    }
}

struct Binding {
    id: u64,
    key: proxy::Key,
    button: native::Button,
    png: Vec<u8>,
    fallback: Option<Arc<IconImage>>,
}

struct Worker {
    interaction: Interaction,
    output: Arc<Mutex<Snapshot>>,
    window: Arc<AtomicIsize>,
    stop: Arc<AtomicBool>,
    bindings: Vec<Binding>,
    message: u32,
}

impl Worker {
    fn run(mut self, receiver: Receiver<Command>) {
        // SAFETY: The UIA client and all its interfaces remain on this MTA.
        if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok() }.is_err() {
            return;
        }
        if let Ok(mut client) = native::Client::new(self.interaction.signal.clone()) {
            self.receive(&mut client, &receiver);
        }
        drop(self);
        unsafe { CoUninitialize() };
    }

    fn receive(&mut self, client: &mut native::Client, receiver: &Receiver<Command>) {
        let interval = Duration::from_millis(250);
        let mut last_scan = Instant::now() - interval;
        let mut retry: Option<(Instant, Duration)> = None;
        let mut invoke = None;
        let signal = self.interaction.signal.clone();
        while !self.stop.load(Ordering::Acquire) {
            // Fast path: invoke the live bound button immediately without
            // paying for a full registry + EnumWindows + UIA rescan while
            // the user's click foreground right is still active (#239).
            if let Some((id, context)) = invoke
                && let Some(binding) = self.bindings.iter().find(|entry| entry.id == id)
                && native::Client::invoke(&binding.button, context).is_ok()
            {
                invoke = None;
            }
            let now = Instant::now();
            let refresh = signal.refresh_pending.load(Ordering::Acquire);
            if invoke.is_some()
                || (refresh && now >= last_scan + interval)
                || retry.is_some_and(|(when, _)| when <= now)
            {
                signal.refresh_pending.store(false, Ordering::Release);
                let retry_needed = self.scan(client, invoke.take());
                last_scan = Instant::now();
                retry = retry_needed.then(|| {
                    let delay = retry.map_or(Duration::from_secs(1), |(_, delay)| {
                        (delay * 2).min(Duration::from_secs(30))
                    });
                    (last_scan + delay, delay)
                });
                self.publish();
            }
            if signal.live_pending.swap(false, Ordering::AcqRel) {
                // Icon-only changes never enumerate processes, reread the
                // registry, or call UIA. The promoted binding stays authoritative.
                self.publish();
            }
            if self.stop.load(Ordering::Acquire) {
                break;
            }
            let scan_at = signal
                .refresh_pending
                .load(Ordering::Acquire)
                .then_some(last_scan + interval);
            let retry_at = retry.map(|(when, _)| when);
            let deadline = match (scan_at, retry_at) {
                (Some(a), Some(b)) => Some(a.min(b)),
                _ => scan_at.or(retry_at),
            };
            let received = match deadline {
                Some(when) => receiver.recv_timeout(when.saturating_duration_since(Instant::now())),
                None => receiver.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match received {
                Ok(Command::Invoke(id, context)) => invoke = Some((id, context)),
                Err(RecvTimeoutError::Disconnected) => break,
                Ok(Command::Wake) | Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    fn scan(&mut self, client: &mut native::Client, invoke: Option<(u64, bool)>) -> bool {
        let records = registry::records();
        let explorer = taskbar::explorer_taskbar();
        let owners = registry::owners(&records);
        let buttons = if records.is_empty() {
            Vec::new()
        } else {
            client.buttons().unwrap_or_default()
        };
        let locations: Vec<_> = explorer.map_or_else(Vec::new, |explorer| {
            records
                .iter()
                .filter_map(|record| {
                    registry::location(explorer, record, &owners)
                        .map(|(key, rect)| (record.id, key, rect))
                })
                .collect()
        });
        let button_rects: Vec<_> = buttons.iter().map(|button| button.rect).collect();
        let mut bindings = Vec::new();
        for (id, key, rect) in &locations {
            let previous = self
                .bindings
                .iter()
                .find(|entry| entry.id == *id && entry.key == *key);
            let Some(index) = matching_button(
                &button_rects,
                *rect,
                locations.iter().map(|(_, _, rect)| *rect),
                |index| {
                    previous.is_some_and(|entry| {
                        client.same_element(&entry.button.element, &buttons[index].element)
                    })
                },
            ) else {
                continue;
            };
            let button = &buttons[index];
            if let Some((wanted, context)) = invoke
                && wanted == *id
                && let Err(error) = native::Client::invoke(button, context)
            {
                muelle_shell::log::line(&format!(
                    "bandeja: acción no disponible ({:?})",
                    error.code()
                ));
            }
            let png = registry::snapshot(*id).unwrap_or_default();
            let previous = previous.filter(|entry| entry.png == png);
            let fallback = previous.map_or_else(
                || decode(&png).map(Arc::new),
                |entry| entry.fallback.clone(),
            );
            bindings.push((
                button.rect.left,
                Binding {
                    id: *id,
                    key: *key,
                    button: button.clone(),
                    png,
                    fallback,
                },
            ));
        }
        bindings.sort_by_key(|(left, _)| *left);
        self.bindings = bindings.into_iter().map(|(_, binding)| binding).collect();
        self.interaction.live.promoted(
            self.bindings
                .iter()
                .map(|binding| (binding.id, binding.key)),
        );
        // Only a failed attachment is retried. An attached tray has no timers.
        !records.is_empty() && !client.connected()
    }

    fn publish(&self) {
        let mut icons: Vec<_> = self
            .bindings
            .iter()
            .filter_map(|binding| {
                let (image, tooltip) = self
                    .interaction
                    .live
                    .picture(binding.key)
                    .unwrap_or_default();
                Some(Icon {
                    id: binding.id,
                    name: tooltip
                        .filter(|text| !text.is_empty())
                        .unwrap_or_else(|| binding.button.name.clone()),
                    image: image.or_else(|| binding.fallback.clone())?,
                })
            })
            .collect();
        let Ok(mut output) = self.output.lock() else {
            return;
        };
        let old = output.icons();
        for icon in &mut icons {
            if let Some(previous) = old.iter().find(|previous| previous.id == icon.id)
                && !Arc::ptr_eq(&previous.image, &icon.image)
                && proxy::same_image(&previous.image, &icon.image)
            {
                icon.image = previous.image.clone();
            }
        }
        if old.len() == icons.len()
            && old
                .iter()
                .zip(&icons)
                .all(|(a, b)| a.id == b.id && a.name == b.name && Arc::ptr_eq(&a.image, &b.image))
        {
            return;
        }
        *output = Snapshot(Arc::new(icons));
        drop(output);
        let hwnd = self.window.load(Ordering::Acquire);
        if hwnd != 0 {
            // SAFETY: Only scalar data is posted to the menu bar's owning thread.
            let _ =
                unsafe { PostMessageW(Some(HWND(hwnd as _)), self.message, WPARAM(0), LPARAM(0)) };
        }
    }
}

fn matching_button(
    buttons: &[RECT],
    icon: RECT,
    locations: impl Iterator<Item = RECT>,
    mut same_element: impl FnMut(usize) -> bool,
) -> Option<usize> {
    let mut matches = buttons
        .iter()
        .enumerate()
        .filter(|&(_, &button)| native::contains(button, icon));
    let (index, expected_locations) = if let Some((index, _)) = matches.next() {
        if matches.next().is_some() {
            return None;
        }
        (index, 1)
    } else {
        // Explorer can move its UIA buttons while GetRect still reports
        // their parked bounds. Reuse only a current native icon paired
        // with the same current UIA element from a previous scan.
        let mut previous = (0..buttons.len()).filter(|&index| same_element(index));
        let index = previous.next()?;
        if previous.next().is_some() {
            return None;
        }
        (index, 0)
    };
    // A current rectangle claim by another icon rules out continuity.
    let claims = locations
        .filter(|&candidate| native::contains(buttons[index], candidate))
        .take(2)
        .count();
    (claims == expected_locations).then_some(index)
}

fn decode(bytes: &[u8]) -> Option<IconImage> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_limits(png::Limits { bytes: 1024 * 1024 });
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    if reader.info().width > 256 || reader.info().height > 256 {
        return None;
    }
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut pixels).ok()?;
    let channels = match frame.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Grayscale => 1,
        _ => return None,
    };
    let mut bgra = Vec::with_capacity(frame.width as usize * frame.height as usize * 4);
    for pixel in pixels[..frame.buffer_size()].chunks_exact(channels) {
        let alpha = match channels {
            4 => pixel[3],
            2 => pixel[1],
            _ => 255,
        };
        let rgb = if channels <= 2 {
            [pixel[0]; 3]
        } else {
            [pixel[2], pixel[1], pixel[0]]
        };
        for c in rgb {
            bgra.push((u16::from(c) * u16::from(alpha) / 255) as u8);
        }
        bgra.push(alpha);
    }
    Some(IconImage {
        width: frame.width,
        height: frame.height,
        bgra,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moved_tray_button_keeps_its_binding_only_while_both_sources_agree_on_identity() {
        let parked = RECT {
            left: 1983,
            top: 1598,
            right: 2031,
            bottom: 1670,
        };
        let shown = RECT {
            top: 1528,
            bottom: 1600,
            ..parked
        };
        assert_eq!(
            matching_button(&[parked], parked, [parked].into_iter(), |_| false),
            Some(0)
        );
        assert_eq!(
            matching_button(&[shown], parked, [parked].into_iter(), |_| true),
            Some(0)
        );
        assert_eq!(
            matching_button(&[shown], parked, [parked].into_iter(), |_| false),
            None
        );
        assert_eq!(
            matching_button(&[], parked, [parked].into_iter(), |_| true),
            None
        );
        assert_eq!(
            matching_button(&[shown], parked, [parked, shown].into_iter(), |_| true),
            None
        );
    }

    #[test]
    fn a_failed_live_action_is_sent_to_uia_once() {
        let count = std::cell::Cell::new(0);
        with_uia_fallback(false, || count.set(count.get() + 1));
        with_uia_fallback(true, || count.set(count.get() + 1));
        assert_eq!(count.get(), 1);
    }

    #[test]
    fn empty_snapshots_do_not_force_menu_bar_redraws() {
        assert!(Snapshot::default() == Snapshot::default());
    }

    #[test]
    fn rejects_invalid_icon_image() {
        assert!(decode(b"not a PNG icon").is_none());
    }

    #[test]
    fn grayscale_icons_keep_their_opacity_in_premultiplied_bgra() -> anyhow::Result<()> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
        encoder.set_color(png::ColorType::GrayscaleAlpha);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&[200, 128])?;
        let icon = decode(&bytes).ok_or_else(|| anyhow::anyhow!("PNG decode failed"))?;
        assert_eq!(icon.bgra, [100, 100, 100, 128]);
        Ok(())
    }

    #[test]
    #[ignore = "read-only probe against the signed-in Windows desktop"]
    fn live_hidden_taskbar_icons() -> anyhow::Result<()> {
        let watch = Watch::new(0, 0).ok_or_else(|| anyhow::anyhow!("worker could not start"))?;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(8) {
            let snapshot = watch.snapshot();
            if !snapshot.icons().is_empty() {
                println!(
                    "{} live promoted icons; decoded image sizes: {:?}",
                    snapshot.icons().len(),
                    snapshot
                        .icons()
                        .iter()
                        .map(|i| (i.image.width, i.image.height))
                        .collect::<Vec<_>>()
                );
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        anyhow::bail!("no promoted icon bound to a live accessible button")
    }
}
