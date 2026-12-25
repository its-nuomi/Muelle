//! A chibi girl.
use super::art::{Face, Mark, Patch, Pet};

/// A chibi girl seen three-quarters, turned right: a bun up on the left
/// tied with a lavender scrunchie, a tail hanging behind her head, a white
/// shirt; her hands rest on the dock, rise to her cheeks or her chin with
/// her mood. She is not symmetric, so her rows are whole.
pub(super) const GIRL: Pet = Pet {
    half: &[
        "....kkkkk.................",
        "...kHHHHHkkkkkkkk.........",
        "..kHHIIHHHHHHHHHHkk.......",
        "..kHHHIHHHHHHHHHHHHk......",
        "..kHHHHHHHHHHHHIHHHHk.....",
        "..kQHHHHHHQHHIIHHHHHHk....",
        "...kQPHHPQHHIHHHHHHHHHk...",
        "....kHQQHHHHHHHHHHHHHHk...",
        "..kkHHHHHHHHHHHHHHHHHHHk..",
        ".kHkHHHHHHHHHHHHHHHHHHHk..",
        "kHHkHHHHHHHHHKKHHKHHHHHk..",
        "kHHkHHHHHHHKKKKKKKKHHHHk..",
        "kHHkHHHHHHKKKKKKKKKKHHHk..",
        "kHHHkHHHHHKKKKKKKKKKHHk...",
        "kHHHkHHHKKKKKKKKKKKKHHk...",
        "kHHHHkHHJKKKKKKKKKKKHk....",
        ".kHHHHkHHKKKKKKKKKKKk.....",
        "..kHHk.kHKKKKKKKKKKk......",
        "...kk...kkHKKKKKKkk.......",
        "........kkkkkJJJJkk.......",
        "......kkWWWWkKKKKkWkk.....",
        ".....kWWWWWPWkKKkWPWWk....",
        ".....kWWWWPWWWkkWWPWWk....",
        ".....kWWWWPWWWWWWWPWWk....",
        ".....kVVVVVVVVVVVVVVVk....",
        "......kkkkkkkkkkkkkkk.....",
    ],
    patches: &[],
    // She has no paws: her hands move instead (`girl_pose`).
    step: &[],
    face: girl_face,
    pose: girl_pose,
};

pub(super) const GIRL_FIST: &[&str] = &[".kkk.", "kKKKk", "kKJKk", ".kkk."];

pub(super) const GIRL_PALM: &[&str] = &[".kk.", "kKKk", "kKJk", ".kk."];

/// Her hands: resting on the dock, raised in fists when happy, under her
/// cheeks when in love, one at her chin when worried; mid-step, the first
/// one a row higher.
pub(super) fn girl_pose(face: Face, step: bool) -> &'static [Patch] {
    match (face, step) {
        (Face::Happy, false) => &[(19, 6, GIRL_FIST), (19, 17, GIRL_FIST)],
        (Face::Happy, true) => &[(18, 6, GIRL_FIST), (19, 17, GIRL_FIST)],
        (Face::Love, false) => &[(16, 8, GIRL_PALM), (16, 18, GIRL_PALM)],
        (Face::Love, true) => &[(15, 8, GIRL_PALM), (16, 18, GIRL_PALM)],
        (Face::Sad, false) => &[(16, 16, GIRL_FIST)],
        (Face::Sad, true) => &[(15, 16, GIRL_FIST)],
        (_, false) => &[(21, 8, GIRL_FIST), (21, 15, GIRL_FIST)],
        (_, true) => &[(20, 8, GIRL_FIST), (21, 15, GIRL_FIST)],
    }
}

pub(super) fn girl_face(face: Face) -> (&'static [Mark], &'static [Mark]) {
    // Nothing mirrored: drawn where it goes. Big eyes with a highlight.
    const NEUTRAL: [Mark; 20] = [
        (12, 11, b'w'),
        (12, 12, b'e'),
        (13, 11, b'X'),
        (13, 12, b'e'),
        (14, 11, b'e'),
        (14, 12, b'e'),
        (12, 17, b'w'),
        (12, 18, b'e'),
        (13, 17, b'X'),
        (13, 18, b'e'),
        (14, 17, b'e'),
        (14, 18, b'e'),
        (15, 10, b'p'),
        (15, 11, b'p'),
        (15, 18, b'p'),
        (15, 19, b'p'),
        (16, 13, b'e'),
        (17, 14, b'e'),
        (17, 15, b'e'),
        (16, 16, b'e'),
    ];
    // Eyes closed in arcs, laughing.
    const HAPPY: [Mark; 22] = [
        (13, 10, b'e'),
        (12, 11, b'e'),
        (12, 12, b'e'),
        (13, 13, b'e'),
        (13, 16, b'e'),
        (12, 17, b'e'),
        (12, 18, b'e'),
        (13, 19, b'e'),
        (15, 10, b'p'),
        (15, 11, b'p'),
        (15, 18, b'p'),
        (15, 19, b'p'),
        (15, 13, b'e'),
        (15, 14, b'e'),
        (15, 15, b'e'),
        (15, 16, b'e'),
        (16, 13, b'e'),
        (16, 14, b'm'),
        (16, 15, b'm'),
        (16, 16, b'e'),
        (17, 14, b'e'),
        (17, 15, b'e'),
    ];
    // Eyes closed, blushing, a soft smile.
    const LOVE: [Mark; 18] = [
        (13, 10, b'e'),
        (12, 11, b'e'),
        (12, 12, b'e'),
        (13, 13, b'e'),
        (13, 16, b'e'),
        (12, 17, b'e'),
        (12, 18, b'e'),
        (13, 19, b'e'),
        (14, 10, b'p'),
        (14, 11, b'p'),
        (15, 11, b'p'),
        (14, 18, b'p'),
        (14, 19, b'p'),
        (15, 18, b'p'),
        (16, 13, b'e'),
        (17, 14, b'e'),
        (17, 15, b'e'),
        (16, 16, b'e'),
    ];
    // Worried brows, a small mouth, a bead of sweat.
    const SAD: [Mark; 16] = [
        (11, 11, b'e'),
        (12, 12, b'e'),
        (13, 11, b'X'),
        (13, 12, b'e'),
        (14, 11, b'e'),
        (14, 12, b'e'),
        (11, 18, b'e'),
        (12, 17, b'e'),
        (13, 17, b'e'),
        (13, 18, b'X'),
        (14, 17, b'e'),
        (14, 18, b'e'),
        (16, 14, b'e'),
        (16, 15, b'e'),
        (13, 20, b'b'),
        (14, 20, b'b'),
    ];
    const SLEEP: [Mark; 14] = [
        (13, 10, b'e'),
        (14, 11, b'e'),
        (14, 12, b'e'),
        (13, 13, b'e'),
        (13, 16, b'e'),
        (14, 17, b'e'),
        (14, 18, b'e'),
        (13, 19, b'e'),
        (15, 10, b'p'),
        (15, 11, b'p'),
        (15, 18, b'p'),
        (15, 19, b'p'),
        (16, 14, b'm'),
        (16, 15, b'm'),
    ];
    let marks: &'static [Mark] = match face {
        Face::Neutral => &NEUTRAL,
        Face::Happy => &HAPPY,
        Face::Love => &LOVE,
        Face::Sad => &SAD,
        Face::Sleep => &SLEEP,
    };
    (&[], marks)
}
