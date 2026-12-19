//! Every Dock icon on the same rounded tile, as macOS draws its apps (#195).
//!
//! An icon is measured once (`Glyph::measure`) and composed with its tile
//! into one premultiplied image at the size the Dock draws it (`compose`).
//! The Dock shows that image as any other icon: nothing is drawn per frame,
//! and turning tiles off shows the original pixels again.
//!
//! As on macOS, art in one color becomes a white glyph on a vivid tile of
//! that color (Mail, Messages), and any other art keeps its colors on a white
//! tile (Safari, Photos). Each tile is lit from above and casts a soft shadow.

use crate::icons::IconImage;

/// The tile's default margin, as a fraction of the icon; the Start tile matches
/// it while tiles are on at 100%.
pub const INSET: f32 = 0.05;
/// Outer margin at the smallest tile scale (`75%`): a compact, airy squircle.
const INSET_COMPACT: f32 = 0.13;
/// Outer margin at the largest tile scale (`125%`): a fuller squircle that
/// still leaves room for anti-aliasing and a subtle drop shadow.
const INSET_FULL: f32 = 0.02;
/// The corner, as a fraction of the tile: macOS's 185 of 824.
const RADIUS: f32 = 0.225;
/// The art's longer side on its tile at 100%: a white glyph, then art in color.
const GLYPH_ART: f32 = 0.62;
const COLOR_ART: f32 = 0.74;

/// Normalized scale offset in `-1.0..=1.0` around `100%` (`75..=125`).
fn scale_offset(scale_percent: u32) -> f32 {
    let clamped = scale_percent.clamp(
        muelle_config::ICON_TILE_SCALE_RANGE.0,
        muelle_config::ICON_TILE_SCALE_RANGE.1,
    );
    (clamped as f32 - muelle_config::DEFAULT_ICON_TILE_SCALE as f32) / 25.0
}

/// The tile's outer margin as a fraction of the icon slot for `scale_percent`
/// (`75..=125`). Equals [`INSET`] at `100%`.
#[must_use]
pub fn inset_for(scale_percent: u32) -> f32 {
    let t = scale_offset(scale_percent);
    if t <= 0.0 {
        INSET + (-t) * (INSET_COMPACT - INSET)
    } else {
        INSET - t * (INSET - INSET_FULL)
    }
}

/// Inner artwork multiplier around `1.0` for `scale_percent` (`75..=125`).
#[must_use]
pub fn inner_art_factor(scale_percent: u32) -> f32 {
    1.0 + 0.10 * scale_offset(scale_percent)
}

/// The art's longer side as a fraction of the squircle tile for `scale_percent`.
/// Equals `GLYPH_ART` / `COLOR_ART` at `100%` and stays strictly inside the
/// rounded corners up to `125%`.
#[must_use]
pub fn art_fraction_for(scale_percent: u32, white_glyph: bool) -> f32 {
    let base = if white_glyph { GLYPH_ART } else { COLOR_ART };
    (base * inner_art_factor(scale_percent)).clamp(0.55, 0.84)
}
/// Below this opacity a pixel is a shadow or a glow, not the art's outline.
const OUTLINE_ALPHA: u8 = 64;
/// Colors are read from at most this many samples along each side.
const SAMPLES: usize = 64;
const HUE_BUCKETS: usize = 36;

/// The colors an app's menu offers, in its order (`Strings::tile_colors`).
pub const PALETTE: [[u8; 3]; 10] = [
    [0xff, 0xff, 0xff],
    [0x3a, 0x3a, 0x3c],
    [0xff, 0x45, 0x3a],
    [0xff, 0x9f, 0x0a],
    [0xff, 0xd6, 0x0a],
    [0x30, 0xd1, 0x58],
    [0x40, 0xc8, 0xe0],
    [0x0a, 0x84, 0xff],
    [0xbf, 0x5a, 0xf2],
    [0xff, 0x37, 0x5f],
];

/// What the tiles are made of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Style {
    /// White and vivid tiles, lit from above.
    #[default]
    Light,
    /// Near black tiles; a one color art keeps that color on them.
    Dark,
    /// Glass of this sRGB color, with the art in light shades of it.
    Tinted([u8; 3]),
}

impl Style {
    /// The tiles the settings ask for.
    pub fn of(config: &muelle_config::Config) -> Self {
        match config.icon_tile_style {
            muelle_config::IconTileStyle::Light => Self::Light,
            muelle_config::IconTileStyle::Dark => Self::Dark,
            muelle_config::IconTileStyle::Tinted => Self::Tinted(
                hex(&config.icon_tint)
                    .or_else(crate::system::accent_color)
                    .unwrap_or([10, 132, 255]),
            ),
        }
    }
}

/// `#rrggbb` as red, green and blue.
fn hex(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#').filter(|d| d.len() == 6)?;
    let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

/// How much of what is behind a glass tile it hides.
const GLASS: f32 = 0.55;

/// What the tile reads from an icon's art.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    /// The art's outline in the source image: left, top, right, bottom
    /// (exclusive), shadows left out.
    bounds: [u32; 4],
    /// The art is a tile of its own: it is cut to the Dock's tile instead of
    /// being put on one, so it never looks framed twice.
    tiled: bool,
    /// The art is drawn in one color (and white): its hue, for a white glyph
    /// on a tile of that color.
    single: Option<Hue>,
    /// The art is all but white, so it needs a dark tile to be seen.
    pale: bool,
    /// The color along the art's border, under art that is a tile.
    edge: [u8; 3],
}

/// A color in OKLCh: its angle, chroma and lightness.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Hue {
    angle: f32,
    chroma: f32,
    lightness: f32,
}

