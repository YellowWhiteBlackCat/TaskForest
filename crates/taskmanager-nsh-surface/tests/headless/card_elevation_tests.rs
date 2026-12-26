// test-intent: behavior
//! A raised card floats: it carries the owner's two-layer drop shadow and
//! the owner's card fill sheen, and the hairline edge belongs to the cell
//! host (which cannot paint a blur) rather than to every card.

use std::collections::HashMap;

use nsh_core::element::{Environment, Root, Tokens};
use nsh_core::geometry::{px, size};
use nsh_core::platform::Idiom;
use nsh_core::prelude::*;
use nsh_core::{ApproxTextEngine, Core, MountItem, NodeId, ViewStyle};
use taskforest_core::config::Config;
use taskforest_core::core::appearance::DesktopAppearance;

use super::{paint_card_lift, paint_card_separation, surface_card};
use crate::theme_binding::{AppearanceBinding, FontBinding, tokens};

#[component]
fn CardFixture() -> impl IntoElement {
    view()
        .w_full()
        .child(surface_card().test_id("nsh-card").w(px(240.0)).h(px(120.0)))
}

#[derive(Default)]
struct Mounted {
    ids: HashMap<String, NodeId>,
    styles: HashMap<NodeId, ViewStyle>,
}

impl Mounted {
    fn collect(&mut self, core: &mut Core<ApproxTextEngine>) {
        for _ in 0..8 {
            let Some(batch) = core.commit() else {
                break;
            };
            for item in batch.items {
                match item {
                    MountItem::ViewProps { id, props } => {
                        if let Some(name) = &props.test_id {
                            self.ids.insert(name.to_string(), id);
                        }
                    }
                    MountItem::ViewStyle { id, style } => {
                        self.styles.insert(id, *style);
                    }
                    _ => {}
                }
            }
        }
    }
}

fn mount_card() -> ViewStyle {
    mount_with(tokens(), false)
}

/// The same card on a character grid: the terminal host.
fn mount_card_in_cells() -> ViewStyle {
    mount_with(tokens(), true)
}

fn mount_with(bound_tokens: Tokens, cell: bool) -> ViewStyle {
    let mut core = Core::new(ApproxTextEngine, size(px(480.0), px(240.0)));
    core.set_components(nsh_base::registry());
    if cell {
        core.set_environment(Environment {
            idiom: Idiom::Terminal,
            ..Environment::default()
        });
    }
    // The card resolves its owner tokens through deferred style closures, so
    // the surface itself must carry them, not only the root's declaration.
    core.set_tokens(bound_tokens.clone());
    core.mount_root(&Root::of::<CardFixture>().tokens(bound_tokens));
    let mut mounted = Mounted::default();
    mounted.collect(&mut core);
    let card_id = *mounted
        .ids
        .get("nsh-card")
        .expect("the card mounts with its stable test id");
    mounted
        .styles
        .get(&card_id)
        .expect("the card emits its rendered ViewStyle")
        .clone()
}

fn high_contrast_tokens() -> Tokens {
    let config = Config {
        hc: true,
        ..Config::default()
    };
    AppearanceBinding::from_config(&config, DesktopAppearance::default())
        .tokens(FontBinding::HostCells)
}

#[test]
fn the_card_surface_carries_a_real_two_layer_drop_shadow() {
    let style = mount_card();
    let effects = style
        .effects
        .as_ref()
        .expect("a raised card paints shadow layers");
    let mut outer: Vec<_> = effects
        .box_shadows
        .iter()
        .filter(|shadow| !shadow.inset)
        .collect();
    assert_eq!(
        outer.len(),
        2,
        "the card carries the owner's ambient + contact shadow: {:?}",
        effects.box_shadows
    );
    // Both layers cast a real blur: the shadow is what lifts the card off
    // the canvas, so neither layer may be a flat ring.
    for shadow in &outer {
        assert!(shadow.blur.0 > 0.0, "every shadow layer blurs: {shadow:?}");
        assert!(
            !shadow.color.is_transparent(),
            "every shadow layer carries the owner's ink: {shadow:?}"
        );
        assert!(
            shadow.offset_y.0 > 0.0,
            "every shadow layer falls below the card: {shadow:?}"
        );
    }
    // The tight contact layer is the one that keeps the edge attached to
    // the backdrop; the wide ambient layer is the lift above it.
    outer.sort_by(|a, b| a.blur.0.total_cmp(&b.blur.0));
    let (contact, ambient) = (outer[0], outer[1]);
    assert!(
        contact.blur.0 < ambient.blur.0,
        "the contact layer is the tighter one: {contact:?} vs {ambient:?}"
    );
    assert!(
        contact.offset_y.0 <= ambient.offset_y.0,
        "the contact layer falls no further than the ambient one: {contact:?} vs {ambient:?}"
    );
}

