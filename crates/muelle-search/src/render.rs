//! Draws the search window with Direct2D and DirectWrite.

use std::collections::HashMap;

use muelle_config::{Glass, Material};
use muelle_shell::system::icon_font;
use windows::System::DispatcherQueueController;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_PROPERTIES, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_ROUNDED_RECT, ID2D1Bitmap, ID2D1DeviceContext,
    ID2D1RenderTarget, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_ITALIC,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_LIGHT,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_HIT_TEST_METRICS,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows::core::{Interface, PCWSTR, Result, w};
use windows_numerics::Vector2;

mod launch;

use launch::LIFT_ROOM;

use crate::dictionary::{Definition, part_name};
use crate::icons::Icon;
use crate::launchpad::{Hidden, ICON, Slot};
use crate::search::{Kind, Row};
use crate::state::Launch;
use crate::state::{DROP_MS, HOLD_MS, Held};
use crate::strings::Strings;
use crate::surface::Surface;
use crate::textfield::TextField;
use muelle_shell::icons::IconImage;
use muelle_shell::tiles;

/// All sizes are in device independent pixels.
pub(crate) const BAR_HEIGHT: f32 = 56.0;
/// The row of category chips under the search bar.
const CHIPS_HEIGHT: f32 = 36.0;
const CHIP_HEIGHT: f32 = 22.0;
const CHIP_LEFT: f32 = 14.0;
const CHIP_GAP: f32 = 6.0;
const CHIP_PADDING: f32 = 11.0;
const HEADER_HEIGHT: f32 = 26.0;
const ROW_HEIGHT: f32 = 46.0;
const COMPACT_ROW_HEIGHT: f32 = 34.0;
const BOTTOM_PADDING: f32 = 8.0;
/// Space under the search bar when there are no section headings.
const TOP_PADDING: f32 = 2.0;
pub(crate) const TEXT_LEFT: f32 = 58.0;
const MARGIN_RIGHT: f32 = 20.0;
/// Space above and below the text of a full definition.
const PANEL_PADDING: f32 = 8.0;
const PANEL_LEFT: f32 = 22.0;
const PANEL_INDENT: f32 = 46.0;

/// How the window should look, from the settings.
#[derive(Clone, Copy)]
pub struct Look {
    pub width: f32,
    /// One line per result.
    pub compact: bool,
    /// Whether sections have headings.
    pub headers: bool,
    pub dark: bool,
    /// The theme's glass, as the dock's panels are made of it.
    pub material: Material,
    /// Whether the window blurs the desktop behind it, stays translucent
    /// without DWM backdrop blur, or draws an opaque solid background.
    pub glass: Glass,
    /// How solid the glass is, relative to the material's own tint: 1 at the
    /// default setting, less to see more of the desktop.
    pub opacity: f32,
    /// Radius of the window's corners.
    pub corners: f32,
    pub accent: (u8, u8, u8),
    /// The launcher's icon tiles; `None` for the apps' own icons.
    pub tiles: Option<tiles::Style>,
    /// Whether the wallpaper behind the launcher is blurred.
    pub blur: bool,
    /// Whether the wallpaper is behind the launcher, in place of the windows.
    pub mirrored: bool,
    /// How much a wallpaper behind it is dimmed, from 0 to 1.
    pub dim: f32,
}

impl Look {
    fn row_height(&self) -> f32 {
        if self.compact {
            COMPACT_ROW_HEIGHT
        } else {
            ROW_HEIGHT
        }
    }

    fn text_right(&self) -> f32 {
        self.width - MARGIN_RIGHT
    }
}

/// Where each header and row goes.
pub struct Layout {
    headers: Vec<(f32, &'static str)>,
    /// The top and height of each row.
    rows: Vec<(f32, f32)>,
    pub height: f32,
}

impl Layout {
    /// `panel` is the height of a full definition row, and `chips` whether the
    /// category chips are showing.
    pub fn new(rows: &[Row], panel: f32, chips: bool, look: &Look) -> Self {
        let mut headers = Vec::new();
        let mut tops = Vec::new();
        let mut y = BAR_HEIGHT;
        if chips {
            y += CHIPS_HEIGHT;
        }
        let mut section = "";
        if !look.headers && !rows.is_empty() {
            y += TOP_PADDING;
        }
        for row in rows {
            if look.headers && row.section != section {
                section = row.section;
                headers.push((y, section));
                y += HEADER_HEIGHT;
            }
            let height = match row.entry.kind {
                Kind::FullDefinition => panel,
                _ => look.row_height(),
            };
            tops.push((y, height));
            y += height;
        }
        if !rows.is_empty() {
            y += BOTTOM_PADDING;
        }
        Self {
            headers,
            rows: tops,
            height: y,
        }
    }

