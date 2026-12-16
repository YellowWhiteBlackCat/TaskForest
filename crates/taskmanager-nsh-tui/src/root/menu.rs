//! One cell-sized action review for the shared process and inventory
//! projections. The freeze belongs to the owner, never the painted row
//! number. Enter can only select the visible action; destructive work still
//! needs the session's separate confirmation.

use std::rc::Rc;
use std::sync::Arc;

use nsh_core::element::on_key_with;
use nsh_core::prelude::*;
use taskforest_core::core::failure::FailureKind;
use taskforest_core::core::services::ServiceAction;
use taskforest_core::core::session::SessionControlAction;
use taskmanager_application::i18n::{service_action_label, session_control_action_label, t};
use taskmanager_nsh_surface::bridge::{
    PageKind, ProcessAction, ProcessActionAvailability, ProcessActionItem, ProcessActionMenu,
    ProcessActionOutcome, ProcessCopyStatus, Session, ViewModel,
};
use taskmanager_nsh_surface::ui::process_menu::process_action_button;
use taskmanager_shell::{InventoryRowAnchor, InventoryRowId};
use unicode_width::UnicodeWidthStr;

use super::controls::shortcut;
use super::{Controls, Frame, Grid, inventory};

#[derive(Clone, Copy, PartialEq, Eq)]
enum InventoryAction {
    Service(ServiceAction),
    StartupToggle,
    User(SessionControlAction),
}

impl InventoryAction {
    fn label(self, model: &ViewModel) -> &'static str {
        match self {
            Self::Service(action) => service_action_label(action),
            Self::StartupToggle => t(
                if model
                    .startup
                    .get(model.list_cursor)
                    .is_some_and(|row| row.enabled)
                {
                    "common.disable"
                } else {
                    "common.enable"
                },
            ),
            Self::User(action) => session_control_action_label(action),
        }
    }

    fn request(self, session: &mut Session, anchor: &InventoryRowAnchor) {
        match self {
            Self::Service(action) => session.request_service_control_for(anchor, action),
            Self::StartupToggle => session.request_startup_toggle(),
            Self::User(action) => session.request_session_control(action),
        }
    }
}

#[derive(Clone)]
enum Target {
    Process(Arc<ProcessActionMenu>),
    Inventory {
        id: InventoryRowId,
        page: PageKind,
        startup_enabled: Option<bool>,
        actions: Vec<InventoryAction>,
    },
}

fn inventory_owner(model: &ViewModel) -> Option<&InventoryRowId> {
    inventory(model)
        .get(model.list_cursor)?
        .anchor
        .as_ref()
        .map(|anchor| anchor.id())
}

impl Target {
    fn open(model: &ViewModel) -> Option<Self> {
        if model.page == PageKind::Applications {
            return model
                .process_menu
                .as_ref()
                .map(|menu| Self::Process(menu.clone()));
        }
        let id = inventory_owner(model)?.clone();
        let (actions, startup_enabled) = match model.page {
            PageKind::Services => {
                if model
                    .service_controls
                    .target
                    .as_ref()
                    .is_none_or(|anchor| anchor.id() != &id)
                {
                    return None;
                }
                (
                    model
                        .service_controls
                        .actions
                        .iter()
                        .copied()
                        .map(InventoryAction::Service)
                        .collect(),
                    None,
                )
            }
            PageKind::Startup => (
                vec![InventoryAction::StartupToggle],
                model.startup.get(model.list_cursor).map(|row| row.enabled),
            ),
            PageKind::Users => (
                vec![
                    InventoryAction::User(SessionControlAction::Lock),
                    InventoryAction::User(SessionControlAction::Disconnect),
                ],
                None,
            ),
            _ => return None,
        };
        if actions.is_empty() {
            return None;
        }
        Some(Self::Inventory {
            id,
            page: model.page,
            startup_enabled,
            actions,
        })
    }

    fn current(&self, model: &ViewModel) -> bool {
        match self {
            Self::Process(menu) => model
                .process_menu
                .as_ref()
                .is_some_and(|current| menu.same_selection(current)),
            Self::Inventory {
                id,
                page,
                startup_enabled,
                actions,
            } => {
                model.page == *page
                    && inventory_owner(model) == Some(id)
                    && match page {
                        PageKind::Services => {
                            model
                                .service_controls
                                .target
                                .as_ref()
                                .is_some_and(|anchor| anchor.id() == id)
                                && model
                                    .service_controls
                                    .actions
                                    .iter()
                                    .copied()
                                    .map(InventoryAction::Service)
                                    .eq(actions.iter().copied())
                        }
                        PageKind::Startup => {
                            *startup_enabled
                                == model.startup.get(model.list_cursor).map(|row| row.enabled)
                        }
                        _ => true,
                    }
            }
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::Process(menu) => menu.items.len(),
            Self::Inventory { actions, .. } => actions.len(),
        }
    }

