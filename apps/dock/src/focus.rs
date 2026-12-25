//! A stretch of concentration, then a short break: how long is left and what
//! it reads. It takes the place of the user's phrase in the menu bar, or in
//! the Dock without one (see `app::focus`). Nothing runs while there is none.

use std::time::{Duration, Instant};

use muelle_config::Language;

const MINUTE: Duration = Duration::from_secs(60);

/// The lengths offered, in minutes, each with the break it earns.
pub const LENGTHS: [(u32, u32); 2] = [(25, 5), (50, 10)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Focus,
    Break,
}

/// What the clock reaching the end of a phase means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// The work is done: the break starts.
    Focus,
    /// The break is over, or both went by while the computer slept.
    All,
}

#[derive(Clone, Copy, Debug)]
pub struct Session {
    phase: Phase,
    ends: Instant,
    rest: Duration,
}

impl Session {
    pub fn new((minutes, rest): (u32, u32), now: Instant) -> Self {
        Self {
            phase: Phase::Focus,
            ends: now + MINUTE * minutes,
            rest: MINUTE * rest,
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Moves on to the break once the work is done. After `Ended::All` the
    /// session is over.
    pub fn advance(&mut self, now: Instant) -> Option<Ended> {
        if now < self.ends {
            return None;
        }
        if self.phase == Phase::Break || now >= self.ends + self.rest {
            return Some(Ended::All);
        }
        self.phase = Phase::Break;
        self.ends += self.rest;
        Some(Ended::Focus)
    }

    /// The minutes left, the one under way included.
    fn minutes(&self, now: Instant) -> u64 {
        let left = self.ends.saturating_duration_since(now);
        left.as_millis().div_ceil(MINUTE.as_millis()) as u64
    }

    /// How long what it reads stays true, in milliseconds: a wake-up a
    /// minute.
    pub fn next_change(&self, now: Instant) -> u32 {
        let left = self.ends.saturating_duration_since(now);
        let whole = self.minutes(now).saturating_sub(1) as u32;
        // A little past the change, so the minute has already gone by.
        left.saturating_sub(MINUTE * whole).as_millis() as u32 + 20
    }

    pub fn label(&self, now: Instant) -> String {
        let texts = texts();
        let name = match self.phase {
            Phase::Focus => texts.focus,
            Phase::Break => texts.rest,
        };
        format!("{name} · {}", minutes(self.minutes(now)))
    }
}

/// "25 min" in the user's language.
pub fn minutes(count: u64) -> String {
    texts().minutes.replace("{}", &count.to_string())
}

pub struct Texts {
    pub focus: &'static str,
    pub rest: &'static str,
    minutes: &'static str,
    pub stop: &'static str,
}

pub fn texts() -> Texts {
    of(crate::strings::language())
}

fn of(language: Language) -> Texts {
    let (focus, rest, minutes, stop) = match language {
        Language::Ar => ("تركيز", "استراحة", "{} د", "إنهاء"),
        Language::Bn => ("মনোযোগ", "বিরতি", "{} মিনিট", "শেষ করুন"),
        Language::De => ("Fokus", "Pause", "{} Min.", "Beenden"),
        Language::Es => ("Concentración", "Descanso", "{} min", "Terminar"),
        Language::Fa => ("تمرکز", "استراحت", "{} دقیقه", "پایان"),
        Language::Fr => ("Concentration", "Pause", "{} min", "Terminer"),
        Language::Hi => ("एकाग्रता", "विराम", "{} मिनट", "समाप्त करें"),
        Language::Ko => ("집중", "휴식", "{}분", "끝내기"),
        Language::Pt => ("Foco", "Pausa", "{} min", "Encerrar"),
        Language::Ru => ("Концентрация", "Перерыв", "{} мин", "Завершить"),
        Language::Tr => ("Odaklanma", "Mola", "{} dk", "Bitir"),
        Language::Zh => ("专注", "休息", "{} 分钟", "结束"),
        Language::ZhTw => ("專注", "休息", "{} 分鐘", "結束"),
        Language::En | Language::Auto => ("Focus", "Break", "{} min", "End"),
    };
    Texts {
        focus,
        rest,
        minutes,
        stop,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_then_a_break_then_nothing() {
        let start = Instant::now();
        let mut session = Session::new(LENGTHS[0], start);
        assert_eq!(session.minutes(start), 25);
        assert_eq!(session.advance(start + MINUTE * 24), None);
        assert_eq!(session.minutes(start + MINUTE * 24), 1);
        let done = start + MINUTE * 25;
        assert_eq!(session.advance(done), Some(Ended::Focus));
        assert_eq!((session.phase(), session.minutes(done)), (Phase::Break, 5));
        assert_eq!(session.advance(done), None);
        assert_eq!(session.advance(done + MINUTE * 5), Some(Ended::All));
    }

    #[test]
    fn a_session_slept_through_ends_without_a_late_break() {
        let start = Instant::now();
        let mut session = Session::new(LENGTHS[1], start);
        assert_eq!(session.advance(start + MINUTE * 600), Some(Ended::All));
    }

    #[test]
    fn it_wakes_once_a_minute_and_reads_a_new_one_each_time() {
        let start = Instant::now();
        let mut session = Session::new(LENGTHS[0], start);
        let (mut now, mut read) = (start, vec![session.minutes(start)]);
        while session.advance(now).is_none() {
            now += Duration::from_millis(u64::from(session.next_change(now)));
            read.push(session.minutes(now));
        }
        assert_eq!(read, (0..=25).rev().collect::<Vec<_>>());
    }

    #[test]
    fn every_language_says_how_many_minutes() {
        use Language::*;
        for language in [
            Es, En, Fr, De, Zh, ZhTw, Hi, Ar, Bn, Pt, Ru, Ko, Fa, Tr, Auto,
        ] {
            let texts = of(language);
            assert!(texts.minutes.contains("{}"), "{language:?}");
            assert!(![texts.focus, texts.rest, texts.stop].contains(&""));
        }
    }
}
