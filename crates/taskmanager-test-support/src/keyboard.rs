//! Toolkit-neutral keyboard/focus parity vocabulary for cross-frontend tests.
//!
//! The four product frontends drive different toolkits, so a cross-frontend
//! keyboard test cannot compare pixels or toolkit handles. What it *can*
//! compare is the semantic landing of a key sequence: which control owns the
//! keyboard, which process row is selected, which frozen identity a
//! confirmation gate holds, and which identity a confirmed action submits.
//! This module owns that vocabulary once so each frontend's test maps its own
//! real state into the same facts instead of inventing a fourth spelling.
//!
//! It also carries the one owner-declared focus difference: the terminal
//! frontend paints no pointer/keyboard modality ring (its cursor row is the
//! only focus indicator), registered by the audit as
//! `AcceptedDifference[F]`. Tests record that difference explicitly through
//! [`FocusPolicy::difference`]; they never flatten it into the desktop rule.

use taskforest_core::core::process::ProcessItem;

/// One key press in a portable keyboard script.
///
/// The variants are the chords every frontend is expected to answer for
/// list/dialog navigation. Frontend adapters translate a `TestKey` into their
/// toolkit's native event; the script itself stays toolkit-free.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TestKey {
    Tab,
    ShiftTab,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Home,
    End,
    Enter,
    Space,
    Escape,
    Delete,
}

impl TestKey {
    /// The full portable navigation script, in the order the parity test
    /// replays it: forward/backward focus traversal, list motion, jumps,
    /// activation, and dismissal.
    pub const NAVIGATION: [Self; 12] = [
        Self::Tab,
        Self::ShiftTab,
        Self::ArrowUp,
        Self::ArrowDown,
        Self::ArrowLeft,
        Self::ArrowRight,
        Self::Home,
        Self::End,
        Self::Enter,
        Self::Space,
        Self::Escape,
        Self::Delete,
    ];

    /// The destructive flow's extra keys: arm the gate and confirm it.
    pub const DESTRUCTIVE: [Self; 2] = [Self::Delete, Self::Enter];

    /// The destructive flow's cancel branch: arm the gate and dismiss it
    /// without submitting anything.
    pub const CANCEL: [Self; 2] = [Self::Delete, Self::Escape];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Tab => "Tab",
            Self::ShiftTab => "Shift+Tab",
            Self::ArrowUp => "ArrowUp",
            Self::ArrowDown => "ArrowDown",
            Self::ArrowLeft => "ArrowLeft",
            Self::ArrowRight => "ArrowRight",
            Self::Home => "Home",
            Self::End => "End",
            Self::Enter => "Enter",
            Self::Space => "Space",
            Self::Escape => "Escape",
            Self::Delete => "Delete",
        }
    }
}

/// Semantic keyboard owner. Frontends map their native focus/handle state into
/// these stops, so assertions compare control *identity*, never coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FocusStop {
    ProcessTable,
    ProcessDetails,
    ProcessProperties,
    ConfirmationConfirm,
    ConfirmationCancel,
    SearchField,
    /// A desktop modal scope that holds focus without naming a control.
    ModalScope,
}

impl FocusStop {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ProcessTable => "process-table",
            Self::ProcessDetails => "process-details",
            Self::ProcessProperties => "process-properties",
            Self::ConfirmationConfirm => "confirmation-confirm",
            Self::ConfirmationCancel => "confirmation-cancel",
            Self::SearchField => "search-field",
            Self::ModalScope => "modal-scope",
        }
    }
}

/// How a frontend paints the keyboard focus indication.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusIndicator {
    /// A modality-gated outset ring (desktop frontends).
    ModalityRing,
    /// The cursor row is the only focus indicator (terminal frontend).
    CursorRow,
}

/// One frontend's declared focus-visible policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FocusPolicy {
    pub frontend: &'static str,
    pub indicator: FocusIndicator,
    /// The owner-registered difference, when this frontend intentionally does
    /// not follow the desktop modality-ring rule.
    pub difference: Option<&'static str>,
}

impl FocusPolicy {
    pub const GPUI: Self = Self {
        frontend: "gpui",
        indicator: FocusIndicator::ModalityRing,
        difference: None,
    };
    pub const ICED: Self = Self {
        frontend: "iced",
        indicator: FocusIndicator::ModalityRing,
        difference: None,
    };
    pub const BEVY: Self = Self {
        frontend: "bevy",
        indicator: FocusIndicator::ModalityRing,
        difference: None,
    };
    pub const TUI: Self = Self {
        frontend: "tui",
        indicator: FocusIndicator::CursorRow,
        difference: Some(
            "AcceptedDifference[F]: the cursor row is the only focus indicator; \
             there is no pointer/keyboard modality ring",
        ),
    };

    /// Whether this frontend paints a keyboard-modality focus ring.
    #[must_use]
    pub const fn paints_modality_ring(self) -> bool {
        matches!(self.indicator, FocusIndicator::ModalityRing)
    }

    /// The registered difference, if this frontend diverges from the desktop
    /// modality-ring rule on purpose.
    #[must_use]
    pub const fn difference(self) -> Option<&'static str> {
        self.difference
    }
}