    fn entry(&self, model: &ViewModel, at: usize) -> Option<Entry> {
        match self {
            Self::Process(menu) => {
                let current = model.process_menu.as_ref()?;
                let old = menu.items.get(at)?;
                let mut item = current.item(old.action)?.clone();
                if matches!(
                    item.action,
                    // The shared desktop editors and direct-signal path are
                    // not terminal workflows. A memory clipboard is not a
                    // system clipboard; don't claim a successful export.
                    ProcessAction::Affinity
                        | ProcessAction::Signal(_)
                        | ProcessAction::Copy(_)
                        | ProcessAction::ExportHistory
                ) {
                    item.availability =
                        ProcessActionAvailability::Capability(FailureKind::Unsupported);
                } else if item.availability.allows_request()
                    && !menu.can_invoke(current, item.action)
                {
                    item.availability =
                        ProcessActionAvailability::Capability(FailureKind::IdentityChanged);
                }
                Some(Entry::Process(item))
            }
            Self::Inventory { actions, .. } => {
                actions.get(at).copied().map(|action| Entry::Inventory {
                    action,
                    label: action.label(model),
                })
            }
        }
    }
}

#[derive(Clone)]
enum Entry {
    Process(ProcessActionItem),
    Inventory {
        action: InventoryAction,
        label: &'static str,
    },
}

impl Entry {
    fn label(&self) -> &str {
        match self {
            Self::Process(item) => &item.label,
            Self::Inventory { label, .. } => label,
        }
    }

    fn denial(&self) -> Option<&'static str> {
        match self {
            Self::Process(item) if !item.availability.allows_request() => item.availability.label(),
            _ => None,
        }
    }

    fn request(self, target: &Target, model: &ViewModel, session: &mut Session) {
        match (self, target) {
            (Self::Process(item), Target::Process(menu)) => {
                if let ProcessActionOutcome::Copy(copy) =
                    session.run_process_action(menu, item.action)
                {
                    // NSH AppView's default clipboard is private memory.
                    session.finish_process_copy(&copy, ProcessCopyStatus::Failed);
                }
            }
            (Self::Inventory { action, .. }, Target::Inventory { .. }) => {
                if let Some(row) = inventory(model).get(model.list_cursor)
                    && let Some(anchor) = &row.anchor
                    && session.select_list_item(model.page, model.list_cursor, row)
                {
                    action.request(session, anchor);
                }
            }
            _ => {}
        }
    }
}

#[derive(Clone)]
pub(super) struct Menu {
    target: Target,
    at: usize,
    /// A held press or dispatch from an earlier entry cannot select a
    /// different option after navigation, even if it wraps back to it.
    lease: Rc<()>,
}

impl PartialEq for Menu {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.lease, &other.lease)
    }
}

impl Eq for Menu {}

struct Review {
    caption: String,
    entry: Option<Entry>,
    can_invoke: bool,
}

impl Menu {
    pub(super) fn open(model: &ViewModel, frame: &Frame, grid: Grid) -> Option<Self> {
        let target = Target::open(model)?;
        let menu = Self {
            target,
            at: 0,
            lease: Rc::new(()),
        };
        menu.review(model, frame, grid)?.entry.map(|_| menu)
    }

    pub(super) fn available(model: &ViewModel, frame: &Frame, grid: Grid) -> bool {
        Self::open(model, frame, grid).is_some()
    }

    pub(super) fn current(&self, model: &ViewModel) -> bool {
        self.target.current(model)
    }

