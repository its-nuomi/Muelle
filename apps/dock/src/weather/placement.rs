//! A fixed, non-magnifying item at the end of the Dock, inside its glass.
use muelle_config::DockWidget;
use muelle_core::{
    frame::{DockEdge, Frame},
    layout::{ItemKind, Layout, Metrics, Rect},
};
use windows::Win32::Foundation::RECT;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Placement {
    pub bounds: RECT,
    pub compact: bool,
}

#[cfg(test)]
fn length(icon: f32, edge: DockEdge) -> f32 {
    card_length(DockWidget::Weather, icon, edge, Sizes::default())
}

/// What makes a card longer or shorter, besides the icon size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sizes {
    /// The user's choice: only the degrees and the sky (#198).
    pub weather_compact: bool,
    /// How many kinds of card are drawn short for lack of room, in the order
    /// of `is_short`.
    pub tight: u8,
    /// Columns of the status card, which grow with what it shows.
    pub status_columns: u8,
}

impl Sizes {
    pub const TIGHTEST: u8 = 4;

    /// Whether `widget` is drawn short along the bottom. The cards that lose
    /// the least go first; a side Dock already draws them all compact.
    pub fn is_short(self, widget: DockWidget) -> bool {
        match widget {
            DockWidget::Weather => self.weather_compact || self.tight >= 1,
            DockWidget::Monitor | DockWidget::Quote => self.tight >= 2,
            DockWidget::Media => self.tight >= 3,
            DockWidget::Usage => self.tight >= 4,
            _ => false,
        }
    }
}

/// How long a card runs along the Dock.
pub fn card_length(widget: DockWidget, icon: f32, edge: DockEdge, sizes: Sizes) -> f32 {
    let short = sizes.is_short(widget);
    let columns = f32::from(sizes.status_columns.max(2));
    icon * match (widget, edge.is_vertical()) {
        (DockWidget::Weather, true) => 2.2,
        // The full card's last 104 of 48 units, and its 12-unit margin.
        (DockWidget::Weather, false) if short => 2.4,
        (DockWidget::Weather, false) => 4.0,
        (DockWidget::Clock, true) => 1.5,
        (DockWidget::Clock, false) => 2.2,
        (DockWidget::Media, true) => 1.6,
        // The cover, play and next.
        (DockWidget::Media, false) if short => 2.4,
        (DockWidget::Media, false) => 5.2,
        // The same whatever the number of AIs: only what is inside changes.
        (DockWidget::Usage, true) => 1.8,
        (DockWidget::Usage, false) if short => 2.6,
        (DockWidget::Usage, false) => 5.0,
        (DockWidget::Monitor, true) => 2.1,
        // Without the network's speeds.
        (DockWidget::Monitor, false) if short => 2.75,
        (DockWidget::Monitor, false) => 4.4,
        // The newest file and how many there are.
        (DockWidget::Shelf, true) => 1.45,
        (DockWidget::Shelf, false) => 2.2,
        // Two lines of a short phrase; longer ones take a smaller letter.
        (DockWidget::Quote, true) => 1.8,
        (DockWidget::Quote, false) if short => 2.4,
        (DockWidget::Quote, false) => 3.4,
        // Two buttons in every row on a side Dock, two in every column below.
        (DockWidget::Status, true) => 0.15 + 0.6 * columns,
        (DockWidget::Status, false) => 0.2 + 0.86 * columns,
        (DockWidget::Unknown, _) => 0.0,
    }
}

/// Where a popup of `size` goes beside the card at `anchor`: over it on a
/// bottom Dock, to its side on the others, always inside `screen`.
pub fn popup_origin(
    anchor: RECT,
    screen: RECT,
    edge: DockEdge,
    scale: f32,
    (width, height): (f32, f32),
) -> (f32, f32) {
    let margin = (8.0 * scale).round();
    let inside = |at: f32, length: f32, start: i32, end: i32| {
        let start = start as f32 + margin;
        at.clamp(start, (end as f32 - margin - length).max(start))
            .round()
    };
    let across = (anchor.top + anchor.bottom) as f32 / 2.0 - height / 2.0;
    let (left, top) = match edge {
        DockEdge::Bottom => (
            (anchor.left + anchor.right) as f32 / 2.0 - width / 2.0,
            anchor.top as f32 - margin - height,
        ),
        DockEdge::Left => (anchor.right as f32 + margin, across),
        DockEdge::Right => (anchor.left as f32 - margin - width, across),
    };
    (
        inside(left, width, screen.left, screen.right),
        inside(top, height, screen.top, screen.bottom),
    )
}

