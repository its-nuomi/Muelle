//! Claude's crab: drawn on its own grid, not as a `Pet`.
use super::art::{Face, paint};
use muelle_shell::icons::IconImage;

pub(super) const WIDTH: usize = 22;

/// The body, 22 cells wide, without a face.
pub(super) const BODY: [&str; 12] = [
    "....kkkkkkkkkkkkkk....",
    "...khhooooooooooook...",
    "...khoooooooooooook...",
    "...kooooooooooooook...",
    "...kooooooooooooook...",
    "kkkkooooooooooooookkkk",
    "kooooooooooooooooooook",
    "kooooooooooooooooooook",
    "kkkkooooooooooooookkkk",
    "...kooooooooooooook...",
    "...kooooooooooooook...",
    "...kddddddddddddddk...",
];

/// The legs standing, and mid-step (the first and third lifted).
pub(super) const LEGS: [[&str; 3]; 2] = [
    [
        "...kddkkddkkddkkddk...",
        "...kddkkddkkddkkddk...",
        "...kkkkkkkkkkkkkkkk...",
    ],
    [
        "...kddkkddkkddkkddk...",
        "...kkkkkddkkkkkkddk...",
        ".......kkkk....kkkk...",
    ],
];

impl Face {
    /// (row, column, cell) drawn over the body.
    pub(super) fn marks(self) -> &'static [(usize, usize, u8)] {
        match self {
            Self::Neutral => &[
                (5, 7, b'e'),
                (6, 7, b'e'),
                (7, 7, b'e'),
                (5, 14, b'e'),
                (6, 14, b'e'),
                (7, 14, b'e'),
            ],
            Self::Happy => &[
                (6, 6, b'e'),
                (5, 7, b'e'),
                (6, 8, b'e'),
                (6, 13, b'e'),
                (5, 14, b'e'),
                (6, 15, b'e'),
                (7, 10, b'e'),
                (7, 11, b'e'),
                (8, 10, b'm'),
                (8, 11, b'm'),
            ],
            Self::Love => &[
                (5, 6, b'e'),
                (6, 7, b'e'),
                (7, 6, b'e'),
                (5, 15, b'e'),
                (6, 14, b'e'),
                (7, 15, b'e'),
                (7, 4, b'p'),
                (7, 5, b'p'),
                (7, 16, b'p'),
                (7, 17, b'p'),
            ],
            Self::Sad => &[
                (6, 6, b'e'),
                (7, 7, b'e'),
                (6, 8, b'e'),
                (6, 13, b'e'),
                (7, 14, b'e'),
                (6, 15, b'e'),
                (8, 15, b'b'),
                (9, 15, b'b'),
            ],
            Self::Sleep => &[
                (6, 6, b'e'),
                (6, 7, b'e'),
                (6, 8, b'e'),
                (6, 13, b'e'),
                (6, 14, b'e'),
                (6, 15, b'e'),
                (8, 10, b'm'),
                (8, 11, b'm'),
            ],
        }
    }
}

/// The crab with `face`, legs standing or mid-step, `cell` pixels a cell.
pub(super) fn crab_image(face: Face, step: bool, cell: u32) -> IconImage {
    paint(&crab_grid(face, step), cell)
}

pub(super) fn crab_grid(face: Face, step: bool) -> Vec<Vec<u8>> {
    let mut grid: Vec<Vec<u8>> = BODY
        .iter()
        .chain(LEGS[usize::from(step)].iter())
        .map(|row| {
            let mut row = row.as_bytes().to_vec();
            row.resize(WIDTH, b'.');
            row
        })
        .collect();
    for &(row, column, cell) in face.marks() {
        grid[row][column] = cell;
    }
    grid
}
