//! Shared NSH per-process custom label editor.
//!
//! Hosts bind this control tree inside the open Properties inspector. The
//! bridge owns draft/persistence state; this component only renders bounded
//! inputs, the highlight toggle, Save/Clear controls, and localized notices.

use std::rc::Rc;
use std::sync::Arc;

use nsh_base::{ButtonElement, button, theme};
use nsh_core::element::Composition;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;
use taskmanager_theme::tokens::FONT_WEIGHT_HEADER;

use crate::bridge::{
    ProcessLabelAction, ProcessLabelEditorView, ProcessProperties, PropertiesLease,
};
use crate::ui::primitives::font_weight;

type Model = Memo<Option<Arc<ProcessProperties>>>;
type Action = Rc<dyn Fn(ProcessLabelAction)>;
type CompositionChanged = Rc<dyn Fn(bool)>;

struct FieldSpec {
    label_key: &'static str,
    test_id: &'static str,
    placeholder_key: &'static str,
    read: fn(&ProcessLabelEditorView) -> &str,
    action: fn(String) -> ProcessLabelAction,
}

const ALIAS_FIELD: FieldSpec = FieldSpec {
    label_key: "proc.custom_label_alias",
    test_id: "nsh-process-label-alias",
    placeholder_key: "proc.custom_label_alias_placeholder",
    read: |view| view.alias.as_str(),
    action: ProcessLabelAction::EditAlias,
};

const CATEGORY_FIELD: FieldSpec = FieldSpec {
    label_key: "proc.custom_label_category",
    test_id: "nsh-process-label-category",
    placeholder_key: "proc.custom_label_category_placeholder",
    read: |view| view.category.as_str(),
    action: ProcessLabelAction::EditCategory,
};

pub fn editor(
    model: Model,
    lease: PropertiesLease,
    on_action: impl Fn(ProcessLabelAction) + 'static,
    on_composition: impl Fn(bool) + 'static,
) -> impl IntoElement {
    let run: Action = Rc::new(on_action);
    let compose: CompositionChanged = Rc::new(on_composition);
    let cleared = compose.clone();
    cleanup(move || cleared(false));

    let toggle = run.clone();
    let save = run.clone();
    let clear = run.clone();
    let selected = move || {
        model.with(|doc| {
            doc.as_ref()
                .filter(|doc| doc.lease == lease)
                .is_some_and(|doc| doc.custom_label.highlight)
        })
    };
    let can_save = move || {
        model.with(|doc| {
            doc.as_ref()
                .filter(|doc| doc.lease == lease)
                .is_some_and(|doc| doc.custom_label.can_save)
        })
    };
    let can_clear = move || {
        model.with(|doc| {
            doc.as_ref()
                .filter(|doc| doc.lease == lease)
                .is_some_and(|doc| doc.custom_label.can_clear)
        })
    };

    view()
        .test_id("nsh-process-label-editor")
        .min_w_0()
        .flex_col()
        .gap_2()
        .child(
            text(t("proc.custom_label"))
                .font_weight(font_weight(FONT_WEIGHT_HEADER))
                .text_color(move || theme().foreground),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .min_w_0()
                .child(field(model, lease, &ALIAS_FIELD, run.clone(), compose.clone()).flex_1())
                .child(field(model, lease, &CATEGORY_FIELD, run.clone(), compose.clone()).flex_1()),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .min_w_0()
                .child(
                    control()
                        .test_id("nsh-process-label-highlight")
                        .selected(selected)
                        .bg(move || {
                            if selected() {
                                theme().secondary
                            } else {
                                theme().card
                            }
                        })
                        .on_press(move || toggle(ProcessLabelAction::ToggleHighlight))
                        .child(
                            text(t("proc.custom_label_highlight"))
                                .text_color(move || theme().foreground),
                        ),
                )
                .child(
                    control()
                        .test_id("nsh-process-label-save")
                        .disabled(move || !can_save())
                        .on_press(move || save(ProcessLabelAction::Save))
                        .child(
                            text(t("proc.custom_label_save"))
                                .text_color(move || theme().foreground),
                        ),
                )
                .child(
                    control()
                        .test_id("nsh-process-label-clear")
                        .disabled(move || !can_clear())
                        .on_press(move || clear(ProcessLabelAction::Clear))
                        .child(
                            text(t("proc.custom_label_clear"))
                                .text_color(move || theme().foreground),
                        ),
                ),
        )
        .child(
            text(move || {
                model.with(|doc| {
                    doc.as_ref()
                        .filter(|doc| doc.lease == lease)
                        .and_then(|doc| doc.custom_label.notice.clone())
                        .unwrap_or_default()
                })
            })
            .test_id("nsh-process-label-notice")
            .min_w_0()
            .text_color(move || theme().muted_foreground),
        )
}

fn field(
    model: Model,
    lease: PropertiesLease,
    spec: &'static FieldSpec,
    run: Action,
    compose: CompositionChanged,
) -> View {
    let edit = run;
    let cleared = compose.clone();
    let composing = compose;
    let input = nsh_base::input()
        .test_id(spec.test_id)
        .value(move || {
            model.with(|doc| {
                doc.as_ref()
                    .filter(|doc| doc.lease == lease)
                    .map(|doc| (spec.read)(&doc.custom_label).to_owned())
                    .unwrap_or_default()
            })
        })
        .placeholder(t(spec.placeholder_key))
        .text_color(move || theme().foreground)
        .bg(move || theme().card)
        .border_1()
        .border_color(move || theme().border.opacity(0.55))
        .rounded(move || theme().radius)
        .px_2()
        .py_1()
        .on_composition_change(move |change: &Composition| composing(change.composing))
        .on_blur(move || cleared(false))
        .on_change(move |text: &str| edit((spec.action)(text.to_owned())));
    view()
        .min_w_0()
        .flex_col()
        .gap_1()
        .child(text(t(spec.label_key)).text_color(move || theme().muted_foreground))
        .child(input)
}

fn control() -> ButtonElement {
    button()
        .min_w_0()
        .px_2()
        .py_1()
        .rounded(move || theme().radius)
        .border_1()
        .border_color(move || theme().border.opacity(0.55))
        .bg(move || theme().card)
        .hover(|s| s.bg(move || theme().muted))
        .focus_visible(|s| s.border_1().border_color(move || theme().ring))
}
