//! Flat inventory selection. A filtered position is display geometry, never
//! authority for a control or a service log. Clicks validate the exact old
//! generation; an accepted selection follows a unique owner ID on refresh.

pub(super) mod actions;
mod columns;

pub use actions::{InventoryAction, InventoryActionItem, InventoryControlBlock, InventoryControls};
pub use columns::{InventoryColumn, InventoryFacts};

use taskforest_core::core::services::{ServiceAction, ServiceItem};
use taskforest_core::core::session::SessionItem;
use taskforest_core::core::startup::StartupEntry;
use taskmanager_application::{AppAction, AppPage, PendingConfirmation};
use taskmanager_shell::{
    InventoryProjectionGeneration, InventoryRowDomain, InventoryRowId, PAGE_STEP,
    StartupStatusFilter,
};

use super::{
    ListRow, LocalBar, MAX_ROWS, PageKind, ProcessPage, ServiceFilter, Session, projections,
    service_details, startup,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ListSelection {
    /// Non-inventory surfaces (history and the performance auxiliary list).
    Position(usize),
    /// An anonymous legacy row is navigable but never actionable.
    ReadOnly(usize, InventoryProjectionGeneration),
    Bound(InventoryRowId),
    Lost,
}

/// The shell's sorted, query- and status-filtered order. Never format more
/// than one page, even when navigating the final entry of a long inventory.
enum Order<'a> {
    Services(Vec<&'a ServiceItem>),
    Startup(Vec<&'a StartupEntry>),
    Sessions(Vec<&'a SessionItem>),
}

impl Order<'_> {
    fn len(&self) -> usize {
        match self {
            Self::Services(rows) => rows.len(),
            Self::Startup(rows) => rows.len(),
            Self::Sessions(rows) => rows.len(),
        }
    }

    fn id_at(&self, at: usize) -> Option<InventoryRowId> {
        match self {
            Self::Services(rows) => InventoryRowId::from_service(rows.get(at)?),
            Self::Startup(rows) => InventoryRowId::from_startup(rows.get(at)?),
            Self::Sessions(rows) => InventoryRowId::from_session(rows.get(at)?),
        }
    }

    fn find(&self, id: &InventoryRowId) -> Option<usize> {
        match (self, id) {
            (Self::Services(rows), InventoryRowId::Service(id)) => {
                rows.iter().position(|service| &service.id == id)
            }
            (Self::Startup(rows), InventoryRowId::Startup(id)) => {
                rows.iter().position(|entry| &entry.id == id)
            }
            (Self::Sessions(rows), InventoryRowId::Session(id)) => rows
                .iter()
                .position(|session| session.identity().as_ref() == Some(id)),
            _ => None,
        }
    }
}

impl Session {
    /// The shared Shell coalesces one follow-up per inventory after a
    /// correlated completion, even while periodic telemetry is paused.
    pub(super) fn drain_inventory_refreshes(&mut self) {
        let Some(platform) = self.platform.as_mut().filter(|_| !self.demo) else {
            return;
        };
        for effect in [
            self.shell.take_process_refresh_request(),
            self.shell.take_service_refresh_request(),
            self.shell.take_startup_refresh_request(),
            self.shell.take_session_refresh_request(),
        ]
        .into_iter()
        .flatten()
        {
            self.shell.queue_control_refresh(platform, effect);
        }
    }

    /// Set the Services status filter (frontend-local state, GPUI parity).
    pub fn set_service_filter(&mut self, filter: ServiceFilter) {
        if !self.confirmation_active() && self.service_filter != filter {
            self.service_filter = filter;
            if self.shell.page() == AppPage::Services {
                self.reset_list_cursor();
            }
        }
    }

    /// Set the Startup status filter (frontend-local state, GPUI parity).
    pub fn set_startup_filter(&mut self, filter: StartupStatusFilter) {
        if !self.confirmation_active() && self.startup_filter != filter {
            self.startup_filter = filter;
            if self.shell.page() == AppPage::Startup {
                self.reset_list_cursor();
            }
        }
    }

    fn inventory_domain(&self) -> Option<InventoryRowDomain> {
        match self.shell.page() {
            AppPage::Services => Some(InventoryRowDomain::Services),
            AppPage::Startup => Some(InventoryRowDomain::Startup),
            AppPage::Users => Some(InventoryRowDomain::Sessions),
            _ => None,
        }
    }

    fn inventory_order(&self, domain: InventoryRowDomain) -> Order<'_> {
        match domain {
            InventoryRowDomain::Services => Order::Services(service_details::filtered_services(
                self.shell.visible_services(),
                self.service_filter,
            )),
            InventoryRowDomain::Startup => Order::Startup(startup::filtered_startup_entries(
                &self.shell,
                self.startup_filter,
                &self.startup_query,
            )),
            InventoryRowDomain::Sessions => Order::Sessions(self.shell.sorted_sessions()),
        }
    }

    /// Derive the window from the selected ID. Sorting or a data refresh
    /// can therefore carry a marker across a boundary in either direction.
    fn position(&self, order: &Order<'_>) -> Option<usize> {
        match &self.list_selection {
            ListSelection::Bound(id) => {
                self.shell.reconcile_inventory_row_identity(id)?;
                order.find(id)
            }
            ListSelection::ReadOnly(index, generation) => (*generation
                == self
                    .shell
                    .inventory_projection_generation(self.inventory_domain()?)
                && *index < order.len()
                && order.id_at(*index).is_none())
            .then_some(*index),
            ListSelection::Lost | ListSelection::Position(_) => None,
        }
    }

    pub(super) fn list_geometry(&self) -> (ProcessPage, usize) {
        let Some(domain) = self.inventory_domain() else {
            let cursor = match self.list_selection {
                ListSelection::Position(index) => index,
                _ => usize::MAX,
            };
            return (ProcessPage::default(), cursor);
        };
        let order = self.inventory_order(domain);
        let position = self.position(&order);
        let page = ProcessPage {
            start: position.unwrap_or_default() / MAX_ROWS * MAX_ROWS,
            total: order.len(),
            selected_count: usize::from(position.is_some()),
        };
        (
            page,
            position.map_or(usize::MAX, |index| index - page.start),
        )
    }

    /// Current page-local cursor, or no marker after a lost selection.
    #[must_use]
    pub fn list_cursor(&self) -> usize {
        self.list_geometry().1
    }

    fn selection_for(
        &self,
        domain: InventoryRowDomain,
        order: &Order<'_>,
        at: usize,
    ) -> Option<ListSelection> {
        if at >= order.len() {
            return None;
        }
        if let Some(id) = order.id_at(at) {
            self.shell.reconcile_inventory_row_identity(&id)?;
            Some(ListSelection::Bound(id))
        } else {
            Some(ListSelection::ReadOnly(
                at,
                self.shell.inventory_projection_generation(domain),
            ))
        }
    }

    fn set_list_selection(&mut self, selection: ListSelection) {
        if self.local_bar == LocalBar::ServiceDetails && self.list_selection != selection {
            self.close_service_details();
        }
        self.list_selection = selection;
    }

    /// Validate an event against the exact frame that supplied its geometry.
    /// Matching an index or display name alone never selects an inventory row.
    #[must_use]
    pub fn select_list_item(&mut self, page: PageKind, index: usize, row: &ListRow) -> bool {
        if self.confirmation_active() || self.failed.is_some() {
            return false;
        }
        let selection = match (page, self.shell.page()) {
            (PageKind::Services, AppPage::Services)
            | (PageKind::Startup, AppPage::Startup)
            | (PageKind::Users, AppPage::Users) => {
                let Some(domain) = self.inventory_domain() else {
                    return false;
                };
                let order = self.inventory_order(domain);
                let start = self.position(&order).unwrap_or_default() / MAX_ROWS * MAX_ROWS;
                let at = start.saturating_add(index);
                if index >= MAX_ROWS || at >= order.len() {
                    return false;
                }
                let id = order.id_at(at);
                if row.anchor.as_ref().map(|anchor| anchor.id()) != id.as_ref() {
                    return false;
                }
                if let Some(anchor) = &row.anchor {
                    if self.shell.resolve_inventory_row_anchor(anchor).is_none() {
                        return false;
                    }
                    ListSelection::Bound(anchor.id().clone())
                } else {
                    // An anonymous row can move the marker, never arm a control.
                    ListSelection::ReadOnly(at, self.shell.inventory_projection_generation(domain))
                }
            }
            (PageKind::Performance, AppPage::Performance) => {
                let Some(snapshot) = self.shell.projection().snapshot.as_ref() else {
                    return false;
                };
                let disks = projections::disk_rows_data(&snapshot.disks);
                let devices = projections::device_rows(snapshot);
                if disks.iter().chain(&devices).nth(index) != Some(row) {
                    return false;
                }
                ListSelection::Position(index)
            }
            _ => return false,
        };
        self.set_list_selection(selection);
        true
    }

    /// Synchronous page-local navigation; delayed hits use select_list_item.
    pub fn select_list_row(&mut self, index: usize) {
        if self.confirmation_active() {
            return;
        }
        let selection = match self.inventory_domain() {
            Some(domain) => {
                let order = self.inventory_order(domain);
                let start = self.position(&order).unwrap_or_default() / MAX_ROWS * MAX_ROWS;
                if index >= MAX_ROWS {
                    ListSelection::Lost
                } else {
                    self.selection_for(domain, &order, start.saturating_add(index))
                        .unwrap_or(ListSelection::Lost)
                }
            }
            None => ListSelection::Position(index),
        };
        self.set_list_selection(selection);
    }

    pub(super) fn reset_list_cursor(&mut self) {
        if self.shell.page() != AppPage::Startup {
            self.close_bar(LocalBar::StartupBoot);
        }
        if self.local_bar == LocalBar::ServiceDetails {
            self.close_service_details();
        }
        if self.inventory_domain().is_some() {
            self.navigate_inventory("Home", 1);
        } else {
            self.select_list_row(0);
        }
    }

    pub(super) fn move_inventory_cursor(&mut self, key: &str) {
        self.navigate_inventory(key, PAGE_STEP);
    }

    /// Navigate across the full filtered inventory. The terminal supplies
    /// its visible line budget; desktop page buttons can pass MAX_ROWS.
    pub fn navigate_inventory(&mut self, key: &str, step: usize) {
        let Some(domain) = self.inventory_domain() else {
            return;
        };
        if self.confirmation_active() || self.failed.is_some() {
            return;
        }
        let order = self.inventory_order(domain);
        let Some(last) = order.len().checked_sub(1) else {
            self.set_list_selection(ListSelection::Lost);
            return;
        };
        let current = self.position(&order);
        let index = match key {
            "End" => last,
            "Home" => 0,
            "ArrowDown" => current.map_or(0, |i| i.saturating_add(1).min(last)),
            "ArrowUp" => current.map_or(0, |i| i.saturating_sub(1)),
            "PageDown" => current.map_or(0, |i| i.saturating_add(step.max(1)).min(last)),
            "PageUp" => current.map_or(0, |i| i.saturating_sub(step.max(1))),
            _ => return,
        };
        let selection = self
            .selection_for(domain, &order, index)
            .unwrap_or(ListSelection::Lost);
        self.set_list_selection(selection);
    }

    /// Missing or ambiguous selections must not be revived by a later tick.
    pub(super) fn reconcile_list_selection(&mut self) {
        if !matches!(
            self.list_selection,
            ListSelection::Position(_) | ListSelection::Lost
        ) && self.list_cursor() == usize::MAX
        {
            self.set_list_selection(ListSelection::Lost);
        }
    }

    /// Only a visible, unique selection can authorize a control. Return
    /// the shell's canonical index, NOT its filtered display position.
    fn selected_source_index(&self, domain: InventoryRowDomain) -> Option<usize> {
        let ListSelection::Bound(id) = &self.list_selection else {
            return None;
        };
        if id.domain() != domain || self.inventory_domain()? != domain {
            return None;
        }
        let index = self.shell.reconcile_inventory_row_identity(id)?;
        self.inventory_order(domain).find(id)?;
        Some(index)
    }

    pub(super) fn selected_service(&self) -> Option<&ServiceItem> {
        let index = self.selected_source_index(InventoryRowDomain::Services)?;
        self.shell.sorted_service_at(index)
    }

    /// Never copy or export another target's stale log stream.
    pub(super) fn selected_log_service(&self) -> Option<&ServiceItem> {
        let service = self.selected_service()?;
        let stream = self.shell.service_log.as_ref()?;
        (stream.service_id() == Some(&service.id)).then_some(service)
    }

    /// Arm the gated action for the selected service, never its old neighbor.
    pub fn request_service_control(&mut self, action: ServiceAction) {
        if self.confirmation_active()
            || !Self::supports_service_action(action)
            || self.service_control_failure().is_some()
        {
            return;
        }
        let Some(service) = self.selected_service().cloned() else {
            return;
        };
        if self.shell.select_service_control(&service, action) {
            self.act(AppAction::RequestServiceControl);
        }
    }

    /// The shell already revalidates session incarnations on confirm.
    /// Protect service and startup requests too, including startup policy,
    /// locator, executable and enabled-state changes under an unchanged ID.
    pub(super) fn inventory_confirmation_current(&self) -> bool {
        match self.shell.pending_confirmation() {
            Some(PendingConfirmation::ServiceControl(target)) => {
                self.selected_service()
                    .is_some_and(|service| service.id == target.service_id)
                    && self.service_control_failure().is_none()
            }
            Some(PendingConfirmation::StartupControl(request)) => self
                .selected_source_index(InventoryRowDomain::Startup)
                .and_then(|index| self.shell.sorted_startup_entry_at(index))
                .is_some_and(|entry| {
                    entry == &request.entry && self.startup_write_block(entry).is_none()
                }),
            Some(PendingConfirmation::SessionControl(intent)) => self
                .selected_source_index(InventoryRowDomain::Sessions)
                .and_then(|index| self.shell.sorted_session_at(index))
                .is_some_and(|row| {
                    row.identity() == intent.session.identity()
                        && self.session_write_block().is_none()
                }),
            _ => true,
        }
    }
}

#[cfg(test)]
#[path = "../../tests/headless/bridge_inventory_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../tests/headless/bridge_inventory_tables_tests.rs"]
mod table_tests;

#[cfg(test)]
#[path = "../../tests/headless/bridge_service_delivery_tests.rs"]
mod service_delivery_tests;

#[cfg(test)]
#[path = "../../tests/headless/bridge_inventory_receipts_tests.rs"]
mod receipts_tests;
