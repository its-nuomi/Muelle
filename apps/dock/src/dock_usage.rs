//! The AI plans' usage in the Dock (issue #314): one card, whose layout
//! follows how many AIs are running. One takes the whole card with its limits;
//! two share it as rows; three to five become a grid of rings. The card's
//! width never changes, so the Dock does not jump as AIs come and go.
//!
//! The readings come from the one `usage::Monitor` the menu bar uses too
//! (`app/dock_usage.rs`).

pub mod popup;

use anyhow::Result;
use chrono::{DateTime, Utc};
use windows::{
    UI::{
        Color,
        Composition::{CompositionBrush, ContainerVisual, VisualCollection},
    },
    core::Interface,
};
use windows_numerics::Vector2;

use crate::{
    gfx::{Gfx, Ink, LabelBrush},
    menubar::{
        island::provider_accent,
        paint::{add_rounded_box, add_visual, rgba},
    },
    strings::{self, Strings},
    usage::{self, ActiveProviders, Provider, Snapshot, Window},
    weather::{Face as Paint, Key, glass_tile, label},
};

/// A single AI shows its first limits, as many as fit.
const MAX_LINES: usize = 3;

/// A limit as the card shows it.
#[derive(Clone, PartialEq, Eq)]
struct Line {
    label: Option<String>,
    minutes: i64,
    percent: u8,
    /// Time left until it resets: "1h 25m".
    left: Option<String>,
}

impl Line {
    fn new(window: &Window, now: Option<DateTime<Utc>>) -> Self {
        Self {
            label: window.label.clone(),
            minutes: window.minutes,
            percent: window.used_percent.min(100),
            left: now
                .zip(window.resets_at)
                .and_then(|(now, at)| time_left(at, now)),
        }
    }

    fn title(&self, text: &Strings) -> String {
        match (&self.label, self.minutes) {
            (None, 300) => text.usage_session.to_owned(),
            (None, 10_080) => text.usage_weekly.to_owned(),
            _ => Window {
                label: self.label.clone(),
                minutes: self.minutes,
                used_percent: self.percent,
                resets_at: None,
            }
            .title(),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Entry {
    provider: Provider,
    /// Never empty: an AI with nothing read has no entry.
    lines: Vec<Line>,
}

/// Exactly what the card draws, so an equal one needs no redraw.
#[derive(Clone, PartialEq, Eq)]
pub struct Model(Vec<Entry>);

impl Model {
    /// `None` when no running AI has a percentage to show: there is no card.
    pub fn new(usage: &Snapshot, active: ActiveProviders, now: DateTime<Utc>) -> Option<Self> {
        let shown: Vec<Provider> = Provider::ALL
            .into_iter()
            .filter(|&provider| {
                active.has(provider) && usage.get(provider).windows_at(now).next().is_some()
            })
            .collect();
        let lines = if shown.len() == 1 { MAX_LINES } else { 1 };
        // The grid has no room for times; without them it is not redrawn
        // every minute either.
        let display_time = (shown.len() <= 2).then_some(now);
        let entries: Vec<Entry> = shown
            .into_iter()
            .map(|provider| Entry {
                provider,
                lines: usage
                    .get(provider)
                    .windows_at(now)
                    .take(lines)
                    .map(|window| Line::new(window, display_time))
                    .collect(),
            })
            .collect();
        (!entries.is_empty()).then_some(Self(entries))
    }
}

/// "25m", "1h 25m" or "5d 3h"; nothing once the moment has passed.
fn time_left(at: DateTime<Utc>, now: DateTime<Utc>) -> Option<String> {
    let seconds = (at - now).num_seconds();
    if seconds <= 0 {
        return None;
    }
    let minutes = (seconds + 59) / 60;
    let (days, hours) = (minutes / 1440, minutes / 60 % 24);
    Some(match (days, hours, minutes % 60) {
        (0, 0, minutes) => format!("{minutes}m"),
        (0, hours, 0) => format!("{hours}h"),
        (0, hours, minutes) => format!("{hours}h {minutes}m"),
        (days, 0, _) => format!("{days}d"),
        (days, hours, _) => format!("{days}d {hours}h"),
    })
}

/// `calm` until the limit gets close: amber from 75 %, red from 90 %.
fn level(percent: u8, calm: Color) -> Color {
    match percent {
        90.. => rgba(255, 69, 58, 255),
        75.. => rgba(255, 159, 10, 255),
        _ => calm,
    }
}

const GREEN: Color = Color {
    A: 255,
    R: 48,
    G: 209,
    B: 88,
};

/// Rows and columns of the grid, filled down each column first.
fn grid(count: usize) -> (usize, usize) {
    (2, count.div_ceil(2).max(1))
}

/// Draws `Model` on a `weather::Card`.
pub struct UsageFace<'a>(pub &'a Model);

impl Paint for UsageFace<'_> {
    fn paint(&self, gfx: &Gfx, key: Key, root: &ContainerVisual, size: Vector2) -> Result<()> {
        let ink = glass_tile(gfx, key, root, size)?;
        let compact = key.placement.compact || size.X <= size.Y;
        let pen = Pen {
            gfx,
            root,
            layers: root.Children()?,
            size,
            u: (if compact { size.X } else { size.Y } / 48.0).max(0.5),
            light: key.look.light,
            ink,
        };
        match (compact, self.0.0.as_slice()) {
            (true, [one]) => pen.side_single(one),
            (true, many) => pen.side_list(many),
            // Short for lack of room.
            (false, [one]) if size.X < pen.px(180.0) => pen.short_single(one),
            (false, many) if size.X < pen.px(180.0) => pen.short_list(many),
            (false, [one]) => pen.single(one),
            (false, [first, second]) => pen.rows([first, second]),
            (false, many) => pen.grid(many),
        }
    }

    fn caption(&self, _key: Key) -> String {
        let readings: Vec<String> = self
            .0
            .0
            .iter()
            .map(|entry| format!("{} {}%", entry.provider.name(), entry.lines[0].percent))
            .collect();
        format!("{}: {}", strings::text().usage_title, readings.join(", "))
    }
}

/// The card being drawn; positions below are in units of a 48-unit-thick card.
struct Pen<'a> {
    gfx: &'a Gfx,
    root: &'a ContainerVisual,
    layers: VisualCollection,
    size: Vector2,
    u: f32,
    light: bool,
    ink: Ink,
}

