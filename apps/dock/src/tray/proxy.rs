//! Owns the shadow window and the bounded live icon cache. The relay never
//! queries itself, waits on UIA, or decodes bitmaps in WM_COPYDATA.
use super::{
    Signal,
    protocol::{self, Button, Identity, Notification, Operation, RectCorner, RectQuery},
    proxy_order::OrderWatch,
};
use anyhow::{Context, Result, ensure};
use muelle_shell::{
    icons::{IconImage, icon_image},
    taskbar,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
};
use windows::{
    Win32::{
        Foundation::{
            CloseHandle, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WAIT_OBJECT_0,
            WAIT_TIMEOUT, WPARAM,
        },
        System::{
            DataExchange::COPYDATASTRUCT,
            LibraryLoader::GetModuleHandleW,
            Threading::{
                CreateEventW, INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, SetEvent,
                WaitForSingleObject,
            },
        },
        UI::WindowsAndMessaging::*,
    },
    core::{BOOL, GUID, w},
};

const CLASS: windows::core::PCWSTR = w!("Shell_TrayWnd");
const TIMEOUT_MS: u32 = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Key {
    Guid([u8; 16]),
    Window(u32, u32),
}

impl Key {
    pub fn guid(guid: GUID) -> Self {
        let mut bytes = [0; 16];
        bytes[..4].copy_from_slice(&guid.data1.to_le_bytes());
        bytes[4..6].copy_from_slice(&guid.data2.to_le_bytes());
        bytes[6..8].copy_from_slice(&guid.data3.to_le_bytes());
        bytes[8..].copy_from_slice(&guid.data4);
        Self::Guid(bytes)
    }

    fn identity(self) -> Identity {
        match self {
            Self::Guid(guid) => Identity {
                hwnd: 0,
                uid: 0,
                guid: Some(guid),
            },
            Self::Window(hwnd, uid) => Identity {
                hwnd,
                uid,
                guid: None,
            },
        }
    }
}

impl From<Identity> for Key {
    fn from(id: Identity) -> Self {
        id.guid.map_or(Self::Window(id.hwnd, id.uid), Self::Guid)
    }
}

fn owner(hwnd: u32) -> HWND {
    HWND(hwnd as i32 as isize as _)
}

pub(super) fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: The output is a writable DWORD.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

pub(super) fn find_tray() -> Option<HWND> {
    // This bare lookup is intentionally used only to detect who receives IPC.
    unsafe { FindWindowW(CLASS, None) }.ok()
}

struct OwnedHandle(isize);
impl OwnedHandle {
    fn get(&self) -> HANDLE {
        HANDLE(self.0 as _)
    }
}
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.get()) };
    }
}

struct OwnedIcon(isize);
impl Drop for OwnedIcon {
    fn drop(&mut self) {
        let _ = unsafe { DestroyIcon(HICON(self.0 as _)) };
    }
}

enum Frame {
    Blank,
    Icon(OwnedIcon),
}
impl Frame {
    fn copy(raw: u32) -> Option<Self> {
        if raw == 0 {
            return Some(Self::Blank);
        }
        // SAFETY: CopyIcon validates the source handle. The copy is owned here.
        let icon = unsafe { CopyIcon(HICON(raw as i32 as isize as _)) }.ok()?;
        Some(Self::Icon(OwnedIcon(icon.0 as isize)))
    }