    pub fn row_at(&self, y: f32) -> Option<usize> {
        self.rows
            .iter()
            .position(|&(top, height)| y >= top && y < top + height)
    }
}

/// How tall the window would be with these rows, apart from any definition.
pub fn fixed_height(rows: usize, headers: usize, look: &Look) -> f32 {
    let headings = if look.headers {
        headers as f32 * HEADER_HEIGHT
    } else {
        TOP_PADDING
    };
    BAR_HEIGHT + CHIPS_HEIGHT + rows as f32 * look.row_height() + headings + BOTTOM_PADDING
}

pub struct View<'a> {
    /// The apps hidden from the launcher.
    pub hidden: &'a Hidden,
    pub strings: &'static Strings,
    /// The category chips, empty when there are none to show.
    pub chips: &'a [(Kind, &'static str)],
    /// The category the results are narrowed to.
    pub only: Option<Kind>,
    /// Whether the chips show their Ctrl shortcuts.
    pub hints: bool,
    pub field: &'a TextField,
    pub rows: &'a [Row],
    pub selected: usize,
    pub caret_visible: bool,
    pub indexing: bool,
    pub look: Look,
    /// Set when the window is the full-screen launcher.
    pub launch: Option<&'a Launch>,
    /// Height of the full definition row, and how far it is scrolled.
    pub panel_height: f32,
    pub panel_scroll: f32,
}

/// A paragraph of a definition, positioned within the panel.
struct Block {
    layout: IDWriteTextLayout,
    x: f32,
    y: f32,
    height: f32,
    muted: bool,
}

struct Palette {
    background: D2D1_COLOR_F,
    /// The window's edge: on glass, a bright line catching the light.
    rim: D2D1_COLOR_F,
    /// Behind the selected row, whose text keeps its colours, as Spotlight
    /// shows it.
    highlight: D2D1_COLOR_F,
    text: D2D1_COLOR_F,
    muted: D2D1_COLOR_F,
    line: D2D1_COLOR_F,
    accent: D2D1_COLOR_F,
    on_accent: D2D1_COLOR_F,
    selection: D2D1_COLOR_F,
    /// Behind chips and badges.
    chip: D2D1_COLOR_F,
    /// The completion in the search bar.
    faint: D2D1_COLOR_F,
}

fn color(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a,
    }
}

/// The glass's tint over the blurred desktop and how much of it covers it,
/// by material, as the dock's panels use them (`scene::Theme`): light enough
/// for the desktop's colours to show through, dense enough for the text.
/// Without glass the tint is drawn solid.
fn tint(material: Material, dark: bool) -> ((u8, u8, u8), f32) {
    match (material, dark) {
        (Material::Standard, false) => ((248, 248, 250), 0.6),
        (Material::Standard, true) => ((32, 32, 36), 0.6),
        (Material::Frosted, false) => ((246, 248, 252), 0.68),
        (Material::Frosted, true) => ((34, 38, 46), 0.66),
        // Barely tinted, light content: still enough under the text.
        (Material::Clear, _) => ((22, 22, 26), 0.52),
        (Material::LiquidGlass, false) => ((245, 249, 255), 0.5),
        (Material::LiquidGlass, true) => ((24, 30, 40), 0.56),
    }
}

fn background(look: &Look) -> D2D1_COLOR_F {
    let ((r, g, b), cover) = tint(look.material, look.dark);
    let alpha = if look.glass.is_translucent() {
        (cover * look.opacity).clamp(0.12, 0.97)
    } else {
        1.0
    };
    color(r, g, b, alpha)
}

impl Palette {
    fn new(look: &Look) -> Self {
        let (r, g, b) = look.accent;
        let accent = color(r, g, b, 1.0);
        let on_accent = color(255, 255, 255, 1.0);
        let background = background(look);
        let translucent = look.glass.is_translucent();
        if look.dark {
            Self {
                background,
                rim: color(255, 255, 255, if translucent { 0.2 } else { 0.12 }),
                highlight: color(r, g, b, 0.36),
                text: color(242, 242, 245, 1.0),
                // Bright enough over a light wallpaper seen through the glass.
                muted: color(188, 188, 196, 1.0),
                line: color(255, 255, 255, 0.12),
                accent,
                on_accent,
                selection: color(r, g, b, 0.6),
                chip: color(255, 255, 255, 0.10),
                faint: color(242, 242, 245, 0.42),
            }
        } else {
            Self {
                background,
                rim: if translucent {
                    color(255, 255, 255, 0.65)
                } else {
                    color(0, 0, 0, 0.12)
                },
                highlight: color(r, g, b, 0.18),
                text: color(28, 28, 30, 1.0),
                muted: color(98, 98, 106, 1.0),
                line: color(0, 0, 0, 0.12),
                accent,
                on_accent,
                selection: color(r, g, b, 0.28),
                chip: color(0, 0, 0, 0.07),
                faint: color(28, 28, 30, 0.42),
            }
        }
    }
}

struct Formats {
    query: IDWriteTextFormat,
    status: IDWriteTextFormat,
    chip: IDWriteTextFormat,
    header: IDWriteTextFormat,
    name: IDWriteTextFormat,
    detail: IDWriteTextFormat,
    /// The detail beside the name in compact rows.
    aside: IDWriteTextFormat,
    glyph: IDWriteTextFormat,
    /// Names under the launcher's icons.
    label: IDWriteTextFormat,
    /// The launcher's section titles.
    section: IDWriteTextFormat,
    search_glyph: IDWriteTextFormat,
    word: IDWriteTextFormat,
    part: IDWriteTextFormat,
    sense: IDWriteTextFormat,
    similar: IDWriteTextFormat,
    example: IDWriteTextFormat,
}

/// What one frame draws with.
struct Target {
    surface: ID2D1RenderTarget,
    brush: ID2D1SolidColorBrush,
    /// Icons uploaded to the surface's device.
    bitmaps: HashMap<String, ID2D1Bitmap>,
}

