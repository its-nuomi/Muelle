//! The pixel-art renderer every mascot shares: its palette, the `Pet`
//! grid (half a body mirrored onto the other), faces, emotes, and how a grid
//! becomes an image at any size.
use super::{
    Character,
    capybara::CAPYBARA,
    cat::CAT,
    crab::{BODY, LEGS, WIDTH, crab_grid, crab_image},
    fox::FOX,
    girl::GIRL,
    mochi::MOCHI,
    santa,
};
use muelle_shell::icons::IconImage;

/// Sprite cells. `.` is transparent.
pub(super) fn color(cell: u8) -> Option<[u8; 3]> {
    Some(match cell {
        b'k' | b'e' => [43, 20, 18],
        b'o' => [232, 116, 64],
        b'h' => [255, 214, 160],
        b'd' => [204, 84, 44],
        b'p' => [244, 140, 140],
        b'm' => [226, 70, 60],
        b'b' => [70, 160, 235],
        b'B' => [170, 215, 250],
        b'r' => [236, 72, 72],
        b'R' => [255, 150, 150],
        b'z' => [235, 238, 245],
        // The cat: tabby orange, its stripes, cream, inner ears, highlight
        // and the light bands of its tail.
        b'O' => [246, 170, 78],
        b'S' => [228, 132, 46],
        b'c' => [255, 241, 222],
        b'n' => [242, 138, 150],
        b'w' => [255, 255, 255],
        b't' => [255, 216, 160],
        // The fox: red-orange, its shade, the inside of its ears and its
        // dark legs.
        b'F' => [238, 112, 38],
        b'f' => [212, 86, 24],
        b'y' => [255, 222, 186],
        b'L' => [110, 52, 34],
        // The capybara: tan fur, its shade, its muzzle, the inside of its
        // ears and its legs.
        b'A' => [226, 150, 86],
        b'a' => [208, 128, 70],
        b'M' => [160, 94, 58],
        b'u' => [204, 120, 86],
        b'U' => [140, 82, 54],
        // The mochi: white, and the lavender of its lower half.
        b'W' => [246, 245, 252],
        b'V' => [229, 226, 250],
        b'v' => [206, 199, 240],
        // The girl: her hair and its sheen, skin and its shade, her eyes,
        // the lavender trim of her shirt and her hair tie.
        b'H' => [58, 36, 64],
        b'I' => [150, 104, 150],
        b'K' => [255, 228, 210],
        b'J' => [247, 202, 182],
        b'X' => [88, 62, 110],
        b'P' => [156, 118, 220],
        b'Q' => [186, 160, 240],
        // Santa's warm red suit, gold buckle, peach skin and ivory fur.
        b'C' => [255, 63, 39],
        b'D' => [215, 36, 28],
        b'E' => [255, 97, 67],
        b'G' => [255, 198, 56],
        b'N' => [255, 182, 122],
        b'j' => [255, 246, 234],
        b's' => [231, 215, 204],
        b'g' => [255, 142, 132],
        // The style act (`groove`): dark and heart-shaped sunglasses, and
        // the capybara's yuzu with its leaf.
        b'q' => [24, 22, 30],
        b'x' => [240, 70, 140],
        b'T' => [255, 170, 205],
        b'Y' => [255, 206, 60],
        b'Z' => [236, 160, 30],
        b'l' => [120, 190, 80],
        b'i' => [70, 130, 50],
        _ => return None,
    })
}

/// A cell drawn over a sprite: row, column and color.
pub(super) type Mark = (usize, usize, u8);

/// Rows drawn over a sprite from (row, column): `.` leaves a cell as it
/// is, a space clears it.
pub(super) type Patch = (usize, usize, &'static [&'static str]);

/// The cat and the fox are 26 cells wide and drawn as the left half of each
/// row (columns 0 to 11), mirrored onto the right, so they are symmetric by
/// construction; what is not (a tail, a highlight) is patched on top.
pub(super) const PET_WIDTH: usize = 26;

