//! A single keyed device list, displayed as either a rail or a compact
//! horizontal strip. Both forms keep the visibility and reorder controls.

use nsh_base::theme;
use nsh_core::element::ImageSrc;
use nsh_core::geometry::px;
use nsh_core::keymap::{Key, Keystroke, Modifiers};
use nsh_core::prelude::*;
use nsh_core::{
    AccessibilityActionDef, AccessibilityRole, AccessibilityValue, EllipsizeMode, KeyCapture,
    KeyEvent,
};
use taskmanager_application::i18n::t;
use taskmanager_icons::asset_bytes;
use taskmanager_nsh_surface::bridge::{
    ProcRow, SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH, SharedSession, SidebarDeviceView,
    SidebarReadingLine, ViewModel, borrow_session,
};
use taskmanager_nsh_surface::ui::ChromeMetrics;
use taskmanager_nsh_surface::ui::primitives::{
    chrome_metrics_context, font_weight, icon_glyph, read_metrics, scaled_extent, surface_card,
};
use taskmanager_theme::tokens::FONT_WEIGHT_HEADER;
use taskmanager_ui_contract::presentation::{
    budget::PerformancePageBudget, vocabulary::PERFORMANCE_SLOT_GAP,
};
use taskmanager_ui_contract::{COLUMN_WIDTH_KEYBOARD_STEP, IconId};

use super::publish;

mod spark;

use spark::mini_spark_paint;

/// The hardware family a device key belongs to.
///
/// The owner key format is `family` for the aggregate channels and
/// `family:<identity>` for the concrete devices, so the prefix IS the family.
/// Every device of one family shares ONE glyph: the icons are family
/// markers, not per-device marks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DeviceFamily {
    Cpu,
    Memory,
    Disk,
    Network,
    Gpu,
    /// Battery and fan: the dynamic health channels, which the GPUI
    /// reference paints with the Health glyph.
    Health,
    /// A device the product does not know yet.
    Unknown,
}

impl DeviceFamily {
    /// The family of one owner device key.
    pub(super) fn of(key: &str) -> Self {
        match key.split_once(':').map(|(prefix, _)| prefix).unwrap_or(key) {
            "cpu" => Self::Cpu,
            "memory" => Self::Memory,
            "disk" => Self::Disk,
            "network" => Self::Network,
            "gpu" => Self::Gpu,
            "battery" | "fan" => Self::Health,
            _ => Self::Unknown,
        }
    }

    /// The shared semantic glyph this family wears.
    ///
    /// ADR-063 gives icon semantics ONE owner: `IconId` (in
    /// `taskmanager-ui-contract`) names the meaning and `taskmanager-icons`
    /// resolves it to the embedded asset. A frontend binds a family to that
    /// owner; it never names an asset path of its own, so a family can never
    /// grow a second, private glyph.
    pub(super) const fn icon(self) -> IconId {
        match self {
            Self::Cpu => IconId::Cpu,
            Self::Memory => IconId::Memory,
            Self::Disk => IconId::Disk,
            Self::Network => IconId::Network,
            Self::Gpu => IconId::Gpu,
            Self::Health => IconId::Health,
            Self::Unknown => IconId::Process,
        }
    }
}

fn device_icon(family: DeviceFamily, metrics: Option<Memo<ChromeMetrics>>) -> AnyElement {
    // The family glyph is a scan anchor, not a control: it rides the compact
    // inline rung instead of the full standalone icon extent, so the title
    // keeps the width it needs on a narrow rail.
    //
    // The asset comes from the shared owner registry (`taskmanager-icons`
    // resolves the semantic id to the embedded SVG), so this frontend binds
    // a family to the owner's id and never names an asset path of its own.
    let size = move || scaled_extent(metrics, rail::ICON);
    match asset_bytes(family.icon()).and_then(|bytes| std::str::from_utf8(bytes).ok()) {
        Some(markup) => image(ImageSrc::svg_markup(markup))
            .w(size)
            .h(size)
            .flex_shrink_0()
            .tint_color(move || theme().foreground)
            .into_element(),
        None => view().w(size).h(size).flex_shrink_0().into_element(),
    }
}

