//! Canonical page navigation metadata for renderer adapters.
//!
//! The application owns page routing and command behavior. This module owns
//! the stable presentation relationship between those routes and semantic
//! icons/message keys; each renderer decides how to draw or localize it.

use taskmanager_application::{AppPage, CommandBinding, CommandId, KeyChord, default_bindings};

use crate::{IconId, MessageKey, descriptor};

/// Presentation direction of the product navigation, independent of toolkit and routing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum NavOrientation {
    #[default]
    Horizontal,
    Vertical,
}
impl NavOrientation {
    #[must_use]
    pub const fn toggled(self) -> Self {
        match self {
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::Horizontal,
        }
    }
}

/// One shared application-shell page entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageDescriptor {
    pub page: AppPage,
    pub command: CommandId,
    pub icon: IconId,
    pub label: MessageKey,
    pub description: MessageKey,
}

/// A top-level entry that opens a frontend-owned surface instead of selecting
/// an [`AppPage`] route. Descriptors are shared so hosts agree on the label,
/// icon, command and shortcut; only hosts that own the surface mount a button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceEntry {
    Containers,
    Health,
}

impl SurfaceEntry {
    /// Every shared surface entry in canonical top-level order.
    pub const ALL: [Self; 2] = [Self::Containers, Self::Health];
}

/// Presentation descriptor for one frontend-owned top-level surface entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurfaceEntryDescriptor {
    pub entry: SurfaceEntry,
    pub command: CommandId,
    pub icon: IconId,
    pub label: MessageKey,
    pub description: MessageKey,
}

impl SurfaceEntryDescriptor {
    /// Build the complete semantic descriptor for one surface entry.
    #[must_use]
    pub const fn for_entry(entry: SurfaceEntry) -> Self {
        let (command, icon) = match entry {
            SurfaceEntry::Containers => (CommandId::ShowContainers, IconId::Docker),
            SurfaceEntry::Health => (CommandId::ShowHealth, IconId::Health),
        };
        let presentation = descriptor(command);
        Self {
            entry,
            command,
            icon,
            label: presentation.label,
            description: presentation.description,
        }
    }

    /// Stable host test identifier for the entry's navigation control.
    #[must_use]
    pub const fn test_id(self) -> &'static str {
        match self.entry {
            SurfaceEntry::Containers => "nav.tab.containers",
            SurfaceEntry::Health => "nav.health.title",
        }
    }
}

impl PageDescriptor {
    /// Build the complete semantic descriptor for one application page.
    #[must_use]
    pub const fn for_page(page: AppPage) -> Self {
        let (command, icon) = match page {
            AppPage::Performance => (CommandId::ShowPerformance, IconId::Performance),
            AppPage::Applications => (CommandId::ShowApplications, IconId::Applications),
            AppPage::Services => (CommandId::ShowServices, IconId::Services),
            AppPage::System => (CommandId::ShowSystem, IconId::System),
            AppPage::Startup => (CommandId::ShowStartup, IconId::Startup),
            AppPage::Users => (CommandId::ShowUsers, IconId::Users),
            AppPage::AppHistory => (CommandId::ShowAppHistory, IconId::History),
        };
        let presentation = descriptor(command);
        Self {
            page,
            command,
            icon,
            label: presentation.label,
            description: presentation.description,
        }
    }
}

/// Resolve one page without making renderers duplicate the route table.
#[must_use]
pub const fn page_descriptor(page: AppPage) -> PageDescriptor {
    PageDescriptor::for_page(page)
}

/// All shared application pages in the application-owned canonical order.
#[must_use]
pub fn page_descriptors() -> [PageDescriptor; 7] {
    AppPage::ALL.map(PageDescriptor::for_page)
}

/// Find the default shortcut belonging to one shared command.
#[must_use]
pub fn command_shortcut(command: CommandId) -> Option<CommandBinding> {
    default_bindings()
        .iter()
        .copied()
        .find(|binding| binding.command == command)
}

/// Extract only the typed chord when a frontend does not need the scope.
#[must_use]
pub fn command_key_chord(command: CommandId) -> Option<KeyChord> {
    command_shortcut(command).map(|binding| binding.chord)
}

/// Find the default shortcut belonging to a shared page command.
#[must_use]
pub fn page_shortcut(page: AppPage) -> Option<CommandBinding> {
    command_shortcut(page_descriptor(page).command)
}

/// Extract only the typed chord when a frontend does not need the scope.
#[must_use]
pub fn page_key_chord(page: AppPage) -> Option<KeyChord> {
    command_key_chord(page_descriptor(page).command)
}

/// Resolve one surface entry without making renderers duplicate the table.
#[must_use]
pub const fn surface_entry_descriptor(entry: SurfaceEntry) -> SurfaceEntryDescriptor {
    SurfaceEntryDescriptor::for_entry(entry)
}

/// All shared surface entries in canonical top-level order.
#[must_use]
pub fn surface_entry_descriptors() -> [SurfaceEntryDescriptor; 2] {
    SurfaceEntry::ALL.map(SurfaceEntryDescriptor::for_entry)
}

/// Find the default shortcut belonging to a surface entry command.
#[must_use]
pub fn surface_entry_shortcut(entry: SurfaceEntry) -> Option<CommandBinding> {
    command_shortcut(surface_entry_descriptor(entry).command)
}

/// Extract only the typed chord for a surface entry command.
#[must_use]
pub fn surface_entry_key_chord(entry: SurfaceEntry) -> Option<KeyChord> {
    surface_entry_shortcut(entry).map(|binding| binding.chord)
}

#[cfg(test)]
#[path = "../tests/headless/ui_navigation.rs"]
mod tests;
