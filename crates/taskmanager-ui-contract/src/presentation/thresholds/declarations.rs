//! The per-shape declaration tables: one row per axis per frontend, each
//! divergent or absent row carrying its architecture driver.
//!
//! The tables ARE the authority for the numbers; the resolvers in the parent
//! module read them, and [`super::layout_threshold_findings`] proves they are
//! exhaustive, unique and reason-bearing.

use crate::keybindings::FrontendShape;
use crate::presentation::thresholds::{
    AxisDecision, LayoutAxis, LayoutThresholdDeclaration, LayoutThresholdEntry,
};

const fn entry(axis: LayoutAxis, decision: AxisDecision) -> LayoutThresholdEntry {
    LayoutThresholdEntry { axis, decision }
}

const TUI_ENTRIES: &[LayoutThresholdEntry] = &[
    entry(
        LayoutAxis::ConstrainedContentHeight,
        AxisDecision::Absent {
            reason: "the terminal shape budgets in character cells: ratatui reports the area in \
                     rows and columns, so a logical-pixel band has no meaning (ADR-054)",
        },
    ),
    entry(
        LayoutAxis::GenerousContentHeight,
        AxisDecision::Absent {
            reason: "vertical capacity is the terminal row count, folded by the cell-grid \
                     scaffold rather than a px band",
        },
    ),
    entry(
        LayoutAxis::ChartsRungContentHeight,
        AxisDecision::Absent {
            reason: "the chart inventory folds by available terminal rows, not a px height",
        },
    ),
    entry(
        LayoutAxis::StackedDetailsMinHeight,
        AxisDecision::Absent {
            reason: "the terminal shape has no stacked statistics rail",
        },
    ),
    entry(
        LayoutAxis::RootChromeSingleRowWidth,
        AxisDecision::Absent {
            reason: "the header line and footer always occupy one terminal row each; chrome \
                     wrapping is a cell-grid decision",
        },
    ),
    entry(
        LayoutAxis::PerformanceStatsMinWidth,
        AxisDecision::Absent {
            reason: "no pinned statistics column exists in the terminal shape",
        },
    ),
    entry(
        LayoutAxis::PerformanceStatsMaxWidth,
        AxisDecision::Absent {
            reason: "no pinned statistics column exists in the terminal shape",
        },
    ),
    entry(
        LayoutAxis::PerformanceSidebarMinWidth,
        AxisDecision::Absent {
            reason: "device navigation is a selector sheet, not a rail beside the detail",
        },
    ),
    entry(
        LayoutAxis::SidebarPreferenceWidth,
        AxisDecision::Absent {
            reason: "the terminal shape persists no device-rail width preference",
        },
    ),
    entry(
        LayoutAxis::NavigationHorizontalInset,
        AxisDecision::Absent {
            reason: "the header line occupies full-width terminal rows; there is no rail inset",
        },
    ),
    entry(
        LayoutAxis::MinimumWindowWidth,
        AxisDecision::Absent {
            reason: "the terminal emulator owns the viewport; TaskForest never sets a window \
                     minimum",
        },
    ),
    entry(
        LayoutAxis::MinimumWindowHeight,
        AxisDecision::Absent {
            reason: "the terminal emulator owns the viewport; TaskForest never sets a window \
                     minimum",
        },
    ),
    entry(
        LayoutAxis::VerticalChromeReserve,
        AxisDecision::Absent {
            reason: "header, tabs and footer are subtracted as terminal rows by the scaffold",
        },
    ),
    entry(
        LayoutAxis::HorizontalChromeReserve,
        AxisDecision::Absent {
            reason: "the scaffold splits the pane rectangle directly; no px reserve is measured",
        },
    ),
];

/// Every shape's declaration. This table IS the authority: a frontend reads its
/// bands here and never restates a number.
///
/// NSH (ADR-065) renders through its GPUI host, so it spends the host frame
/// budget: the reference baseline on every shared axis, and the same three
/// measured-chrome absences the host declares.
const NSH_ENTRIES: &[LayoutThresholdEntry] = &[
    entry(LayoutAxis::ConstrainedContentHeight, AxisDecision::Shared),
    entry(LayoutAxis::GenerousContentHeight, AxisDecision::Shared),
    entry(LayoutAxis::ChartsRungContentHeight, AxisDecision::Shared),
    entry(LayoutAxis::StackedDetailsMinHeight, AxisDecision::Shared),
    entry(
        LayoutAxis::RootChromeSingleRowWidth,
        AxisDecision::Absent {
            reason: "the NSH root renders through its GPUI host, whose measured \
                     titlebar/alert/navigation composition decides the chrome row, \
                     so no width threshold decides it",
        },
    ),
    entry(LayoutAxis::PerformanceStatsMinWidth, AxisDecision::Shared),
    entry(LayoutAxis::PerformanceStatsMaxWidth, AxisDecision::Shared),
    entry(LayoutAxis::PerformanceSidebarMinWidth, AxisDecision::Shared),
    entry(LayoutAxis::SidebarPreferenceWidth, AxisDecision::Shared),
    entry(LayoutAxis::NavigationHorizontalInset, AxisDecision::Shared),
    entry(LayoutAxis::MinimumWindowWidth, AxisDecision::Shared),
    entry(LayoutAxis::MinimumWindowHeight, AxisDecision::Shared),
    entry(
        LayoutAxis::VerticalChromeReserve,
        AxisDecision::Absent {
            reason: "the GPUI host frame budget subtracts the real titlebar, alert \
                     and horizontal navigation heights per frame; a constant \
                     reserve would double-count them",
        },
    ),
    entry(
        LayoutAxis::HorizontalChromeReserve,
        AxisDecision::Absent {
            reason: "the GPUI host frame budget subtracts the real navigation rail \
                     width plus its measured inset",
        },
    ),
];

/// NSH is the desktop reference shape (ADR-066); TUI answers every axis
/// explicitly even where it spends no budget, because a silent omission is
/// drift.
pub const DECLARATIONS: &[LayoutThresholdDeclaration<'static>] = &[
    LayoutThresholdDeclaration {
        frontend: FrontendShape::Nsh,
        entries: NSH_ENTRIES,
    },
    LayoutThresholdDeclaration {
        frontend: FrontendShape::Tui,
        entries: TUI_ENTRIES,
    },
];
