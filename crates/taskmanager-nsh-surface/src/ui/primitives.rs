//! Shared NSH design primitives built strictly over the single-authority
//! `nsh_base::theme()` tokens, `taskmanager_icons`, and `taskmanager_theme`.
//!
//! All TaskForest NSH surfaces consume these builders instead of repeating
//! ad-hoc borders, shadows, pill states, badges, or bare empty-state labels.
//! Surfaces stay intentionally airy (soft hairlines, subtle elevation, regular
//! tabular numerals) so live telemetry curves remain the focal point.
//! Cell-mode terminal hosts keep their character-grid geometry and call these
//! helpers only on point-mode branches.
//!
//! ELEVATION is the theme owner's contract, not a view's: the card surface
//! binds the owner's two-layer shadow (ink and geometry), the owner's card
//! fill sheen and the owner's hairline edge, so a card floats the way the
//! reference does — the shadow separates it from the canvas, not a border. A
//! cell host cannot paint a blurred shadow (its shadow contract blanks the
//! neighbouring Cells), so it keeps the hairline and casts none.

use nsh_base::{ButtonElement, button, theme};
use nsh_core::Color;
use nsh_core::element::{ImageSrc, StyleRefinement};
use nsh_core::platform::Idiom;
use nsh_core::prelude::*;
use taskmanager_icons::asset_bytes;
use taskmanager_theme::color::Weight;
use taskmanager_theme::tokens::{
    FONT_WEIGHT_BOLD, FONT_WEIGHT_HEADER, FONT_WEIGHT_MEDIUM, FONT_WEIGHT_NORMAL, SPACE_4, SPACE_6,
    SPACE_8, SPACE_12,
};
use taskmanager_ui_contract::{FactTone, IconId};

use super::ChromeMetrics;
use crate::theme_binding::{
    CARD_EDGE_TOKEN, CARD_GRADIENT_FROM_TOKEN, CARD_GRADIENT_TO_TOKEN, CARD_SHADOW_AMBIENT_TOKEN,
    CARD_SHADOW_CONTACT_TOKEN, CARD_SHADOW_GEOMETRY_TOKENS,
};

/// Convert an owner [`Weight`] token to an NSH [`FontWeight`].
#[must_use]
pub const fn font_weight(weight: Weight) -> FontWeight {
    FontWeight(weight.0 as u16)
}

/// Capture the desktop host's reactive [`ChromeMetrics`] context at build
/// time. Standalone test mounts without a shell root fall back to
/// [`ChromeMetrics::standard`].
#[must_use]
pub fn chrome_metrics_context() -> Option<Memo<ChromeMetrics>> {
    use_context::<Memo<ChromeMetrics>>()
}

/// Read the active [`ChromeMetrics`] from a captured optional context handle.
#[must_use]
pub fn read_metrics(metrics: Option<Memo<ChromeMetrics>>) -> ChromeMetrics {
    metrics
        .as_ref()
        .map_or_else(ChromeMetrics::standard, Memo::get)
}

/// Scale a baseline logical extent (authored at `UiSize::Small` / 14 px body)
/// by the active [`ChromeMetrics::scale`].
#[must_use]
pub fn scaled_extent(metrics: Option<Memo<ChromeMetrics>>, base_px: f32) -> Points {
    px(base_px * read_metrics(metrics).scale)
}

/// Resolve an [`AdaptiveColor`] to the active scheme's concrete [`Hsla`] for
/// native canvas paints such as linear gradients.
#[must_use]
pub fn resolve_color(color: AdaptiveColor) -> Hsla {
    if dark() { color.dark } else { color.light }
}

/// The theme's owner token for `name`, resolved for the active appearance.
fn owner_token(name: &str) -> AdaptiveColor {
    let current = theme();
    current
        .tokens()
        .color(name)
        .unwrap_or(AdaptiveColor::TRANSPARENT)
}