/// The space between two cards, in icons.
const CARD_GAP: f32 = 0.2;

/// Each card's start and length along the run of `cards`, from its start.
pub fn card_spans(
    cards: &[DockWidget],
    icon: f32,
    edge: DockEdge,
    sizes: Sizes,
) -> impl Iterator<Item = (DockWidget, f32, f32)> + '_ {
    cards.iter().scan(0.0, move |at, &widget| {
        let length = card_length(widget, icon, edge, sizes);
        let start = *at;
        *at += length + CARD_GAP * icon;
        Some((widget, start, length))
    })
}

/// The length of the run of `cards`, gaps included.
pub fn cards_length(cards: &[DockWidget], icon: f32, edge: DockEdge, sizes: Sizes) -> f32 {
    card_spans(cards, icon, edge, sizes)
        .last()
        .map_or(0.0, |(_, start, length)| start + length)
}

/// Reserve space before fitting/centering the Dock. No artificial app slot is
/// inserted, so previews, pinning, keyboard selection and drag IDs stay intact.
#[cfg(test)]
pub fn reserve(layout: &mut Layout, metrics: &Metrics, edge: DockEdge) {
    reserve_cards(
        layout,
        metrics,
        edge,
        &[DockWidget::Weather],
        Sizes::default(),
    );
}

/// `reserve`, for the run of `cards` at the Dock's end.
pub fn reserve_cards(
    layout: &mut Layout,
    metrics: &Metrics,
    edge: DockEdge,
    cards: &[DockWidget],
    sizes: Sizes,
) {
    if cards.is_empty() {
        return;
    }
    layout.width += cards_length(cards, metrics.icon, edge, sizes)
        + if layout.slots.is_empty() {
            0.0
        } else {
            metrics.gap
        };
}

/// Follow the same trailing edge and slide as the retained Dock glass. This
/// leaves the whole card inside its reserved space even when nearby icons grow.
#[cfg(test)]
pub fn place(
    frame: Frame,
    layout: &Layout,
    icon: f32,
    right: f32,
    slide: f32,
) -> Option<Placement> {
    let length = length(icon, frame.edge);
    place_card(frame, layout, icon, right, slide, (length, 0.0, length))
}