    fn review(&self, model: &ViewModel, frame: &Frame, grid: Grid) -> Option<Review> {
        if !grid.footer || !frame.focused() || !self.current(model) {
            return None;
        }
        let item = self.target.entry(model, self.at)?;
        let label = item.label();
        let len = self.target.len();
        let at = self.at + 1;
        let width = usize::from(grid.width);
        let fits = |text: &str| text.width() <= width;
        let compact = format!("← {at}/{len} →  Esc");
        if !fits(&compact) {
            return None;
        }
        let variant = |option: &str| format!("← [{at}/{len} {label}] →  {option}Esc");
        if let Some(denial) = item.denial() {
            let expanded = variant(&format!("{denial} · "));
            let short = variant(&format!("{} · ", t("common.disabled")));
            let (caption, entry) = if fits(&expanded) {
                (expanded, Some(item))
            } else if fits(&short) {
                (short, Some(item))
            } else {
                (compact, None)
            };
            return Some(Review {
                caption,
                entry,
                can_invoke: false,
            });
        }
        let caption = variant("Enter · ");
        let short = variant("↵ · ");
        if fits(&caption) {
            Some(Review {
                caption,
                entry: Some(item),
                can_invoke: true,
            })
        } else if fits(&short) {
            Some(Review {
                caption: short,
                entry: Some(item),
                can_invoke: true,
            })
        } else {
            Some(Review {
                caption: compact,
                entry: None,
                can_invoke: false,
            })
        }
    }

    pub(super) fn handle(mut self, controls: &Controls, key: &str) {
        let len = self.target.len();
        if len == 0 || matches!(key, "escape" | "f9") {
            return controls.menu.set(None);
        }
        let next = match key {
            "left" | "up" | "shift+tab" => (self.at + len - 1) % len,
            "right" | "down" | "tab" => (self.at + 1) % len,
            "home" => 0,
            "end" => len - 1,
            // Enter belongs only to the mounted review with a complete
            // option. Never promote a menu request in this root handler.
            _ => return,
        };
        if self.at != next {
            self.at = next;
            self.lease = Rc::new(());
            controls.menu.set(Some(self));
        }
    }

    fn activate(&self, controls: &Controls, expected: &Entry) {
        let current = controls.menu.with_untracked(|menu| {
            menu.as_ref()
                .is_some_and(|other| Rc::ptr_eq(&self.lease, &other.lease))
        });
        let model = controls.model.get_untracked();
        if !current
            || model.has_panel()
            || model.overlay.is_some()
            || controls.editing.get_untracked()
        {
            return;
        }
        let grid = controls.grid.get_untracked();
        let live = controls
            .frame
            .with_untracked(|frame| self.review(&model, frame, grid))
            .and_then(|review| {
                if review.can_invoke {
                    review.entry
                } else {
                    None
                }
            });
        let allowed = match (expected, live.as_ref()) {
            (Entry::Process(old), Some(Entry::Process(new))) => old == new,
            (
                Entry::Inventory { action: old, label },
                Some(Entry::Inventory {
                    action: new,
                    label: fresh,
                }),
            ) => old == new && label == fresh,
            _ => false,
        };
        if allowed && let Some(action) = live {
            controls.menu.set(None);
            controls.offset.set(0);
            controls.apply(|session| action.request(&self.target, &model, session));
        }
    }
}

/// A shortcut that can invoke work must come from a mounted action, not
/// from the background's root key map. Pointer presses share that lease.
pub(super) fn element(controls: Controls, height: Points) -> impl IntoElement {
    dynamic(move || {
        let Some(menu) = controls.menu.get() else {
            return view().into_element();
        };
        let model = controls.model.get();
        let grid = controls.grid.get();
        let Some(Review {
            caption,
            entry,
            can_invoke,
        }) = controls
            .frame
            .with(|frame| menu.review(&model, frame, grid))
        else {
            return text("Esc").h(height).number_of_lines(1).into_element();
        };
        let Some(entry) = entry else {
            return text(caption).h(height).number_of_lines(1).into_element();
        };
        let key_controls = controls.clone();
        let key_menu = menu.clone();
        let key_entry = entry.clone();
        if can_invoke {
            on_key_with("enter", shortcut(), move |_| {
                key_menu.activate(&key_controls, &key_entry);
            });
        }
        let pointer = controls.clone();
        let click_entry = entry.clone();
        let press = move || {
            if can_invoke {
                menu.activate(&pointer, &click_entry);
            }
        };
        match entry {
            Entry::Process(item) => process_action_button(
                "nsh-terminal-process-action",
                move || Some(item.clone()),
                move |_| caption.clone(),
                move |_| press(),
            )
            .h(height)
            .focusable(false)
            .into_element(),
            Entry::Inventory { .. } => view()
                .h(height)
                .role(AccessibilityRole::Button)
                .focusable(false)
                .on_press(press)
                .child(text(caption).number_of_lines(1))
                .into_element(),
        }
    })
}
