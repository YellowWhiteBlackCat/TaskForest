use std::time::Duration;

use super::{
    CHART_AREA_TOP_ALPHA, CHART_GRID_ALPHA, CHART_GRID_ROW_SPACING, CHART_GRID_SPACING,
    DURATION_FAST, DURATION_HOVER, DURATION_MEDIUM, FONT_TABLE_BODY, FONT_TABLE_HEADER,
    LINE_HEIGHT_NORMAL, Length, MotionPolicy, RowDensity, UiSize, rounded_content_inset,
};

#[test]
fn dense_table_rung_matches_the_release_baseline() {
    assert_eq!(FONT_TABLE_BODY, super::FontSize(13.0));
    assert_eq!(FONT_TABLE_HEADER, super::FontSize(11.0));
    const { assert!(FONT_TABLE_HEADER.0 < FONT_TABLE_BODY.0) }
    assert_eq!(UiSize::Standard.table_font_size(), Length(13.0));
    assert_eq!(UiSize::Standard.table_header_font_size(), Length(11.0));
    // The Standard dense row pitch (13*1.4 + 2*6 = 30.2 px) is no taller
    // than the release baseline at the same density, so equal-height
    // viewports show at least as many rows.
    let pitch = UiSize::Standard.table_row_height(RowDensity::Comfortable).0;
    assert!((pitch - 30.2).abs() < 0.01);
    assert!(pitch <= FONT_TABLE_BODY.0 * LINE_HEIGHT_NORMAL.0 + 12.0);
}

/// The chart area wash starts at one toolkit-neutral weight, then fades to
/// transparent. Frontends bind this token instead of restating a literal.
#[test]
fn chart_area_top_alpha_is_one_shared_weight() {
    assert_eq!(CHART_AREA_TOP_ALPHA, 0.35);
}

/// The chart grid is one shared weight and one shared spacing: a surface
/// cannot restate them as literals.
#[test]
fn chart_grid_weight_and_spacing_are_one_shared_fact() {
    assert_eq!(CHART_GRID_ALPHA, 0.16);
    assert_eq!(CHART_GRID_SPACING, 96.0);
    assert_eq!(CHART_GRID_ROW_SPACING, 32.0);
    const {
        assert!(
            CHART_GRID_ROW_SPACING < CHART_GRID_SPACING,
            "a wide plot needs fewer columns than rows per point"
        )
    }
    const {
        assert!(
            CHART_GRID_ALPHA < CHART_AREA_TOP_ALPHA,
            "the grid must stay behind the wash it supports"
        )
    }
}

#[test]
fn rounded_surface_inset_keeps_rectangular_content_inside_the_arc() {
    for radius in [0.0_f32, 4.0, 15.0, 24.0, 36.0] {
        let inset = rounded_content_inset(Length(radius)).0;
        assert!(inset >= 1.0);
        let distance = (radius - inset).max(0.0);
        assert!(
            2.0 * distance * distance <= radius * radius,
            "radius {radius} with inset {inset} leaves the corner arc"
        );
    }
}

#[test]
fn compact_rows_are_tighter_than_comfortable_in_every_axis() {
    // Compact must reduce the vertical padding on both rows and header…
    assert!(RowDensity::Compact.row_padding_y() < RowDensity::Comfortable.row_padding_y());
    assert!(RowDensity::Compact.header_padding_y() < RowDensity::Comfortable.header_padding_y());
    // …and tighten the body line-height below the comfortable ratio.
    assert!(RowDensity::Compact.line_height() != LINE_HEIGHT_NORMAL);
    // Comfortable is the identity: it matches the pre-density look exactly
    // (SPACE_6 vertical padding, LINE_HEIGHT_NORMAL leading) so existing
    // baselines and call sites are unchanged until a user opts in.
    assert_eq!(RowDensity::Comfortable.row_padding_y(), Length(6.0));
    assert_eq!(RowDensity::Comfortable.header_padding_y(), Length(6.0));
    assert_eq!(RowDensity::Comfortable.line_height(), LINE_HEIGHT_NORMAL);
    // Compact stays >= 2px padding so dense rows never clip the glyphs.
    assert!(RowDensity::Compact.row_padding_y() >= Length(2.0));
}

#[test]
fn ui_size_is_a_monotonic_readability_axis_independent_from_density() {
    assert_eq!(UiSize::default(), UiSize::Standard);
    assert_eq!(UiSize::ALL.len(), 3);
    assert!(UiSize::Small.body_font_size() < UiSize::Standard.body_font_size());
    assert!(UiSize::Standard.body_font_size() < UiSize::Large.body_font_size());
    assert!(UiSize::Small.icon_size() < UiSize::Standard.icon_size());
    assert!(UiSize::Standard.icon_size() < UiSize::Large.icon_size());
    assert!(UiSize::Small.control_height() < UiSize::Standard.control_height());
    assert!(UiSize::Standard.control_height() < UiSize::Large.control_height());
    assert_eq!(UiSize::Small.renderer_scale(), 1.0);
    assert!(UiSize::Small.renderer_scale() < UiSize::Standard.renderer_scale());
    assert!(UiSize::Standard.renderer_scale() < UiSize::Large.renderer_scale());
    assert_eq!(UiSize::Standard.caption_font_size(), Length(12.0));

    // Row density remains an orthogonal whitespace/leading choice.
    assert_eq!(UiSize::Standard.body_font_size(), Length(16.0));
    assert!(RowDensity::Compact.row_padding_y() < RowDensity::Comfortable.row_padding_y());
}

#[test]
fn ui_size_config_tokens_round_trip_and_unknown_input_falls_back_to_standard() {
    for size in UiSize::ALL {
        assert_eq!(UiSize::from_config_token(size.config_token()), size);
    }
    assert_eq!(UiSize::from_config_token(""), UiSize::Standard);
    assert_eq!(UiSize::from_config_token(" FutureScale "), UiSize::Standard);
}

#[test]
fn motion_policy_has_explicit_normal_reduced_and_no_motion_semantics() {
    assert_eq!(MotionPolicy::default(), MotionPolicy::Normal);
    assert_eq!(MotionPolicy::ALL.len(), 3);
    assert!(MotionPolicy::Normal.allows_animation());
    assert!(MotionPolicy::Reduced.allows_animation());
    assert!(!MotionPolicy::NoMotion.allows_animation());

    assert_eq!(
        MotionPolicy::Normal.animation_duration(DURATION_HOVER),
        Some(DURATION_HOVER)
    );
    assert_eq!(
        MotionPolicy::Reduced.animation_duration(DURATION_HOVER),
        Some(DURATION_FAST)
    );
    assert_eq!(
        MotionPolicy::Reduced.animation_duration(DURATION_MEDIUM),
        Some(DURATION_FAST)
    );
    assert_eq!(
        MotionPolicy::Reduced.animation_duration(DURATION_FAST),
        Some(DURATION_FAST)
    );
    assert_eq!(
        MotionPolicy::NoMotion.animation_duration(DURATION_MEDIUM),
        None
    );
    assert_eq!(
        MotionPolicy::Normal.animation_duration(Duration::ZERO),
        None
    );
}