pub struct Renderer {
    /// The compositor needs it for as long as it is used.
    _queue: DispatcherQueueController,
    dwrite: IDWriteFactory,
    formats: Formats,
    surface: Option<Surface>,
    /// Icons uploaded to `surface`'s device.
    bitmaps: HashMap<String, ID2D1Bitmap>,
    icons: HashMap<String, Icon>,
    /// The laid out text of the current definition.
    blocks: Vec<Block>,
    /// Cached chip rectangles keyed by their static label slices.
    chip_cache: (Vec<&'static str>, Vec<D2D_RECT_F>),
    /// The launcher's page on screen, and whether turning it is animated.
    page: Option<usize>,
    slides: bool,
    /// The held icon on screen, to animate each change once.
    lift: Option<(Slot, Held)>,
}

impl Renderer {
    pub fn new() -> Result<Self> {
        unsafe {
            let queue = CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_NONE,
            })?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let text = |family: PCWSTR, size: f32, weight: DWRITE_FONT_WEIGHT| {
                make_format(&dwrite, family, size, weight)
            };
            let formats = Formats {
                query: text(w!("Segoe UI"), 22.0, DWRITE_FONT_WEIGHT_LIGHT)?,
                status: text(w!("Segoe UI"), 12.0, DWRITE_FONT_WEIGHT_NORMAL)?,
                chip: text(w!("Segoe UI"), 11.5, DWRITE_FONT_WEIGHT_NORMAL)?,
                header: text(w!("Segoe UI"), 11.5, DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
                name: text(w!("Segoe UI"), 14.5, DWRITE_FONT_WEIGHT_NORMAL)?,
                detail: text(w!("Segoe UI"), 11.5, DWRITE_FONT_WEIGHT_NORMAL)?,
                aside: text(w!("Segoe UI"), 11.5, DWRITE_FONT_WEIGHT_NORMAL)?,
                glyph: text(icon_font(), 20.0, DWRITE_FONT_WEIGHT_NORMAL)?,
                label: text(w!("Segoe UI"), 13.0, DWRITE_FONT_WEIGHT_NORMAL)?,
                section: text(w!("Segoe UI"), 14.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
                search_glyph: text(icon_font(), 22.0, DWRITE_FONT_WEIGHT_NORMAL)?,
                word: make_paragraph(&dwrite, 20.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, false)?,
                part: make_paragraph(&dwrite, 12.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, false)?,
                similar: make_paragraph(&dwrite, 11.5, DWRITE_FONT_WEIGHT_NORMAL, false)?,
                sense: make_paragraph(&dwrite, 13.5, DWRITE_FONT_WEIGHT_NORMAL, false)?,
                example: make_paragraph(&dwrite, 12.5, DWRITE_FONT_WEIGHT_NORMAL, true)?,
            };
            formats
                .status
                .SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            formats
                .aside
                .SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            formats
                .chip
                .SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            formats
                .glyph
                .SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            formats
                .search_glyph
                .SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            formats
                .label
                .SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            Ok(Self {
                _queue: queue,
                dwrite,
                formats,
                surface: None,
                bitmaps: HashMap::new(),
                icons: HashMap::new(),
                blocks: Vec::new(),
                chip_cache: (Vec::new(), Vec::new()),
                page: None,
                slides: false,
                lift: None,
            })
        }
    }

    /// Lays out the definition to be shown in full in a window `width` wide.
    pub fn set_definition(
        &mut self,
        definition: Option<&Definition>,
        width: f32,
        strings: &Strings,
    ) {
        self.blocks = definition
            .and_then(|d| self.lay_out(d, width - MARGIN_RIGHT, strings).ok())
            .unwrap_or_default();
    }

    /// Height needed to show the whole definition.
    pub fn definition_height(&self) -> f32 {
        self.blocks
            .last()
            .map_or(0.0, |b| b.y + b.height + 2.0 * PANEL_PADDING)
    }

    fn lay_out(
        &self,
        definition: &Definition,
        right: f32,
        strings: &Strings,
    ) -> Result<Vec<Block>> {
        let mut blocks = Vec::new();
        let mut y = 0.0;
        // `advance` is false for a number that sits beside the next paragraph.
        let mut add = |text: &str,
                       format: &IDWriteTextFormat,
                       x: f32,
                       gap: f32,
                       muted: bool,
                       advance: bool|
         -> Result<()> {
            let text: Vec<u16> = text.encode_utf16().collect();
            unsafe {
                let layout = self
                    .dwrite
                    .CreateTextLayout(&text, format, right - x, 10_000.0)?;
                let mut metrics = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut metrics)?;
                y += gap;
                blocks.push(Block {
                    layout,
                    x,
                    y,
                    height: metrics.height,
                    muted,
                });
                if advance {
                    y += metrics.height;
                }
            }
            Ok(())
        };

        let formats = &self.formats;
        add(
            &definition.word,
            &formats.word,
            PANEL_LEFT,
            0.0,
            false,
            true,
        )?;
        for group in &definition.groups {
            let part = part_name(group.part, strings);
            let title = if group.word == definition.word {
                part.to_string()
            } else {
                format!("{part}  \u{00B7}  {}", group.word)
            };
            add(&title, &formats.part, PANEL_LEFT, 12.0, true, true)?;
            for (number, sense) in group.senses.iter().enumerate() {
                let number = format!("{}.", number + 1);
                add(&number, &formats.sense, PANEL_LEFT, 6.0, true, false)?;
                add(
                    &sense.meaning,
                    &formats.sense,
                    PANEL_INDENT,
                    0.0,
                    false,
                    true,
                )?;
                for example in sense.examples.iter().take(2) {
                    let quoted = format!("\u{201C}{example}\u{201D}");
                    add(&quoted, &formats.example, PANEL_INDENT, 1.0, true, true)?;
                }
                if !sense.synonyms.is_empty() {
                    let similar = strings
                        .similar
                        .replace("{list}", &sense.synonyms.join(", "));
                    add(&similar, &formats.similar, PANEL_INDENT, 2.0, true, true)?;
                }
            }
        }
        Ok(blocks)
    }