impl Pen<'_> {
    fn px(&self, units: f32) -> f32 {
        (units * self.u).round()
    }

    fn fitted(&self, text: &str, font: f32, bold: bool, room: f32) -> Result<LabelBrush> {
        self.gfx
            .text_brush_fitted(text, self.u, font, bold, self.ink, room.max(1.0))
    }

    /// Draws `brush` centred on `middle`, from `x`.
    fn text(&self, brush: LabelBrush, x: f32, middle: f32, opacity: f32) -> Result<()> {
        let y = (middle - brush.height / 2.0).round();
        label(self.gfx, self.root, brush, x.round(), y, opacity)
    }

    fn text_right(&self, brush: LabelBrush, right: f32, middle: f32, opacity: f32) -> Result<()> {
        let x = right - brush.width;
        self.text(brush, x, middle, opacity)
    }

    fn bar(&self, x: f32, middle: f32, width: f32, percent: u8) -> Result<()> {
        let c = &self.gfx.compositor;
        let height = self.px(4.0).max(2.0);
        let y = (middle - height / 2.0).round();
        let radius = height / 2.0;
        let track = if self.light {
            rgba(0, 0, 0, 30)
        } else {
            rgba(255, 255, 255, 42)
        };
        add_rounded_box(c, &self.layers, x, y, width, height, radius, track, None)?;
        if percent > 0 {
            // At least a dot: 1 % is not nothing.
            let filled = (width * f32::from(percent) / 100.0).max(height);
            let color = level(percent, GREEN);
            add_rounded_box(c, &self.layers, x, y, filled, height, radius, color, None)?;
        }
        Ok(())
    }

    /// The provider's logo, `tint`ed whole when its own colours would not show.
    fn logo(
        &self,
        provider: Provider,
        x: f32,
        y: f32,
        side: f32,
        tint: Option<Color>,
    ) -> Result<()> {
        let Some(image) = usage::logo(provider) else {
            return Ok(());
        };
        let c = &self.gfx.compositor;
        let image = self.gfx.icon_brush(image, side.max(1.0) as u32)?;
        let brush: CompositionBrush = match tint {
            Some(color) => {
                let tinted = c.CreateMaskBrush()?;
                tinted.SetMask(&image)?;
                tinted.SetSource(&c.CreateColorBrushWithColor(color)?)?;
                tinted.cast()?
            }
            None => image.cast()?,
        };
        add_visual(c, &self.layers, &brush, x, y, side, side)?;
        Ok(())
    }

    /// The logo straight on the card: the one-colour logos are white.
    fn bare_logo(&self, provider: Provider, x: f32, middle: f32, side: f32) -> Result<()> {
        let own_colors = matches!(provider, Provider::Claude | Provider::Gemini);
        let tint = (self.light && !own_colors).then_some(rgba(27, 34, 45, 255));
        self.logo(provider, x, (middle - side / 2.0).round(), side, tint)
    }

    /// The logo as an app icon: dark on its colour, as the AIs' own icons.
    fn tile(&self, provider: Provider, x: f32, y: f32, side: f32) -> Result<()> {
        let (back, tint) = match provider {
            Provider::Claude => (provider_accent(provider), Some(rgba(24, 20, 18, 255))),
            Provider::Gemini => (rgba(255, 255, 255, 255), None),
            _ => (rgba(255, 255, 255, 255), Some(rgba(16, 18, 22, 255))),
        };
        add_rounded_box(
            &self.gfx.compositor,
            &self.layers,
            x,
            y,
            side,
            side,
            (side * 0.24).round(),
            back,
            Some(rgba(0, 0, 0, 24)),
        )?;
        let inner = (side * 0.7).round();
        let inset = ((side - inner) / 2.0).round();
        self.logo(provider, x + inset, y + inset, inner, tint)
    }

    /// Bar, time left and percentage: the right side of a row, the same
    /// columns in every one.
    fn reading(&self, line: &Line, middle: f32, font: f32) -> Result<()> {
        let right = self.size.X - self.px(10.0);
        let percent = self.fitted(&format!("{}%", line.percent), font, true, self.px(34.0))?;
        self.text_right(percent, right, middle, 1.0)?;
        let left_right = right - self.px(34.0);
        if let Some(left) = &line.left {
            let left = self.fitted(left, 9.0, false, self.px(40.0))?;
            self.text_right(left, left_right, middle, 0.62)?;
        }
        let start = self.px(106.0);
        let width = left_right - self.px(42.0) - start;
        self.bar(start, middle, width.max(1.0), line.percent)
    }

    /// One AI: its icon and each of its limits.
    fn single(&self, entry: &Entry) -> Result<()> {
        let side = self.px(36.0);
        let y = ((self.size.Y - side) / 2.0).round();
        self.tile(entry.provider, self.px(6.0), y, side)?;
        let text = strings::text();
        let x = self.px(51.0);
        let room = self.px(106.0) - self.px(4.0) - x;
        let middle = self.size.Y / 2.0;
        if let [line] = entry.lines.as_slice() {
            // A lone limit leaves room to say whose it is.
            let name = self.fitted(entry.provider.name(), 11.5, true, self.size.X - x)?;
            self.text(name, x, middle - self.px(9.0), 1.0)?;
            let title = self.fitted(&line.title(text), 10.0, false, room)?;
            self.text(title, x, middle + self.px(8.0), 0.78)?;
            return self.reading(line, middle + self.px(8.0), 11.0);
        }
        let step = self.px(if entry.lines.len() == 2 { 18.0 } else { 14.0 });
        let first = middle - step * (entry.lines.len() - 1) as f32 / 2.0;
        for (index, line) in entry.lines.iter().enumerate() {
            let middle = first + step * index as f32;
            let title = self.fitted(&line.title(text), 10.0, true, room)?;
            self.text(title, x, middle, 0.94)?;
            self.reading(line, middle, 10.5)?;
        }
        Ok(())
    }

    /// Two AIs, a row each.
    fn rows(&self, entries: [&Entry; 2]) -> Result<()> {
        for (entry, middle) in entries.into_iter().zip([14.0, 34.0]) {
            let middle = self.px(middle);
            let side = self.px(16.0);
            let y = (middle - side / 2.0).round();
            self.tile(entry.provider, self.px(9.0), y, side)?;
            let x = self.px(31.0);
            let room = self.px(106.0) - self.px(4.0) - x;
            let name = self.fitted(entry.provider.name(), 11.5, true, room)?;
            self.text(name, x, middle, 1.0)?;
            self.reading(&entry.lines[0], middle, 11.5)?;
        }
        Ok(())
    }

    /// Three AIs or more: logo, percentage and ring in each cell.
    fn grid(&self, entries: &[Entry]) -> Result<()> {
        let (rows, columns) = grid(entries.len());
        let inset = self.px(8.0);
        let cell = (self.size.X - 2.0 * inset) / columns as f32;
        for (index, entry) in entries.iter().enumerate() {
            let left = inset + cell * (index / rows) as f32;
            let left = (left + (cell - self.px(68.0)) / 2.0).round();
            let middle = self.px([14.0, 34.0][index % rows]);
            let percent = entry.lines[0].percent;
            self.bare_logo(entry.provider, left, middle, self.px(15.0))?;
            let text = self.fitted(&format!("{percent}%"), 11.0, true, self.px(33.0))?;
            self.text(text, left + self.px(19.0), middle, 1.0)?;
            let color = level(percent, provider_accent(entry.provider));
            let ring = self
                .gfx
                .usage_ring(Some(percent), self.u * 14.0 / 18.0, color)?;
            self.text(ring, left + self.px(54.0), middle, 1.0)?;
        }
        Ok(())
    }

    /// One AI on a short card: its icon, the percentage and its bar.
    fn short_single(&self, entry: &Entry) -> Result<()> {
        let line = &entry.lines[0];
        let side = self.px(36.0);
        let y = ((self.size.Y - side) / 2.0).round();
        self.tile(entry.provider, self.px(6.0), y, side)?;
        let (x, right) = (self.px(51.0), self.size.X - self.px(10.0));
        let percent = self.fitted(&format!("{}%", line.percent), 15.0, true, right - x)?;
        self.text(percent, x, self.px(18.0), 1.0)?;
        self.bar(x, self.px(34.0), right - x, line.percent)
    }

    /// Several AIs on a short card: only whose it is and how much.
    fn short_list(&self, entries: &[Entry]) -> Result<()> {
        let (rows, columns) = grid(entries.len());
        let inset = self.px(6.0);
        let cell = (self.size.X - 2.0 * inset) / columns as f32;
        let (logo, font) = if columns > 2 {
            (11.0, 8.5)
        } else {
            (15.0, 11.0)
        };
        let room = cell - self.px(logo + 4.0);
        for (index, entry) in entries.iter().enumerate() {
            let left = (inset + cell * (index / rows) as f32).round();
            let middle = self.px([14.0, 34.0][index % rows]);
            let percent = entry.lines[0].percent;
            self.bare_logo(entry.provider, left + self.px(1.0), middle, self.px(logo))?;
            let text = self.fitted(&format!("{percent}%"), font, true, room)?;
            self.text(text, left + self.px(logo + 4.0), middle, 1.0)?;
        }
        Ok(())
    }

    /// One AI on a side Dock.
    fn side_single(&self, entry: &Entry) -> Result<()> {
        let percent = entry.lines[0].percent;
        let side = self.px(34.0);
        let x = ((self.size.X - side) / 2.0).round();
        let top = ((self.size.Y - self.px(66.0)) / 2.0).round();
        self.tile(entry.provider, x, top, side)?;
        let text = self.fitted(&format!("{percent}%"), 12.0, true, self.px(44.0))?;
        let at = (self.size.X - text.width) / 2.0;
        self.text(text, at, top + side + self.px(14.0), 1.0)?;
        self.bar(x, top + side + self.px(28.0), side, percent)
    }

    /// Several AIs on a side Dock, one under another.
    fn side_list(&self, entries: &[Entry]) -> Result<()> {
        let step = ((self.size.Y - self.px(6.0)) / entries.len() as f32).min(self.px(24.0));
        let first = self.size.Y / 2.0 - step * (entries.len() - 1) as f32 / 2.0;
        for (index, entry) in entries.iter().enumerate() {
            let middle = first + step * index as f32;
            let percent = entry.lines[0].percent;
            self.bare_logo(entry.provider, self.px(4.0), middle, self.px(13.0))?;
            let text = self.fitted(&format!("{percent}%"), 9.5, true, self.px(27.0))?;
            self.text_right(text, self.size.X - self.px(4.0), middle, 1.0)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
