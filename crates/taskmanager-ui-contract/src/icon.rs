//! Semantic icons. Frontends decide which glyph or asset represents each value.

/// The visual tone a fact's scan anchor wears.
///
/// A device page mixes facts from several families: the processor's own,
/// memory's, storage's, the network's. The tone is a scan aid that lets a
/// reader find one family by color inside a dense reading list. It is
/// deliberately NOT a carrier of meaning on its own — the label beside the
/// anchor still names the fact, and the value still carries the number.
///
/// A frontend maps the tone onto its own palette; the tone itself never
/// names a color, so two frontends stay free to render it their way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FactTone {
    /// The processor's own facts.
    Cpu,
    /// Memory facts.
    Memory,
    /// Storage facts.
    Disk,
    /// Network facts.
    Network,
    /// Graphics facts.
    Gpu,
    /// Process and thread facts.
    Process,
    /// Health, status and battery facts.
    Health,
    /// Driver, governor and other settings facts.
    Settings,
    /// Load, rate and other generic readings.
    Load,
}

/// Stable semantic icon identity, independent of a particular UI toolkit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IconId {
    Cpu,
    Memory,
    Disk,
    Network,
    Gpu,
    Process,
    Service,
    Startup,
    User,
    Health,
    Alert,
    Export,
    Settings,
    Search,
    /// Secondary actions or overflow-menu trigger.
    More,
    NavigateUp,
    NavigateDown,
    Focus,
    Performance,
    Applications,
    Services,
    System,
    Users,
    Refresh,
    EndTask,
    Properties,
    Close,
    Pause,
    Sidebar,
    /// Circled check (status-filter "Active" / "Enabled" pills).
    CircleCheck,
    /// Circled cross (status-filter "Inactive" / "Disabled" pills).
    CircleX,
    /// Triangle alert (status-filter "Failed" pills).
    TriangleAlert,
    /// Per-application usage history (App history page).
    History,
    /// A console terminal (a terminal window carrying a prompt).
    Terminal,
    /// A graphical display server (a monitor).
    Display,
    /// The Docker container runtime (a corrugated container mark).
    Docker,
    /// The Podman container runtime (a pod of container marks).
    Podman,
    /// A read-only resource (a padlock).
    Lock,
    /// A remote session (a session reached over the network).
    Remote,
}

impl IconId {
    /// Every semantic icon in the contract, in stable declaration order.
    ///
    /// Frontend registries and tests iterate this source of truth instead of
    /// carrying drifting hand-written variant lists.
    pub const ALL: [Self; 39] = [
        Self::Cpu,
        Self::Memory,
        Self::Disk,
        Self::Network,
        Self::Gpu,
        Self::Process,
        Self::Service,
        Self::Startup,
        Self::User,
        Self::Health,
        Self::Alert,
        Self::Export,
        Self::Settings,
        Self::Search,
        Self::More,
        Self::NavigateUp,
        Self::NavigateDown,
        Self::Focus,
        Self::Performance,
        Self::Applications,
        Self::Services,
        Self::System,
        Self::Users,
        Self::Refresh,
        Self::EndTask,
        Self::Properties,
        Self::Close,
        Self::Pause,
        Self::Sidebar,
        Self::CircleCheck,
        Self::CircleX,
        Self::TriangleAlert,
        Self::History,
        Self::Terminal,
        Self::Display,
        Self::Docker,
        Self::Podman,
        Self::Lock,
        Self::Remote,
    ];
}

#[cfg(test)]
#[path = "../tests/headless/ui_icon.rs"]
mod tests;