/// The theme's owner token for `name` as the concrete [`Color`] the shadow
/// and gradient paints take.
fn owner_color(name: &str) -> Color {
    Color::from(resolve_color(owner_token(name)))
}

/// The theme's owner token number for `name`, in the owner's logical units.
fn owner_length(name: &str) -> Points {
    let current = theme();
    px(current.tokens().number(name).unwrap_or(0.0))
}

/// The shared card elevation shadow: the owner's two-layer ambient/contact
/// projection, each layer with its own offset, blur and ink.
///
/// The layers are CSS-ordered (top layer first) so the tight contact shadow
/// paints over the wide ambient one. Both inks and both geometries come from
/// `taskmanager-theme` — the view authors no shadow ladder and no hex.
#[must_use]
pub fn card_shadow_layers() -> [BoxShadow; 2] {
    let ambient_offset = owner_length(CARD_SHADOW_GEOMETRY_TOKENS[0]);
    let ambient_blur = owner_length(CARD_SHADOW_GEOMETRY_TOKENS[1]);
    let contact_offset = owner_length(CARD_SHADOW_GEOMETRY_TOKENS[2]);
    let contact_blur = owner_length(CARD_SHADOW_GEOMETRY_TOKENS[3]);
    [
        BoxShadow {
            offset_x: Points::ZERO,
            offset_y: contact_offset,
            blur: contact_blur,
            spread: Points::ZERO,
            color: owner_color(CARD_SHADOW_CONTACT_TOKEN),
            inset: false,
        },
        BoxShadow {
            offset_x: Points::ZERO,
            offset_y: ambient_offset,
            blur: ambient_blur,
            spread: Points::ZERO,
            color: owner_color(CARD_SHADOW_AMBIENT_TOKEN),
            inset: false,
        },
    ]
}

/// Whether this host paints a character grid (the terminal product).
fn is_cell_host() -> bool {
    idiom() == Idiom::Terminal
}

/// Paint a raised surface's separation on `s`: the owner's two-layer drop
/// shadow on a point host, the owner's hairline edge on a cell host.
///
/// This is the one place a card decides HOW it separates from the canvas, so
/// every card family (`surface_card`, a chart frame) binds the same rule
/// instead of each choosing a border or a Tailwind shadow preset.
#[must_use]
pub fn paint_card_separation(s: StyleRefinement) -> StyleRefinement {
    if is_cell_host() {
        s.border_1()
            .border_color(move || owner_token(CARD_EDGE_TOKEN))
    } else {
        paint_card_lift(s)
    }
}

/// Paint only the owner's drop shadow on `s`, where the host can paint one.
///
/// A cell host draws on a character grid: a blurred shadow would blank the
/// neighbouring Cells, so it casts none and keeps whatever edge its caller
/// gave it. For a card that owns its own edge and fill (a selectable row).
#[must_use]
pub fn paint_card_lift(s: StyleRefinement) -> StyleRefinement {
    if is_cell_host() {
        s
    } else {
        s.shadow(card_shadow_layers())
    }
}

/// Paint the owner's card fill sheen on `s` (the top stop lifts, the bottom
/// settles) over whatever fill the caller already set.
///
/// A cell host draws one color per Cell, so a gradient there would collapse
/// to its brightest stop and replace the flat fill: it keeps the flat fill.
#[must_use]
pub fn paint_card_sheen(s: StyleRefinement) -> StyleRefinement {
    if is_cell_host() {
        s
    } else {
        s.bg_linear_to_b()
            .gradient_from(move || owner_token(CARD_GRADIENT_FROM_TOKEN))
            .gradient_to(move || owner_token(CARD_GRADIENT_TO_TOKEN))
    }
}

/// Primary elevated card surface: the owner's card fill sheen and the
/// owner's real two-layer drop shadow, so the card floats above the canvas
/// instead of sitting flat behind a border.
///
/// A point host (the desktop window) paints the shadow and no hairline: the
/// shadow is what separates the card from the canvas. A cell host (the
/// terminal) cannot paint a blurred shadow — its shadow contract blanks the
/// neighbouring Cells, which a page card must never do — so it keeps the
/// owner's hairline edge and casts none.
#[must_use]
pub fn surface_card() -> View {
    card_surface(true).style_with(paint_card_separation)
}

