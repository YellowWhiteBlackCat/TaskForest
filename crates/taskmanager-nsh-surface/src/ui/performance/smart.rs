//! The shared NSH SMART entry and read-only inspector; layout alone
//! varies between point hosts and allocated terminal cell rows.

use std::rc::Rc;

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use unicode_width::UnicodeWidthStr;

use crate::bridge::{SmartAction, SmartDetails, SmartEvidence, SmartFact, SmartLease, SmartTone};
use crate::snapshot::cells::wrap;

type Dispatch = Rc<dyn Fn(SmartAction)>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SmartRow {
    Action(SmartAction),
    Heading,
    Fact(SmartFact),
    Notice {
        id: &'static str,
        copy: String,
        tone: SmartTone,
    },
    Cell {
        key: String,
        copy: String,
        tone: SmartTone,
    },
}

impl Default for SmartRow {
    fn default() -> Self {
        Self::Notice {
            id: "smart-placeholder",
            copy: String::new(),
            tone: SmartTone::Quiet,
        }
    }
}

impl SmartRow {
    #[must_use]
    pub fn key(&self) -> (String, Option<SmartLease>) {
        let lease = match self {
            Self::Action(SmartAction::Open(lease)) => Some(lease.clone()),
            _ => None,
        };
        (self.id(), lease)
    }

    fn id(&self) -> String {
        match self {
            Self::Action(SmartAction::Open(_)) => "smart-open".to_owned(),
            Self::Action(SmartAction::Close) => "smart-close".to_owned(),
            Self::Heading => "smart-heading".to_owned(),
            Self::Fact(fact) => format!("smart-fact-{:?}", fact.kind),
            Self::Notice { id, .. } => (*id).to_owned(),
            Self::Cell { key, .. } => key.clone(),
        }
    }

    pub(crate) fn copy(&self) -> String {
        match self {
            Self::Action(SmartAction::Open(_)) | Self::Heading => {
                t("dialog.smart_health").to_owned()
            }
            Self::Action(SmartAction::Close) => t("common.close").to_owned(),
            Self::Fact(fact) => format!("{}: {}", fact.label, fact.value),
            Self::Notice { copy, .. } | Self::Cell { copy, .. } => copy.clone(),
        }
    }

    fn tone(&self) -> SmartTone {
        match self {
            Self::Fact(fact) => fact.tone,
            Self::Notice { tone, .. } | Self::Cell { tone, .. } => *tone,
            Self::Action(_) | Self::Heading => SmartTone::Normal,
        }
    }

    fn document(details: &SmartDetails) -> Vec<Self> {
        let mut out = vec![Self::Heading];
        match &details.evidence {
            SmartEvidence::Readout { facts, alert } => {
                out.extend(facts.iter().cloned().map(Self::Fact));
                if let Some(alert) = alert {
                    out.push(Self::Notice {
                        id: "smart-warning",
                        copy: (*alert).to_owned(),
                        tone: SmartTone::Danger,
                    });
                }
            }
            SmartEvidence::TargetUnavailable => {
                out.extend([
                    Self::Notice {
                        id: "smart-disk-label",
                        copy: details.disk.clone(),
                        tone: SmartTone::Normal,
                    },
                    Self::Notice {
                        id: "smart-target-unavailable",
                        copy: t("disk.smart_target_unavailable").to_owned(),
                        tone: SmartTone::Warning,
                    },
                ]);
            }
        }
        out
    }