impl Glyph {
    /// `None` for an empty (fully transparent) image.
    pub fn measure(image: &IconImage) -> Option<Self> {
        let (width, height) = (image.width as usize, image.height as usize);
        if width == 0 || height == 0 || image.bgra.len() < width * height * 4 {
            return None;
        }
        let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
        for (y, row) in image.bgra.chunks_exact(width * 4).take(height).enumerate() {
            let pixels = row.as_chunks::<4>().0;
            let visible = |pixel: &[u8; 4]| pixel[3] >= OUTLINE_ALPHA;
            let Some(first) = pixels.iter().position(visible) else {
                continue;
            };
            let last = pixels.iter().rposition(visible).unwrap_or(first);
            left = left.min(first);
            right = right.max(last + 1);
            top = top.min(y);
            bottom = bottom.max(y + 1);
        }
        if left >= right || top >= bottom {
            return None;
        }
        let (art_width, art_height) = (right - left, bottom - top);
        // Colors from a grid of samples: plenty for an average, and the same
        // work whatever the icon's size.
        let step = (art_width.max(art_height) / SAMPLES).max(1);
        let band = (art_width.min(art_height) / 24).max(step);
        let (mut sampled, mut opaque) = (0usize, 0usize);
        let (mut total, mut chromatic, mut dark) = (0.0f32, 0.0f32, 0.0f32);
        let mut white = 0.0f32;
        let mut hues = [[0.0f32; 4]; HUE_BUCKETS];
        let (mut edge, mut edge_weight) = ([0.0f32; 3], 0.0f32);
        for y in (top..bottom).step_by(step) {
            for x in (left..right).step_by(step) {
                let pixel = image.bgra[(y * width + x) * 4..].first_chunk::<4>()?;
                sampled += 1;
                if pixel[3] >= 200 {
                    opaque += 1;
                }
                if pixel[3] < 128 {
                    continue;
                }
                let cover = f32::from(pixel[3]) / 255.0;
                let (straight, [lightness, a, b]) = pixel_lab(pixel);
                total += cover;
                if lightness > 0.85 && a.hypot(b) <= 0.05 {
                    white += cover;
                }
                if a.hypot(b) > 0.05 {
                    chromatic += cover;
                    let angle = b.atan2(a).rem_euclid(std::f32::consts::TAU);
                    let bucket = (angle / std::f32::consts::TAU * HUE_BUCKETS as f32) as usize;
                    let sums = &mut hues[bucket % HUE_BUCKETS];
                    sums[0] += cover;
                    for (sum, value) in sums[1..].iter_mut().zip([a, b, lightness]) {
                        *sum += value * cover;
                    }
                } else if lightness < 0.4 {
                    dark += cover;
                }
                if x < left + band || x + band >= right || y < top + band || y + band >= bottom {
                    for (sum, value) in edge.iter_mut().zip(straight) {
                        *sum += value * cover;
                    }
                    edge_weight += cover;
                }
            }
        }
        let side = width.min(height) as f32;
        let aspect = art_width as f32 / art_height as f32;
        let tiled = opaque as f32 >= sampled as f32 * 0.88
            && (0.92..=1.08).contains(&aspect)
            && art_width.min(art_height) as f32 >= side * 0.6;
        // The strongest hue with its neighbors, 50° of the color wheel.
        let window = (0..HUE_BUCKETS)
            .map(|at| {
                let mut sum = [0.0f32; 4];
                for offset in [HUE_BUCKETS - 2, HUE_BUCKETS - 1, 0, 1, 2] {
                    for (total, value) in sum.iter_mut().zip(hues[(at + offset) % HUE_BUCKETS]) {
                        *total += value;
                    }
                }
                sum
            })
            .max_by(|a, b| a[0].total_cmp(&b[0]));
        let single = window
            .filter(|sum| {
                !tiled
                    && chromatic >= total * 0.5
                    && sum[0] >= chromatic * 0.85
                    && dark < total * 0.08
            })
            .map(|[weight, a, b, lightness]| Hue {
                angle: b.atan2(a),
                chroma: (a / weight).hypot(b / weight),
                lightness: lightness / weight,
            })
            // Pale art (a yellow note) would barely show in white on its
            // color: it keeps its colors on a white tile.
            .filter(|hue| hue.lightness <= 0.8);
        let edge = if edge_weight > 0.0 {
            edge.map(|sum| to_byte(sum / edge_weight))
        } else {
            [0x80; 3]
        };
        Some(Self {
            bounds: [left, top, right, bottom].map(|value| value as u32),
            tiled,
            single,
            pale: !tiled && white >= total * 0.9,
            edge,
        })
    }
}

/// A tile's colors (OKLab), lighter at the top.
#[derive(Clone, Copy, Debug)]
struct Plate {
    top: [f32; 3],
    bottom: [f32; 3],
}

impl Plate {
    /// macOS's white tile.
    const WHITE: Self = Self {
        top: [1.0, 0.0, 0.0],
        bottom: [0.925, 0.0, -0.004],
    };

    /// The tile of the dark style, in OKLab.
    const DARK: Self = Self {
        top: [0.35, 0.001, -0.008],
        bottom: [0.21, 0.001, -0.006],
    };

    /// The tile the art gets when the user chose none.
    fn automatic(glyph: &Glyph) -> Self {
        if glyph.tiled {
            let flat = oklab(glyph.edge.map(|c| f32::from(c) / 255.0));
            return Self {
                top: flat,
                bottom: flat,
            };
        }
        if glyph.pale {
            return Self::DARK;
        }
        let Some(hue) = glyph.single else {
            return Self::WHITE;
        };
        // Vivid, and dark enough for a white glyph.
        let middle = (hue.lightness + 0.04).clamp(0.6, 0.72);
        let chroma = (hue.chroma * 1.2).clamp(0.12, 0.22);
        Self {
            top: in_gamut(middle + 0.09, chroma, hue.angle),
            bottom: in_gamut(middle - 0.07, chroma, hue.angle),
        }
    }

    /// A color the user chose, lit as the automatic ones.
    fn chosen(color: [u8; 3]) -> Self {
        let [lightness, a, b] = oklab(color.map(|c| f32::from(c) / 255.0));
        if lightness > 0.97 {
            return Self::WHITE;
        }
        Self {
            top: [(lightness + 0.07).min(1.0), a, b],
            bottom: [(lightness - 0.06).max(0.0), a, b],
        }
    }

