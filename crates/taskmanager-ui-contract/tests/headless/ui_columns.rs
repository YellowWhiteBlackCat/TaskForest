use super::*;
use crate::presentation::vocabulary::LayoutProfile;
use std::collections::HashSet;

#[test]
fn the_inventory_covers_exactly_sixteen_columns() {
    assert_eq!(PROCESS_COLUMNS.len(), 16);
    assert_eq!(
        PROCESS_COLUMNS.first().map(|spec| spec.id),
        Some("Name"),
        "Name stays the leading identity column"
    );
    assert_eq!(
        PROCESS_COLUMNS.last().map(|spec| spec.id),
        Some("Nice"),
        "Nice stays the trailing column"
    );
}

#[test]
fn ids_are_distinct_and_lookup_is_exact() {
    let mut seen = HashSet::new();
    for spec in PROCESS_COLUMNS {
        assert!(seen.insert(spec.id), "duplicate column id {}", spec.id);
        assert_eq!(
            find(spec.id),
            Some(spec),
            "lookup must be exact for {}",
            spec.id
        );
    }
    assert_eq!(seen.len(), PROCESS_COLUMNS.len());
    assert_eq!(
        find("not-a-process-column"),
        None,
        "unknown tokens must not resolve"
    );
}

#[test]
fn name_is_not_hideable_and_every_width_is_positive() {
    let name = find("Name").expect("Name column exists");
    assert!(!name.hideable, "the identity column must never be hideable");
    for spec in PROCESS_COLUMNS {
        assert!(
            spec.default_width > 0.0,
            "{} must have a positive default width",
            spec.id
        );
        if spec.id != "Name" {
            assert!(spec.hideable, "{} must stay hideable", spec.id);
        }
    }
}

/// The column-width policy is ONE authority: the values are pinned here so
/// a frontend cannot drift away from the contract, and the policy stays
/// coherent (a minimum below the maximum, a positive step).
#[test]
fn the_column_width_policy_is_pinned_and_coherent() {
    assert_eq!(COLUMN_WIDTH_MIN, 10.0, "the policy's minimum is pinned");
    assert_eq!(COLUMN_WIDTH_MAX, 1200.0, "the policy's maximum is pinned");
    assert_eq!(
        COLUMN_WIDTH_KEYBOARD_STEP, 10.0,
        "the policy's keyboard step is pinned"
    );
    // The policy's coherence is a COMPILE-TIME fact: these are constants, so
    // a contradictory policy fails the build instead of a test run.
    const {
        assert!(COLUMN_WIDTH_MIN < COLUMN_WIDTH_MAX);
        assert!(COLUMN_WIDTH_KEYBOARD_STEP > 0.0);
        assert!(COLUMN_WIDTH_MIN + COLUMN_WIDTH_KEYBOARD_STEP <= COLUMN_WIDTH_MAX);
    }
}

/// One transition authority: drags and keyboard steps clamp identically, and
/// a terminal can supply its cell bounds through the same policy.
#[test]
fn the_resize_policy_clamps_and_steps_in_the_callers_unit() {
    let process = ColumnResizePolicy::PROCESS;
    assert_eq!(process.step(120.0, 1), 130.0);
    assert_eq!(process.step(120.0, -2), 100.0);
    assert_eq!(
        process.step(COLUMN_WIDTH_MAX, 1),
        COLUMN_WIDTH_MAX,
        "a keyboard step never passes the maximum"
    );
    assert_eq!(process.drag(50.0, 5_000.0), COLUMN_WIDTH_MAX);
    assert_eq!(process.drag(COLUMN_WIDTH_MIN, -5_000.0), COLUMN_WIDTH_MIN);

    let cells = ColumnResizePolicy {
        min: 4.0,
        max: 40.0,
        step: 1.0,
    };
    assert_eq!(cells.step(4.0, -1), 4.0);
    assert_eq!(cells.drag(39.5, 1.0), 40.0);
    assert_eq!(cells.step(10.0, 3), 13.0);

    let inverted = ColumnResizePolicy {
        min: 10.0,
        max: 2.0,
        step: 1.0,
    };
    assert_eq!(
        inverted.clamp(20.0),
        10.0,
        "an inverted bound pair still yields a legal width"
    );
}

