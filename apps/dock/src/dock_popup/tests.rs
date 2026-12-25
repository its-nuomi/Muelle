use anyhow::Result;
use muelle_config::DockWidget;
use muelle_core::frame::DockEdge;
use muelle_shell::{
    accessories::Kind,
    status::{Network, Privacy, Volume},
    system::Battery,
};
use windows::Win32::{
    Foundation::RECT,
    System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    },
    UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW},
};

use super::Context;
use crate::{
    appearance::{Glass, Look, Material},
    dock_notice::NoticePopup,
    dock_quote::QuoteFace,
    dock_shelf::{Outcome, PopupEvent, ShelfFace, ShelfPopup},
    dock_status::{StatusFace, StatusSnapshot, columns},
    gfx::Gfx,
    shelf::{Item, Snapshot},
    weather::{Card, Face, Key, Placement, Sizes, card_spans},
};

/// Left of any monitor.
const OFF_SCREEN: i32 = -20_000;
/// As long as a phrase gets.
const LONG: &str =
    "Pequeños pasos cada día llevan más lejos que un gran salto que nunca se da, ánimo";

fn shelf(count: u64) -> Snapshot {
    Snapshot {
        items: (0..count)
            .map(|id| Item {
                id,
                name: format!("documento {id}.pdf"),
                copying: false,
                thumbnail: None,
            })
            .collect(),
        skipped: None,
    }
}

/// The status card with little to show and with everything at once.
fn status(full: bool) -> StatusSnapshot {
    let plain = StatusSnapshot {
        network: Network::Wifi {
            bars: 3,
            has_internet: true,
        },
        volume: Some(Volume {
            percent: 65,
            level: 2,
            muted: false,
        }),
        battery: Some(Battery {
            percent: 84,
            charging: false,
            saver: false,
        }),
        input: Some("ES".to_owned()),
        ..StatusSnapshot::default()
    };
    if !full {
        return plain;
    }
    StatusSnapshot {
        bluetooth_on: true,
        privacy: Privacy {
            microphone: true,
            camera: true,
        },
        notifications_enabled: true,
        battery_percentage: true,
        accessories: [
            Some((Kind::Mouse, 80)),
            Some((Kind::Headset, 100)),
            Some((Kind::Keyboard, 5)),
        ],
        ..plain
    }
}

/// Builds the shelf and status cards on every kind of Dock, and the popups,
/// with the real renderer off the screen. With `MUELLE_USAGE_SHOT` set they
/// stay a moment to be captured.
#[test]
#[ignore = "native: creates windows"]
fn native_shelf_status_and_notice_draw_every_layout() -> Result<()> {
    // SAFETY: The queue is this test thread's own.
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let icon = 72.0;
    let screen = RECT {
        left: OFF_SCREEN,
        top: 0,
        right: OFF_SCREEN + 4000,
        bottom: 1400,
    };
    let look = |light| Look {
        material: Material::Standard,
        light,
        glass: Glass::Blurred,
    };
    let (empty, filled) = (shelf(0), shelf(3));
    let mut cards = Vec::new();
    for (row, light) in [false, true].into_iter().enumerate() {
        let mut left = OFF_SCREEN + 40;
        for (edge, compact) in [(DockEdge::Bottom, false), (DockEdge::Left, true)] {
            let (plain, full) = (status(false), status(true));
            let faces: [(DockWidget, u8, &dyn Face); 6] = [
                (DockWidget::Quote, 0, &QuoteFace("¡Haz que hoy cuente!")),
                (DockWidget::Quote, 0, &QuoteFace(LONG)),
                (DockWidget::Shelf, 0, &ShelfFace(&empty)),
                (DockWidget::Shelf, 0, &ShelfFace(&filled)),
                (
                    DockWidget::Status,
                    columns(&plain, compact),
                    &StatusFace::new(&plain),
                ),
                (
                    DockWidget::Status,
                    columns(&full, compact),
                    &StatusFace::new(&full),
                ),
            ];
            for (widget, status_columns, face) in faces {
                let sizes = Sizes {
                    status_columns,
                    ..Sizes::default()
                };
                let length: f32 = card_spans(&[widget], icon, edge, sizes)
                    .map(|(_, _, length)| length)
                    .sum();
                let (width, height) = if compact {
                    (icon, length)
                } else {
                    (length, icon)
                };
                let top = 40 + row as i32 * 640;
                let key = Key {
                    placement: Placement {
                        bounds: RECT {
                            left,
                            top,
                            right: left + width as i32,
                            bottom: top + height as i32,
                        },
                        compact,
                    },
                    screen,
                    look: look(light),
                    scale: 1.5,
                    revision: 0,
                    language: muelle_config::Language::Es,
                    temperature_unit: Default::default(),
                    style: Default::default(),
                };
                cards.push(Card::new(&gfx, key, face)?);
                left += width as i32 + 40;
            }
        }
    }
    assert_eq!(cards.len(), 24);

    let context = Context {
        anchor: RECT {
            left: OFF_SCREEN + 2300,
            top: 500,
            right: OFF_SCREEN + 2450,
            bottom: 572,
        },
        screen,
        edge: DockEdge::Bottom,
        scale: 1.5,
        look: look(false),
        dark: true,
    };
    let mut popup = ShelfPopup::open(&gfx, context, filled, true)?;
    assert!(!popup.has_keyboard(), "a drag keeps its app's focus");
    popup.update(&gfx, context, &shelf(4), false)?;
    assert!(matches!(
        popup.handle_event(PopupEvent::Release(1.0, 1.0)),
        Outcome::Stay
    ));
    assert!(matches!(
        popup.handle_event(PopupEvent::Close),
        Outcome::Close
    ));
    let notice = serde_json::from_value(serde_json::json!({
        "key": "k", "session": "s", "kind": "Done", "project": "muelle",
        "fingerprint": 0, "window": 0, "created_ms": 0, "expires_ms": 0,
    }))?;
    let below = Context {
        anchor: RECT {
            top: 1000,
            bottom: 1072,
            ..context.anchor
        },
        ..context
    };
    let shown = NoticePopup::open(&gfx, below, notice)?;
    assert!(shown.pressed(1.0, 1.0).is_none());

    if std::env::var_os("MUELLE_USAGE_SHOT").is_some() {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(6);
        while std::time::Instant::now() < until {
            let mut msg = MSG::default();
            // SAFETY: Pumps this thread's own queue; the compositor commits on it.
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
    }
    Ok(())
}
