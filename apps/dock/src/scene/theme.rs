//! The colours of each material, in light and dark: glass, coating, rim and
//! text of the dock, the menu bar, the panels and the popups.

use super::{glass::reflection_axis, *};

#[derive(Clone, Copy, PartialEq)]
pub struct Theme {
    pub light: bool,
    /// Native DWM blur, translucent alpha without a host backdrop, or opaque.
    pub(super) glass: Glass,
    pub(super) tint: Color,
    /// A neutral, static optical coating; no capture, shader or animation loop.
    pub(super) lens: bool,
    /// Shared text-panel tint over the native blurred backdrop,
    /// with a denser frosted preset and a lighter clear/liquid coating.
    pub(super) panel_tint: Color,
    /// Top of the light that falls on the glass, fading by the middle.
    pub(super) sheen: u8,
    /// The rim's brightness at its corners and sides (see `GlassSurface`).
    pub(super) rim: [u8; 4],
    pub(super) separator: Color,
    pub(super) shadow: Color,
    pub(super) indicator: Color,
}

/// Menus and panels with no blur under them: nearly opaque, so what is
/// behind them cannot be read through their items.
pub(super) const UNBLURRED_PANEL_ALPHA: u8 = 236;

/// Curved-glass surface optics tuned per palette: a tight upper meniscus
/// catchlight, a crystal-clear quiet centre, subtle lower curvature depth,
/// and an opposing bottom internal reflection. Allocated only when a surface
/// is built; zero screen capture or per-frame shader cost.
const LENS_COATING_LIGHT: [(f32, Color); 6] = [
    (0.0, rgba(255, 255, 255, 108)),
    (0.14, rgba(255, 255, 255, 26)),
    (0.42, rgba(255, 255, 255, 0)),
    (0.76, rgba(16, 24, 38, 18)),
    (0.92, rgba(255, 255, 255, 28)),
    (1.0, rgba(255, 255, 255, 86)),
];

const LENS_COATING_DARK: [(f32, Color); 6] = [
    (0.0, rgba(235, 245, 255, 72)),
    (0.15, rgba(225, 238, 255, 14)),
    (0.44, rgba(225, 238, 255, 0)),
    (0.76, rgba(0, 4, 12, 34)),
    (0.92, rgba(215, 234, 255, 22)),
    (1.0, rgba(235, 246, 255, 60)),
];

/// Inner refractive bevel drawn just inside the outer specular rim for Liquid
/// Glass, giving rounded edges physical thickness without a screen capture.
const LENS_BEVEL_LIGHT: [(f32, Color); 5] = [
    (0.0, rgba(255, 255, 255, 118)),
    (0.28, rgba(255, 255, 255, 14)),
    (0.55, rgba(0, 0, 0, 0)),
    (0.80, rgba(12, 20, 34, 24)),
    (1.0, rgba(255, 255, 255, 84)),
];

const LENS_BEVEL_DARK: [(f32, Color); 5] = [
    (0.0, rgba(232, 244, 255, 86)),
    (0.28, rgba(220, 236, 255, 10)),
    (0.55, rgba(0, 0, 0, 0)),
    (0.80, rgba(0, 0, 0, 44)),
    (1.0, rgba(222, 238, 255, 64)),
];

pub(super) fn lens_coating_stops(light: bool) -> &'static [(f32, Color)] {
    if light {
        &LENS_COATING_LIGHT
    } else {
        &LENS_COATING_DARK
    }
}

pub(super) fn lens_bevel_stops(light: bool) -> &'static [(f32, Color)] {
    if light {
        &LENS_BEVEL_LIGHT
    } else {
        &LENS_BEVEL_DARK
    }
}

