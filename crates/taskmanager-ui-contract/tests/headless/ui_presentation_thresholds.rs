use crate::FrontendShape;
use crate::presentation::thresholds::{
    AxisDecision, DECLARATIONS, LayoutAxis, LayoutDebtCell, LayoutThresholdDeclaration,
    LayoutThresholdEntry, LayoutThresholdFinding, LayoutThresholdFindingKind,
    UNRECORDED_DEBT_PREFIX, bands, decision, declaration_findings, divergent_axes, effective_band,
    layout_debt_census, layout_threshold_findings, number, optional,
};

/// The debt census at the time this contract was introduced. A new debt cell
/// fails the gate; retiring one requires lowering this baseline in the SAME
/// change that removes it. The equality is a ratchet, not an allowlist.
const DEBT_BASELINE: &[LayoutDebtCell] = &[];

#[test]
fn every_shape_declares_every_axis_exactly_once() {
    let findings: Vec<LayoutThresholdFinding> = layout_threshold_findings();
    assert!(
        findings.is_empty(),
        "threshold registry findings: {findings:?}"
    );
    assert_eq!(DECLARATIONS.len(), FrontendShape::ALL.len());
    for shape in FrontendShape::ALL {
        let declaration = declaration_for(shape);
        assert_eq!(declaration.entries.len(), LayoutAxis::ALL.len());
        for axis in LayoutAxis::ALL {
            assert!(
                decision(shape, axis).is_some(),
                "{} has no answer for {}",
                shape.name(),
                axis.label()
            );
        }
    }
}

#[test]
fn every_divergence_carries_a_reason_and_the_reference_shape_spends_the_baseline() {
    for shape in FrontendShape::ALL {
        for axis in LayoutAxis::ALL {
            let answer = decision(shape, axis).expect("registry is exhaustive");
            match answer {
                AxisDecision::Shared => {
                    assert!(axis.baseline().is_some());
                    assert_eq!(
                        number(shape, axis),
                        axis.baseline().expect("shared band always has a baseline")
                    );
                }
                AxisDecision::Own { value, reason } => {
                    assert!(!reason.trim().is_empty());
                    assert!(
                        value.is_finite() && value >= 0.0,
                        "an inset of zero is a lawful measured band; a negative one is not"
                    );
                    assert_eq!(number(shape, axis), value);
                    assert_eq!(effective_band(shape, axis), Some(value));
                }
                AxisDecision::Absent { reason } => {
                    assert!(!reason.trim().is_empty());
                    assert!(optional(shape, axis).is_none() || axis.baseline().is_some());
                }
            }
        }
    }
    assert_eq!(
        bands(FrontendShape::Nsh).constrained_content_height,
        LayoutAxis::ConstrainedContentHeight
            .baseline()
            .expect("reference shape spends the shared band")
    );
}