/// One ordered keyboard script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyboardScript {
    keys: Vec<TestKey>,
}

impl KeyboardScript {
    #[must_use]
    pub fn new(keys: &[TestKey]) -> Self {
        Self {
            keys: keys.to_vec(),
        }
    }

    #[must_use]
    pub fn keys(&self) -> &[TestKey] {
        &self.keys
    }
}

/// The ordered semantic stops a frontend reached while replaying a script.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FocusTrail {
    stops: Vec<FocusStop>,
}

impl FocusTrail {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&mut self, stop: FocusStop) {
        if self.stops.last() != Some(&stop) {
            self.stops.push(stop);
        }
    }

    #[must_use]
    pub fn stops(&self) -> &[FocusStop] {
        &self.stops
    }

    /// Whether the trail begins at `first`, alternates exactly as `cycle`
    /// says, and ends where the final key left it.
    #[must_use]
    pub fn matches_cycle(&self, cycle: &[FocusStop]) -> bool {
        !cycle.is_empty()
            && self.stops.first() == cycle.first()
            && self.stops.last() == cycle.last()
            && self.stops.iter().all(|stop| cycle.contains(stop))
    }
}

/// Cross-frontend comparable facts of one process-control flow replay.
///
/// `focus` is per-frontend (its vocabulary differs), so equivalence compares
/// only the identity facts: the selected row, the row whose details opened,
/// the identity a gate froze, and the identity a confirmation submitted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProcessFlowFacts {
    pub cursor_pid: Option<u32>,
    pub details_pid: Option<u32>,
    pub gate_pid: Option<u32>,
    pub submitted_pid: Option<u32>,
    pub focus: Option<FocusStop>,
}

impl ProcessFlowFacts {
    /// The comparable identity tuple (everything except the per-frontend
    /// focus stop).
    #[must_use]
    pub const fn identities(&self) -> (Option<u32>, Option<u32>, Option<u32>, Option<u32>) {
        (
            self.cursor_pid,
            self.details_pid,
            self.gate_pid,
            self.submitted_pid,
        )
    }

    /// Compare two frontends' flows by semantic identity. A mismatch names the
    /// first differing fact so a failing test is actionable.
    pub fn same_identities(&self, other: &Self) -> Result<(), String> {
        let fields = [
            ("cursor_pid", self.cursor_pid, other.cursor_pid),
            ("details_pid", self.details_pid, other.details_pid),
            ("gate_pid", self.gate_pid, other.gate_pid),
            ("submitted_pid", self.submitted_pid, other.submitted_pid),
        ];
        for (name, left, right) in fields {
            if left != right {
                return Err(format!("{name} differs: {left:?} != {right:?}"));
            }
        }
        Ok(())
    }
}

/// The canonical fixture identities every frontend's flow test seeds.
///
/// One authority for the pid pair means a frontend cannot accidentally prove
/// the flow against different rows than its peers.
pub const FLOW_PIDS: [u32; 2] = [100, 200];

/// Where `Home` lands, by cursor model.
///
/// The desktop frontends move the shared selection over *selectable* rows, so
/// `Home` lands on the first real process. The terminal cursor indexes the
/// rendered row list, whose first row is the structural category header; the
/// header carries no process identity, so the terminal honestly reports no
/// selected process there. This is a registered consequence of the terminal's
/// cursor-row focus model (`AcceptedDifference[F]`), not a defect: both ends
/// land on the first row of their own projection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeLanding {
    FirstSelectableProcess,
    FirstRenderedRow,
}

impl HomeLanding {
    /// The pid `Home` is expected to leave selected for a two-process fixture
    /// whose first rendered row is a category header.
    #[must_use]
    pub const fn expected_pid(self) -> Option<u32> {
        match self {
            Self::FirstSelectableProcess => Some(FLOW_PIDS[0]),
            Self::FirstRenderedRow => None,
        }
    }

    #[must_use]
    pub const fn difference(self) -> Option<&'static str> {
        match self {
            Self::FirstSelectableProcess => None,
            Self::FirstRenderedRow => Some(
                "AcceptedDifference[F]: the terminal cursor indexes rendered rows, so Home \
                 lands on the structural category header and selects no process",
            ),
        }
    }
}

/// The fixture start token for one canonical flow pid, derived exactly like
/// [`fixture_start_token`](crate::fixture_start_token) so identities agree.
#[must_use]
pub const fn flow_start_token(pid: u32) -> u64 {
    crate::fixture_start_token(pid)
}

/// The canonical two-row process fixture every frontend replays the flow on.
///
/// Each row carries an authoritative provider-native start token, so the
/// shared gate can freeze a real identity and the destructive flow can reach
/// the confirmation state instead of failing closed on an anonymous row.
#[must_use]
pub fn flow_processes() -> Vec<ProcessItem> {
    FLOW_PIDS
        .into_iter()
        .map(|pid| {
            crate::ProcessItemFixtureBuilder::new()
                .pid(pid)
                .parent_pid(None)
                .name(format!("flow-worker-{pid}"))
                .status("S".to_owned())
                .build()
        })
        .collect()
}
