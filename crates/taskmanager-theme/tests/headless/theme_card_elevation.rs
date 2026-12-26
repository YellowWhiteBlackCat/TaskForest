// test-intent: behavior
//! The card elevation contract: the owner's two-layer shadow geometry, the
//! owner's card fill sheen, and the light/dark relationship between a card
//! and the window it floats on.

use super::*;
use crate::fonts::{FONT_MISANS_VF, FONT_ROBOTO_MONO};

fn theme_for(skin: Skin, mode: LightDark) -> Theme {
    Theme::build(
        skin,
        mode,
        HighContrast::Off,
        ResolvedFonts {
            ui: FONT_MISANS_VF,
            mono: FONT_ROBOTO_MONO,
        },
    )
}

/// The card tier's shadow geometry resolves into the owner's own logical
/// units: the wide ambient layer first, then the tight contact layer, each
/// with a positive offset and a blur wider than its offset.
#[test]
fn card_shadow_geometry_resolves_the_owner_ladder_into_logical_units() {
    for skin in Skin::ALL {
        for mode in [LightDark::Light, LightDark::Dark] {
            let theme = theme_for(skin, mode);
            let geometry = theme.card_shadow_geometry();
            let (ambient, contact) = (geometry[0], geometry[1]);
            assert!(
                ambient.1 > ambient.0,
                "{} {} ambient layer blurs wider than it offsets: {ambient:?}",
                skin.label(),
                mode.label(),
            );
            assert!(
                contact.1 > contact.0,
                "{} {} contact layer blurs wider than it offsets: {contact:?}",
                skin.label(),
                mode.label(),
            );
            assert!(
                contact.1 < ambient.1,
                "{} {} contact layer is the tighter one: {contact:?} vs {ambient:?}",
                skin.label(),
                mode.label(),
            );
            assert!(
                contact.0 <= ambient.0,
                "{} {} contact layer falls no further than the ambient one: {contact:?} vs {ambient:?}",
                skin.label(),
                mode.label(),
            );
            // The owner's own root size is the unit: the card tier is a
            // 3-unit lift with a 12-unit blur at any root.
            let root = theme.root_rem_size;
            let unit = root / STANDARD_ROOT_REM_SIZE;
            assert!(
                (ambient.0 - 3.0 * unit).abs() < 1e-4,
                "{} {} ambient offset is the owner's 3-unit lift: {ambient:?}",
                skin.label(),
                mode.label(),
            );
            assert!(
                (ambient.1 - 12.0 * unit).abs() < 1e-4,
                "{} {} ambient blur is the owner's 12-unit blur: {ambient:?}",
                skin.label(),
                mode.label(),
            );
            assert!(
                (contact.0 - unit).abs() < 1e-4,
                "{} {} contact offset is the owner's 1-unit lift: {contact:?}",
                skin.label(),
                mode.label(),
            );
            assert!(
                (contact.1 - 4.0 * unit).abs() < 1e-4,
                "{} {} contact blur is the owner's 4-unit blur: {contact:?}",
                skin.label(),
                mode.label(),
            );
        }
    }
}

/// The card fill sheen is the card tier's own gradient: the top stop lifts
/// and the bottom stop settles, and a high-contrast variant keeps the flat
/// fill (its surfaces must not carry a sheen).
#[test]
fn card_fill_sheen_lifts_at_the_top_and_settles_at_the_bottom() {
    for skin in Skin::ALL {
        for mode in [LightDark::Light, LightDark::Dark] {
            let theme = theme_for(skin, mode);
            let [top, bottom] = theme.card_fill_gradient();
            let luminance = |c: Color| c.r * 0.2126 + c.g * 0.7152 + c.b * 0.0722;
            assert!(
                luminance(top) > luminance(bottom),
                "{} {} the sheen lifts at the top: {top:?} vs {bottom:?}",
                skin.label(),
                mode.label(),
            );

            let contrast = Theme::build(
                skin,
                mode,
                HighContrast::On,
                ResolvedFonts {
                    ui: FONT_MISANS_VF,
                    mono: FONT_ROBOTO_MONO,
                },
            );
            let [hc_top, hc_bottom] = contrast.card_fill_gradient();
            assert_eq!(
                hc_top,
                hc_bottom,
                "{} {} high contrast keeps the flat fill: {hc_top:?} vs {hc_bottom:?}",
                skin.label(),
                mode.label(),
            );
        }
    }
}

/// A card floats ABOVE the window it sits on in both appearances: the
/// surface is never darker than the canvas, so the shadow reads as a lift
/// rather than as a hole. The old GPUI reference paints a light card on a
/// muted canvas in the light theme and a lifted card on a dark canvas in the
/// dark theme — the same relationship in both, and the shadow (not a
/// hairline) does the separation.
#[test]
fn the_card_surface_never_reads_darker_than_the_window_it_floats_on() {
    for skin in Skin::ALL {
        for mode in [LightDark::Light, LightDark::Dark] {
            let theme = theme_for(skin, mode);
            let card = theme.card_surface();
            let backdrop = theme.window_bg;
            let luminance = |c: Color| c.r * 0.2126 + c.g * 0.7152 + c.b * 0.0722;
            assert!(
                luminance(card) >= luminance(backdrop),
                "{} {} card ({:?}) must not read darker than the window ({:?})",
                skin.label(),
                mode.label(),
                card,
                backdrop,
            );
            assert!(
                card.a >= 1.0,
                "{} {} the card surface stays opaque: {:?}",
                skin.label(),
                mode.label(),
                card.a,
            );
        }
    }
}

/// The card tier's shadow ink is the theme's own: translucent in both
/// appearances and never the border hue.
#[test]
fn the_card_shadow_ink_stays_translucent_and_is_not_the_border() {
    for skin in Skin::ALL {
        for mode in [LightDark::Light, LightDark::Dark] {
            let theme = theme_for(skin, mode);
            let shadow = theme.card_shadow();
            assert!(
                shadow.a > 0.0 && shadow.a < 1.0,
                "{} {} card shadow stays translucent: a={}",
                skin.label(),
                mode.label(),
                shadow.a,
            );
            let projected =
                GlassTier::Card.projected_shadow(&theme, GlassShadowProjection::Layered);
            for layer in [projected.ambient, projected.contact] {
                assert!(
                    layer.color.a > 0.0 && layer.color.a <= shadow.a,
                    "{} {} every projected layer stays inside the ink budget: {:?} vs {:?}",
                    skin.label(),
                    mode.label(),
                    layer.color,
                    shadow,
                );
            }
            assert!(
                projected.contact.color.a > projected.ambient.color.a,
                "{} {} the contact layer carries more ink than the ambient one",
                skin.label(),
                mode.label(),
            );
        }
    }
}