/// Column `c` of a left half mirrors to column `PET_MIRROR - c`.
pub(super) const PET_MIRROR: usize = 23;

pub(super) struct Pet {
    /// Each row's left half, mirrored onto the right; or, for a mascot that
    /// is not symmetric, the whole row (`PET_WIDTH` long), drawn as it is.
    pub(super) half: &'static [&'static str],
    pub(super) patches: &'static [Patch],
    /// Mid-step: a front paw lifted.
    pub(super) step: &'static [Patch],
    /// For each face: cells mirrored onto both sides (eyes, cheeks), then
    /// cells drawn as they are (mouth, tear).
    pub(super) face: fn(Face) -> (&'static [Mark], &'static [Mark]),
    /// Patches that change with the face and the step, as the mochi's
    /// hands; drawn after `patches` and `step`.
    pub(super) pose: fn(Face, bool) -> &'static [Patch],
}

/// No pose of its own: the same body for every face.
pub(super) fn still(_: Face, _: bool) -> &'static [Patch] {
    &[]
}

impl Pet {
    /// Without a face, standing or mid-step.
    pub(super) fn body(&self, face: Face, step: bool) -> Vec<Vec<u8>> {
        let mut grid: Vec<Vec<u8>> = self
            .half
            .iter()
            .map(|half| {
                if half.len() == PET_WIDTH {
                    return half.as_bytes().to_vec();
                }
                let mut row = vec![b'.'; PET_WIDTH];
                for (column, &cell) in half.as_bytes().iter().enumerate() {
                    row[column] = cell;
                    row[PET_MIRROR - column] = cell;
                }
                row
            })
            .collect();
        let pose = (self.pose)(face, step);
        let step: &[Patch] = if step { self.step } else { &[] };
        for &(top, left, rows) in self.patches.iter().chain(step).chain(pose) {
            for (y, row) in rows.iter().enumerate() {
                for (x, &cell) in row.as_bytes().iter().enumerate() {
                    match cell {
                        b'.' => {}
                        b' ' => grid[top + y][left + x] = b'.',
                        cell => grid[top + y][left + x] = cell,
                    }
                }
            }
        }
        grid
    }

    /// The face's cells, the mirrored ones on both sides.
    pub(super) fn marks(&self, face: Face) -> Vec<Mark> {
        let (both, as_is) = (self.face)(face);
        both.iter()
            .flat_map(|&(row, column, cell)| {
                [(row, column, cell), (row, PET_MIRROR - column, cell)]
            })
            .chain(as_is.iter().copied())
            .collect()
    }

