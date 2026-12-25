//! The event acts (a limit reset, the charger, the network...) and their
//! choreography, in seconds and cells, independent of the screen.
use super::art::{Emote, Face};

/// Why the crab comes out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    /// An AI plan's limit reset: back to 0 %.
    Fresh,
    /// It passed 90 %.
    Nervous,
    /// It reached 100 %.
    Exhausted,
    /// The charger was plugged in.
    Charging,
    /// The charger was unplugged: back on battery.
    Unplugged,
    /// Energy saver started.
    Sleepy,
    /// The battery fell to 20 % or 10 % on battery power.
    BatteryLow,
    /// The battery is full while charging: it can be unplugged.
    BatteryFull,
    /// The network has been lost for a few seconds.
    Offline,
    /// The network is back after being lost.
    Online,
    /// The first time Muelle is seen today: it crosses the dock and waves.
    Greeting,
    /// The recycle bin was emptied.
    Tidy,
    /// Muelle was updated: the first start of a new version.
    Updated,
    /// A long stretch of work without a pause: time for a break.
    Rest,
}

impl Act {
    #[cfg(test)]
    pub const ALL: [Self; 14] = [
        Self::Fresh,
        Self::Nervous,
        Self::Exhausted,
        Self::Charging,
        Self::Unplugged,
        Self::Sleepy,
        Self::BatteryLow,
        Self::BatteryFull,
        Self::Offline,
        Self::Online,
        Self::Greeting,
        Self::Tidy,
        Self::Updated,
        Self::Rest,
    ];
}

/// One act, in seconds and cells, independent of the screen.
pub(super) struct Script {
    pub(super) seconds: f32,
    /// (time, x) of the crab's left edge, in pixels from the window's left.
    pub(super) path: Vec<(f32, f32)>,
    /// (start, height in cells) of each hop, 0.45 s long.
    pub(super) hops: Vec<(f32, f32)>,
    /// Trembling, from..to.
    pub(super) shake: Option<(f32, f32)>,
    /// From each time on, this face.
    pub(super) faces: Vec<(f32, Face)>,
    /// Intervals in which the legs step.
    pub(super) walking: Vec<(f32, f32)>,
    /// The emote and when it shows.
    pub(super) emote: Option<(Emote, f32, f32)>,
}

pub(super) const POP: f32 = 0.28;

pub(super) const STEP_FPS: f32 = 8.0;

pub(super) const HOP: f32 = 0.45;