/// The device rail's own geometry budget.
///
/// The rail must show EVERY device it owns without the reader having to
/// scroll for the last one. The budget is therefore a per-row pitch, not a
/// page budget: the rail's height is a frame fact, so the only lever the
/// renderer owns is how much vertical space one device row spends.
///
/// The numbers are bounded by the GPUI reference: measured from its capture,
/// one device row is ~62 points of content plus a small gap (an 82-point
/// pitch), so seven devices fit its ~630-point list. NSH's type ladder is one
/// step larger than GPUI's (14/12/12 instead of 13/11/11), so the row's line
/// heights are pinned explicitly and its padding is spent down: the row stays
/// at or under the reference's footprint instead of growing with the ladder.
///
/// Every number here is a BASELINE, authored at the Small UI size; the
/// renderer scales it with the active [`ChromeMetrics`], so a reader who
/// asks for a larger UI gets a proportionally taller row instead of a
/// clipped one.
pub(super) mod rail {
    /// The mini-waveform thumbnail's width, in points at the Small baseline.
    ///
    /// The GPUI reference paints a 58x34 thumbnail in its 240-point rail;
    /// NSH's rail is 260 points wide, so the same proportion (about a fifth
    /// of the rail) leaves the text column wide enough for the readings.
    pub(super) const THUMB_WIDTH: f32 = 46.0;
    /// The thumbnail's height. It stays proportional to its width (about
    /// 0.6), so the waveform reads as a thumbnail instead of a bar.
    pub(super) const THUMB_HEIGHT: f32 = 28.0;
    /// The family glyph's edge. It is a scan anchor beside the title, so it
    /// rides the inline rung rather than the standalone icon extent.
    pub(super) const ICON: f32 = 14.0;
    /// The gap between the thumbnail, the family glyph and the text column.
    pub(super) const GAP: f32 = 6.0;
    /// The gap between two device rows in the rail.
    pub(super) const ROW_GAP: f32 = 4.0;
    /// The row's own vertical padding, above and below its text column.
    pub(super) const ROW_PADDING_Y: f32 = 3.0;
    /// The row's horizontal padding, before the thumbnail.
    pub(super) const ROW_PADDING_X: f32 = 6.0;
    /// The line box of the device title.
    pub(super) const TITLE_LINE_HEIGHT: f32 = 16.0;
    /// The line box of the two caption lines.
    pub(super) const CAPTION_LINE_HEIGHT: f32 = 14.0;
    /// The gap between the title and the first caption line, and between the
    /// two caption lines.
    pub(super) const TEXT_GAP: f32 = 1.0;

    /// The height one device row spends, in points, at the Small baseline.
    ///
    /// Three text lines (title + two captions), the gaps between them and
    /// the row's own padding. The row claims this height as its floor, so
    /// the three lines always have their box; the headless geometry test
    /// compares the MEASURED height against it, so a row that grows past
    /// its budget fails the gate instead of silently pushing the last
    /// device out of sight.
    #[must_use]
    pub(super) const fn row_height() -> f32 {
        TITLE_LINE_HEIGHT + CAPTION_LINE_HEIGHT * 2.0 + TEXT_GAP * 2.0 + ROW_PADDING_Y * 2.0
    }
}

fn device_sparkline(
    family: DeviceFamily,
    item: ReadSignal<SidebarDeviceView>,
    metrics: Option<Memo<ChromeMetrics>>,
) -> impl IntoElement {
    let is_percent = matches!(
        family,
        DeviceFamily::Cpu | DeviceFamily::Memory | DeviceFamily::Health
    );
    let color = match family {
        DeviceFamily::Memory => theme().chart_2,
        DeviceFamily::Gpu => theme().chart_3,
        DeviceFamily::Network => theme().chart_4,
        DeviceFamily::Disk => theme().chart_5,
        _ => theme().chart_1,
    };
    let box_size = signal((rail::THUMB_WIDTH, rail::THUMB_HEIGHT));
    view()
        .w(move || scaled_extent(metrics, rail::THUMB_WIDTH))
        .h(move || scaled_extent(metrics, rail::THUMB_HEIGHT))
        .flex_shrink_0()
        .rounded(px(4.0))
        .bg(move || theme().background.opacity(0.65))
        .overflow_hidden()
        .child(
            canvas(move || {
                let (w, h) = box_size.get();
                item.with(|row| mini_spark_paint(&row.samples, w, h, is_percent))
            })
            .w_full()
            .h_full()
            .text_color(move || color)
            .on_layout(move |bounds: &Bounds<Points>| {
                box_size.set((bounds.size.width.0, bounds.size.height.0));
            }),
        )
}