    /// Light enough that art keeps its colors on it, and needs a hairline
    /// to stand out on a light Dock.
    fn light(&self) -> bool {
        (self.top[0] + self.bottom[0]) / 2.0 > 0.8
    }
}

/// `image` on its tile, `side` pixels square, premultiplied: on the color
/// `chosen`, or on the one taken from the art when `None`.
pub fn compose(
    image: &IconImage,
    glyph: &Glyph,
    side: u32,
    chosen: Option<[u8; 3]>,
    style: Style,
) -> IconImage {
    compose_scaled(
        image,
        glyph,
        side,
        chosen,
        style,
        muelle_config::DEFAULT_ICON_TILE_SCALE,
    )
}

/// Like [`compose`], adjusting the squircle's outer margin and inner artwork
/// proportion within the fixed `side × side` slot according to `scale_percent`
/// (`75..=125`, `100` = default).
pub fn compose_scaled(
    image: &IconImage,
    glyph: &Glyph,
    side: u32,
    chosen: Option<[u8; 3]>,
    style: Style,
    scale_percent: u32,
) -> IconImage {
    let plate = match (chosen, style) {
        (Some(color), _) => Plate::chosen(color),
        (None, Style::Light) => Plate::automatic(glyph),
        (None, Style::Dark) => Plate::DARK,
        (None, Style::Tinted(tint)) => Plate::chosen(tint),
    };
    // A color picked by hand is shown as picked, whatever the style.
    let style = if chosen.is_some() {
        Style::Light
    } else {
        style
    };
    let white = glyph
        .single
        .filter(|_| style == Style::Light && !plate.light());
    let size = side as f32;
    let inset = inset_for(scale_percent);
    let tile = size * (1.0 - 2.0 * inset);
    let [left, top, right, bottom] = glyph.bounds;
    let (art_width, art_height) = ((right - left) as f32, (bottom - top) as f32);
    let scale = if glyph.tiled {
        tile / art_width.min(art_height)
    } else {
        let fraction = art_fraction_for(scale_percent, white.is_some());
        tile * fraction / art_width.max(art_height)
    };
    let width = ((art_width * scale).round() as usize).max(1);
    let height = ((art_height * scale).round() as usize).max(1);
    let mut pixels = resize(image, glyph, width, height);
    if let Some(hue) = white {
        whiten(&mut pixels, hue);
    }
    match style {
        Style::Light => {}
        Style::Dark => darken(&mut pixels, width, glyph.tiled),
        Style::Tinted(tint) => tinten(&mut pixels, width, glyph.tiled, tint),
    }
    let art = Art {
        pixels,
        width,
        height,
        // Centered on whole pixels, so the art stays sharp.
        left: (side as i64 - width as i64) / 2,
        top: (side as i64 - height as i64) / 2,
    };
    let glass = matches!(style, Style::Tinted(_));
    paint(side, Tile::new(size, tile), plate, Some(&art), true, glass)
}

/// A small tile of `color` for a menu row, premultiplied.
pub fn swatch(color: [u8; 3], side: u32) -> IconImage {
    let size = side as f32;
    paint(
        side,
        Tile::new(size, size - 2.0),
        Plate::chosen(color),
        None,
        false,
        false,
    )
}

/// Art scaled to its place on the tile, premultiplied RGBA.
struct Art {
    pixels: Vec<[f32; 4]>,
    width: usize,
    height: usize,
    left: i64,
    top: i64,
}

impl Art {
    fn at(&self, x: i64, y: i64) -> [f32; 4] {
        let (x, y) = (x - self.left, y - self.top);
        if x < 0 || y < 0 || x >= self.width as i64 || y >= self.height as i64 {
            return [0.0; 4];
        }
        self.pixels[y as usize * self.width + x as usize]
    }
}

/// The tile, lit from above, with `art` on it and its shadow under it.
fn paint(
    side: u32,
    shape: Tile,
    plate: Plate,
    art: Option<&Art>,
    shadow: bool,
    glass: bool,
) -> IconImage {
    let size = side as f32;
    let light = !glass && plate.light();
    // Glass lets what is behind it through, but never through the art.
    let solid = if glass { GLASS } else { 1.0 };
    let rim = (size / 72.0).max(1.0);
    // Tighten the drop shadow when the tile grows past its default 100% margin
    // so it stays smooth and never clips hard against the bottom of the texture.
    let margin = ((shape.center - shape.half) / size).max(0.0);
    let shadow_fit = (margin / INSET).clamp(0.0, 1.0);
    let (drop, blur) = (
        size * 0.012 * shadow_fit,
        (size * 0.022 * shadow_fit).max(1.0),
    );
    let mut bgra = vec![0u8; (side * side * 4) as usize];
    let top = shape.center - shape.half;
    for y in 0..side {
        let py = y as f32 + 0.5;
        let along = ((py - top) / (2.0 * shape.half)).clamp(0.0, 1.0);
        let lab: [f32; 3] =
            std::array::from_fn(|at| plate.top[at] + (plate.bottom[at] - plate.top[at]) * along);
        let row = srgb(lab);
        // Light catches the top edge more than the bottom.
        let gleam = if light {
            0.0
        } else {
            0.55 * (1.0 - along * 1.6).max(0.0)
        };
        for x in 0..side {
            let px = x as f32 + 0.5;
            let distance = shape.distance(px, py);
            let cover = (0.5 - distance).clamp(0.0, 1.0);
            let shade = if shadow && cover < 1.0 {
                let below = shape.distance(px, py - drop);
                0.26 * solid * (1.0 - smoothstep(-blur, blur, below))
            } else {
                0.0
            };
            if cover <= 0.0 && shade < 0.004 {
                continue;
            }
            // Inside the tile, near its edge: 1 at the edge, 0 a rim inward.
            let edge = (1.0 - (-distance - 0.5) / rim).clamp(0.0, 1.0);
            let mut color = row;
            if light {
                // A hairline, as macOS's white tiles have.
                for channel in &mut color {
                    *channel *= 1.0 - 0.11 * edge;
                }
            } else {
                for channel in &mut color {
                    *channel += (1.0 - *channel) * gleam * edge;
                }
            }
            let ink = art.map_or([0.0; 4], |art| art.at(i64::from(x), i64::from(y)));
            let out = &mut bgra[((y * side + x) * 4) as usize..][..4];
            for (at, channel) in [(2, 0), (1, 1), (0, 2)] {
                out[at] = to_byte((ink[channel] + color[channel] * (1.0 - ink[3]) * solid) * cover);
            }
            // The bright rim of a glass tile.
            let rimmed = if glass { 0.5 * edge } else { 0.0 };
            if rimmed > 0.0 {
                for channel in &mut out[..3] {
                    let part = f32::from(*channel) / 255.0;
                    *channel = to_byte(part + (cover - part) * rimmed);
                }
            }
            let body = cover * (ink[3] + solid * (1.0 - ink[3]));
            let body = body + (cover - body) * rimmed;
            out[3] = to_byte(body + shade * (1.0 - cover));
        }
    }
    IconImage {
        width: side,
        height: side,
        bgra,
    }
}