#[test]
fn the_two_surface_registry_pins_shared_bands_and_terminal_absences() {
    assert_eq!(
        optional(FrontendShape::Nsh, LayoutAxis::RootChromeSingleRowWidth),
        None,
        "NSH composes its chrome from measured regions instead of spending this band"
    );
    assert_eq!(
        optional(FrontendShape::Tui, LayoutAxis::RootChromeSingleRowWidth),
        None,
        "the terminal shape wraps chrome in terminal rows, not a px band"
    );
    assert_eq!(
        number(FrontendShape::Nsh, LayoutAxis::ConstrainedContentHeight),
        640.0
    );
    assert_eq!(
        number(FrontendShape::Nsh, LayoutAxis::GenerousContentHeight),
        900.0
    );
    assert_eq!(
        number(FrontendShape::Nsh, LayoutAxis::ChartsRungContentHeight),
        520.0
    );
    // The bands the frontends bind into their own `const` lengths. Each value
    // used to be restated as a frontend mirror constant, so the registry row
    // is now the only address — and this is where the number is pinned.
    assert_eq!(
        number(FrontendShape::Nsh, LayoutAxis::PerformanceStatsMinWidth),
        236.0
    );
    assert_eq!(
        number(FrontendShape::Nsh, LayoutAxis::PerformanceStatsMaxWidth),
        280.0
    );
    assert_eq!(
        number(FrontendShape::Nsh, LayoutAxis::NavigationHorizontalInset),
        12.0
    );
    assert_eq!(
        number(FrontendShape::Nsh, LayoutAxis::PerformanceSidebarMinWidth),
        220.0
    );
    assert_eq!(
        optional(FrontendShape::Nsh, LayoutAxis::StackedDetailsMinHeight),
        Some(520.0),
        "NSH spends the reference stacked-details floor"
    );
    for axis in [
        LayoutAxis::StackedDetailsMinHeight,
        LayoutAxis::MinimumWindowWidth,
        LayoutAxis::MinimumWindowHeight,
        LayoutAxis::VerticalChromeReserve,
        LayoutAxis::HorizontalChromeReserve,
    ] {
        assert_eq!(
            optional(FrontendShape::Tui, axis),
            None,
            "TUI must not borrow the desktop budget for {}",
            axis.label()
        );
    }
    let registered = divergent_axes(FrontendShape::Nsh, FrontendShape::Tui);
    assert_eq!(
        registered,
        vec![
            LayoutAxis::StackedDetailsMinHeight,
            LayoutAxis::MinimumWindowWidth,
            LayoutAxis::MinimumWindowHeight,
        ],
        "only the optional desktop budgets diverge between NSH and TUI"
    );
    for axis in [
        LayoutAxis::ConstrainedContentHeight,
        LayoutAxis::GenerousContentHeight,
        LayoutAxis::ChartsRungContentHeight,
        LayoutAxis::PerformanceStatsMinWidth,
        LayoutAxis::PerformanceStatsMaxWidth,
        LayoutAxis::PerformanceSidebarMinWidth,
        LayoutAxis::SidebarPreferenceWidth,
        LayoutAxis::NavigationHorizontalInset,
    ] {
        assert!(
            !registered.contains(&axis),
            "{} must not diverge: both shapes resolve the shared baseline",
            axis.label()
        );
    }
}

#[test]
fn the_debt_census_is_exact_and_never_grows() {
    let live = layout_debt_census();
    assert_eq!(
        live, DEBT_BASELINE,
        "new unexplained divergence or retired debt"
    );
    for cell in &live {
        let answer = decision(cell.frontend, cell.axis).expect("debt cell is declared");
        let reason = answer
            .reason()
            .expect("a debt cell always carries a reason");
        assert!(
            reason.starts_with(UNRECORDED_DEBT_PREFIX),
            "{}:{} is listed as debt but has a recorded driver: {reason}",
            cell.frontend.name(),
            cell.axis.label()
        );
    }
}

#[test]
fn registry_mutations_are_detected_by_the_findings_gate() {
    let nsh = declaration_for(FrontendShape::Nsh);
    let tui = declaration_for(FrontendShape::Tui);

    let without_one_axis: Vec<LayoutThresholdEntry> = tui
        .entries
        .iter()
        .copied()
        .filter(|entry| entry.axis != LayoutAxis::ConstrainedContentHeight)
        .collect();
    let duplicated_axis: Vec<LayoutThresholdEntry> = nsh
        .entries
        .iter()
        .copied()
        .chain(nsh.entries.iter().copied().take(1))
        .collect();
    let empty_reason: Vec<LayoutThresholdEntry> = tui
        .entries
        .iter()
        .map(|entry| LayoutThresholdEntry {
            axis: entry.axis,
            decision: AxisDecision::Absent { reason: "" },
        })
        .collect();
    let redundant_own: Vec<LayoutThresholdEntry> = nsh
        .entries
        .iter()
        .map(|entry| {
            if entry.axis == LayoutAxis::MinimumWindowWidth {
                LayoutThresholdEntry {
                    axis: entry.axis,
                    decision: AxisDecision::Own {
                        value: 720.0,
                        reason: "equal to the baseline, so this is drift bait",
                    },
                }
            } else {
                *entry
            }
        })
        .collect();
    let shared_without_baseline: Vec<LayoutThresholdEntry> = tui
        .entries
        .iter()
        .map(|entry| {
            if entry.axis == LayoutAxis::RootChromeSingleRowWidth {
                LayoutThresholdEntry {
                    axis: entry.axis,
                    decision: AxisDecision::Shared,
                }
            } else {
                *entry
            }
        })
        .collect();

    let duplicate_findings = declaration_findings(&[LayoutThresholdDeclaration {
        frontend: FrontendShape::Nsh,
        entries: &duplicated_axis,
    }]);
    assert!(duplicate_findings.iter().any(|finding| {
        finding.frontend == FrontendShape::Nsh
            && finding.kind == LayoutThresholdFindingKind::DuplicateAxis
    }));

    let missing_findings = declaration_findings(&[LayoutThresholdDeclaration {
        frontend: FrontendShape::Tui,
        entries: &without_one_axis,
    }]);
    assert!(missing_findings.iter().any(|finding| {
        finding.frontend == FrontendShape::Tui
            && finding.axis == LayoutAxis::ConstrainedContentHeight
            && finding.kind == LayoutThresholdFindingKind::MissingAxis
    }));

    let redundant_findings = declaration_findings(&[LayoutThresholdDeclaration {
        frontend: FrontendShape::Nsh,
        entries: &redundant_own,
    }]);
    assert!(redundant_findings.iter().any(|finding| {
        finding.frontend == FrontendShape::Nsh
            && finding.kind == LayoutThresholdFindingKind::RedundantOwn
    }));

    let empty_findings = declaration_findings(&[LayoutThresholdDeclaration {
        frontend: FrontendShape::Tui,
        entries: &empty_reason,
    }]);
    assert!(
        empty_findings
            .iter()
            .filter(|finding| finding.kind == LayoutThresholdFindingKind::EmptyReason)
            .count()
            == LayoutAxis::ALL.len()
    );

    let shared_only = [LayoutThresholdDeclaration {
        frontend: FrontendShape::Tui,
        entries: &shared_without_baseline,
    }];
    let shared_findings = declaration_findings(&shared_only);
    assert!(shared_findings.iter().any(|finding| {
        finding.axis == LayoutAxis::RootChromeSingleRowWidth
            && finding.kind == LayoutThresholdFindingKind::SharedWithoutBaseline
    }));
    assert!(layout_threshold_findings().is_empty());
}

