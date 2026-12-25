//! The mascot's daily postcard: once a day it comes back from somewhere with
//! an envelope, and a click on it opens the card (see `window`). Which card,
//! and which have already come, is decided here; nothing polls or connects.

use std::{collections::BTreeMap, fs, path::PathBuf};

use anyhow::{Context, Result};
use muelle_config::MascotCharacter;
use muelle_shell::icons::IconImage;
use serde::{Deserialize, Serialize};

pub mod album;
pub mod sheet;
pub mod strings;
pub mod window;

macro_rules! scenes {
    ($($scene:ident $file:literal,)*) => {
        /// Where a card comes from. To add one: a 112 x 84 PNG in
        /// `assets/postcards` without the mascot, a line here, its texts in
        /// every file of `strings`, and its place in `COMMON` or `RARE`.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Scene { $($scene,)* }

        impl Scene {
            pub const ALL: &[Self] = &[$(Self::$scene,)*];

            /// Its file's name, which is also how it is remembered.
            pub fn name(self) -> &'static str {
                match self { $(Self::$scene => $file,)* }
            }

            fn png(self) -> &'static [u8] {
                match self {
                    $(Self::$scene => include_bytes!(
                        concat!("../../../assets/postcards/", $file, ".png")
                    ),)*
                }
            }
        }
    };
}

scenes! {
    MachuPicchu "machu-picchu",
    Beach "beach",
    MountFuji "mount-fuji",
    Pyramids "pyramids",
    NorthernLights "northern-lights",
    Lighthouse "lighthouse",
    HotSpring "hot-spring",
    Paris "paris",
    Moon "moon",
    UnderTheSea "under-the-sea",
    RecycleBin "recycle-bin",
    Christmas "christmas",
    NewYear "new-year",
    GreatWall "great-wall",
    Venice "venice",
    Santorini "santorini",
    Amazon "amazon",
    Safari "safari",
    NewYork "new-york",
    Tulips "tulips",
    SnowyCabin "snowy-cabin",
    London "london",
    TajMahal "taj-mahal",
    Petra "petra",
    Rio "rio",
    Kyoto "kyoto",
    GrandCanyon "grand-canyon",
    Cappadocia "cappadocia",
    EasterIsland "easter-island",
    Atlantis "atlantis",
    Mars "mars",
    CandyLand "candy-land",
    Dinosaurs "dinosaurs",
    InsidePc "inside-pc",
    TheCloud "the-cloud",
    LostSocks "lost-socks",
    TheFridge "the-fridge",
    RetroGame "retro-game",
    CatPlanet "cat-planet",
    HauntedHouse "haunted-house",
    CoffeeCup "coffee-cup",
    Monday "monday",
    GpuFarm "gpu-farm",
    AiKeynote "ai-keynote",
    Hallucination "hallucination",
    FridayDeploy "friday-deploy",
    Localhost "localhost",
    InfiniteLoop "infinite-loop",
    LegacyCode "legacy-code",
    ContextWindow "context-window",
}

const COMMON: &[Scene] = &[
    Scene::MachuPicchu,
    Scene::Beach,
    Scene::MountFuji,
    Scene::Pyramids,
    Scene::NorthernLights,
    Scene::Lighthouse,
    Scene::HotSpring,
    Scene::Paris,
    Scene::GreatWall,
    Scene::Venice,
    Scene::Santorini,
    Scene::Amazon,
    Scene::Safari,
    Scene::NewYork,
    Scene::Tulips,
    Scene::SnowyCabin,
    Scene::London,
    Scene::TajMahal,
    Scene::Petra,
    Scene::Rio,
    Scene::Kyoto,
    Scene::GrandCanyon,
    Scene::Cappadocia,
    Scene::EasterIsland,
    Scene::TheCloud,
    Scene::LostSocks,
    Scene::TheFridge,
    Scene::RetroGame,
    Scene::CatPlanet,
    Scene::HauntedHouse,
    Scene::CoffeeCup,
    Scene::Monday,
    Scene::GpuFarm,
    Scene::AiKeynote,
    Scene::Hallucination,
    Scene::FridayDeploy,
    Scene::Localhost,
    Scene::InfiniteLoop,
    Scene::LegacyCode,
    Scene::ContextWindow,
];
const RARE: &[Scene] = &[
    Scene::Moon,
    Scene::UnderTheSea,
    Scene::RecycleBin,
    Scene::Atlantis,
    Scene::Mars,
    Scene::CandyLand,
    Scene::Dinosaurs,
    Scene::InsidePc,
];
/// One day in this many brings a rare card.
const RARE_EVERY: u64 = 7;

impl Scene {
    pub fn image(self) -> Result<IconImage> {
        decode(self.png())
    }
}

fn decode(png: &[u8]) -> Result<IconImage> {
    crate::assets::decode_png(png).context("postal ilegible")
}

/// A day's card: the scene, and which of the mascot's notes goes with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card {
    pub scene: Scene,
    note: usize,
    /// The day it came: year, month and day.
    pub date: (i32, u32, u32),
}

impl Card {
    pub fn text(self) -> (&'static str, &'static str) {
        strings::text().scenes[self.scene as usize]
    }

    pub fn note(self, character: MascotCharacter) -> &'static str {
        let notes = &strings::text().notes[strings::character(character)];
        notes[self.note % notes.len()]
    }
}

/// `%LOCALAPPDATA%\Muelle\postcards.json`: the day the last card was opened,
/// how many times each has come, and the last day it did.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Mailbox {
    opened: Option<String>,
    received: BTreeMap<String, u32>,
    days: BTreeMap<String, String>,
}

