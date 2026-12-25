//! The user's own phrases (issue #320), in the menu bar and in a Dock card:
//! which one shows now, and when the next one follows.

use muelle_config::{Config, QuoteChange};
use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::menubar::days_from_civil;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Quotes {
    pub list: Vec<String>,
    change: QuoteChange,
    offset: u8,
}

impl Quotes {
    pub fn new(config: &Config) -> Self {
        Self {
            list: config.quotes.clone(),
            change: config.quote_change,
            offset: config.quote_offset,
        }
    }

    /// The menu bar's phrases: none while they are off there.
    pub fn in_menu_bar(config: &Config) -> Self {
        if config.menu_bar_quote {
            Self::new(config)
        } else {
            Self::default()
        }
    }

    /// The place in the list of the phrase that shows now.
    pub fn current(&self) -> usize {
        place(self.list.len(), self.offset, period(self.change))
    }

    pub fn text(&self) -> Option<&str> {
        self.list.get(self.current()).map(String::as_str)
    }

    /// The offset that makes the phrase at `index` show now.
    pub fn offset_for(&self, index: usize) -> u8 {
        offset_at(self.list.len(), index, period(self.change))
    }
}

/// `Quotes::text` without copying the list, for the Dock's every frame.
pub fn showing(config: &Config) -> Option<&str> {
    let current = place(
        config.quotes.len(),
        config.quote_offset,
        period(config.quote_change),
    );
    config.quotes.get(current).map(String::as_str)
}

/// How long the phrase that shows now stays, in milliseconds; `None` when it
/// does not change by itself.
pub fn time_left(config: &Config) -> Option<u32> {
    if config.quotes.len() < 2 {
        return None;
    }
    // SAFETY: Returns the current local time by value.
    let now = unsafe { GetLocalTime() };
    let hour = 3_600_000
        - (u32::from(now.wMinute) * 60 + u32::from(now.wSecond)) * 1000
        - u32::from(now.wMilliseconds);
    // A little past the change, so the clock already reads the new hour.
    match config.quote_change {
        QuoteChange::Never => None,
        QuoteChange::Hourly => Some(hour + 50),
        QuoteChange::Daily => Some(hour + (23 - u32::from(now.wHour)) * 3_600_000 + 50),
    }
}

fn place(count: usize, offset: u8, period: usize) -> usize {
    (period + usize::from(offset)) % count.max(1)
}

fn offset_at(count: usize, index: usize, period: usize) -> u8 {
    let count = count.max(1);
    ((index + count - period % count) % count) as u8
}

/// The hours or days gone by, in local time.
fn period(change: QuoteChange) -> usize {
    if change == QuoteChange::Never {
        return 0;
    }
    // SAFETY: Returns the current local time by value.
    let now = unsafe { GetLocalTime() };
    let days = days_from_civil(
        i64::from(now.wYear),
        u32::from(now.wMonth),
        u32::from(now.wDay),
    );
    let days = usize::try_from(days).unwrap_or_default();
    match change {
        QuoteChange::Hourly => days * 24 + usize::from(now.wHour),
        _ => days,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(change: QuoteChange, offset: u8) -> Config {
        Config {
            menu_bar_quote: true,
            quotes: ["one", "two", "three"].map(str::to_owned).to_vec(),
            quote_change: change,
            quote_offset: offset,
            ..Config::default()
        }
    }

    #[test]
    fn the_chosen_quote_shows_now_and_the_next_follows_it() {
        for period in 20_000..20_004 {
            for index in 0..3 {
                let offset = offset_at(3, index, period);
                assert_eq!(place(3, offset, period), index);
                assert_eq!(place(3, offset, period + 1), (index + 1) % 3);
            }
        }
    }

    #[test]
    fn a_fixed_quote_stays_and_the_bar_shows_none_while_off() {
        let mut fixed = config(QuoteChange::Never, 2);
        assert_eq!(Quotes::in_menu_bar(&fixed).text(), Some("three"));
        assert_eq!(showing(&fixed), Some("three"));
        // A shorter list than when it was chosen still shows one of them.
        fixed.quotes.truncate(2);
        assert_eq!(showing(&fixed), Some("one"));
        fixed.menu_bar_quote = false;
        assert_eq!(Quotes::in_menu_bar(&fixed).text(), None);
        fixed.quotes.clear();
        assert_eq!(showing(&fixed), None);
    }

    #[test]
    fn only_quotes_that_change_wake_the_dock_and_never_later_than_their_period() {
        assert_eq!(time_left(&config(QuoteChange::Never, 0)), None);
        let hourly = time_left(&config(QuoteChange::Hourly, 0));
        assert!(hourly.is_some_and(|ms| ms <= 3_600_050));
        let daily = time_left(&config(QuoteChange::Daily, 0));
        assert!(daily.is_some_and(|ms| ms <= 24 * 3_600_000 + 50));
        let mut alone = config(QuoteChange::Hourly, 0);
        alone.quotes.truncate(1);
        assert_eq!(time_left(&alone), None);
    }
}