pub(super) fn device_sidebar(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
    budget: Memo<PerformancePageBudget>,
) -> impl IntoElement {
    let start = session.clone();
    let drag = session.clone();
    let release = session.clone();
    let cancel = session.clone();
    let key_session = session.clone();
    let accessibility_session = session.clone();
    view()
        .test_id("nsh-device-sidebar")
        .flex_row()
        .flex_shrink_0()
        .w(move || px(budget.get().sidebar_width))
        .min_h_0()
        .child(
            surface_card()
                .flex_1()
                .min_h_0()
                .p_2()
                .gap_2()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .px_1()
                        .child(
                            text(t("sidebar.devices"))
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_weight(font_weight(FONT_WEIGHT_HEADER))
                                .text_color(move || theme().foreground),
                        )
                        .child(edit_button(session.clone(), model, rows, search)),
                )
                .child(
                    scroll()
                        .flex_1()
                        .min_h_0()
                        .child(device_list(session, model, rows, search, false)),
                ),
        )
        .child(
            view()
                .test_id("nsh-device-resize")
                .w(px(PERFORMANCE_SLOT_GAP))
                .flex_shrink_0()
                .items_center()
                .focusable(true)
                .role(AccessibilityRole::Adjustable)
                .optional_label(Some(SharedString::from(t("sidebar.resize"))))
                .accessibility_value(move || {
                    let now = model
                        .with(|vm| vm.sidebar_width.clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH));
                    Some(AccessibilityValue {
                        min: Some(SIDEBAR_MIN_WIDTH),
                        max: Some(SIDEBAR_MAX_WIDTH),
                        now: Some(now),
                        text: Some(format!("{now:.0} px").into()),
                        ..Default::default()
                    })
                })
                .accessibility_actions(vec![
                    AccessibilityActionDef {
                        name: "increment".into(),
                        label: None,
                    },
                    AccessibilityActionDef {
                        name: "decrement".into(),
                        label: None,
                    },
                ])
                .on_accessibility_action(move |name: &str| {
                    let delta = match name {
                        "increment" => COLUMN_WIDTH_KEYBOARD_STEP,
                        "decrement" => -COLUMN_WIDTH_KEYBOARD_STEP,
                        _ => return,
                    };
                    resize_sidebar_by(&accessibility_session, model, rows, search, delta);
                })
                .capture_keys(move || {
                    KeyCapture::keys([
                        Keystroke {
                            modifiers: Modifiers::default(),
                            key: Key::Left,
                        },
                        Keystroke {
                            modifiers: Modifiers::default(),
                            key: Key::Right,
                        },
                    ])
                })
                .on_key_down(move |event: &KeyEvent| {
                    if event.modifiers != Modifiers::default() {
                        return;
                    }
                    let delta = match event.key.as_ref() {
                        "ArrowLeft" => -COLUMN_WIDTH_KEYBOARD_STEP,
                        "ArrowRight" => COLUMN_WIDTH_KEYBOARD_STEP,
                        _ => return,
                    };
                    resize_sidebar_by(&key_session, model, rows, search, delta);
                })
                .cursor(Cursor::ColResize)
                .claim_touches(TouchClaim::on_start())
                .keep_touches(true)
                .on_responder_grant(move |event: &ResponderEvent| {
                    borrow_session(&start).begin_sidebar_drag_at(
                        event.page.x.0,
                        budget.get_untracked().sidebar_width,
                    );
                })
                .on_responder_move(move |event: &ResponderEvent| {
                    borrow_session(&drag).drag_sidebar_to(event.page.x.0);
                    publish(&drag, model, rows, search);
                })
                .on_responder_release(move |_: &ResponderEvent| {
                    borrow_session(&release).end_sidebar_drag();
                    publish(&release, model, rows, search);
                })
                .on_responder_terminate(move |_: &ResponderEvent| {
                    borrow_session(&cancel).cancel_sidebar_drag();
                    publish(&cancel, model, rows, search);
                })
                .child(view().w(px(1.0)).h_full().bg(move || theme().muted)),
        )
}

fn resize_sidebar_by(
    session: &SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
    delta: f32,
) {
    borrow_session(session).resize_sidebar_by(delta);
    publish(session, model, rows, search);
}

