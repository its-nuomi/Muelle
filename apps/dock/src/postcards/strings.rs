//! What the postcards say, apart from the Dock's own texts: one file per
//! language, each with every scene and every mascot (or it does not compile).

use muelle_config::{Language, MascotCharacter};

use super::Scene;

mod ar;
mod bn;
mod de;
mod en;
mod es;
mod fa;
mod fr;
mod hi;
mod ko;
mod pt;
mod ru;
mod tr;
mod zh;
mod zh_tw;

pub struct Texts {
    /// The place and the message of each scene, in `Scene`'s order.
    pub scenes: [(&'static str, &'static str); Scene::ALL.len()],
    /// Two closing notes for each mascot, in the order of `character`.
    pub notes: [[&'static str; 2]; 7],
}

pub fn text() -> &'static Texts {
    of(crate::strings::language())
}

/// The album's name.
pub fn album() -> &'static str {
    match crate::strings::language() {
        Language::Ar => "البطاقات البريدية",
        Language::Bn => "পোস্টকার্ড",
        Language::De => "Postkarten",
        Language::Es => "Postales",
        Language::Fa => "کارت‌پستال‌ها",
        Language::Fr => "Cartes postales",
        Language::Hi => "पोस्टकार्ड",
        Language::Ko => "엽서",
        Language::Pt => "Cartões-postais",
        Language::Ru => "Открытки",
        Language::Tr => "Kartpostallar",
        Language::Zh | Language::ZhTw => "明信片",
        Language::En | Language::Auto => "Postcards",
    }
}

fn of(language: Language) -> &'static Texts {
    match language {
        Language::Ar => &ar::TEXT,
        Language::Bn => &bn::TEXT,
        Language::De => &de::TEXT,
        Language::Es => &es::TEXT,
        Language::Fa => &fa::TEXT,
        Language::Fr => &fr::TEXT,
        Language::Hi => &hi::TEXT,
        Language::Ko => &ko::TEXT,
        Language::Pt => &pt::TEXT,
        Language::Ru => &ru::TEXT,
        Language::Tr => &tr::TEXT,
        Language::Zh => &zh::TEXT,
        Language::ZhTw => &zh_tw::TEXT,
        Language::En | Language::Auto => &en::TEXT,
    }
}

pub fn character(character: MascotCharacter) -> usize {
    match character {
        MascotCharacter::Crab => 0,
        MascotCharacter::Cat => 1,
        MascotCharacter::Fox => 2,
        MascotCharacter::Capybara => 3,
        MascotCharacter::Mochi => 4,
        MascotCharacter::Girl => 5,
        MascotCharacter::Santa => 6,
    }
}

#[cfg(test)]
pub const LANGUAGES: [Language; 14] = [
    Language::En,
    Language::Ar,
    Language::Bn,
    Language::De,
    Language::Es,
    Language::Fa,
    Language::Fr,
    Language::Hi,
    Language::Ko,
    Language::Pt,
    Language::Ru,
    Language::Tr,
    Language::Zh,
    Language::ZhTw,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_says_everything_and_short_enough_for_the_card() {
        for language in LANGUAGES {
            let texts = of(language);
            for (place, message) in texts.scenes {
                assert!((1..=30).contains(&place.chars().count()), "{place}");
                assert!((4..=75).contains(&message.chars().count()), "{message}");
            }
            for note in texts.notes.iter().flatten() {
                assert!((4..=65).contains(&note.chars().count()), "{note}");
            }
        }
    }
}
