//! A capybara, in profile.
use super::art::{Face, Mark, Pet, still};

/// A capybara, a round loaf seen three-quarters: its muzzle and far eye
/// to the right, so its faces are not mirrored.
pub(super) const CAPYBARA: Pet = Pet {
    half: &[
        "......kk....",
        ".....kuuk...",
        "....kkuAkkkk",
        "...kAAAAAAAA",
        "..kAAAAAAAAA",
        "..kAAAAAAAAA",
        ".kAAAAAAAAAA",
        ".kAAAAAAAAAA",
        ".kAAAAAAAAAA",
        ".kAAAAAAAAAA",
        ".kAAAAAAAAAA",
        ".kAAAAAAAAAA",
        ".kAaaaaaaaaa",
        ".kAAAAAAAAAA",
        "kAAAAAAAAAAA",
        "kAAAAAAAAAAA",
        "kAAAAAAAAAAA",
        "kAAAAAUUAAAA",
        "kAAAAUUUUAAA",
        ".kAAAUUUUAAA",
        "..kkkkkkkkkk",
    ],
    patches: &[
        (4, 5, &["hh"]),
        // The muzzle.
        (
            5,
            13,
            &[
                "..MMMM..", ".MMMMMM.", "MMMMMMMM", "MMMMMMMM", "MMMMMMMM", ".MMMMMM.", "..MMMM..",
            ],
        ),
    ],
    // The near front leg lifted, inside the round body.
    step: &[(16, 5, &[".UU.", "UUUU", "UUUU", "AAAA"])],
    face: capybara_face,
    pose: still,
};

/// The capybara's nostrils, on its muzzle.
pub(super) const CAPYBARA_NOSE: [Mark; 2] = [(7, 15, b'e'), (7, 18, b'e')];

/// Its far eye, a dot at the edge of its head.
pub(super) const CAPYBARA_FAR_EYE: Mark = (7, 21, b'e');

/// Its open mouth under the nostrils.
pub(super) const CAPYBARA_OPEN: [Mark; 10] = [
    (9, 15, b'e'),
    (9, 16, b'e'),
    (9, 17, b'e'),
    (9, 18, b'e'),
    (10, 15, b'e'),
    (10, 16, b'm'),
    (10, 17, b'm'),
    (10, 18, b'e'),
    (11, 16, b'e'),
    (11, 17, b'e'),
];

pub(super) fn capybara_face(face: Face) -> (&'static [Mark], &'static [Mark]) {
    // Nothing mirrored: the near eye is on the left, the muzzle on the right.
    const NEUTRAL: [Mark; 12] = [
        CAPYBARA_NOSE[0],
        CAPYBARA_NOSE[1],
        CAPYBARA_FAR_EYE,
        (7, 6, b'e'),
        (8, 6, b'e'),
        (9, 6, b'e'),
        (10, 3, b'p'),
        (10, 4, b'p'),
        (9, 15, b'e'),
        (10, 16, b'e'),
        (10, 17, b'e'),
        (9, 18, b'e'),
    ];
    const HAPPY: [Mark; 17] = [
        CAPYBARA_NOSE[0],
        CAPYBARA_NOSE[1],
        CAPYBARA_FAR_EYE,
        (8, 4, b'e'),
        (7, 5, b'e'),
        (7, 6, b'e'),
        (8, 7, b'e'),
        CAPYBARA_OPEN[0],
        CAPYBARA_OPEN[1],
        CAPYBARA_OPEN[2],
        CAPYBARA_OPEN[3],
        CAPYBARA_OPEN[4],
        CAPYBARA_OPEN[5],
        CAPYBARA_OPEN[6],
        CAPYBARA_OPEN[7],
        CAPYBARA_OPEN[8],
        CAPYBARA_OPEN[9],
    ];
    const LOVE: [Mark; 19] = [
        CAPYBARA_NOSE[0],
        CAPYBARA_NOSE[1],
        CAPYBARA_FAR_EYE,
        (8, 4, b'e'),
        (7, 5, b'e'),
        (7, 6, b'e'),
        (8, 7, b'e'),
        (10, 3, b'p'),
        (10, 4, b'p'),
        CAPYBARA_OPEN[0],
        CAPYBARA_OPEN[1],
        CAPYBARA_OPEN[2],
        CAPYBARA_OPEN[3],
        CAPYBARA_OPEN[4],
        CAPYBARA_OPEN[5],
        CAPYBARA_OPEN[6],
        CAPYBARA_OPEN[7],
        CAPYBARA_OPEN[8],
        CAPYBARA_OPEN[9],
    ];
    const SAD: [Mark; 13] = [
        CAPYBARA_NOSE[0],
        CAPYBARA_NOSE[1],
        CAPYBARA_FAR_EYE,
        (8, 4, b'e'),
        (9, 5, b'e'),
        (9, 6, b'e'),
        (8, 7, b'e'),
        (10, 6, b'b'),
        (11, 6, b'b'),
        (10, 15, b'e'),
        (9, 16, b'e'),
        (9, 17, b'e'),
        (10, 18, b'e'),
    ];
    const SLEEP: [Mark; 10] = [
        CAPYBARA_NOSE[0],
        CAPYBARA_NOSE[1],
        (8, 20, b'e'),
        (8, 21, b'e'),
        (8, 4, b'e'),
        (8, 5, b'e'),
        (8, 6, b'e'),
        (8, 7, b'e'),
        (9, 16, b'm'),
        (9, 17, b'm'),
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
