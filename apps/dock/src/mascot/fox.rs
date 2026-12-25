//! A red fox.
use super::art::{Face, Mark, Pet, still};

/// A red fox, sitting up, its bushy tail on the right.
pub(super) const FOX: Pet = Pet {
    half: &[
        "..kk........",
        "..kykk......",
        "..kyyFk.....",
        "..kyyyFkkkkk",
        "..kyyFFFFFFF",
        "..kyFFFFFFFF",
        ".kFFFFFFFFFF",
        "kFFFFFFFFFFF",
        "kcFFFFFFFFFF",
        ".kccFFFFFFFc",
        "kccccFFFFccc",
        ".kcccccccccc",
        // The jaw: the head stands out from the chest.
        "...kkkkkkkkk",
        "....kFFccccc",
        "....kFFccccc",
        "....kFFFcccc",
        "...kFFFFcccc",
        "...kFFFFcccc",
        "...kFFFFLLcc",
        "...kFFFFLLcc",
        "...kFFFFLLcc",
        "...kkkkkkkkk",
    ],
    patches: &[(
        12,
        18,
        &[
            ".....kk.", "....kwwk", "...kwwwk", "..kFwwck", "..kFFcck", ".kFFFFfk", "kFFFFFfk",
            "kFFFFffk", "kFFFFfk.", "kkkkkk..",
        ],
    )],
    step: &[(20, 8, &["kk", "  "])],
    face: fox_face,
    pose: still,
};

/// The fox's nose with a small "w" mouth.
pub(super) const FOX_SMILE: [Mark; 6] = [
    (9, 11, b'e'),
    (9, 12, b'e'),
    (10, 10, b'e'),
    (11, 11, b'e'),
    (11, 12, b'e'),
    (10, 13, b'e'),
];

/// Its nose and an open mouth, closed below by the jaw line.
pub(super) const FOX_OPEN: [Mark; 10] = [
    (9, 11, b'e'),
    (9, 12, b'e'),
    (10, 10, b'e'),
    (10, 11, b'e'),
    (10, 12, b'e'),
    (10, 13, b'e'),
    (11, 10, b'e'),
    (11, 11, b'm'),
    (11, 12, b'm'),
    (11, 13, b'e'),
];

pub(super) fn fox_face(face: Face) -> (&'static [Mark], &'static [Mark]) {
    match face {
        Face::Neutral => (&[(6, 7, b'e'), (7, 7, b'e'), (8, 7, b'e')], &FOX_SMILE),
        Face::Happy => (
            &[(7, 5, b'e'), (6, 6, b'e'), (6, 7, b'e'), (7, 8, b'e')],
            &FOX_OPEN,
        ),
        Face::Love => (
            &[
                (6, 6, b'e'),
                (6, 7, b'e'),
                (7, 8, b'e'),
                (8, 6, b'e'),
                (8, 7, b'e'),
                (10, 4, b'p'),
                (10, 5, b'p'),
            ],
            &FOX_OPEN,
        ),
        Face::Sad => (
            &[(7, 5, b'e'), (8, 6, b'e'), (8, 7, b'e'), (7, 8, b'e')],
            &[
                (9, 11, b'e'),
                (9, 12, b'e'),
                (11, 10, b'e'),
                (10, 11, b'e'),
                (10, 12, b'e'),
                (11, 13, b'e'),
                (9, 16, b'b'),
                (10, 16, b'b'),
            ],
        ),
        Face::Sleep => (
            &[(7, 5, b'e'), (7, 6, b'e'), (7, 7, b'e'), (7, 8, b'e')],
            &[
                (9, 11, b'e'),
                (9, 12, b'e'),
                (10, 11, b'e'),
                (10, 12, b'e'),
                (11, 10, b'e'),
                (11, 11, b'm'),
                (11, 12, b'm'),
                (11, 13, b'e'),
            ],
        ),
    }
}
