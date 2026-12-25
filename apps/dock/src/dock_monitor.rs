//! Live system monitor card in the Dock (issue #314): CPU %, RAM %, and
//! network upload/download throughput rendered in a minimalist dark/adaptive
//! bento tile matching the rest of Muelle's Dock cards.
//!
//! Sampling lives in `app/dock_monitor.rs` using `muelle_shell::monitor::Sampler`
//! (3 cheap kernel calls, no extra thread, 0 % idle cost when hidden or off).

use anyhow::Result;
use muelle_config::Language;
use muelle_shell::monitor::{Reading, format_rate};
use windows::UI::{
    Color,
    Composition::{ContainerVisual, VisualCollection},
};
use windows_numerics::Vector2;

use crate::{
    gfx::{Gfx, Ink, LabelBrush},
    menubar::paint::{add_rounded_box, rgba},
    weather::{Face as Paint, Key, glass_tile, label},
};

/// Calm Vercel-style accents before high-load warning thresholds.
const CPU_CALM: Color = Color {
    A: 255,
    R: 59,
    G: 130,
    B: 246,
};
const RAM_CALM: Color = Color {
    A: 255,
    R: 56,
    G: 189,
    B: 248,
};
const WARN_AMBER: Color = Color {
    A: 255,
    R: 245,
    G: 158,
    B: 11,
};
const CRIT_RED: Color = Color {
    A: 255,
    R: 239,
    G: 68,
    B: 68,
};
const NET_UP_ACTIVE: Color = Color {
    A: 255,
    R: 16,
    G: 185,
    B: 129,
};
const NET_DOWN_ACTIVE: Color = Color {
    A: 255,
    R: 56,
    G: 189,
    B: 248,
};

/// Exactly what the card displays, so an unchanged formatted reading skips
/// redrawing the Composition tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonitorModel {
    pub cpu: Option<u8>,
    pub memory: Option<u8>,
    pub up_text: String,
    pub down_text: String,
    pub up_active: bool,
    pub down_active: bool,
}

impl Default for MonitorModel {
    fn default() -> Self {
        Self {
            cpu: None,
            memory: None,
            up_text: "—".to_owned(),
            down_text: "—".to_owned(),
            up_active: false,
            down_active: false,
        }
    }
}

impl MonitorModel {
    #[must_use]
    pub fn from_reading(reading: Reading, language: Language) -> Self {
        let comma = uses_decimal_comma(language);
        let format_speed = |rate: Option<u64>| match rate {
            Some(bytes) => (format_rate(bytes, comma), bytes >= 512),
            None => ("—".to_owned(), false),
        };
        let (up_text, up_active) = format_speed(reading.up);
        let (down_text, down_active) = format_speed(reading.down);
        Self {
            cpu: reading.cpu.map(|v| v.min(100)),
            memory: reading.memory.map(|v| v.min(100)),
            up_text,
            down_text,
            up_active,
            down_active,
        }
    }

    #[must_use]
    pub fn summary_header(&self) -> String {
        let cpu = format_percent(self.cpu);
        let ram = format_percent(self.memory);
        format!("CPU {cpu} · RAM {ram}")
    }
}

#[must_use]
fn uses_decimal_comma(language: Language) -> bool {
    matches!(
        language,
        Language::Es | Language::Fr | Language::De | Language::Pt | Language::Ru | Language::Tr
    )
}

#[must_use]
fn format_percent(value: Option<u8>) -> String {
    value.map_or_else(|| "—".to_owned(), |v| format!("{v}%"))
}

#[must_use]
fn cpu_color(percent: u8) -> Color {
    match percent {
        90.. => CRIT_RED,
        75.. => WARN_AMBER,
        _ => CPU_CALM,
    }
}

#[must_use]
fn ram_color(percent: u8) -> Color {
    match percent {
        92.. => CRIT_RED,
        80.. => WARN_AMBER,
        _ => RAM_CALM,
    }
}

/// Draws `MonitorModel` onto a `weather::Card`.
pub struct MonitorFace<'a>(pub &'a MonitorModel);