/// The art inside `glyph`'s outline, premultiplied RGBA, resized to
/// `width` × `height`: averaged over each target pixel when smaller, so a
/// 256-pixel icon stays crisp at 48, and interpolated when larger.
fn resize(image: &IconImage, glyph: &Glyph, width: usize, height: usize) -> Vec<[f32; 4]> {
    let [left, top, right, bottom] = glyph.bounds.map(|value| value as usize);
    let (source_width, source_height) = (right - left, bottom - top);
    let stride = image.width as usize;
    let columns = weights(source_width, width);
    let rows = weights(source_height, height);
    let mut across = vec![[0.0f32; 4]; width * source_height];
    for y in 0..source_height {
        let row = &image.bgra[((top + y) * stride + left) * 4..][..source_width * 4];
        let row = row.as_chunks::<4>().0;
        for (x, taps) in columns.iter().enumerate() {
            across[y * width + x] = blend(taps.iter().map(|&(at, share)| {
                let [b, g, r, a] = row[at];
                ([r, g, b, a].map(|c| f32::from(c) / 255.0), share)
            }));
        }
    }
    let mut out = vec![[0.0f32; 4]; width * height];
    for (y, taps) in rows.iter().enumerate() {
        for x in 0..width {
            out[y * width + x] = blend(
                taps.iter()
                    .map(|&(at, share)| (across[at * width + x], share)),
            );
        }
    }
    out
}

/// The art, already at its size, as a white glyph: its color turned white,
/// shaded by its lightness, and its own white details cut out so the tile
/// shows through, as macOS's Mail and Messages.
fn whiten(pixels: &mut [[f32; 4]], hue: Hue) {
    for pixel in pixels {
        let alpha = pixel[3];
        if alpha < 1.0 / 255.0 {
            *pixel = [0.0; 4];
            continue;
        }
        let [r, g, b] = [pixel[0], pixel[1], pixel[2]];
        let (_, [lightness, a, b]) = pixel_lab(&[b, g, r, alpha].map(to_byte));
        let detail = smoothstep(0.8, 0.93, lightness) * (1.0 - smoothstep(0.035, 0.08, a.hypot(b)));
        // The art's own shading, softened: parts lighter than its color show
        // a little of the tile.
        let lit = ((lightness - hue.lightness) / 0.25).clamp(0.0, 1.0);
        *pixel = [alpha * (1.0 - detail) * (1.0 - 0.3 * lit); 4];
    }
}

fn luma([r, g, b]: [f32; 3]) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn saturation([r, g, b]: [f32; 3]) -> f32 {
    let high = r.max(g).max(b);
    if high <= 0.0 {
        0.0
    } else {
        (high - r.min(g).min(b)) / high
    }
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f32>() / 3.0).sqrt()
}

/// A premultiplied pixel's straight color and opacity.
fn straight([r, g, b, a]: [f32; 4]) -> ([f32; 3], f32) {
    if a <= 0.0 {
        ([0.0; 3], 0.0)
    } else {
        ([r, g, b].map(|c| (c / a).min(1.0)), a)
    }
}

fn repaint(pixels: &mut [[f32; 4]], paint: impl Fn([f32; 3], f32) -> ([f32; 3], f32)) {
    for pixel in pixels {
        let (colour, alpha) = straight(*pixel);
        let (colour, alpha) = paint(colour, alpha);
        *pixel = [
            colour[0] * alpha,
            colour[1] * alpha,
            colour[2] * alpha,
            alpha,
        ];
    }
}

/// How much of a pixel is the picture rather than `back`, from 0 to 1.
fn drawn(colour: [f32; 3], back: [f32; 3]) -> f32 {
    smoothstep(0.08, 0.30, apart(colour, back))
}

/// The plain color behind the picture of art that is a tile of its own, when
/// lifting it off leaves enough of a picture to be recognised.
fn background(pixels: &[[f32; 4]], width: usize) -> Option<[f32; 3]> {
    let width = width.max(1);
    let height = pixels.len() / width;
    // A ring just inside the sides, clear of rounded corners.
    let (dx, dy) = (width / 10 + 1, height / 10 + 1);
    if width <= 2 * dx || height <= 2 * dy {
        return None;
    }
    let at = |x: usize, y: usize| straight(pixels[y * width + x]).0;
    let ring: Vec<[f32; 3]> = (dx..width - dx)
        .flat_map(|x| [at(x, dy), at(x, height - 1 - dy)])
        .chain((dy..height - dy).flat_map(|y| [at(dx, y), at(width - 1 - dx, y)]))
        .collect();
    let mean: [f32; 3] =
        std::array::from_fn(|i| ring.iter().map(|c| c[i]).sum::<f32>() / ring.len() as f32);
    let near = ring.iter().filter(|&&c| apart(c, mean) < 0.16).count();
    if near * 100 < ring.len() * 85 {
        return None;
    }
    let (seen, kept) = pixels
        .iter()
        .map(|&p| straight(p))
        .filter(|&(_, alpha)| alpha > 0.5)
        .fold((0.0, 0.0), |(seen, kept), (colour, _)| {
            (seen + 1.0, kept + drawn(colour, mean))
        });
    (kept > seen * 0.03 && kept < seen * 0.75).then_some(mean)
}

