//! A tabby cat.
use super::art::{Face, Mark, Pet, still};

/// A tabby cat, sitting, its tail curled up on the right.
pub(super) const CAT: Pet = Pet {
    half: &[
        ".....kk.....",
        "....kOnk....",
        "....kOnnkkkk",
        "...kOOnOSOSO",
        "..kOOOOOSOSO",
        "..kOOOOOOOOO",
        "..kOOOcccccc",
        "..kOOccccccc",
        "..kOcccccccc",
        "kkkOcccccccc",
        "..kOcccccccc",
        "kkkOcccccccc",
        "..kOcccccccc",
        "..kOOccccccc",
        "..kOOccccccc",
        "...kOOcccccc",
        "...kOOkccckc",
        "...kkkkccckk",
        "......kkkk..",
    ],
    patches: &[
        // The highlight on its forehead.
        (4, 4, &["ww", "w."]),
        // The tail.
        (
            12,
            21,
            &["..kk.", ".kOtk", ".ktOk", ".kOOk", "OOOk.", "kkk.."],
        ),
    ],
    step: &[(17, 6, &["kkkk", "    "])],
    face: cat_face,
    pose: still,
};

/// Rosy cheeks, the cat's always and the fox's when in love.
pub(super) const CAT_CHEEK: [Mark; 2] = [(11, 5, b'p'), (11, 6, b'p')];

/// The cat's "ω" mouth.
pub(super) const CAT_OMEGA: [Mark; 6] = [
    (11, 9, b'e'),
    (11, 11, b'e'),
    (11, 12, b'e'),
    (11, 14, b'e'),
    (12, 10, b'e'),
    (12, 13, b'e'),
];

/// An open mouth, outlined, with its inside: the cat's, a row below the
/// fox's (see `fox::FOX_OPEN`).
pub(super) const CAT_OPEN: [Mark; 10] = [
    (11, 10, b'e'),
    (11, 11, b'e'),
    (11, 12, b'e'),
    (11, 13, b'e'),
    (12, 10, b'e'),
    (12, 11, b'm'),
    (12, 12, b'm'),
    (12, 13, b'e'),
    (13, 11, b'e'),
    (13, 12, b'e'),
];

pub(super) fn cat_face(face: Face) -> (&'static [Mark], &'static [Mark]) {
    match face {
        // Tall eyes and a "ω" mouth.
        Face::Neutral => (
            &[
                (8, 7, b'e'),
                (9, 7, b'e'),
                (10, 7, b'e'),
                CAT_CHEEK[0],
                CAT_CHEEK[1],
            ],
            &CAT_OMEGA,
        ),
        // Eyes closed in an arc and an open mouth.
        Face::Happy => (
            &[
                (9, 5, b'e'),
                (8, 6, b'e'),
                (8, 7, b'e'),
                (9, 8, b'e'),
                CAT_CHEEK[0],
                CAT_CHEEK[1],
            ],
            &CAT_OPEN,
        ),
        // "> <" and an open mouth.
        Face::Love => (
            &[
                (8, 6, b'e'),
                (8, 7, b'e'),
                (9, 8, b'e'),
                (10, 6, b'e'),
                (10, 7, b'e'),
                CAT_CHEEK[0],
                CAT_CHEEK[1],
            ],
            &CAT_OPEN,
        ),
        // Closed eyes, a frown and a tear.
        Face::Sad => (
            &[
                (9, 5, b'e'),
                (10, 6, b'e'),
                (10, 7, b'e'),
                (9, 8, b'e'),
                CAT_CHEEK[0],
                CAT_CHEEK[1],
            ],
            &[
                (12, 10, b'e'),
                (11, 11, b'e'),
                (11, 12, b'e'),
                (12, 13, b'e'),
                (11, 15, b'b'),
                (12, 15, b'b'),
            ],
        ),
        // Shut eyes and a small round mouth.
        Face::Sleep => (
            &[
                (9, 6, b'e'),
                (9, 7, b'e'),
                (9, 8, b'e'),
                CAT_CHEEK[0],
                CAT_CHEEK[1],
            ],
            &[
                (11, 11, b'e'),
                (11, 12, b'e'),
                (12, 10, b'e'),
                (12, 11, b'p'),
                (12, 12, b'p'),
                (12, 13, b'e'),
                (13, 11, b'e'),
                (13, 12, b'e'),
            ],
        ),
    }
}