impl Mailbox {
    fn path() -> Option<PathBuf> {
        Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Muelle\\postcards.json"))
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(|path| fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path().context("sin LOCALAPPDATA")?;
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        Ok(fs::write(path, serde_json::to_vec(self)?)?)
    }

    /// Whether the card of `today` (`YYYY-MM-DD`) is still unopened.
    pub fn waiting(&self, today: &str) -> bool {
        self.opened.as_deref() != Some(today)
    }

    /// The card of `today`, the same all day until it is opened: one of those
    /// that have come the fewest times, so none repeats before the rest.
    pub fn card(&self, today: &str) -> Card {
        let draw = scramble(today);
        let scene = match today.get(5..) {
            Some("12-24" | "12-25") => Scene::Christmas,
            Some("12-31" | "01-01") => Scene::NewYear,
            _ => {
                let pool = if draw.is_multiple_of(RARE_EVERY) {
                    RARE
                } else {
                    COMMON
                };
                let times = |scene: &Scene| self.received.get(scene.name()).copied();
                let fewest = pool.iter().map(times).min().flatten();
                let left = || pool.iter().filter(|scene| times(scene) == fewest);
                let at = (draw >> 16) as usize % left().count().max(1);
                left().nth(at).copied().unwrap_or(Scene::MachuPicchu)
            }
        };
        card_of(scene, today)
    }

    /// The card of `scene`, as it came the last time.
    pub fn received(&self, scene: Scene) -> Option<Card> {
        Some(card_of(scene, self.days.get(scene.name())?))
    }

    /// Notes that the card of `today` was opened.
    pub fn open(&mut self, today: &str, card: Card) {
        self.opened = Some(today.to_owned());
        *self
            .received
            .entry(card.scene.name().to_owned())
            .or_default() += 1;
        let day = today.to_owned();
        self.days.insert(card.scene.name().to_owned(), day);
    }
}

/// The card that brings `scene` on `day` (`YYYY-MM-DD`).
fn card_of(scene: Scene, day: &str) -> Card {
    let mut parts = day.split('-').map(|part| part.parse::<u32>().ok());
    let mut part = || parts.next().flatten().unwrap_or(1);
    Card {
        scene,
        note: (scramble(day) >> 8) as usize,
        date: (part() as i32, part(), part()),
    }
}

/// FNV-1a, finished so that consecutive days differ in every bit.
fn scramble(day: &str) -> u64 {
    let mut hash = day.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    hash = (hash ^ (hash >> 33)).wrapping_mul(0xff51_afd7_ed55_8ccd);
    hash ^ (hash >> 33)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn days() -> impl Iterator<Item = String> {
        (2..12).flat_map(|month| (1..29).map(move |day| format!("2027-{month:02}-{day:02}")))
    }

    #[test]
    fn every_card_comes_before_any_repeats_and_rare_ones_are_rare() {
        let mut mailbox = Mailbox::default();
        let mut rare = 0;
        for day in days() {
            assert!(mailbox.waiting(&day));
            let card = mailbox.card(&day);
            assert_eq!(card, mailbox.card(&day), "it changed before it was opened");
            rare += usize::from(RARE.contains(&card.scene));
            mailbox.open(&day, card);
            assert!(!mailbox.waiting(&day));
            for pool in [COMMON, RARE] {
                let times = |scene: &Scene| {
                    let came = mailbox.received.get(scene.name());
                    came.copied().unwrap_or_default()
                };
                let most = pool.iter().map(times).max().unwrap_or_default();
                let fewest = pool.iter().map(times).min().unwrap_or_default();
                assert!(most - fewest <= 1, "{day}: {:?}", mailbox.received);
            }
        }
        assert!((20..=60).contains(&rare), "{rare} of 280");
    }

    #[test]
    fn the_holidays_bring_their_own_cards_and_no_other_day_does() {
        let mailbox = Mailbox::default();
        for (day, scene) in [
            ("2026-12-24", Scene::Christmas),
            ("2026-12-25", Scene::Christmas),
            ("2026-12-31", Scene::NewYear),
            ("2027-01-01", Scene::NewYear),
        ] {
            assert_eq!(mailbox.card(day).scene, scene);
        }
        for day in days() {
            let scene = mailbox.card(&day).scene;
            assert!(COMMON.contains(&scene) || RARE.contains(&scene));
        }
    }

    #[test]
    fn every_scene_is_drawn_on_the_same_grid_and_can_come() -> Result<()> {
        for &scene in Scene::ALL {
            let image = scene.image()?;
            assert_eq!((image.width, image.height), window::SCENE, "{scene:?}");
            assert!(image.bgra.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        }
        assert_eq!(COMMON.len() + RARE.len() + 2, Scene::ALL.len());
        Ok(())
    }

    #[test]
    fn the_mailbox_reads_back_and_tolerates_other_versions() -> Result<()> {
        let mut mailbox = Mailbox::default();
        let card = mailbox.card("2027-03-04");
        mailbox.open("2027-03-04", card);
        assert_eq!(card.date, (2027, 3, 4));
        // The album has it as it came, and only it.
        for &scene in Scene::ALL {
            let kept = (scene == card.scene).then_some(card);
            assert_eq!(mailbox.received(scene), kept);
        }
        let text = serde_json::to_string(&mailbox)?;
        assert_eq!(serde_json::from_str::<Mailbox>(&text)?, mailbox);
        let newer: Mailbox = serde_json::from_str(r#"{"opened":"2027-03-04","album":[]}"#)?;
        assert!(!newer.waiting("2027-03-04") && newer.waiting("2027-03-05"));
        Ok(())
    }
}