/// A primary card surface whose fill and edge the caller owns.
///
/// A selectable card paints its own state fill (a selection tint) and its own
/// state edge (the selection accent), so it takes no sheen and no card
/// hairline of its own: the sheen would cover the caller's fill, and the
/// card edge would compete with the accent. It keeps the lift: the owner's
/// two-layer shadow where the host can paint one.
#[must_use]
pub fn surface_card_plain() -> View {
    card_surface(false).style_with(paint_card_lift)
}

/// The shared card surface: `sheen` paints the owner's card fill gradient
/// over the card color; without it the caller owns the fill.
fn card_surface(sheen: bool) -> View {
    let card = view()
        .flex_col()
        .min_w_0()
        .rounded_lg()
        .bg(move || theme().card);
    if sheen {
        card.style_with(paint_card_sheen)
    } else {
        card
    }
}

/// Secondary inset card surface with subtle border and background tint.
///
/// An inset surface sits INSIDE its parent: it keeps a hairline edge and a
/// recessed fill, and casts no shadow (the parent's own elevation already
/// separates it from the canvas).
#[must_use]
pub fn surface_subcard() -> View {
    view()
        .flex_col()
        .min_w_0()
        .rounded_lg()
        .border_1()
        .border_color(move || theme().border.opacity(0.42))
        .bg(move || theme().background)
}

/// Apply the canonical desktop pill / segmented control styling. Selected
/// pills use a solid primary fill with `primary_foreground` text across every
/// page and inspector dialog so selection never splits between hollow and
/// solid treatments.
pub fn style_pill_button(
    control: ButtonElement,
    selected: impl Fn() -> bool + Copy + 'static,
) -> ButtonElement {
    control
        .min_w_0()
        .flex_row()
        .items_center()
        .justify_center()
        .px(px(SPACE_12.0))
        .py(px(SPACE_4.0))
        .rounded_full()
        .border_1()
        .border_color(move || {
            if selected() {
                theme().primary
            } else {
                theme().border.opacity(0.55)
            }
        })
        .bg(move || {
            if selected() {
                theme().primary
            } else {
                theme().card
            }
        })
        .hover(|s| {
            s.bg(move || {
                if selected() {
                    theme().primary
                } else {
                    theme().muted
                }
            })
        })
        .focus_visible(|s| s.border_1().border_color(move || theme().ring))
}

/// Build a canonical desktop pill button with reactive label coloring bound to
/// `selected`.
pub fn pill_button(
    label: impl Fn() -> String + 'static,
    selected: impl Fn() -> bool + Copy + 'static,
) -> ButtonElement {
    style_pill_button(button(), selected).child(
        text(label)
            .number_of_lines(1)
            .font_weight(font_weight(FONT_WEIGHT_HEADER))
            .text_color(move || {
                if selected() {
                    theme().primary_foreground
                } else {
                    theme().foreground
                }
            }),
    )
}

/// Apply the canonical desktop action-button styling (rounded rectangle with
/// subtle hairline border, hover state, and keyboard focus ring).
pub fn style_action_button(control: ButtonElement) -> ButtonElement {
    control
        .min_w_0()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(SPACE_6.0))
        .px(px(SPACE_12.0))
        .py(px(SPACE_4.0))
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().border.opacity(0.55))
        .bg(move || theme().card)
        .hover(|s| s.bg(move || theme().muted))
        .focus_visible(|s| s.border_1().border_color(move || theme().ring))
}

/// Visual tone for [`badge`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeTone {
    /// Quiet neutral chip on `muted`.
    Muted,
    /// Bordered neutral chip on `card`.
    Neutral,
    /// Solid primary chip for live emphasis.
    Primary,
    /// Soft borderless tinted chip for live numeric readouts.
    Accent,
    /// Destructive emphasis chip for failed/critical states.
    Danger,
}