impl Theme {
    pub fn group_style(self) -> crate::gfx::GroupStyle {
        crate::gfx::GroupStyle {
            fill: self.tint,
            sheen: rgba(255, 255, 255, self.sheen),
            rim_top: rgba(255, 255, 255, self.rim[0]),
            rim_bottom: if self.light {
                rgba(0, 0, 0, 38)
            } else {
                rgba(255, 255, 255, self.rim[2])
            },
            slot: if self.light {
                rgba(0, 0, 0, 20)
            } else {
                rgba(255, 255, 255, 22)
            },
            ink: if self.light {
                rgba(20, 24, 30, 235)
            } else {
                rgba(245, 248, 252, 245)
            },
        }
    }
    /// With `Glass::Solid` (`Appearance::Auto` while Windows transparency is
    /// off or energy saver is on) the material is opaque. With
    /// `Glass::Translucent` (explicit themes without DWM host backdrop) it
    /// keeps its translucent finish without attaching a host backdrop brush.
    pub fn new(look: Look) -> Self {
        let Look {
            material,
            light,
            glass,
        } = look;
        let translucent = glass.is_translucent();
        let pick = |clear: Color, solid: Color| if translucent { clear } else { solid };
        let tint = match (material, light) {
            (Material::Standard, true) => pick(rgba(255, 255, 255, 46), rgba(226, 226, 228, 255)),
            (Material::Standard, false) => pick(rgba(28, 28, 30, 82), rgba(44, 44, 46, 255)),
            (Material::Frosted, true) => pick(rgba(250, 251, 253, 104), rgba(236, 238, 242, 255)),
            (Material::Frosted, false) => pick(rgba(34, 38, 46, 144), rgba(40, 44, 52, 255)),
            (Material::Clear, _) => pick(rgba(255, 255, 255, 14), rgba(38, 40, 46, 255)),
            (Material::LiquidGlass, true) => {
                pick(rgba(246, 250, 255, 24), rgba(230, 234, 240, 255))
            }
            (Material::LiquidGlass, false) => pick(rgba(18, 24, 34, 46), rgba(34, 40, 50, 255)),
        };
        let (sheen, rim) = match (material, light) {
            (Material::Standard, _) => (38, [150, 40, 30, 105]),
            (Material::Frosted, true) => (46, [190, 60, 50, 135]),
            (Material::Frosted, false) => (30, [115, 35, 28, 90]),
            // All the light is on the edge, like a lens.
            (Material::Clear, _) => (56, [235, 80, 60, 190]),
            (Material::LiquidGlass, _) if !translucent => (0, [100, 30, 25, 70]),
            (Material::LiquidGlass, true) => (64, [255, 68, 24, 235]),
            (Material::LiquidGlass, false) => (48, [245, 56, 20, 205]),
        };
        let panel_tint = match (material, light) {
            // A single translucent coating over the native blur. Do not add
            // another luminosity/tint layer: it makes these panels look solid.
            (Material::Standard, true) => pick(rgba(246, 246, 248, 140), tint),
            (Material::Standard, false) => pick(rgba(40, 40, 44, 128), tint),
            (Material::Frosted, true) => pick(rgba(246, 248, 252, 160), tint),
            (Material::Frosted, false) => pick(rgba(38, 42, 50, 148), tint),
            (Material::Clear, _) => pick(rgba(24, 24, 28, 112), tint),
            (Material::LiquidGlass, true) => pick(rgba(246, 250, 255, 124), tint),
            (Material::LiquidGlass, false) => pick(rgba(22, 28, 38, 114), tint),
        };
        // Without the blur under it (energy saver, or Windows transparency
        // off) that coating let the windows behind a menu read through its
        // items. Menus and panels then keep their colour, nearly opaque; the
        // dock and the bar stay as translucent as the theme asks.
        let panel_tint = if translucent && !glass.has_backdrop() {
            Color {
                A: panel_tint.A.max(UNBLURRED_PANEL_ALPHA),
                ..panel_tint
            }
        } else {
            panel_tint
        };
        Self {
            light,
            glass,
            tint,
            lens: material == Material::LiquidGlass && translucent,
            panel_tint,
            sheen,
            rim,
            separator: if light {
                rgba(0, 0, 0, 56)
            } else {
                rgba(255, 255, 255, 64)
            },
            shadow: if light {
                rgba(0, 0, 0, 56)
            } else {
                rgba(0, 0, 0, 96)
            },
            indicator: if light {
                rgba(0, 0, 0, 170)
            } else {
                rgba(255, 255, 255, 215)
            },
        }
    }

    /// The menu bar: the same material, a little denser so that the clock
    /// and the status items stay readable over any wallpaper.
    pub(crate) fn for_bar(look: Look) -> Self {
        let pick = |clear: Color, solid: Color| {
            if look.glass.is_translucent() {
                clear
            } else {
                solid
            }
        };
        let tint = match (look.material, look.light) {
            (Material::Standard, true) => pick(rgba(255, 255, 255, 110), rgba(236, 236, 238, 255)),
            (Material::Standard, false) => pick(rgba(24, 24, 26, 120), rgba(36, 36, 38, 255)),
            (Material::Frosted, true) => pick(rgba(250, 251, 253, 136), rgba(238, 240, 244, 255)),
            (Material::Frosted, false) => pick(rgba(28, 32, 40, 184), rgba(38, 42, 50, 255)),
            (Material::Clear, _) => pick(rgba(0, 0, 0, 38), rgba(30, 32, 38, 255)),
            (Material::LiquidGlass, true) => {
                pick(rgba(246, 250, 255, 102), rgba(236, 240, 246, 255))
            }
            (Material::LiquidGlass, false) => pick(rgba(20, 26, 36, 122), rgba(30, 36, 46, 255)),
        };
        Self {
            tint,
            ..Self::new(look)
        }
    }

