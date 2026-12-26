//! Alert-rules manager bar (GPUI dashboard AlertRules panel, text
//! form): per-rule toggle/severity/remove pills, threshold/duration/
//! hysteresis steppers, the disk-target cycle, and add-rule.

use nsh_base::theme;
use nsh_core::prelude::*;
use taskmanager_application::i18n::t;

use super::publish;
use taskmanager_nsh_surface::bridge::{
    AlertRuleRowView, ProcRow, RuleAdjustment, SharedSession, ViewModel, borrow_session,
};

/// The four bar signals every rule control republishes through.
#[derive(Clone)]
struct RuleSignals {
    session: SharedSession,
    model: Signal<ViewModel>,
    rows: Signal<Vec<ProcRow>>,
    search: Signal<String>,
}

fn rule_button(
    label: String,
    rule_id: String,
    adjustment: Option<RuleAdjustment>,
    signals: RuleSignals,
) -> impl IntoElement {
    crate::root::action_button()
        .on_press({
            let press_session = signals.session.clone();
            move || {
                {
                    let mut guard = borrow_session(&press_session);
                    match adjustment {
                        None => guard.toggle_alert_rule(&rule_id),
                        Some(adjustment) => guard.adjust_alert_rule(&rule_id, adjustment),
                    }
                }
                publish(&press_session, signals.model, signals.rows, signals.search);
            }
        })
        .child(text(label).text_color(move || theme().foreground))
}

fn remove_button(rule_id: String, signals: RuleSignals) -> impl IntoElement {
    crate::root::action_button()
        .on_press({
            let press_session = signals.session.clone();
            move || {
                {
                    let mut guard = borrow_session(&press_session);
                    guard.remove_alert_rule(&rule_id);
                }
                publish(&press_session, signals.model, signals.rows, signals.search);
            }
        })
        .child(text(t("common.remove")).text_color(move || theme().foreground))
}

fn stepper_row(
    label_key: &'static str,
    value: String,
    decrease: RuleAdjustment,
    increase: RuleAdjustment,
    rule_id: String,
    signals: RuleSignals,
) -> impl IntoElement {
    // A stepper is a label, a value and two controls: ONE line, not three.
    // The rule card is a scan target, and a rule that claims four rows
    // pushes the next rule out of the panel.
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(text(format!("{}: {value}", t(label_key))).text_color(move || theme().foreground))
        .child(rule_button(
            "-".to_owned(),
            rule_id.clone(),
            Some(decrease),
            signals.clone(),
        ))
        .child(rule_button(
            "+".to_owned(),
            rule_id,
            Some(increase),
            signals.clone(),
        ))
}

fn rule_row(row: AlertRuleRowView, signals: RuleSignals) -> impl IntoElement {
    let toggle_label = t(if row.enabled {
        "common.enabled"
    } else {
        "common.disabled"
    })
    .to_owned();
    let mut controls = view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .child(
            text(format!("{} · {}", row.metric_label, row.severity_label))
                .text_color(move || theme().foreground),
        )
        .child(rule_button(
            toggle_label,
            row.id.clone(),
            None,
            signals.clone(),
        ))
        .child(rule_button(
            row.severity_label.clone(),
            row.id.clone(),
            Some(RuleAdjustment::Severity),
            signals.clone(),
        ))
        .child(remove_button(row.id.clone(), signals.clone()));
    if row.disk_scoped {
        controls = controls.child(rule_button(
            row.target_text.clone(),
            row.id.clone(),
            Some(RuleAdjustment::Target),
            signals.clone(),
        ));
    }
    // The three steppers share ONE wrapping row, so a rule block costs
    // two rows instead of four.
    view().flex_col().gap_2().child(controls).child(
        view()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(stepper_row(
                "alerts.threshold",
                row.threshold_text.clone(),
                RuleAdjustment::Threshold(-5.0),
                RuleAdjustment::Threshold(5.0),
                row.id.clone(),
                signals.clone(),
            ))
            .child(stepper_row(
                "alerts.duration",
                row.duration_text.clone(),
                RuleAdjustment::Duration(-5),
                RuleAdjustment::Duration(5),
                row.id.clone(),
                signals.clone(),
            ))
            .child(stepper_row(
                "alerts.hysteresis",
                row.hysteresis_text.clone(),
                RuleAdjustment::Hysteresis(-1.0),
                RuleAdjustment::Hysteresis(1.0),
                row.id.clone(),
                signals.clone(),
            )),
    )
}