pub(super) fn device_strip(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    view()
        .test_id("nsh-device-strip")
        .flex_row()
        .items_center()
        .gap_2()
        .min_w_0()
        .flex_shrink_0()
        .child(scroll().horizontal().flex_1().min_w_0().child(device_list(
            session.clone(),
            model,
            rows,
            search,
            true,
        )))
        .child(edit_button(session, model, rows, search))
}

fn edit_button(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
) -> impl IntoElement {
    let editing = move || model.with(|vm| vm.sidebar_edit);
    let label = move || {
        t(if editing() {
            "common.close"
        } else {
            "sidebar.edit_devices"
        })
    };
    let metrics = chrome_metrics_context();
    nsh_base::button()
        .test_id("nsh-sidebar-edit")
        .accessibility_label(move || Some(SharedString::from(label())))
        .selected(editing)
        .tooltip(
            text(label)
                .p(px(6.0))
                .rounded(move || theme().radius)
                .bg(move || theme().card)
                .text_color(move || theme().card_foreground),
        )
        .w(move || scaled_extent(metrics, 26.0))
        .h(move || scaled_extent(metrics, 26.0))
        .flex_row()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(move || {
            if editing() {
                theme().primary.opacity(0.16)
            } else {
                AdaptiveColor::TRANSPARENT
            }
        })
        .hover(|s| s.bg(move || theme().muted.opacity(0.8)))
        .focus_visible(|s| s.border_1().border_color(move || theme().ring))
        .on_press(move || {
            borrow_session(&session).toggle_sidebar_edit();
            publish(&session, model, rows, search);
        })
        .child(icon_glyph(
            IconId::Settings,
            move || scaled_extent(metrics, 14.0),
            move || {
                if editing() {
                    theme().primary
                } else {
                    theme().muted_foreground
                }
            },
        ))
}

/// The text one caption line of a device row shows.
///
/// The owner's mark says which line carries the READING; that line shows the
/// owner's bounded reading, and the other line shows the caption that names
/// the device.
fn caption_text(row: &SidebarDeviceView, reading: bool) -> String {
    let marked = row.reading_line == SidebarReadingLine::First;
    if reading == marked {
        row.reading.clone()
    } else if marked {
        row.cap2.clone()
    } else {
        row.cap1.clone()
    }
}

/// The two caption lines under a device title, in the reference order (the
/// owner's first caption, then its second).
///
/// The line that carries the READING shows the owner's bounded reading and is
/// painted so a narrow rail can never turn the number into an ellipsis. The
/// other caption names the device and is the one that gives way.
fn caption_lines(
    item: ReadSignal<SidebarDeviceView>,
    metrics: Option<Memo<ChromeMetrics>>,
) -> (AnyElement, AnyElement) {
    let line = move |reading: bool, muted: bool| {
        let line = text(move || item.with(|row| caption_text(row, reading)))
            .tabular_nums()
            .number_of_lines(1)
            .text_size(move || read_metrics(metrics).micro_font)
            .line_height(move || scaled_extent(metrics, rail::CAPTION_LINE_HEIGHT))
            .text_color(move || {
                if muted {
                    theme().muted_foreground
                } else {
                    theme().foreground
                }
            });
        if reading {
            // The reading leads with its measurement, so cutting its tail at
            // an extreme rail width can never hide the number. An ellipsis
            // would replace the last digits with a mark the reader cannot
            // read; a plain clip keeps every glyph it has room for.
            line.text_overflow(EllipsizeMode::Clip).into_element()
        } else {
            // The descriptive line may be ellipsized: it names the device, and
            // a partial name still identifies it.
            line.truncate().into_element()
        }
    };
    // The owner marks the reading's line; the marker is a fact of the device
    // key, so it is read once, when the row is built, and never changes under
    // the row.
    if item.with_untracked(|row| row.reading_line == SidebarReadingLine::First) {
        (line(true, false), line(false, true))
    } else {
        (line(false, true), line(true, false))
    }
}