    /// The bar in exactly the colour of the window under it: opaque and
    /// without coating, so the wallpaper cannot shade it unevenly.
    pub(crate) fn tinted(self, [r, g, b]: [u8; 3]) -> Self {
        Self {
            tint: rgba(r, g, b, 255),
            lens: false,
            ..self
        }
    }

    /// Deep dark obsidian surface matching the Dynamic Island pill, for the
    /// media and AI usage popups when `menu_bar_island_dark_popups` is enabled.
    pub(crate) fn for_island_dark(glass: Glass) -> Self {
        let tint = if glass.is_translucent() {
            rgba(7, 9, 13, 242)
        } else {
            rgba(10, 12, 17, 255)
        };
        Self {
            light: false,
            glass,
            tint,
            lens: false,
            panel_tint: tint,
            sheen: 0,
            rim: [52, 32, 24, 36],
            separator: rgba(255, 255, 255, 48),
            shadow: rgba(0, 0, 0, 112),
            indicator: rgba(255, 255, 255, 215),
        }
    }

    /// Brushes that fill a surface of this theme, bottom first: what is
    /// behind it (with glass), the tint, and an optional lens coating.
    pub(crate) fn fills(&self, gfx: &Gfx) -> Result<Vec<CompositionBrush>> {
        self.fills_on(gfx, DockEdge::Bottom)
    }

    pub(super) fn fills_on(&self, gfx: &Gfx, edge: DockEdge) -> Result<Vec<CompositionBrush>> {
        let c = &gfx.compositor;
        // Leave room for GlassSurface's sheen too, so building it never grows
        // the buffer after adding the optional coating.
        let mut fills = Vec::with_capacity(4);
        if self.glass.has_backdrop() {
            fills.push(c.CreateHostBackdropBrush()?.cast()?);
        }
        fills.push(c.CreateColorBrushWithColor(self.tint)?.cast()?);
        if self.lens {
            let coating = c.CreateLinearGradientBrush()?;
            let (start, end) = reflection_axis(edge);
            coating.SetStartPoint(start)?;
            coating.SetEndPoint(end)?;
            let stops = coating.ColorStops()?;
            for &(at, color) in lens_coating_stops(self.light) {
                stops.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, color)?)?;
            }
            fills.push(coating.cast()?);
        }
        Ok(fills)
    }

    /// Inside the frame around the icon a dragged app would join.
    pub(super) fn merge_fill(&self) -> Color {
        if self.light {
            rgba(255, 255, 255, 120)
        } else {
            rgba(255, 255, 255, 46)
        }
    }

    pub(crate) fn popup_fill(&self) -> Color {
        self.panel_tint
    }

    pub(crate) fn popup_border(&self) -> Color {
        if self.light {
            rgba(0, 0, 0, 34)
        } else {
            rgba(255, 255, 255, self.rim[1].max(36))
        }
    }

    pub(crate) fn has_backdrop(&self) -> bool {
        self.glass.has_backdrop()
    }

    pub(crate) fn lens_coating(&self, gfx: &Gfx) -> Result<Option<CompositionBrush>> {
        if !self.lens {
            return Ok(None);
        }
        let c = &gfx.compositor;
        let coating = c.CreateLinearGradientBrush()?;
        let (start, end) = reflection_axis(DockEdge::Bottom);
        coating.SetStartPoint(start)?;
        coating.SetEndPoint(end)?;
        let stops = coating.ColorStops()?;
        for &(at, color) in lens_coating_stops(self.light) {
            stops.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, color)?)?;
        }
        Ok(Some(coating.cast()?))
    }

    /// All custom popups share the owner's material and text-panel translucency.
    /// No second context-menu palette; Windows' solid fallback is preserved.
    pub(crate) fn for_popup_look(look: Look) -> Self {
        let theme = Self::new(look);
        Self {
            tint: theme.panel_tint,
            ..theme
        }
    }

    /// A fixed-size blurred panel using the owner's tint, coating and rim.
    pub fn panel(
        &self,
        gfx: &Gfx,
        size: Vector2,
        radius: f32,
        scale: f32,
    ) -> Result<ContainerVisual> {
        let stroke = scale.max(1.0);
        let panel = Self {
            tint: self.panel_tint,
            // Keep the native blur visible without a second milky coating.
            sheen: if self.lens { self.sheen } else { 0 },
            ..*self
        };
        let material = GlassSurface::build(gfx, panel, radius, stroke, DockEdge::Bottom, false)?;
        material.set_size(size, stroke)?;
        let root = gfx.compositor.CreateContainerVisual()?;
        root.SetSize(size)?;
        root.Children()?.InsertAtTop(&material.glass)?;
        root.Children()?.InsertAtTop(&material.rim)?;
        Ok(root)
    }
}