/// The art as it goes on a dark tile.
fn darken(pixels: &mut [[f32; 4]], width: usize, tiled: bool) {
    if tiled {
        let Some(back) = background(pixels, width) else {
            return repaint(pixels, |colour, alpha| (mix([0.0; 3], colour, 0.74), alpha));
        };
        if luma(back) < 0.22 {
            // Dark already.
            return;
        }
        let colourful = saturation(back) > 0.3;
        return repaint(pixels, |colour, alpha| {
            let part = drawn(colour, back);
            // The color the edge pixels had before blending with the back.
            let own: [f32; 3] = std::array::from_fn(|i| {
                ((colour[i] - back[i] * (1.0 - part)) / part.max(0.25)).clamp(0.0, 1.0)
            });
            let neutral = saturation(own) < 0.18;
            // A white picture takes the color its tile had, and black ink
            // turns light.
            let own = if neutral && colourful && luma(own) > 0.65 {
                mix(back, [1.0; 3], (0.45 - luma(back)).max(0.0))
            } else if neutral && luma(own) < 0.35 {
                mix([1.0; 3], own, 0.15)
            } else {
                own
            };
            (own, alpha * part)
        });
    }
    let (count, pale) = pixels
        .iter()
        .map(|&p| straight(p))
        .filter(|&(_, alpha)| alpha > 0.5)
        .fold((0.0, 0.0), |(n, pale), (colour, _)| {
            (n + 1.0, pale + f32::from(luma(colour) > 0.4))
        });
    // A black logo would vanish into the tile. One with light parts shows by
    // those, and turning its black light would hide them.
    if pale < count * 0.04 {
        repaint(pixels, |colour, alpha| {
            if saturation(colour) < 0.25 {
                (mix([1.0; 3], colour, 0.2), alpha)
            } else {
                (colour, alpha)
            }
        });
    }
}

/// The art in light shades of `tint`.
fn tinten(pixels: &mut [[f32; 4]], width: usize, tiled: bool, tint: [u8; 3]) {
    let tint = tint.map(|c| f32::from(c) / 255.0);
    let pale = mix(tint, [1.0; 3], 0.45);
    if tiled && let Some(back) = background(pixels, width) {
        return repaint(pixels, |colour, alpha| {
            let part = drawn(colour, back);
            (mix(pale, [1.0; 3], 0.4 + 0.6 * luma(colour)), alpha * part)
        });
    }
    // The picture's own darkest and lightest, stretched to keep its detail.
    let (low, high) = pixels
        .iter()
        .map(|&p| straight(p))
        .filter(|&(_, alpha)| alpha > 0.5)
        .map(|(colour, _)| luma(colour))
        .fold((1.0_f32, 0.0_f32), |(low, high), v| {
            (low.min(v), high.max(v))
        });
    let level = |colour| {
        if high - low < 0.08 {
            1.0
        } else {
            ((luma(colour) - low) / (high - low)).clamp(0.0, 1.0)
        }
    };
    // Art that is a tile would hide the glass, so it lets more through.
    let (dim, least) = if tiled {
        (mix(tint, [0.0; 3], 0.3), 0.55)
    } else {
        (mix(tint, [1.0; 3], 0.3), 0.5)
    };
    let most = if tiled { 0.95 } else { 1.0 };
    repaint(pixels, |colour, alpha| {
        // The darker, the more the glass shows through, which keeps the
        // light parts of a dark picture legible.
        let v = level(colour);
        (mix(dim, [1.0; 3], v), alpha * (least + (most - least) * v))
    });
}

/// For each of `target` pixels along one side, the `source` pixels it reads
/// and their shares, which add up to 1.
fn weights(source: usize, target: usize) -> Vec<Vec<(usize, f32)>> {
    let ratio = source as f32 / target as f32;
    (0..target)
        .map(|at| {
            if ratio <= 1.0 {
                // Larger: between the two nearest pixels.
                let center = ((at as f32 + 0.5) * ratio - 0.5).max(0.0);
                let first = (center.floor() as usize).min(source - 1);
                let second = (first + 1).min(source - 1);
                let share = center - first as f32;
                return vec![(first, 1.0 - share), (second, share)];
            }
            let (start, end) = (at as f32 * ratio, (at as f32 + 1.0) * ratio);
            let mut taps = Vec::with_capacity(ratio.ceil() as usize + 1);
            let mut x = start.floor() as usize;
            while (x as f32) < end && x < source {
                let covered = (end.min(x as f32 + 1.0) - start.max(x as f32)).max(0.0);
                taps.push((x, covered / ratio));
                x += 1;
            }
            taps
        })
        .collect()
}

fn blend(taps: impl Iterator<Item = ([f32; 4], f32)>) -> [f32; 4] {
    let mut sum = [0.0f32; 4];
    for (pixel, share) in taps {
        for (total, value) in sum.iter_mut().zip(pixel) {
            *total += value * share;
        }
    }
    sum
}

/// The rounded tile, centered in an icon `size` pixels square.
struct Tile {
    center: f32,
    half: f32,
    radius: f32,
}

impl Tile {
    fn new(size: f32, tile: f32) -> Self {
        Self {
            center: size / 2.0,
            half: tile / 2.0,
            radius: tile * RADIUS,
        }
    }

    /// Signed distance from the tile's edge: negative inside.
    fn distance(&self, x: f32, y: f32) -> f32 {
        let inner = self.half - self.radius;
        let qx = (x - self.center).abs() - inner;
        let qy = (y - self.center).abs() - inner;
        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - self.radius
    }
}