/// Compact pill badge with tabular numerals for counts, status tags, and live
/// chart readouts.
pub fn badge(label: impl Fn() -> String + 'static, tone: BadgeTone) -> View {
    let metrics = chrome_metrics_context();
    let shell = view()
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .px(px(7.0))
        .py(px(1.5))
        .rounded_full();
    let shell = match tone {
        BadgeTone::Muted => shell.bg(move || theme().muted.opacity(0.85)),
        BadgeTone::Neutral => shell
            .bg(move || theme().card.opacity(0.9))
            .border_1()
            .border_color(move || theme().border.opacity(0.5)),
        BadgeTone::Primary => shell.bg(move || theme().primary),
        BadgeTone::Accent => shell.bg(move || theme().primary.opacity(0.14)),
        BadgeTone::Danger => shell.bg(move || theme().destructive.opacity(0.14)),
    };
    shell.child(
        text(label)
            .tabular_nums()
            .number_of_lines(1)
            .text_size(move || read_metrics(metrics).caption_font)
            .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
            .text_color(move || match tone {
                BadgeTone::Primary => theme().primary_foreground,
                BadgeTone::Danger => theme().destructive,
                BadgeTone::Muted => theme().muted_foreground,
                BadgeTone::Neutral | BadgeTone::Accent => theme().foreground,
            }),
    )
}

/// One KPI tile: a muted label, the value as the dominant element, an
/// optional comparison line, and an optional extra layer (a bar or a
/// sparkline). The value is the largest thing on the tile and the label sits
/// directly above it, so a row of tiles reads as numbers first and names
/// second. Every tile in a row shares this anatomy.
pub fn kpi_tile(
    label: impl Fn() -> String + 'static,
    value: impl Fn() -> String + 'static,
    accent: impl Fn() -> AdaptiveColor + 'static,
) -> View {
    let metrics = chrome_metrics_context();
    view()
        .flex_col()
        .min_w_0()
        .gap(px(2.0))
        .child(
            text(label)
                .min_w_0()
                .truncate()
                .number_of_lines(1)
                .text_size(move || read_metrics(metrics).caption_font)
                .text_color(move || theme().muted_foreground),
        )
        .child(
            text(value)
                .min_w_0()
                .truncate()
                .number_of_lines(1)
                .tabular_nums()
                .text_size(move || read_metrics(metrics).header_font)
                .font_weight(font_weight(FONT_WEIGHT_HEADER))
                .text_color(accent),
        )
}

/// The accent a fact's anchor wears, from the shared theme's chart inks.
#[must_use]
pub fn fact_tone_color(tone: FactTone) -> AdaptiveColor {
    match tone {
        FactTone::Cpu | FactTone::Load => theme().chart_1,
        FactTone::Memory => theme().chart_2,
        FactTone::Gpu => theme().chart_3,
        FactTone::Network => theme().chart_4,
        FactTone::Disk => theme().chart_5,
        FactTone::Process => theme().chart_1,
        FactTone::Health => theme().destructive,
        FactTone::Settings => theme().muted_foreground,
    }
}