    fn decode(&self) -> Option<IconImage> {
        match self {
            Self::Blank => Some(IconImage {
                width: 1,
                height: 1,
                bgra: vec![0; 4],
            }),
            Self::Icon(icon) => icon_image(HICON(icon.0 as _)),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Callback {
    hwnd: u32,
    uid: u32,
    pid: u32,
    message: u32,
    version: u32,
}

#[derive(Default)]
struct Entry {
    callback: Callback,
    tooltip: Option<String>,
    image: Option<Arc<IconImage>>,
    pending: Option<Frame>,
    serial: u64,
}

#[derive(Default)]
struct State {
    active: bool,
    serial: u64,
    entries: HashMap<Key, Entry>,
    promoted: HashMap<u64, Key>,
    geometry: HashMap<isize, Vec<(u64, RECT)>>,
    preferred: isize,
}

#[derive(Default)]
pub(super) struct Live(Mutex<State>);
impl Live {
    pub(super) fn active(&self, active: bool) {
        if let Ok(mut state) = self.0.lock() {
            state.active = active;
            state.entries.clear();
        }
    }

    fn receive(&self, event: Notification<'_>, accepted_add: bool) -> bool {
        let key = Key::from(event.identity);
        let frame = event.icon.and_then(Frame::copy);
        let pid = window_pid(owner(event.identity.hwnd));
        let tooltip = event.tooltip.map(protocol::tooltip_text);
        let Ok(mut state) = self.0.lock() else {
            return false;
        };
        if !state.active {
            return false;
        }
        if event.operation == Operation::Delete {
            return state.entries.remove(&key).is_some();
        }
        if matches!(event.operation, Operation::Other(_))
            || (!state.entries.contains_key(&key) && state.entries.len() >= 1024)
        {
            return false;
        }
        state.serial = state.serial.wrapping_add(1);
        let serial = state.serial;
        let entry = state.entries.entry(key).or_default();
        if event.operation == Operation::Add
            && (accepted_add
                || entry.callback.hwnd != event.identity.hwnd
                || entry.callback.pid != pid)
        {
            *entry = Entry::default();
        }
        if event.identity.hwnd != 0
            && (entry.callback.hwnd == 0 || event.operation == Operation::Add)
        {
            entry.callback.hwnd = event.identity.hwnd;
            entry.callback.uid = event.identity.uid;
            entry.callback.pid = pid;
        }
        if let Operation::SetVersion(version) = event.operation {
            entry.callback.version = version;
        }
        if let Some(callback) = event.callback {
            entry.callback.message = callback;
        }
        if tooltip.is_some() {
            entry.tooltip = tooltip;
        }
        if let Some(frame) = frame {
            entry.serial = serial;
            entry.pending = Some(frame);
        }
        true
    }

    pub fn promoted(&self, bindings: impl IntoIterator<Item = (u64, Key)>) {
        if let Ok(mut state) = self.0.lock() {
            state.promoted.clear();
            state.promoted.extend(bindings);
        }
    }

    pub fn geometry(&self, window: isize, slots: Vec<(u64, RECT)>) {
        if let Ok(mut state) = self.0.lock() {
            if slots.is_empty() {
                state.geometry.remove(&window);
            } else {
                state.geometry.insert(window, slots);
            }
        }
    }

    pub fn picture(&self, key: Key) -> Option<(Option<Arc<IconImage>>, Option<String>)> {
        let (frame, serial) = {
            let mut state = self.0.lock().ok()?;
            if !state.active {
                return None;
            }
            let entry = state.entries.get_mut(&key)?;
            let Some(frame) = entry.pending.take() else {
                return Some((entry.image.clone(), entry.tooltip.clone()));
            };
            (frame, entry.serial)
        };
        // Decode off both the UI and the Explorer relay threads. The serial
        // prevents publishing this frame after a more recent update or delete.
        let image = frame.decode();
        let mut state = self.0.lock().ok()?;
        if !state.active {
            return None;
        }
        let entry = state.entries.get_mut(&key)?;
        if entry.serial == serial
            && let Some(image) = image
        {
            replace_image(&mut entry.image, image);
        }
        Some((entry.image.clone(), entry.tooltip.clone()))
    }

    fn rect(&self, key: Key, primary: isize) -> Option<RECT> {
        let state = self.0.lock().ok()?;
        if !state.active {
            return None;
        }
        let mut ids = state
            .promoted
            .iter()
            .filter(|(_, current)| **current == key);
        let (&id, _) = ids.next()?;
        if ids.next().is_some() {
            return None;
        }
        let hit = |slots: &Vec<(u64, RECT)>| {
            slots
                .iter()
                .find_map(|(slot, rect)| (*slot == id).then_some(*rect))
        };
        state
            .geometry
            .get(&state.preferred)
            .and_then(hit)
            .or_else(|| state.geometry.get(&primary).and_then(hit))
            .or_else(|| state.geometry.values().find_map(hit))
    }

    pub fn invoke(&self, id: u64, context: bool, window: HWND, point: POINT) -> bool {
        let (callback, rect) = {
            let Ok(mut state) = self.0.lock() else {
                return false;
            };
            if !state.active {
                return false;
            }
            let Some(callback) = state
                .promoted
                .get(&id)
                .and_then(|key| state.entries.get(key))
                .map(|entry| entry.callback)
            else {
                return false;
            };
            let window = window.0 as isize;
            let Some(rect) = state.geometry.get(&window).and_then(|slots| {
                slots
                    .iter()
                    .find_map(|(slot, rect)| (*slot == id).then_some(*rect))
            }) else {
                return false;
            };
            state.preferred = window;
            (callback, rect)
        };
        callback.dispatch(context, window, point, rect)
    }

    pub fn activate_app(&self, app_id: &str, window: HWND) -> bool {
        if !muelle_shell::tracker::is_program(app_id) {
            return false;
        }
        let candidates = {
            let Ok(state) = self.0.lock() else {
                return false;
            };
            if !state.active {
                return false;
            }
            let preferred = state.preferred;
            let primary = window.0 as isize;
            let slot_rect = |id: u64| {
                let hit = |slots: &Vec<(u64, RECT)>| {
                    slots
                        .iter()
                        .find_map(|(slot, rect)| (*slot == id).then_some(*rect))
                };
                state
                    .geometry
                    .get(&preferred)
                    .and_then(hit)
                    .or_else(|| state.geometry.get(&primary).and_then(hit))
                    .or_else(|| state.geometry.values().find_map(hit))
            };
            let promoted: HashMap<Key, RECT> = state
                .promoted
                .iter()
                .map(|(&id, &key)| (key, slot_rect(id).unwrap_or_default()))
                .collect();
            state
                .entries
                .iter()
                .map(|(key, entry)| {
                    let rect = promoted.get(key).copied();
                    (entry.callback, rect)
                })
                .collect::<Vec<_>>()
        };
        let self_pid = std::process::id();
        let mut matches = HashMap::<u32, bool>::new();
        let Some((callback, rect)) = pick_app_callback(&candidates, self_pid, |pid| {
            *matches.entry(pid).or_insert_with(|| {
                muelle_shell::tracker::process_image(pid)
                    .is_some_and(|image| muelle_shell::tracker::normalize_id(&image) == app_id)
            })
        }) else {
            return false;
        };
        if callback.pid != window_pid(owner(callback.hwnd)) {
            return false;
        }
        let rect = rect.unwrap_or_default();
        let point = if rect.right > rect.left && rect.bottom > rect.top {
            POINT {
                x: rect.left + (rect.right - rect.left) / 2,
                y: rect.top + (rect.bottom - rect.top) / 2,
            }
        } else {
            POINT::default()
        };
        callback.dispatch(false, window, point, rect)
    }
}

fn pick_app_callback(
    candidates: &[(Callback, Option<RECT>)],
    self_pid: u32,
    mut matches_app: impl FnMut(u32) -> bool,
) -> Option<(Callback, Option<RECT>)> {
    let mut fallback = None;
    for &(callback, rect) in candidates {
        if !(WM_USER..=0xffff).contains(&callback.message)
            || callback.pid == 0
            || callback.pid == self_pid
            || !matches_app(callback.pid)
        {
            continue;
        }
        if rect.is_some() {
            return Some((callback, rect));
        }
        fallback.get_or_insert((callback, None));
    }
    fallback
}

fn replace_image(slot: &mut Option<Arc<IconImage>>, image: IconImage) {
    if !slot
        .as_ref()
        .is_some_and(|previous| same_image(previous, &image))
    {
        *slot = Some(Arc::new(image));
    }
}

pub(super) fn same_image(a: &IconImage, b: &IconImage) -> bool {
    a.width == b.width && a.height == b.height && a.bgra == b.bgra
}

impl Callback {
    fn dispatch(self, context: bool, window: HWND, point: POINT, rect: RECT) -> bool {
        let target = owner(self.hwnd);
        if !(WM_USER..=0xffff).contains(&self.message)
            || self.pid == 0
            || self.pid == std::process::id()
            || self.pid != window_pid(target)
        {
            return false;
        }
        let (x, y) = if self.version >= 4 {
            let (Ok(x), Ok(y)) = (
                i16::try_from(point.x),
                i16::try_from(if context { rect.bottom } else { point.y }),
            ) else {
                return false;
            };
            (x, y)
        } else {
            (0, 0)
        };
        let button = if context { Button::Right } else { Button::Left };
        let Some(messages) = protocol::callbacks(self.version, self.uid, button, x, y) else {
            return false;
        };
        // SAFETY: This runs during the actual bar click on the UI thread.
        // All posted parameters are integers and foreground rights target only the owner PID.
        unsafe {
            if AllowSetForegroundWindow(self.pid).is_err() {
                if window.is_invalid() {
                    return false;
                }
                let _ = SetForegroundWindow(window);
                if AllowSetForegroundWindow(self.pid).is_err() {
                    return false;
                }
            }
            let mut cursor = POINT::default();
            if context
                && self.version <= 3
                && GetPhysicalCursorPos(&mut cursor).is_ok()
                && (rect.left..rect.right).contains(&cursor.x)
                && (rect.top..rect.bottom).contains(&cursor.y)
            {
                let _ = SetPhysicalCursorPos(cursor.x, rect.bottom);
            }
            dispatch_or_fallback(messages, |msg| {
                window_pid(target) == self.pid
                    && PostMessageW(
                        Some(target),
                        self.message,
                        WPARAM(msg.wparam),
                        LPARAM(msg.lparam),
                    )
                    .is_ok()
            })
        }
    }
}

// After partial delivery, a second UIA click could open the same menu twice.
fn dispatch_or_fallback<T>(
    messages: impl Iterator<Item = T>,
    mut post: impl FnMut(T) -> bool,
) -> bool {
    let mut delivered = false;
    for message in messages {
        if !post(message) {
            break;
        }
        delivered = true;
    }
    delivered
}

fn may_redirect_rect(sender_pid: u32, explorer_pid: u32) -> bool {
    sender_pid != 0 && sender_pid != explorer_pid && sender_pid != std::process::id()
}

fn forward(explorer: HWND, sender: WPARAM, parameter: LPARAM) -> Option<usize> {
    let mut reply = 0;
    // SAFETY: Only the saved Explorer HWND is a destination. WM_COPYDATA is
    // marshalled synchronously, and SMTO_BLOCK prevents incoming reentrancy.
    let sent = unsafe {
        SendMessageTimeoutW(
            explorer,
            WM_COPYDATA,
            sender,
            parameter,
            SMTO_BLOCK | SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
            TIMEOUT_MS,
            Some(&mut reply),
        )
    };
    (sent.0 != 0).then_some(reply)
}

/// Shell_NotifyIconGetRect can put the icon owner HWND, or zero for GUIDs, in
/// wParam. Internal callers bypass FindWindow altogether to avoid ambiguity.
pub(super) fn native_rect(explorer: HWND, key: Key) -> Option<RECT> {
    query_native_rect(explorer, key.identity())
}

fn query_native_rect(explorer: HWND, identity: Identity) -> Option<RECT> {
    let query = |corner| {
        let mut wire = RectQuery { corner, identity }.to_wire();
        let data = COPYDATASTRUCT {
            dwData: 3,
            cbData: wire.len() as u32,
            lpData: wire.as_mut_ptr().cast(),
        };
        forward(
            explorer,
            WPARAM(owner(identity.hwnd).0 as usize),
            LPARAM((&raw const data) as isize),
        )
        .map(|reply| reply as u32)
    };
    let extent =
        query(RectCorner::BottomRight).filter(|&extent| protocol::valid_native_extent(extent))?;
    let origin = query(RectCorner::TopLeft)?;
    let left = i32::from(origin as i16);
    let top = i32::from((origin >> 16) as i16);
    Some(RECT {
        left,
        top,
        right: left + i32::from(extent as i16),
        bottom: top + i32::from((extent >> 16) as i16),
    })
}

struct Relay {
    explorer: HWND,
    pid: u32,
    primary: isize,
    live: Arc<Live>,
    signal: Signal,
}
impl Relay {
    fn receive(&self, hwnd: HWND, sender: WPARAM, parameter: LPARAM) -> LRESULT {
        if self.explorer == hwnd || window_pid(self.explorer) != self.pid {
            return LRESULT(0);
        }
        // SAFETY: User32 owns these WM_COPYDATA buffers for this synchronous call.
        let Some(data) = (unsafe { (parameter.0 as *const COPYDATASTRUCT).as_ref() }) else {
            return LRESULT(0);
        };
        let len = data.cbData as usize;
        if len == 0 || len > 4096 || data.lpData.is_null() {
            return LRESULT(0);
        }
        let bytes = unsafe { std::slice::from_raw_parts(data.lpData.cast::<u8>(), len) };
        let reply = match data.dwData {
            0 if len >= 40 => forward(self.explorer, sender, parameter).unwrap_or(0),
            3 => self.query(sender, parameter, bytes),
            1 => self.notification(sender, parameter, bytes),
            _ => 0,
        };
        LRESULT(reply as isize)
    }

    fn query(&self, sender: WPARAM, parameter: LPARAM, bytes: &[u8]) -> usize {
        let Some(query) = RectQuery::parse(bytes) else {
            return 0;
        };
        if may_redirect_rect(window_pid(HWND(sender.0 as _)), self.pid)
            && let Some(rect) = self.live.rect(query.identity.into(), self.primary)
            && let Some(value) = query
                .corner
                .pack([rect.left, rect.top, rect.right, rect.bottom])
        {
            return value as usize;
        }
        forward(self.explorer, sender, parameter).unwrap_or(0)
    }

    fn notification(&self, sender: WPARAM, parameter: LPARAM, bytes: &[u8]) -> usize {
        let Some(event) = protocol::parse(bytes) else {
            return 0;
        };
        let Some(reply) = forward(self.explorer, sender, parameter) else {
            return 0;
        };
        let synthetic = protocol::synthetic_add_ack(event.operation, reply, || {
            query_native_rect(self.explorer, event.identity).is_some()
        });
        if (reply != 0 || synthetic) && self.live.receive(event, reply != 0) {
            self.signal.live();
        }
        if synthetic { 1 } else { reply }
    }
}

thread_local! { static RELAY: RefCell<Option<Relay>> = const { RefCell::new(None) }; }

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_COPYDATA {
        return RELAY.with(|state| {
            state
                .borrow()
                .as_ref()
                .map_or(LRESULT(0), |relay| relay.receive(hwnd, w, l))
        });
    }
    // Only this thread's owner can tear down the proxy.
    if msg == WM_CLOSE {
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

struct Window {
    hwnd: HWND,
    instance: HINSTANCE,
}
impl Window {
    fn new(rect: RECT) -> Result<Self> {
        let instance: HINSTANCE = unsafe { GetModuleHandleW(None) }?.into();
        let class = WNDCLASSW {
            hInstance: instance,
            lpfnWndProc: Some(window_proc),
            lpszClassName: CLASS,
            ..Default::default()
        };
        // SAFETY: The callback and UTF-16 class name remain valid through destruction.
        ensure!(
            unsafe { RegisterClassW(&class) } != 0,
            "register tray proxy class"
        );
        let mut window = Self {
            hwnd: HWND::default(),
            instance,
        };
        window.hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                CLASS,
                w!(""),
                WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                None,
                None,
                Some(instance),
                None,
            )
        }?;
        unsafe {
            ChangeWindowMessageFilterEx(window.hwnd, WM_COPYDATA, MSGFLT_ALLOW, None)?;
            SetWindowPos(
                window.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            )?;
        }
        Ok(window)
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        RELAY.with(|relay| {
            relay.borrow_mut().take();
        });
        // SAFETY: The same thread registered the class and owns the window.
        unsafe {
            if !self.hwnd.is_invalid() {
                let _ = DestroyWindow(self.hwnd);
            }
            let _ = UnregisterClassW(CLASS, Some(self.instance));
        }
    }
}

struct Control {
    event: OwnedHandle,
    enabled: AtomicBool,
    stopped: AtomicBool,
}
impl Control {
    fn active(&self) -> bool {
        self.enabled.load(Ordering::Acquire) && !self.stopped.load(Ordering::Acquire)
    }
    fn wake(&self) {
        let _ = unsafe { SetEvent(self.event.get()) };
    }
}

pub(super) struct Host {
    control: Arc<Control>,
    join: Option<JoinHandle<()>>,
}

impl Host {
    pub fn start(live: Arc<Live>, primary: isize, signal: Signal) -> Result<Self> {
        let event = unsafe { CreateEventW(None, false, false, None) }?;
        let control = Arc::new(Control {
            event: OwnedHandle(event.0 as isize),
            enabled: AtomicBool::new(true),
            stopped: AtomicBool::new(false),
        });
        let worker = control.clone();
        let join = thread::Builder::new()
            .name("muelle-tray-proxy".into())
            .spawn(move || {
                while !worker.stopped.load(Ordering::Acquire) {
                    if worker.active() {
                        if let Err(error) = session(&worker, &live, primary, &signal) {
                            muelle_shell::log::line(&format!(
                                "proxy de bandeja no disponible: {error:#}"
                            ));
                        }
                        live.active(false);
                        signal.live();
                    }
                    if !worker.stopped.load(Ordering::Acquire) {
                        let _ = unsafe { WaitForSingleObject(worker.event.get(), INFINITE) };
                    }
                }
            })?;
        Ok(Self {
            control,
            join: Some(join),
        })
    }
    pub fn enable(&self, enabled: bool) -> bool {
        let changed = self.control.enabled.swap(enabled, Ordering::AcqRel) != enabled;
        if changed {
            self.control.wake();
        }
        changed
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        self.control.stopped.store(true, Ordering::Release);
        self.control.wake();
        if let Some(worker) = self.join.take() {
            let _ = worker.join();
        }
    }
}

fn session(control: &Control, live: &Arc<Live>, primary: isize, signal: &Signal) -> Result<()> {
    ensure!(
        !muelle_shell::launcher::process_is_elevated(std::process::id()),
        "elevated session"
    );
    let explorer = taskbar::explorer_taskbar().context("Explorer taskbar")?;
    let pid = window_pid(explorer);
    ensure!(taskbar::is_hidden(explorer), "taskbar takeover pending");
    ensure!(
        find_tray() == Some(explorer),
        "a different tray proxy is already active"
    );
    let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }?;
    let process = OwnedHandle(process.0 as isize);
    let mut rect = RECT::default();
    unsafe { GetWindowRect(explorer, &mut rect) }?;
    let window = Window::new(rect)?;
    ensure!(
        find_tray() == Some(window.hwnd),
        "Explorer retained the tray class lookup"
    );
    muelle_shell::taskband::mirror_target(explorer, window.hwnd)?;
    let mut order = OrderWatch::install(explorer, window.hwnd, pid)?;
    if !control.active() {
        return Ok(());
    }
    RELAY.with(|state| {
        *state.borrow_mut() = Some(Relay {
            explorer,
            pid,
            primary,
            live: live.clone(),
            signal: signal.clone(),
        });
    });
    live.active(true);
    broadcast_taskbar_created();
    let result = pump(control, process.get(), &mut order);
    live.active(false);
    drop(order);
    drop(window);
    broadcast_taskbar_created();
    result
}

fn pump(control: &Control, explorer: HANDLE, order: &mut OrderWatch) -> Result<()> {
    let handles = [control.event.get(), explorer];
    let mut message = MSG::default();
    while control.active() {
        order.check();
        // No periodic wake-ups. A finite wait can only follow a WinEvent with
        // a pending, rate-limited reorder.
        let ready = unsafe {
            MsgWaitForMultipleObjectsEx(
                Some(&handles),
                order.wait_ms(),
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            )
        };
        if ready == WAIT_OBJECT_0 {
            continue;
        }
        if ready.0 == WAIT_OBJECT_0.0 + 1 {
            return Ok(());
        }
        if ready == WAIT_TIMEOUT {
            continue;
        }
        ensure!(
            ready.0 == WAIT_OBJECT_0.0 + 2,
            "wait for tray proxy messages"
        );
        unsafe {
            if PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    return Ok(());
                }
                DispatchMessageW(&message);
            }
        }
    }
    Ok(())
}

