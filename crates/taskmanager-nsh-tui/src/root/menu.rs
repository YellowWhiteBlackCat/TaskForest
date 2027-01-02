//! One cell-sized action review for the shared process and inventory
//! projections. The freeze belongs to the owner, never the painted row
//! number. Enter can only select the visible action; destructive work still
//! needs the session's separate confirmation.

use std::rc::Rc;
use std::sync::Arc;

use nsh_core::element::on_key_with;
use nsh_core::prelude::*;
use taskforest_core::core::failure::FailureKind;
use taskmanager_application::i18n::t;
use taskmanager_nsh_surface::bridge::{
    PageKind, ProcessAction, ProcessActionAvailability, ProcessActionItem, ProcessActionMenu,
    ProcessActionOutcome, ProcessCopy, ProcessCopyStatus, Session, ViewModel,
};
use taskmanager_nsh_surface::ui::inventory::{
    InventoryChoice, inventory_action_button, inventory_choices,
};
use taskmanager_nsh_surface::ui::process_menu::process_action_button;
use unicode_width::UnicodeWidthStr;

use super::controls::shortcut;
use super::{Controls, Frame, Grid};

#[derive(Clone)]
enum Target {
    Process(Arc<ProcessActionMenu>),
    Inventory(Vec<InventoryChoice>),
}

fn visible_choices(model: &ViewModel) -> impl Iterator<Item = InventoryChoice> {
    // Cell hosts expose every invocable choice. They may hide redundant
    // disabled buttons, but use the same identity and eligibility.
    inventory_choices(model)
        .into_iter()
        .filter(InventoryChoice::can_invoke)
}

impl Target {
    fn open(model: &ViewModel) -> Option<Self> {
        if model.page == PageKind::Applications {
            return model
                .process_menu
                .as_ref()
                .map(|menu| Self::Process(menu.clone()));
        }
        let choices: Vec<_> = visible_choices(model).collect();
        (!choices.is_empty()).then_some(Self::Inventory(choices))
    }

    fn current(&self, model: &ViewModel) -> bool {
        match self {
            Self::Process(menu) => model
                .process_menu
                .as_ref()
                .is_some_and(|current| menu.same_selection(current)),
            Self::Inventory(choices) => visible_choices(model).eq(choices.iter().cloned()),
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::Process(menu) => menu.items.len(),
            Self::Inventory(choices) => choices.len(),
        }
    }

    fn entry(&self, model: &ViewModel, at: usize) -> Option<Entry> {
        match self {
            Self::Process(menu) => {
                let current = model.process_menu.as_ref()?;
                let old = menu.items.get(at)?;
                let mut item = current.item(old.action)?.clone();
                if item.availability.allows_request() && !menu.can_invoke(current, item.action) {
                    item.availability =
                        ProcessActionAvailability::Capability(FailureKind::IdentityChanged);
                }
                Some(Entry::Process(item))
            }
            Self::Inventory(choices) => choices.get(at).cloned().map(Entry::Inventory),
        }
    }
}

#[derive(Clone)]
enum Entry {
    Process(ProcessActionItem),
    Inventory(InventoryChoice),
}

impl Entry {
    fn label(&self) -> &str {
        match self {
            Self::Process(item) => &item.label,
            Self::Inventory(item) => item.label(),
        }
    }

    fn denial(&self) -> Option<&'static str> {
        match self {
            Self::Process(item) if !item.availability.allows_request() => item.availability.label(),
            _ => None,
        }
    }

    fn request(self, target: &Target, session: &mut Session) -> Option<ProcessCopy> {
        match (self, target) {
            (Self::Process(item), Target::Process(menu)) => {
                if let ProcessActionOutcome::Copy(copy) =
                    session.run_process_action(menu, item.action)
                {
                    return Some(copy);
                }
            }
            (Self::Inventory(item), Target::Inventory(_)) => item.invoke(session),
            _ => {}
        }
        None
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

    /// Open the same action review at the first permitted signal entry.
    pub(super) fn open_signals(model: &ViewModel, frame: &Frame, grid: Grid) -> Option<Self> {
        let target = Target::open(model)?;
        let at = match &target {
            Target::Process(menu) => menu
                .items
                .iter()
                .position(|item| matches!(item.action, ProcessAction::Signal(_)))?,
            Target::Inventory(_) => return None,
        };
        let menu = Self {
            target,
            at,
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
            (Entry::Inventory(old), Some(Entry::Inventory(new))) => old == new,
            _ => false,
        };
        if allowed && let Some(action) = live {
            controls.menu.set(None);
            controls.offset.set(0);
            let mut copy = None;
            controls.apply(|session| copy = action.request(&self.target, session));
            if let Some(copy) = copy {
                let root = controls.clone();
                controls.task(async move {
                    let requested = crate::clipboard::request(copy.text().to_owned()).await;
                    let status = if requested {
                        ProcessCopyStatus::Requested
                    } else {
                        ProcessCopyStatus::Failed
                    };
                    root.apply(|session| session.finish_process_copy(&copy, status));
                });
            }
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
            Entry::Inventory(item) => inventory_action_button(
                "nsh-terminal-inventory-action",
                move || item.clone(),
                move |_| caption.clone(),
                move |_| press(),
            )
            .h(height)
            .into_element(),
        }
    })
}
