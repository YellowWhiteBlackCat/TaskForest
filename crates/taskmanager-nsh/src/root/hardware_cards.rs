//! Graphical Hardware cards (GPUI System page hero/tile/section
//! cards, NSH view form): hero identity block, parameter tile row,
//! and one card block per section group, all bound to the
//! structured bridge projection.

use nsh_base::theme;
use nsh_core::prelude::*;

use taskmanager_nsh_surface::bridge::HardwareView;

/// Hero block + tile row + section cards for the Hardware section.
pub(crate) fn hardware_cards(hw: HardwareView) -> impl IntoElement {
    let mut hero = view()
        .flex_col()
        .gap_1()
        .child(text(hw.hero_title).text_color(move || theme().foreground));
    if !hw.hero_subtitle.is_empty() {
        hero = hero.child(text(hw.hero_subtitle).text_color(move || theme().foreground));
    }
    if let Some(badge) = &hw.hero_badge {
        hero = hero.child(text(badge.clone()).text_color(move || theme().foreground));
    }
    let mut cards = view().flex_col().gap_2().child(hero);
    if !hw.tiles.is_empty() {
        let mut tiles = view().flex_row().gap_2();
        for (label, value) in &hw.tiles {
            tiles = tiles.child(
                view()
                    .flex_col()
                    .gap_1()
                    .bg(move || theme().card)
                    .child(text(label.clone()).text_color(move || theme().foreground))
                    .child(text(value.clone()).text_color(move || theme().foreground)),
            );
        }
        cards = cards.child(tiles);
    }
    for group in &hw.groups {
        let mut card = view()
            .flex_col()
            .gap_1()
            .bg(move || theme().card)
            .child(text(group.title.clone()).text_color(move || theme().foreground));
        for (label, value) in &group.rows {
            card = card
                .child(text(format!("{label}: {value}")).text_color(move || theme().foreground));
        }
        cards = cards.child(card);
    }
    cards
}
