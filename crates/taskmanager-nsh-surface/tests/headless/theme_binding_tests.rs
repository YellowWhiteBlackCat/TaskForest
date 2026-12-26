use super::{AppearanceBinding, FontBinding, hsla, tokens};
use taskmanager_theme::{Color, FontAvailability, LightDark, ModePreference, Palette, Skin};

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
    let bundled = tokens_for_skin_fonts(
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
    let system = tokens_for_skin_fonts(Skin::Gnome, "system", "system", "System", false);
    assert_eq!(
        system.font("font-sans").map(|v| v.as_ref()),
        Some(availability.resolved_for(Skin::Gnome).ui)
    );
    assert!(availability.bundled_ui_available());
}

#[test]
fn forced_color_mode_pins_both_adaptive_slots() {
    for token in ["Light", "Dark", "EyeForest"] {
        let bound = tokens_for_skin_fonts(Skin::Gnome, "", "", token, false);
        let background = bound
            .color("background")
            .expect("background token is bound");
        assert_eq!(
            background.light, background.dark,
            "{token} must pin both slots to the forced palette"
        );
    }
    let adaptive = tokens_for_skin_fonts(Skin::Gnome, "", "", "System", false);
    let background = adaptive
        .color("background")
        .expect("background token is bound");
    assert_ne!(background.light, background.dark);
}

#[test]
fn high_contrast_axis_changes_owner_palette() {
    let plain = tokens_for_skin_fonts(Skin::Gnome, "", "", "System", false);
    let contrast = tokens_for_skin_fonts(Skin::Gnome, "", "", "System", true);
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

#[test]
fn focus_ink_and_panel_corner_follow_each_skin_in_both_appearances() {
    use taskmanager_theme::{HighContrast, ResolvedFonts, Skin, Theme};

    for skin in Skin::ALL {
        let bound = super::tokens_for(skin);
        let ring = bound.color("ring").expect("NSH focus ink");
        let light = Theme::build(
            skin,
            LightDark::Light,
            HighContrast::Off,
            ResolvedFonts::system_for(skin),
        )
        .with_focus_visible(true)
        .palette();
        let dark = Theme::build(
            skin,
            LightDark::Dark,
            HighContrast::Off,
            ResolvedFonts::system_for(skin),
        )
        .with_focus_visible(true)
        .palette();
        assert_eq!(ring.light, hsla(light.ring));
        assert_eq!(ring.dark, hsla(dark.ring));
        assert!(ring.light.a > 0.0 && ring.dark.a > 0.0);
        assert_eq!(
            bound.number(super::PANEL_RADIUS_TOKEN),
            Some(light.panel_radius.0)
        );
        assert_eq!(bound.number("radius"), Some(light.control_radius.0));
    }
}

fn tokens_for_skin_fonts(
    skin: Skin,
    ui_token: &str,
    mono_token: &str,
    mode_token: &str,
    high_contrast: bool,
) -> nsh_core::element::Tokens {
    AppearanceBinding {
        skin,
        mode: ModePreference::from_config_token(mode_token),
        high_contrast,
        native_mode: None,
        ui_font: ui_token.to_owned(),
        mono_font: mono_token.to_owned(),
    }
    .tokens(FontBinding::Configured)
}

#[test]
fn observed_native_skin_and_scheme_win_only_without_explicit_overrides() {
    use taskforest_core::config::Config;
    use taskforest_core::core::appearance::{
        DesktopAppearance, DesktopFamily, PreferredColorScheme,
    };
    let observed = DesktopAppearance {
        family: DesktopFamily::Kde,
        color_scheme: PreferredColorScheme::Dark,
        high_contrast: None,
    };
    let baseline = AppearanceBinding::from_config(&Config::default(), observed);
    assert_eq!(baseline.skin, Skin::Kde);
    assert_eq!(baseline.mode, ModePreference::FollowNative);
    let colors = baseline.tokens(FontBinding::HostCells);
    let background = colors.color("background").expect("native background");
    assert_eq!(background.light, background.dark);
    assert_eq!(
        background.dark,
        hsla(super::palette_for(Skin::Kde, LightDark::Dark).window_backdrop)
    );

    let explicit = Config {
        skin: Skin::Windows.config_token().to_owned(),
        mode: LightDark::Light.config_token().to_owned(),
        ..Config::default()
    };
    let overridden = AppearanceBinding::from_config(&explicit, observed);
    assert_eq!(overridden.skin, Skin::Windows);
    assert_eq!(overridden.mode, ModePreference::Explicit(LightDark::Light));
    assert_eq!(overridden.native_mode, None);
}