impl Script {
    pub(super) fn new(act: Act, width: f32, crab: f32) -> Self {
        // Under the island the crab stands still, centred.
        let centre = (width - crab) / 2.0;
        match act {
            Act::Fresh => Self {
                seconds: 3.0,
                path: vec![(0.0, centre)],
                hops: vec![(0.35, 5.0), (0.85, 4.0), (1.55, 6.0)],
                shake: None,
                faces: vec![(0.0, Face::Happy), (1.5, Face::Love)],
                walking: Vec::new(),
                emote: Some((Emote::Heart, 1.5, 2.65)),
            },
            Act::Nervous => Self {
                seconds: 2.8,
                path: vec![(0.0, centre)],
                hops: Vec::new(),
                shake: Some((0.35, 2.2)),
                faces: vec![(0.0, Face::Neutral), (0.35, Face::Sad)],
                walking: Vec::new(),
                emote: Some((Emote::Drop, 0.4, 2.4)),
            },
            Act::Exhausted => Self {
                seconds: 3.6,
                path: vec![(0.0, centre)],
                hops: vec![(0.3, 2.0)],
                shake: None,
                faces: vec![(0.0, Face::Sad), (1.0, Face::Sleep)],
                walking: Vec::new(),
                emote: Some((Emote::Sleep, 1.1, 3.25)),
            },
            // Scurries in from the left, stops halfway for a happy hop, and
            // runs off to the right.
            Act::Charging => {
                let middle = width * 0.55 - crab / 2.0;
                Self {
                    seconds: 4.6,
                    path: vec![
                        (0.0, 0.0),
                        (1.9, middle),
                        (2.9, middle),
                        (4.6, width - crab),
                    ],
                    hops: vec![(2.0, 6.0), (3.0, 3.0)],
                    shake: None,
                    faces: vec![(0.0, Face::Happy), (2.0, Face::Love), (2.9, Face::Happy)],
                    walking: vec![(0.0, 1.9), (2.9, 4.6)],
                    emote: Some((Emote::Heart, 2.05, 3.0)),
                }
            }
            Act::Unplugged => Self {
                seconds: 3.2,
                path: vec![(0.0, centre)],
                hops: vec![(0.4, 2.0)],
                shake: None,
                faces: vec![(0.0, Face::Neutral), (0.8, Face::Sad), (2.0, Face::Neutral)],
                walking: Vec::new(),
                emote: Some((Emote::Drop, 0.85, 2.2)),
            },
            // Trembles under the battery, a drop of sweat.
            Act::BatteryLow => Self {
                seconds: 2.6,
                path: vec![(0.0, centre)],
                hops: Vec::new(),
                shake: Some((0.35, 2.0)),
                faces: vec![(0.0, Face::Neutral), (0.3, Face::Sad)],
                walking: Vec::new(),
                emote: Some((Emote::Drop, 0.4, 2.2)),
            },
            // Two happy hops under the battery, then a heart.
            Act::BatteryFull => Self {
                seconds: 2.6,
                path: vec![(0.0, centre)],
                hops: vec![(0.3, 4.0), (0.8, 5.0)],
                shake: None,
                faces: vec![(0.0, Face::Happy), (1.25, Face::Love)],
                walking: Vec::new(),
                emote: Some((Emote::Heart, 1.3, 2.3)),
            },
            // Under the network icon: a small start, sad, a drop.
            Act::Offline => Self {
                seconds: 3.0,
                path: vec![(0.0, centre)],
                hops: vec![(0.35, 2.0)],
                shake: None,
                faces: vec![(0.0, Face::Neutral), (0.7, Face::Sad), (2.3, Face::Neutral)],
                walking: Vec::new(),
                emote: Some((Emote::Drop, 0.75, 2.1)),
            },
            // Relief: two hops, happy.
            Act::Online => Self {
                seconds: 2.4,
                path: vec![(0.0, centre)],
                hops: vec![(0.3, 4.0), (0.8, 3.0)],
                shake: None,
                faces: vec![(0.0, Face::Happy)],
                walking: Vec::new(),
                emote: Some((Emote::Heart, 1.0, 2.0)),
            },
            // Walks in from the left, stops in the middle to wave with two
            // hops and a heart, and walks on out to the right.
            Act::Greeting => {
                let middle = width * 0.45 - crab / 2.0;
                Self {
                    seconds: 5.0,
                    path: vec![
                        (0.0, 0.0),
                        (1.8, middle),
                        (3.2, middle),
                        (5.0, width - crab),
                    ],
                    hops: vec![(1.9, 4.0), (2.45, 4.0)],
                    shake: None,
                    faces: vec![(0.0, Face::Happy), (1.9, Face::Love), (3.2, Face::Happy)],
                    walking: vec![(0.0, 1.8), (3.2, 5.0)],
                    emote: Some((Emote::Heart, 2.0, 3.1)),
                }
            }
            // On the recycle bin: one proud hop and a heart.
            Act::Tidy => Self {
                seconds: 2.4,
                path: vec![(0.0, centre)],
                hops: vec![(0.3, 5.0)],
                shake: None,
                faces: vec![(0.0, Face::Happy), (0.8, Face::Love)],
                walking: Vec::new(),
                emote: Some((Emote::Heart, 0.85, 2.0)),
            },
            // Three hops, higher each time, in the middle of the dock.
            Act::Updated => Self {
                seconds: 3.2,
                path: vec![(0.0, centre)],
                hops: vec![(0.3, 5.0), (0.75, 6.0), (1.25, 7.0)],
                shake: None,
                faces: vec![(0.0, Face::Happy), (1.8, Face::Love)],
                walking: Vec::new(),
                emote: Some((Emote::Heart, 1.8, 2.9)),
            },
            // Walks in slowly from the right, yawns and dozes off: a hint
            // to rest too.
            Act::Rest => {
                let rest = width * 0.55 - crab / 2.0;
                Self {
                    seconds: 5.0,
                    path: vec![(0.0, width - crab), (2.4, rest), (5.0, rest)],
                    hops: Vec::new(),
                    shake: None,
                    faces: vec![(0.0, Face::Neutral), (2.5, Face::Sleep)],
                    walking: vec![(0.0, 2.4)],
                    emote: Some((Emote::Sleep, 2.7, 4.7)),
                }
            }
            // Shuffles in slowly from the right, stops and falls asleep.
            Act::Sleepy => {
                let rest = width * 0.62 - crab / 2.0;
                Self {
                    seconds: 5.4,
                    path: vec![(0.0, width - crab), (2.6, rest), (5.4, rest)],
                    hops: Vec::new(),
                    shake: None,
                    faces: vec![(0.0, Face::Neutral), (2.7, Face::Sleep)],
                    walking: vec![(0.0, 2.6)],
                    emote: Some((Emote::Sleep, 2.9, 5.1)),
                }
            }
        }
    }

    /// The crab's left edge at `t`.
    pub(super) fn x_at(&self, t: f32) -> f32 {
        let Some(first) = self.path.first() else {
            return 0.0;
        };
        let mut previous = *first;
        for &(time, x) in &self.path {
            if t <= time {
                let span = (time - previous.0).max(f32::EPSILON);
                let progress = ((t - previous.0) / span).clamp(0.0, 1.0);
                return previous.1 + (x - previous.1) * progress;
            }
            previous = (time, x);
        }
        previous.1
    }

    pub(super) fn face_at(&self, t: f32) -> Face {
        self.faces
            .iter()
            .rev()
            .find(|(from, _)| t >= *from)
            .map_or(Face::Neutral, |(_, face)| *face)
    }

    pub(super) fn step_at(&self, t: f32) -> bool {
        self.walking
            .iter()
            .any(|(from, to)| t >= *from && t < *to && ((t - from) * STEP_FPS) as u32 % 2 == 1)
    }
}
