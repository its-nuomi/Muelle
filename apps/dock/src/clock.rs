//! The time and date in the Dock (issue #159): a card beside the weather,
//! in the same retained window (`weather::Card`). The app redraws it once a
//! minute, on the minute (`app/clock.rs`).
use crate::{
    gfx::Gfx,
    weather::{Face as Paint, Key, glass_tile, label},
};
use anyhow::Result;
use muelle_shell::system;
use windows::{UI::Composition::ContainerVisual, core::w};
use windows_numerics::Vector2;

/// The smallest letter of a side Dock's date, on a card 48 units wide.
const SMALLEST: f32 = 9.0;

/// The clock as it reads now.
pub struct Face {
    time: String,
    marker: String,
    /// "Mar, 8 dic." beside the weather; "8 dic." on a narrow side Dock.
    date: String,
    /// What a screen reader reads with the time: the full date.
    long_date: String,
}

impl Face {
    pub fn now(compact: bool) -> Self {
        let lines = system::clock_lines(if compact {
            w!("d MMM")
        } else {
            w!("ddd, d MMM")
        });
        Self {
            time: lines.time,
            marker: lines.marker,
            // "ma., 8 dic." reads as "Ma, 8 dic": abbreviations need no dots
            // on a line of their own.
            date: lines.date.replace('.', ""),
            long_date: system::long_date(),
        }
    }
}

/// The font that brings a line `width` wide at `font` into `room`; `None` if
/// it fits as it is.
fn smaller_font(font: f32, width: f32, room: f32) -> Option<f32> {
    (width > room).then(|| (font * room / width).max(SMALLEST))
}

impl Paint for Face {
    fn paint(&self, gfx: &Gfx, key: Key, root: &ContainerVisual, size: Vector2) -> Result<()> {
        let (width, height) = (size.X, size.Y);
        let ink = glass_tile(gfx, key, root, size)?;

        let compact = key.placement.compact;
        let u = if compact { width } else { height } / 48.0;
        let room = (width - 8.0 * u).max(1.0);
        let fit = |text: &str, font: f32, bold: bool| {
            gfx.text_brush_fitted(text, u, font, bold, ink, room)
        };
        let time = fit(&self.time, if compact { 15.0 } else { 21.0 }, true)?;
        // Under the time on a side Dock, each line has the card's whole width:
        // as large as fits it, up to nearly the time's size (issue #331). A
        // long month ("30 sept") gets smaller letters instead of an ellipsis.
        let line = |text: &str, wide: f32, narrow: f32| {
            if !compact {
                return fit(text, wide, false);
            }
            let room = (width - 4.0 * u).max(1.0);
            let drawn = gfx.text_brush_sized(text, u, narrow, false, ink)?;
            match smaller_font(narrow, drawn.width, room) {
                None => Ok(drawn),
                Some(font) => gfx.text_brush_fitted(text, u, font, false, ink, room),
            }
        };
        let marker = (!self.marker.is_empty())
            .then(|| line(&self.marker, 10.0, 12.0))
            .transpose()?;
        let date = line(&self.date, 11.0, 13.0)?;
        let gap = 1.0 * u;
        if compact {
            // Stacked and centred: time, then the marker, then the date.
            let lines = [Some(&time), marker.as_ref(), Some(&date)];
            let total: f32 = lines.iter().flatten().map(|line| line.height).sum::<f32>()
                + gap * (lines.iter().flatten().count() - 1) as f32;
            let mut y = ((height - total) / 2.0).max(0.0);
            for (line, opacity) in [(Some(time), 1.0), (marker, 0.9), (Some(date), 0.9)] {
                if let Some(line) = line {
                    let (x, h) = (((width - line.width) / 2.0).max(0.0), line.height);
                    label(gfx, root, line, x, y, opacity)?;
                    y += h + gap;
                }
            }
        } else {
            // The time, with a small marker after it, over the date.
            let marker_width = marker.as_ref().map_or(0.0, |m| m.width + 2.0 * u);
            let total = time.height + gap + date.height;
            let top = ((height - total) / 2.0).max(0.0);
            let x = ((width - time.width - marker_width) / 2.0).max(0.0);
            let date_y = top + time.height + gap;
            let date_x = ((width - date.width) / 2.0).max(0.0);
            let (time_width, time_height) = (time.width, time.height);
            label(gfx, root, time, x, top, 1.0)?;
            if let Some(marker) = marker {
                // On the time's baseline, near enough: its lower part.
                let y = top + time_height - marker.height - 2.0 * u;
                label(gfx, root, marker, x + time_width + 2.0 * u, y, 0.8)?;
            }
            label(gfx, root, date, date_x, date_y, 0.78)?;
        }
        Ok(())
    }