/// Alert-rules manager bar: help line, one control block per rule,
/// add-rule, and close.
pub(crate) fn alert_rules_bar(
    bar_session: SharedSession,
    bar_model: Signal<ViewModel>,
    bar_rows: Signal<Vec<ProcRow>>,
    bar_search: Signal<String>,
) -> impl IntoElement {
    let signals = RuleSignals {
        session: bar_session.clone(),
        model: bar_model,
        rows: bar_rows,
        search: bar_search,
    };
    when(move || bar_model.get().alert_rules.is_some(), {
        let list_model = bar_model;
        let add_signals = signals.clone();
        let close_signals = signals.clone();
        move || {
            view()
                .flex_col()
                .gap_2()
                .child(text(t("alerts.manager_help")).text_color(move || theme().foreground))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = add_signals.session.clone();
                                    move || {
                                        let exported = {
                                            let guard = borrow_session(&press_session);
                                            guard.export_alert_rules_text()
                                        };
                                        match exported {
                                            Ok(text) => {
                                                let done_session = press_session.clone();
                                                spawn(async move {
                                                    let _ = set_clipboard_text(text).await;
                                                    {
                                                        let mut guard =
                                                            borrow_session(&done_session);
                                                        guard.record_alert_transfer_feedback(
                                                            "common.export",
                                                            true,
                                                        );
                                                    }
                                                    publish(
                                                        &done_session,
                                                        add_signals.model,
                                                        add_signals.rows,
                                                        add_signals.search,
                                                    );
                                                });
                                            }
                                            Err(_) => {
                                                {
                                                    let mut guard = borrow_session(&press_session);
                                                    guard.record_alert_transfer_feedback(
                                                        "common.export",
                                                        false,
                                                    );
                                                }
                                                publish(
                                                    &press_session,
                                                    add_signals.model,
                                                    add_signals.rows,
                                                    add_signals.search,
                                                );
                                            }
                                        }
                                    }
                                })
                                .child(
                                    text(t("common.export")).text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = add_signals.session.clone();
                                    move || {
                                        let done_session = press_session.clone();
                                        spawn(async move {
                                            let text = clipboard_text().await;
                                            {
                                                let mut guard = borrow_session(&done_session);
                                                guard.import_alert_rules_text(&text);
                                            }
                                            publish(
                                                &done_session,
                                                add_signals.model,
                                                add_signals.rows,
                                                add_signals.search,
                                            );
                                        });
                                    }
                                })
                                .child(
                                    text(t("common.import")).text_color(move || theme().foreground),
                                ),
                        )
                        .child(when(
                            move || bar_model.get().alert_transfer_feedback.is_some(),
                            {
                                let shown_model = bar_model;
                                move || {
                                    text(move || {
                                        shown_model
                                            .get()
                                            .alert_transfer_feedback
                                            .clone()
                                            .unwrap_or_default()
                                    })
                                    .text_color(move || theme().foreground)
                                }
                            },
                        )),
                )
                .child(each(
                    move || list_model.get().alert_rules.clone().unwrap_or_default(),
                    |row: &AlertRuleRowView| row.id.clone(),
                    {
                        let row_signals = signals.clone();
                        move |item: ReadSignal<AlertRuleRowView>, _index: ReadSignal<usize>| {
                            rule_row(item.get(), row_signals.clone())
                        }
                    },
                ))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = add_signals.session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.add_alert_rule();
                                        }
                                        publish(
                                            &press_session,
                                            add_signals.model,
                                            add_signals.rows,
                                            add_signals.search,
                                        );
                                    }
                                })
                                .child(
                                    text(t("alerts.add_rule"))
                                        .text_color(move || theme().foreground),
                                ),
                        )
                        .child(
                            crate::root::action_button()
                                .on_press({
                                    let press_session = close_signals.session.clone();
                                    move || {
                                        {
                                            let mut guard = borrow_session(&press_session);
                                            guard.close_alert_rules();
                                        }
                                        publish(
                                            &press_session,
                                            close_signals.model,
                                            close_signals.rows,
                                            close_signals.search,
                                        );
                                    }
                                })
                                .child(
                                    text(t("common.close")).text_color(move || theme().foreground),
                                ),
                        ),
                )
        }
    })
}