    pub(crate) fn document_cells(details: &SmartDetails, columns: usize) -> Vec<Self> {
        Self::document(details)
            .into_iter()
            .flat_map(|row| {
                let key = row.id();
                let tone = row.tone();
                wrap(&row.copy(), columns)
                    .enumerate()
                    .map(|(ix, copy)| Self::Cell {
                        key: format!("{key}-{ix}"),
                        copy,
                        tone,
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    pub(crate) fn entry_cell(lease: &SmartLease, columns: usize) -> Option<Self> {
        let row = Self::Action(SmartAction::Open(lease.clone()));
        (row.copy().width() <= columns).then_some(row)
    }
}

#[derive(Clone, Copy)]
enum Space {
    Points,
    Cells(Points),
}

fn ink(tone: SmartTone) -> AdaptiveColor {
    match tone {
        SmartTone::Normal => theme().foreground,
        SmartTone::Quiet => theme().muted_foreground,
        SmartTone::Warning => theme().chart_4,
        SmartTone::Danger => theme().destructive,
    }
}

fn smart_button(row: Memo<SmartRow>, space: Space, dispatch: Dispatch) -> impl IntoElement {
    let name = row.with_untracked(SmartRow::id);
    let button = nsh_base::button()
        .test_id(&format!("nsh-{name}"))
        .bg(move || theme().card)
        .focus_visible(|s| s.border_1().border_color(move || theme().ring))
        .on_press(move || {
            if let SmartRow::Action(action) = row.get_untracked() {
                dispatch(action);
            }
        });
    let button = match space {
        Space::Points => button.px_2().py_1().rounded(move || theme().radius),
        Space::Cells(height) => button.h(height).flex_shrink_0(),
    };
    button.child(
        text(move || row.with(SmartRow::copy))
            .number_of_lines(1)
            .text_color(move || theme().foreground),
    )
}

fn smart_row(row: Memo<SmartRow>, space: Space, dispatch: Dispatch) -> AnyElement {
    if row.with_untracked(|model| matches!(model, SmartRow::Action(_))) {
        return smart_button(row, space, dispatch).into_element();
    }
    if row.with_untracked(|model| matches!(model, SmartRow::Fact(_))) {
        let field = row.with_untracked(SmartRow::id);
        return view()
            .test_id(&format!("nsh-{field}"))
            .min_w_0()
            .flex_row()
            .flex_wrap()
            .justify_between()
            .gap_1()
            .child(
                text(move || {
                    row.with(|model| match model {
                        SmartRow::Fact(fact) => fact.label.clone(),
                        _ => String::new(),
                    })
                })
                .min_w_0()
                .text_color(move || theme().muted_foreground),
            )
            .child(
                text(move || {
                    row.with(|model| match model {
                        SmartRow::Fact(fact) => fact.value.clone(),
                        _ => String::new(),
                    })
                })
                .min_w_0()
                .selectable(true)
                .text_color(move || ink(row.with(SmartRow::tone))),
            )
            .into_element();
    }
    let line = text(move || row.with(SmartRow::copy))
        .test_id(&format!("nsh-{}", row.with_untracked(SmartRow::id)))
        .min_w_0()
        .text_color(move || ink(row.with(SmartRow::tone)));
    match space {
        Space::Points => line.selectable(true).into_element(),
        Space::Cells(height) => line.h(height).number_of_lines(1).into_element(),
    }
}

pub fn smart_entry(
    lease: Memo<Option<SmartLease>>,
    dispatch: impl Fn(SmartAction) + 'static,
) -> impl IntoElement {
    let dispatch: Dispatch = Rc::new(dispatch);
    each(
        move || lease.get().into_iter().collect::<Vec<_>>(),
        |entry| entry.clone(),
        move |item: ReadSignal<SmartLease>, _: ReadSignal<usize>| {
            smart_button(
                computed(move || SmartRow::Action(SmartAction::Open(item.get()))),
                Space::Points,
                dispatch.clone(),
            )
        },
    )
}

pub fn smart_inspector(details: Memo<Option<SmartDetails>>) -> impl IntoElement {
    when(
        move || details.with(Option::is_some),
        move || {
            view()
                .test_id("nsh-smart-inspector")
                .min_w_0()
                .gap_2()
                .child(each(
                    move || {
                        details
                            .with(|model| model.as_ref().map_or_else(Vec::new, SmartRow::document))
                    },
                    SmartRow::key,
                    move |row: ReadSignal<SmartRow>, _: ReadSignal<usize>| {
                        smart_row(computed(move || row.get()), Space::Points, Rc::new(|_| {}))
                    },
                ))
        },
    )
}

pub fn terminal_smart_row(
    row: Memo<SmartRow>,
    height: Points,
    dispatch: impl Fn(SmartAction) + 'static,
) -> impl IntoElement {
    smart_row(row, Space::Cells(height), Rc::new(dispatch))
}
