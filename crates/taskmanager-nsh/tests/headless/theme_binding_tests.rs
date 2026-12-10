use super::{hsla, tokens};
use taskmanager_theme::{Color, FontAvailability, LightDark, Palette};

#[test]
fn tokens_carry_both_appearances_from_owner_palettes() {
    let bound = tokens();
    let background = bound
        .color("background")
        .expect("background token is bound");
    let light_palette = super::palette(LightDark::Light);
    let dark_palette = super::palette(LightDark::Dark);
    assert_eq!(background.light, hsla(light_palette.window_backdrop));
    assert_eq!(background.dark, hsla(dark_palette.window_backdrop));
    assert_ne!(background.light, background.dark);
}

#[test]
fn every_shadcn_name_maps_to_an_owner_token() {
    let bound = tokens();
    for (name, pick) in super::BINDINGS {
        let color = bound.color(name).expect("bound token resolves");
        let expected: Palette = super::palette(LightDark::Light);
        assert_eq!(color.light, hsla(pick(&expected)), "{name}");
    }
}

#[test]
fn hsla_conversion_covers_primaries_and_grey() {
    let red = hsla(Color::from_hex(0xff0000));
    assert_eq!((red.h, red.s, red.l), (0.0, 1.0, 0.5));
    let green = hsla(Color::from_hex(0x00ff00));
    assert!((green.h - (1.0 / 3.0)).abs() < 1e-6);
    let grey = hsla(Color::from_hex(0x808080));
    assert_eq!((grey.h, grey.s), (0.0, 0.0));
}

#[test]
fn tokens_for_each_skin_resolve_from_its_owner_palette() {
    use taskmanager_theme::Skin;

    for skin in Skin::ALL {
        let bound = super::tokens_for(skin);
        let chart = bound.color("chart-1").expect("chart-1 token is bound");
        let palette = super::palette_for(skin, LightDark::Light);
        assert_eq!(chart.light, hsla(palette.accent), "{}", skin.label());
    }
}
#[test]
fn skin_fonts_resolve_bundled_and_system_choices() {
    use taskmanager_theme::{FONT_MISANS_VF, FontChoice, FontRole, Skin};

    let availability = super::font_availability();
    let bundled = super::tokens_for_skin_fonts(
        Skin::Gnome,
        FontChoice::Bundled.config_token(FontRole::Ui),
        FontChoice::Bundled.config_token(FontRole::Mono),
        "System",
        false,
    );
    assert_eq!(
        bundled.font("font-sans").map(|v| v.as_ref()),
        Some(FONT_MISANS_VF)
    );
    let system = super::tokens_for_skin_fonts(Skin::Gnome, "system", "system", "System", false);
    assert_eq!(
        system.font("font-sans").map(|v| v.as_ref()),
        Some(availability.resolved_for(Skin::Gnome).ui)
    );
    assert!(availability.bundled_ui_available());
}

#[test]
fn forced_color_mode_pins_both_adaptive_slots() {
    use taskmanager_theme::Skin;

    for token in ["Light", "Dark", "EyeForest"] {
        let bound = super::tokens_for_skin_fonts(Skin::Gnome, "", "", token, false);
        let background = bound
            .color("background")
            .expect("background token is bound");
        assert_eq!(
            background.light, background.dark,
            "{token} must pin both slots to the forced palette"
        );
    }
    let adaptive = super::tokens_for_skin_fonts(Skin::Gnome, "", "", "System", false);
    let background = adaptive
        .color("background")
        .expect("background token is bound");
    assert_ne!(background.light, background.dark);
}

#[test]
fn high_contrast_axis_changes_owner_palette() {
    use taskmanager_theme::Skin;

    let plain = super::tokens_for_skin_fonts(Skin::Gnome, "", "", "System", false);
    let contrast = super::tokens_for_skin_fonts(Skin::Gnome, "", "", "System", true);
    let differs = super::BINDINGS.iter().any(|(name, _)| {
        plain.color(name).expect("bound").light != contrast.color(name).expect("bound").light
            || plain.color(name).expect("bound").dark != contrast.color(name).expect("bound").dark
    });
    assert!(
        differs,
        "high contrast must change at least one owner binding"
    );
}

#[test]
fn next_font_choice_walks_bundled_system_then_custom_families() {
    use taskmanager_theme::{FONT_MISANS_VF, FONT_ROBOTO_MONO, FontChoice};

    let availability = FontAvailability::from_installed_families([
        FONT_MISANS_VF,
        FONT_ROBOTO_MONO,
        "Alpha Font",
        "Beta Font",
    ]);
    assert_eq!(
        super::next_font_choice(FontChoice::Bundled, &availability),
        FontChoice::System
    );
    assert_eq!(
        super::next_font_choice(FontChoice::System, &availability),
        FontChoice::Custom("Alpha Font")
    );
    assert_eq!(
        super::next_font_choice(FontChoice::Custom("Alpha Font"), &availability),
        FontChoice::Custom("Beta Font")
    );
    assert_eq!(
        super::next_font_choice(FontChoice::Custom("Beta Font"), &availability),
        FontChoice::Bundled
    );
    let bundled_only =
        FontAvailability::from_installed_families([FONT_MISANS_VF, FONT_ROBOTO_MONO]);
    assert_eq!(
        super::next_font_choice(FontChoice::System, &bundled_only),
        FontChoice::Bundled
    );
}
