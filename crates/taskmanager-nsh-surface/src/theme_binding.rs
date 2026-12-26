//! `taskmanager-theme` palette → NSH tokens binding (ADR-063, ADR-065).
//!
//! NSH names design tokens shadcn-style (`background`, `primary`,
//! `muted-foreground`, …). This module is the only place those names meet
//! TaskForest values, and every value comes from the owner palettes
//! resolved through `Theme::build(...).palette()` for both appearances —
//! no palette literal, no theme-file fork. Radius and font tokens bind
//! the same way from the owner token tables.
//!
//! The card's ELEVATION binds here too: the owner's two-layer shadow ink
//! and geometry (the card tier's ambient/contact projection) and the card
//! tier's fill sheen and hairline edge. A surface that paints a card binds
//! those tokens; it never re-derives a shadow ladder or a gradient of its
//! own.

use std::sync::OnceLock;

use nsh_core::element::{AdaptiveColor, Hsla, Tokens};
use nsh_core::geometry::{Points, px};
use taskforest_core::config::Config;
use taskforest_core::core::appearance::{DesktopAppearance, DesktopFamily, PreferredColorScheme};
use taskmanager_theme::{
    AppearanceOverride, Color, FONT_MISANS_VF, FONT_ROBOTO_MONO, FontAvailability, FontChoice,
    FontPreference, GlassShadowProjection, GlassTier, HighContrast, LightDark, ModePreference,
    NativeAppearance, Palette, ResolvedFonts, Skin, Theme, detect_skin, resolve_fonts,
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

/// The platform appearance a host must paint under when the process asks for
/// a forced palette.
///
/// The theme owner owns the `TM_SKIN` vocabulary, so both hosts read the
/// request here instead of parsing it themselves. `None` means the host keeps
/// its own adaptive appearance.
#[must_use]
pub fn forced_appearance() -> Option<nsh_core::platform::Appearance> {
    AppearanceOverride::from_env().map(|overrides| {
        let (_, mode, _) = overrides.axes();
        match mode {
            LightDark::Light => nsh_core::platform::Appearance::Light,
            LightDark::Dark | LightDark::EyeForest => nsh_core::platform::Appearance::Dark,
        }
    })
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
fn mode_slots(mode: ModePreference) -> (LightDark, LightDark) {
    match mode {
        ModePreference::Explicit(mode) => (mode, mode),
        ModePreference::FollowNative => (LightDark::Light, LightDark::Dark),
    }
}

/// Typed projection of the persisted owner axes. Font family names are data,
/// not a separator-delimited theme key. Colors are identical for both hosts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppearanceBinding {
    pub skin: Skin,
    pub mode: ModePreference,
    pub high_contrast: bool,
    native_mode: Option<LightDark>,
    ui_font: String,
    mono_font: String,
}

/// A cell host uses font metrics supplied by the terminal; only a graphical
/// host resolves a user-selected system family.
#[derive(Clone, Copy)]
pub enum FontBinding {
    Configured,
    HostCells,
}

impl AppearanceBinding {
    pub(crate) fn from_config(config: &Config, observed: DesktopAppearance) -> Self {
        let native = NativeAppearance {
            family: match observed.family {
                DesktopFamily::Gnome => Some(Skin::Gnome),
                DesktopFamily::Kde => Some(Skin::Kde),
                DesktopFamily::Windows => Some(Skin::Windows),
                DesktopFamily::Macos => Some(Skin::Macos),
                DesktopFamily::Unknown => None,
            },
            scheme: match observed.color_scheme {
                PreferredColorScheme::Light => Some(LightDark::Light),
                PreferredColorScheme::Dark => Some(LightDark::Dark),
                PreferredColorScheme::Unknown => None,
            },
            high_contrast: observed.high_contrast,
        };
        let mode = ModePreference::from_config_token(&config.mode);
        Self {
            skin: Skin::from_config_token(&config.skin).unwrap_or_else(|| detect_skin(native)),
            mode,
            high_contrast: config.hc,
            native_mode: (mode == ModePreference::FollowNative)
                .then_some(native.scheme)
                .flatten(),
            ui_font: config.ui_font.clone(),
            mono_font: config.mono_font.clone(),
        }
    }

    #[must_use]
    pub fn tokens(&self, binding: FontBinding) -> Tokens {
        let fonts = match binding {
            FontBinding::Configured => {
                let availability = font_availability();
                let pref = FontPreference::from_config_tokens(
                    &self.ui_font,
                    &self.mono_font,
                    availability,
                );
                resolve_fonts(pref, self.skin, availability)
            }
            FontBinding::HostCells => ResolvedFonts {
                ui: FONT_MISANS_VF,
                mono: FONT_ROBOTO_MONO,
            },
        };
        let (light, dark) = self
            .native_mode
            .map_or_else(|| mode_slots(self.mode), |mode| (mode, mode));
        build_tokens(
            &palette_for_fonts(self.skin, light, fonts, self.high_contrast),
            &palette_for_fonts(self.skin, dark, fonts, self.high_contrast),
            fonts.ui,
            fonts.mono,
        )
    }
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
    tokens.set_number(PANEL_RADIUS_TOKEN, light.panel_radius.0);
    // The card tier's shadow geometry is the owner's own ladder, resolved
    // into its logical units. Both appearances share it: the elevation
    // geometry does not change with the mode, only its ink does.
    let [
        (ambient_offset, ambient_blur),
        (contact_offset, contact_blur),
    ] = light.theme.card_shadow_geometry();
    for (name, value) in [
        (CARD_SHADOW_GEOMETRY_TOKENS[0], ambient_offset),
        (CARD_SHADOW_GEOMETRY_TOKENS[1], ambient_blur),
        (CARD_SHADOW_GEOMETRY_TOKENS[2], contact_offset),
        (CARD_SHADOW_GEOMETRY_TOKENS[3], contact_blur),
    ] {
        tokens.set_number(name, value);
    }
    tokens.set_font("font-sans", ui_font);
    tokens.set_font("font-mono", mono_font);
    tokens
}

const PANEL_RADIUS_TOKEN: &str = "panel-radius";

/// Projected two-layer card shadow ink tokens, from the owner's
/// [`GlassTier::Card`] layered shadow budget.
pub(crate) const CARD_SHADOW_AMBIENT_TOKEN: &str = "card-shadow-ambient";
pub(crate) const CARD_SHADOW_CONTACT_TOKEN: &str = "card-shadow-contact";
/// Vertical card fill gradient stops, from [`Theme::card_fill_gradient`].
pub(crate) const CARD_GRADIENT_FROM_TOKEN: &str = "card-gradient-from";
pub(crate) const CARD_GRADIENT_TO_TOKEN: &str = "card-gradient-to";
/// The card tier's hairline edge ink, from the owner's glass layer.
pub(crate) const CARD_EDGE_TOKEN: &str = "card-edge";
/// The card tier's shadow geometry in the owner's logical units:
/// ambient offset/blur, then contact offset/blur.
pub(crate) const CARD_SHADOW_GEOMETRY_TOKENS: [&str; 4] = [
    "card-shadow-ambient-offset",
    "card-shadow-ambient-blur",
    "card-shadow-contact-offset",
    "card-shadow-contact-blur",
];

pub(crate) fn panel_radius() -> Points {
    let theme = nsh_base::theme();
    theme
        .tokens()
        .number(PANEL_RADIUS_TOKEN)
        .map_or(theme.radius, px)
}

type PalettePick = fn(&Palette) -> Color;

const BINDINGS: [(&str, PalettePick); 26] = [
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
    (CARD_SHADOW_AMBIENT_TOKEN, |p| {
        GlassTier::Card
            .projected_shadow(&p.theme, GlassShadowProjection::Layered)
            .ambient
            .color
    }),
    (CARD_SHADOW_CONTACT_TOKEN, |p| {
        GlassTier::Card
            .projected_shadow(&p.theme, GlassShadowProjection::Layered)
            .contact
            .color
    }),
    (CARD_GRADIENT_FROM_TOKEN, |p| {
        p.theme.card_fill_gradient()[0]
    }),
    (CARD_GRADIENT_TO_TOKEN, |p| p.theme.card_fill_gradient()[1]),
    (CARD_EDGE_TOKEN, |p| {
        p.theme.glass_layer(GlassTier::Card).edge
    }),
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
    // NSH applies focus-visible to the individual mounted node. Bind the
    // owner ink for that state, not the transparent unfocused GPUI color.
    Theme::build(skin, mode, contrast, fonts)
        .with_focus_visible(true)
        .palette()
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