/// `place`, for one card of a run at the Dock's end: `(run, start, length)`
/// are the run's whole length, and where along it the card starts and how
/// long it is (`card_spans`).
pub fn place_card(
    frame: Frame,
    layout: &Layout,
    icon: f32,
    right: f32,
    slide: f32,
    (run, start, length): (f32, f32, f32),
) -> Option<Placement> {
    if !icon.is_finite()
        || icon < 1.0
        || !right.is_finite()
        || !slide.is_finite()
        || !start.is_finite()
        || length < 1.0
    {
        return None;
    }
    // Align with the app icon row and trailing end padding even when the
    // screen-edge side reserves extra room for running-app indicators.
    let padding = layout
        .slots
        .iter()
        .find(|slot| slot.kind == ItemKind::Icon)
        .map_or((layout.height - icon) / 2.0, |slot| slot.rect.y);
    let rect = frame.rect(Rect {
        x: right - padding - run + start,
        y: padding,
        width: length,
        height: icon,
    });
    let (dx, dy) = frame.outward(slide);
    Some(Placement {
        bounds: RECT {
            left: (rect.x + dx).round() as i32,
            top: (rect.y + dy).round() as i32,
            // Stable size through fractional spring positions: rounding each
            // end separately can cause a one-pixel rerasterization every frame.
            right: (rect.x + dx).round() as i32 + rect.width.round() as i32,
            bottom: (rect.y + dy).round() as i32 + rect.height.round() as i32,
        },
        compact: frame.edge.is_vertical(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use muelle_core::{
        layout::{ItemKind, layout},
        magnify::{Magnifier, magnify},
    };

    #[test]
    fn compact_weather_is_shorter_only_along_the_bottom() {
        let icon = 48.0;
        let sizes = |weather_compact| Sizes {
            weather_compact,
            ..Sizes::default()
        };
        let weather = |edge, compact| card_length(DockWidget::Weather, icon, edge, sizes(compact));
        assert!(weather(DockEdge::Bottom, true) < weather(DockEdge::Bottom, false) * 0.7);
        for edge in [DockEdge::Left, DockEdge::Right] {
            assert_eq!(weather(edge, true), weather(edge, false));
        }
        for edge in [DockEdge::Bottom, DockEdge::Left] {
            assert_eq!(
                card_length(DockWidget::Clock, icon, edge, sizes(true)),
                card_length(DockWidget::Clock, icon, edge, sizes(false))
            );
        }
    }

    #[test]
    fn a_tighter_dock_shortens_one_more_card_and_never_a_side_one() {
        let run = |edge, tight| {
            let sizes = Sizes {
                tight,
                status_columns: 3,
                ..Sizes::default()
            };
            cards_length(&DockWidget::ALL, 48.0, edge, sizes)
        };
        for tight in 0..Sizes::TIGHTEST {
            assert!(run(DockEdge::Bottom, tight + 1) < run(DockEdge::Bottom, tight));
            assert_eq!(run(DockEdge::Left, tight + 1), run(DockEdge::Left, tight));
        }
        // Room for four or five icons more.
        assert!(run(DockEdge::Bottom, 0) - run(DockEdge::Bottom, 4) > 4.0 * 48.0);
    }

    #[test]
    fn weather_only_dock_has_no_phantom_magnification() {
        let metrics = Metrics::DEFAULT;
        let mut dock = layout(&[], &metrics);
        reserve(&mut dock, &metrics, DockEdge::Bottom);
        for cursor in [0.0, dock.width / 2.0, dock.width] {
            let state = magnify(
                &dock,
                cursor,
                1.0,
                &Magnifier {
                    range: 210.0,
                    max_scale: 1.6,
                },
            );
            assert_eq!((state.left, state.right), (0.0, dock.width));
        }
    }
    #[test]
    fn weather_stays_inside_glass_without_overlapping_magnified_icons() -> Result<(), &'static str>
    {
        for scale in [0.6, 1.0, 1.25, 1.5, 2.0, 3.0] {
            for edge in [DockEdge::Bottom, DockEdge::Left, DockEdge::Right] {
                let metrics = Metrics::DEFAULT.scaled(scale);
                let mut dock = layout(&[ItemKind::Icon; 12], &metrics);
                let apps = dock.clone();
                reserve(&mut dock, &metrics, edge);
                assert_eq!(dock.elastic_width, apps.width);
                let frame = Frame::new(edge, (-2400.0, -1000.0), dock.height);
                let mag = Magnifier {
                    range: 210.0 * scale,
                    max_scale: 1.6,
                };
                for cursor in (0..dock.width as usize).step_by(11) {
                    let state = magnify(&dock, cursor as f32, 1.0, &mag);
                    let app_state = magnify(&apps, cursor as f32, 1.0, &mag);
                    assert_eq!(
                        state.rects, app_state.rects,
                        "a fixed card cannot stretch empty space or change app geometry"
                    );
                    assert_eq!(state.left, app_state.left);
                    assert!(
                        (state.right - app_state.right - (dock.width - apps.width)).abs() < 0.01
                    );
                    let tile_start = state.right - metrics.padding - length(metrics.icon, edge);
                    for rect in &state.rects {
                        assert!(rect.x + rect.width <= tile_start + 0.1);
                    }
                    let card = place(frame, &dock, metrics.icon, state.right, 0.0)
                        .ok_or("weather placement missing")?;
                    let resting = place(frame, &dock, metrics.icon, dock.width, 0.0)
                        .ok_or("resting weather placement missing")?;
                    assert_eq!(
                        card.bounds.right - card.bounds.left,
                        resting.bounds.right - resting.bounds.left
                    );
                    assert_eq!(
                        card.bounds.bottom - card.bounds.top,
                        resting.bounds.bottom - resting.bounds.top
                    );
                    let glass = frame.rect(Rect {
                        x: state.left,
                        y: 0.0,
                        width: state.right - state.left,
                        height: dock.height,
                    });
                    assert!(card.bounds.left as f32 >= glass.x - 0.5);
                    assert!(card.bounds.top as f32 >= glass.y - 0.5);
                    assert!(card.bounds.right as f32 <= glass.x + glass.width + 1.0);
                    assert!(card.bounds.bottom as f32 <= glass.y + glass.height + 1.0);
                    let moved = place(frame, &dock, metrics.icon, state.right, 40.0 * scale)
                        .ok_or("sliding weather placement missing")?;
                    let (dx, dy) = frame.outward(40.0 * scale);
                    assert!(((moved.bounds.left - card.bounds.left) as f32 - dx).abs() <= 1.0);
                    assert!(((moved.bounds.top - card.bounds.top) as f32 - dy).abs() <= 1.0);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn cards_share_the_reserved_run_in_their_order_without_overlapping() -> Result<(), &'static str>
    {
        for edge in [DockEdge::Bottom, DockEdge::Left, DockEdge::Right] {
            for cards in [
                [DockWidget::Weather, DockWidget::Clock],
                [DockWidget::Clock, DockWidget::Weather],
            ] {
                let metrics = Metrics::DEFAULT;
                let mut dock = layout(&[ItemKind::Icon; 5], &metrics);
                let apps = dock.clone();
                reserve_cards(&mut dock, &metrics, edge, &cards, Sizes::default());
                let run = cards_length(&cards, metrics.icon, edge, Sizes::default());
                assert!((dock.width - apps.width - run - metrics.gap).abs() < 0.01);
                let frame = Frame::new(edge, (0.0, 0.0), dock.height);
                let mut ends = Vec::new();
                for (_, start, length) in card_spans(&cards, metrics.icon, edge, Sizes::default()) {
                    let card = place_card(
                        frame,
                        &dock,
                        metrics.icon,
                        dock.width,
                        0.0,
                        (run, start, length),
                    )
                    .ok_or("card placement missing")?;
                    let b = card.bounds;
                    ends.push(if edge.is_vertical() {
                        (b.top, b.bottom)
                    } else {
                        (b.left, b.right)
                    });
                }
                // In order, apart, and the last one where the weather alone sits.
                assert!(ends[0].1 < ends[1].0);
                let alone = place(frame, &dock, metrics.icon, dock.width, 0.0)
                    .ok_or("weather placement missing")?;
                let end = if edge.is_vertical() {
                    alone.bounds.bottom
                } else {
                    alone.bounds.right
                };
                assert!((ends[1].1 - end).abs() <= 1);
            }
        }
        Ok(())
    }

    #[test]
    fn weather_aligns_with_icons_when_edge_padding_is_deeper_for_indicators()
    -> Result<(), &'static str> {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for edge in [DockEdge::Bottom, DockEdge::Left, DockEdge::Right] {
                let mut metrics = Metrics {
                    gap: 8.0,
                    padding: 6.0,
                    ..Metrics::DEFAULT
                }
                .scaled(scale);
                metrics.edge_padding = crate::scene::indicator_gutter(scale);
                let mut dock = layout(&[ItemKind::Icon; 6], &metrics);
                reserve(&mut dock, &metrics, edge);
                dock.height = dock.height.round();
                let frame = Frame::new(edge, (120.0, 240.0), dock.height);
                let card = place(frame, &dock, metrics.icon, dock.width, 0.0)
                    .ok_or("compact weather placement missing")?;
                let first_icon = frame.rect(dock.slots[0].rect);
                let glass = frame.rect(Rect {
                    x: 0.0,
                    y: 0.0,
                    width: dock.width,
                    height: dock.height,
                });
                match edge {
                    DockEdge::Bottom => {
                        assert!((card.bounds.top as f32 - first_icon.y).abs() <= 1.0);
                        assert!(
                            (card.bounds.bottom as f32 - (first_icon.y + first_icon.height)).abs()
                                <= 1.0
                        );
                    }
                    DockEdge::Left | DockEdge::Right => {
                        assert!((card.bounds.left as f32 - first_icon.x).abs() <= 1.0);
                        assert!(
                            (card.bounds.right as f32 - (first_icon.x + first_icon.width)).abs()
                                <= 1.0
                        );
                    }
                }
                assert!(card.bounds.left as f32 >= glass.x - 0.5);
                assert!(card.bounds.top as f32 >= glass.y - 0.5);
                assert!(card.bounds.right as f32 <= glass.x + glass.width + 1.0);
                assert!(card.bounds.bottom as f32 <= glass.y + glass.height + 1.0);
            }
        }
        Ok(())
    }
}