    fn caption(&self, _key: Key) -> String {
        if self.marker.is_empty() {
            format!("{}, {}", self.time, self.long_date)
        } else {
            format!("{} {}, {}", self.time, self.marker, self.long_date)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Face, SMALLEST, smaller_font};
    use crate::{
        appearance::{Look, Material},
        gfx::Gfx,
        weather::{Card, Key, Placement},
    };
    use anyhow::Result;
    use windows::Win32::{
        Foundation::RECT,
        System::WinRT::{
            CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions,
        },
    };

    #[test]
    fn a_long_line_gets_smaller_letters_down_to_a_readable_size() {
        assert_eq!(smaller_font(13.0, 40.0, 44.0), None);
        assert_eq!(smaller_font(13.0, 52.0, 44.0), Some(11.0));
        assert_eq!(smaller_font(13.0, 200.0, 44.0), Some(SMALLEST));
    }

    /// Draws the clocks (wide, narrow, and narrow with a 12-hour marker and a
    /// long month; dark and light) at the top left of the screen; with `MUELLE_CLOCK_SHOT` set they stay a moment
    /// to be captured.
    #[test]
    #[ignore = "native: draws on screen"]
    fn native_clock_cards_draw_the_time_and_date() -> Result<()> {
        let _queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            })?
        };
        let gfx = Gfx::new()?;
        let scale = 1.5;

        let mut cards = Vec::new();
        let mut x = 40;
        for light in [false, true] {
            for (compact, long) in [(false, false), (true, false), (true, true)] {
                let (width, height) = if compact { (48.0, 72.0) } else { (105.6, 48.0) };
                let bounds = RECT {
                    left: x,
                    top: 40,
                    right: x + (width * scale) as i32,
                    bottom: 40 + (height * scale) as i32,
                };
                x = bounds.right + 20;
                let key = Key {
                    placement: Placement { bounds, compact },
                    screen: RECT {
                        left: 0,
                        top: 0,
                        right: 4000,
                        bottom: 4000,
                    },
                    look: Look {
                        material: Material::Standard,
                        light,
                        glass: crate::appearance::Glass::Blurred,
                    },
                    scale,
                    revision: 0,
                    language: muelle_config::Language::Es,
                    temperature_unit: Default::default(),
                    style: Default::default(),
                };
                let mut face = Face::now(compact);
                if long {
                    face.time = "12:48".into();
                    face.marker = "p. m.".into();
                    face.date = "30 sept".into();
                }
                assert!(!face.time.is_empty() && !face.date.is_empty());
                cards.push(Card::new(&gfx, key, &face)?);
            }
        }
        if std::env::var_os("MUELLE_CLOCK_SHOT").is_some() {
            use windows::Win32::UI::WindowsAndMessaging::{
                DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
            };
            // The compositor commits on this thread's messages.
            let until = std::time::Instant::now() + std::time::Duration::from_secs(4);
            while std::time::Instant::now() < until {
                let mut msg = MSG::default();
                // SAFETY: Pumps this thread's own queue.
                unsafe {
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&msg);
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(16));
            }
        }
        drop(cards);
        Ok(())
    }
}