fn declaration_for(frontend: FrontendShape) -> &'static LayoutThresholdDeclaration<'static> {
    DECLARATIONS
        .iter()
        .find(|declaration| declaration.frontend == frontend)
        .expect("every shape has a declaration")
}

/// The window floor is the one band some shapes spend and others do not, so
/// it is the band where a declaration can silently lie: a shape that claims
/// `Shared` while setting no minimum at all makes the registry describe a
/// product that does not exist.
///
/// This pins both directions. NSH sets a minimum and clamps to it, so it
/// declares the shared baseline and resolves to 720x480. TUI owns no window:
/// the terminal emulator does, so it declares the axis absent and resolves to
/// `None`. A shape that flipped its answer fails here.
#[test]
fn the_window_floor_is_declared_by_the_shapes_that_actually_spend_it() {
    use crate::presentation::thresholds::AxisDecision;

    let shape = FrontendShape::Nsh;
    assert_eq!(
        decision(shape, LayoutAxis::MinimumWindowWidth),
        Some(AxisDecision::Shared),
        "{} sets a window minimum, so it must declare the shared floor",
        shape.name()
    );
    assert_eq!(
        decision(shape, LayoutAxis::MinimumWindowHeight),
        Some(AxisDecision::Shared),
        "{} sets a window minimum, so it must declare the shared floor",
        shape.name()
    );
    assert_eq!(
        number(shape, LayoutAxis::MinimumWindowWidth),
        720.0,
        "{} binds the shared window floor, so the registry is the only address",
        shape.name()
    );
    assert_eq!(
        number(shape, LayoutAxis::MinimumWindowHeight),
        480.0,
        "{} binds the shared window floor, so the registry is the only address",
        shape.name()
    );

    let shape = FrontendShape::Tui;
    assert_eq!(
        optional(shape, LayoutAxis::MinimumWindowWidth),
        None,
        "{} sets no window minimum, so it must not claim the shared floor",
        shape.name()
    );
    assert_eq!(
        optional(shape, LayoutAxis::MinimumWindowHeight),
        None,
        "{} sets no window minimum, so it must not claim the shared floor",
        shape.name()
    );
}

/// The floor is one number for the only shape that spends it.
#[test]
fn every_shape_that_spends_the_window_floor_spends_the_same_one() {
    let widths: Vec<f32> = [FrontendShape::Nsh]
        .iter()
        .map(|shape| number(*shape, LayoutAxis::MinimumWindowWidth))
        .collect();
    assert_eq!(widths, vec![720.0], "NSH spends the shared floor");
}
