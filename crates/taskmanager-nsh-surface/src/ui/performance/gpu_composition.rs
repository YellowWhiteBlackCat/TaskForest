//! One shared GPU VRAM composition card. The owner projection decides which
//! measured pairs exist; desktop and terminal only choose pixels or cells.

use std::hash::Hash;

use nsh_base::theme;
use nsh_core::prelude::*;
use taskforest_core::core::percent::percent_text;
use taskforest_core::core::units::{QuantityFamily, UnitPreferences, bytes_percent};
use taskmanager_application::i18n::t;
use taskmanager_shell::presentation::missing_value;
use taskmanager_theme::tokens;

use crate::bridge::ViewModel;
use crate::bridge::perf::{GpuVramComposition, GpuVramOther};
use crate::snapshot::cells::wrap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
enum Slot {
    #[default]
    Heading,
    Summary,
    Bar,
    Dedicated,
    Shared,
    Other,
}

impl Slot {
    fn node(self) -> &'static str {
        match self {
            Self::Heading => "nsh-gpu-vram-composition-heading",
            Self::Summary => "nsh-gpu-vram-composition-summary",
            Self::Bar => "nsh-gpu-vram-composition-bar",
            Self::Dedicated => "nsh-gpu-vram-composition-dedicated",
            Self::Shared => "nsh-gpu-vram-composition-shared",
            Self::Other => "nsh-gpu-vram-composition-other",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Ink {
    DedicatedUsed,
    DedicatedFree,
    SharedUsed,
    SharedFree,
    OtherUsed,
    OtherFree,
}

impl Ink {
    fn color(self) -> AdaptiveColor {
        let theme = theme();
        match self {
            Self::DedicatedUsed => theme.chart_2,
            Self::DedicatedFree => theme.chart_2.opacity(0.28),
            Self::SharedUsed => theme.chart_3,
            Self::SharedFree => theme.chart_3.opacity(0.28),
            Self::OtherUsed => theme.chart_4,
            Self::OtherFree => theme.chart_4.opacity(0.28),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Band {
    ink: Ink,
    bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GpuVramRow {
    slot: Slot,
    continuation: usize,
    text: String,
    ink: Option<Ink>,
    bands: Vec<Band>,
}

impl GpuVramRow {
    #[must_use]
    pub fn key(&self) -> impl Copy + Eq + Hash + use<> {
        (self.slot, self.continuation)
    }

    #[must_use]
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    fn text_row(slot: Slot, text: String, ink: Option<Ink>) -> Self {
        Self {
            slot,
            text,
            ink,
            ..Self::default()
        }
    }

    fn bar(bands: impl IntoIterator<Item = Band>) -> Self {
        Self {
            slot: Slot::Bar,
            bands: bands.into_iter().filter(|band| band.bytes > 0).collect(),
            ..Self::default()
        }
    }
}

/// A deterministic cell fallback for the graphical composition bar. The
/// interactive hosts paint the same `bands` with proportional flex growth;
/// snapshot/text mode must still expose a real bar rather than an empty row.
/// Largest-remainder allocation keeps every byte-bearing segment represented
/// whenever the requested width can afford it and always fits the cell budget.
fn bar_cells(bands: &[Band], columns: usize) -> String {
    if bands.is_empty() || columns == 0 {
        return String::new();
    }
    let total = bands
        .iter()
        .map(|band| u128::from(band.bytes))
        .sum::<u128>();
    if total == 0 {
        return String::new();
    }
    let mut widths = Vec::with_capacity(bands.len());
    let mut remainders = Vec::with_capacity(bands.len());
    let mut allocated = 0_usize;
    for (index, band) in bands.iter().enumerate() {
        let scaled = u128::from(band.bytes) * columns as u128;
        let width = (scaled / total) as usize;
        widths.push(width);
        remainders.push((scaled % total, index));
        allocated = allocated.saturating_add(width);
    }
    remainders.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
    let mut remaining = columns.saturating_sub(allocated);
    for (_, index) in remainders {
        if remaining == 0 {
            break;
        }
        widths[index] = widths[index].saturating_add(1);
        remaining -= 1;
    }
    let mut text = String::with_capacity(columns);
    for (band, width) in bands.iter().zip(widths) {
        let glyph = match band.ink {
            Ink::DedicatedUsed | Ink::SharedUsed | Ink::OtherUsed => '█',
            Ink::DedicatedFree | Ink::SharedFree | Ink::OtherFree => '░',
        };
        text.extend(std::iter::repeat_n(glyph, width));
    }
    text
}

fn display_totals(composition: &GpuVramComposition) -> (u64, u64, u64) {
    let other = composition.other.unwrap_or(GpuVramOther {
        used: 0,
        total: 0,
        free: 0,
    });
    (
        composition.total_used.saturating_add(other.used),
        composition.total_capacity.saturating_add(other.total),
        composition.total_free.saturating_add(other.free),
    )
}

fn pair_text(label: &str, used: u64, total: u64, free: u64, units: UnitPreferences) -> String {
    let pair = units.format_quantity_pair(used, total, QuantityFamily::Memory, false);
    let free = units.format_quantity(free, QuantityFamily::Memory, false);
    let percent = bytes_percent(used, total).map_or_else(String::new, percent_text);
    if percent.is_empty() {
        format!("{label}: {pair} · {} {free}", t("mem.free"))
    } else {
        format!("{label}: {pair} · {} {free} · {percent}", t("mem.free"))
    }
}

fn document(model: &ViewModel) -> Vec<GpuVramRow> {
    let Some(composition) = model
        .perf_detail
        .as_ref()
        .and_then(|detail| detail.gpu_vram.as_ref())
    else {
        return Vec::new();
    };
    readout(composition, model.chart_units)
}

fn readout(composition: &GpuVramComposition, units: UnitPreferences) -> Vec<GpuVramRow> {
    let (total_used, total_capacity, total_free) = display_totals(composition);
    let mut rows = vec![
        GpuVramRow::text_row(
            Slot::Heading,
            format!(
                "{} · {} {}",
                t("gpu.vram_composition"),
                t("mem.total"),
                units.format_quantity(total_capacity, QuantityFamily::Memory, false)
            ),
            None,
        ),
        GpuVramRow::text_row(
            Slot::Summary,
            pair_text(t("gpu.vram"), total_used, total_capacity, total_free, units),
            None,
        ),
    ];
    let other = composition.other;
    rows.push(GpuVramRow::bar(
        [
            Band {
                ink: Ink::DedicatedUsed,
                bytes: composition.dedicated_used,
            },
            Band {
                ink: Ink::DedicatedFree,
                bytes: composition.dedicated_free,
            },
            Band {
                ink: Ink::SharedUsed,
                bytes: composition.shared_used,
            },
            Band {
                ink: Ink::SharedFree,
                bytes: composition.shared_free,
            },
        ]
        .into_iter()
        .chain(other.into_iter().flat_map(|other| {
            [
                Band {
                    ink: Ink::OtherUsed,
                    bytes: other.used,
                },
                Band {
                    ink: Ink::OtherFree,
                    bytes: other.free,
                },
            ]
        })),
    ));
    rows.push(GpuVramRow::text_row(
        Slot::Dedicated,
        pair_text(
            t("gpu.dedicated_vram"),
            composition.dedicated_used,
            composition.dedicated_total,
            composition.dedicated_free,
            units,
        ),
        Some(Ink::DedicatedUsed),
    ));
    rows.push(GpuVramRow::text_row(
        Slot::Shared,
        pair_text(
            t("gpu.shared_vram"),
            composition.shared_used,
            composition.shared_total,
            composition.shared_free,
            units,
        ),
        Some(Ink::SharedUsed),
    ));
    rows.push(GpuVramRow::text_row(
        Slot::Other,
        other.map_or_else(
            || format!("{}: {}", t("mem.other_reserved"), missing_value()),
            |other| {
                pair_text(
                    t("mem.other_reserved"),
                    other.used,
                    other.total,
                    other.free,
                    units,
                )
            },
        ),
        Some(Ink::OtherUsed),
    ));
    rows
}

pub(crate) fn cell_gpu_vram_rows(model: &ViewModel, columns: usize) -> Vec<GpuVramRow> {
    document(model)
        .into_iter()
        .flat_map(|row| {
            if row.bands.is_empty() {
                wrap(&row.text, columns)
                    .enumerate()
                    .map(|(continuation, text)| GpuVramRow {
                        continuation,
                        text,
                        ..row.clone()
                    })
                    .collect()
            } else {
                let mut row = row;
                row.text = bar_cells(&row.bands, columns);
                vec![row]
            }
        })
        .collect()
}

fn composition_line(row: Memo<GpuVramRow>, height: Option<Points>) -> impl IntoElement {
    let bar = move || row.with(|item| !item.bands.is_empty());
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
        .child(when(bar, move || {
            view()
                .test_id("nsh-gpu-vram-composition-bar-track")
                .flex_row()
                .w_full()
                .h(height.unwrap_or(px(tokens::SPACE_8.0)))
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
            move || !bar(),
            move || {
                let caption = text(move || row.with(|item| item.text.clone()))
                    .min_w_0()
                    .text_color(move || theme().foreground);
                let caption = if height.is_some() {
                    caption.number_of_lines(1)
                } else {
                    caption
                };
                view()
                    .flex_row()
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    .child(when(
                        move || height.is_none() && row.with(|item| item.ink.is_some()),
                        move || {
                            view()
                                .w(px(tokens::SPACE_8.0))
                                .h(px(tokens::SPACE_8.0))
                                .flex_shrink_0()
                                .bg(move || {
                                    row.with(|item| {
                                        item.ink.map_or_else(|| theme().muted, Ink::color)
                                    })
                                })
                        },
                    ))
                    .child(caption)
            },
        ))
}

#[must_use]
pub fn has_gpu_vram_composition(model: &ViewModel) -> bool {
    model
        .perf_detail
        .as_ref()
        .is_some_and(|detail| detail.gpu_vram.is_some())
}

pub fn gpu_vram_composition(model: Signal<ViewModel>) -> impl IntoElement {
    let rows = computed(move || model.with(document));
    when(
        move || !rows.with(Vec::is_empty),
        move || {
            view()
                .test_id("nsh-gpu-vram-composition")
                .flex_col()
                .flex_shrink_0()
                .min_w_0()
                .w_full()
                .gap_2()
                .child(each(
                    move || rows.get(),
                    GpuVramRow::key,
                    |row: ReadSignal<GpuVramRow>, _| {
                        composition_line(computed(move || row.get()), None)
                    },
                ))
        },
    )
}

pub fn terminal_gpu_vram_row(row: Memo<GpuVramRow>, height: Points) -> impl IntoElement {
    composition_line(row, Some(height))
}

#[cfg(test)]
#[path = "../../../tests/headless/gpu_composition_tests.rs"]
mod tests;