#[test]
fn the_card_surface_paints_the_owner_fill_sheen() {
    let style = mount_card();
    let effects = style
        .effects
        .as_ref()
        .expect("a raised card paints its fill sheen");
    assert_eq!(
        effects.background_images.len(),
        1,
        "the card paints one vertical fill gradient: {:?}",
        effects.background_images
    );
    let gradient = &effects.background_images[0];
    assert_eq!(gradient.stops.len(), 2, "the sheen has two stops");
    let top = gradient.stops[0].color;
    let bottom = gradient.stops[1].color;
    let luminance = |c: nsh_core::Color| {
        let (r, g, b, _) = c.to_f64();
        r * 0.2126 + g * 0.7152 + b * 0.0722
    };
    assert!(
        luminance(top) > luminance(bottom),
        "the sheen's top stop is the brighter one: {top:?} vs {bottom:?}"
    );
}

#[test]
fn the_card_surface_leaves_the_hairline_to_the_cell_host() {
    let style = mount_card();
    assert!(
        style.borders.widths.top.0 <= 0.0,
        "a point host separates the card with the shadow, not a border: {:?}",
        style.borders.widths
    );
}

/// A terminal host paints a character grid: a blurred shadow would blank
/// the neighbouring Cells, so the card keeps the owner's hairline edge and
/// casts no shadow at all.
#[test]
fn the_card_surface_degrades_to_a_hairline_on_a_character_grid() {
    let style = mount_card_in_cells();
    assert!(
        style.borders.widths.top.0 > 0.0,
        "a cell host keeps the owner's hairline edge: {:?}",
        style.borders.widths
    );
    let effects = style.effects.as_deref();
    let shadows = effects.map_or(0, |effects| effects.box_shadows.len());
    assert_eq!(
        shadows, 0,
        "a cell host casts no blurred shadow: it would blank the neighbouring Cells"
    );
    let gradients = effects.map_or(0, |effects| effects.background_images.len());
    assert_eq!(
        gradients, 0,
        "a cell host keeps the flat fill: one color per Cell would collapse the sheen to its brightest stop"
    );
}

/// High contrast must not paint a sheen highlight: the bound gradient stops
/// resolve to one flat color, so the card carries no top-edge lift in either
/// appearance. The owner's two-layer shadow stays intact on a point host.
#[test]
fn high_contrast_card_paints_no_gradient_highlight() {
    let bound = high_contrast_tokens();
    let style = mount_with(bound.clone(), false);
    let effects = style
        .effects
        .as_ref()
        .expect("the card still binds the owner's elevation channels");
    let gradient = &effects.background_images[0];
    assert_eq!(
        gradient.stops.len(),
        2,
        "the sheen channel keeps the owner's two-stop contract"
    );
    assert_eq!(
        gradient.stops[0].color, gradient.stops[1].color,
        "high contrast resolves both stops to one flat fill: no gradient highlight"
    );
    assert_eq!(
        effects
            .box_shadows
            .iter()
            .filter(|shadow| !shadow.inset)
            .count(),
        2,
        "high contrast still lifts the card with the owner's two shadow layers"
    );
    // The cell host applies the same flat fill without emitting any gradient.
    let cell = mount_with(bound, true);
    let cell_effects = cell.effects.as_deref();
    assert_eq!(
        cell_effects.map_or(0, |effects| effects.background_images.len()),
        0,
        "a cell host never paints a gradient, even in high contrast"
    );
    assert_eq!(
        cell_effects.map_or(0, |effects| effects.box_shadows.len()),
        0,
        "a cell host never casts a blurred shadow, even in high contrast"
    );
}