    /// Where each category chip goes, cached across frames while labels match.
    fn chip_areas(&mut self, chips: &[(Kind, &'static str)]) -> &[D2D_RECT_F] {
        let matches = self.chip_cache.0.len() == chips.len()
            && self
                .chip_cache
                .0
                .iter()
                .zip(chips)
                .all(|(&cached, &(_, label))| std::ptr::eq(cached, label) || cached == label);
        if !matches {
            let top = BAR_HEIGHT + (CHIPS_HEIGHT - CHIP_HEIGHT) / 2.0;
            let mut left = CHIP_LEFT;
            self.chip_cache.0.clear();
            self.chip_cache.1.clear();
            for &(_, label) in chips {
                let measured = text_width(&self.dwrite, label, &self.formats.chip);
                let width = measured.unwrap_or(80.0) + 2.0 * CHIP_PADDING;
                self.chip_cache.0.push(label);
                self.chip_cache
                    .1
                    .push(rect(left, top, left + width, top + CHIP_HEIGHT));
                left += width + CHIP_GAP;
            }
        }
        &self.chip_cache.1
    }

    /// The chip at a point.
    pub fn chip_at(&mut self, chips: &[(Kind, &'static str)], x: f32, y: f32) -> Option<Kind> {
        self.chip_areas(chips)
            .iter()
            .zip(chips)
            .find(|(a, _)| x >= a.left && x < a.right && y >= a.top && y < a.bottom)
            .map(|(_, &(kind, _))| kind)
    }

    pub fn add_icon(&mut self, key: String, icon: Icon) {
        self.icons.insert(key, icon);
    }

    /// Drops the icons `stays` does not answer for.
    pub fn retain_icons(&mut self, stays: impl Fn(&str) -> bool) {
        self.icons.retain(|key, _| stays(key));
    }

    pub fn clear_icons(&mut self) {
        self.icons.clear();
        self.bitmaps.clear();
    }

    /// Lets go of the drawing surface and what the graphics device holds for
    /// it; the next paint makes them again. Icons already read are kept.
    pub fn release(&mut self) {
        self.bitmaps.clear();
        self.surface = None;
        self.page = None;
    }

    /// Forgets the page last shown, so that opening the launcher does not
    /// slide from it.
    pub fn reset_pages(&mut self, slides: bool) {
        self.page = None;
        self.lift = None;
        self.slides = slides;
    }

    /// Animates what has been painted in or out. Without a picture there is
    /// nothing to move, and a failure only loses the animation.
    pub fn animate(&self, entering: bool) {
        if let Some(surface) = &self.surface {
            let _ = surface.animate(entering);
        }
    }

    /// Ends any animation, with the picture shown or unseen.
    pub fn settle(&self, shown: bool) {
        if let Some(surface) = &self.surface {
            let _ = surface.settle(shown);
        }
    }

    pub fn paint(&mut self, window: HWND, scale: f32, view: &View) {
        // A lost graphics device makes drawing fail; rebuild and try once more.
        for _ in 0..2 {
            if self.try_paint(window, scale, view).is_ok() {
                return;
            }
            self.release();
        }
    }

    fn try_paint(&mut self, window: HWND, scale: f32, view: &View) -> Result<()> {
        let mut client = RECT::default();
        unsafe { GetClientRect(window, &mut client)? };
        let size = (
            (client.right - client.left).max(1),
            (client.bottom - client.top).max(1),
        );
        let chip_areas = self.chip_areas(view.chips).to_vec();
        let surface = match &mut self.surface {
            Some(surface) => surface,
            None => self.surface.insert(Surface::new(window)?),
        };
        let paints = Paints {
            dwrite: &self.dwrite,
            formats: &self.formats,
            icons: &self.icons,
            blocks: &self.blocks,
            look: view.look,
        };
        let bitmaps = &mut self.bitmaps;
        let corners = if view.launch.is_some() {
            0.0
        } else {
            view.look.corners
        };
        // A wallpaper shows sharp by leaving the blur out.
        let blurred = view.look.glass.has_backdrop()
            && (view.launch.is_none() || !view.look.mirrored || view.look.blur);
        surface.draw(size, scale, corners, blurred, |context| {
            paints.on(context, bitmaps, |painter| painter.draw(view, &chip_areas))
        })?;
        // The launcher's grid is a layer of its own, unless a search covers it.
        let Some(launch) = view.launch.filter(|_| view.field.is_empty()) else {
            self.page = None;
            self.lift = None;
            surface.hide_lift()?;
            return surface.hide_pages();
        };
        let turned = self.page.filter(|&page| self.slides && page != launch.page);
        if turned.is_some() {
            surface.turn_page();
        }
        surface.draw_page(size, scale, |context| {
            paints.on(context, bitmaps, |painter| painter.draw_page(view, launch))
        })?;
        if let Some(from) = turned {
            // A column's width between one page's grid and the next.
            let screen = launch.screen();
            let grid = screen.headings.last().map_or(launch.width, |h| h.1.width);
            let towards = if launch.page > from { 1.0 } else { -1.0 };
            surface.slide(towards, (grid + 172.0) * scale)?;
        }
        self.page = Some(launch.page);
        let held = launch.hold.and_then(|(slot, held)| {
            let entry = launch.entry(slot)?;
            let area = launch.screen().area(slot)?;
            Some((slot, held, entry, area))
        });
        let Some((slot, held, entry, area)) = held else {
            self.lift = None;
            return surface.hide_lift();
        };
        // The icon's place in its cell, with room for its shadow.
        let side = ICON + 2.0 * LIFT_ROOM;
        let at = (
            (area.left + (area.width - side) / 2.0) * scale,
            (area.top + 10.0 - LIFT_ROOM) * scale,
        );
        // On whole pixels, with the rest of the way drawn, so the icon does
        // not shift when it goes back onto the page.
        let whole = (at.0.floor(), at.1.floor());
        let rest = ((at.0 - whole.0) / scale, (at.1 - whole.1) / scale);
        // Another icon starts from rest.
        if self.lift.is_some_and(|(before, _)| before != slot) {
            surface.hide_lift()?;
        }
        surface.draw_lift(whole, (side * scale).ceil() as i32 + 1, scale, |context| {
            paints.on(context, bitmaps, |painter| painter.draw_held(entry, rest))
        })?;
        if self.lift != Some((slot, held)) && self.slides {
            match held {
                Held::Pressed => surface.press(HOLD_MS)?,
                Held::Open => surface.pop()?,
                Held::Dropping => surface.drop_back(DROP_MS)?,
            }
        }
        self.lift = Some((slot, held));
        Ok(())
    }
}

/// What every layer of a frame is painted from.
struct Paints<'a> {
    dwrite: &'a IDWriteFactory,
    formats: &'a Formats,
    icons: &'a HashMap<String, Icon>,
    blocks: &'a [Block],
    look: Look,
}

impl Paints<'_> {
    fn on(
        &self,
        context: &ID2D1RenderTarget,
        bitmaps: &mut HashMap<String, ID2D1Bitmap>,
        paint: impl FnOnce(&mut Painter) -> Result<()>,
    ) -> Result<()> {
        // SAFETY: A brush of the context being drawn on.
        let brush = unsafe { context.CreateSolidColorBrush(&color(0, 0, 0, 1.0), None)? };
        let mut target = Target {
            surface: context.clone(),
            brush,
            bitmaps: std::mem::take(bitmaps),
        };
        let drawn = paint(&mut Painter {
            target: &mut target,
            dwrite: self.dwrite,
            formats: self.formats,
            icons: self.icons,
            blocks: self.blocks,
            palette: Palette::new(&self.look),
            look: self.look,
        });
        *bitmaps = target.bitmaps;
        drawn
    }
}

fn make_format(
    dwrite: &IDWriteFactory,
    family: PCWSTR,
    size: f32,
    weight: DWRITE_FONT_WEIGHT,
) -> Result<IDWriteTextFormat> {
    unsafe {
        let format = dwrite.CreateTextFormat(
            family,
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("en-us"),
        )?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        let trimming = DWRITE_TRIMMING {
            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
            ..Default::default()
        };
        let ellipsis = dwrite.CreateEllipsisTrimmingSign(&format)?;
        format.SetTrimming(&trimming, &ellipsis)?;
        Ok(format)
    }
}

/// A format for wrapped text in the definition panel.
fn make_paragraph(
    dwrite: &IDWriteFactory,
    size: f32,
    weight: DWRITE_FONT_WEIGHT,
    italic: bool,
) -> Result<IDWriteTextFormat> {
    let style = if italic {
        DWRITE_FONT_STYLE_ITALIC
    } else {
        DWRITE_FONT_STYLE_NORMAL
    };
    unsafe {
        dwrite.CreateTextFormat(
            w!("Segoe UI"),
            None,
            weight,
            style,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("en-us"),
        )
    }
}

fn text_width(dwrite: &IDWriteFactory, text: &str, format: &IDWriteTextFormat) -> Result<f32> {
    let text: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let layout = dwrite.CreateTextLayout(&text, format, 10_000.0, ROW_HEIGHT)?;
        // Measured from the left, whatever the format's alignment.
        layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
        let mut metrics = DWRITE_TEXT_METRICS::default();
        layout.GetMetrics(&mut metrics)?;
        Ok(metrics.widthIncludingTrailingWhitespace.ceil())
    }
}

/// What follows the typed text in the search bar: the rest of the selected
/// result's name when it starts that way, and what or which the result is.
fn completion(typed: &str, row: &Row, strings: &Strings) -> Option<String> {
    let entry = &row.entry;
    let about = match entry.kind {
        Kind::App => strings.application,
        Kind::Setting => strings.system_settings,
        Kind::Folder => strings.folders,
        Kind::File => strings.documents,
        Kind::Calculator => strings.calculator,
        Kind::Definition => strings.definition,
        Kind::Web | Kind::Notice | Kind::FullDefinition | Kind::Url => return None,
    };
    let mut name = entry.name.chars();
    let starts = typed.chars().all(|c| {
        name.next()
            .is_some_and(|n| n.to_lowercase().eq(c.to_lowercase()))
    });
    Some(if starts {
        let rest: String = name.collect();
        format!("{rest}  \u{2014}  {about}")
    } else {
        format!("  \u{2014}  {}", entry.name)
    })
}

fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    }
}