fn broadcast_taskbar_created() {
    let message = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    if message == 0 {
        return;
    }
    unsafe extern "system" fn post(hwnd: HWND, message: LPARAM) -> BOOL {
        if window_pid(hwnd) != std::process::id() {
            let _ = unsafe { PostMessageW(Some(hwnd), message.0 as u32, WPARAM(0), LPARAM(0)) };
        }
        true.into()
    }
    // Same top-level recipients as a broadcast, except this process's own
    // windows: the Dock treats TaskbarCreated as an Explorer restart.
    let _ = unsafe { EnumWindows(Some(post), LPARAM(message as isize)) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_identified_third_party_rect_queries_can_be_redirected() {
        let own_pid = std::process::id();
        let explorer_pid = own_pid.wrapping_add(1);
        assert!(!may_redirect_rect(0, explorer_pid));
        assert!(!may_redirect_rect(own_pid, explorer_pid));
        assert!(!may_redirect_rect(explorer_pid, explorer_pid));
        assert!(may_redirect_rect(own_pid.wrapping_add(2), explorer_pid));
    }

    #[test]
    fn blank_and_restored_frames_keep_identical_images_shared() -> Result<()> {
        let blank = Frame::Blank.decode().context("blank icon")?;
        assert_eq!(
            (blank.width, blank.height, blank.bgra.as_slice()),
            (1, 1, &[0, 0, 0, 0][..])
        );
        let mut current = None;
        replace_image(&mut current, blank);
        let first = current.clone().context("blank published")?;
        replace_image(
            &mut current,
            Frame::Blank.decode().context("repeated blank")?,
        );
        assert!(Arc::ptr_eq(
            &first,
            current.as_ref().context("blank retained")?
        ));
        replace_image(
            &mut current,
            IconImage {
                width: 1,
                height: 1,
                bgra: vec![0, 0, 255, 255],
            },
        );
        assert!(!Arc::ptr_eq(
            &first,
            current.as_ref().context("restored icon")?
        ));
        Ok(())
    }

    #[test]
    fn unavailable_and_denied_callbacks_fall_back_without_double_clicking() {
        assert!(!dispatch_or_fallback(std::iter::empty::<u32>(), |_| true));
        assert!(!dispatch_or_fallback([1, 2, 3].into_iter(), |_| false));
        assert!(dispatch_or_fallback([1, 2, 3].into_iter(), |event| event == 1));
    }

    #[test]
    fn a_live_blank_frame_is_scoped_to_the_exact_icon() -> Result<()> {
        let live = Live::default();
        live.active(true);
        let identity = Identity {
            hwnd: 7,
            uid: 10,
            guid: None,
        };
        let send_blank = || Notification {
            identity,
            operation: Operation::Modify,
            callback: None,
            icon: Some(0),
            tooltip: None,
        };
        assert!(live.receive(send_blank(), true));
        let shown = live
            .picture(identity.into())
            .and_then(|(image, _)| image)
            .context("blank frame")?;
        assert_eq!(shown.bgra, [0, 0, 0, 0]);
        assert!(live.receive(send_blank(), true));
        let repeated = live
            .picture(identity.into())
            .and_then(|(image, _)| image)
            .context("repeated frame")?;
        assert!(Arc::ptr_eq(&shown, &repeated));
        assert!(live.picture(Key::Window(7, 11)).is_none());
        live.active(false);
        assert!(live.picture(identity.into()).is_none());
        Ok(())
    }

    #[test]
    fn pick_app_callback_prefers_promoted_and_skips_invalid_or_self() {
        let cb = |pid, message, uid| Callback {
            hwnd: 1,
            uid,
            pid,
            message,
            version: 4,
        };
        let rect = RECT {
            left: 100,
            top: 0,
            right: 124,
            bottom: 32,
        };
        let candidates = [
            (cb(0, WM_USER + 1, 1), Some(rect)),
            (cb(42, WM_USER + 1, 2), Some(rect)),
            (cb(100, WM_USER - 1, 3), Some(rect)),
            (cb(100, WM_USER + 2, 4), None),
            (cb(100, WM_USER + 3, 5), Some(rect)),
        ];
        let picked = pick_app_callback(&candidates, 42, |pid| pid == 100);
        assert_eq!(picked.map(|(c, r)| (c.uid, r)), Some((5, Some(rect))));

        let overflow_only = [(cb(100, WM_USER + 2, 4), None)];
        assert_eq!(
            pick_app_callback(&overflow_only, 42, |pid| pid == 100).map(|(c, r)| (c.uid, r)),
            Some((4, None))
        );
        assert!(pick_app_callback(&candidates, 42, |_| false).is_none());
    }
}
