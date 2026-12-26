//! One NSH action strip and identity-bound catalog for flat inventories.
//! Desktop and terminal choose sizing, never targets or action vocabulary.

use std::hash::{Hash, Hasher};
use std::rc::Rc;

use nsh_base::{ButtonElement, theme};
use nsh_core::prelude::*;
use taskforest_core::core::services::ServiceAction;
use taskmanager_application::i18n::{service_action_label, t};
use taskmanager_shell::InventoryRowAnchor;

use crate::bridge::{
    InventoryAction, ListRow, PageKind, ServiceControlBlock, ServiceControls, Session, ViewModel,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Record(InventoryAction),
    Service(ServiceAction),
    Details,
}

impl Action {
    fn id(self) -> &'static str {
        match self {
            Self::Record(action) => action.id(),
            Self::Service(action) => action.i18n_key(),
            Self::Details => "dialog.service_details",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Record(action) => action.label(),
            Self::Service(action) => service_action_label(action),
            Self::Details => t("common.details"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InventoryChoice {
    action: Action,
    target: Option<InventoryRowAnchor>,
    denied: Option<&'static str>,
}

impl InventoryChoice {
    #[must_use]
    pub fn label(&self) -> &'static str {
        self.action.label()
    }

    #[must_use]
    pub fn id(&self) -> &'static str {
        self.action.id()
    }

    #[must_use]
    pub fn can_invoke(&self) -> bool {
        self.target.is_some() && self.denied.is_none()
    }

    pub fn invoke(&self, session: &mut Session) {
        let Some(target) = self.target.as_ref().filter(|_| self.can_invoke()) else {
            return;
        };
        match self.action {
            Action::Record(action) => session.request_inventory_action_for(target, action),
            Action::Service(action) => session.request_service_control_for(target, action),
            Action::Details => session.open_service_details_for(target),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct ChoiceKey(&'static str, Option<InventoryRowAnchor>);

impl Hash for ChoiceKey {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.0.hash(h);
        // Equality still checks the full anchor, including its order.
        self.1.as_ref().map(InventoryRowAnchor::id).hash(h);
        self.1
            .as_ref()
            .map(|anchor| anchor.generation().revision())
            .hash(h);
    }
}

fn focused_target<'a>(
    model: &ViewModel,
    rows: &'a [ListRow],
    expected: Option<&InventoryRowAnchor>,
) -> Option<&'a InventoryRowAnchor> {
    let painted = rows.get(model.list_cursor)?.anchor.as_ref()?;
    (Some(painted) == expected).then_some(painted)
}

#[must_use]
pub fn inventory_choices(model: &ViewModel) -> Vec<InventoryChoice> {
    if model.has_panel() || model.overlay.is_some() {
        return Vec::new();
    }
    if model.page == PageKind::Services {
        return service_choices(model);
    }
    let rows = match model.page {
        PageKind::Startup => &model.startup,
        PageKind::Users => &model.sessions,
        _ => return Vec::new(),
    };
    // The old GPUI action bars keep their slots mounted while an inventory
    // is empty; the shared target check renders the same controls disabled.
    let controls = &model.inventory_controls;
    let target = focused_target(model, rows, controls.target.as_ref());
    controls
        .actions
        .iter()
        .map(|item| InventoryChoice {
            action: Action::Record(item.action),
            target: target.cloned(),
            denied: (!item.enabled || target.is_none())
                .then(|| controls.notice().unwrap_or(t("common.disabled"))),
        })
        .collect()
}

fn service_choices(model: &ViewModel) -> Vec<InventoryChoice> {
    let controls = &model.service_controls;
    let target = focused_target(model, &model.services, controls.target.as_ref()).cloned();
    // GPUI keeps the six lifecycle buttons and Details mounted while a row is
    // not selected; those slots stay visible but disabled. A denied
    // service-control capability is different: the surface would refuse
    // those actions for good, so the shared catalog offers only the
    // read-only Details choice instead.
    let denied_capability = controls.blocked.is_some_and(ServiceControlBlock::is_denied);
    let actions = if denied_capability {
        Vec::new()
    } else if controls.actions.is_empty() {
        ServiceControls::all_actions().to_vec()
    } else {
        controls.actions.to_vec()
    };
    let denied = (target.is_none() || controls.blocked.is_some() || controls.actions.is_empty())
        .then(|| controls.notice().unwrap_or(t("common.disabled")));
    actions
        .into_iter()
        .map(Action::Service)
        .chain(std::iter::once(Action::Details))
        .map(|action| InventoryChoice {
            action,
            target: target.clone(),
            // Inspecting a service is read-only: it never needs the denied
            // lifecycle capability, so the Details choice stays invokable
            // while every lifecycle slot is gone.
            denied: match action {
                Action::Details if denied_capability && target.is_some() => None,
                _ => denied,
            },
        })
        .collect()
}

/// Both the desktop strip and the terminal's compact action menu mount
/// this control. The backend can style it or add a cell-width caption.
pub fn inventory_action_button(
    id: &'static str,
    choice: impl Fn() -> InventoryChoice + 'static,
    caption: impl Fn(&InventoryChoice) -> String + 'static,
    invoke: impl Fn(InventoryChoice) + 'static,
) -> ButtonElement {
    let choice = computed(choice);
    let enabled = move || choice.with(InventoryChoice::can_invoke);
    nsh_base::button()
        .test_id(id)
        .disabled(move || !enabled())
        .accessibility_hint(move || choice.with(|item| item.denied.map(SharedString::from)))
        .on_press(move || {
            let item = choice.get_untracked();
            if item.can_invoke() {
                invoke(item);
            }
        })
        .child(
            text(move || choice.with(&caption))
                .number_of_lines(1)
                .text_color(move || {
                    if enabled() {
                        theme().foreground
                    } else {
                        theme().muted_foreground
                    }
                }),
        )
}

pub fn inventory_strip(
    choices: impl Fn() -> Vec<InventoryChoice> + 'static,
    style: impl Fn(ButtonElement) -> ButtonElement + 'static,
    on_action: impl Fn(InventoryChoice) + 'static,
) -> impl IntoElement {
    let on_action = Rc::new(on_action);
    each(
        choices,
        |choice: &InventoryChoice| ChoiceKey(choice.id(), choice.target.clone()),
        move |choice: ReadSignal<InventoryChoice>, _: ReadSignal<usize>| {
            let on_action = on_action.clone();
            style(inventory_action_button(
                choice.get_untracked().id(),
                move || choice.get(),
                |item| item.label().to_owned(),
                move |item| on_action(item),
            ))
        },
    )
}

#[cfg(test)]
#[path = "../../tests/headless/inventory_choices_tests.rs"]
mod tests;
