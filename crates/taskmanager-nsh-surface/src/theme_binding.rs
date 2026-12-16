//! `taskmanager-theme` palette → NSH tokens binding (ADR-063, ADR-065).
//!
//! NSH names design tokens shadcn-style (`background`, `primary`,
//! `muted-foreground`, …). This module is the only place those names meet
//! TaskForest values, and every value comes from the owner palettes
//! resolved through `Theme::build(...).palette()` for both appearances —
//! no palette literal, no theme-file fork. Radius and font tokens bind
//! the same way from the owner token tables.

use std::sync::OnceLock;

use nsh_core::element::{AdaptiveColor, Hsla, Tokens};
use taskmanager_theme::{
    Color, FONT_MISANS_VF, FONT_ROBOTO_MONO, FontAvailability, FontChoice, FontPreference,
    HighContrast, LightDark, ModePreference, Palette, ResolvedFonts, Skin, Theme, resolve_fonts,
};
use zhuge_ui_core::value::interval_fraction;

/// NSH tokens projected from the default skin's light and dark palettes.
#[must_use]
pub fn tokens() -> Tokens {
    build_tokens(
        &palette(LightDark::Light),
        &palette(LightDark::Dark),
        FONT_MISANS_VF,
        FONT_ROBOTO_MONO,
    )
}

/// NSH tokens projected from one owner skin's light and dark palettes.
#[must_use]
pub fn tokens_for(skin: Skin) -> Tokens {
    build_tokens(
        &palette_for(skin, LightDark::Light),
        &palette_for(skin, LightDark::Dark),
        FONT_MISANS_VF,
        FONT_ROBOTO_MONO,
    )
}

/// The host font catalog, enumerated once through `fontdb` (the same
/// system-font lineage the GPUI host's text system loads) plus the
/// product's embedded faces. Custom choices therefore resolve through
/// the owner policy exactly like the GPUI product's picker; names the
/// catalog did not observe still fail closed to System.
#[must_use]
pub(crate) fn font_availability() -> &'static FontAvailability {
    static AVAILABILITY: OnceLock<FontAvailability> = OnceLock::new();
    AVAILABILITY.get_or_init(|| {
        let mut database = fontdb::Database::new();
        database.load_system_fonts();
        let installed: Vec<String> = database
            .faces()
            .filter_map(|face| face.families.first().map(|(name, _language)| name.clone()))
            .collect();
        FontAvailability::from_installed_families(
            installed
                .iter()
                .map(String::as_str)
                .chain([FONT_MISANS_VF, FONT_ROBOTO_MONO]),
        )
    })
}

/// The next choice in the settings font ladder: Bundled → System →
/// each observed custom family in catalog order → Bundled. Mirrors the
/// GPUI picker's option set (bundled, system, every custom family) as a
/// single cycle for the NSH settings bar.
#[must_use]
pub(crate) fn next_font_choice(current: FontChoice, availability: &FontAvailability) -> FontChoice {
    let customs = availability.custom_families();
    match current {
        FontChoice::Bundled => FontChoice::System,
        FontChoice::System => customs
            .first()
            .copied()
            .map_or(FontChoice::Bundled, FontChoice::Custom),
        FontChoice::Custom(family) => customs
            .iter()
            .position(|known| *known == family)
            .and_then(|index| customs.get(index + 1).copied())
            .map_or(FontChoice::Bundled, FontChoice::Custom),
    }
}

/// The (light-slot, dark-slot) palette modes for one persisted color
/// scheme token. Explicit Light/Dark/EyeForest choices force both
/// adaptive slots to that palette (the NSH backend resolves a slot by
/// OS appearance, so a forced choice must not depend on it); System
/// and unknown tokens keep the adaptive pair.
fn mode_slots(mode_token: &str) -> (LightDark, LightDark) {
    match ModePreference::from_config_token(mode_token) {
        ModePreference::Explicit(mode) => (mode, mode),
        ModePreference::FollowNative => (LightDark::Light, LightDark::Dark),
    }
}