#[test]
fn the_drag_anchor_is_geometry_and_never_moves_before_the_drag_starts() {
    let mut anchor = None;
    assert_eq!(width_from_drag(120.0, &mut anchor, 300.0), 120.0);
    assert_eq!(
        anchor,
        Some(300.0),
        "the first cursor position is the anchor"
    );
    assert_eq!(width_from_drag(120.0, &mut anchor, 325.0), 145.0);
    assert_eq!(width_from_drag(120.0, &mut anchor, 280.0), 100.0);
    assert_eq!(
        anchor,
        Some(300.0),
        "the anchor stays put for the whole drag"
    );

    // A new drag re-anchors; the policy clamp is a separate decision.
    let mut next = None;
    assert_eq!(width_from_drag(145.0, &mut next, 10.0), 145.0);
    assert_eq!(ColumnResizePolicy::PROCESS.drag(145.0, 25.0), 170.0);
}

/// The band the standard desktop viewport gives the Applications table:
/// the page inset on both sides and the table's hairline border.
fn standard_band_width(viewport: f32) -> f32 {
    let profile = LayoutProfile::for_content_width(viewport);
    viewport - profile.page_padding() * 2.0 - 2.0
}

/// The full sixteen-column inventory fits the standard viewport whole, at
/// both ends of the standard range: the band never exceeds its slot, so no
/// column is hidden, the last column is never clipped and no value
/// ellipsizes. The identity column is the only elastic part and keeps room
/// for a real process name.
#[test]
fn all_sixteen_columns_fit_the_standard_viewports() {
    let layout = ProcessTableLayout::graphical();
    let full = layout.fixed_floor_width();
    for viewport in [1280.0, 1152.0] {
        let available = standard_band_width(viewport);
        assert!(
            layout.fits(available, full),
            "the full column set does not fit {viewport}px: available={available}, fixed={full}, name={}",
            layout.name_width(available, full)
        );
        assert!(
            layout.name_width(available, full) > layout.name_floor,
            "the identity column was squeezed to its floor at {viewport}px"
        );
    }
}

/// Every declared column is admitted by default: the full band is the
/// contract's own floor sum, not a working-set subset.
#[test]
fn the_full_band_uses_every_contract_column_at_its_floor() {
    let layout = ProcessTableLayout::graphical();
    let expected = layout.fixed_width(
        PROCESS_COLUMNS
            .iter()
            .map(|spec| (spec.id, spec.default_width)),
    );
    assert_eq!(layout.fixed_floor_width(), expected);
}

/// The identity column is elastic: a wider band gives it the remainder, and
/// it is bounded by its own floor and ceiling.
#[test]
fn the_identity_column_takes_the_remainder_between_its_floor_and_ceiling() {
    let layout = ProcessTableLayout::graphical();
    let fixed = layout.fixed_floor_width();
    let narrow = layout.name_width(fixed + layout.name_floor - 40.0, fixed);
    assert_eq!(narrow, layout.name_floor, "a narrow band keeps the floor");
    let wide = layout.name_width(fixed + 10_000.0, fixed);
    assert_eq!(
        wide, layout.name_ceiling,
        "a wide band stops at the ceiling"
    );
    let middle = layout.name_width(fixed + 240.0, fixed);
    assert_eq!(
        middle, 240.0,
        "between the bounds the column is the leftover"
    );
    assert_eq!(
        layout.band_width(fixed + 240.0, fixed),
        fixed + 240.0,
        "the band width is the fixed part plus the identity column"
    );
}

/// The identity column is never the reason the band overflows: with every
/// other column at its floor, the flexible column can always shrink to its
/// own floor, and the marker/gap ladder is counted exactly once.
#[test]
fn the_band_arithmetic_counts_each_gap_and_the_marker_once() {
    let layout = ProcessTableLayout::graphical();
    let expected = layout.selection_width
        + PROCESS_COLUMNS.len() as f32 * layout.column_gap
        + PROCESS_COLUMNS
            .iter()
            .filter(|spec| spec.id != PROCESS_NAME_TOKEN)
            .map(|spec| spec.default_width)
            .sum::<f32>()
        // The CPU column's trend span is a sibling cell: its own gap too.
        + layout.column_gap
        + layout.trend_width;
    assert_eq!(layout.fixed_floor_width(), expected);
}