fn device_list(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
    strip: bool,
) -> impl IntoElement {
    let metrics = chrome_metrics_context();
    let list = if strip {
        view().flex_row()
    } else {
        view().flex_col().w_full()
    };
    list.gap(move || scaled_extent(metrics, rail::ROW_GAP))
        .child(each(
            move || model.with(|vm| vm.sidebar_devices.clone()),
            |row: &SidebarDeviceView| row.key.clone(),
            move |item: ReadSignal<SidebarDeviceView>, _: ReadSignal<usize>| {
                let pick = session.clone();
                let edit = session.clone();
                let selected = move || {
                    model.with(|vm| {
                        item.with(|row| vm.selected_device.as_deref().unwrap_or("cpu") == row.key)
                    })
                };
                let family = DeviceFamily::of(&item.get_untracked().key);
                let heading = view()
                    .flex_row()
                    .items_center()
                    .gap(move || scaled_extent(metrics, rail::GAP))
                    .child(device_icon(family, metrics))
                    .child(
                        text(move || item.with(|row| row.title.clone()))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(font_weight(FONT_WEIGHT_HEADER))
                            .line_height(move || scaled_extent(metrics, rail::TITLE_LINE_HEIGHT))
                            .text_size(move || read_metrics(metrics).header_font)
                            .text_color(move || theme().foreground),
                    );
                let content = if strip {
                    view()
                        .flex_col()
                        .min_w_0()
                        .max_w(move || scaled_extent(metrics, 220.0))
                        .px_2()
                        .py(px(6.0))
                        .gap(px(2.0))
                        .rounded_lg()
                        .border_1()
                        .border_color(move || {
                            if selected() {
                                theme().primary
                            } else {
                                theme().border
                            }
                        })
                        .bg(move || {
                            if selected() {
                                theme().secondary
                            } else {
                                theme().background
                            }
                        })
                        .child(heading)
                } else {
                    let (first_line, second_line) = caption_lines(item, metrics);
                    let details = view()
                        .flex_1()
                        .min_w_0()
                        .flex_col()
                        .gap(move || scaled_extent(metrics, rail::TEXT_GAP))
                        .child(heading)
                        .child(first_line)
                        .child(second_line);
                    view()
                        .flex_row()
                        .items_center()
                        .w_full()
                        .min_w_0()
                        .min_h(move || scaled_extent(metrics, rail::row_height()))
                        .px(move || scaled_extent(metrics, rail::ROW_PADDING_X))
                        .py(move || scaled_extent(metrics, rail::ROW_PADDING_Y))
                        .gap(move || scaled_extent(metrics, rail::GAP))
                        .rounded_lg()
                        .bg(move || {
                            if selected() {
                                theme().primary.opacity(0.12)
                            } else {
                                AdaptiveColor::TRANSPARENT
                            }
                        })
                        .hover(|s| {
                            s.style_when(
                                move || !selected(),
                                |s| s.bg(move || theme().muted.opacity(0.6)),
                            )
                        })
                        .child(device_sparkline(family, item, metrics))
                        .child(details)
                };
                view()
                    .flex_col()
                    .min_w_0()
                    .flex_shrink_0()
                    .child(
                        nsh_base::button()
                            .test_id(&format!(
                                "nsh-device-{}",
                                item.with_untracked(|row| row.key.clone())
                            ))
                            .selected(selected)
                            .on_press(move || {
                                item.with_untracked(|row| {
                                    borrow_session(&pick).select_device(&row.key)
                                });
                                publish(&pick, model, rows, search);
                            })
                            .child(content),
                    )
                    .child(when(
                        move || model.with(|vm| vm.sidebar_edit),
                        move || edit_controls(edit.clone(), model, rows, search, item),
                    ))
            },
        ))
}

fn edit_controls(
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
    item: ReadSignal<SidebarDeviceView>,
) -> impl IntoElement {
    let toggle = session.clone();
    let reorder = move |up: bool| {
        let press = session.clone();
        nsh_base::button()
            .on_press(move || {
                item.with_untracked(|row| borrow_session(&press).move_device(&row.key, up));
                publish(&press, model, rows, search);
            })
            .child(text(if up { "↑" } else { "↓" }).text_color(move || theme().foreground))
    };
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            nsh_base::button()
                .test_id(&format!(
                    "nsh-visibility-{}",
                    item.with_untracked(|row| row.key.clone())
                ))
                .on_press(move || {
                    item.with_untracked(|row| {
                        borrow_session(&toggle).toggle_device_override(&row.key)
                    });
                    publish(&toggle, model, rows, search);
                })
                .child(
                    text(move || {
                        t(if item.with(|row| row.visible) {
                            "sidebar.hide_device"
                        } else {
                            "sidebar.show_device"
                        })
                    })
                    .text_color(move || theme().foreground),
                ),
        )
        .child(reorder(true))
        .child(reorder(false))
}

#[cfg(test)]
#[path = "../../tests/headless/sidebar_tests.rs"]
mod tests;