/// NSH tokens for one skin plus the persisted font tokens, color mode,
/// and high-contrast axis, resolved against the enumerated host
/// catalog. All four axes project owner palettes — no forked values.
#[must_use]
pub fn tokens_for_skin_fonts(
    skin: Skin,
    ui_token: &str,
    mono_token: &str,
    mode_token: &str,
    high_contrast: bool,
) -> Tokens {
    let availability = font_availability();
    let pref = FontPreference::from_config_tokens(ui_token, mono_token, availability);
    let fonts = resolve_fonts(pref, skin, availability);
    let (light_mode, dark_mode) = mode_slots(mode_token);
    build_tokens(
        &palette_for_fonts(skin, light_mode, fonts, high_contrast),
        &palette_for_fonts(skin, dark_mode, fonts, high_contrast),
        fonts.ui,
        fonts.mono,
    )
}

fn build_tokens(light: &Palette, dark: &Palette, ui_font: &str, mono_font: &str) -> Tokens {
    let mut tokens = Tokens::default();
    for (name, pick) in BINDINGS {
        tokens.set_color(
            name,
            AdaptiveColor {
                light: hsla(pick(light)),
                dark: hsla(pick(dark)),
            },
        );
    }
    tokens.set_number("radius", light.control_radius.0);
    tokens.set_font("font-sans", ui_font);
    tokens.set_font("font-mono", mono_font);
    tokens
}

type PalettePick = fn(&Palette) -> Color;

const BINDINGS: [(&str, PalettePick); 21] = [
    ("background", |p| p.window_backdrop),
    ("foreground", |p| p.fg),
    ("card", |p| p.surface),
    ("card-foreground", |p| p.fg),
    ("primary", |p| p.accent),
    ("primary-foreground", |p| p.window_backdrop),
    ("secondary", |p| p.selection),
    ("secondary-foreground", |p| p.fg),
    ("muted", |p| p.hover),
    ("muted-foreground", |p| p.fg_muted),
    ("accent", |p| p.hover),
    ("accent-foreground", |p| p.fg),
    ("destructive", |p| p.danger),
    ("destructive-foreground", |p| p.window_backdrop),
    ("border", |p| p.border),
    ("ring", |p| p.ring),
    ("chart-1", |p| p.accent),
    ("chart-2", |p| p.success),
    ("chart-3", |p| p.warning),
    ("chart-4", |p| p.danger),
    ("chart-5", |p| p.theme.disk),
];

fn palette(mode: LightDark) -> Palette {
    palette_for(Skin::Gnome, mode)
}

fn palette_for(skin: Skin, mode: LightDark) -> Palette {
    palette_for_fonts(skin, mode, ResolvedFonts::system_for(skin), false)
}

fn palette_for_fonts(skin: Skin, mode: LightDark, fonts: ResolvedFonts, hc: bool) -> Palette {
    let contrast = if hc {
        HighContrast::On
    } else {
        HighContrast::Off
    };
    Theme::build(skin, mode, contrast, fonts).palette()
}

/// Owner sRGB color → NSH `Hsla` (hue as a 0..=1 turn, per nsh-core).
fn hsla(color: Color) -> Hsla {
    let r = interval_fraction(color.r, 0.0, 1.0, 0.0);
    let g = interval_fraction(color.g, 0.0, 1.0, 0.0);
    let b = interval_fraction(color.b, 0.0, 1.0, 0.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let lightness = (max + min) / 2.0;
    let (hue, saturation) = if delta == 0.0 {
        (0.0, 0.0)
    } else {
        let saturation = if lightness > 0.5 {
            delta / (2.0 - max - min)
        } else {
            delta / (max + min)
        };
        let sector = if max == r {
            let raw = (g - b) / delta;
            if raw < 0.0 { raw + 6.0 } else { raw }
        } else if max == g {
            (b - r) / delta + 2.0
        } else {
            (r - g) / delta + 4.0
        };
        (sector / 6.0, saturation)
    };
    Hsla {
        h: interval_fraction(hue, 0.0, 1.0, 0.0),
        s: interval_fraction(saturation, 0.0, 1.0, 0.0),
        l: interval_fraction(lightness, 0.0, 1.0, 0.0),
        a: interval_fraction(color.a, 0.0, 1.0, 1.0),
    }
}

#[cfg(test)]
#[path = "../tests/headless/theme_binding_tests.rs"]
mod tests;