/// One reading row in the compact metric list: a tinted icon anchor, the
/// fact's label, and its value pushed to the right.
///
/// This is the shape the expert dashboards use for a dense reading list:
/// the icon is a scan anchor, the label names the fact, and the value sits
/// on a shared right edge so a column of numbers can be compared without
/// reading a sentence. The icon never carries the meaning alone — the
/// label is always present beside it.
///
/// DENSITY CONTRACT: the row is ONE line at the caption rung, and its
/// height is bounded by [`FACT_ROW_HEIGHT`] logical px. The icon disc is
/// deliberately SMALLER than that budget (see [`FACT_ICON_SLOT`]), so the
/// anchor never stretches the row into a second line's worth of height:
/// a rail that spends 20px of icon per fact loses a whole fact per ten
/// rows. A fact row that does not fit its budget truncates its own label
/// and value — it never wraps into a taller row.
pub fn icon_row(
    icon: Option<IconId>,
    tone: Option<FactTone>,
    label: impl Fn() -> String + 'static,
    value: impl Fn() -> String + 'static,
) -> View {
    let metrics = chrome_metrics_context();
    let tone = tone.unwrap_or(FactTone::Load);
    fact_row_shell()
        .child(
            when(
                move || icon.is_some(),
                move || {
                    // The anchor is a soft tinted disc: it marks the reading
                    // without competing with the value for attention.
                    view()
                        .flex_shrink_0()
                        .w(px(FACT_ICON_SLOT))
                        .h(px(FACT_ICON_SLOT))
                        .rounded_full()
                        .bg(move || fact_tone_color(tone).opacity(0.16))
                        .items_center()
                        .justify_center()
                        .child(icon_glyph(
                            icon.unwrap_or(IconId::Performance),
                            move || px(FACT_ICON_GLYPH),
                            move || fact_tone_color(tone),
                        ))
                },
            )
            .otherwise(|| {
                // Reserve the anchor's column even when a fact has no mark, so
                // every label in the list starts on the same edge.
                view()
                    .w(px(FACT_ICON_SLOT))
                    .h(px(FACT_ICON_SLOT))
                    .flex_shrink_0()
            }),
        )
        .child(
            text(label)
                .min_w_0()
                .flex_1()
                .truncate()
                .number_of_lines(1)
                .text_size(move || read_metrics(metrics).caption_font)
                .text_color(move || theme().muted_foreground),
        )
        .child(
            text(value)
                .flex_shrink_0()
                .truncate()
                .number_of_lines(1)
                .tabular_nums()
                .text_size(move || read_metrics(metrics).caption_font)
                .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                .text_color(move || theme().foreground),
        )
}

/// The detail line of the fact above it in the same compact metric list.
///
/// A compound fact whose parts do not fit one line is emitted by its owner as
/// a labelled reading followed by a label-less continuation. It shares the
/// exact row shell, height, type rung, tabular numerals and right edge of
/// [`icon_row`], so the rail keeps ONE row style and one value column: the
/// continuation simply spends no anchor and no label.
pub fn continuation_row(value: impl Fn() -> String + 'static) -> View {
    let metrics = chrome_metrics_context();
    fact_row_shell().child(
        text(value)
            .flex_1()
            .min_w_0()
            .text_right()
            .truncate()
            .number_of_lines(1)
            .tabular_nums()
            .text_size(move || read_metrics(metrics).caption_font)
            .text_color(move || theme().muted_foreground),
    )
}

/// The one row shell every dense fact line uses: a single bounded line at
/// the caption rung, with a stable test id for layout measurement.
fn fact_row_shell() -> View {
    view()
        .test_id(FACT_ROW_TEST_ID)
        .flex_row()
        .items_center()
        .gap(px(SPACE_6.0))
        .min_w_0()
        .w_full()
        .h(px(FACT_ROW_HEIGHT))
}

/// The stable test id of one dense fact row. Several rows mount at once, so
/// a harness collects every node with this name instead of looking one up.
pub const FACT_ROW_TEST_ID: &str = "nsh-fact-row";

/// The height of one dense fact row, in logical px.
///
/// A rail that shows a reading per line spends this budget per reading.
/// It is derived from the caption rung's own line box plus the hairline
/// gutter the row keeps, so the row never claims more height than its type
/// needs: a fact row is a LINE, not a band.
pub const FACT_ROW_HEIGHT: f32 = 22.0;

/// The width of the icon anchor column in a dense fact row.
///
/// The anchor is a scan aid, not a picture: it keeps a small disc so the
/// label starts as far left as the GPUI reference does and the value column
/// gets the room the numbers need.
pub const FACT_ICON_SLOT: f32 = 14.0;

