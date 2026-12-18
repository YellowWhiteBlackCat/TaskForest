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

fn segment_text(segment: &MemorySegmentView, total: u64, units: UnitPreferences) -> String {
    let percent = bytes_percent(segment.bytes, total).map_or_else(missing_value, percent_text);
    format!(
        "{}: {} · {}",
        segment.label,
        memory_text(segment.bytes, units),
        percent
    )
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
                MemoryCompositionRow::text_row(
                    Slot::Segment(index),
                    segment_text(segment, composition.total_bytes, units),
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
                .h(height.unwrap_or(px(tokens::SPACE_8.0)))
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
            move || !is_bar(),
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
            view()
                .test_id("nsh-memory-composition")
                .flex_col()
                .flex_shrink_0()
                .min_w_0()
                .w_full()
                .gap_2()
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