    pub(super) fn grid(&self, face: Face, step: bool) -> Vec<Vec<u8>> {
        let mut grid = self.body(face, step);
        for (row, column, cell) in self.marks(face) {
            grid[row][column] = cell;
        }
        grid
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Face {
    Neutral,
    Happy,
    Love,
    Sad,
    Sleep,
}

impl Face {
    #[cfg(test)]
    pub(super) const ALL: [Self; 5] = [
        Self::Neutral,
        Self::Happy,
        Self::Love,
        Self::Sad,
        Self::Sleep,
    ];
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Emote {
    Heart,
    Drop,
    Sleep,
}

impl Emote {
    fn rows(self) -> &'static [&'static str] {
        match self {
            Self::Heart => &[
                ".kk.kk.", "krRkrrk", "krrrrrk", ".krrrk.", "..krk..", "...k...",
            ],
            Self::Drop => &["..k..", ".kbk.", "kbBbk", "kbbbk", ".kkk."],
            // Light, outlined in `emote_image`: readable on any wallpaper.
            Self::Sleep => &[
                "....zzzz", "......z.", "zzz..z..", "..z.zzzz", ".z......", "zzz.....",
            ],
        }
    }
}

/// The pet drawing of `character`; `None` for the crab, drawn on its own.
pub(super) fn pet(character: Character) -> Option<&'static Pet> {
    match character {
        Character::Crab => None,
        Character::Cat => Some(&CAT),
        Character::Fox => Some(&FOX),
        Character::Capybara => Some(&CAPYBARA),
        Character::Mochi => Some(&MOCHI),
        Character::Girl => Some(&GIRL),
        Character::Santa => Some(&santa::SANTA),
    }
}

/// The mascot's size, in cells: columns and rows.
pub(super) fn cells(character: Character) -> (usize, usize) {
    pet(character).map_or((WIDTH, BODY.len() + LEGS[0].len()), |pet| {
        (PET_WIDTH, pet.half.len())
    })
}

/// `character` with `face`, standing or mid-step, `cell` pixels a cell.
pub(super) fn pose_image(character: Character, face: Face, step: bool, cell: u32) -> IconImage {
    match pet(character) {
        Some(pet) => paint(&pet.grid(face, step), cell),
        None => crab_image(face, step, cell),
    }
}

/// Exercise faces use bare bodies: the lifting rig supplies both arms and hands.
pub(crate) fn workout_image(character: Character, face: Face, cell: u32) -> IconImage {
    if let Some(pet) = pet(character) {
        // Pose-specific fists belong to greetings/resting, not to the lifting
        // rig. Render the bare sprite so the animated grip is its only hands.
        let mut grid = Pet {
            pose: still,
            ..*pet
        }
        .body(Face::Neutral, false);
        if character == Character::Santa {
            // The gripping arms replace the resting sleeves and hands.
            for row in grid.iter_mut().take(28).skip(23) {
                row[..6].fill(b'.');
                row[21..].fill(b'.');
            }
        }
        for (row, column, color) in pet.marks(face) {
            grid[row][column] = color;
        }
        paint(&grid, cell)
    } else {
        let mut grid = crab_grid(face, false);
        for row in grid.iter_mut().take(9).skip(5) {
            row[..3].fill(b'.');
            row[19..].fill(b'.');
            row[3] = b'k';
            row[18] = b'k';
        }
        paint(&grid, cell)
    }
}

pub(super) fn emote_image(emote: Emote, cell: u32) -> IconImage {
    let rows: Vec<Vec<u8>> = emote
        .rows()
        .iter()
        .map(|row| row.as_bytes().to_vec())
        .collect();
    if emote == Emote::Sleep {
        return paint(&outlined(&rows), cell);
    }
    paint(&rows, cell)
}

/// The day's postcard in its envelope, sealed.
const MAIL: &[&str] = &[
    "kkkkkkkkkkkkk",
    "ktccccccccctk",
    "kctcccccccctk",
    "kcctccccctcck",
    "kccctmmmtccck",
    "kcccctmtcccck",
    "kccccccccccck",
    "kccccccccccck",
    "kkkkkkkkkkkkk",
];

pub(super) const MAIL_WIDTH: usize = MAIL[0].len();

pub(super) fn mail_image(cell: f32, on_bar: bool) -> IconImage {
    held_image(MAIL, cell, on_bar)
}

/// What it holds at `cell` pixels a cell, whole ones except in the menu bar.
fn held_image(rows: &[&str], cell: f32, on_bar: bool) -> IconImage {
    let rows: Vec<Vec<u8>> = rows.iter().map(|row| row.as_bytes().to_vec()).collect();
    if !on_bar {
        return paint(&rows, cell.round().max(1.0) as u32);
    }
    let size = |cells: usize| (cells as f32 * cell).round() as u32;
    shrink(&paint(&rows, 8), size(rows[0].len()), size(rows.len()))
}

/// Its laptop while it works, seen from behind: low enough to leave every
/// face in sight.
const LAPTOP: &[&str] = &[
    ".kkkkkkkkkkk.",
    ".kzzzzbzzzzk.",
    ".kzzzzbzzzzk.",
    "kkkkkkkkkkkkk",
];

pub(super) fn laptop_image(cell: f32, on_bar: bool) -> IconImage {
    held_image(LAPTOP, cell, on_bar)
}

/// `grid` with a one-cell dark outline around everything drawn, the grid
/// growing a cell on each side to hold it.
pub(super) fn outlined(grid: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let height = grid.len() + 2;
    let width = grid.iter().map(Vec::len).max().unwrap_or(0) + 2;
    let drawn = |y: usize, x: usize| {
        y >= 1
            && x >= 1
            && grid
                .get(y - 1)
                .and_then(|row| row.get(x - 1))
                .is_some_and(|&cell| cell != b'.')
    };
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| {
                    if drawn(y, x) {
                        grid[y - 1][x - 1]
                    } else if (y.saturating_sub(1)..=y + 1)
                        .any(|ny| (x.saturating_sub(1)..=x + 1).any(|nx| drawn(ny, nx)))
                    {
                        b'k'
                    } else {
                        b'.'
                    }
                })
                .collect()
        })
        .collect()
}