/// The glyph extent painted inside the fact row's icon anchor.
pub const FACT_ICON_GLYPH: f32 = 9.0;

/// One compact fact: a muted label and its value inside a bordered pill.
///
/// The page summary reads as a row of these instead of a run of text with
/// separators: every fact keeps its own edge and its own column, so the row
/// scans and stays aligned with the controls beside it.
pub fn fact_chip(
    label: impl Fn() -> String + 'static,
    value: impl Fn() -> String + 'static,
) -> View {
    let metrics = chrome_metrics_context();
    view()
        .flex_row()
        .items_baseline()
        .flex_shrink_0()
        .gap(px(5.0))
        .px_2()
        .py(px(2.0))
        .rounded_full()
        .border_1()
        .border_color(move || theme().border.opacity(0.42))
        .bg(move || theme().card)
        .child(
            text(label)
                .flex_shrink_0()
                .number_of_lines(1)
                .text_size(move || read_metrics(metrics).caption_font)
                .text_color(move || theme().muted_foreground),
        )
        .child(
            text(value)
                .flex_shrink_0()
                .number_of_lines(1)
                .tabular_nums()
                .text_size(move || read_metrics(metrics).caption_font)
                .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                .text_color(move || theme().foreground),
        )
}

/// A horizontal proportion bar over a muted track. The filled part is the
/// measured share; the track is the whole group, so a reader compares shares
/// across rows without reading a number.
pub fn share_bar(
    fraction: impl Fn() -> f32 + 'static,
    tint: impl Fn() -> AdaptiveColor + 'static,
) -> View {
    view()
        .flex_shrink_0()
        .w(px(BAR_TRACK_WIDTH))
        .h(px(6.0))
        .rounded_full()
        .bg(move || theme().muted.opacity(0.45))
        .child(
            view()
                .h_full()
                .w(move || {
                    let share = fraction().clamp(0.0, 1.0);
                    px(BAR_TRACK_WIDTH * share)
                })
                .rounded_full()
                .bg(tint),
        )
}

/// The shared width of a [`share_bar`] track.
pub const BAR_TRACK_WIDTH: f32 = 132.0;

/// Compact tinted status chip whose colors come from the caller's semantic
/// mapping. Panels own their layout around it (width, alignment, grouping)
/// while the pill itself stays one component.
pub fn tone_chip(
    label: impl Fn() -> String + 'static,
    background: impl Fn() -> AdaptiveColor + 'static,
    foreground: impl Fn() -> AdaptiveColor + 'static,
) -> View {
    let metrics = chrome_metrics_context();
    view()
        .flex_row()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .px(px(7.0))
        .py(px(1.5))
        .rounded_full()
        .bg(background)
        .child(
            text(label)
                .tabular_nums()
                .number_of_lines(1)
                .text_size(move || read_metrics(metrics).caption_font)
                .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                .text_color(foreground),
        )
}

/// Unified section heading with optional right-aligned count badge.
pub fn section_heading(title: impl Fn() -> String + 'static, count: Option<usize>) -> View {
    let metrics = chrome_metrics_context();
    let row = view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(SPACE_8.0))
        .min_w_0()
        .child(
            text(title)
                .min_w_0()
                .truncate()
                .text_size(move || read_metrics(metrics).caption_font)
                .font_weight(font_weight(FONT_WEIGHT_MEDIUM))
                .text_color(move || theme().muted_foreground),
        );
    match count {
        Some(value) => row
            .child(badge(move || value.to_string(), BadgeTone::Muted).test_id("nsh-section-count")),
        None => row,
    }
}