#[component]
fn LiftChannelsFixture() -> impl IntoElement {
    view()
        .w_full()
        .child(
            view()
                .w(px(240.0))
                .h(px(120.0))
                .style_with(paint_card_separation)
                .test_id("nsh-lift-separation"),
        )
        .child(
            view()
                .w(px(240.0))
                .h(px(120.0))
                .style_with(paint_card_lift)
                .test_id("nsh-lift-plain"),
        )
}

fn mount_lift_channels(cell: bool) -> HashMap<String, ViewStyle> {
    let bound = tokens();
    let mut core = Core::new(ApproxTextEngine, size(px(480.0), px(240.0)));
    core.set_components(nsh_base::registry());
    if cell {
        core.set_environment(Environment {
            idiom: Idiom::Terminal,
            ..Environment::default()
        });
    }
    core.set_tokens(bound.clone());
    core.mount_root(&Root::of::<LiftChannelsFixture>().tokens(bound));
    let mut mounted = Mounted::default();
    mounted.collect(&mut core);
    ["nsh-lift-separation", "nsh-lift-plain"]
        .into_iter()
        .map(|id| {
            let node = *mounted
                .ids
                .get(id)
                .unwrap_or_else(|| panic!("{id} mounts with its stable test id"));
            let style = mounted
                .styles
                .get(&node)
                .or_else(|| mounted.styles.values().next())
                .expect("the lift channel emits its rendered ViewStyle")
                .clone();
            (id.to_owned(), style)
        })
        .collect()
}

/// Every card family that calls `paint_card_separation` or `paint_card_lift`
/// (navigation chrome, toast, plain and primary cards) shares the owner's
/// two-layer shadow geometry on a point host and casts none on a cell host.
#[test]
fn card_lift_channels_bind_owner_geometry_and_degrade_on_a_cell_host() {
    let bound = tokens();
    let expected_blurs = [
        bound
            .number("card-shadow-contact-blur")
            .expect("contact blur"),
        bound
            .number("card-shadow-ambient-blur")
            .expect("ambient blur"),
    ];
    let expected_offsets = [
        bound
            .number("card-shadow-contact-offset")
            .expect("contact offset"),
        bound
            .number("card-shadow-ambient-offset")
            .expect("ambient offset"),
    ];
    let point = mount_lift_channels(false);
    for id in ["nsh-lift-separation", "nsh-lift-plain"] {
        let style = &point[id];
        let mut blurs: Vec<_> = style
            .effects
            .as_ref()
            .expect("a point host paints the owner's shadow")
            .box_shadows
            .iter()
            .filter(|shadow| !shadow.inset)
            .map(|shadow| (shadow.blur.0, shadow.offset_y.0))
            .collect();
        blurs.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(blurs.len(), 2, "{id}: owner two-layer projection");
        assert!(
            (blurs[0].0 - expected_blurs[0]).abs() < 1e-4
                && (blurs[1].0 - expected_blurs[1]).abs() < 1e-4,
            "{id}: owner blur geometry {blurs:?} vs {expected_blurs:?}"
        );
        assert!(
            (blurs[0].1 - expected_offsets[0]).abs() < 1e-4
                && (blurs[1].1 - expected_offsets[1]).abs() < 1e-4,
            "{id}: owner offset geometry {blurs:?} vs {expected_offsets:?}"
        );
    }
    assert_eq!(
        point["nsh-lift-separation"]
            .effects
            .as_ref()
            .map_or(0, |effects| effects.box_shadows.len()),
        2,
        "separation keeps the owner's two-layer lift on a point host"
    );

    let cell = mount_lift_channels(true);
    for id in ["nsh-lift-separation", "nsh-lift-plain"] {
        let effects = cell[id].effects.as_deref();
        assert_eq!(
            effects.map_or(0, |effects| effects.box_shadows.len()),
            0,
            "{id}: a cell host casts no shadow that would blank neighbouring Cells"
        );
    }
    assert!(
        cell["nsh-lift-separation"].borders.widths.top.0 > 0.0,
        "separation keeps the owner's hairline edge on a character grid"
    );
}
