use windows::Win32::{
    Foundation::POINT,
    System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    },
    UI::WindowsAndMessaging::{DispatchMessageW, IsWindow, MSG, PM_REMOVE, PeekMessageW},
};

use super::*;
use crate::{
    mascot::companion::Toward,
    postcards::{Mailbox, Scene, album::Album, sheet::place},
};

const SCREEN: RECT = RECT {
    left: 0,
    top: 0,
    right: 1920,
    bottom: 1080,
};

#[test]
fn the_window_fits_every_display_with_whole_cells() {
    for (height, scale) in [(768.0, 1.0), (1080.0, 1.0), (1080.0, 1.5), (2160.0, 2.0)] {
        let cell = cell(scale, height * 0.8);
        assert!(cell >= 2.0 && cell.fract() == 0.0, "{height} {scale}");
        assert!(CANVAS.1 * cell <= height * 0.8);
    }
}

#[test]
fn it_opens_over_the_dock_under_the_bar_and_never_off_screen() {
    let size = (400, 560);
    let at = |x, y, toward| {
        let at = POINT { x, y };
        place(Spot { at, toward }, size, SCREEN)
    };
    assert_eq!(at(960, 950, Toward::Up), (760, 390));
    assert_eq!(at(10, 28, Toward::Down), (0, 28));
    assert_eq!(at(1915, 300, Toward::Up), (1520, 0));
    // Beside a side Dock.
    assert_eq!(at(80, 540, Toward::Right), (80, 260));
    assert_eq!(at(1840, 1000, Toward::Left), (1440, 520));
}

#[test]
fn the_opening_ends_when_the_card_takes_clicks() {
    for (start, length) in [GROW, UNSEAL, UNFOLD, LINING, RISE, LEAVE, SETTLE] {
        assert!(start + length <= READY);
    }
}

#[test]
fn korean_words_are_held_together_and_nothing_else_changes() {
    assert_eq!(whole_words("세 개.").replace('\u{2060}', "|"), "세 개|.");
    assert_eq!(whole_words("Wi-Fi가").replace('\u{2060}', "|"), "Wi-Fi|가");
    assert_eq!(whole_words("Ctrl+Z").replace('\u{2060}', "|"), "Ctrl|+Z");
    assert_eq!(whole_words("크리스").matches('\u{2060}').count(), 2);
    for text in ["Machu Picchu", "你的回收站", "جبل فوجي"] {
        assert_eq!(whole_words(text), text);
    }
}

fn pump(time: Duration) {
    let until = Instant::now() + time;
    while Instant::now() < until {
        let mut message = MSG::default();
        // SAFETY: This thread's own queue.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// With `MUELLE_POSTCARD_HOLD` (milliseconds) each card stays that long, to be
/// captured by its window.
#[test]
#[ignore = "Opens its own windows left of every display; no input or setting changes"]
fn native_postcards_open_turn_and_release_their_windows() -> Result<()> {
    // SAFETY: A queue for this test's own thread.
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let hold = std::env::var("MUELLE_POSTCARD_HOLD")
        .ok()
        .and_then(|ms| ms.parse().ok())
        .map(Duration::from_millis);
    let screen = RECT {
        left: -30_000,
        top: -30_000,
        right: -28_000,
        bottom: -28_800,
    };
    let from = Spot {
        at: POINT {
            x: -29_000,
            y: -29_000,
        },
        toward: Toward::Up,
    };
    let characters = [
        MascotCharacter::Crab,
        MascotCharacter::Cat,
        MascotCharacter::Fox,
        MascotCharacter::Capybara,
        MascotCharacter::Mochi,
        MascotCharacter::Girl,
        MascotCharacter::Santa,
    ];
    let mut card = Mailbox::default().card("2027-05-06");
    for (index, &scene) in Scene::ALL.iter().enumerate() {
        card.scene = scene;
        let character = characters[index % characters.len()];
        let motion = index == 0;
        let mut shown = Postcard::open(&gfx, card, character, from, screen, 1.0, motion)?;
        let hwnd = shown.hwnd();
        let middle = Event::Click(
            (shown.card.left + shown.card.right) as f32 / 2.0,
            (shown.card.top + shown.card.bottom) as f32 / 2.0,
        );
        if motion {
            // Still opening: a click is not lost on the card's place.
            assert!(shown.handle(&gfx, middle)? == Next::Stay && !shown.turned);
            pump(Duration::from_millis(READY + 50));
        }
        pump(hold.unwrap_or(Duration::from_millis(30)));
        assert!(shown.handle(&gfx, Event::Turn)? == Next::Stay && shown.turned);
        // Turned already: the timer does not turn it back.
        assert!(shown.handle(&gfx, Event::Turn)? == Next::Stay && shown.turned);
        pump(hold.unwrap_or(Duration::from_millis(30)));
        assert!(shown.handle(&gfx, middle)? == Next::Stay && !shown.turned);
        assert_eq!(shown.handle(&gfx, Event::Click(1.0, 1.0))?, Next::Close);
        assert_eq!(shown.handle(&gfx, Event::Close)?, Next::Close);
        drop(shown);
        // SAFETY: Only asks whether the handle still names a window.
        assert!(!unsafe { IsWindow(Some(hwnd)) }.as_bool());
    }
    // The album, with some cards still to come.
    let mut mailbox = Mailbox::default();
    for day in 1..=9 {
        let day = format!("2027-05-{day:02}");
        let card = mailbox.card(&day);
        mailbox.open(&day, card);
    }
    let mut album = Album::open(&gfx, &mailbox, None, from, screen, 1.0)?;
    let hwnd = album.hwnd();
    pump(hold.unwrap_or(Duration::from_millis(30)));
    assert_eq!(album.handle(&gfx, Event::Page(1))?, Next::Stay);
    pump(hold.unwrap_or(Duration::from_millis(30)));
    assert_eq!(album.handle(&gfx, Event::Page(-5))?, Next::Stay);
    // The first slot: opens only if that card has come.
    let first = mailbox
        .received(Scene::ALL[0])
        .map_or(Next::Stay, |card| Next::Show(card.scene));
    assert_eq!(album.handle(&gfx, Event::Click(30.0, 60.0))?, first);
    assert_eq!(album.handle(&gfx, Event::Close)?, Next::Close);
    drop(album);
    // SAFETY: Only asks whether the handle still names a window.
    assert!(!unsafe { IsWindow(Some(hwnd)) }.as_bool());
    Ok(())
}