/// Paints a grid, each cell a `cell` x `cell` square: whole pixels, so the
/// compositor shows it crisp.
pub(super) fn paint(grid: &[Vec<u8>], cell: u32) -> IconImage {
    let columns = grid.iter().map(Vec::len).max().unwrap_or(0) as u32;
    let (width, height) = (columns * cell, grid.len() as u32 * cell);
    let mut bgra = vec![0u8; (width * height * 4) as usize];
    for (y, row) in grid.iter().enumerate() {
        for (x, &value) in row.iter().enumerate() {
            let Some([r, g, b]) = color(value) else {
                continue;
            };
            for dy in 0..cell {
                let line = (y as u32 * cell + dy) * width;
                for dx in 0..cell {
                    let at = ((line + x as u32 * cell + dx) * 4) as usize;
                    bgra[at..at + 4].copy_from_slice(&[b, g, r, 255]);
                }
            }
        }
    }
    IconImage {
        width,
        height,
        bgra,
    }
}

/// `image` reduced to `width` x `height`, each pixel the average of the area
/// it covers: pixel art at any size without uneven cells. The poses are
/// opaque or fully transparent, so averaging their premultiplied colors is
/// exact.
pub(super) fn shrink(image: &IconImage, width: u32, height: u32) -> IconImage {
    let (width, height) = (width.max(1), height.max(1));
    let fx = image.width as f32 / width as f32;
    let fy = image.height as f32 / height as f32;
    let mut bgra = vec![0u8; (width * height * 4) as usize];
    for ty in 0..height {
        let (y0, y1) = (ty as f32 * fy, (ty + 1) as f32 * fy);
        for tx in 0..width {
            let (x0, x1) = (tx as f32 * fx, (tx + 1) as f32 * fx);
            let mut sum = [0.0f32; 4];
            let mut area = 0.0f32;
            let mut sy = y0.floor() as u32;
            while (sy as f32) < y1 && sy < image.height {
                let wy = (y1.min(sy as f32 + 1.0) - y0.max(sy as f32)).max(0.0);
                let mut sx = x0.floor() as u32;
                while (sx as f32) < x1 && sx < image.width {
                    let wx = (x1.min(sx as f32 + 1.0) - x0.max(sx as f32)).max(0.0);
                    let at = ((sy * image.width + sx) * 4) as usize;
                    for (total, &value) in sum.iter_mut().zip(&image.bgra[at..at + 4]) {
                        *total += f32::from(value) * wx * wy;
                    }
                    area += wx * wy;
                    sx += 1;
                }
                sy += 1;
            }
            let at = ((ty * width + tx) * 4) as usize;
            for (out, total) in bgra[at..at + 4].iter_mut().zip(sum) {
                *out = if area > 0.0 {
                    (total / area).round().clamp(0.0, 255.0) as u8
                } else {
                    0
                };
            }
        }
    }
    IconImage {
        width,
        height,
        bgra,
    }
}

/// `character`'s pose drawn at exactly `width` x `height` (the menu bar).
pub(super) fn pose_image_sized(
    character: Character,
    face: Face,
    step: bool,
    size: (u32, u32),
) -> IconImage {
    // Large enough that the reduction has detail to average.
    shrink(&pose_image(character, face, step, 8), size.0, size.1)
}