fn smoothstep(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A premultiplied BGRA pixel's straight color (sRGB, 0..1) and OKLab, its
/// sRGB curve read from a table: a pixel costs three cube roots.
fn pixel_lab(pixel: &[u8; 4]) -> ([f32; 3], [f32; 3]) {
    static LINEAR: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    let linear = LINEAR.get_or_init(|| std::array::from_fn(|c| to_linear(c as f32 / 255.0)));
    let cover = u32::from(pixel[3]).max(1);
    let straight =
        [pixel[2], pixel[1], pixel[0]].map(|c| ((u32::from(c) * 255 + cover / 2) / cover).min(255));
    (
        straight.map(|c| c as f32 / 255.0),
        linear_oklab(straight.map(|c| linear[c as usize])),
    )
}

fn to_byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// sRGB (0..1) to OKLab.
fn oklab(rgb: [f32; 3]) -> [f32; 3] {
    linear_oklab(rgb.map(to_linear))
}

/// Linear sRGB to OKLab.
fn linear_oklab([r, g, b]: [f32; 3]) -> [f32; 3] {
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

/// OKLab to linear sRGB, unclamped.
fn linear([lightness, a, b]: [f32; 3]) -> [f32; 3] {
    let l = (lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (lightness - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
}

/// OKLab to sRGB (0..1), clamped.
fn srgb(lab: [f32; 3]) -> [f32; 3] {
    linear(lab).map(to_srgb)
}

/// The OKLCh color, its chroma lowered until sRGB can show it, so its hue
/// stays the art's.
fn in_gamut(lightness: f32, chroma: f32, angle: f32) -> [f32; 3] {
    let at = |chroma: f32| [lightness, chroma * angle.cos(), chroma * angle.sin()];
    let fits = |lab| linear(lab).iter().all(|c| (-0.001..=1.001).contains(c));
    if fits(at(chroma)) {
        return at(chroma);
    }
    let (mut low, mut high) = (0.0, chroma);
    for _ in 0..12 {
        let middle = (low + high) / 2.0;
        if fits(at(middle)) {
            low = middle;
        } else {
            high = middle;
        }
    }
    at(low)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A premultiplied `side`-pixel image with `paint` deciding each pixel's
    /// straight color and opacity.
    fn image(side: u32, paint: impl Fn(u32, u32) -> Option<([u8; 3], u8)>) -> IconImage {
        let mut bgra = vec![0; (side * side * 4) as usize];
        for y in 0..side {
            for x in 0..side {
                if let Some(([r, g, b], a)) = paint(x, y) {
                    let pre = |c: u8| (u32::from(c) * u32::from(a) / 255) as u8;
                    bgra[((y * side + x) * 4) as usize..][..4].copy_from_slice(&[
                        pre(b),
                        pre(g),
                        pre(r),
                        a,
                    ]);
                }
            }
        }
        IconImage {
            width: side,
            height: side,
            bgra,
        }
    }

    fn pixel(image: &IconImage, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * image.width + x) * 4) as usize;
        [
            image.bgra[at],
            image.bgra[at + 1],
            image.bgra[at + 2],
            image.bgra[at + 3],
        ]
    }

    /// A tall bar of `color` with a white stripe across it.
    fn bar(color: [u8; 3]) -> IconImage {
        image(256, |x, y| {
            ((96..160).contains(&x) && (40..216).contains(&y)).then(|| {
                if (120..136).contains(&y) {
                    ([0xff; 3], 255)
                } else {
                    (color, 255)
                }
            })
        })
    }

    #[test]
    fn a_full_square_is_its_own_tile_and_a_small_mark_is_not() -> Result<(), &'static str> {
        let square = image(64, |_, _| Some(([0x20, 0x60, 0xd0], 255)));
        let mark = image(64, |x, y| {
            ((20..44).contains(&x) && (8..56).contains(&y)).then_some(([0x20, 0x60, 0xd0], 255))
        });
        let square = Glyph::measure(&square).ok_or("square")?;
        let mark = Glyph::measure(&mark).ok_or("mark")?;
        assert!(square.tiled && square.single.is_none());
        assert!(!mark.tiled);
        assert_eq!(mark.bounds, [20, 8, 44, 56]);
        assert!(Glyph::measure(&image(16, |_, _| None)).is_none());
        Ok(())
    }

    #[test]
    fn soft_shadows_do_not_widen_the_outline() -> Result<(), &'static str> {
        let art = image(64, |x, y| {
            if (16..48).contains(&x) && (16..48).contains(&y) {
                Some(([0xe0, 0x40, 0x30], 255))
            } else if (48..56).contains(&y) {
                Some(([0, 0, 0], 30))
            } else {
                None
            }
        });
        let glyph = Glyph::measure(&art).ok_or("art")?;
        assert_eq!(glyph.bounds, [16, 16, 48, 48]);
        Ok(())
    }

    #[test]
    fn art_in_one_color_becomes_a_white_glyph_on_a_vivid_tile() -> Result<(), &'static str> {
        let art = bar([0x0a, 0x84, 0xff]);
        let glyph = Glyph::measure(&art).ok_or("art")?;
        assert!(glyph.single.is_some());
        let out = compose(&art, &glyph, 96, None, Style::Light);
        // The tile, above the glyph: a clear, vivid blue.
        let [b, g, r, a] = pixel(&out, 48, 12);
        assert_eq!(a, 255);
        assert!(b > 200 && r < 120 && g > 90, "{r} {g} {b}");
        // The glyph: white.
        let [b, g, r, _] = pixel(&out, 48, 30);
        assert!(r > 240 && g > 240 && b > 240, "{r} {g} {b}");
        // Its white stripe is cut out: the tile shows through.
        let [b, _, r, _] = pixel(&out, 48, 48);
        assert!(b > 200 && r < 140, "{r} {b}");
        Ok(())
    }

    #[test]
    fn colorful_art_keeps_its_colors_on_a_white_tile() -> Result<(), &'static str> {
        let art = image(256, |x, y| {
            ((64..192).contains(&x) && (64..192).contains(&y)).then_some(if x < 128 {
                ([0xff, 0x30, 0x30], 255)
            } else {
                ([0x30, 0xc0, 0x30], 255)
            })
        });
        let glyph = Glyph::measure(&art).ok_or("art")?;
        assert!(glyph.single.is_none());
        let out = compose(&art, &glyph, 96, None, Style::Light);
        assert!(pixel(&out, 48, 10)[..3].iter().all(|&c| c > 235));
        let [b, g, r, _] = pixel(&out, 36, 48);
        assert!(r > 220 && g < 90 && b < 90, "red stays red: {r} {g} {b}");
        Ok(())
    }

    #[test]
    fn a_tile_has_clear_corners_a_soft_shadow_and_centered_art() -> Result<(), &'static str> {
        let art = bar([0xff, 0x30, 0x30]);
        let glyph = Glyph::measure(&art).ok_or("art")?;
        let out = compose(&art, &glyph, 96, Some([0x3a, 0x3a, 0x3c]), Style::Light);
        assert_eq!(
            (out.width, out.height, out.bgra.len()),
            (96, 96, 96 * 96 * 4)
        );
        assert_eq!(pixel(&out, 0, 0)[3], 0, "outside the tile");
        let shadow = pixel(&out, 48, 92);
        assert!(
            shadow[3] > 0 && shadow[3] < 90,
            "a shadow under: {shadow:?}"
        );
        assert_eq!(&shadow[..3], &[0, 0, 0]);
        // The glyph is centered on its outline.
        let row: Vec<bool> = (0..96).map(|x| pixel(&out, x, 30)[2] > 200).collect();
        let first = row.iter().position(|&lit| lit).ok_or("art row")?;
        let last = row.iter().rposition(|&lit| lit).ok_or("art row")?;
        assert!((first as i32 + last as i32 - 95).abs() <= 1);
        Ok(())
    }

    #[test]
    fn art_that_is_a_tile_fills_the_tile_without_a_frame() -> Result<(), &'static str> {
        let art = image(256, |x, y| {
            ((24..232).contains(&x) && (24..232).contains(&y)).then_some(([0x20, 0xa0, 0x40], 255))
        });
        let glyph = Glyph::measure(&art).ok_or("art")?;
        assert!(glyph.tiled);
        let out = compose(&art, &glyph, 64, None, Style::Light);
        let inside = pixel(&out, 32, 5);
        assert!(inside[3] > 200 && inside[1] > 120, "{inside:?}");
        assert_eq!(pixel(&out, 1, 1)[3], 0);
        Ok(())
    }

    #[test]
    fn resizing_keeps_the_average_and_vivid_colors_stay_in_gamut() {
        let flat = image(10, |_, _| Some(([0x80, 0x40, 0xff], 255)));
        let expected = [0x80u8, 0x40, 0xff, 0xff].map(|c| f32::from(c) / 255.0);
        let glyph = Glyph {
            bounds: [0, 0, 10, 10],
            tiled: false,
            single: None,
            pale: false,
            edge: [0; 3],
        };
        for side in [3, 7, 10, 23] {
            let out = resize(&flat, &glyph, side, side);
            assert!(
                out.iter()
                    .flatten()
                    .zip(expected.iter().cycle())
                    .all(|(value, expected)| (value - expected).abs() < 1e-4)
            );
        }
        for angle in 0..36 {
            let lab = in_gamut(0.7, 0.3, angle as f32 / 36.0 * std::f32::consts::TAU);
            assert!(linear(lab).iter().all(|c| (-0.002..=1.002).contains(c)));
        }
        let swatch = swatch(PALETTE[7], 20);
        assert_eq!((swatch.width, swatch.bgra.len()), (20, 20 * 20 * 4));
        assert_eq!(pixel(&swatch, 10, 10)[3], 255);
    }

    /// A contact sheet of real icons, original and on tiles, on a light and
    /// a dark Dock: `muelle-tiles.bgra` in the temp folder (BGRA rows).
    #[test]
    #[ignore = "Reads real app icons and writes an image to the temp folder"]
    fn native_contact_sheet_of_real_icons() -> Result<(), Box<dyn std::error::Error>> {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        // SAFETY: Initializes COM for this test thread; never uninitialized.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let user = std::env::var("USERPROFILE")?;
        let ids = [
            r"C:\Windows\explorer.exe".to_owned(),
            r"C:\Windows\System32\notepad.exe".to_owned(),
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe".to_owned(),
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe".to_owned(),
            format!(r"{user}\AppData\Local\Programs\Microsoft VS Code\Code.exe"),
            r"C:\Program Files\Git\git-bash.exe".to_owned(),
            r"C:\Windows\System32\Taskmgr.exe".to_owned(),
            "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".to_owned(),
            "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel"
                .to_owned(),
            crate::recycle_bin::PARSING_NAME.to_owned(),
            r"C:\Windows\System32\cmd.exe".to_owned(),
        ];
        let cache = crate::icon_cache::IconCache::default();
        let icons: Vec<IconImage> = ids
            .iter()
            .filter_map(|id| {
                let variant = if id == crate::recycle_bin::PARSING_NAME {
                    crate::recycle_bin::EMPTY
                } else {
                    ""
                };
                cache
                    .get_variant(id, variant, 256)
                    .ok()
                    .map(|visual| visual.icon)
            })
            .collect();
        assert!(icons.len() >= 6, "only {} icons", icons.len());
        let (cell, pad) = (96u32, 12u32);
        let width = icons.len() as u32 * (cell + pad) + pad;
        let height = 4 * (cell + pad) + pad;
        let mut sheet = vec![0u8; (width * height * 4) as usize];
        let started = std::time::Instant::now();
        let glyphs = icons
            .iter()
            .map(Glyph::measure)
            .collect::<Option<Vec<_>>>()
            .ok_or("empty icon")?;
        let measured = started.elapsed();
        let tiles: Vec<IconImage> = icons
            .iter()
            .zip(&glyphs)
            .map(|(icon, glyph)| compose(icon, glyph, cell, None, Style::Light))
            .collect();
        eprintln!(
            "{} tiles: measured in {measured:?}, composed in {:?}",
            tiles.len(),
            started.elapsed() - measured
        );
        for (band, back) in [(0u32, [0xe6u8, 0xe6, 0xea]), (2, [0x24, 0x24, 0x28])] {
            for y in band * (cell + pad)..(band + 2) * (cell + pad) + pad {
                for x in 0..width {
                    sheet[((y * width + x) * 4) as usize..][..4]
                        .copy_from_slice(&[back[2], back[1], back[0], 255]);
                }
            }
            for (column, (icon, tiled)) in icons.iter().zip(&tiles).enumerate() {
                let glyph = Glyph {
                    bounds: [0, 0, icon.width, icon.height],
                    tiled: false,
                    single: None,
                    pale: false,
                    edge: [0; 3],
                };
                let plain: Vec<u8> = resize(icon, &glyph, 96, 96)
                    .iter()
                    .flat_map(|[r, g, b, a]| [*b, *g, *r, *a].map(to_byte))
                    .collect();
                for (row, pixels) in [(band, plain.as_slice()), (band + 1, tiled.bgra.as_slice())] {
                    let (ox, oy) = (pad + column as u32 * (cell + pad), pad + row * (cell + pad));
                    for y in 0..cell {
                        for x in 0..cell {
                            let source = &pixels[((y * cell + x) * 4) as usize..][..4];
                            let at = (((oy + y) * width + ox + x) * 4) as usize;
                            let cover = 255 - u32::from(source[3]);
                            for channel in 0..3 {
                                sheet[at + channel] = (u32::from(source[channel])
                                    + u32::from(sheet[at + channel]) * cover / 255)
                                    as u8;
                            }
                        }
                    }
                }
            }
        }
        let path = std::env::temp_dir().join("muelle-tiles.bgra");
        std::fs::write(&path, sheet)?;
        eprintln!("{}x{} {}", width, height, path.display());
        Ok(())
    }

    #[test]
    fn dark_and_glass_tiles_keep_the_art_legible() {
        // A blue square with a white mark, as a tile of its own.
        let art = image(64, |x, y| {
            let inside = (20..44).contains(&x) && (20..44).contains(&y);
            Some((if inside { [255; 3] } else { [0, 90, 220] }, 255))
        });
        let Some(glyph) = Glyph::measure(&art) else {
            panic!("no picture");
        };
        let dark = compose(&art, &glyph, 64, None, Style::Dark);
        let [b, g, r, a] = pixel(&dark, 10, 32);
        assert!(a == 255 && r < 100 && g < 100 && b < 100, "a dark tile");
        let [b, _, r, _] = pixel(&dark, 32, 32);
        assert!(b > 180 && r < 100, "its color moved into the mark");
        let glass = compose(&art, &glyph, 64, None, Style::Tinted([200, 40, 40]));
        assert!(
            pixel(&glass, 10, 32)[3] < 200,
            "the tile lets light through"
        );
        let [b, g, r, a] = pixel(&glass, 32, 32);
        assert!(a == 255 && r > 200 && g > 150 && b > 150, "a light mark");
    }

    #[test]
    fn white_art_gets_a_dark_tile_to_show_on() {
        // A white ring, as some apps' whole icon.
        let art = image(64, |x, y| {
            let far = (x as f32 - 32.0).hypot(y as f32 - 32.0);
            (14.0..26.0).contains(&far).then_some(([255; 3], 255))
        });
        let Some(glyph) = Glyph::measure(&art) else {
            panic!("no picture");
        };
        let tile = compose(&art, &glyph, 64, None, Style::Light);
        assert!(pixel(&tile, 32, 32)[2] < 100, "a dark tile");
        assert!(pixel(&tile, 46, 32)[2] > 200, "the white art on it");
    }

    #[test]
    fn tile_scale_adjusts_margin_and_inner_art_within_the_same_slot() {
        assert!((inset_for(100) - INSET).abs() < 1e-6);
        assert!(inset_for(75) > inset_for(100));
        assert!(inset_for(100) > inset_for(125));
        assert!(inset_for(125) > 0.0);
        assert!((art_fraction_for(100, true) - GLYPH_ART).abs() < 1e-6);
        assert!((art_fraction_for(100, false) - COLOR_ART).abs() < 1e-6);
        assert!(art_fraction_for(75, false) < art_fraction_for(100, false));
        assert!(art_fraction_for(100, false) < art_fraction_for(125, false));
        // Rounded-corner diagonal clearance: 1 - 2 * RADIUS * (1 - 1/sqrt(2)) ~= 0.868.
        assert!(art_fraction_for(125, false) < 0.85);

        // A small multi-color icon so we get a white tile with colored inner art.
        let art = image(64, |x, y| {
            let inside = (16..48).contains(&x) && (16..48).contains(&y);
            inside.then_some((if x < 32 { [220, 40, 40] } else { [40, 180, 60] }, 255))
        });
        let Some(glyph) = Glyph::measure(&art) else {
            panic!("no picture");
        };
        let default_tile = compose(&art, &glyph, 96, None, Style::Light);
        let at_100 = compose_scaled(&art, &glyph, 96, None, Style::Light, 100);
        assert_eq!(default_tile.bgra, at_100.bgra);

        let small = compose_scaled(&art, &glyph, 96, None, Style::Light, 75);
        let large = compose_scaled(&art, &glyph, 96, None, Style::Light, 125);
        assert_eq!((small.width, small.height), (96, 96));
        assert_eq!((large.width, large.height), (96, 96));

        let opaque_pixels = |img: &IconImage| -> usize {
            img.bgra
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|px| px[3] >= 240)
                .count()
        };
        let colored_pixels = |img: &IconImage| -> usize {
            img.bgra
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|px| px[3] >= 240 && (px[2].abs_diff(px[1]) > 40))
                .count()
        };
        assert!(opaque_pixels(&small) < opaque_pixels(&at_100));
        assert!(opaque_pixels(&at_100) < opaque_pixels(&large));
        assert!(colored_pixels(&small) < colored_pixels(&at_100));
        assert!(colored_pixels(&at_100) < colored_pixels(&large));
    }
}