/// Segoe Fluent Icons code points, used when there is no shell icon.
fn glyph(kind: Kind) -> &'static str {
    match kind {
        Kind::App => "\u{E71D}",
        Kind::Setting => "\u{E713}",
        Kind::Folder => "\u{E8B7}",
        Kind::File => "\u{E7C3}",
        Kind::Calculator => "\u{E8EF}",
        Kind::Url => "\u{E774}",
        Kind::Web => "\u{E721}",
        Kind::Definition | Kind::FullDefinition => "\u{E82D}",
        Kind::Notice => "\u{E946}",
    }
}

/// Borrowed pieces needed during one frame.
struct Painter<'a> {
    target: &'a mut Target,
    dwrite: &'a IDWriteFactory,
    formats: &'a Formats,
    icons: &'a HashMap<String, Icon>,
    blocks: &'a [Block],
    palette: Palette,
    look: Look,
}

impl Painter<'_> {
    fn text(&self, text: &str, format: &IDWriteTextFormat, area: D2D_RECT_F, color: D2D1_COLOR_F) {
        let text: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            self.target.brush.SetColor(&color);
            self.target.surface.DrawText(
                &text,
                format,
                &area,
                &self.target.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    fn fill(&self, area: D2D_RECT_F, radius: f32, color: D2D1_COLOR_F) {
        unsafe {
            self.target.brush.SetColor(&color);
            let rounded = D2D1_ROUNDED_RECT {
                rect: area,
                radiusX: radius,
                radiusY: radius,
            };
            self.target
                .surface
                .FillRoundedRectangle(&rounded, &self.target.brush);
        }
    }

    /// A thin edge, which tells the window apart from what is behind it.
    fn draw_rim(&self) {
        // SAFETY: Drawing on the surface of the frame in progress.
        unsafe {
            let size = self.target.surface.GetSize();
            let rim = D2D1_ROUNDED_RECT {
                rect: rect(
                    0.5,
                    0.5,
                    self.look.width.min(size.width) - 0.5,
                    size.height - 0.5,
                ),
                radiusX: (self.look.corners - 0.5).max(0.0),
                radiusY: (self.look.corners - 0.5).max(0.0),
            };
            self.target.brush.SetColor(&self.palette.rim);
            self.target
                .surface
                .DrawRoundedRectangle(&rim, &self.target.brush, 1.0, None);
        }
    }

    fn draw_chips(&self, view: &View, areas: &[D2D_RECT_F]) {
        for (index, (&(kind, label), &area)) in view.chips.iter().zip(areas).enumerate() {
            let (back, front) = if view.only == Some(kind) {
                (self.palette.accent, self.palette.on_accent)
            } else {
                (self.palette.chip, self.palette.muted)
            };
            self.fill(area, CHIP_HEIGHT / 2.0, back);
            if view.hints {
                let key = format!("Ctrl {}", index + 1);
                self.text(&key, &self.formats.chip, area, front);
            } else {
                self.text(label, &self.formats.chip, area, front);
            }
        }
    }

    fn draw(&mut self, view: &View, chip_areas: &[D2D_RECT_F]) -> Result<()> {
        if let Some(launch) = view.launch {
            return self.draw_launchpad(view, launch, chip_areas);
        }
        unsafe {
            self.target.surface.Clear(Some(&self.palette.background));
        }
        self.draw_rim();
        self.draw_contents(view, chip_areas)
    }

    /// The search field and its results.
    fn draw_contents(&mut self, view: &View, chip_areas: &[D2D_RECT_F]) -> Result<()> {
        self.draw_search_bar(view)?;

        if view.rows.is_empty() {
            return Ok(());
        }
        let width = self.look.width;
        self.fill(
            rect(0.0, BAR_HEIGHT - 1.0, width, BAR_HEIGHT),
            0.0,
            self.palette.line,
        );
        self.draw_chips(view, chip_areas);
        let chips = !view.chips.is_empty();
        let layout = Layout::new(view.rows, view.panel_height, chips, &self.look);
        for &(top, title) in &layout.headers {
            let area = rect(18.0, top + 3.0, self.look.text_right(), top + HEADER_HEIGHT);
            self.text(title, &self.formats.header, area, self.palette.muted);
        }
        for (index, (row, &(top, height))) in view.rows.iter().zip(&layout.rows).enumerate() {
            let selected = index == view.selected;
            if row.entry.kind == Kind::FullDefinition {
                self.draw_definition(top, height, view.panel_scroll, selected);
                continue;
            }
            // A message cannot be opened, so it is never highlighted.
            if selected && row.entry.kind != Kind::Notice {
                self.fill(
                    rect(8.0, top, width - 8.0, top + height),
                    12.0,
                    self.palette.highlight,
                );
            }
            let (main, secondary) = (self.palette.text, self.palette.muted);
            let icon_area = if self.look.compact {
                rect(21.0, top + 5.0, 45.0, top + 29.0)
            } else {
                rect(18.0, top + 8.0, 48.0, top + 38.0)
            };
            if !self.draw_icon(&row.entry.target, icon_area)? {
                self.text(glyph(row.entry.kind), &self.formats.glyph, icon_area, main);
            }
            let mut right = self.look.text_right();
            if let Some(badge) = &row.badge {
                let width = self.text_width(badge, &self.formats.chip)? + 12.0;
                let middle = top + height / 2.0;
                let area = rect(right - width, middle - 9.0, right, middle + 9.0);
                self.fill(area, 5.0, self.palette.chip);
                self.text(badge, &self.formats.chip, area, secondary);
                right -= width + 12.0;
            }
            let name = &row.entry.name;
            let detail = row.entry.detail(view.strings);
            if self.look.compact {
                // The detail takes whatever the name leaves free.
                let span = right - TEXT_LEFT;
                let used = self.text_width(name, &self.formats.name)?;
                let split = TEXT_LEFT + used.min(span * 0.62);
                let name_area = rect(TEXT_LEFT, top, split + 1.0, top + height);
                self.text(name, &self.formats.name, name_area, main);
                let detail_area = rect(split + 16.0, top + 1.0, right, top + height);
                self.text(&detail, &self.formats.aside, detail_area, secondary);
            } else if detail.is_empty() {
                // A single line, such as a message, sits level with its icon.
                let name_area = rect(TEXT_LEFT, top, right, top + height);
                self.text(name, &self.formats.name, name_area, main);
            } else {
                let name_area = rect(TEXT_LEFT, top + 3.0, right, top + 26.0);
                self.text(name, &self.formats.name, name_area, main);
                let detail_area = rect(TEXT_LEFT, top + 24.0, right, top + 42.0);
                self.text(&detail, &self.formats.detail, detail_area, secondary);
            }
        }
        Ok(())
    }

    fn text_width(&self, text: &str, format: &IDWriteTextFormat) -> Result<f32> {
        text_width(self.dwrite, text, format)
    }

    fn draw_definition(&self, top: f32, height: f32, scroll: f32, selected: bool) {
        if selected {
            self.fill(
                rect(8.0, top + 4.0, 11.0, top + height - 4.0),
                1.5,
                self.palette.accent,
            );
        }
        unsafe {
            self.target.surface.PushAxisAlignedClip(
                &rect(0.0, top, self.look.width, top + height),
                Default::default(),
            );
        }
        let origin = top + PANEL_PADDING - scroll;
        for block in self.blocks {
            let y = origin + block.y;
            if y + block.height < top || y > top + height {
                continue;
            }
            let color = if block.muted {
                self.palette.muted
            } else {
                self.palette.text
            };
            unsafe {
                self.target.brush.SetColor(&color);
                self.target.surface.DrawTextLayout(
                    Vector2 { X: block.x, Y: y },
                    &block.layout,
                    &self.target.brush,
                    Default::default(),
                );
            }
        }
        unsafe { self.target.surface.PopAxisAlignedClip() };

        // A scroll bar, when there is more than fits.
        let total = self.blocks.last().map_or(0.0, |b| b.y + b.height) + 2.0 * PANEL_PADDING;
        if total > height + 0.5 {
            let thumb = (height * height / total).max(24.0);
            let offset = (height - thumb) * (scroll / (total - height)).clamp(0.0, 1.0);
            self.fill(
                rect(
                    self.look.width - 9.0,
                    top + offset,
                    self.look.width - 5.0,
                    top + offset + thumb,
                ),
                2.0,
                self.palette.line,
            );
        }
    }

    fn draw_search_bar(&self, view: &View) -> Result<()> {
        self.text(
            "\u{E721}",
            &self.formats.search_glyph,
            rect(14.0, 0.0, 50.0, BAR_HEIGHT),
            self.palette.muted,
        );
        let mut right = self.look.text_right();
        if view.indexing {
            self.text(
                view.strings.indexing,
                &self.formats.status,
                rect(right - 80.0, 0.0, right, BAR_HEIGHT),
                self.palette.muted,
            );
            right -= 90.0;
        }

        let text: Vec<u16> = view.field.text().encode_utf16().collect();
        unsafe {
            // Wide enough that the query is never trimmed; it scrolls instead.
            let layout =
                self.dwrite
                    .CreateTextLayout(&text, &self.formats.query, 100_000.0, BAR_HEIGHT)?;
            let x_of = |position: u32| -> Result<f32> {
                let (mut x, mut y) = (0.0, 0.0);
                let mut metrics = DWRITE_HIT_TEST_METRICS::default();
                layout.HitTestTextPosition(position, false, &mut x, &mut y, &mut metrics)?;
                Ok(x)
            };
            let caret = x_of(view.field.caret_utf16())?;
            let scroll = (caret - (right - TEXT_LEFT - 2.0)).max(0.0);
            let origin = TEXT_LEFT - scroll;

            self.target.surface.PushAxisAlignedClip(
                &rect(TEXT_LEFT - 1.0, 0.0, right, BAR_HEIGHT),
                Default::default(),
            );
            let selection = match view.field.selection_utf16() {
                Some((start, end)) => x_of(start).and_then(|a| Ok((a, x_of(end)?))).map(Some),
                None => Ok(None),
            };
            if let Ok(Some((start, end))) = selection {
                self.fill(
                    rect(origin + start, 13.0, origin + end, BAR_HEIGHT - 13.0),
                    3.0,
                    self.palette.selection,
                );
            }
            if view.field.is_empty() {
                self.text(
                    view.strings.placeholder,
                    &self.formats.query,
                    rect(TEXT_LEFT + 4.0, 0.0, right, BAR_HEIGHT),
                    self.palette.muted,
                );
            } else {
                // The completion only makes sense after the last character.
                let typed = view.field.text();
                let at_end = scroll == 0.0
                    && view.field.selection_utf16().is_none()
                    && view.field.caret_utf16() as usize == text.len();
                let selected = view.rows.get(view.selected).filter(|_| at_end);
                if let Some(rest) = selected.and_then(|row| completion(&typed, row, view.strings)) {
                    let after = origin + caret;
                    if after < right {
                        let area = rect(after, 0.0, right, BAR_HEIGHT);
                        self.text(&rest, &self.formats.query, area, self.palette.faint);
                    }
                }
                self.target.brush.SetColor(&self.palette.text);
                self.target.surface.DrawTextLayout(
                    Vector2 { X: origin, Y: 0.0 },
                    &layout,
                    &self.target.brush,
                    Default::default(),
                );
            }
            if view.caret_visible {
                self.fill(
                    rect(
                        origin + caret,
                        14.0,
                        origin + caret + 1.5,
                        BAR_HEIGHT - 14.0,
                    ),
                    0.0,
                    self.palette.text,
                );
            }
            self.target.surface.PopAxisAlignedClip();
            selection.map(|_| ())
        }
    }

    /// The icon for `key` on this surface, if it has been loaded.
    fn bitmap(&mut self, key: &str) -> Result<Option<ID2D1Bitmap>> {
        self.kept(key, None)
    }

    /// The same on its tile, `side` pixels square, as the dock draws it.
    fn kept(
        &mut self,
        key: &str,
        tile: Option<(tiles::Style, u32)>,
    ) -> Result<Option<ID2D1Bitmap>> {
        let cache = match tile {
            None => key.to_string(),
            Some((style, side)) => format!("{style:?}|{side}|{key}"),
        };
        if !self.target.bitmaps.contains_key(&cache) {
            let Some(icon) = self.icons.get(key) else {
                return Ok(None);
            };
            let composed = tile.and_then(|(style, side)| {
                let image = IconImage {
                    width: icon.width,
                    height: icon.height,
                    bgra: icon.pixels.clone(),
                };
                let glyph = tiles::Glyph::measure(&image)?;
                Some(tiles::compose(&image, &glyph, side, None, style))
            });
            let (width, height, pixels) = match &composed {
                Some(image) => (image.width, image.height, &image.bgra),
                None => (icon.width, icon.height, &icon.pixels),
            };
            let properties = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            let size = D2D_SIZE_U { width, height };
            let bitmap = unsafe {
                self.target.surface.CreateBitmap(
                    size,
                    Some(pixels.as_ptr() as *const _),
                    width * 4,
                    &properties,
                )?
            };
            self.target.bitmaps.insert(cache.clone(), bitmap);
        }
        Ok(self.target.bitmaps.get(&cache).cloned())
    }

    /// Draws part or all of a bitmap, scaled smoothly.
    fn draw_bitmap(
        &self,
        bitmap: &ID2D1Bitmap,
        area: D2D_RECT_F,
        source: Option<D2D_RECT_F>,
    ) -> Result<()> {
        let context: ID2D1DeviceContext = self.target.surface.cast()?;
        unsafe {
            context.DrawBitmap(
                bitmap,
                Some(&area),
                1.0,
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                source.as_ref().map(|s| s as *const D2D_RECT_F),
                None,
            );
        }
        Ok(())
    }

    /// Draws the icon for `key` if it has been loaded.
    fn draw_icon(&mut self, key: &str, area: D2D_RECT_F) -> Result<bool> {
        let Some(bitmap) = self.bitmap(key)? else {
            return Ok(false);
        };
        self.draw_bitmap(&bitmap, area, None)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The icons are glyphs of a system font: one that is not installed
    /// draws boxes (#192, Segoe Fluent Icons on Windows 10).
    #[test]
    fn the_icon_font_is_installed() -> Result<()> {
        use windows::Win32::Graphics::DirectWrite::IDWriteFontCollection;
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let mut fonts: Option<IDWriteFontCollection> = None;
        unsafe { dwrite.GetSystemFontCollection(&mut fonts, false)? };
        let fonts = fonts.ok_or_else(windows::core::Error::from_thread)?;
        let (mut index, mut found) = (0, windows::core::BOOL::default());
        unsafe { fonts.FindFamilyName(icon_font(), &mut index, &mut found)? };
        assert!(found.as_bool(), "{}", unsafe { icon_font().to_string() }?);
        Ok(())
    }

    fn sample_look(glass: Glass) -> Look {
        Look {
            width: 640.0,
            compact: false,
            headers: true,
            dark: true,
            material: Material::Clear,
            glass,
            opacity: 1.0,
            corners: 16.0,
            accent: (10, 132, 255),
            tiles: None,
            blur: true,
            mirrored: false,
            dim: 0.3,
        }
    }

    #[test]
    fn translucent_keeps_glass_alpha_and_rim_while_solid_is_opaque() {
        let blurred = Palette::new(&sample_look(Glass::Blurred));
        let translucent = Palette::new(&sample_look(Glass::Translucent));
        let solid = Palette::new(&sample_look(Glass::Solid));

        assert_eq!(translucent.background.a, blurred.background.a);
        assert!(translucent.background.a < 1.0);
        assert_eq!(translucent.rim.a, blurred.rim.a);
        assert_eq!(solid.background.a, 1.0);
        assert!(solid.rim.a < translucent.rim.a);
    }
}
