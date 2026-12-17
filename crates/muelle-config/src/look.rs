//! What a theme looks like once Windows' own preferences are taken into
//! account: shared by everything Muelle draws.

use serde::{Deserialize, Serialize};

/// What the glass is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    /// The dock as it always was: the light or dark macOS glass.
    Standard,
    Frosted,
    Clear,
    LiquidGlass,
}

impl Material {
    pub const ALL: [Self; 4] = [
        Self::Standard,
        Self::Frosted,
        Self::Clear,
        Self::LiquidGlass,
    ];
}

/// How a surface blends with what lies behind it.
///
/// Windows disables `CreateHostBackdropBrush` when Energy Saver is active,
/// transparency effects are off, or the OS lacks host backdrop support
/// (rendering the brush solid black instead of blurring). Only
/// `Appearance::Auto` switches to opaque solid surfaces in that state;
/// explicit themes omit the host backdrop brush to avoid black boxes while
/// keeping their translucent per-pixel alpha finish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glass {
    /// Native DWM host backdrop blur behind a translucent material tint.
    Blurred,
    /// Per-pixel alpha translucency without a DWM host backdrop brush.
    Translucent,
    /// Opaque solid fallback (used by `Appearance::Auto` when Windows
    /// transparency is unavailable, or when glass is explicitly disabled).
    Solid,
}

impl Glass {
    pub const ALL: [Self; 3] = [Self::Blurred, Self::Translucent, Self::Solid];

    /// Whether the compositor can safely attach `CreateHostBackdropBrush`.
    #[must_use]
    pub const fn has_backdrop(self) -> bool {
        matches!(self, Self::Blurred)
    }

    /// Whether the surface keeps its translucent tint, sheen and optical
    /// coating rather than falling back to an opaque solid fill.
    #[must_use]
    pub const fn is_translucent(self) -> bool {
        !matches!(self, Self::Solid)
    }
}

/// What a surface is drawn for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub material: Material,
    /// Light surfaces with dark content; otherwise the reverse.
    pub light: bool,
    /// How the surface blends with the desktop behind it.
    pub glass: Glass,
}

#[must_use]
pub fn resolve(choice: Appearance, system_light: bool, host_backdrop: bool) -> Look {
    let (material, light) = match choice {
        Appearance::Auto => (Material::Standard, system_light),
        Appearance::Light => (Material::Standard, true),
        Appearance::Dark => (Material::Standard, false),
        Appearance::Frosted => (Material::Frosted, system_light),
        Appearance::Clear => (Material::Clear, false),
        Appearance::LiquidGlass => (Material::LiquidGlass, system_light),
    };
    let glass = match (host_backdrop, choice) {
        (true, _) => Glass::Blurred,
        (false, Appearance::Auto) => Glass::Solid,
        (false, _) => Glass::Translucent,
    };
    Look {
        material,
        light,
        glass,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_turns_solid_only_for_auto_when_host_backdrop_is_unavailable() {
        for system_light in [false, true] {
            let auto = resolve(Appearance::Auto, system_light, false);
            assert_eq!(auto.glass, Glass::Solid);
            assert!(!auto.glass.has_backdrop());
            assert!(!auto.glass.is_translucent());

            for explicit in [
                Appearance::Light,
                Appearance::Dark,
                Appearance::Frosted,
                Appearance::Clear,
                Appearance::LiquidGlass,
            ] {
                let look = resolve(explicit, system_light, false);
                assert_eq!(look.glass, Glass::Translucent);
                assert!(!look.glass.has_backdrop());
                assert!(look.glass.is_translucent());
            }
        }
    }

    #[test]
    fn resolve_enables_backdrop_blur_for_all_themes_when_available() {
        for choice in [
            Appearance::Auto,
            Appearance::Light,
            Appearance::Dark,
            Appearance::Frosted,
            Appearance::Clear,
            Appearance::LiquidGlass,
        ] {
            for system_light in [false, true] {
                let look = resolve(choice, system_light, true);
                assert_eq!(look.glass, Glass::Blurred);
                assert!(look.glass.has_backdrop());
                assert!(look.glass.is_translucent());
            }
        }
    }
}

/// The themes Settings offers, as macOS offers its appearances. Every glass
/// theme falls back to a solid one while Windows has transparency off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    Light,
    Dark,
    /// Diffuse glass following Windows' light or dark palette.
    Frosted,
    /// Barely tinted glass with a bright rim. Light content.
    Clear,
    /// Neutral lens-like glass. Older Aurora preferences migrate on read.
    #[serde(rename = "liquidGlass", alias = "aurora")]
    LiquidGlass,
    /// Follow Windows' light or dark mode. Also what a theme added by a newer
    /// version reads as (serde needs this fallback last).
    #[default]
    #[serde(other)]
    Auto,
}
