//! Shared Memory Performance composition card.
//!
//! The owner projection freezes semantic segments and swap facts once. Both
//! hosts consume these rows; desktop paints bars while the terminal paints
//! bounded text and cell bars.

use std::hash::Hash;

use nsh_base::theme;
use nsh_core::prelude::*;
use taskforest_core::core::percent::percent_text;
use taskforest_core::core::units::{QuantityFamily, UnitPreferences, bytes_percent};
use taskmanager_application::i18n::t;
use taskmanager_shell::memory::MemSegmentKind;
use taskmanager_shell::presentation::missing_value;
use taskmanager_theme::tokens;

use crate::bridge::ViewModel;
use crate::bridge::perf::{MemoryCompositionView, MemorySegmentView, MemorySwapView};
use crate::snapshot::cells::wrap;
use crate::ui::primitives::surface_card;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum Slot {
    #[default]
    Heading,
    Bar,
    Segment(usize),
    Swap,
    SwapBar,
}

impl Slot {
    fn node(self) -> &'static str {
        match self {
            Self::Heading => "nsh-memory-composition-heading",
            Self::Bar => "nsh-memory-composition-bar",
            Self::Segment(_) => "nsh-memory-composition-segment",
            Self::Swap => "nsh-memory-composition-swap",
            Self::SwapBar => "nsh-memory-composition-swap-bar",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Ink {
    Active,
    Inactive,
    Cache,
    ZfsArc,
    Free,
    Other,
    SwapUsed,
    SwapFree,
}

impl Ink {
    fn color(self) -> AdaptiveColor {
        let palette = theme();
        match self {
            Self::Active => palette.chart_2,
            Self::Inactive => palette.chart_1,
            Self::Cache => palette.chart_5,
            Self::ZfsArc => palette.chart_5.opacity(0.55),
            Self::Free => palette.muted_foreground,
            Self::Other => palette.muted,
            Self::SwapUsed => palette.chart_4,
            Self::SwapFree => palette.chart_4.opacity(0.25),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Band {
    ink: Ink,
    bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryCompositionRow {
    slot: Slot,
    continuation: usize,
    text: String,
    /// The row's label and value, split so the reader scans a column of
    /// names and a column of amounts instead of one joined sentence.
    label: String,
    value: String,
    /// The band ink of this row, so its swatch matches the bar above.
    swatch: Option<Ink>,
    bands: Vec<Band>,
}

impl MemoryCompositionRow {
    #[must_use]
    pub fn key(&self) -> impl Copy + Eq + Hash + use<> {
        (self.slot, self.continuation)
    }

    #[must_use]
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    fn text_row(slot: Slot, text: String) -> Self {
        Self {
            slot,
            text,
            ..Self::default()
        }
    }

    /// A label with its amount, drawn as a swatch plus a name plus a value.
    fn measure_row(slot: Slot, label: String, value: String, swatch: Option<Ink>) -> Self {
        Self {
            slot,
            label,
            value,
            swatch,
            ..Self::default()
        }
    }

    fn bar(slot: Slot, bands: impl IntoIterator<Item = Band>) -> Self {
        Self {
            slot,
            bands: bands.into_iter().filter(|band| band.bytes > 0).collect(),
            ..Self::default()
        }
    }
}

fn ink(kind: MemSegmentKind) -> Ink {
    match kind {
        MemSegmentKind::Active | MemSegmentKind::InUse => Ink::Active,
        MemSegmentKind::Inactive => Ink::Inactive,
        MemSegmentKind::Cache => Ink::Cache,
        MemSegmentKind::ZfsArc => Ink::ZfsArc,
        MemSegmentKind::Free | MemSegmentKind::Available => Ink::Free,
        MemSegmentKind::Other => Ink::Other,
    }
}

fn memory_text(value: u64, units: UnitPreferences) -> String {
    units.format_quantity(value, QuantityFamily::Memory, false)
}

fn segment_value(segment: &MemorySegmentView, total: u64, units: UnitPreferences) -> String {
    let percent = bytes_percent(segment.bytes, total).map_or_else(missing_value, percent_text);
    format!("{} · {}", memory_text(segment.bytes, units), percent)
}

fn swap_text(swap: &MemorySwapView, units: UnitPreferences) -> String {
    let percent =
        bytes_percent(swap.used_bytes, swap.total_bytes).map_or_else(missing_value, percent_text);
    let mut text = format!(
        "{}: {} · {}",
        t("mem.swap"),
        units.format_quantity_pair(
            swap.used_bytes,
            swap.total_bytes,
            QuantityFamily::Memory,
            false,
        ),
        percent
    );
    if let Some(zram) = swap.zram_bytes.filter(|bytes| *bytes > 0) {
        text.push_str(&format!(" · zram {}", memory_text(zram, units)));
    }
    if let Some(ram) = swap.zram_memory_used_bytes.filter(|bytes| *bytes > 0) {
        text.push_str(&format!(
            " · {} {}",
            t("mem.zram_ram_used"),
            memory_text(ram, units)
        ));
    }
    if let Some(ratio) = swap.zram_compression_ratio {
        text.push_str(&format!(" · {} {ratio:.1}:1", t("mem.compression_ratio")));
    }
    if swap.zswap_on {
        text.push_str(&format!(" · {}", t("mem.zswap")));
    }
    text
}

fn document(
    composition: &MemoryCompositionView,
    units: UnitPreferences,
) -> Vec<MemoryCompositionRow> {
    let used = composition
        .used_bytes
        .map_or_else(missing_value, |bytes| memory_text(bytes, units));
    let total = memory_text(composition.total_bytes, units);
    let mut rows = vec![
        MemoryCompositionRow::text_row(
            Slot::Heading,
            format!(
                "{} · {} {} · {} {}",
                t("mem.composition"),
                t("mem.in_use"),
                used,
                total,
                t("mem.total")
            ),
        ),
        MemoryCompositionRow::bar(
            Slot::Bar,
            composition.segments.iter().map(|segment| Band {
                ink: ink(segment.kind),
                bytes: segment.bytes,
            }),
        ),
    ];
    rows.extend(
        composition
            .segments
            .iter()
            .enumerate()
            .filter(|(_, segment)| segment.bytes > 0)
            .map(|(index, segment)| {
                MemoryCompositionRow::measure_row(
                    Slot::Segment(index),
                    segment.label.to_owned(),
                    segment_value(segment, composition.total_bytes, units),
                    Some(ink(segment.kind)),
                )
            }),
    );
    if let Some(swap) = composition.swap {
        rows.push(MemoryCompositionRow::text_row(
            Slot::Swap,
            swap_text(&swap, units),
        ));
        rows.push(MemoryCompositionRow::bar(
            Slot::SwapBar,
            [
                Band {
                    ink: Ink::SwapUsed,
                    bytes: swap.used_bytes,
                },
                Band {
                    ink: Ink::SwapFree,
                    bytes: swap.total_bytes.saturating_sub(swap.used_bytes),
                },
            ],
        ));
    }
    rows
}

fn source(model: &ViewModel) -> Option<&MemoryCompositionView> {
    model
        .perf_detail
        .as_ref()
        .and_then(|detail| detail.memory_composition.as_ref())
}

#[must_use]
pub fn has_memory_composition(model: &ViewModel) -> bool {
    source(model).is_some()
}

pub(crate) fn cell_memory_composition_rows(
    model: &ViewModel,
    columns: usize,
) -> Vec<MemoryCompositionRow> {
    let Some(composition) = source(model) else {
        return Vec::new();
    };
    document(composition, model.chart_units)
        .into_iter()
        .flat_map(|row| {
            if row.bands.is_empty() {
                wrap(&row.text, columns)
                    .enumerate()
                    .map(|(continuation, text)| MemoryCompositionRow {
                        continuation,
                        text,
                        ..row.clone()
                    })
                    .collect()
            } else {
                vec![row]
            }
        })
        .collect()
}

fn composition_line(row: Memo<MemoryCompositionRow>, height: Option<Points>) -> impl IntoElement {
    let is_bar = move || row.with(|item| !item.bands.is_empty());
    let shell = view()
        .test_id(row.with_untracked(|item| item.slot.node()))
        .flex_col()
        .w_full()
        .min_w_0()
        .flex_shrink_0();
    let shell = match height {
        Some(height) => shell.h(height),
        None => shell,
    };
    shell
        .child(when(is_bar, move || {
            view()
                .flex_row()
                .w_full()
                .h(height.unwrap_or(px(tokens::SPACE_10.0)))
                .rounded_full()
                .overflow_hidden()
                .bg(move || theme().muted)
                .child(each(
                    move || row.with(|item| item.bands.clone()),
                    |band: &Band| band.ink,
                    move |band: ReadSignal<Band>, _| {
                        view()
                            .h_full()
                            .min_w_0()
                            .flex_1()
                            .flex_grow(move || band.with(|item| item.bytes as f32))
                            .bg(move || band.with(|item| item.ink.color()))
                    },
                ))
        }))
        .child(when(
            move || !is_bar() && row.with_untracked(|item| item.swatch.is_some()),
            move || {
                // A measure row: the band's swatch, its name, and its amount
                // on one line, so the list reads as a legend of the bar.
                view()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .child(
                        view()
                            .flex_shrink_0()
                            .w(px(8.0))
                            .h(px(8.0))
                            .rounded(px(2.0))
                            .bg(move || {
                                row.with(|item| {
                                    item.swatch
                                        .map_or_else(|| theme().muted, |swatch| swatch.color())
                                })
                            }),
                    )
                    .child(
                        text(move || row.with(|item| item.label.clone()))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .number_of_lines(1)
                            .text_color(move || theme().foreground),
                    )
                    .child(
                        text(move || row.with(|item| item.value.clone()))
                            .flex_shrink_0()
                            .number_of_lines(1)
                            .tabular_nums()
                            .text_color(move || theme().muted_foreground),
                    )
            },
        ))
        .child(when(
            move || !is_bar() && row.with_untracked(|item| item.swatch.is_none()),
            move || {
                text(move || row.with(|item| item.text.clone()))
                    .min_w_0()
                    .text_color(move || theme().foreground)
            },
        ))
}

pub fn memory_composition(model: Signal<ViewModel>) -> impl IntoElement {
    let rows = computed(move || {
        model.with(|vm| {
            source(vm)
                .map(|composition| document(composition, vm.chart_units))
                .unwrap_or_default()
        })
    });
    when(
        move || !rows.with(Vec::is_empty),
        move || {
            surface_card()
                .test_id("nsh-memory-composition")
                .flex_shrink_0()
                .w_full()
                .p_3()
                .gap(px(6.0))
                .child(each(
                    move || rows.get(),
                    MemoryCompositionRow::key,
                    |row: ReadSignal<MemoryCompositionRow>, _| {
                        composition_line(computed(move || row.get()), None)
                    },
                ))
        },
    )
}