/// Standardized left-label / right-tabular-value row separated by whitespace
/// rather than stacked horizontal rules for crisp scanability.
pub fn kv_row(label: impl Fn() -> String + 'static, value: impl Fn() -> String + 'static) -> View {
    let metrics = chrome_metrics_context();
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(SPACE_8.0))
        .min_w_0()
        .py(px(1.5))
        .child(
            text(label)
                .flex_shrink_0()
                .text_size(move || read_metrics(metrics).caption_font)
                .text_color(move || theme().muted_foreground),
        )
        .child(
            text(value)
                .flex_1()
                .min_w_0()
                .text_right()
                .truncate()
                .tabular_nums()
                .selectable(true)
                .text_size(move || read_metrics(metrics).caption_font)
                .font_weight(font_weight(FONT_WEIGHT_NORMAL))
                .text_color(move || theme().foreground),
        )
}

/// Render an owner [`IconId`] SVG tinted to `color` with a reactive point extent.
#[must_use]
pub fn icon_glyph(
    icon: IconId,
    size: impl Fn() -> Points + Copy + 'static,
    color: impl Fn() -> AdaptiveColor + 'static,
) -> AnyElement {
    match asset_bytes(icon).and_then(|bytes| std::str::from_utf8(bytes).ok()) {
        Some(markup) => image(ImageSrc::svg_markup(markup))
            .w(size)
            .h(size)
            .flex_shrink_0()
            .tint_color(color)
            .into_element(),
        None => view().w(size).h(size).flex_shrink_0().into_element(),
    }
}

/// Centered empty/waiting state card with tinted icon badge, crisp title, and
/// concise muted explanation so sparse panels never collapse into a blank void.
pub fn empty_state_card(
    icon: IconId,
    title: impl Fn() -> String + 'static,
    detail: impl Fn() -> String + 'static,
) -> View {
    let metrics = chrome_metrics_context();
    surface_card()
        .w_full()
        .items_center()
        .justify_center()
        .py(move || scaled_extent(metrics, 36.0))
        .px(move || scaled_extent(metrics, 24.0))
        .gap(px(SPACE_8.0))
        .child(
            view()
                .w(move || scaled_extent(metrics, 44.0))
                .h(move || scaled_extent(metrics, 44.0))
                .rounded_full()
                .bg(move || theme().muted)
                .items_center()
                .justify_center()
                .child(icon_glyph(
                    icon,
                    move || scaled_extent(metrics, 22.0),
                    move || theme().muted_foreground,
                )),
        )
        .child(
            text(title)
                .font_weight(font_weight(FONT_WEIGHT_BOLD))
                .text_color(move || theme().foreground),
        )
        .child(
            text(detail)
                .max_w(move || scaled_extent(metrics, 460.0))
                .text_center()
                .text_color(move || theme().muted_foreground),
        )
}

/// A compact inline empty state: a tinted icon beside one muted line.
///
/// A panel with nothing to show says so in one line with a mark, instead of
/// a heading plus a sentence. The icon is the visual anchor; the text still
/// carries the meaning, so the state never depends on the glyph alone.
pub fn inline_empty(icon: IconId, detail: impl Fn() -> String + 'static) -> View {
    let metrics = chrome_metrics_context();
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .min_w_0()
        .w_full()
        .child(
            view()
                .flex_shrink_0()
                .w(px(22.0))
                .h(px(22.0))
                .rounded_full()
                .bg(move || theme().muted.opacity(0.85))
                .items_center()
                .justify_center()
                .child(icon_glyph(
                    icon,
                    move || px(12.0),
                    move || theme().muted_foreground,
                )),
        )
        .child(
            text(detail)
                .min_w_0()
                .flex_1()
                .truncate()
                .number_of_lines(1)
                .text_size(move || read_metrics(metrics).caption_font)
                .text_color(move || theme().muted_foreground),
        )
}

/// Hairline horizontal divider inside cards and sections.
#[must_use]
pub fn divider() -> View {
    view()
        .w_full()
        .h(px(1.0))
        .flex_shrink_0()
        .bg(move || theme().border.opacity(0.45))
}

#[cfg(test)]
#[path = "../../tests/headless/primitives_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../tests/headless/card_elevation_tests.rs"]
mod card_elevation_tests;