impl Paint for MonitorFace<'_> {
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
        if compact {
            pen.vertical(self.0)
        } else {
            pen.horizontal(self.0)
        }
    }

    fn caption(&self, _key: Key) -> String {
        format!(
            "{} · ↑ {} · ↓ {}",
            self.0.summary_header(),
            self.0.up_text,
            self.0.down_text
        )
    }
}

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

    fn text(&self, brush: LabelBrush, x: f32, middle: f32, opacity: f32) -> Result<()> {
        let y = (middle - brush.height / 2.0).round();
        label(self.gfx, self.root, brush, x.round(), y, opacity)
    }

    fn text_right(&self, brush: LabelBrush, right: f32, middle: f32, opacity: f32) -> Result<()> {
        let x = right - brush.width;
        self.text(brush, x, middle, opacity)
    }

    fn track_color(&self) -> Color {
        if self.light {
            rgba(0, 0, 0, 26)
        } else {
            rgba(255, 255, 255, 34)
        }
    }

    fn divider_color(&self) -> Color {
        if self.light {
            rgba(0, 0, 0, 22)
        } else {
            rgba(255, 255, 255, 26)
        }
    }

    fn idle_dot_color(&self) -> Color {
        if self.light {
            rgba(0, 0, 0, 56)
        } else {
            rgba(255, 255, 255, 64)
        }
    }

    fn bar(
        &self,
        x: f32,
        middle: f32,
        width: f32,
        height_u: f32,
        percent: Option<u8>,
        fill: Color,
    ) -> Result<()> {
        let c = &self.gfx.compositor;
        let height = self.px(height_u).max(2.0);
        let y = (middle - height / 2.0).round();
        let radius = height / 2.0;
        add_rounded_box(
            c,
            &self.layers,
            x,
            y,
            width,
            height,
            radius,
            self.track_color(),
            None,
        )?;
        if let Some(value) = percent
            && value > 0
        {
            let filled = (width * f32::from(value) / 100.0).max(height).min(width);
            add_rounded_box(c, &self.layers, x, y, filled, height, radius, fill, None)?;
        }
        Ok(())
    }

    fn dot(&self, x: f32, middle: f32, active: bool, color: Color) -> Result<()> {
        let side = self.px(3.8).max(3.0);
        let y = (middle - side / 2.0).round();
        let fill = if active { color } else { self.idle_dot_color() };
        add_rounded_box(
            &self.gfx.compositor,
            &self.layers,
            x,
            y,
            side,
            side,
            side / 2.0,
            fill,
            None,
        )
    }

    /// Bottom Dock layout (`4.4 * icon`, ~211u × 48u):
    /// Left: CPU & RAM bars + bold percentages.
    /// Hairline divider.
    /// Right: live upload/download indicators and throughput.
    fn horizontal(&self, model: &MonitorModel) -> Result<()> {
        let left = self.px(10.0);
        let bar_x = self.px(39.0);
        let bar_w = self.px(46.0);
        let pct_right = self.px(124.0);
        let row_y = [self.px(15.0), self.px(33.0)];

        // CPU row
        let cpu_tag = self.fitted("CPU", 9.0, true, self.px(26.0))?;
        self.text(cpu_tag, left, row_y[0], 0.62)?;
        self.bar(
            bar_x,
            row_y[0],
            bar_w,
            4.0,
            model.cpu,
            cpu_color(model.cpu.unwrap_or(0)),
        )?;
        let cpu_val = self.fitted(&format_percent(model.cpu), 11.0, true, self.px(35.0))?;
        self.text_right(cpu_val, pct_right, row_y[0], 1.0)?;

        // RAM row
        let ram_tag = self.fitted("RAM", 9.0, true, self.px(26.0))?;
        self.text(ram_tag, left, row_y[1], 0.62)?;
        self.bar(
            bar_x,
            row_y[1],
            bar_w,
            4.0,
            model.memory,
            ram_color(model.memory.unwrap_or(0)),
        )?;
        let ram_val = self.fitted(&format_percent(model.memory), 11.0, true, self.px(35.0))?;
        self.text_right(ram_val, pct_right, row_y[1], 1.0)?;

        // Short for lack of room: the processor and the memory only.
        if self.size.X < self.px(180.0) {
            return Ok(());
        }

        // Vertical hairline divider
        let divider_x = self.px(132.0);
        let divider_y = self.px(10.0);
        let divider_h = (self.size.Y - divider_y * 2.0).max(8.0);
        let divider_w = self.px(1.0).max(1.0);
        add_rounded_box(
            &self.gfx.compositor,
            &self.layers,
            divider_x,
            divider_y,
            divider_w,
            divider_h,
            divider_w / 2.0,
            self.divider_color(),
            None,
        )?;

        // Network rows (Upload / Download)
        let dot_x = self.px(139.0);
        let arrow_x = self.px(145.5);
        let right = (self.size.X - self.px(9.0)).max(arrow_x + self.px(20.0));
        let speed_room = (right - self.px(155.0)).max(self.px(30.0));

        self.dot(dot_x, row_y[0], model.up_active, NET_UP_ACTIVE)?;
        let up_arrow = self.fitted("↑", 9.0, true, self.px(9.0))?;
        self.text(up_arrow, arrow_x, row_y[0], 0.58)?;
        let up_val = self.fitted(&model.up_text, 9.5, false, speed_room)?;
        self.text_right(
            up_val,
            right,
            row_y[0],
            if model.up_active { 0.94 } else { 0.66 },
        )?;

        self.dot(dot_x, row_y[1], model.down_active, NET_DOWN_ACTIVE)?;
        let down_arrow = self.fitted("↓", 9.0, true, self.px(9.0))?;
        self.text(down_arrow, arrow_x, row_y[1], 0.58)?;
        let down_val = self.fitted(&model.down_text, 9.5, false, speed_room)?;
        self.text_right(
            down_val,
            right,
            row_y[1],
            if model.down_active { 0.94 } else { 0.66 },
        )?;

        Ok(())
    }

    /// Side Dock layout (`2.1 * icon`, ~48u × 101u): stacked CPU + RAM + network.
    fn vertical(&self, model: &MonitorModel) -> Result<()> {
        let inset = self.px(5.0);
        let right = self.size.X - inset;
        let width = (right - inset).max(8.0);

        // CPU block
        let cpu_tag = self.fitted("CPU", 7.8, true, self.px(18.0))?;
        self.text(cpu_tag, inset, self.px(13.0), 0.62)?;
        let cpu_val = self.fitted(&format_percent(model.cpu), 9.2, true, self.px(22.0))?;
        self.text_right(cpu_val, right, self.px(13.0), 1.0)?;
        self.bar(
            inset,
            self.px(24.0),
            width,
            3.5,
            model.cpu,
            cpu_color(model.cpu.unwrap_or(0)),
        )?;

        // RAM block
        let ram_tag = self.fitted("RAM", 7.8, true, self.px(18.0))?;
        self.text(ram_tag, inset, self.px(40.0), 0.62)?;
        let ram_val = self.fitted(&format_percent(model.memory), 9.2, true, self.px(22.0))?;
        self.text_right(ram_val, right, self.px(40.0), 1.0)?;
        self.bar(
            inset,
            self.px(51.0),
            width,
            3.5,
            model.memory,
            ram_color(model.memory.unwrap_or(0)),
        )?;

        // Horizontal hairline divider
        let div_h = self.px(1.0).max(1.0);
        add_rounded_box(
            &self.gfx.compositor,
            &self.layers,
            self.px(7.0),
            self.px(63.0),
            (self.size.X - self.px(14.0)).max(8.0),
            div_h,
            div_h / 2.0,
            self.divider_color(),
            None,
        )?;

        // Compact upload / download rows
        let up_line = format!("↑ {}", model.up_text);
        let up_brush = self.fitted(&up_line, 8.0, false, width)?;
        let up_x = (self.size.X - up_brush.width) / 2.0;
        self.text(
            up_brush,
            up_x,
            self.px(75.0),
            if model.up_active { 0.92 } else { 0.64 },
        )?;

        let down_line = format!("↓ {}", model.down_text);
        let down_brush = self.fitted(&down_line, 8.0, false, width)?;
        let down_x = (self.size.X - down_brush.width) / 2.0;
        self.text(
            down_brush,
            down_x,
            self.px(88.0),
            if model.down_active { 0.92 } else { 0.64 },
        )?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_formats_readings_and_respects_decimal_comma() {
        let reading = Reading {
            cpu: Some(23),
            memory: Some(65),
            down: Some(1024 * 1024 * 6 / 5),
            up: Some(200),
        };
        let en = MonitorModel::from_reading(reading, Language::En);
        assert_eq!(en.cpu, Some(23));
        assert_eq!(en.memory, Some(65));
        assert_eq!(en.down_text, "1.2 MB/s");
        assert!(en.down_active);
        assert_eq!(en.up_text, "0 KB/s");
        assert!(!en.up_active);
        assert_eq!(en.summary_header(), "CPU 23% · RAM 65%");

        let es = MonitorModel::from_reading(reading, Language::Es);
        assert_eq!(es.down_text, "1,2 MB/s");
    }

    #[test]
    fn model_handles_missing_first_sample_without_panicking() {
        let first = Reading {
            cpu: None,
            memory: Some(48),
            down: None,
            up: None,
        };
        let model = MonitorModel::from_reading(first, Language::En);
        assert_eq!(model.summary_header(), "CPU — · RAM 48%");
        assert_eq!(model.up_text, "—");
        assert_eq!(model.down_text, "—");
        assert!(!model.up_active && !model.down_active);
    }

    #[test]
    fn load_colors_escalate_from_calm_to_amber_to_red() {
        assert_eq!(cpu_color(20), CPU_CALM);
        assert_eq!(cpu_color(75), WARN_AMBER);
        assert_eq!(cpu_color(90), CRIT_RED);

        assert_eq!(ram_color(60), RAM_CALM);
        assert_eq!(ram_color(80), WARN_AMBER);
        assert_eq!(ram_color(92), CRIT_RED);
    }

    #[test]
    fn identical_formatted_readings_compare_equal_to_skip_redraws() {
        let a = MonitorModel::from_reading(
            Reading {
                cpu: Some(12),
                memory: Some(50),
                down: Some(100),
                up: Some(200),
            },
            Language::En,
        );
        let b = MonitorModel::from_reading(
            Reading {
                cpu: Some(12),
                memory: Some(50),
                down: Some(120),
                up: Some(250),
            },
            Language::En,
        );
        assert_eq!(a, b);
    }
}
